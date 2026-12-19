mod app;
mod cli;
mod config;
mod targets;
mod ui;

use anyhow::{Context, Result};
use app::{App, Tab};
use clap::Parser;
use cli::{Cli, TabArg};
use config::Paths;
use crossterm::{
    event::{self, Event, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::{self, Stdout};
use std::time::Duration;

fn main() -> Result<()> {
    let cli = Cli::parse();
    let local_dir = if cli.dir.is_absolute() {
        cli.dir
    } else {
        std::env::current_dir()
            .context("Failed to determine current directory")?
            .join(cli.dir)
    };
    let paths = Paths::resolve(&local_dir)?;

    if let Some(command) = cli.command {
        return cli::run_command(command, &paths);
    }

    let initial_tab = match cli.tab {
        TabArg::Local => Tab::LocalOpencode,
        TabArg::Opencode => Tab::GlobalOpencode,
        TabArg::Antigravity => Tab::GlobalAntigravity,
        TabArg::Groups => Tab::Groups,
    };

    run_tui(paths, initial_tab)
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        default_hook(info);
    }));
}

fn init_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;
    Ok(terminal)
}

fn restore_terminal() -> Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    Ok(())
}

fn run_tui(paths: Paths, initial_tab: Tab) -> Result<()> {
    let mut app = App::new(paths, initial_tab)?;

    install_panic_hook();
    let mut terminal = init_terminal()?;

    let res = event_loop(&mut terminal, &mut app);
    let _ = restore_terminal();
    res
}

fn event_loop(terminal: &mut Terminal<CrosstermBackend<Stdout>>, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|frame| ui::render(frame, app))?;

        if app.should_quit {
            break;
        }

        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    app.handle_key(key);
                }
            }
        }
    }
    Ok(())
}
