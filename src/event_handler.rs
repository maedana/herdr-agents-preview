use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

use crate::state::AppState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    /// `gg`: load whatever scrollback we can, then jump to its oldest row.
    JumpToOldest,
    Continue,
}

pub fn handle_event(event: &Event, state: &mut AppState) -> Action {
    let Event::Key(KeyEvent {
        code, modifiers, ..
    }) = event
    else {
        return Action::Continue;
    };

    if state.show_help {
        state.show_help = false;
        return Action::Continue;
    }

    // `gg` is the only multi-key sequence; any other key cancels a pending `g`
    // and is then handled normally.
    if std::mem::take(&mut state.pending_g)
        && (*code, *modifiers) == (KeyCode::Char('g'), KeyModifiers::NONE)
    {
        return Action::JumpToOldest;
    }

    match (*code, *modifiers) {
        (KeyCode::Char('g'), KeyModifiers::NONE) => {
            state.pending_g = true;
            Action::Continue
        }

        (KeyCode::Char('q'), KeyModifiers::NONE) | (KeyCode::Esc, _) => Action::Quit,

        (KeyCode::Char('j'), KeyModifiers::NONE) | (KeyCode::Down, _) => {
            state.select_next();
            Action::Continue
        }

        (KeyCode::Char('k'), KeyModifiers::NONE) | (KeyCode::Up, _) => {
            state.select_prev();
            Action::Continue
        }

        (KeyCode::Char(ch), KeyModifiers::NONE) if ch.is_ascii_digit() && ch != '0' => {
            let n = (ch as u8 - b'1') as usize;
            state.select_by_index(n);
            Action::Continue
        }

        (KeyCode::Char('?'), _) => {
            state.show_help = !state.show_help;
            Action::Continue
        }

        (KeyCode::Char('d'), KeyModifiers::CONTROL) => {
            state.scroll_forward(15);
            Action::Continue
        }

        (KeyCode::Char('u'), KeyModifiers::CONTROL) => {
            state.scroll_back(15);
            Action::Continue
        }

        (KeyCode::Char('G'), _) => {
            state.scroll_to_bottom();
            Action::Continue
        }

        _ => Action::Continue,
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyEventKind, KeyEventState};

    use super::*;
    use crate::herdr::AgentInfo;
    use crate::state::AgentStatus;

    fn key_event(code: KeyCode, modifiers: KeyModifiers) -> Event {
        Event::Key(KeyEvent {
            code,
            modifiers,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        })
    }

    fn key(code: KeyCode) -> Event {
        key_event(code, KeyModifiers::NONE)
    }

    fn state_with_agents(n: usize) -> AppState {
        let mut state = AppState::new();
        let infos: Vec<AgentInfo> = (0..n)
            .map(|i| AgentInfo {
                terminal_id: format!("t{i}"),
                pane_id: format!("t{i}:p1"),
                display_name: "claude".into(),
                status: AgentStatus::Idle,
                cwd: None,
                focused: false,
                revision: 0,
                terminal_title_stripped: None,
            })
            .collect();
        state.sync_agents(infos, &|_| None);
        state
    }

    #[test]
    fn quit_on_q() {
        let mut state = state_with_agents(1);
        assert_eq!(handle_event(&key(KeyCode::Char('q')), &mut state), Action::Quit);
    }

    #[test]
    fn quit_on_esc() {
        let mut state = state_with_agents(1);
        assert_eq!(handle_event(&key(KeyCode::Esc), &mut state), Action::Quit);
    }

    #[test]
    fn j_selects_next() {
        let mut state = state_with_agents(3);
        handle_event(&key(KeyCode::Char('j')), &mut state);
        assert_eq!(state.selected_index, 1);
    }

    #[test]
    fn k_selects_prev() {
        let mut state = state_with_agents(3);
        state.selected_index = 2;
        handle_event(&key(KeyCode::Char('k')), &mut state);
        assert_eq!(state.selected_index, 1);
    }

    #[test]
    fn number_keys_select_directly() {
        let mut state = state_with_agents(5);
        handle_event(&key(KeyCode::Char('3')), &mut state);
        assert_eq!(state.selected_index, 2);
    }

    #[test]
    fn enter_does_nothing() {
        let mut state = state_with_agents(1);
        assert_eq!(
            handle_event(&key(KeyCode::Enter), &mut state),
            Action::Continue
        );
    }

    #[test]
    fn s_does_nothing() {
        let mut state = state_with_agents(1);
        assert_eq!(
            handle_event(&key(KeyCode::Char('s')), &mut state),
            Action::Continue
        );
    }

    #[test]
    fn question_mark_toggles_help() {
        let mut state = state_with_agents(1);
        assert!(!state.show_help);

        handle_event(&key(KeyCode::Char('?')), &mut state);
        assert!(state.show_help);

        // Any key dismisses help
        handle_event(&key(KeyCode::Char('j')), &mut state);
        assert!(!state.show_help);
    }

    fn state_with_scrollback(rows: usize) -> AppState {
        let mut state = state_with_agents(1);
        state.agents[0].preview_content = "line\n".repeat(rows);
        state
    }

    #[test]
    fn ctrl_u_scrolls_back_from_the_tail() {
        let mut state = state_with_scrollback(500);
        handle_event(
            &key_event(KeyCode::Char('u'), KeyModifiers::CONTROL),
            &mut state,
        );
        assert_eq!(state.scroll_from_bottom, 15);
    }

    #[test]
    fn ctrl_d_scrolls_towards_the_tail() {
        let mut state = state_with_scrollback(500);
        state.scroll_back(20);
        handle_event(
            &key_event(KeyCode::Char('d'), KeyModifiers::CONTROL),
            &mut state,
        );
        assert_eq!(state.scroll_from_bottom, 5);
    }

    #[test]
    fn ctrl_d_does_not_pass_the_tail() {
        let mut state = state_with_scrollback(500);
        handle_event(
            &key_event(KeyCode::Char('d'), KeyModifiers::CONTROL),
            &mut state,
        );
        assert_eq!(state.scroll_from_bottom, 0);
    }

    #[test]
    fn gg_jumps_to_the_oldest_row() {
        let mut state = state_with_scrollback(500);

        // The first g only arms the sequence.
        assert_eq!(
            handle_event(&key(KeyCode::Char('g')), &mut state),
            Action::Continue
        );
        assert_eq!(state.scroll_from_bottom, 0);

        assert_eq!(
            handle_event(&key(KeyCode::Char('g')), &mut state),
            Action::JumpToOldest
        );
    }

    #[test]
    fn a_single_g_leaves_the_view_alone() {
        let mut state = state_with_scrollback(500);
        handle_event(&key(KeyCode::Char('g')), &mut state);
        assert_eq!(state.scroll_from_bottom, 0);
    }

    #[test]
    fn g_then_another_key_cancels_the_sequence() {
        let mut state = state_with_scrollback(500);
        handle_event(&key(KeyCode::Char('g')), &mut state);

        // j must act as j, and a later g must not complete the old sequence.
        handle_event(&key(KeyCode::Char('j')), &mut state);
        assert_eq!(
            handle_event(&key(KeyCode::Char('g')), &mut state),
            Action::Continue
        );
    }

    #[test]
    fn shift_g_returns_to_the_tail() {
        let mut state = state_with_scrollback(500);
        state.scroll_back(60);
        handle_event(&key(KeyCode::Char('G')), &mut state);
        assert_eq!(state.scroll_from_bottom, 0);
    }

    #[test]
    fn unknown_key_returns_continue() {
        let mut state = state_with_agents(1);
        assert_eq!(
            handle_event(&key(KeyCode::Char('z')), &mut state),
            Action::Continue
        );
    }

    #[test]
    fn zero_key_is_ignored() {
        let mut state = state_with_agents(3);
        state.selected_index = 1;
        handle_event(&key(KeyCode::Char('0')), &mut state);
        assert_eq!(state.selected_index, 1);
    }
}
