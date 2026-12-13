use crate::{
    analysis::{self, Inspection},
    database::{Database, HistoryItem},
    model::{format_size, FileEntry},
    operations::{self, TimestampField},
    watcher::FolderWatcher,
};
use anyhow::{anyhow, Context, Result};
use chrono::{Local, NaiveDateTime, TimeZone};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use notify::{
    event::{ModifyKind, RenameMode},
    EventKind,
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
};
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Browse,
    Drives,
    Search,
    Inspector,
    History,
    Editor,
    Help,
    Watches,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    English,
    #[default]
    Korean,
}

impl Language {
    pub fn from_preference(value: Option<&str>) -> Self {
        match value {
            Some("en") => Self::English,
            _ => Self::Korean,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Korean => "ko",
            Self::English => "en",
        }
    }

    pub fn is_korean(self) -> bool {
        self == Self::Korean
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    Language(Language),
    Exit,
    Help,
    Scan,
    Watch,
    Unwatch,
    Backup,
    Restore,
    Integrity,
    Search,
    Status,
    Refresh,
    Version,
    Inspect,
    History,
    Undo,
    SaveFolderSlot(u8),
    JumpFolderSlot(u8),
    WatchAdd,
    WatchRemove,
    WatchList,
    WatchNext,
}

#[derive(Clone, Debug)]
pub enum PromptKind {
    Search,
    ChangeRoot,
    Rename(PathBuf),
    SetTimestamp(PathBuf, TimestampField),
    SetReadonly(PathBuf),
    CreateZip(PathBuf),
    CreateGzip(PathBuf),
    CreateTar(PathBuf, bool),
    Extract(PathBuf),
    RestoreDatabase,
    ConfirmDatabaseRestore(PathBuf),
    ConfirmSensitivePath {
        path: PathBuf,
        action: SensitivePathAction,
    },
    Command,
}

#[derive(Clone, Debug)]
pub enum SensitivePathAction {
    Navigate,
    Inspect,
    Editor,
}

#[derive(Clone, Debug)]
pub struct Prompt {
    pub kind: PromptKind,
    pub value: String,
}

pub struct WatchRoot {
    pub path: PathBuf,
    pub watcher: Option<FolderWatcher>,
}

#[derive(Clone, Debug)]
pub struct LoadingState {
    pub label: &'static str,
    pub processed: u64,
    pub frame: u64,
}

enum BackgroundMessage {
    Progress(u64),
    Finished(Result<BackgroundJobResult>),
}

enum BackgroundJobResult {
    Search {
        results: Vec<FileEntry>,
        visited: u64,
        errors: u64,
    },
    Scan {
        root: PathBuf,
        files: u64,
        errors: u64,
        purpose: ScanPurpose,
    },
    Inspect {
        path: PathBuf,
        inspection: Box<Inspection>,
    },
    FileOperation {
        kind: FileOperationKind,
        destination: PathBuf,
        bytes: u64,
    },
}

#[derive(Clone, Copy)]
enum ScanPurpose {
    Manual,
    WatchBaseline,
}

#[derive(Clone, Copy)]
enum FileOperationKind {
    Zip,
    Gzip,
    Tar,
    TarGzip,
    Extract,
}

pub struct App {
    pub database: Database,
    pub language: Language,
    pub screen: Screen,
    pub current_dir: PathBuf,
    pub entries: Vec<FileEntry>,
    pub search_results: Vec<FileEntry>,
    pub selected: usize,
    pub editor_selected: usize,
    pub inspection: Option<Inspection>,
    pub history: Vec<HistoryItem>,
    pub prompt: Option<Prompt>,
    pub status: String,
    pub should_quit: bool,
    pub watch_roots: Vec<WatchRoot>,
    pub active_watch_root: Option<PathBuf>,
    pub watch_list_selected: usize,
    pub pending_rename: Option<PathBuf>,
    pub detail_scroll: u16,
    pub list_scroll: usize,
    pub loading: Option<LoadingState>,
    background_rx: Option<Receiver<BackgroundMessage>>,
}

impl App {
    pub fn new() -> Result<Self> {
        let current_dir = std::env::current_dir().context("Cannot determine current directory")?;
        let current_dir_is_sensitive = is_sensitive_system_path(&current_dir);
        let database = Database::open()?;
        let language = Language::from_preference(database.preference("language")?.as_deref());
        let mut watch_roots = Vec::new();
        let mut watch_start_errors = 0usize;
        for path in database.watch_roots()? {
            let watcher = if path.is_dir() {
                match FolderWatcher::start(&path) {
                    Ok(watcher) => Some(watcher),
                    Err(_) => {
                        watch_start_errors += 1;
                        None
                    }
                }
            } else {
                watch_start_errors += 1;
                None
            };
            watch_roots.push(WatchRoot { path, watcher });
        }
        let active_watch_root = watch_roots
            .iter()
            .find(|root| root.watcher.is_some())
            .map(|root| root.path.clone());
        let mut app = Self {
            database,
            language,
            screen: Screen::Browse,
            current_dir,
            entries: Vec::new(),
            search_results: Vec::new(),
            selected: 0,
            editor_selected: 0,
            inspection: None,
            history: Vec::new(),
            prompt: None,
            status: String::from(if language.is_korean() {
                "준비됨"
            } else {
                "Ready"
            }),
            should_quit: false,
            watch_roots,
            active_watch_root,
            watch_list_selected: 0,
            pending_rename: None,
            detail_scroll: 0,
            list_scroll: 0,
            loading: None,
            background_rx: None,
        };
        if current_dir_is_sensitive {
            app.prompt = Some(Prompt {
                kind: PromptKind::ConfirmSensitivePath {
                    path: app.current_dir.clone(),
                    action: SensitivePathAction::Navigate,
                },
                value: String::new(),
            });
            app.status = language_text(
                language,
                "Protected system location. Confirm before browsing.",
                "Windows 중요 경로입니다. 탐색 전에 확인하세요.",
            )
            .to_string();
        } else {
            app.reload_directory()?;
            app.status = if language.is_korean() {
                format!("데이터베이스: {}", app.database.path().display())
            } else {
                format!("DB: {}", app.database.path().display())
            };
        }
        if watch_start_errors > 0 {
            app.status = if language.is_korean() {
                format!(
                    "저장된 감시 루트 {}개 중 {}개를 시작하지 못했습니다. :watch-list에서 확인하세요.",
                    app.watch_roots.len(),
                    watch_start_errors
                )
            } else {
                format!(
                    "Could not start {watch_start_errors} of {} saved watches; check :watch-list.",
                    app.watch_roots.len()
                )
            };
        }
        Ok(app)
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Result<()> {
        let result = if self.prompt.is_some() {
            self.handle_prompt_key(key)
        } else {
            self.handle_screen_key(key)
        };
        if let Err(error) = result {
            self.status = format_error_for_language(self.language, &error);
        }
        Ok(())
    }

    pub fn poll_background(&mut self) {
        let events = self
            .watch_roots
            .iter()
            .filter_map(|root| root.watcher.as_ref())
            .flat_map(FolderWatcher::drain)
            .collect::<Vec<_>>();
        for result in events {
            match result {
                Ok(event) => self.handle_fs_event(event),
                Err(error) => {
                    self.status = format!(
                        "{}: {}",
                        language_text(self.language, "Filesystem watch error", "파일 감시 오류"),
                        format_error_details(self.language, &anyhow::Error::new(error))
                    )
                }
            }
        }
        self.poll_task();
    }

    fn start_background_task<F>(
        &mut self,
        label: &'static str,
        status: String,
        work: F,
    ) -> Result<()>
    where
        F: FnOnce(Sender<BackgroundMessage>) -> Result<BackgroundJobResult> + Send + 'static,
    {
        if self.background_rx.is_some() {
            return Err(anyhow!(
                "Another background operation is still running; wait for it to finish"
            ));
        }
        let (sender, receiver) = mpsc::channel();
        let worker_sender = sender.clone();
        let thread = std::thread::Builder::new()
            .name("changeker-background".to_string())
            .spawn(move || {
                let result = work(worker_sender.clone());
                let _ = worker_sender.send(BackgroundMessage::Finished(result));
            })?;
        drop(thread);
        self.background_rx = Some(receiver);
        self.loading = Some(LoadingState {
            label,
            processed: 0,
            frame: 0,
        });
        self.status = status;
        Ok(())
    }

    fn poll_task(&mut self) {
        let mut messages = Vec::new();
        let mut disconnected = false;
        if let Some(receiver) = &self.background_rx {
            loop {
                match receiver.try_recv() {
                    Ok(message) => messages.push(message),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if let Some(loading) = &mut self.loading {
            loading.frame = loading.frame.wrapping_add(1);
        }
        let mut finished = false;
        for message in messages {
            match message {
                BackgroundMessage::Progress(processed) => {
                    if let Some(loading) = &mut self.loading {
                        loading.processed = processed;
                    }
                }
                BackgroundMessage::Finished(result) => {
                    finished = true;
                    self.loading = None;
                    match result {
                        Ok(result) => {
                            if let Err(error) = self.apply_background_result(result) {
                                self.status = format_error_for_language(self.language, &error);
                            }
                        }
                        Err(error) => {
                            self.status = format_error_for_language(self.language, &error)
                        }
                    }
                }
            }
        }
        if finished || disconnected {
            self.background_rx = None;
            if disconnected && !finished {
                self.loading = None;
                self.status = language_text(
                    self.language,
                    "Background operation stopped unexpectedly.",
                    "백그라운드 작업이 예기치 않게 중단되었습니다.",
                )
                .to_string();
            }
        }
    }

    fn apply_background_result(&mut self, result: BackgroundJobResult) -> Result<()> {
        match result {
            BackgroundJobResult::Search {
                results,
                visited,
                errors,
            } => {
                self.search_results = results;
                self.selected = 0;
                self.screen = Screen::Search;
                self.status = if self.language.is_korean() {
                    format!(
                        "{}개 일치 / 파일 {}개 검사 / 접근할 수 없는 경로 {}개",
                        self.search_results.len(),
                        visited,
                        errors
                    )
                } else {
                    format!(
                        "{} match(es) in {} file(s); {} inaccessible path(s)",
                        self.search_results.len(),
                        visited,
                        errors
                    )
                };
            }
            BackgroundJobResult::Scan {
                root,
                files,
                errors,
                purpose,
            } => {
                self.status = match (self.language, purpose) {
                    (Language::Korean, ScanPurpose::Manual) => format!(
                        "스캔 {}: 파일 {}개, 오류 {}개",
                        if errors == 0 {
                            "완료"
                        } else {
                            "부분 완료"
                        },
                        files,
                        errors
                    ),
                    (Language::English, ScanPurpose::Manual) => format!(
                        "Scan {}: {} files, {} errors",
                        if errors == 0 { "complete" } else { "partial" },
                        files,
                        errors
                    ),
                    (Language::Korean, ScanPurpose::WatchBaseline) => format!(
                        "감시 기준 스캔 완료: {} (파일 {}개, 오류 {}개)",
                        root.display(),
                        files,
                        errors
                    ),
                    (Language::English, ScanPurpose::WatchBaseline) => format!(
                        "Watch baseline scan complete: {} ({files} files, {errors} errors)",
                        root.display()
                    ),
                };
            }
            BackgroundJobResult::Inspect { path, inspection } => {
                self.inspection = Some(*inspection);
                self.screen = Screen::Inspector;
                self.detail_scroll = 0;
                self.status = if self.language.is_korean() {
                    format!("검사 완료: {}", path.display())
                } else {
                    format!("Inspected {}", path.display())
                };
            }
            BackgroundJobResult::FileOperation {
                kind,
                destination,
                bytes,
            } => {
                self.reload_directory()?;
                self.status = match (self.language, kind) {
                    (Language::Korean, FileOperationKind::Zip) => format!(
                        "ZIP 생성: {} ({})",
                        destination.display(),
                        format_size(bytes)
                    ),
                    (Language::Korean, FileOperationKind::Gzip) => {
                        format!("GZIP 생성: {}", destination.display())
                    }
                    (Language::Korean, FileOperationKind::Tar | FileOperationKind::TarGzip) => {
                        format!("압축 파일 생성: {}", destination.display())
                    }
                    (Language::Korean, FileOperationKind::Extract) => format!(
                        "{} 바이트를 {}에 압축 해제했습니다",
                        bytes,
                        destination.display()
                    ),
                    (Language::English, FileOperationKind::Zip) => {
                        format!(
                            "Created ZIP {} ({})",
                            destination.display(),
                            format_size(bytes)
                        )
                    }
                    (Language::English, FileOperationKind::Gzip) => {
                        format!("Created GZIP {}", destination.display())
                    }
                    (Language::English, FileOperationKind::Tar | FileOperationKind::TarGzip) => {
                        format!("Created archive {}", destination.display())
                    }
                    (Language::English, FileOperationKind::Extract) => {
                        format!("Extracted {bytes} bytes to {}", destination.display())
                    }
                };
            }
        }
        Ok(())
    }

    pub fn visible_entries(&self) -> &[FileEntry] {
        if self.screen == Screen::Search {
            &self.search_results
        } else {
            &self.entries
        }
    }

    pub fn selected_entry(&self) -> Option<&FileEntry> {
        self.visible_entries().get(self.selected)
    }

    fn handle_screen_key(&mut self, key: KeyEvent) -> Result<()> {
        if key.kind != crossterm::event::KeyEventKind::Press {
            return Ok(());
        }
        if let KeyCode::Char(digit @ '1'..='5') = key.code {
            let slot = digit.to_digit(10).unwrap_or_default() as u8;
            if key.modifiers.contains(KeyModifiers::CONTROL) {
                self.save_folder_slot(slot)?;
                return Ok(());
            }
            if key.modifiers.contains(KeyModifiers::ALT) {
                self.jump_to_folder_slot(slot)?;
                return Ok(());
            }
        }
        if key.code == KeyCode::Char(':') {
            self.begin_prompt(PromptKind::Command, String::new());
            return Ok(());
        }
        match self.screen {
            Screen::Browse | Screen::Search => self.handle_list_key(key),
            Screen::Drives => self.handle_drive_list_key(key),
            Screen::Inspector => self.handle_inspector_key(key),
            Screen::History => self.handle_history_key(key),
            Screen::Editor => self.handle_editor_key(key),
            Screen::Watches => self.handle_watch_list_key(key),
            Screen::Help => {
                if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?')) {
                    self.screen = Screen::Browse;
                }
                Ok(())
            }
        }
    }

    fn handle_list_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Char(']') => self.select_next_watch_root(1)?,
            KeyCode::Char('[') => self.select_next_watch_root(-1)?,
            KeyCode::Char('q') if key.modifiers.is_empty() => self.should_quit = true,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.should_quit = true
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = self.visible_entries().len().saturating_sub(1),
            KeyCode::Tab => self.detail_scroll = self.detail_scroll.saturating_add(1),
            KeyCode::BackTab => self.detail_scroll = self.detail_scroll.saturating_sub(1),
            KeyCode::Enter => self.open_selected()?,
            KeyCode::Backspace => {
                if self.screen == Screen::Search {
                    self.screen = Screen::Browse;
                    self.search_results.clear();
                    self.selected = 0;
                } else {
                    self.go_parent()?;
                }
            }
            KeyCode::Esc if self.screen == Screen::Search => {
                self.screen = Screen::Browse;
                self.search_results.clear();
                self.selected = 0;
            }
            KeyCode::Char('/') => {
                self.begin_prompt(PromptKind::Search, String::new());
            }
            KeyCode::Char('g') => self.begin_prompt(
                PromptKind::ChangeRoot,
                self.current_dir.to_string_lossy().into_owned(),
            ),
            KeyCode::Char('i') => self.inspect_selected()?,
            KeyCode::Char('h') => self.show_history()?,
            KeyCode::Char('u') => self.undo_selected()?,
            KeyCode::Char('e') => {
                self.open_editor_for_selected()?;
            }
            KeyCode::Char('w') => self.start_watch()?,
            KeyCode::Char('W') => self.stop_watch()?,
            KeyCode::Char('s') => self.scan_current_root()?,
            KeyCode::Char('b') => self.backup_database()?,
            KeyCode::Char('r') => self.begin_prompt(PromptKind::RestoreDatabase, String::new()),
            KeyCode::Char('c') => self.create_zip_prompt(),
            KeyCode::Char('z') => self.create_gzip_prompt(),
            KeyCode::Char('t') => self.create_tar_prompt(false),
            KeyCode::Char('T') => self.create_tar_prompt(true),
            KeyCode::Char('x') => self.extract_prompt(),
            KeyCode::Char('?') => self.screen = Screen::Help,
            _ => {}
        }
        Ok(())
    }

    fn handle_drive_list_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => {
                self.screen = Screen::Browse;
                self.reload_directory()?;
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Enter => self.open_selected()?,
            KeyCode::Char('q') if key.modifiers.is_empty() => self.should_quit = true,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.should_quit = true
            }
            KeyCode::Char('?') => self.screen = Screen::Help,
            _ => {}
        }
        Ok(())
    }

