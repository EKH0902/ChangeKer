use crate::{
    app::{App, Language, PromptKind, Screen, SensitivePathAction},
    database::HistoryItem,
    model::format_size,
};
use chrono::{DateTime, Local, Utc};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};

const BG: Color = Color::Rgb(17, 20, 27);
const PANEL: Color = Color::Rgb(23, 28, 37);
const BORDER: Color = Color::Rgb(61, 72, 91);
const TEXT: Color = Color::Rgb(207, 215, 228);
const MUTED: Color = Color::Rgb(135, 148, 169);
const ACCENT: Color = Color::Rgb(111, 190, 255);
const WARNING: Color = Color::Rgb(242, 190, 99);

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    frame.render_widget(
        Block::default().style(Style::default().bg(BG)),
        frame.area(),
    );
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(2),
        ])
        .split(frame.area());

    draw_header(frame, rows[0], app);
    match app.screen {
        Screen::Browse | Screen::Drives | Screen::Search => draw_browser(frame, rows[1], app),
        Screen::Inspector => draw_inspector(frame, rows[1], app),
        Screen::History => draw_history(frame, rows[1], app),
        Screen::Editor => draw_editor(frame, rows[1], app),
        Screen::Help => draw_help(frame, rows[1], app),
        Screen::Watches => draw_watches(frame, rows[1], app),
    }
    draw_footer(frame, rows[2], app);
    if let Some(prompt) = &app.prompt {
        draw_prompt(frame, prompt, app);
    }
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let mode = match app.screen {
        Screen::Browse => localized(app, "Browse", "탐색"),
        Screen::Drives => localized(app, "Drives", "드라이브"),
        Screen::Search => localized(app, "Search", "검색"),
        Screen::Inspector => localized(app, "Inspector", "파일 정보"),
        Screen::History => localized(app, "History", "변경 이력"),
        Screen::Editor => localized(app, "Metadata Editor", "속성 편집"),
        Screen::Help => localized(app, "Help", "도움말"),
        Screen::Watches => localized(app, "Watch roots", "감시 루트"),
    };
    let title = Line::from(vec![
        Span::styled(
            " CHANGEKER ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {mode} "), Style::default().fg(WARNING)),
        Span::styled(
            truncate(
                &app.current_dir.to_string_lossy(),
                area.width.saturating_sub(25) as usize,
            ),
            Style::default().fg(MUTED),
        ),
    ]);
    let block = Block::default()
        .borders(Borders::BOTTOM)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL));
    frame.render_widget(Paragraph::new(title).block(block), area);
}

fn draw_browser(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let entries = app.visible_entries();
    if area.width >= 88 {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
            .split(area);
        draw_file_list(frame, columns[0], app, entries);
        draw_file_details(frame, columns[1], app);
    } else {
        let panes = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(2), Constraint::Length(4)])
            .split(area);
        draw_file_list(frame, panes[0], app, entries);
        draw_file_details(frame, panes[1], app);
    }
}

fn draw_file_list(
    frame: &mut Frame<'_>,
    area: Rect,
    app: &App,
    entries: &[crate::model::FileEntry],
) {
    let width = area.width.saturating_sub(5) as usize;
    let items = entries
        .iter()
        .map(|entry| {
            let marker = if entry.is_dir { "▸ " } else { "  " };
            let size = if entry.is_dir {
                String::new()
            } else {
                format!("{:>9}  ", format_size(entry.size))
            };
            let modified = entry
                .modified
                .map(|date| date.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default();
            let suffix = if area.width > 90 {
                format!("  {modified}")
            } else {
                String::new()
            };
            let name_width = width.saturating_sub(size.len() + suffix.len() + marker.len());
            let color = if entry.is_dir { ACCENT } else { TEXT };
            ListItem::new(Line::from(vec![
                Span::styled(marker, Style::default().fg(ACCENT)),
                Span::styled(size, Style::default().fg(MUTED)),
                Span::styled(
                    truncate(&entry.name, name_width),
                    Style::default().fg(color),
                ),
                Span::styled(suffix, Style::default().fg(MUTED)),
            ]))
            .style(Style::default().bg(PANEL))
        })
        .collect::<Vec<_>>();
    let title = if app.screen == Screen::Search {
        format!(
            " {}: {} ",
            localized(app, "Results", "검색 결과"),
            entries.len()
        )
    } else if app.screen == Screen::Drives {
        format!(
            " {} ",
            localized(app, "Available drives", "사용 가능한 드라이브")
        )
    } else {
        format!(" {}: {} ", localized(app, "Files", "항목"), entries.len())
    };
    let list = List::new(items)
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER))
                .style(Style::default().bg(PANEL)),
        )
        .highlight_style(
            Style::default()
                .fg(Color::White)
                .bg(Color::Rgb(39, 61, 83))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    let mut state = ListState::default();
    if !entries.is_empty() {
        state.select(Some(app.selected.min(entries.len() - 1)));
    }
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_file_details(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let lines = if let Some(entry) = app.selected_entry() {
        vec![
            Line::from(Span::styled(
                truncate(&entry.name, area.width.saturating_sub(4) as usize),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
            Line::from(format!(
                "{}: {}",
                localized(app, "Type", "종류"),
                if entry.is_dir {
                    localized(app, "Folder", "폴더")
                } else {
                    &entry.extension
                }
            )),
            Line::from(format!(
                "{}: {}",
                localized(app, "Size", "크기"),
                if entry.is_dir {
                    "—".to_string()
                } else {
                    format_size(entry.size)
                }
            )),
            Line::from(format!(
                "{}: {}",
                localized(app, "Attributes", "속성"),
                entry.attributes
            )),
            Line::from(format!(
                "{}: {}",
                localized(app, "Modified", "수정"),
                entry
                    .modified
                    .map(|date| date.format("%F %T").to_string())
                    .unwrap_or_else(|| localized(app, "Unavailable", "확인 불가").to_string())
            )),
            Line::from(Span::styled(
                truncate(
                    &entry.path.to_string_lossy(),
                    area.width.saturating_sub(4) as usize,
                ),
                Style::default().fg(MUTED),
            )),
        ]
    } else {
        vec![
            Line::from(Span::styled(
                localized(app, "No selection", "선택된 항목 없음"),
                Style::default().fg(MUTED),
            )),
            Line::from(""),
            Line::from(localized(
                app,
                "Use / to search this folder tree.",
                "/ 를 눌러 현재 폴더를 검색하세요.",
            )),
            Line::from(localized(
                app,
                "Press ? for keyboard help.",
                "? 를 눌러 키 도움말을 여세요.",
            )),
        ]
    };
    let block = Block::default()
        .title(format!(" {} ", localized(app, "Selected", "선택 항목")))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL));
    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: true })
            .scroll((app.detail_scroll, 0)),
        area,
    );
}

