use crate::herdr::AgentInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    Idle,
    Working,
    Blocked,
    Done,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct AgentEntry {
    pub terminal_id: String,
    pub pane_id: String,
    pub display_name: String,
    pub status: AgentStatus,
    pub project_name: String,
    pub git_branch: Option<String>,
    pub focused: bool,
    pub revision: u64,
    pub terminal_title_stripped: Option<String>,
    pub preview_content: String,
    pub preview_revision: u64,
}

pub struct AppState {
    pub agents: Vec<AgentEntry>,
    pub selected_index: usize,
    pub show_help: bool,
    /// How far back from the tail the selected preview is scrolled, in rows.
    /// Zero means pinned to the live tail.
    pub scroll_from_bottom: u16,
    /// Set once `g` is pressed, waiting for the second `g` of `gg`.
    pub pending_g: bool,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            agents: Vec::new(),
            selected_index: 0,
            show_help: false,
            scroll_from_bottom: 0,
            pending_g: false,
        }
    }

    pub fn sync_agents(&mut self, infos: Vec<AgentInfo>, resolve_branch: &dyn Fn(&str) -> Option<String>) {
        let prev_terminal_id = self.selected_agent().map(|a| a.terminal_id.clone());
        let is_initial = self.agents.is_empty();

        let mut new_agents: Vec<AgentEntry> = infos
            .into_iter()
            .map(|info| {
                let project_name = info
                    .cwd
                    .as_deref()
                    .map_or_else(|| "?".into(), crate::herdr::project_name);
                let git_branch = info.cwd.as_deref().and_then(resolve_branch);

                let (preview_content, preview_revision) = self
                    .agents
                    .iter()
                    .find(|a| a.terminal_id == info.terminal_id)
                    .map(|a| (a.preview_content.clone(), a.preview_revision))
                    .unwrap_or_default();

                AgentEntry {
                    terminal_id: info.terminal_id,
                    pane_id: info.pane_id,
                    display_name: info.display_name,
                    status: info.status,
                    project_name,
                    git_branch,
                    focused: info.focused,
                    revision: info.revision,
                    terminal_title_stripped: info.terminal_title_stripped,
                    preview_content,
                    preview_revision,
                }
            })
            .collect();

        new_agents.sort_by(|a, b| a.terminal_id.cmp(&b.terminal_id));
        self.agents = new_agents;

        if let Some(prev_id) = prev_terminal_id {
            self.selected_index = self
                .agents
                .iter()
                .position(|a| a.terminal_id == prev_id)
                .unwrap_or(0);
        } else if is_initial {
            // Start on whatever herdr already has focused, so the first focus
            // follow-up is a no-op instead of yanking the user elsewhere.
            if let Some(pos) = self.agents.iter().position(|a| a.focused) {
                self.selected_index = pos;
            }
        }
        self.clamp_selection();
    }

    pub fn selected_agent(&self) -> Option<&AgentEntry> {
        self.agents.get(self.selected_index)
    }

    pub fn selected_pane_id(&self) -> Option<&str> {
        self.selected_agent().map(|a| a.pane_id.as_str())
    }

    /// True while the selected preview is held away from the live tail, which
    /// is when the full scrollback is worth fetching.
    pub fn wants_scrollback(&self) -> bool {
        self.scroll_from_bottom > 0
    }

    fn selected_content_rows(&self) -> u16 {
        self.selected_agent()
            .map_or(0, |a| u16::try_from(a.preview_content.lines().count()).unwrap_or(u16::MAX))
    }

    /// Scroll towards older output. Clamped to the content we actually hold, so
    /// Ctrl-d always walks back in the same number of presses.
    pub fn scroll_back(&mut self, amount: u16) {
        let limit = self.selected_content_rows();
        self.scroll_from_bottom = self.scroll_from_bottom.saturating_add(amount).min(limit);
    }

    /// Scroll towards the live tail.
    pub fn scroll_forward(&mut self, amount: u16) {
        self.scroll_from_bottom = self.scroll_from_bottom.saturating_sub(amount);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.scroll_from_bottom = 0;
    }

    /// Jump to the oldest row we hold. Callers that can fetch more should load
    /// the scrollback first, since this clamps to the content in hand.
    pub fn scroll_to_top(&mut self) {
        self.scroll_from_bottom = self.selected_content_rows();
    }

    pub fn select_next(&mut self) {
        if !self.agents.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.agents.len();
            self.scroll_from_bottom = 0;
        }
    }

    pub fn select_prev(&mut self) {
        if !self.agents.is_empty() {
            self.selected_index = if self.selected_index == 0 {
                self.agents.len() - 1
            } else {
                self.selected_index - 1
            };
            self.scroll_from_bottom = 0;
        }
    }

    pub fn select_by_index(&mut self, n: usize) {
        if n < self.agents.len() {
            self.selected_index = n;
            self.scroll_from_bottom = 0;
        }
    }

    fn clamp_selection(&mut self) {
        if self.agents.is_empty() {
            self.selected_index = 0;
        } else if self.selected_index >= self.agents.len() {
            self.selected_index = self.agents.len() - 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_info(id: &str, status: AgentStatus) -> AgentInfo {
        AgentInfo {
            terminal_id: id.into(),
            pane_id: format!("{id}:p1"),
            display_name: "claude".into(),
            status,
            cwd: Some(format!("/home/user/{id}")),
            focused: false,
            revision: 1,
            terminal_title_stripped: None,
        }
    }

    #[test]
    fn sync_agents_populates_from_empty() {
        let mut state = AppState::new();
        let infos = vec![
            make_info("term_a", AgentStatus::Working),
            make_info("term_b", AgentStatus::Idle),
        ];

        state.sync_agents(infos, &|_| None);

        assert_eq!(state.agents.len(), 2);
        assert_eq!(state.agents[0].terminal_id, "term_a");
        assert_eq!(state.agents[1].terminal_id, "term_b");
        assert_eq!(state.agents[0].project_name, "term_a");
    }

    #[test]
    fn sync_agents_preserves_selection_by_terminal_id() {
        let mut state = AppState::new();
        state.sync_agents(
            vec![
                make_info("a", AgentStatus::Idle),
                make_info("b", AgentStatus::Idle),
                make_info("c", AgentStatus::Idle),
            ],
            &|_| None,
        );
        state.selected_index = 2; // select "c"

        state.sync_agents(
            vec![
                make_info("a", AgentStatus::Idle),
                make_info("c", AgentStatus::Working),
            ],
            &|_| None,
        );

        assert_eq!(state.selected_index, 1); // "c" is now at index 1
        assert_eq!(state.agents[state.selected_index].terminal_id, "c");
    }

    #[test]
    fn sync_agents_clamps_when_selected_removed() {
        let mut state = AppState::new();
        state.sync_agents(
            vec![
                make_info("a", AgentStatus::Idle),
                make_info("b", AgentStatus::Idle),
            ],
            &|_| None,
        );
        state.selected_index = 1;

        state.sync_agents(vec![make_info("a", AgentStatus::Idle)], &|_| None);

        assert_eq!(state.selected_index, 0);
    }

    #[test]
    fn sync_agents_preserves_preview_content() {
        let mut state = AppState::new();
        state.sync_agents(vec![make_info("a", AgentStatus::Idle)], &|_| None);
        state.agents[0].preview_content = "hello".into();
        state.agents[0].preview_revision = 5;

        state.sync_agents(vec![make_info("a", AgentStatus::Working)], &|_| None);

        assert_eq!(state.agents[0].preview_content, "hello");
        assert_eq!(state.agents[0].preview_revision, 5);
    }

    #[test]
    fn sync_agents_resolves_git_branch() {
        let mut state = AppState::new();
        state.sync_agents(vec![make_info("a", AgentStatus::Idle)], &|cwd| {
            if cwd.contains("term_a") {
                Some("main".into())
            } else {
                None
            }
        });

        // cwd is /home/user/a which doesn't contain term_a
        assert!(state.agents[0].git_branch.is_none());

        let mut info = make_info("x", AgentStatus::Idle);
        info.cwd = Some("/projects/term_a".into());
        state.sync_agents(vec![info], &|cwd| {
            if cwd.contains("term_a") {
                Some("main".into())
            } else {
                None
            }
        });
        assert_eq!(state.agents[0].git_branch.as_deref(), Some("main"));
    }

    #[test]
    fn select_next_wraps() {
        let mut state = AppState::new();
        state.sync_agents(
            vec![
                make_info("a", AgentStatus::Idle),
                make_info("b", AgentStatus::Idle),
            ],
            &|_| None,
        );

        state.select_next();
        assert_eq!(state.selected_index, 1);

        state.select_next();
        assert_eq!(state.selected_index, 0);
    }

    #[test]
    fn select_prev_wraps() {
        let mut state = AppState::new();
        state.sync_agents(
            vec![
                make_info("a", AgentStatus::Idle),
                make_info("b", AgentStatus::Idle),
            ],
            &|_| None,
        );

        state.select_prev();
        assert_eq!(state.selected_index, 1);

        state.select_prev();
        assert_eq!(state.selected_index, 0);
    }

    #[test]
    fn select_by_index_ignores_out_of_range() {
        let mut state = AppState::new();
        state.sync_agents(vec![make_info("a", AgentStatus::Idle)], &|_| None);

        state.select_by_index(5);
        assert_eq!(state.selected_index, 0);

        state.select_by_index(0);
        assert_eq!(state.selected_index, 0);
    }

    #[test]
    fn operations_on_empty_state_do_not_panic() {
        let mut state = AppState::new();
        state.select_next();
        state.select_prev();
        state.select_by_index(0);
        assert!(state.selected_agent().is_none());
    }

    #[test]
    fn initial_sync_selects_focused_agent() {
        let mut state = AppState::new();
        let a = make_info("a", AgentStatus::Idle);
        let mut b = make_info("b", AgentStatus::Idle);
        b.focused = true;

        state.sync_agents(vec![a, b], &|_| None);

        assert_eq!(state.selected_index, 1);
        assert_eq!(state.agents[state.selected_index].terminal_id, "b");
    }

    #[test]
    fn initial_sync_without_focus_selects_first() {
        let mut state = AppState::new();
        state.sync_agents(
            vec![
                make_info("a", AgentStatus::Idle),
                make_info("b", AgentStatus::Idle),
            ],
            &|_| None,
        );

        assert_eq!(state.selected_index, 0);
    }

    #[test]
    fn later_sync_keeps_selection_when_focus_moves() {
        let mut state = AppState::new();
        let mut a = make_info("a", AgentStatus::Idle);
        a.focused = true;
        state.sync_agents(vec![a, make_info("b", AgentStatus::Idle)], &|_| None);
        assert_eq!(state.selected_index, 0);

        // focus moved to "b" outside of our control; selection must not jump.
        let mut b = make_info("b", AgentStatus::Idle);
        b.focused = true;
        state.sync_agents(vec![make_info("a", AgentStatus::Idle), b], &|_| None);

        assert_eq!(state.selected_index, 0);
    }

    #[test]
    fn selected_pane_id_tracks_selection() {
        let mut state = AppState::new();
        assert_eq!(state.selected_pane_id(), None);

        state.sync_agents(
            vec![
                make_info("a", AgentStatus::Idle),
                make_info("b", AgentStatus::Idle),
            ],
            &|_| None,
        );
        assert_eq!(state.selected_pane_id(), Some("a:p1"));

        state.select_next();
        assert_eq!(state.selected_pane_id(), Some("b:p1"));
    }

    #[test]
    fn select_next_resets_scroll() {
        let mut state = AppState::new();
        state.sync_agents(
            vec![
                make_info("a", AgentStatus::Idle),
                make_info("b", AgentStatus::Idle),
            ],
            &|_| None,
        );
        state.scroll_from_bottom = 10;

        state.select_next();
        assert_eq!(state.scroll_from_bottom, 0);
    }

    fn state_with_content(rows: usize) -> AppState {
        let mut state = AppState::new();
        state.sync_agents(vec![make_info("a", AgentStatus::Idle)], &|_| None);
        state.agents[0].preview_content = "line\n".repeat(rows);
        state
    }

    #[test]
    fn scroll_back_starts_from_the_bottom() {
        let mut state = state_with_content(500);

        // First press must step back from the tail, not jump to the top.
        state.scroll_back(15);

        assert_eq!(state.scroll_from_bottom, 15);
    }

    #[test]
    fn scroll_back_accumulates() {
        let mut state = state_with_content(500);

        state.scroll_back(15);
        state.scroll_back(15);

        assert_eq!(state.scroll_from_bottom, 30);
    }

    #[test]
    fn scroll_back_clamps_to_available_content() {
        let mut state = state_with_content(40);

        state.scroll_back(1000);

        assert_eq!(state.scroll_from_bottom, 40);
    }

    #[test]
    fn scroll_forward_returns_to_the_bottom() {
        let mut state = state_with_content(500);
        state.scroll_back(30);

        state.scroll_forward(15);
        assert_eq!(state.scroll_from_bottom, 15);

        state.scroll_forward(100);
        assert_eq!(state.scroll_from_bottom, 0);
    }

    #[test]
    fn scroll_to_top_reaches_the_oldest_row() {
        let mut state = state_with_content(500);

        state.scroll_to_top();

        assert_eq!(state.scroll_from_bottom, 500);
    }

    #[test]
    fn scroll_to_top_on_empty_state_does_not_panic() {
        let mut state = AppState::new();
        state.scroll_to_top();
        assert_eq!(state.scroll_from_bottom, 0);
    }

    #[test]
    fn scroll_to_bottom_resets() {
        let mut state = state_with_content(500);
        state.scroll_back(90);

        state.scroll_to_bottom();

        assert_eq!(state.scroll_from_bottom, 0);
    }

    #[test]
    fn scrolling_marks_scrollback_as_needed() {
        let mut state = state_with_content(500);
        assert!(!state.wants_scrollback());

        state.scroll_back(15);
        assert!(state.wants_scrollback());

        state.scroll_to_bottom();
        assert!(!state.wants_scrollback());
    }

    #[test]
    fn scrolling_on_empty_state_does_not_panic() {
        let mut state = AppState::new();
        state.scroll_back(15);
        state.scroll_forward(15);
        state.scroll_to_bottom();
        assert_eq!(state.scroll_from_bottom, 0);
    }
}