    fn handle_watch_list_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Browse,
            KeyCode::Up => {
                self.watch_list_selected = self.watch_list_selected.saturating_sub(1);
            }
            KeyCode::Down => {
                self.watch_list_selected =
                    (self.watch_list_selected + 1).min(self.watch_roots.len().saturating_sub(1));
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(root) = self
                    .watch_roots
                    .get(self.watch_list_selected)
                    .map(|entry| entry.path.clone())
                {
                    self.remove_watch_root(&root)?;
                }
            }
            KeyCode::Enter => {
                if let Some(path) = self
                    .watch_roots
                    .get(self.watch_list_selected)
                    .map(|root| root.path.clone())
                {
                    self.active_watch_root = Some(path.clone());
                    self.navigate_to(path)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_inspector_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Browse,
            KeyCode::Char('h') => self.show_history()?,
            KeyCode::Char('u') => self.undo_selected()?,
            KeyCode::Char('e') => {
                self.open_editor_for_selected()?;
            }
            KeyCode::Char('x') => self.extract_prompt(),
            KeyCode::Up => self.detail_scroll = self.detail_scroll.saturating_sub(1),
            KeyCode::Down => self.detail_scroll = self.detail_scroll.saturating_add(1),
            KeyCode::PageUp => self.detail_scroll = self.detail_scroll.saturating_sub(10),
            KeyCode::PageDown => self.detail_scroll = self.detail_scroll.saturating_add(10),
            _ => {}
        }
        Ok(())
    }

