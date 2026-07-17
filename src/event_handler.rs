use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

use crate::state::AppState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Focus,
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

    match (*code, *modifiers) {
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

        (KeyCode::Enter, _) | (KeyCode::Char('s'), KeyModifiers::NONE) => Action::Focus,

        (KeyCode::Char('?'), _) => {
            state.show_help = !state.show_help;
            Action::Continue
        }

        (KeyCode::Char('d'), KeyModifiers::CONTROL) => {
            state.preview_scroll = state.preview_scroll.saturating_add(15);
            state.scroll_pinned = true;
            Action::Continue
        }

        (KeyCode::Char('u'), KeyModifiers::CONTROL) => {
            state.preview_scroll = state.preview_scroll.saturating_sub(15);
            state.scroll_pinned = true;
            Action::Continue
        }

        (KeyCode::Char('G'), _) => {
            state.scroll_pinned = false;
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
    fn enter_returns_focus() {
        let mut state = state_with_agents(1);
        assert_eq!(handle_event(&key(KeyCode::Enter), &mut state), Action::Focus);
    }

    #[test]
    fn s_returns_focus() {
        let mut state = state_with_agents(1);
        assert_eq!(handle_event(&key(KeyCode::Char('s')), &mut state), Action::Focus);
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

    #[test]
    fn ctrl_d_scrolls_down() {
        let mut state = state_with_agents(1);
        handle_event(
            &key_event(KeyCode::Char('d'), KeyModifiers::CONTROL),
            &mut state,
        );
        assert_eq!(state.preview_scroll, 15);
    }

    #[test]
    fn ctrl_u_scrolls_up() {
        let mut state = state_with_agents(1);
        state.preview_scroll = 20;
        handle_event(
            &key_event(KeyCode::Char('u'), KeyModifiers::CONTROL),
            &mut state,
        );
        assert_eq!(state.preview_scroll, 5);
    }

    #[test]
    fn ctrl_u_does_not_underflow() {
        let mut state = state_with_agents(1);
        handle_event(
            &key_event(KeyCode::Char('u'), KeyModifiers::CONTROL),
            &mut state,
        );
        assert_eq!(state.preview_scroll, 0);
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