fn draw_inspector(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let Some(info) = app.inspection.as_ref() else {
        frame.render_widget(
            Paragraph::new(localized(
                app,
                "No file is selected.",
                "선택된 파일이 없습니다.",
            )),
            area,
        );
        return;
    };
    let mut lines = vec![
        Line::from(vec![Span::styled(
            localized(app, "File", "파일"),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )]),
        Line::from(info.path.clone()),
        Line::from(format!(
            "{}: {} ({} bytes)",
            localized(app, "Size", "크기"),
            format_size(info.size),
            info.size
        )),
        Line::from(format!(
            "{}: {}",
            localized(app, "Detected format", "판별 형식"),
            info.format
        )),
        Line::from(format!(
            "{}: {}",
            localized(app, "MIME", "MIME 유형"),
            info.mime
        )),
        Line::from(format!(
            "{}: .{}  |  {}: {}",
            localized(app, "Extension", "확장자"),
            info.extension,
            localized(app, "Signature match", "시그니처 일치"),
            localized_match(app, &info.extension_match)
        )),
        Line::from(format!(
            "{}: {}",
            localized(app, "Attributes", "속성"),
            info.attributes
        )),
        Line::from(""),
        Line::from(vec![Span::styled(
            localized(app, "Timestamps", "시간 정보"),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )]),
        Line::from(format!(
            "{}:  {}",
            localized(app, "Created", "생성"),
            info.created
        )),
        Line::from(format!(
            "{}: {}",
            localized(app, "Modified", "수정"),
            info.modified
        )),
        Line::from(format!(
            "{}: {}",
            localized(app, "Accessed", "접근"),
            info.accessed
        )),
        Line::from(""),
        Line::from(vec![Span::styled(
            localized(app, "Integrity hashes", "무결성 해시"),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )]),
    ];
    for hash in &info.hashes {
        let compare = match &hash.previous {
            Some(previous) if previous == &hash.value => localized(app, "unchanged", "변경 없음"),
            Some(_) => localized(app, "CHANGED", "변경됨"),
            None => localized(app, "first recorded hash", "최초 기록"),
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("{}: ", hash.algorithm),
                Style::default().fg(WARNING),
            ),
            Span::raw(hash.value.clone()),
            Span::styled(format!("  [{compare}]"), Style::default().fg(MUTED)),
        ]));
    }
    if let Some(archive) = &info.archive {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![Span::styled(
            format!(
                "{} {} ({}{})",
                archive.format,
                localized(app, "contents", "내부 항목"),
                archive.total_entries,
                localized(app, " entries", "개")
            ),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )]));
        lines.push(Line::from(format!(
            "{}: {} {} / {} {}{}",
            localized(app, "Sizes", "크기"),
            format_size(archive.compressed_bytes),
            localized(app, "compressed", "압축"),
            format_size(archive.uncompressed_bytes),
            localized(app, "uncompressed", "압축 해제"),
            archive
                .ratio
                .map(|ratio| format!("  |  {ratio:.1}% saved"))
                .unwrap_or_default()
        )));
        for entry in &archive.entries {
            lines.push(Line::from(format!(
                "{} {} ({})",
                if entry.is_directory {
                    "[DIR]"
                } else {
                    "      "
                },
                entry.name,
                format_size(entry.uncompressed_bytes)
            )));
        }
        if archive.truncated {
            lines.push(Line::from(Span::styled(
                localized(
                    app,
                    "Entry list or decompression preview was capped for safety.",
                    "안전을 위해 표시 가능한 내부 항목 수와 미리보기 크기를 제한했습니다.",
                ),
                Style::default().fg(WARNING),
            )));
        }
    }
    let block = Block::default()
        .title(format!(
            " {}  ·  H {}  ·  E {}  ·  X {}  ·  Esc {} ",
            localized(app, "Inspector", "파일 정보"),
            localized(app, "history", "이력"),
            localized(app, "edit", "편집"),
            localized(app, "extract", "압축 해제"),
            localized(app, "back", "뒤로")
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL));
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false })
            .scroll((0, 0)),
        area,
    );
}

