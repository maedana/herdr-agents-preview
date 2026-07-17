use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::state::{AgentStatus, AppState};

const SIDEBAR_WIDTH: u16 = 30;

fn status_color(status: AgentStatus) -> Color {
    match status {
        AgentStatus::Working => Color::Green,
        AgentStatus::Blocked => Color::Yellow,
        AgentStatus::Idle | AgentStatus::Unknown => Color::DarkGray,
        AgentStatus::Done => Color::Cyan,
    }
}

fn status_icon(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Working => "●",
        AgentStatus::Blocked => "▲",
        AgentStatus::Idle => "○",
        AgentStatus::Done => "✓",
        AgentStatus::Unknown => "?",
    }
}

pub fn draw(frame: &mut Frame, state: &AppState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(frame.area());

    let main_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(SIDEBAR_WIDTH), Constraint::Min(1)])
        .split(chunks[0]);

    draw_sidebar(frame, state, main_chunks[0]);
    draw_previews(frame, state, main_chunks[1]);
    draw_footer(frame, chunks[1]);

    if state.show_help {
        draw_help(frame, frame.area());
    }
}

fn draw_sidebar(frame: &mut Frame, state: &AppState, area: Rect) {
    let block = Block::default()
        .title(" Agents ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::DarkGray));

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines = Vec::new();
    for (i, agent) in state.agents.iter().enumerate() {
        let selected = i == state.selected_index;
        let color = status_color(agent.status);

        let label = match &agent.git_branch {
            Some(branch) => format!("{}/{}", agent.project_name, branch),
            None => agent.project_name.clone(),
        };

        let icon = status_icon(agent.status);
        let num = i + 1;
        let prefix = if selected { ">" } else { " " };

        let mut style = Style::default().fg(color);
        if selected {
            style = style.add_modifier(Modifier::BOLD);
        }

        lines.push(Line::from(vec![
            Span::styled(format!("{prefix}{num}.{icon} "), style),
            Span::styled(
                truncate_str(&label, (inner.width as usize).saturating_sub(6)),
                style,
            ),
        ]));

        if let Some(title) = &agent.terminal_title_stripped {
            let title_style = if selected {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::DIM)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            let truncated = truncate_str(title, (inner.width as usize).saturating_sub(4));
            lines.push(Line::from(Span::styled(
                format!("    {truncated}"),
                title_style,
            )));
        }
    }

    let paragraph = Paragraph::new(lines);
    frame.render_widget(paragraph, inner);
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
        draw_agent_preview(
            frame,
            agent,
            areas[i],
            selected,
            state.preview_scroll,
            state.scroll_pinned,
        );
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
    scroll: u16,
    scroll_pinned: bool,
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
        let content_height = text.lines.len() as u16;
        let applied_scroll = if selected && scroll_pinned {
            scroll
        } else {
            content_height.saturating_sub(inner_height)
        };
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
        Span::styled("Enter", Style::default().fg(Color::Cyan)),
        Span::raw(":focus  "),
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
        Line::raw("  Enter / s   Focus agent"),
        Line::raw("  Ctrl+d      Scroll preview down"),
        Line::raw("  Ctrl+u      Scroll preview up"),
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

fn truncate_str(s: &str, max_width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    let mut width = 0;
    let mut result = String::new();
    for ch in s.chars() {
        let w = ch.width().unwrap_or(0);
        if width + w > max_width {
            result.push('…');
            break;
        }
        result.push(ch);
        width += w;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_colors_are_distinct() {
        assert_ne!(status_color(AgentStatus::Working), status_color(AgentStatus::Idle));
        assert_ne!(status_color(AgentStatus::Blocked), status_color(AgentStatus::Working));
    }

    #[test]
    fn truncate_str_within_limit() {
        assert_eq!(truncate_str("hello", 10), "hello");
    }

    #[test]
    fn truncate_str_over_limit() {
        assert_eq!(truncate_str("hello world", 5), "hello…");
    }

    #[test]
    fn truncate_str_multibyte() {
        assert_eq!(truncate_str("日本語テスト", 6), "日本語…");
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
