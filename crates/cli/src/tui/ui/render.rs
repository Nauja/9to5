//! Top-level frame layout and the header / footer chrome.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::tui::app::App;
use crate::tui::ui::theme;

/// Draw the whole app for one frame.
pub fn draw(f: &mut Frame, app: &App) {
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // title + blank line
            Constraint::Min(0),    // body
            Constraint::Length(1), // footer / shortcuts
        ])
        .split(f.area());

    header(f, root[0]);

    // Schedule navigation and calendar share the upper row; Operations Desk /
    // Stack / Brief+Printer remain below them.
    let body = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(12),
            Constraint::Length(crate::tui::ui::sidebar::PANEL_ROW_HEIGHT),
        ])
        .split(root[1]);

    let main = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(22), Constraint::Min(0)])
        .split(body[0]);
    crate::tui::ui::calendar::draw_schedule_navigation(f, main[0], app);
    crate::tui::ui::calendar::draw(f, main[1], app);
    crate::tui::ui::sidebar::draw(f, body[1], app);

    footer(f, root[2], app);
    crate::tui::ui::brief_popup::draw(f, app);
}

fn header(f: &mut Frame, area: Rect) {
    let title = Line::from(vec![
        Span::styled(
            "9to5  ",
            Style::default().fg(theme::FG).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "DEPARTMENT OF SCHEDULED COMPUTATION",
            Style::default()
                .fg(theme::FG_SOFT)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    f.render_widget(Paragraph::new(vec![title, Line::from("")]), area);
}

fn footer(f: &mut Frame, area: Rect, app: &App) {
    let p = Paragraph::new(Line::from(Span::styled(
        format!(" {}", app.status_line),
        Style::default().fg(theme::FG_SOFT),
    )));
    f.render_widget(p, area);
}