fn draw_history(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let lines = if app.history.is_empty() {
        vec![Line::from(Span::styled(
            localized(
                app,
                "No Changeker history for this file yet. History starts when the file is first observed.",
                "이 파일의 Changeker 이력이 없습니다. 파일을 처음 관측한 시점부터 이력을 기록합니다.",
            ),
            Style::default().fg(WARNING),
        ))]
    } else {
        app.history
            .iter()
            .map(|item| history_line(item, app.language))
            .collect()
    };
    let block = Block::default()
        .title(format!(
            " {}  ·  U {}  ·  ↑/↓ {}  ·  Esc {} ",
            localized(app, "History", "변경 이력"),
            localized(app, "undo latest", "최근 변경 되돌리기"),
            localized(app, "scroll", "스크롤"),
            localized(app, "back", "뒤로")
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL));
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false })
            .scroll((app.detail_scroll, 0)),
        area,
    );
}

fn history_line(item: &HistoryItem, language: Language) -> Line<'static> {
    let date = DateTime::<Utc>::from_timestamp_millis(item.time_ms)
        .map(|date| {
            date.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| {
            localized_language(language, "unknown time", "알 수 없는 시간").to_string()
        });
    let paths = item
        .old_path
        .as_ref()
        .map(|old| format!("{old} → {}", item.path))
        .unwrap_or_else(|| item.path.clone());
    let details = if item.details.is_empty() {
        String::new()
    } else {
        format!(" — {}", item.details)
    };
    let mut spans = vec![
        Span::styled(format!("{date}  "), Style::default().fg(MUTED)),
        Span::styled(
            format!("{:<24}", localized_event_kind(language, &item.kind)),
            Style::default().fg(WARNING),
        ),
        Span::raw(paths),
        Span::styled(details, Style::default().fg(MUTED)),
    ];
    if let Some(before) = &item.before_json {
        spans.push(Span::styled(
            format!(
                "  {}={before}",
                localized_language(language, "before", "변경 전")
            ),
            Style::default().fg(MUTED),
        ));
    }
    if let Some(after) = &item.after_json {
        spans.push(Span::styled(
            format!(
                "  {}={after}",
                localized_language(language, "after", "변경 후")
            ),
            Style::default().fg(MUTED),
        ));
    }
    if item.undone {
        spans.push(Span::styled(
            format!("  [{}]", localized_language(language, "undone", "되돌림")),
            Style::default().fg(Color::Green),
        ));
    }
    Line::from(spans)
}

fn localized_event_kind(language: Language, value: &str) -> &str {
    if !language.is_korean() {
        return value;
    }
    match value {
        "first_seen" => "최초 관측",
        "created" => "생성",
        "content_or_metadata_changed" => "내용/속성 변경",
        "metadata_changed" => "속성 변경",
        "moved" => "이동",
        "renamed" => "이름 변경",
        "deleted" => "삭제",
        "deleted_or_moved" => "삭제 또는 이동",
        "watch_started" => "감시 시작",
        "watch_stopped" => "감시 중지",
        "hash_compared" => "해시 비교",
        "compressed" => "압축",
        "decompressed" => "압축 해제",
        "permissions_changed" => "권한 변경",
        "undo_applied" => "되돌리기",
        "database_restored" => "DB 복구",
        other => other,
    }
}

