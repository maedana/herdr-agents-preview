use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::state::{AgentStatus, AppState};

fn status_color(status: AgentStatus) -> Color {
    match status {
        AgentStatus::Working => Color::Green,
        AgentStatus::Blocked => Color::Yellow,
        AgentStatus::Idle | AgentStatus::Unknown => Color::DarkGray,
        AgentStatus::Done => Color::Cyan,
    }
}

pub fn draw(frame: &mut Frame, state: &AppState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(frame.area());

    // No agent list here on purpose: herdr's own sidebar stays visible next to
    // the popup and carries the selection, so the whole area goes to previews.
    draw_previews(frame, state, chunks[0]);
    draw_footer(frame, chunks[1]);

    if state.show_help {
        draw_help(frame, frame.area());
    }
}

fn draw_previews(frame: &mut Frame, state: &AppState, area: Rect) {
    if state.agents.is_empty() {
        let block = Block::default()
            .title(" Preview ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray));
        let msg = Paragraph::new("No agents").block(block);
        frame.render_widget(msg, area);
        return;
    }

    let areas = compute_main_vertical_areas(state.agents.len(), state.selected_index, area);

    for (i, agent) in state.agents.iter().enumerate() {
        let selected = i == state.selected_index;
        // Only the selected preview scrolls; the rest stay on the live tail.
        let scroll_from_bottom = if selected { state.scroll_from_bottom } else { 0 };
        draw_agent_preview(frame, agent, areas[i], selected, scroll_from_bottom);
    }
}

fn compute_main_vertical_areas(count: usize, selected: usize, area: Rect) -> Vec<Rect> {
    if count <= 1 {
        return vec![area];
    }

    let main_split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(area);

    let sub_count = count - 1;
    let sub_constraints: Vec<Constraint> = (0..sub_count)
        .map(|_| Constraint::Ratio(1, sub_count as u32))
        .collect();
    let sub_areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints(sub_constraints)
        .split(main_split[1]);

    let mut areas = Vec::with_capacity(count);
    let mut sub_idx = 0;
    for i in 0..count {
        if i == selected {
            areas.push(main_split[0]);
        } else {
            areas.push(sub_areas[sub_idx]);
            sub_idx += 1;
        }
    }
    areas
}

fn draw_agent_preview(
    frame: &mut Frame,
    agent: &crate::state::AgentEntry,
    area: Rect,
    selected: bool,
    scroll_from_bottom: u16,
) {
    let title = match &agent.git_branch {
        Some(branch) => format!(" {}/{} ", agent.project_name, branch),
        None => format!(" {} ", agent.project_name),
    };

    let border_color = if selected {
        status_color(agent.status)
    } else {
        Color::DarkGray
    };

    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color));

    if agent.preview_content.is_empty() {
        let msg = Paragraph::new("Loading...").block(block);
        frame.render_widget(msg, area);
        return;
    }

    let inner_height = block.inner(area).height;

    let text = ansi_to_tui::IntoText::into_text(&agent.preview_content);
    if let Ok(text) = text {
        let content_height = u16::try_from(text.lines.len()).unwrap_or(u16::MAX);
        // Scroll offsets are measured from the top, but we track distance from
        // the tail, so the tail position is the origin we walk back from.
        let tail = content_height.saturating_sub(inner_height);
        let applied_scroll = tail.saturating_sub(scroll_from_bottom);
        let paragraph = Paragraph::new(text)
            .block(block)
            .scroll((applied_scroll, 0));
        frame.render_widget(paragraph, area);
    } else {
        let paragraph = Paragraph::new(agent.preview_content.as_str())
            .block(block)
            .wrap(Wrap { trim: false });
        frame.render_widget(paragraph, area);
    }
}

fn draw_footer(frame: &mut Frame, area: Rect) {
    let help = Line::from(vec![
        Span::styled(" q", Style::default().fg(Color::Cyan)),
        Span::raw(":quit  "),
        Span::styled("j/k", Style::default().fg(Color::Cyan)),
        Span::raw(":select  "),
        Span::styled("1-9", Style::default().fg(Color::Cyan)),
        Span::raw(":jump  "),
        Span::styled("^d/^u", Style::default().fg(Color::Cyan)),
        Span::raw(":scroll  "),
        Span::styled("?", Style::default().fg(Color::Cyan)),
        Span::raw(":help"),
    ]);
    frame.render_widget(Paragraph::new(help), area);
}

