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

/// Rows pulled for the live tiles. Small on purpose: every agent is re-read and
/// re-parsed on every tick.
const PREVIEW_LINES: u32 = 80;

/// Rows pulled once when scrolling starts. This is as far back as we can go:
/// herdr clamps reads to 1000 rows regardless of what we ask for, so a larger
/// value would only misrepresent what we actually get.
const SCROLLBACK_LINES: u32 = 1000;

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

/// Replace the selected agent's preview with as much scrollback as herdr will
/// hand over.
fn load_scrollback(herdr: &str, state: &mut AppState) {
    if let Some(pane_id) = state.selected_pane_id().map(str::to_owned)
        && let Some(content) = herdr::fetch_pane_content(herdr, &pane_id, SCROLLBACK_LINES)
        && let Some(agent) = state.agents.iter_mut().find(|a| a.pane_id == pane_id)
    {
        agent.preview_content = content;
    }
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    herdr: &str,
) -> io::Result<()> {
    let own_pane_id = std::env::var("HERDR_PANE_ID").ok();
    let mut state = AppState::new();
    let mut followed_pane: Option<String> = None;
    let mut scrollback_loaded = false;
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

            // While scrolling, the selected preview holds the scrollback we
            // fetched below; refreshing it would drop us back to 80 rows.
            let frozen = if state.wants_scrollback() {
                state.selected_pane_id().map(str::to_owned)
            } else {
                None
            };

            let pane_ids: Vec<_> = state
                .agents
                .iter()
                .map(|a| a.pane_id.clone())
                .collect();

            for pane_id in pane_ids {
                if frozen.as_deref() == Some(pane_id.as_str()) {
                    continue;
                }
                if let Some(content) = herdr::fetch_pane_content(herdr, &pane_id, PREVIEW_LINES)
                    && let Some(agent) = state.agents.iter_mut().find(|a| a.pane_id == pane_id)
                {
                    agent.preview_content = content;
                }
            }

            last_sync = Instant::now();
        }

        // Pull the full scrollback once per scroll session, not per tick: it is
        // an order of magnitude more text to fetch, parse and render.
        if state.wants_scrollback() {
            if !scrollback_loaded {
                load_scrollback(herdr, &mut state);
                scrollback_loaded = true;
            }
        } else {
            scrollback_loaded = false;
        }

        // Mirror the selection onto herdr's own sidebar: it is still visible
        // beside the popup, so it is what shows which agent is selected.
        if let Some(pane_id) = state.selected_pane_id()
            && followed_pane.as_deref() != Some(pane_id)
        {
            let pane_id = pane_id.to_owned();
            herdr::focus_agent(herdr, &pane_id);
            followed_pane = Some(pane_id);
        }

        terminal.draw(|frame| ui::draw(frame, &state))?;

        if event::poll(POLL_INTERVAL)? {
            let ev = event::read()?;
            match event_handler::handle_event(&ev, &mut state) {
                Action::Quit => break,
                Action::JumpToOldest => {
                    // Reach as far back as we can before jumping, otherwise the
                    // jump would land on the oldest of just 80 live rows.
                    load_scrollback(herdr, &mut state);
                    scrollback_loaded = true;
                    state.scroll_to_top();
                }
                Action::Continue => {}
            }
        }
    }

    Ok(())
}
