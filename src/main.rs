mod event_handler;
mod herdr;
mod state;
mod ui;

use std::io;
use std::time::{Duration, Instant};

use crossterm::event;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use event_handler::Action;
use state::AppState;

const POLL_INTERVAL: Duration = Duration::from_millis(50);

fn main() -> io::Result<()> {
    let herdr = herdr::herdr_bin();

    terminal::enable_raw_mode()?;
    crossterm::execute!(io::stdout(), EnterAlternateScreen, crossterm::event::EnableMouseCapture)?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    let result = run_loop(&mut terminal, &herdr);

    terminal::disable_raw_mode()?;
    crossterm::execute!(
        io::stdout(),
        LeaveAlternateScreen,
        crossterm::event::DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    result
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    herdr: &str,
) -> io::Result<()> {
    let own_pane_id = std::env::var("HERDR_PANE_ID").ok();
    let mut state = AppState::new();
    let mut last_sync = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap();

    loop {
        if last_sync.elapsed() >= POLL_INTERVAL {
            if let Some(mut agents) = herdr::fetch_agents(herdr) {
                if let Some(own) = &own_pane_id {
                    agents.retain(|a| a.pane_id != *own);
                }
                state.sync_agents(agents, &|cwd| herdr::git_branch(cwd));
            }

            let pane_ids: Vec<_> = state
                .agents
                .iter()
                .map(|a| a.pane_id.clone())
                .collect();

            for pane_id in pane_ids {
                if let Some(content) = herdr::fetch_pane_content(herdr, &pane_id) {
                    if let Some(agent) = state
                        .agents
                        .iter_mut()
                        .find(|a| a.pane_id == pane_id)
                    {
                        agent.preview_content = content;
                    }
                }
            }

            last_sync = Instant::now();
        }

        terminal.draw(|frame| ui::draw(frame, &state))?;

        if event::poll(POLL_INTERVAL)? {
            let ev = event::read()?;
            match event_handler::handle_event(&ev, &mut state) {
                Action::Quit => break,
                Action::Focus => {
                    if let Some(agent) = state.selected_agent() {
                        herdr::focus_agent(herdr, &agent.terminal_id);
                    }
                    break;
                }
                Action::Continue => {}
            }
        }
    }

    Ok(())
}