fn draw_editor(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let labels = if app.language.is_korean() {
        [
            "생성 시각 변경",
            "수정 시각 변경",
            "접근 시각 변경",
            "파일 이름 변경",
            "읽기 전용 속성 전환",
        ]
    } else {
        [
            "Set creation time",
            "Set last-write time",
            "Set last-access time",
            "Rename file",
            "Toggle read-only attribute",
        ]
    };
    let lines = labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let style = if index == app.editor_selected {
                Style::default()
                    .fg(Color::White)
                    .bg(Color::Rgb(39, 61, 83))
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(TEXT)
            };
            Line::from(Span::styled(format!("{}  {}", index + 1, label), style))
        })
        .collect::<Vec<_>>();
    let block = Block::default()
        .title(format!(
            " {}  ·  Enter {}  ·  Esc {} ",
            localized(app, "Metadata Editor", "속성 편집"),
            localized(app, "select", "선택"),
            localized(app, "back", "뒤로")
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_help(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = if app.language.is_korean() {
        vec![
            "이동",
            "↑/↓ 또는 j/k  항목 선택     Enter  폴더 열기 / 파일 검사",
            "Backspace   상위 폴더     Tab   선택 항목 정보 스크롤",
            "드라이브 루트에서 Backspace   드라이브 목록  ·  Enter 선택",
            "g           검색·감시 루트 경로 지정",
            "]/[         다음/이전 감시 루트 전환",
            "",
            "분석 및 관리",
            "/           이름·확장자·형식·크기·수정 날짜 검색",
            "i           실제 형식 확인 및 MD5/SHA 해시 계산",
            "h           변경 이력     e  파일 속성 편집",
            "u           최근 날짜/읽기 전용 변경 되돌리기",
            "s           현재 경로 인덱싱     w/W  감시 시작/중지",
            "c/z/t/T/x   ZIP/GZIP/TAR/TAR.GZ 압축 및 압축 해제",
            "b/r         DB 백업/복구     :integrity  DB 무결성 확인",
            "",
            "명령 팔레트 (:를 누른 뒤 명령 입력)",
            ":lang ko / :lang en   UI 언어 변경(다음 실행에도 저장)",
            ":exit                  프로그램 종료",
            ":help                  도움말",
            ":status                경로·항목 수·감시·언어 상태",
            ":refresh               파일 목록 새로 고침",
            ":version               버전 확인",
            ":inspect / :history    선택 파일 검사 / 이력",
            ":undo                  선택 파일의 최근 변경 되돌리기",
            ":mark 1 / :slot 1      현재 폴더를 슬롯에 저장 / 슬롯 폴더로 이동",
            ":scan / :watch / :unwatch / :backup  인덱싱·감시·백업",
            ":watch-add / :watch-remove / :watch-list / :watch-next  감시 루트 관리",
            "감시 목록: :watch-list, ↑/↓ 선택, Enter 이동, d 제거",
            "검색 필터: hash:<부분값> / mime:<문자열> / archive:true|false / event:<종류>",
            "",
            "안내",
            "이력은 최초 관측 시점부터 기록하며 과거 파일 내용은 저장하지 않습니다.",
            "압축 해제는 경로 탈출·링크·덮어쓰기를 거부합니다.",
            "스캔·검색·Inspector 분석 중 하단에 흰색 로딩 표시가 나타납니다.",
            "Windows 중요 경로는 YES 확인 후 탐색·검사할 수 있습니다.",
            "",
            "Esc 또는 ?  뒤로",
        ]
    } else {
        vec![
            "Navigation",
            "↑/↓ or j/k  Select item     Enter  Open folder / inspect file",
            "Backspace   Parent folder  Tab   Scroll selected-item details",
            "Backspace at a drive root   Show drives  ·  Enter to select",
            "g           Choose search/monitor root",
            "]/[         Switch to next/previous watch root",
            "",
            "Analysis and management",
            "/           Search name, extension, type, size, modified date",
            "i           Inspect format and compute MD5/SHA hashes",
            "h           History     e  Metadata editor",
            "u           Undo latest timestamp or read-only change",
            "s           Index current root     w/W  Start/stop recursive watch",
            "c/z/t/T/x   Create or extract ZIP/GZIP/TAR/TAR.GZ",
            "b/r         Database backup/restore     :integrity  Check database",
            "",
            "Command palette (press : then type a command)",
            ":lang ko / :lang en   Change UI language (saved between launches)",
            ":exit                  Quit Changeker",
            ":help                  Show help",
            ":status                Show path, item count, watch and language status",
            ":refresh               Refresh current directory listing",
            ":version               Show application version",
            ":inspect / :history    Inspect selected file / show its history",
            ":undo                  Undo the latest recorded change for the selected file",
            ":mark 1 / :slot 1      Save current folder / open a saved folder slot",
            ":scan / :watch / :unwatch / :backup  Index, monitor, and back up",
            ":watch-add / :watch-remove / :watch-list / :watch-next  Manage watch roots",
            "Watch list: :watch-list, ↑/↓ select, Enter navigate, d remove",
            "Search filters: hash:<fragment> / mime:<text> / archive:true|false / event:<kind>",
            "",
            "Notes",
            "History begins at first observation; previous file contents are not stored.",
            "Extraction refuses path traversal, links, and overwrites.",
            "Scanning, search, and Inspector analysis show a white loading bar below.",
            "Protected Windows paths require typing YES before browsing or inspection.",
            "",
            "Esc or ?  Back",
        ]
    };
    let lines = content
        .into_iter()
        .map(|line| {
            let heading = if app.language.is_korean() {
                matches!(
                    line,
                    "이동" | "분석 및 관리" | "명령 팔레트 (:를 누른 뒤 명령 입력)" | "안내"
                )
            } else {
                matches!(
                    line,
                    "Navigation"
                        | "Analysis and management"
                        | "Command palette (press : then type a command)"
                        | "Notes"
                )
            };
            let style = if heading {
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(TEXT)
            };
            Line::from(Span::styled(line.to_string(), style))
        })
        .collect::<Vec<_>>();
    let block = Block::default()
        .title(format!(
            " {} ",
            localized(app, "Changeker keyboard help", "Changeker 키보드 도움말")
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL));
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_watches(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let mut items = app
        .watch_roots
        .iter()
        .map(|root| {
            let active = app.active_watch_root.as_ref() == Some(&root.path);
            let state = if root.watcher.is_some() {
                localized(app, "watching", "감시 중")
            } else {
                localized(app, "unavailable", "사용 불가")
            };
            let marker = if active { "● " } else { "  " };
            ListItem::new(Line::from(vec![
                Span::styled(
                    marker,
                    Style::default().fg(if active { Color::Green } else { MUTED }),
                ),
                Span::styled(
                    truncate(
                        &root.path.to_string_lossy(),
                        area.width.saturating_sub(24) as usize,
                    ),
                    Style::default().fg(if active { ACCENT } else { TEXT }),
                ),
                Span::styled(format!("  [{state}]"), Style::default().fg(MUTED)),
            ]))
            .style(Style::default().bg(PANEL))
        })
        .collect::<Vec<_>>();
    if items.is_empty() {
        items.push(ListItem::new(Line::from(Span::styled(
            localized(
                app,
                "No watch roots registered",
                "등록된 감시 루트가 없습니다",
            ),
            Style::default().fg(MUTED),
        ))));
    }
    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(
                    " {} ({}) ",
                    localized(app, "Registered roots", "등록된 감시 루트"),
                    app.watch_roots.len()
                ))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER))
                .style(Style::default().bg(PANEL)),
        )
        .highlight_style(
            Style::default()
                .fg(Color::White)
                .bg(Color::Rgb(39, 61, 83))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    let mut state = ListState::default();
    if !app.watch_roots.is_empty() {
        state.select(Some(app.watch_list_selected.min(app.watch_roots.len() - 1)));
    }
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_footer(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let active_count = app
        .watch_roots
        .iter()
        .filter(|root| root.watcher.is_some())
        .count();
    let watcher = format!(
        "{} {}/{}",
        localized(app, "WATCH", "감시"),
        active_count,
        app.watch_roots.len()
    );
    let status = truncate(&app.status, area.width.saturating_sub(2) as usize);
    let status_line = Line::from(vec![
        Span::styled(" ", Style::default()),
        Span::styled(status, Style::default().fg(WARNING)),
        Span::styled(
            format!("  {watcher}"),
            Style::default().fg(if active_count > 0 {
                Color::Green
            } else {
                MUTED
            }),
        ),
    ]);
    let second_line = if let Some(loading) = &app.loading {
        loading_bar(
            app,
            loading.label,
            loading.processed,
            loading.frame,
            area.width,
        )
    } else {
        footer_shortcuts(app, area.width.saturating_sub(1) as usize)
    };
    let lines = vec![status_line, second_line];
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Left), area);
}