fn draw_help(frame: &mut Frame, area: Rect) {
    let popup_width = 40.min(area.width.saturating_sub(4));
    let popup_height = 14.min(area.height.saturating_sub(4));
    let x = (area.width.saturating_sub(popup_width)) / 2;
    let y = (area.height.saturating_sub(popup_height)) / 2;
    let popup_area = Rect::new(x, y, popup_width, popup_height);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .title(" Help ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));

    let text = vec![
        Line::raw(""),
        Line::raw("  q / Esc     Quit"),
        Line::raw("  j / ↓       Next agent"),
        Line::raw("  k / ↑       Previous agent"),
        Line::raw("  1-9         Select by number"),
        Line::raw("  Ctrl+u      Scroll back"),
        Line::raw("  Ctrl+d      Scroll forward"),
        Line::raw("  gg          Jump to oldest"),
        Line::raw("  G           Jump to latest"),
        Line::raw("  ?           Toggle this help"),
        Line::raw(""),
        Line::styled(
            "  Press any key to close",
            Style::default().fg(Color::DarkGray),
        ),
    ];

    let paragraph = Paragraph::new(text).block(block);
    frame.render_widget(paragraph, popup_area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AgentEntry;

    fn entry(name: &str) -> AgentEntry {
        AgentEntry {
            terminal_id: format!("term_{name}"),
            pane_id: format!("w1:{name}"),
            display_name: "claude".into(),
            status: AgentStatus::Idle,
            project_name: name.into(),
            git_branch: None,
            focused: false,
            revision: 1,
            terminal_title_stripped: None,
            preview_content: String::new(),
            preview_revision: 0,
        }
    }

    /// Rendered screen as rows of single-cell strings, so slicing by column
    /// never lands inside a multi-byte box-drawing character.
    fn render(state: &AppState, width: u16, height: u16) -> Vec<Vec<String>> {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, state)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer.cell((x, y)).map_or(" ", |c| c.symbol()).to_string())
                    .collect()
            })
            .collect()
    }

    fn cols(row: &[String], range: std::ops::Range<usize>) -> String {
        row[range].concat()
    }

    #[test]
    fn draw_has_no_agent_list_sidebar() {
        let mut state = AppState::new();
        state.agents = vec![entry("alpha"), entry("beta")];

        let rendered = render(&state, 80, 20);
        let screen: String = rendered
            .iter()
            .map(|row| row.concat())
            .collect::<Vec<_>>()
            .join("\n");

        assert!(
            !screen.contains("Agents"),
            "preview must not draw its own agent list:\n{screen}"
        );
    }

    #[test]
    fn draw_starts_selected_preview_at_left_edge() {
        let mut state = AppState::new();
        state.agents = vec![entry("alpha"), entry("beta")];

        let rendered = render(&state, 80, 20);

        // The selected agent's own border must own column 0, not a list column.
        assert!(
            cols(&rendered[0], 0..20).contains("alpha"),
            "expected the selected preview title at the left edge, got: {}",
            cols(&rendered[0], 0..20)
        );
    }

    #[test]
    fn draw_keeps_60_40_split_for_multiple_agents() {
        let mut state = AppState::new();
        state.agents = vec![entry("alpha"), entry("beta")];

        let rendered = render(&state, 100, 20);

        // 60/40 split across the full width: the sub column starts exactly at x=60.
        assert_eq!(rendered[0][0], "┌", "selected preview must start at column 0");
        assert_eq!(rendered[0][60], "┌", "sub column must start at column 60");
        assert!(
            cols(&rendered[0], 0..60).contains("alpha"),
            "selected preview should occupy the left 60%: {}",
            cols(&rendered[0], 0..60)
        );
        assert!(
            cols(&rendered[0], 60..100).contains("beta"),
            "other agents should occupy the right 40%: {}",
            cols(&rendered[0], 60..100)
        );
    }

    #[test]
    fn status_colors_are_distinct() {
        assert_ne!(status_color(AgentStatus::Working), status_color(AgentStatus::Idle));
        assert_ne!(status_color(AgentStatus::Blocked), status_color(AgentStatus::Working));
    }

    #[test]
    fn main_vertical_single_agent_fills_area() {
        let area = Rect::new(0, 0, 100, 50);
        let areas = compute_main_vertical_areas(1, 0, area);
        assert_eq!(areas.len(), 1);
        assert_eq!(areas[0], area);
    }

    #[test]
    fn main_vertical_selected_gets_left_60_percent() {
        let area = Rect::new(0, 0, 100, 50);
        let areas = compute_main_vertical_areas(3, 0, area);
        assert_eq!(areas.len(), 3);
        assert_eq!(areas[0].width, 60);
        assert_eq!(areas[1].x, 60);
        assert_eq!(areas[2].x, 60);
        assert_eq!(areas[1].height + areas[2].height, 50);
    }

    #[test]
    fn main_vertical_middle_selected() {
        let area = Rect::new(0, 0, 100, 50);
        let areas = compute_main_vertical_areas(3, 1, area);
        assert_eq!(areas[0].x, 60); // agent 0 is sub (right)
        assert_eq!(areas[1].width, 60); // agent 1 is main (left)
        assert_eq!(areas[2].x, 60); // agent 2 is sub (right)
    }
}
