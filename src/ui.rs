use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph},
};

use crate::app::{ActiveView, App};

pub fn render(f: &mut Frame, app: &mut App) {
    let mut v_constraints = vec![
        Constraint::Length(1), // header
        Constraint::Min(0),    // main area
    ];
    if app.stats_text.is_some() {
        v_constraints.push(Constraint::Length(5)); // stats pane
    }
    v_constraints.push(Constraint::Length(1)); // status bar

    let v_chunks = Layout::vertical(v_constraints).split(f.area());

    // --- Header ---
    let header = Paragraph::new("  OpenVPN3 Session Manager")
        .style(Style::default().fg(Color::White).bg(Color::DarkGray));
    f.render_widget(header, v_chunks[0]);

    // --- Main area (sessions | configs) ---
    let h_chunks = Layout::horizontal([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(v_chunks[1]);

    render_sessions(f, app, h_chunks[0]);
    render_configs(f, app, h_chunks[1]);

    // --- Stats pane (conditional) ---
    let stats_idx = if app.stats_text.is_some() { Some(2) } else { None };
    let status_idx = if stats_idx.is_some() { 3 } else { 2 };

    if let Some(idx) = stats_idx {
        let stats_text = app.stats_text.clone().unwrap_or_default();
        let stats_widget = Paragraph::new(stats_text)
            .block(Block::default().borders(Borders::ALL).title(" Session Stats [Esc to close] "));
        f.render_widget(stats_widget, v_chunks[idx]);
    }

    // --- Status bar ---
    let status_line = if let Some(ref msg) = app.status_message {
        let color = if msg.is_error { Color::Red } else { Color::Green };
        Paragraph::new(format!(" {}", msg.text)).style(Style::default().fg(color))
    } else {
        let hints = match app.active_view {
            ActiveView::Sessions => " [q]uit  [r]efresh  [h/l/Tab]switch  [j/k/↑↓]nav  [d]isconnect  [p]ause/resume  [R]estart  [s]tats",
            ActiveView::Configs  => " [q]uit  [r]efresh  [h/l/Tab]switch  [j/k/↑↓]nav  [Enter]start session",
        };
        Paragraph::new(hints).style(Style::default().fg(Color::DarkGray))
    };
    f.render_widget(status_line, v_chunks[status_idx]);
}

fn render_sessions(f: &mut Frame, app: &mut App, area: ratatui::layout::Rect) {
    let focused = app.active_view == ActiveView::Sessions;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(if focused { Style::default() } else { Style::default().fg(Color::DarkGray) })
        .title_style(if focused { Style::default() } else { Style::default().fg(Color::DarkGray) })
        .title(" Active Sessions ");

    let items: Vec<ListItem> = app
        .sessions
        .iter()
        .map(|s| {
            let label = format!("  {:<20} {:<8} [{}]", s.config_name, s.device, s.status);
            ListItem::new(Line::from(vec![Span::raw(label)]))
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol(">> ");

    f.render_stateful_widget(list, area, &mut app.session_state);
}

fn render_configs(f: &mut Frame, app: &mut App, area: ratatui::layout::Rect) {
    let focused = app.active_view == ActiveView::Configs;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(if focused { Style::default() } else { Style::default().fg(Color::DarkGray) })
        .title_style(if focused { Style::default() } else { Style::default().fg(Color::DarkGray) })
        .title(" Configs ");

    let items: Vec<ListItem> = app
        .configs
        .iter()
        .map(|c| {
            let label = if c.persistent {
                format!("  {} *", c.name)
            } else {
                format!("  {}", c.name)
            };
            ListItem::new(Line::from(vec![Span::raw(label)]))
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol(">> ");

    f.render_stateful_widget(list, area, &mut app.config_state);
}