fn footer_shortcuts(app: &App, max_width: usize) -> Line<'static> {
    let mut actions = Vec::new();
    if let Some(prompt) = &app.prompt {
        actions.push((
            "Enter".to_string(),
            if matches!(&prompt.kind, PromptKind::ConfirmSensitivePath { .. }) {
                localized(app, "type YES", "YES 입력").to_string()
            } else {
                localized(app, "confirm", "확인").to_string()
            },
        ));
        if let PromptKind::SetTimestamp(_, field) = &prompt.kind {
            actions.push((
                "N".to_string(),
                localized(app, "now", "현재 시각").to_string(),
            ));
            match field {
                crate::operations::TimestampField::Creation => actions.push((
                    "M".to_string(),
                    localized(app, "modified → creation", "수정→생성").to_string(),
                )),
                crate::operations::TimestampField::Modified => actions.push((
                    "C".to_string(),
                    localized(app, "creation → modified", "생성→수정").to_string(),
                )),
                crate::operations::TimestampField::Accessed => {}
            }
        }
        actions.push((
            "Esc".to_string(),
            localized(app, "cancel", "취소").to_string(),
        ));
    } else {
        match app.screen {
            Screen::Browse | Screen::Search => {
                actions.extend([
                    ("↑↓".to_string(), localized(app, "move", "이동").to_string()),
                    (
                        "Backspace".to_string(),
                        localized(app, "parent", "상위 폴더").to_string(),
                    ),
                    (
                        "Enter".to_string(),
                        localized(app, "open", "열기").to_string(),
                    ),
                    (
                        "/".to_string(),
                        localized(app, "search", "검색").to_string(),
                    ),
                    (
                        "i".to_string(),
                        localized(app, "inspect", "검사").to_string(),
                    ),
                    (
                        "h".to_string(),
                        localized(app, "history", "이력").to_string(),
                    ),
                    ("e".to_string(), localized(app, "edit", "편집").to_string()),
                    (
                        "u".to_string(),
                        localized(app, "undo", "되돌리기").to_string(),
                    ),
                    (
                        "?".to_string(),
                        localized(app, "help", "도움말").to_string(),
                    ),
                    (
                        "Ctrl+1-5".to_string(),
                        localized(app, "save slot", "슬롯 저장").to_string(),
                    ),
                    (
                        "Alt+1-5".to_string(),
                        localized(app, "jump slot", "슬롯 이동").to_string(),
                    ),
                    (
                        "] / [".to_string(),
                        localized(app, "switch watch root", "감시 루트 전환").to_string(),
                    ),
                    ("q".to_string(), localized(app, "quit", "종료").to_string()),
                ]);
            }
            Screen::Drives => {
                actions.extend([
                    (
                        "↑↓".to_string(),
                        localized(app, "select", "선택").to_string(),
                    ),
                    (
                        "Enter".to_string(),
                        localized(app, "open drive", "드라이브 열기").to_string(),
                    ),
                    (
                        "Backspace".to_string(),
                        localized(app, "back to folder", "현재 폴더로 돌아가기").to_string(),
                    ),
                ]);
            }
            Screen::Inspector => {
                actions.extend([
                    (
                        "Esc".to_string(),
                        localized(app, "back", "뒤로").to_string(),
                    ),
                    (
                        "h".to_string(),
                        localized(app, "history", "이력").to_string(),
                    ),
                    ("e".to_string(), localized(app, "edit", "편집").to_string()),
                    (
                        "u".to_string(),
                        localized(app, "undo", "되돌리기").to_string(),
                    ),
                    (
                        "x".to_string(),
                        localized(app, "extract", "압축 해제").to_string(),
                    ),
                ]);
            }
            Screen::History => {
                actions.extend([
                    (
                        "↑↓".to_string(),
                        localized(app, "scroll", "스크롤").to_string(),
                    ),
                    (
                        "u".to_string(),
                        localized(app, "undo latest", "최근 변경 되돌리기").to_string(),
                    ),
                    (
                        "Esc".to_string(),
                        localized(app, "back", "뒤로").to_string(),
                    ),
                ]);
            }
            Screen::Editor => {
                actions.extend([
                    (
                        "↑↓".to_string(),
                        localized(app, "select", "선택").to_string(),
                    ),
                    (
                        "Enter".to_string(),
                        localized(app, "edit", "편집").to_string(),
                    ),
                    (
                        "u".to_string(),
                        localized(app, "undo", "되돌리기").to_string(),
                    ),
                    (
                        "Esc".to_string(),
                        localized(app, "back", "뒤로").to_string(),
                    ),
                ]);
            }
            Screen::Help => {
                actions.push((
                    "Esc".to_string(),
                    localized(app, "back", "뒤로").to_string(),
                ));
            }
            Screen::Watches => {
                actions.extend([
                    (
                        "↑↓".to_string(),
                        localized(app, "select", "선택").to_string(),
                    ),
                    (
                        "Enter".to_string(),
                        localized(app, "open", "이동").to_string(),
                    ),
                    (
                        "d".to_string(),
                        localized(app, "remove", "제거").to_string(),
                    ),
                    (
                        "Esc".to_string(),
                        localized(app, "back", "뒤로").to_string(),
                    ),
                ]);
            }
        }
    }

    let mut spans = Vec::new();
    let mut used_width = 0;
    for (key, label) in actions {
        let chip_width = display_width(&key) + display_width(&label) + 4;
        if used_width + chip_width > max_width {
            break;
        }
        spans.push(Span::styled(
            format!(" {key} "),
            Style::default()
                .fg(Color::White)
                .bg(Color::Rgb(45, 59, 78))
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {label}  "),
            Style::default().fg(TEXT),
        ));
        used_width += chip_width;
    }
    Line::from(spans)
}

