mod analysis;
mod app;
mod database;
mod model;
mod operations;
mod tui;
mod watcher;

use anyhow::Result;
use app::{App, Language};
use crossterm::{
    event::{self, Event},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use database::Database;
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::{self, Stdout};

fn main() {
    if let Err(error) = run_main() {
        let language = Database::open()
            .and_then(|database| database.preference("language"))
            .map(|language| Language::from_preference(language.as_deref()))
            .unwrap_or_default();
        eprintln!("{}", app::format_error_for_language(language, &error));
        std::process::exit(1);
    }
}

fn run_main() -> Result<()> {
    if let Some(argument) = std::env::args().nth(1) {
        match argument.as_str() {
            "--version" => {
                println!("Changeker {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--check" => {
                let database = Database::open()?;
                let integrity = database.integrity_check()?;
                if integrity != "ok" {
                    anyhow::bail!("SQLite integrity check failed: {integrity}");
                }
                println!("Changeker ready; database integrity: {integrity}");
                println!("{}", database.path().display());
                return Ok(());
            }
            _ => {}
        }
    }
    let mut terminal = setup_terminal()?;
    let result = run(&mut terminal);
    restore_terminal(&mut terminal)?;
    result
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, event::EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    Ok(Terminal::new(backend)?)
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        event::DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    Ok(())
}

fn run(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()> {
    let mut app = App::new()?;
    while !app.should_quit {
        terminal.draw(|frame| tui::draw(frame, &app))?;
        if event::poll(std::time::Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                app.handle_key(key)?;
            }
        }
        app.poll_background();
    }
    Ok(())
}