    fn handle_history_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Browse,
            KeyCode::Up => self.detail_scroll = self.detail_scroll.saturating_sub(1),
            KeyCode::Down => self.detail_scroll = self.detail_scroll.saturating_add(1),
            KeyCode::PageUp => self.detail_scroll = self.detail_scroll.saturating_sub(10),
            KeyCode::PageDown => self.detail_scroll = self.detail_scroll.saturating_add(10),
            KeyCode::Char('u') => self.undo_selected()?,
            _ => {}
        }
        Ok(())
    }

    fn handle_editor_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Browse,
            KeyCode::Up => self.editor_selected = self.editor_selected.saturating_sub(1),
            KeyCode::Down => self.editor_selected = (self.editor_selected + 1).min(4),
            KeyCode::Enter => self.begin_editor_prompt()?,
            KeyCode::Char('1') => self.editor_selected = 0,
            KeyCode::Char('2') => self.editor_selected = 1,
            KeyCode::Char('3') => self.editor_selected = 2,
            KeyCode::Char('4') => self.editor_selected = 3,
            KeyCode::Char('5') => self.editor_selected = 4,
            KeyCode::Char('u') => self.undo_selected()?,
            _ => {}
        }
        Ok(())
    }

    fn handle_prompt_key(&mut self, key: KeyEvent) -> Result<()> {
        if key.kind != crossterm::event::KeyEventKind::Press {
            return Ok(());
        }
        if let Some(prompt) = &mut self.prompt {
            if prompt.value.is_empty() {
                if let PromptKind::SetTimestamp(_, field) = &prompt.kind {
                    let shortcut = match (key.code, field) {
                        (KeyCode::Char('n' | 'N'), _) => Some("now"),
                        (KeyCode::Char('m' | 'M'), TimestampField::Creation) => Some("m"),
                        (KeyCode::Char('c' | 'C'), TimestampField::Modified) => Some("c"),
                        _ => None,
                    };
                    if let Some(shortcut) = shortcut {
                        prompt.value.push_str(shortcut);
                        return Ok(());
                    }
                }
            }
        }
        match key.code {
            KeyCode::Esc => {
                let prompt = self.prompt.take();
                if let Some(Prompt {
                    kind:
                        PromptKind::ConfirmSensitivePath {
                            path,
                            action: SensitivePathAction::Navigate,
                        },
                    ..
                }) = prompt
                {
                    if self.current_dir == path {
                        if let Some(drive_root) =
                            path.ancestors().find(|ancestor| is_drive_root(ancestor))
                        {
                            self.navigate_to_confirmed(drive_root.to_path_buf())?;
                        }
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(prompt) = self.prompt.take() {
                    self.execute_prompt(prompt.kind, prompt.value)?;
                }
            }
            KeyCode::Backspace => {
                if let Some(prompt) = &mut self.prompt {
                    prompt.value.pop();
                }
            }
            KeyCode::Char(character) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(prompt) = &mut self.prompt {
                    prompt.value.push(character);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn begin_prompt(&mut self, kind: PromptKind, value: String) {
        self.prompt = Some(Prompt { kind, value });
    }

    fn execute_prompt(&mut self, kind: PromptKind, value: String) -> Result<()> {
        match kind {
            PromptKind::Search => self.execute_search(&value)?,
            PromptKind::ChangeRoot => {
                let path = PathBuf::from(value.trim_matches('"'));
                let path = std::fs::canonicalize(&path)
                    .with_context(|| format!("Cannot open {}", path.display()))?;
                self.navigate_to(path)?;
            }
            PromptKind::Rename(path) => {
                let before = serde_json::json!({"path": path});
                let new_path = operations::rename_file(&path, value.trim())?;
                self.database.record_event(
                    "renamed",
                    &new_path,
                    Some(&path),
                    "Renamed through the Metadata Editor",
                    Some(&before),
                    Some(&serde_json::json!({"path": new_path})),
                    "editor",
                )?;
                self.database.observe(&new_path, "first_seen", "editor")?;
                self.record_operation("rename", &new_path, "success", Some(&before), None)?;
                self.screen = Screen::Browse;
                self.reload_directory()?;
                self.status = if self.language.is_korean() {
                    format!("이름 변경 완료: {}", new_path.display())
                } else {
                    format!("Renamed to {}", new_path.display())
                };
            }
            PromptKind::SetTimestamp(path, field) => {
                let when = parse_timestamp_input(&path, field, value.trim())?;
                let before = timestamp_value(&path, field)?;
                operations::set_timestamp(&path, field, when)?;
                let after = timestamp_value(&path, field)?;
                let old_json = serde_json::json!({"field": field.label(), "value": before});
                let new_json = serde_json::json!({"field": field.label(), "value": after});
                self.database.observe(&path, "first_seen", "editor")?;
                self.database.record_operation(
                    field.label(),
                    &path,
                    "success",
                    Some(&old_json),
                    Some(&new_json),
                )?;
                self.database.record_event(
                    "metadata_changed",
                    &path,
                    None,
                    field.label(),
                    Some(&old_json),
                    Some(&new_json),
                    "editor",
                )?;
                self.screen = Screen::Browse;
                self.reload_directory()?;
                self.status = if self.language.is_korean() {
                    format!("{} 변경 완료", timestamp_label(self.language, field))
                } else {
                    format!("Updated {}.", field.label())
                };
            }
            PromptKind::SetReadonly(path) => {
                let before = std::fs::metadata(&path)?.permissions().readonly();
                let readonly = match value.trim().to_ascii_lowercase().as_str() {
                    "y" | "yes" | "true" | "1" => true,
                    "n" | "no" | "false" | "0" => false,
                    _ => return Err(anyhow!("Enter y to enable read-only or n to disable it")),
                };
                operations::set_readonly(&path, readonly)?;
                let after = std::fs::metadata(&path)?.permissions().readonly();
                self.database.observe(&path, "first_seen", "editor")?;
                self.database.record_operation(
                    "read-only attribute",
                    &path,
                    "success",
                    Some(&serde_json::json!({"readonly": before})),
                    Some(&serde_json::json!({"readonly": after})),
                )?;
                self.database.record_event(
                    "permissions_changed",
                    &path,
                    None,
                    "Read-only attribute edited",
                    Some(&serde_json::json!({"readonly": before})),
                    Some(&serde_json::json!({"readonly": after})),
                    "editor",
                )?;
                self.screen = Screen::Browse;
                self.reload_directory()?;
                self.status = if self.language.is_korean() {
                    format!("읽기 전용 속성: {}", if after { "켜짐" } else { "꺼짐" })
                } else {
                    format!("Read-only attribute is now {after}.")
                };
            }
            PromptKind::CreateZip(source) => {
                let destination = PathBuf::from(value.trim_matches('"'));
                self.start_file_operation(FileOperationKind::Zip, source, destination)?;
            }
            PromptKind::CreateGzip(source) => {
                let destination = PathBuf::from(value.trim_matches('"'));
                self.start_file_operation(FileOperationKind::Gzip, source, destination)?;
            }
            PromptKind::CreateTar(source, gzip) => {
                let destination = PathBuf::from(value.trim_matches('"'));
                let kind = if gzip {
                    FileOperationKind::TarGzip
                } else {
                    FileOperationKind::Tar
                };
                self.start_file_operation(kind, source, destination)?;
            }
            PromptKind::Extract(archive) => {
                let destination = PathBuf::from(value.trim_matches('"'));
                self.start_file_operation(FileOperationKind::Extract, archive, destination)?;
            }
            PromptKind::RestoreDatabase => {
                let path = PathBuf::from(value.trim_matches('"'));
                if !path.is_file() {
                    return Err(anyhow!("Select an existing Changeker SQLite backup"));
                }
                self.begin_prompt(
                    PromptKind::ConfirmDatabaseRestore(path.clone()),
                    String::new(),
                );
            }
            PromptKind::ConfirmDatabaseRestore(path) => {
                if value.trim() != "RESTORE" {
                    return Err(anyhow!(
                        "Database restore cancelled; type RESTORE exactly to confirm"
                    ));
                }
                self.database.restore_from(&path)?;
                self.database
                    .set_preference("language", self.language.code())?;
                self.status = if self.language.is_korean() {
                    format!("데이터베이스 복구 완료: {}", path.display())
                } else {
                    format!("Database restored from {}", path.display())
                };
            }
            PromptKind::ConfirmSensitivePath { path, action } => {
                if value.trim().eq_ignore_ascii_case("YES") {
                    match action {
                        SensitivePathAction::Navigate => self.navigate_to_confirmed(path)?,
                        SensitivePathAction::Inspect => self.inspect_path_confirmed(path)?,
                        SensitivePathAction::Editor => self.open_editor_confirmed(),
                    }
                } else {
                    self.status = language_text(
                        self.language,
                        "Sensitive path access cancelled.",
                        "중요 경로 접근을 취소했습니다.",
                    )
                    .to_string();
                }
            }
            PromptKind::Command => self.execute_command(&value)?,
        }
        Ok(())
    }

    fn handle_fs_event(&mut self, event: notify::Event) {
        let paths = event.paths;
        if paths.is_empty() {
            return;
        }
        let should_refresh = event_paths_touch_directory(&paths, &self.current_dir);
        match event.kind {
            EventKind::Create(_) => {
                for path in paths {
                    if path.is_file() {
                        if let Err(error) = self.database.observe(&path, "created", "watch") {
                            self.status = format!(
                                "{}: {}",
                                language_text(
                                    self.language,
                                    "Create event error",
                                    "생성 이벤트 오류"
                                ),
                                format_error_details(self.language, &error)
                            );
                        } else {
                            match self.refresh_sha256(&path) {
                                Ok(_) => {
                                    self.status = format!(
                                        "{}: {}",
                                        language_text(self.language, "Created", "생성됨"),
                                        path.display()
                                    );
                                }
                                Err(error) => {
                                    self.status = format!(
                                        "{}: {}",
                                        language_text(
                                            self.language,
                                            "Hash update error",
                                            "해시 갱신 오류"
                                        ),
                                        format_error_details(self.language, &error)
                                    );
                                }
                            }
                        }
                    }
                }
            }
            EventKind::Remove(_) => {
                for path in paths {
                    if let Err(error) = self.database.record_removal(&path, "watch") {
                        self.status = format!(
                            "{}: {}",
                            language_text(self.language, "Delete event error", "삭제 이벤트 오류"),
                            format_error_details(self.language, &error)
                        );
                    } else {
                        self.status = format!(
                            "{}: {}",
                            language_text(self.language, "Removed", "삭제됨"),
                            path.display()
                        );
                    }
                }
            }
            EventKind::Modify(ModifyKind::Name(mode)) => {
                if mode == RenameMode::From {
                    self.pending_rename = paths.first().cloned();
                } else if mode == RenameMode::To {
                    if let Some(new_path) = paths.first() {
                        let old_path = self.pending_rename.take();
                        let result = self.database.record_event(
                            "renamed",
                            new_path,
                            old_path.as_deref(),
                            "Rename observed by filesystem watcher",
                            None,
                            None,
                            "watch",
                        );
                        if let Err(error) = result {
                            self.status = format!(
                                "{}: {}",
                                language_text(
                                    self.language,
                                    "Rename event error",
                                    "이름 변경 이벤트 오류"
                                ),
                                format_error_details(self.language, &error)
                            );
                        } else if new_path.is_file() {
                            if let Err(error) = self.database.observe(new_path, "moved", "watch") {
                                self.status = format!(
                                    "{}: {}",
                                    language_text(
                                        self.language,
                                        "Rename indexing error",
                                        "이름 변경 인덱싱 오류"
                                    ),
                                    format_error_details(self.language, &error)
                                );
                            } else {
                                self.status = format!(
                                    "{}: {}",
                                    language_text(self.language, "Renamed", "이름 변경됨"),
                                    new_path.display()
                                );
                            }
                        }
                    }
                } else {
                    self.observe_modified(paths);
                }
            }
            EventKind::Modify(_) | EventKind::Any | EventKind::Other => {
                self.observe_modified(paths)
            }
            _ => {}
        }
        if self.screen == Screen::Browse && should_refresh {
            let _ = self.reload_directory();
        }
    }

    fn observe_modified(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if path.is_file() {
                if let Err(error) = self.database.observe(&path, "first_seen", "watch") {
                    self.status = format!(
                        "{}: {}",
                        language_text(self.language, "Change event error", "변경 이벤트 오류"),
                        format_error_details(self.language, &error)
                    );
                } else {
                    match self.refresh_sha256(&path) {
                        Ok(true) => {
                            self.status = format!(
                                "{}: {}",
                                language_text(
                                    self.language,
                                    "SHA-256 changed",
                                    "SHA-256 해시 변경"
                                ),
                                path.display()
                            );
                        }
                        Ok(false) => {
                            self.status = format!(
                                "{}: {}",
                                language_text(self.language, "Changed", "변경됨"),
                                path.display()
                            );
                        }
                        Err(error) => {
                            self.status = format!(
                                "{}: {}",
                                language_text(self.language, "Hash update error", "해시 갱신 오류"),
                                format_error_details(self.language, &error)
                            );
                        }
                    }
                }
            }
        }
    }

    fn refresh_sha256(&self, path: &Path) -> Result<bool> {
        refresh_sha256(&self.database, path)
    }

    fn select_next_watch_root(&mut self, direction: isize) -> Result<()> {
        let available = self
            .watch_roots
            .iter()
            .enumerate()
            .filter(|(_, root)| root.watcher.is_some())
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if available.is_empty() {
            self.status = language_text(
                self.language,
                "No active watch roots.",
                "활성 감시 루트가 없습니다.",
            )
            .to_string();
            return Ok(());
        }
        let current = self.active_watch_root.as_ref().and_then(|path| {
            available
                .iter()
                .position(|index| &self.watch_roots[*index].path == path)
        });
        let count = available.len();
        let next_position = match current {
            Some(current) if direction >= 0 => (current + 1) % count,
            Some(current) => (current + count - 1) % count,
            None if direction >= 0 => 0,
            None => count - 1,
        };
        let next = available[next_position];
        let root_path = self.watch_roots[next].path.clone();
        self.active_watch_root = Some(root_path.clone());
        self.navigate_to(root_path.clone())?;
        if self.prompt.is_some() {
            return Ok(());
        }
        self.status = if self.language.is_korean() {
            format!(
                "감시 루트 {}/{}: {}",
                next_position + 1,
                count,
                root_path.display()
            )
        } else {
            format!(
                "Watch root {}/{}: {}",
                next_position + 1,
                count,
                root_path.display()
            )
        };
        Ok(())
    }

    fn add_watch_root(&mut self) -> Result<()> {
        if self.background_rx.is_some() {
            return Err(anyhow!(
                "Wait for the current background operation before adding a watch root"
            ));
        }
        let root = std::fs::canonicalize(&self.current_dir)
            .with_context(|| format!("Cannot open {}", self.current_dir.display()))?;
        if !root.is_dir() {
            return Err(anyhow!("Watch root is not a directory"));
        }
        if let Some(index) = self.watch_roots.iter().position(|entry| entry.path == root) {
            if self.watch_roots[index].watcher.is_none() {
                self.watch_roots[index].watcher = Some(FolderWatcher::start(&root)?);
            }
            self.active_watch_root = Some(root.clone());
            self.status = if self.language.is_korean() {
                format!("이미 등록된 감시 루트입니다: {}", root.display())
            } else {
                format!("Watch root is already registered: {}", root.display())
            };
            return Ok(());
        }

        let watcher = FolderWatcher::start(&root)?;
        self.database.add_watch_root(&root)?;
        if let Err(error) = self.database.record_event(
            "watch_started",
            &root,
            None,
            "Folder watch started after initial scan; older history is unavailable",
            None,
            None,
            "watch",
        ) {
            self.database.remove_watch_root(&root)?;
            return Err(error);
        }
        self.watch_roots.push(WatchRoot {
            path: root.clone(),
            watcher: Some(watcher),
        });
        self.watch_list_selected = self.watch_roots.len() - 1;
        self.active_watch_root = Some(root.clone());
        let database = self.database.clone();
        let scan_root = root.clone();
        let status = if self.language.is_korean() {
            format!("감시 루트 추가: {} — 기준 스캔 중...", root.display())
        } else {
            format!(
                "Watch root added: {} — scanning baseline...",
                root.display()
            )
        };
        if let Err(error) = self.start_background_task("Watching", status, move |sender| {
            perform_scan(&database, &scan_root, ScanPurpose::WatchBaseline, &sender)
        }) {
            self.watch_roots.pop();
            self.database.remove_watch_root(&root)?;
            return Err(error);
        }
        Ok(())
    }

    fn remove_watch_root(&mut self, root: &Path) -> Result<()> {
        let Some(index) = self.watch_roots.iter().position(|entry| entry.path == root) else {
            self.status = language_text(
                self.language,
                "That folder is not a registered watch root.",
                "현재 폴더는 감시 루트로 등록되어 있지 않습니다.",
            )
            .to_string();
            return Ok(());
        };
        self.database.remove_watch_root(root)?;
        self.database.record_event(
            "watch_stopped",
            root,
            None,
            "Folder watch removed by user",
            None,
            None,
            "watch",
        )?;
        self.watch_roots.remove(index);
        if self.active_watch_root.as_deref() == Some(root) {
            self.active_watch_root = self
                .watch_roots
                .iter()
                .find(|entry| entry.watcher.is_some())
                .map(|entry| entry.path.clone());
        }
        self.watch_list_selected = self
            .watch_list_selected
            .min(self.watch_roots.len().saturating_sub(1));
        self.status = if self.language.is_korean() {
            format!("감시 루트 제거: {}", root.display())
        } else {
            format!("Removed watch root: {}", root.display())
        };
        Ok(())
    }

    fn show_watch_roots(&mut self) {
        self.watch_list_selected = 0;
        self.screen = Screen::Watches;
    }

    fn move_selection(&mut self, delta: isize) {
        let len = self.visible_entries().len();
        if len == 0 {
            self.selected = 0;
            return;
        }
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(len.saturating_sub(1));
    }

    fn open_selected(&mut self) -> Result<()> {
        let Some(entry) = self.selected_entry().cloned() else {
            return Ok(());
        };
        if entry.is_dir {
            self.navigate_to(entry.path)?;
        } else {
            self.inspect_path(&entry.path)?;
        }
        Ok(())
    }

    fn inspect_selected(&mut self) -> Result<()> {
        if let Some(entry) = self.selected_entry() {
            if !entry.is_dir {
                let path = entry.path.clone();
                self.inspect_path(&path)?;
            }
        }
        Ok(())
    }

    fn open_editor_for_selected(&mut self) -> Result<()> {
        let Some(entry) = self.selected_entry() else {
            return Ok(());
        };
        if is_sensitive_system_path(&entry.path) {
            self.begin_prompt(
                PromptKind::ConfirmSensitivePath {
                    path: entry.path.clone(),
                    action: SensitivePathAction::Editor,
                },
                String::new(),
            );
        } else {
            self.open_editor_confirmed();
        }
        Ok(())
    }

    fn open_editor_confirmed(&mut self) {
        self.editor_selected = 0;
        self.screen = Screen::Editor;
    }

    fn inspect_path(&mut self, path: &Path) -> Result<()> {
        if is_sensitive_system_path(path) {
            self.begin_prompt(
                PromptKind::ConfirmSensitivePath {
                    path: path.to_path_buf(),
                    action: SensitivePathAction::Inspect,
                },
                String::new(),
            );
            return Ok(());
        }
        self.inspect_path_confirmed(path.to_path_buf())
    }

    fn inspect_path_confirmed(&mut self, path: PathBuf) -> Result<()> {
        let database = self.database.clone();
        let status = if self.language.is_korean() {
            format!("파일 분석 중: {} ...", path.display())
        } else {
            format!("Inspecting {} ...", path.display())
        };
        self.start_background_task("Inspecting", status, move |_| {
            let inspection = analysis::inspect(&path, &database)?;
            Ok(BackgroundJobResult::Inspect {
                path,
                inspection: Box::new(inspection),
            })
        })
    }

    fn navigate_to(&mut self, path: PathBuf) -> Result<()> {
        if is_sensitive_system_path(&path) {
            self.begin_prompt(
                PromptKind::ConfirmSensitivePath {
                    path,
                    action: SensitivePathAction::Navigate,
                },
                String::new(),
            );
            return Ok(());
        }
        self.navigate_to_confirmed(path)
    }

    fn navigate_to_confirmed(&mut self, path: PathBuf) -> Result<()> {
        self.current_dir = path;
        self.screen = Screen::Browse;
        self.search_results.clear();
        self.selected = 0;
        self.reload_directory()
    }

    fn show_history(&mut self) -> Result<()> {
        let from_inspector = self.screen == Screen::Inspector;
        let path = if from_inspector {
            let Some(inspection) = &self.inspection else {
                return Ok(());
            };
            PathBuf::from(&inspection.path)
        } else if let Some(entry) = self.selected_entry() {
            entry.path.clone()
        } else {
            return Ok(());
        };
        if !from_inspector {
            self.inspection = None;
        }
        self.history = self.database.history(&path)?;
        self.screen = Screen::History;
        self.detail_scroll = 0;
        self.status = if self.language.is_korean() {
            format!("기록된 이벤트 {}개", self.history.len())
        } else {
            format!("{} recorded event(s)", self.history.len())
        };
        Ok(())
    }

    fn reload_directory(&mut self) -> Result<()> {
        let mut entries = Vec::new();
        for item in std::fs::read_dir(&self.current_dir)
            .with_context(|| format!("Cannot list {}", self.current_dir.display()))?
        {
            let item = item?;
            match FileEntry::from_path(item.path()) {
                Ok(entry) => entries.push(entry),
                Err(error) => {
                    self.status = format!(
                        "{}: {}",
                        language_text(
                            self.language,
                            "Skipped inaccessible item",
                            "접근할 수 없는 항목 건너뜀"
                        ),
                        format_error_details(self.language, &error)
                    )
                }
            }
        }
        entries.sort_by(|left, right| {
            right
                .is_dir
                .cmp(&left.is_dir)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        self.entries = entries;
        self.selected = self.selected.min(self.entries.len().saturating_sub(1));
        self.list_scroll = 0;
        Ok(())
    }

    fn go_parent(&mut self) -> Result<()> {
        if self.screen == Screen::Drives {
            self.screen = Screen::Browse;
            return self.reload_directory();
        }
        if is_drive_root(&self.current_dir) {
            self.show_drive_list()?;
            return Ok(());
        }
        if let Some(parent) = self.current_dir.parent() {
            self.navigate_to(parent.to_path_buf())?;
        }
        Ok(())
    }

    fn show_drive_list(&mut self) -> Result<()> {
        let drives = system_drive_paths()?;
        self.entries = drives
            .into_iter()
            .map(|path| FileEntry {
                name: path.to_string_lossy().into_owned(),
                path,
                is_dir: true,
                size: 0,
                modified: None,
                attributes: "Drive".to_string(),
                extension: String::new(),
            })
            .collect();
        self.selected = 0;
        self.screen = Screen::Drives;
        self.status = if self.language.is_korean() {
            format!("사용 가능한 드라이브 {}개", self.entries.len())
        } else {
            format!("{} available drive(s)", self.entries.len())
        };
        Ok(())
    }

    fn execute_search(&mut self, query: &str) -> Result<()> {
        let query = query.trim();
        if query.is_empty() {
            return Err(anyhow!("Enter a search term or filter"));
        }
        let root = self.current_dir.clone();
        let query = query.to_string();
        let database = self.database.clone();
        let status =
            language_text(self.language, "Searching files...", "파일 검색 중...").to_string();
        self.start_background_task("Searching", status, move |sender| {
            let (results, visited, errors) = perform_search(&database, &root, &query, &sender)?;
            Ok(BackgroundJobResult::Search {
                results,
                visited,
                errors,
            })
        })
    }

    fn scan_current_root(&mut self) -> Result<()> {
        let root = self.current_dir.clone();
        let database = self.database.clone();
        let status = if self.language.is_korean() {
            format!("인덱싱 중: {} ...", root.display())
        } else {
            format!("Indexing {} ...", root.display())
        };
        self.start_background_task("Scanning", status, move |sender| {
            perform_scan(&database, &root, ScanPurpose::Manual, &sender)
        })
    }

    fn start_file_operation(
        &mut self,
        kind: FileOperationKind,
        source: PathBuf,
        destination: PathBuf,
    ) -> Result<()> {
        let database = self.database.clone();
        let label = if matches!(kind, FileOperationKind::Extract) {
            "Extracting"
        } else {
            "Compressing"
        };
        let status = match (self.language, kind) {
            (Language::Korean, FileOperationKind::Extract) => "압축 해제 중...".to_string(),
            (Language::Korean, _) => "압축 작업 중...".to_string(),
            (Language::English, FileOperationKind::Extract) => "Extracting archive...".to_string(),
            (Language::English, _) => "Creating archive...".to_string(),
        };
        self.start_background_task(label, status, move |_| {
            let bytes = match kind {
                FileOperationKind::Zip => operations::create_zip(&source, &destination)?,
                FileOperationKind::Gzip => operations::create_gzip(&source, &destination)?,
                FileOperationKind::Tar => operations::create_tar(&source, &destination, false)?,
                FileOperationKind::TarGzip => operations::create_tar(&source, &destination, true)?,
                FileOperationKind::Extract => operations::extract_archive(&source, &destination)?,
            };
            let operation_name = match kind {
                FileOperationKind::Zip => "create ZIP",
                FileOperationKind::Gzip => "create GZIP",
                FileOperationKind::Tar => "create TAR",
                FileOperationKind::TarGzip => "create TAR.GZ",
                FileOperationKind::Extract => "extract archive",
            };
            let after = if matches!(kind, FileOperationKind::Extract) {
                serde_json::json!({"destination": destination, "bytes": bytes})
            } else {
                serde_json::json!({"archive": destination, "bytes": bytes})
            };
            database.record_operation(operation_name, &source, "success", None, Some(&after))?;
            let (event_type, event_path, old_path, description, event_details) = match kind {
                FileOperationKind::Extract => (
                    "decompressed",
                    source.as_path(),
                    None,
                    "Extracted archive",
                    after.clone(),
                ),
                FileOperationKind::Zip => (
                    "compressed",
                    destination.as_path(),
                    Some(source.as_path()),
                    "Created ZIP archive",
                    serde_json::json!({"source": source, "bytes": bytes}),
                ),
                FileOperationKind::Gzip => (
                    "compressed",
                    destination.as_path(),
                    Some(source.as_path()),
                    "Created GZIP stream",
                    serde_json::json!({"source": source, "bytes": bytes}),
                ),
                FileOperationKind::Tar => (
                    "compressed",
                    destination.as_path(),
                    Some(source.as_path()),
                    "Created TAR archive",
                    serde_json::json!({"source": source, "bytes": bytes}),
                ),
                FileOperationKind::TarGzip => (
                    "compressed",
                    destination.as_path(),
                    Some(source.as_path()),
                    "Created TAR.GZ archive",
                    serde_json::json!({"source": source, "bytes": bytes}),
                ),
            };
            database.record_event(
                event_type,
                event_path,
                old_path,
                description,
                None,
                Some(&event_details),
                "compression",
            )?;
            Ok(BackgroundJobResult::FileOperation {
                kind,
                destination,
                bytes,
            })
        })
    }

    fn start_watch(&mut self) -> Result<()> {
        self.add_watch_root()
    }

    fn stop_watch(&mut self) -> Result<()> {
        if let Some(root) = self.active_watch_root.clone() {
            self.remove_watch_root(&root)
        } else {
            self.status = language_text(
                self.language,
                "No active watch root.",
                "활성 감시 루트가 없습니다.",
            )
            .to_string();
            Ok(())
        }
    }

    fn backup_database(&mut self) -> Result<()> {
        let path = self.database.backup()?;
        self.status = if self.language.is_korean() {
            format!("데이터베이스 백업 완료: {}", path.display())
        } else {
            format!("Database backup created: {}", path.display())
        };
        Ok(())
    }

    fn create_zip_prompt(&mut self) {
        if let Some(entry) = self.selected_entry() {
            let source = entry.path.clone();
            let default = archive_path(&source, "zip");
            self.begin_prompt(
                PromptKind::CreateZip(source),
                default.to_string_lossy().into_owned(),
            );
        }
    }

    fn create_gzip_prompt(&mut self) {
        if let Some(entry) = self.selected_entry() {
            if entry.is_dir {
                self.status = language_text(
                    self.language,
                    "GZIP compresses one file; use ZIP for a folder.",
                    "GZIP은 파일 하나만 압축합니다. 폴더에는 ZIP을 사용하세요.",
                )
                .to_string();
                return;
            }
            let source = entry.path.clone();
            let default = archive_path(&source, "gz");
            self.begin_prompt(
                PromptKind::CreateGzip(source),
                default.to_string_lossy().into_owned(),
            );
        }
    }

    fn create_tar_prompt(&mut self, gzip: bool) {
        if let Some(entry) = self.selected_entry() {
            let source = entry.path.clone();
            let extension = if gzip { "tar.gz" } else { "tar" };
            let default = archive_path(&source, extension);
            self.begin_prompt(
                PromptKind::CreateTar(source, gzip),
                default.to_string_lossy().into_owned(),
            );
        }
    }

    fn extract_prompt(&mut self) {
        let path = if let Some(inspection) = &self.inspection {
            PathBuf::from(&inspection.path)
        } else if let Some(entry) = self.selected_entry() {
            if entry.is_dir {
                return;
            }
            entry.path.clone()
        } else {
            return;
        };
        let default = path.with_extension("");
        self.begin_prompt(
            PromptKind::Extract(path),
            default.to_string_lossy().into_owned(),
        );
    }

    fn begin_editor_prompt(&mut self) -> Result<()> {
        let Some(entry) = self.selected_entry() else {
            return Err(anyhow!("Select a file first"));
        };
        if entry.is_dir {
            return Err(anyhow!(
                "Metadata editing is available for files, not folders"
            ));
        }
        let path = entry.path.clone();
        match self.editor_selected {
            0 => self.begin_prompt(
                PromptKind::SetTimestamp(path, TimestampField::Creation),
                String::new(),
            ),
            1 => self.begin_prompt(
                PromptKind::SetTimestamp(path, TimestampField::Modified),
                String::new(),
            ),
            2 => self.begin_prompt(
                PromptKind::SetTimestamp(path, TimestampField::Accessed),
                String::new(),
            ),
            3 => {
                let current = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.begin_prompt(PromptKind::Rename(path), current);
            }
            4 => {
                let readonly = std::fs::metadata(&path)?.permissions().readonly();
                self.begin_prompt(
                    PromptKind::SetReadonly(path),
                    if readonly { "n" } else { "y" }.to_string(),
                );
            }
            _ => {}
        }
        Ok(())
    }

    fn execute_command(&mut self, command: &str) -> Result<()> {
        let parsed = parse_command(command).map_err(|_| {
            anyhow!(if self.language.is_korean() {
                "알 수 없는 명령입니다. :help로 명령 목록을 확인하세요."
            } else {
                "Unknown command. Type :help to see available commands."
            })
        })?;
        match parsed {
            Command::Language(language) => {
                self.database.set_preference("language", language.code())?;
                self.language = language;
                self.status = if language.is_korean() {
                    "언어를 한국어로 변경했습니다. 다음 실행에도 유지됩니다.".to_string()
                } else {
                    "Language changed to English. This is saved for the next launch.".to_string()
                };
            }
            Command::Exit => self.should_quit = true,
            Command::Help => self.screen = Screen::Help,
            Command::Scan => self.scan_current_root()?,
            Command::Watch => self.start_watch()?,
            Command::Unwatch => self.stop_watch()?,
            Command::Backup => self.backup_database()?,
            Command::Restore => self.begin_prompt(PromptKind::RestoreDatabase, String::new()),
            Command::Integrity => {
                let result = self.database.integrity_check()?;
                self.status = if self.language.is_korean() {
                    format!("데이터베이스 무결성 검사: {result}")
                } else {
                    format!("SQLite integrity: {result}")
                };
            }
            Command::Search => self.begin_prompt(PromptKind::Search, String::new()),
            Command::Status => {
                let active_watchers = self
                    .watch_roots
                    .iter()
                    .filter(|root| root.watcher.is_some())
                    .count();
                let watch_summary = if self.language.is_korean() {
                    format!(
                        "{}개 활성 / {}개 등록",
                        active_watchers,
                        self.watch_roots.len()
                    )
                } else {
                    format!(
                        "{} active / {} registered",
                        active_watchers,
                        self.watch_roots.len()
                    )
                };
                self.status = if self.language.is_korean() {
                    format!(
                        "언어: 한국어 | 경로: {} | 항목: {} | 감시: {} | DB: {}",
                        self.current_dir.display(),
                        self.entries.len(),
                        watch_summary,
                        self.database.path().display()
                    )
                } else {
                    format!(
                        "Language: English | Path: {} | Items: {} | Watch: {} | DB: {}",
                        self.current_dir.display(),
                        self.entries.len(),
                        watch_summary,
                        self.database.path().display()
                    )
                };
            }
            Command::Refresh => {
                if self.screen == Screen::Drives {
                    self.show_drive_list()?;
                } else {
                    self.reload_directory()?;
                }
                self.status = if self.language.is_korean() {
                    format!("목록을 새로 고쳤습니다. 항목 {}개", self.entries.len())
                } else {
                    format!("Directory refreshed. {} item(s)", self.entries.len())
                };
            }
            Command::Version => {
                self.status = format!("Changeker {}", env!("CARGO_PKG_VERSION"));
            }
            Command::Inspect => self.inspect_selected()?,
            Command::History => self.show_history()?,
            Command::Undo => self.undo_selected()?,
            Command::SaveFolderSlot(slot) => self.save_folder_slot(slot)?,
            Command::JumpFolderSlot(slot) => self.jump_to_folder_slot(slot)?,
            Command::WatchAdd => self.add_watch_root()?,
            Command::WatchRemove => self.stop_watch()?,
            Command::WatchList => self.show_watch_roots(),
            Command::WatchNext => self.select_next_watch_root(1)?,
        }
        Ok(())
    }

    fn save_folder_slot(&mut self, slot: u8) -> Result<()> {
        self.database.set_folder_slot(slot, &self.current_dir)?;
        self.status = if self.language.is_korean() {
            format!("폴더 슬롯 {slot} 저장: {}", self.current_dir.display())
        } else {
            format!("Saved folder slot {slot}: {}", self.current_dir.display())
        };
        Ok(())
    }

    fn jump_to_folder_slot(&mut self, slot: u8) -> Result<()> {
        let Some(path) = self.database.folder_slot(slot)? else {
            return Err(anyhow!(
                "{}",
                language_text(
                    self.language,
                    "That folder slot is empty.",
                    "해당 폴더 슬롯은 비어 있습니다."
                )
            ));
        };
        let path = std::fs::canonicalize(&path)
            .with_context(|| format!("Cannot open bookmarked folder {}", path.display()))?;
        if !path.is_dir() {
            return Err(anyhow!(
                "Bookmarked path is not a folder: {}",
                path.display()
            ));
        }
        self.navigate_to(path)?;
        if self.prompt.is_none() {
            self.status = if self.language.is_korean() {
                format!("폴더 슬롯 {slot} 이동: {}", self.current_dir.display())
            } else {
                format!("Opened folder slot {slot}: {}", self.current_dir.display())
            };
        }
        Ok(())
    }

    fn undo_selected(&mut self) -> Result<()> {
        let selected_path = self
            .inspection
            .as_ref()
            .filter(|_| matches!(self.screen, Screen::Inspector | Screen::History))
            .map(|inspection| PathBuf::from(&inspection.path))
            .or_else(|| self.selected_entry().map(|entry| entry.path.clone()))
            .ok_or_else(|| anyhow!("Select a file first"))?;
        if selected_path.is_dir() {
            return Err(anyhow!("Select a file, not a folder"));
        }
        let Some(record) = self.database.latest_undoable_change(&selected_path)? else {
            self.status = language_text(
                self.language,
                "No recorded timestamp or read-only change can be undone for this file.",
                "이 파일에는 되돌릴 수 있는 시각 또는 읽기 전용 속성 변경이 없습니다.",
            )
            .to_string();
            return Ok(());
        };
        let path = selected_path.clone();
        if !path.is_file() {
            return Err(anyhow!("The file from the change record no longer exists"));
        }
        let (before, after) = if record.kind == "metadata_changed" {
            let field_name = record
                .before
                .get("field")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| anyhow!("Undo record has no timestamp field"))?;
            let field = match field_name {
                "creation time" => TimestampField::Creation,
                "last-write time" => TimestampField::Modified,
                "last-access time" => TimestampField::Accessed,
                _ => return Err(anyhow!("Undo record uses an unsupported field")),
            };
            let expected = record
                .after
                .get("value")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| anyhow!("Undo record has no after value"))?;
            let original = record
                .before
                .get("value")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| anyhow!("Undo record has no before value"))?;
            let current = timestamp_value(&path, field)?;
            if current != expected {
                return Err(anyhow!(
                    "Undo refused: the timestamp has changed since this event was recorded"
                ));
            }
            let restore = chrono::DateTime::parse_from_str(original, "%Y-%m-%d %H:%M:%S %:z")
                .context("Recorded timestamp cannot be parsed")?
                .with_timezone(&Local);
            operations::set_timestamp(&path, field, restore)?;
            let restored = timestamp_value(&path, field)?;
            if restored != original {
                return Err(anyhow!(
                    "The filesystem did not restore the recorded timestamp"
                ));
            }
            (
                serde_json::json!({"field": field.label(), "value": current}),
                serde_json::json!({"field": field.label(), "value": restored}),
            )
        } else {
            let expected = record
                .after
                .get("readonly")
                .and_then(serde_json::Value::as_bool)
                .ok_or_else(|| anyhow!("Undo record has no after value"))?;
            let original = record
                .before
                .get("readonly")
                .and_then(serde_json::Value::as_bool)
                .ok_or_else(|| anyhow!("Undo record has no before value"))?;
            let current = std::fs::metadata(&path)?.permissions().readonly();
            if current != expected {
                return Err(anyhow!(
                    "Undo refused: the read-only attribute has changed since this event was recorded"
                ));
            }
            operations::set_readonly(&path, original)?;
            let restored = std::fs::metadata(&path)?.permissions().readonly();
            if restored != original {
                return Err(anyhow!(
                    "The filesystem did not restore the read-only attribute"
                ));
            }
            (
                serde_json::json!({"readonly": current}),
                serde_json::json!({"readonly": restored}),
            )
        };
        self.database.observe(&path, "first_seen", "undo")?;
        self.database
            .complete_undo(&record, &path, &before, &after)?;
        if self.screen == Screen::History {
            self.history = self.database.history(&selected_path)?;
        }
        self.status = if self.language.is_korean() {
            format!("변경 이력을 되돌렸습니다: {}", path.display())
        } else {
            format!("Undid the recorded change: {}", path.display())
        };
        Ok(())
    }

    fn record_operation(
        &self,
        name: &str,
        path: &Path,
        status: &str,
        before: Option<&serde_json::Value>,
        after: Option<&serde_json::Value>,
    ) -> Result<()> {
        self.database
            .record_operation(name, path, status, before, after)
    }
}

fn perform_scan(
    database: &Database,
    root: &Path,
    purpose: ScanPurpose,
    sender: &Sender<BackgroundMessage>,
) -> Result<BackgroundJobResult> {
    let run_id = database.start_scan(root)?;
    let mut files = 0u64;
    let mut errors = 0u64;
    let source = match purpose {
        ScanPurpose::Manual => "scan",
        ScanPurpose::WatchBaseline => "watch_baseline",
    };
    for item in WalkDir::new(root).follow_links(false) {
        match item {
            Ok(item) if item.file_type().is_file() => {
                files += 1;
                let refresh_hash = database.needs_sha256_refresh(item.path());
                if database.observe(item.path(), "first_seen", source).is_err() {
                    errors += 1;
                } else {
                    match refresh_hash {
                        Ok(true) => {
                            if refresh_sha256(database, item.path()).is_err() {
                                errors += 1;
                            }
                        }
                        Ok(false) => {}
                        Err(_) => errors += 1,
                    }
                }
                if files.is_multiple_of(32) {
                    let _ = sender.send(BackgroundMessage::Progress(files));
                }
            }
            Ok(_) => {}
            Err(_) => errors += 1,
        }
    }
    database.finish_scan(
        run_id,
        files,
        errors,
        if errors == 0 { "complete" } else { "partial" },
    )?;
    let _ = sender.send(BackgroundMessage::Progress(files));
    Ok(BackgroundJobResult::Scan {
        root: root.to_path_buf(),
        files,
        errors,
        purpose,
    })
}

fn perform_search(
    database: &Database,
    root: &Path,
    query: &str,
    sender: &Sender<BackgroundMessage>,
) -> Result<(Vec<FileEntry>, u64, u64)> {
    let filter = SearchFilter::parse(query)?;
    let database_matches = match &filter.mode {
        SearchMode::Hash(fragment) => Some(database.paths_matching_hash(fragment)?),
        SearchMode::Event(fragment) => Some(database.paths_with_event(fragment)?),
        _ => None,
    };
    let mut results = Vec::new();
    let mut visited = 0u64;
    let mut errors = 0u64;
    for item in WalkDir::new(root).follow_links(false) {
        let item = match item {
            Ok(item) => item,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        if !item.file_type().is_file() {
            continue;
        }
        visited += 1;
        match FileEntry::from_path(item.path().to_path_buf()) {
            Ok(entry) => match filter.matches(&entry, database_matches.as_ref()) {
                Ok(true) => results.push(entry),
                Ok(false) => {}
                Err(_) => errors += 1,
            },
            Err(_) => errors += 1,
        }
        if visited.is_multiple_of(32) {
            let _ = sender.send(BackgroundMessage::Progress(visited));
        }
    }
    let _ = sender.send(BackgroundMessage::Progress(visited));
    Ok((results, visited, errors))
}

fn refresh_sha256(database: &Database, path: &Path) -> Result<bool> {
    let current = analysis::hash_sha256(path)?;
    let previous = database.save_hash(path, "SHA-256", &current)?;
    let changed = previous
        .as_deref()
        .is_some_and(|previous| previous != current);
    if let Some(previous) = previous.filter(|previous| previous != &current) {
        database.record_hash_change(path, &previous, &current)?;
    }
    Ok(changed)
}

fn parse_command(input: &str) -> Result<Command> {
    let normalized = input.trim().trim_start_matches(':');
    let mut parts = normalized.split_whitespace();
    let name = parts.next().unwrap_or_default().to_ascii_lowercase();
    let argument = parts.next().map(str::to_ascii_lowercase);
    if parts.next().is_some() {
        return Err(anyhow!("Unexpected extra command arguments"));
    }

    match (name.as_str(), argument.as_deref()) {
        ("lang", Some("ko")) => Ok(Command::Language(Language::Korean)),
        ("lang", Some("en")) => Ok(Command::Language(Language::English)),
        ("exit" | "quit" | "q", None) => Ok(Command::Exit),
        ("help" | "?", None) => Ok(Command::Help),
        ("scan", None) => Ok(Command::Scan),
        ("watch", None) => Ok(Command::Watch),
        ("unwatch", None) => Ok(Command::Unwatch),
        ("watch-add", None) => Ok(Command::WatchAdd),
        ("watch-remove", None) => Ok(Command::WatchRemove),
        ("watch-list", None) => Ok(Command::WatchList),
        ("watch-next", None) => Ok(Command::WatchNext),
        ("backup", None) => Ok(Command::Backup),
        ("restore", None) => Ok(Command::Restore),
        ("integrity", None) => Ok(Command::Integrity),
        ("search", None) => Ok(Command::Search),
        ("status", None) => Ok(Command::Status),
        ("refresh", None) => Ok(Command::Refresh),
        ("version", None) => Ok(Command::Version),
        ("inspect", None) => Ok(Command::Inspect),
        ("history", None) => Ok(Command::History),
        ("undo", None) => Ok(Command::Undo),
        ("mark", Some(slot)) => parse_folder_slot(slot).map(Command::SaveFolderSlot),
        ("slot", Some(slot)) => parse_folder_slot(slot).map(Command::JumpFolderSlot),
        ("", None) => Err(anyhow!("Empty command")),
        _ => Err(anyhow!("Unknown command")),
    }
}

fn parse_folder_slot(value: &str) -> Result<u8> {
    let slot = value
        .parse::<u8>()
        .context("Folder slot must be 1 through 5")?;
    if !(1..=5).contains(&slot) {
        return Err(anyhow!("Folder slot must be 1 through 5"));
    }
    Ok(slot)
}

fn language_text<'a>(language: Language, english: &'a str, korean: &'a str) -> &'a str {
    if language.is_korean() {
        korean
    } else {
        english
    }
}

pub fn format_error_for_language(language: Language, error: &anyhow::Error) -> String {
    let prefix = language_text(language, "Error", "오류");
    format!("{prefix}: {}", format_error_details(language, error))
}

fn format_error_details(language: Language, error: &anyhow::Error) -> String {
    if !language.is_korean() {
        return format!("{error:#}");
    }

    let mut translated = Vec::new();
    for cause in error.chain() {
        let detail = if let Some(io_error) = cause.downcast_ref::<std::io::Error>() {
            let description = match io_error.kind() {
                std::io::ErrorKind::NotFound => "파일 또는 경로를 찾을 수 없습니다",
                std::io::ErrorKind::PermissionDenied => "접근 권한이 없습니다",
                std::io::ErrorKind::AlreadyExists => "같은 이름의 파일이 이미 있습니다",
                std::io::ErrorKind::InvalidInput => "입력값이 올바르지 않습니다",
                std::io::ErrorKind::InvalidData => "파일 데이터가 손상되었거나 올바르지 않습니다",
                std::io::ErrorKind::TimedOut => "작업 시간이 초과되었습니다",
                std::io::ErrorKind::WouldBlock => "파일 또는 장치가 사용 중입니다",
                std::io::ErrorKind::Interrupted => "작업이 중단되었습니다",
                std::io::ErrorKind::Unsupported => "이 파일시스템 작업은 지원되지 않습니다",
                _ => "파일시스템 작업에 실패했습니다",
            };
            io_error
                .raw_os_error()
                .map(|code| format!("{description} (Windows 오류 코드 {code})"))
                .unwrap_or_else(|| description.to_string())
        } else if cause.downcast_ref::<rusqlite::Error>().is_some() {
            "데이터베이스 처리에 실패했습니다".to_string()
        } else if cause.downcast_ref::<zip::result::ZipError>().is_some() {
            "압축 파일을 읽거나 처리하지 못했습니다".to_string()
        } else if cause.downcast_ref::<notify::Error>().is_some() {
            "파일 감시를 시작하거나 변경 알림을 처리하지 못했습니다".to_string()
        } else if cause.downcast_ref::<serde_json::Error>().is_some() {
            "저장된 데이터 형식이 올바르지 않습니다".to_string()
        } else if let Some(message) = translate_error_message(&cause.to_string()) {
            message
        } else {
            continue;
        };
        if !translated.contains(&detail) {
            translated.push(detail);
        }
    }

    if translated.is_empty() {
        "작업 중 알 수 없는 오류가 발생했습니다".to_string()
    } else {
        translated.join(" — ")
    }
}

fn translate_error_message(message: &str) -> Option<String> {
    if message
        .trim_start()
        .chars()
        .next()
        .is_some_and(|character| ('가'..='힣').contains(&character))
    {
        return Some(message.to_string());
    }

    let exact = match message {
        "Cannot determine current directory" => "현재 폴더를 확인할 수 없습니다",
        "Windows Local AppData directory could not be located" => {
            "Windows 사용자 데이터 폴더를 찾을 수 없습니다"
        }
        "Database lock was poisoned" => "데이터베이스 잠금 상태가 손상되었습니다",
        "Database path has no parent" => "데이터베이스 폴더 경로가 올바르지 않습니다",
        "Cannot enumerate available Windows drives" => {
            "사용 가능한 Windows 드라이브를 확인할 수 없습니다"
        }
        "Another background operation is still running; wait for it to finish"
        | "Wait for the current background operation before adding a watch root" => {
            "백그라운드 작업이 끝난 뒤 다시 시도하세요"
        }
        "Folder slot must be between 1 and 5" | "Folder slot must be 1 through 5" => {
            "폴더 슬롯 번호는 1~5만 사용할 수 있습니다"
        }
        "The active database cannot be used as its own backup" => {
            "현재 사용 중인 데이터베이스를 백업 파일로 선택할 수 없습니다"
        }
        "Cannot determine GZIP output file name" => "GZIP 압축 해제 파일 이름을 확인할 수 없습니다",
        "Cannot create relative archive path" => "압축 파일의 상대 경로를 만들 수 없습니다",
        "Cannot create relative TAR path" => "TAR 파일의 상대 경로를 만들 수 없습니다",
        "Selected path has no parent directory" | "Source has no parent directory" => {
            "선택한 경로의 상위 폴더를 찾을 수 없습니다"
        }
        "Enter a valid file name without a path" => "경로가 아닌 올바른 파일 이름을 입력하세요",
        "A file or folder already exists with that name" => {
            "같은 이름의 파일이나 폴더가 이미 있습니다"
        }
        "Timestamp editing is only supported on Windows" => "시각 편집은 Windows에서만 지원됩니다",
        "GZIP compression accepts one file, not a folder" => {
            "GZIP은 폴더가 아닌 파일 하나만 압축할 수 있습니다"
        }
        "Unsupported archive type" => "지원하지 않는 압축 형식입니다",
        "Cannot create Windows filesystem watcher" => {
            "Windows 파일 감시 기능을 초기화할 수 없습니다"
        }
        "Extraction destination must be a regular directory" => {
            "압축 해제 대상은 일반 폴더여야 합니다"
        }
        "Choose a new or empty extraction directory; existing contents are left untouched" => {
            "새 폴더나 비어 있는 폴더를 선택하세요. 기존 파일은 변경하지 않았습니다"
        }
        "ZIP contains a symbolic link; extraction stopped" => {
            "ZIP에 심볼릭 링크가 있어 압축 해제를 중단했습니다"
        }
        "Archive entry escapes the extraction directory" => {
            "압축 항목이 해제 폴더 밖으로 나가므로 작업을 중단했습니다"
        }
        "File changed while it was being analyzed; retry the inspection" => {
            "분석 중 파일이 변경되었습니다. 다시 검사하세요"
        }
        "Enter a search term or filter" => "검색어 또는 검색 조건을 입력하세요",
        "Select a file first" => "먼저 파일을 선택하세요",
        "Select a file, not a folder" => "폴더가 아닌 파일을 선택하세요",
        "Metadata editing is available for files, not folders" => {
            "속성 편집은 폴더가 아닌 파일에서만 사용할 수 있습니다"
        }
        "Select an existing Changeker SQLite backup" => "Changeker SQLite 백업 파일을 선택하세요",
        "Database restore cancelled; type RESTORE exactly to confirm" => {
            "데이터베이스 복구를 취소했습니다. 계속하려면 RESTORE를 정확히 입력하세요"
        }
        "Enter y to enable read-only or n to disable it" => {
            "읽기 전용을 켜려면 y, 끄려면 n을 입력하세요"
        }
        "A folder is already being watched; press W to stop it" => {
            "이미 폴더를 감시 중입니다. W를 눌러 감시를 중지하세요"
        }
        "That local time is ambiguous or invalid" => {
            "입력한 현지 시각이 모호하거나 유효하지 않습니다"
        }
        "The file from the change record no longer exists" => {
            "변경 기록에 연결된 파일이 더 이상 존재하지 않습니다"
        }
        "Undo record has no timestamp field" => "되돌리기 기록에 시각 항목이 없습니다",
        "Undo record uses an unsupported field" => "되돌리기 기록에 지원되지 않는 항목이 있습니다",
        "Undo record has no after value" => "되돌리기 기록에 변경 후 값이 없습니다",
        "Undo record has no before value" => "되돌리기 기록에 변경 전 값이 없습니다",
        "Recorded timestamp cannot be parsed" => "기록된 시각 값을 해석할 수 없습니다",
        "The filesystem did not restore the recorded timestamp" => {
            "파일시스템이 기록된 시각을 복원하지 못했습니다"
        }
        "The filesystem did not restore the read-only attribute" => {
            "파일시스템이 읽기 전용 속성을 복원하지 못했습니다"
        }
        "Unexpected extra command arguments" => "명령에 불필요한 인수가 있습니다",
        "Empty command" => "명령을 입력하세요",
        "Unknown command" => "알 수 없는 명령입니다",
        "Invalid date" => "날짜 형식이 올바르지 않습니다",
        "Invalid size number" => "파일 크기 숫자가 올바르지 않습니다",
        _ => "",
    };
    if !exact.is_empty() {
        return Some(exact.to_string());
    }

    if let Some(path) = message.strip_prefix("Cannot open database ") {
        return Some(format!("데이터베이스를 열 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot open backup ") {
        return Some(format!("백업 파일을 열 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot open bookmarked folder ") {
        return Some(format!("북마크 폴더를 열 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot inspect ") {
        return Some(format!("검사할 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot list ") {
        return Some(format!("폴더 내용을 읽을 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot read metadata for ") {
        return Some(format!("파일 속성을 읽을 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot create ") {
        return Some(format!("폴더나 파일을 만들 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot watch ") {
        return Some(format!("폴더를 감시할 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot change read-only attribute for ") {
        return Some(format!("읽기 전용 속성을 변경할 수 없습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Cannot open ") {
        if let Some((path, _)) = path.split_once(" for timestamp editing") {
            return Some(format!("시각 편집을 위해 파일을 열 수 없습니다: {path}"));
        }
        return Some(format!("열 수 없습니다: {path}"));
    }
    if let Some(value) = message.strip_prefix("Cannot rename ") {
        if let Some((old_path, new_path)) = value.split_once(" to ") {
            return Some(format!("이름을 바꿀 수 없습니다: {old_path} → {new_path}"));
        }
    }
    if let Some(value) = message.strip_prefix("Cannot set ") {
        if let Some((field, path)) = value.split_once(" on ") {
            let field = match field {
                "creation time" => "생성 시각",
                "last-write time" => "수정 시각",
                "last-access time" => "접근 시각",
                other => other,
            };
            return Some(format!("{path}의 {field}을(를) 설정할 수 없습니다"));
        }
    }
    if let Some(path) = message.strip_prefix("Archive already exists: ") {
        return Some(format!("압축 파일이 이미 있습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Output already exists: ") {
        return Some(format!("출력 파일이 이미 있습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Refusing to overwrite ") {
        return Some(format!("기존 파일을 덮어쓰지 않습니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Unsafe ZIP entry path: ") {
        return Some(format!("안전하지 않은 ZIP 항목 경로입니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Unsafe TAR entry path: ") {
        return Some(format!("안전하지 않은 TAR 항목 경로입니다: {path}"));
    }
    if let Some(path) = message.strip_prefix("Refusing to extract through symbolic link ") {
        return Some(format!(
            "심볼릭 링크를 통한 압축 해제를 거부했습니다: {path}"
        ));
    }
    if message.starts_with("Use YYYY-MM-DD HH:MM:SS")
        || message.starts_with("Use the format YYYY-MM-DD HH:MM:SS")
    {
        return Some("시각은 YYYY-MM-DD HH:MM:SS 형식으로 입력하세요".to_string());
    }
    if message.starts_with("Use modified>YYYY-MM-DD") {
        return Some("modified>YYYY-MM-DD 형식으로 검색 날짜를 입력하세요".to_string());
    }
    if message.starts_with("Use B, KB, MB, GB, or TB") {
        return Some("크기 단위로 B, KB, MB, GB 또는 TB를 사용하세요".to_string());
    }
    if message.starts_with("Backup failed its integrity check: ") {
        return Some("백업 파일의 SQLite 무결성 검사에 실패했습니다".to_string());
    }
    if message.starts_with("Restored database failed its integrity check: ") {
        return Some("복원된 데이터베이스의 SQLite 무결성 검사에 실패했습니다".to_string());
    }
    if message.starts_with("SQLite integrity check failed: ") {
        return Some("SQLite 무결성 검사에 실패했습니다".to_string());
    }
    if message.starts_with("Bookmarked path is not a folder: ") {
        return Some(format!(
            "북마크 경로가 폴더가 아닙니다: {}",
            message.trim_start_matches("Bookmarked path is not a folder: ")
        ));
    }
    if message.starts_with("Undo refused: the timestamp has changed") {
        return Some("기록 후 시각이 변경되어 안전을 위해 되돌리기를 거부했습니다".to_string());
    }
    if message.starts_with("Undo refused: the read-only attribute has changed") {
        return Some(
            "기록 후 읽기 전용 속성이 변경되어 안전을 위해 되돌리기를 거부했습니다".to_string(),
        );
    }
    if message.starts_with("Archive has too many entries (maximum ") {
        let maximum = message
            .strip_prefix("Archive has too many entries (maximum ")
            .and_then(|value| value.strip_suffix(')'))
            .unwrap_or_default();
        return Some(format!(
            "압축 파일 내부 항목이 너무 많습니다 (최대 {maximum}개)"
        ));
    }
    if message.starts_with("Archive expands beyond the ") {
        let limit = message
            .strip_prefix("Archive expands beyond the ")
            .and_then(|value| value.strip_suffix(" byte safety limit"))
            .unwrap_or_default();
        return Some(format!(
            "압축 해제 용량이 안전 한도({limit}바이트)를 초과합니다"
        ));
    }
    if message.starts_with("GZIP stream expands beyond the ") {
        let limit = message
            .strip_prefix("GZIP stream expands beyond the ")
            .and_then(|value| value.strip_suffix(" byte safety limit"))
            .unwrap_or_default();
        return Some(format!(
            "GZIP 압축 해제 용량이 안전 한도({limit}바이트)를 초과합니다"
        ));
    }
    if message.starts_with("ZIP entry size did not match its directory: ") {
        return Some(format!(
            "ZIP 항목 크기 정보가 일치하지 않습니다: {}",
            message.trim_start_matches("ZIP entry size did not match its directory: ")
        ));
    }
    if message.starts_with("TAR entry size did not match its header: ") {
        return Some(format!(
            "TAR 항목 크기 정보가 일치하지 않습니다: {}",
            message.trim_start_matches("TAR entry size did not match its header: ")
        ));
    }
    None
}

pub fn timestamp_label(language: Language, field: TimestampField) -> &'static str {
    match (language, field) {
        (Language::Korean, TimestampField::Creation) => "생성 시각",
        (Language::Korean, TimestampField::Modified) => "수정 시각",
        (Language::Korean, TimestampField::Accessed) => "접근 시각",
        (_, field) => field.label(),
    }
}

fn timestamp_value(path: &Path, field: TimestampField) -> Result<String> {
    let metadata = std::fs::metadata(path)?;
    let time = match field {
        TimestampField::Creation => metadata.created()?,
        TimestampField::Modified => metadata.modified()?,
        TimestampField::Accessed => metadata.accessed()?,
    };
    Ok(chrono::DateTime::<Local>::from(time)
        .format("%Y-%m-%d %H:%M:%S %:z")
        .to_string())
}

fn parse_timestamp_input(
    path: &Path,
    field: TimestampField,
    input: &str,
) -> Result<chrono::DateTime<Local>> {
    match input.to_ascii_lowercase().as_str() {
        "n" | "now" => Ok(Local::now()),
        "m" if matches!(field, TimestampField::Creation) => Ok(chrono::DateTime::<Local>::from(
            std::fs::metadata(path)?.modified()?,
        )),
        "c" if matches!(field, TimestampField::Modified) => Ok(chrono::DateTime::<Local>::from(
            std::fs::metadata(path)?.created()?,
        )),
        _ => {
            let parsed = NaiveDateTime::parse_from_str(input, "%Y-%m-%d %H:%M:%S")
                .context("Use YYYY-MM-DD HH:MM:SS, N for now, or M/C to copy the other time")?;
            Local
                .from_local_datetime(&parsed)
                .single()
                .ok_or_else(|| anyhow!("That local time is ambiguous or invalid"))
        }
    }
}

fn archive_path(source: &Path, extension: &str) -> PathBuf {
    let mut name = source
        .file_name()
        .map(|value| value.to_os_string())
        .unwrap_or_default();
    name.push(format!(".{extension}"));
    source.with_file_name(name)
}

struct SearchFilter {
    query: String,
    mode: SearchMode,
}

#[derive(Clone)]
enum SearchMode {
    Name,
    Extension,
    FileType,
    SizeGreater(u64),
    SizeLess(u64),
    ModifiedAfter(i64),
    Hash(String),
    Mime(String),
    Archive(bool),
    Event(String),
}

impl SearchFilter {
    fn parse(query: &str) -> Result<Self> {
        let lower = query.to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("name:") {
            return Ok(Self {
                query: value.to_string(),
                mode: SearchMode::Name,
            });
        }
        if let Some(value) = lower.strip_prefix("ext:") {
            return Ok(Self {
                query: value.trim_start_matches('.').to_string(),
                mode: SearchMode::Extension,
            });
        }
        if let Some(value) = lower.strip_prefix("type:") {
            return Ok(Self {
                query: value.to_string(),
                mode: SearchMode::FileType,
            });
        }
        if let Some(value) = lower.strip_prefix("hash:") {
            if value.trim().is_empty() {
                return Err(anyhow!("Enter part of a previously recorded hash"));
            }
            return Ok(Self {
                query: value.trim().to_string(),
                mode: SearchMode::Hash(value.trim().to_string()),
            });
        }
        if let Some(value) = lower.strip_prefix("mime:") {
            if value.trim().is_empty() {
                return Err(anyhow!("Enter part of a MIME type"));
            }
            return Ok(Self {
                query: value.trim().to_string(),
                mode: SearchMode::Mime(value.trim().to_string()),
            });
        }
        if let Some(value) = lower.strip_prefix("archive:") {
            let archive = match value.trim() {
                "true" | "yes" | "1" => true,
                "false" | "no" | "0" => false,
                _ => return Err(anyhow!("Use archive:true or archive:false")),
            };
            return Ok(Self {
                query: value.trim().to_string(),
                mode: SearchMode::Archive(archive),
            });
        }
        if let Some(value) = lower.strip_prefix("event:") {
            if value.trim().is_empty() {
                return Err(anyhow!("Enter part of a recorded event type"));
            }
            return Ok(Self {
                query: value.trim().to_string(),
                mode: SearchMode::Event(value.trim().to_string()),
            });
        }
        if let Some(value) = lower.strip_prefix("size>") {
            return Ok(Self {
                query: value.to_string(),
                mode: SearchMode::SizeGreater(parse_size(value)?),
            });
        }
        if let Some(value) = lower.strip_prefix("size<") {
            return Ok(Self {
                query: value.to_string(),
                mode: SearchMode::SizeLess(parse_size(value)?),
            });
        }
        if let Some(value) = lower.strip_prefix("modified>") {
            let date = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .context("Use modified>YYYY-MM-DD")?
                .and_hms_opt(0, 0, 0)
                .context("Invalid date")?
                .and_utc()
                .timestamp_millis();
            return Ok(Self {
                query: value.to_string(),
                mode: SearchMode::ModifiedAfter(date),
            });
        }
        Ok(Self {
            query: lower,
            mode: SearchMode::Name,
        })
    }

    fn matches(
        &self,
        entry: &FileEntry,
        database_matches: Option<&std::collections::HashSet<String>>,
    ) -> Result<bool> {
        let matches = match &self.mode {
            SearchMode::Name => entry.name.to_ascii_lowercase().contains(&self.query),
            SearchMode::Extension => entry.extension == self.query,
            SearchMode::FileType => {
                let (format, mime, _) = analysis::detect_format(&entry.path)?;
                format.to_ascii_lowercase().contains(&self.query)
                    || mime.to_ascii_lowercase().contains(&self.query)
            }
            SearchMode::SizeGreater(size) => entry.size > *size,
            SearchMode::SizeLess(size) => entry.size < *size,
            SearchMode::ModifiedAfter(time) => entry
                .modified
                .map(|modified| modified.timestamp_millis() > *time)
                .unwrap_or(false),
            SearchMode::Hash(_) => {
                database_matches.is_some_and(|paths| paths.contains(&path_key(&entry.path)))
            }
            SearchMode::Mime(fragment) => {
                let (_, mime, _) = analysis::detect_format(&entry.path)?;
                mime.to_ascii_lowercase().contains(fragment)
            }
            SearchMode::Archive(wanted) => {
                let (format, _, _) = analysis::detect_format(&entry.path)?;
                analysis::is_archive(&entry.path, &format) == *wanted
            }
            SearchMode::Event(_) => {
                database_matches.is_some_and(|paths| paths.contains(&path_key(&entry.path)))
            }
        };
        Ok(matches)
    }
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn event_paths_touch_directory(paths: &[PathBuf], directory: &Path) -> bool {
    paths
        .iter()
        .any(|path| path == directory || path.parent() == Some(directory))
}

fn is_drive_root(path: &Path) -> bool {
    let path = path.to_string_lossy();
    let bytes = path.as_bytes();
    bytes.len() == 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

#[cfg(windows)]
fn system_drive_paths() -> Result<Vec<PathBuf>> {
    let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    if mask == 0 {
        return Err(std::io::Error::last_os_error())
            .context("Cannot enumerate available Windows drives");
    }
    Ok((0..26)
        .filter(|index| mask & (1u32 << *index) != 0)
        .map(|index| PathBuf::from(format!("{}:\\", char::from(b'A' + index))))
        .collect())
}

#[cfg(not(windows))]
fn system_drive_paths() -> Result<Vec<PathBuf>> {
    Ok(vec![PathBuf::from("/")])
}

fn is_sensitive_system_path(path: &Path) -> bool {
    let mut candidates = vec![path.to_path_buf()];
    if let Ok(canonical) = std::fs::canonicalize(path) {
        candidates.push(canonical);
    }

    let protected_roots = [
        "SystemRoot",
        "WINDIR",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
    ]
    .into_iter()
    .filter_map(std::env::var_os)
    .map(PathBuf::from)
    .collect::<Vec<_>>();
    if protected_roots.iter().any(|root| {
        candidates
            .iter()
            .any(|candidate| path_is_at_or_under(candidate, root))
    }) {
        return true;
    }

    candidates.iter().any(|candidate| {
        let normalized = windows_path_key(candidate);
        let is_protected_directory = normalized
            .get(3..)
            .filter(|_| normalized.as_bytes().get(1) == Some(&b':'))
            .is_some_and(|rest| {
                [
                    "windows",
                    "program files",
                    "program files (x86)",
                    "programdata",
                    "windowsapps",
                    "system volume information",
                ]
                .iter()
                .any(|root| rest == *root || rest.starts_with(&format!("{root}\\")))
            });
        if is_protected_directory {
            return true;
        }
        let Some(file_name) = candidate.file_name() else {
            return false;
        };
        let file_name = file_name.to_string_lossy().to_ascii_lowercase();
        let is_critical_file = matches!(
            file_name.as_str(),
            "bootmgr" | "boot.ini" | "ntldr" | "pagefile.sys" | "hiberfil.sys" | "swapfile.sys"
        );
        is_critical_file
            && candidate
                .parent()
                .is_some_and(|parent| windows_path_key(parent).ends_with(':'))
    })
}

fn path_is_at_or_under(path: &Path, root: &Path) -> bool {
    let path = windows_path_key(path);
    let root = windows_path_key(root);
    path == root || path.starts_with(&format!("{root}\\"))
}

fn windows_path_key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

fn parse_size(value: &str) -> Result<u64> {
    let value = value.trim();
    let split = value
        .find(|character: char| !character.is_ascii_digit() && character != '.')
        .unwrap_or(value.len());
    let number: f64 = value[..split].parse().context("Invalid size number")?;
    let unit = value[split..].trim();
    let multiplier = match unit {
        "" | "b" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0_f64.powi(2),
        "g" | "gb" | "gib" => 1024.0_f64.powi(3),
        "t" | "tb" | "tib" => 1024.0_f64.powi(4),
        _ => return Err(anyhow!("Use B, KB, MB, GB, or TB for size filters")),
    };
    Ok((number * multiplier).max(0.0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for_background(app: &mut App) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while app.background_rx.is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll_task();
        }
        assert!(app.background_rx.is_none(), "background job timed out");
    }

    #[test]
    fn parses_requested_and_additional_commands() {
        assert_eq!(
            parse_command(":lang ko").unwrap(),
            Command::Language(Language::Korean)
        );
        assert_eq!(
            parse_command("lang en").unwrap(),
            Command::Language(Language::English)
        );
        assert_eq!(parse_command(":exit").unwrap(), Command::Exit);
        assert_eq!(parse_command(":help").unwrap(), Command::Help);
        assert_eq!(parse_command(":status").unwrap(), Command::Status);
        assert_eq!(parse_command(":refresh").unwrap(), Command::Refresh);
        assert_eq!(parse_command(":version").unwrap(), Command::Version);
        assert_eq!(parse_command(":inspect").unwrap(), Command::Inspect);
        assert_eq!(parse_command(":history").unwrap(), Command::History);
        assert_eq!(parse_command(":undo").unwrap(), Command::Undo);
        assert_eq!(parse_command(":watch-add").unwrap(), Command::WatchAdd);
        assert_eq!(
            parse_command(":watch-remove").unwrap(),
            Command::WatchRemove
        );
        assert_eq!(parse_command(":watch-list").unwrap(), Command::WatchList);
        assert_eq!(parse_command(":watch-next").unwrap(), Command::WatchNext);
        assert_eq!(
            parse_command(":mark 3").unwrap(),
            Command::SaveFolderSlot(3)
        );
        assert_eq!(
            parse_command(":slot 2").unwrap(),
            Command::JumpFolderSlot(2)
        );
    }

    #[test]
    fn rejects_invalid_language_and_extra_arguments() {
        assert!(parse_command(":lang jp").is_err());
        assert!(parse_command(":exit now").is_err());
        assert!(parse_command(":mark 0").is_err());
        assert!(parse_command(":slot 6").is_err());
    }

    #[test]
    fn korean_is_the_default_language_until_a_preference_is_saved() {
        assert_eq!(Language::from_preference(None), Language::Korean);
        assert_eq!(Language::from_preference(Some("ko")), Language::Korean);
        assert_eq!(Language::from_preference(Some("en")), Language::English);
    }

    #[test]
    fn language_commands_change_and_persist_the_ui_language() {
        let root = std::env::temp_dir().join(format!(
            "changeker-language-command-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let database = Database::open_at(root.join("settings.sqlite3")).unwrap();
        let mut app = App {
            database,
            language: Language::English,
            screen: Screen::Browse,
            current_dir: root.clone(),
            entries: Vec::new(),
            search_results: Vec::new(),
            selected: 0,
            editor_selected: 0,
            inspection: None,
            history: Vec::new(),
            prompt: None,
            status: String::new(),
            should_quit: false,
            watch_roots: Vec::new(),
            active_watch_root: None,
            watch_list_selected: 0,
            pending_rename: None,
            detail_scroll: 0,
            list_scroll: 0,
            loading: None,
            background_rx: None,
        };

        app.execute_command(":lang ko").unwrap();
        assert_eq!(app.language, Language::Korean);
        assert_eq!(
            app.database.preference("language").unwrap().as_deref(),
            Some("ko")
        );
        app.execute_command("lang en").unwrap();
        assert_eq!(app.language, Language::English);
        assert_eq!(
            app.database.preference("language").unwrap().as_deref(),
            Some("en")
        );

        drop(app);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn parses_size_and_extension_search_filters() {
        assert_eq!(parse_size("10mb").unwrap(), 10 * 1024 * 1024);
        assert_eq!(parse_size("2gb").unwrap(), 2 * 1024 * 1024 * 1024);
        assert!(parse_size("nope").is_err());
        assert!(matches!(
            SearchFilter::parse("ext:.png").unwrap().mode,
            SearchMode::Extension
        ));
        assert!(matches!(
            SearchFilter::parse("size>1gb").unwrap().mode,
            SearchMode::SizeGreater(_)
        ));
        assert!(matches!(
            SearchFilter::parse("hash:AB12").unwrap().mode,
            SearchMode::Hash(ref value) if value == "ab12"
        ));
        assert!(matches!(
            SearchFilter::parse("mime:image/").unwrap().mode,
            SearchMode::Mime(ref value) if value == "image/"
        ));
        assert!(matches!(
            SearchFilter::parse("archive:false").unwrap().mode,
            SearchMode::Archive(false)
        ));
        assert!(matches!(
            SearchFilter::parse("event:hash_changed").unwrap().mode,
            SearchMode::Event(ref value) if value == "hash_changed"
        ));
        assert!(SearchFilter::parse("archive:sometimes").is_err());
        assert!(SearchFilter::parse("hash:").is_err());
    }

    #[test]
    fn records_sha256_change_events_after_a_baseline_hash() {
        let root = std::env::temp_dir().join(format!(
            "changeker-hash-change-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("sample.txt");
        std::fs::write(&path, "original").unwrap();
        let database = Database::open_at(root.join("history.sqlite3")).unwrap();
        let app = App {
            database,
            language: Language::English,
            screen: Screen::Browse,
            current_dir: root.clone(),
            entries: Vec::new(),
            search_results: Vec::new(),
            selected: 0,
            editor_selected: 0,
            inspection: None,
            history: Vec::new(),
            prompt: None,
            status: String::new(),
            should_quit: false,
            watch_roots: Vec::new(),
            active_watch_root: None,
            watch_list_selected: 0,
            pending_rename: None,
            detail_scroll: 0,
            list_scroll: 0,
            loading: None,
            background_rx: None,
        };

        assert!(!app.refresh_sha256(&path).unwrap());
        std::fs::write(&path, "changed content").unwrap();
        assert!(app.refresh_sha256(&path).unwrap());
        let history = app.database.history(&path).unwrap();
        assert!(history.iter().any(|event| event.kind == "hash_changed"));

        drop(app);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn long_search_runs_in_background_and_publishes_loading_state() {
        let root = std::env::temp_dir().join(format!(
            "changeker-background-search-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("needle.txt"), "match").unwrap();
        let database = Database::open_at(root.join("search.sqlite3")).unwrap();
        let mut app = App {
            database,
            language: Language::English,
            screen: Screen::Browse,
            current_dir: root.clone(),
            entries: Vec::new(),
            search_results: Vec::new(),
            selected: 0,
            editor_selected: 0,
            inspection: None,
            history: Vec::new(),
            prompt: None,
            status: String::new(),
            should_quit: false,
            watch_roots: Vec::new(),
            active_watch_root: None,
            watch_list_selected: 0,
            pending_rename: None,
            detail_scroll: 0,
            list_scroll: 0,
            loading: None,
            background_rx: None,
        };

        app.execute_search("needle").unwrap();
        assert!(app.loading.is_some());
        wait_for_background(&mut app);
        assert_eq!(app.screen, Screen::Search);
        assert_eq!(app.search_results.len(), 1);
        assert_eq!(app.search_results[0].name, "needle.txt");

        drop(app);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scans_and_inspects_run_as_background_tasks() {
        let root = std::env::temp_dir().join(format!(
            "changeker-background-scan-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let data_dir = root.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let file_path = data_dir.join("sample.txt");
        std::fs::write(&file_path, "content").unwrap();
        let database = Database::open_at(root.join("state.sqlite3")).unwrap();
        let mut app = App {
            database,
            language: Language::English,
            screen: Screen::Browse,
            current_dir: data_dir,
            entries: Vec::new(),
            search_results: Vec::new(),
            selected: 0,
            editor_selected: 0,
            inspection: None,
            history: Vec::new(),
            prompt: None,
            status: String::new(),
            should_quit: false,
            watch_roots: Vec::new(),
            active_watch_root: None,
            watch_list_selected: 0,
            pending_rename: None,
            detail_scroll: 0,
            list_scroll: 0,
            loading: None,
            background_rx: None,
        };

        app.scan_current_root().unwrap();
        assert!(app.loading.is_some());
        wait_for_background(&mut app);
        assert!(app
            .database
            .history(&file_path)
            .unwrap()
            .iter()
            .any(|event| event.kind == "first_seen"));

        app.inspect_path(&file_path).unwrap();
        assert!(app.loading.is_some());
        wait_for_background(&mut app);
        assert_eq!(app.screen, Screen::Inspector);
        assert!(app.inspection.is_some());

        drop(app);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn archive_operations_run_in_background_and_record_history() {
        let root = std::env::temp_dir().join(format!(
            "changeker-background-archive-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let data_dir = root.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let source = data_dir.join("sample.txt");
        let destination = data_dir.join("sample.zip");
        std::fs::write(&source, "archive me").unwrap();
        let database = Database::open_at(root.join("state.sqlite3")).unwrap();
        let mut app = App {
            database,
            language: Language::English,
            screen: Screen::Browse,
            current_dir: data_dir,
            entries: Vec::new(),
            search_results: Vec::new(),
            selected: 0,
            editor_selected: 0,
            inspection: None,
            history: Vec::new(),
            prompt: None,
            status: String::new(),
            should_quit: false,
            watch_roots: Vec::new(),
            active_watch_root: None,
            watch_list_selected: 0,
            pending_rename: None,
            detail_scroll: 0,
            list_scroll: 0,
            loading: None,
            background_rx: None,
        };

        app.start_file_operation(FileOperationKind::Zip, source, destination.clone())
            .unwrap();
        assert!(app.loading.is_some());
        wait_for_background(&mut app);

        assert!(destination.is_file());
        assert!(app.entries.iter().any(|entry| entry.path == destination));
        assert!(app
            .database
            .history(&destination)
            .unwrap()
            .iter()
            .any(|event| event.kind == "compressed"));

        drop(app);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn drive_roots_and_sensitive_windows_paths_are_detected() {
        assert!(is_drive_root(Path::new("C:\\")));
        assert!(!is_drive_root(Path::new("C:\\Users\\Public")));

        #[cfg(windows)]
        {
            assert!(!system_drive_paths().unwrap().is_empty());
            let windows_dir = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
            let protected_path = windows_dir.join("System32");
            assert!(is_sensitive_system_path(&protected_path));
        }
    }

    #[cfg(windows)]
    #[test]
    fn drive_parent_opens_drive_picker_and_system_inspection_requires_confirmation() {
        let root = std::env::temp_dir().join(format!(
            "changeker-drive-picker-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let database = Database::open_at(root.join("picker.sqlite3")).unwrap();
        let mut app = App {
            database,
            language: Language::English,
            screen: Screen::Browse,
            current_dir: PathBuf::from("C:\\"),
            entries: Vec::new(),
            search_results: Vec::new(),
            selected: 0,
            editor_selected: 0,
            inspection: None,
            history: Vec::new(),
            prompt: None,
            status: String::new(),
            should_quit: false,
            watch_roots: Vec::new(),
            active_watch_root: None,
            watch_list_selected: 0,
            pending_rename: None,
            detail_scroll: 0,
            list_scroll: 0,
            loading: None,
            background_rx: None,
        };
        app.go_parent().unwrap();
        assert_eq!(app.screen, Screen::Drives);
        assert!(!app.entries.is_empty());

        let system_file = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("kernel32.dll");
        app.inspect_path(&system_file).unwrap();
        assert!(matches!(
            app.prompt.as_ref().map(|prompt| &prompt.kind),
            Some(PromptKind::ConfirmSensitivePath {
                action: SensitivePathAction::Inspect,
                ..
            })
        ));
        drop(app);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn timestamp_shortcuts_resolve_now_and_copy_the_other_time() {
        let root = std::env::temp_dir().join(format!(
            "changeker-timestamp-shortcuts-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let file_path = root.join("sample.txt");
        std::fs::write(&file_path, "sample").unwrap();
        let metadata = std::fs::metadata(&file_path).unwrap();
        let modified = chrono::DateTime::<Local>::from(metadata.modified().unwrap());
        let created = chrono::DateTime::<Local>::from(metadata.created().unwrap());

        assert_eq!(
            parse_timestamp_input(&file_path, TimestampField::Creation, "M")
                .unwrap()
                .timestamp_millis(),
            modified.timestamp_millis()
        );
        assert_eq!(
            parse_timestamp_input(&file_path, TimestampField::Modified, "C")
                .unwrap()
                .timestamp_millis(),
            created.timestamp_millis()
        );
        assert!(parse_timestamp_input(&file_path, TimestampField::Accessed, "M").is_err());
        assert!(parse_timestamp_input(&file_path, TimestampField::Creation, "N").is_ok());

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn errors_are_localized_without_losing_filesystem_context() {
        let error = anyhow!(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            .context("Cannot open D:\\자료\\sample.txt");
        let korean = format_error_for_language(Language::Korean, &error);
        assert!(korean.contains("접근 권한이 없습니다"));
        assert!(korean.contains("D:\\자료\\sample.txt"));
        assert!(!korean.contains("Cannot open"));
        assert!(!korean.contains("Permission denied"));
        assert!(format_error_for_language(Language::English, &error).contains("Cannot open"));

        let unknown = format_error_for_language(Language::Korean, &anyhow!("unknown internal"));
        assert!(unknown.contains("알 수 없는 오류"));
        assert!(!unknown.contains("unknown internal"));
    }
}