fn loading_bar(
    app: &App,
    label: &'static str,
    processed: u64,
    frame_count: u64,
    width: u16,
) -> Line<'static> {
    let prefix = format!(
        " {} {processed} ",
        localized(app, label, loading_label_ko(label))
    );
    let track_width = usize::from(width)
        .saturating_sub(display_width(&prefix).saturating_add(2))
        .min(24);
    let mut spans = vec![Span::styled(prefix, Style::default().fg(Color::White))];
    if track_width == 0 {
        return Line::from(spans);
    }

    let block_width = track_width.min(5);
    let travel = track_width.saturating_sub(block_width);
    let phase = if travel == 0 {
        0
    } else {
        frame_count as usize % (travel * 2)
    };
    let start = if phase > travel {
        travel * 2 - phase
    } else {
        phase
    };
    spans.push(Span::styled("[", Style::default().fg(MUTED)));
    for index in 0..track_width {
        let filled = index >= start && index < start + block_width;
        spans.push(Span::styled(
            if filled { "█" } else { "·" },
            Style::default().fg(if filled { Color::White } else { MUTED }),
        ));
    }
    spans.push(Span::styled("]", Style::default().fg(MUTED)));
    Line::from(spans)
}

fn loading_label_ko(label: &str) -> &'static str {
    match label {
        "Scanning" => "스캔 중",
        "Searching" => "검색 중",
        "Inspecting" => "분석 중",
        "Watching" => "감시 기준 준비 중",
        _ => "처리 중",
    }
}

fn display_width(value: &str) -> usize {
    value
        .chars()
        .map(|character| if character.is_ascii() { 1 } else { 2 })
        .sum()
}

fn draw_prompt(frame: &mut Frame<'_>, prompt: &crate::app::Prompt, app: &App) {
    let label = match prompt.kind {
        PromptKind::Search => localized(app, "Search filter", "검색 조건"),
        PromptKind::ChangeRoot => localized(app, "Root path", "시작 폴더 경로"),
        PromptKind::Rename(_) => localized(app, "New file name", "새 파일 이름"),
        PromptKind::SetTimestamp(_, field) => crate::app::timestamp_label(app.language, field),
        PromptKind::SetReadonly(_) => localized(
            app,
            "Read-only? y or n",
            "읽기 전용으로 설정할까요? y 또는 n",
        ),
        PromptKind::CreateZip(_) => localized(app, "ZIP output path", "ZIP 저장 경로"),
        PromptKind::CreateGzip(_) => localized(app, "GZIP output path", "GZIP 저장 경로"),
        PromptKind::CreateTar(_, gzip) => {
            if app.language.is_korean() && gzip {
                "TAR.GZ 저장 경로"
            } else if app.language.is_korean() {
                "TAR 저장 경로"
            } else if gzip {
                "TAR.GZ output path"
            } else {
                "TAR output path"
            }
        }
        PromptKind::Extract(_) => localized(
            app,
            "Extraction directory (confirm before writing)",
            "압축 해제 폴더 (Enter를 눌러 실행)",
        ),
        PromptKind::RestoreDatabase => localized(
            app,
            "Backup file path (next step requires RESTORE confirmation)",
            "백업 파일 경로 (다음 단계에서 RESTORE 확인 필요)",
        ),
        PromptKind::ConfirmDatabaseRestore(_) => localized(
            app,
            "Type RESTORE to replace the current database",
            "DB를 교체하려면 RESTORE를 입력하세요",
        ),
        PromptKind::ConfirmSensitivePath { .. } => localized(
            app,
            "System path warning · type YES to continue",
            "Windows 중요 경로 경고 · 계속하려면 YES 입력",
        ),
        PromptKind::Command => localized(
            app,
            "Command · type help for commands",
            "명령 · lang ko, exit 등을 입력하세요",
        ),
    };
    let is_sensitive = matches!(&prompt.kind, PromptKind::ConfirmSensitivePath { .. });
    let area = centered_rect(76, if is_sensitive { 36 } else { 20 }, frame.area());
    frame.render_widget(Clear, area);
    let mut lines = if let PromptKind::ConfirmSensitivePath { path, action } = &prompt.kind {
        let action_text = match (app.language, action) {
            (Language::Korean, SensitivePathAction::Navigate) => {
                "중요 시스템 경로를 탐색하려고 합니다."
            }
            (Language::Korean, SensitivePathAction::Inspect) => {
                "중요 시스템 파일을 분석하려고 합니다."
            }
            (Language::Korean, SensitivePathAction::Editor) => {
                "중요 경로의 속성 편집기를 열려고 합니다."
            }
            (_, SensitivePathAction::Navigate) => {
                "You are navigating into a protected system location."
            }
            (_, SensitivePathAction::Inspect) => "You are inspecting a protected system file.",
            (_, SensitivePathAction::Editor) => {
                "You are opening the metadata editor for a protected path."
            }
        };
        vec![
            Line::from(Span::styled(action_text, Style::default().fg(WARNING))),
            Line::from(Span::styled(
                truncate(&path.to_string_lossy(), area.width.saturating_sub(4) as usize),
                Style::default().fg(TEXT),
            )),
            Line::from(Span::styled(
                localized(
                    app,
                    "Changes here can affect Windows or installed software. Type YES to continue.",
                    "이 경로의 변경은 Windows 또는 설치된 프로그램에 영향을 줄 수 있습니다. 계속하려면 YES를 입력하세요.",
                ),
                Style::default().fg(WARNING),
            )),
        ]
    } else {
        Vec::new()
    };
    lines.push(Line::from(prompt.value.as_str()));
    lines.push(Line::from(Span::styled(
        prompt_hint(app.language, &prompt.kind),
        Style::default().fg(MUTED),
    )));
    let content = Text::from(lines);
    let input = Paragraph::new(content)
        .block(
            Block::default()
                .title(format!(" {label} "))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ACCENT))
                .style(Style::default().bg(PANEL)),
        )
        .wrap(Wrap { trim: false });
    frame.render_widget(input, area);
    let cursor_x = area.x
        + prompt
            .value
            .chars()
            .count()
            .min(area.width.saturating_sub(4) as usize) as u16
        + 1;
    frame.set_cursor_position((cursor_x, area.y + 1));
}

fn prompt_hint(language: Language, kind: &PromptKind) -> &'static str {
    use crate::operations::TimestampField;

    match (language, kind) {
        (Language::Korean, PromptKind::Search) => {
            "파일명 또는 name:, ext:, size>, modified>, hash:, mime:, archive:, event: 조건 입력"
        }
        (Language::English, PromptKind::Search) => {
            "Enter a name or filters such as ext:, size>, modified>, hash:, mime:, archive:, event:"
        }
        (Language::Korean, PromptKind::ChangeRoot) => {
            "예: C:\\Users\\사용자이름\\Documents 또는 D:\\"
        }
        (Language::English, PromptKind::ChangeRoot) => {
            "Example: C:\\Users\\name\\Documents or D:\\"
        }
        (Language::Korean, PromptKind::Rename(_)) => {
            "새 파일 이름만 입력하세요. 경로 구분자는 사용할 수 없습니다."
        }
        (Language::English, PromptKind::Rename(_)) => {
            "Enter only the new file name; path separators are not allowed."
        }
        (Language::Korean, PromptKind::SetTimestamp(_, TimestampField::Creation)) => {
            "날짜 입력 형식: YYYY-MM-DD HH:MM:SS | N: 현재 시각, M: 수정 시각 복사"
        }
        (Language::Korean, PromptKind::SetTimestamp(_, TimestampField::Modified)) => {
            "날짜 입력 형식: YYYY-MM-DD HH:MM:SS | N: 현재 시각, C: 생성 시각 복사"
        }
        (Language::Korean, PromptKind::SetTimestamp(_, TimestampField::Accessed)) => {
            "날짜 입력 형식: YYYY-MM-DD HH:MM:SS | N: 현재 시각"
        }
        (Language::English, PromptKind::SetTimestamp(_, TimestampField::Creation)) => {
            "Date format: YYYY-MM-DD HH:MM:SS | N: now, M: copy modified time"
        }
        (Language::English, PromptKind::SetTimestamp(_, TimestampField::Modified)) => {
            "Date format: YYYY-MM-DD HH:MM:SS | N: now, C: copy creation time"
        }
        (Language::English, PromptKind::SetTimestamp(_, TimestampField::Accessed)) => {
            "Date format: YYYY-MM-DD HH:MM:SS | N: now"
        }
        (Language::Korean, PromptKind::SetReadonly(_)) => "y: 읽기 전용 켜기 | n: 읽기 전용 끄기",
        (Language::English, PromptKind::SetReadonly(_)) => {
            "y: enable read-only | n: disable read-only"
        }
        (
            Language::Korean,
            PromptKind::CreateZip(_) | PromptKind::CreateGzip(_) | PromptKind::CreateTar(_, _),
        ) => "압축 파일을 저장할 전체 경로를 입력하세요.",
        (
            Language::English,
            PromptKind::CreateZip(_) | PromptKind::CreateGzip(_) | PromptKind::CreateTar(_, _),
        ) => "Enter the full path where the archive should be saved.",
        (Language::Korean, PromptKind::Extract(_)) => {
            "압축을 풀 대상 폴더의 전체 경로를 입력하세요."
        }
        (Language::English, PromptKind::Extract(_)) => {
            "Enter the full path of the folder to extract into."
        }
        (Language::Korean, PromptKind::RestoreDatabase) => {
            "기존 Changeker SQLite 백업 파일의 전체 경로를 입력하세요."
        }
        (Language::English, PromptKind::RestoreDatabase) => {
            "Enter the full path of an existing Changeker SQLite backup."
        }
        (Language::Korean, PromptKind::ConfirmDatabaseRestore(_)) => {
            "복구를 확정하려면 대문자로 RESTORE를 입력하세요."
        }
        (Language::English, PromptKind::ConfirmDatabaseRestore(_)) => {
            "Type RESTORE in uppercase to confirm the database replacement."
        }
        (Language::Korean, PromptKind::ConfirmSensitivePath { .. }) => {
            "계속하려면 YES를 입력하고, 취소하려면 Esc를 누르세요."
        }
        (Language::English, PromptKind::ConfirmSensitivePath { .. }) => {
            "Type YES to continue, or press Esc to cancel."
        }
        (Language::Korean, PromptKind::Command) => "예: :lang ko, :lang en, :help, :exit",
        (Language::English, PromptKind::Command) => "Examples: :lang ko, :lang en, :help, :exit",
    }
}

fn localized<'a>(app: &App, english: &'a str, korean: &'a str) -> &'a str {
    localized_language(app.language, english, korean)
}

fn localized_language<'a>(language: Language, english: &'a str, korean: &'a str) -> &'a str {
    if language.is_korean() {
        korean
    } else {
        english
    }
}

fn localized_match<'a>(app: &App, value: &'a str) -> &'a str {
    match (app.language, value) {
        (Language::Korean, "Yes") => "예",
        (Language::Korean, "No") => "아니요",
        (Language::Korean, "Unknown") => "알 수 없음",
        _ => value,
    }
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(height.min(area.height)),
            Constraint::Min(0),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

fn truncate(value: &str, max_chars: usize) -> String {
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_string();
    }
    if max_chars <= 1 {
        return "…".to_string();
    }
    format!("{}…", value.chars().take(max_chars - 1).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operations::TimestampField;
    use std::path::PathBuf;

    #[test]
    fn timestamp_prompt_hints_show_format_and_available_shortcuts() {
        let path = PathBuf::new();
        let creation = PromptKind::SetTimestamp(path.clone(), TimestampField::Creation);
        let modified = PromptKind::SetTimestamp(path.clone(), TimestampField::Modified);
        let accessed = PromptKind::SetTimestamp(path, TimestampField::Accessed);

        assert!(prompt_hint(Language::Korean, &creation).contains("YYYY-MM-DD HH:MM:SS"));
        assert!(prompt_hint(Language::Korean, &creation).contains("M: 수정 시각 복사"));
        assert!(prompt_hint(Language::Korean, &modified).contains("C: 생성 시각 복사"));
        assert!(prompt_hint(Language::Korean, &accessed).contains("N: 현재 시각"));
        assert!(prompt_hint(Language::English, &modified).contains("Date format"));
    }
}
