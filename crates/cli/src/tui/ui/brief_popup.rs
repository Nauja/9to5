//! Centered "Input Brief:" modal when the machine is waiting on `brief`.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::tui::app::App;
use crate::tui::ui::theme;

pub fn draw(f: &mut Frame, app: &App) {
    let Some(buf) = app.brief_popup.as_ref() else {
        return;
    };

    let area = centered_rect(60, 5, f.area());
    f.render_widget(Clear, area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::NAVY))
        .title(Span::styled(
            " Input Brief: ",
            Style::default()
                .fg(theme::PAPER)
                .bg(theme::NAVY_DEEP)
                .add_modifier(Modifier::BOLD),
        ))
        .style(Style::default().bg(theme::INK));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0)])
        .split(inner);

    let mut spans = vec![Span::styled(buf.clone(), Style::default().fg(theme::FG))];
    spans.push(Span::styled("▏", Style::default().fg(theme::RED)));
    f.render_widget(Paragraph::new(Line::from(spans)), rows[0]);

    if rows[1].height > 0 {
        f.render_widget(
            Paragraph::new(Span::styled(
                "Enter submit · Esc cancel",
                Style::default().fg(theme::FG_SOFT),
            )),
            rows[1],
        );
    }
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let width = area.width.saturating_mul(percent_x) / 100;
    let width = width.max(24).min(area.width);
    let height = height.min(area.height);
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    Rect {
        x,
        y,
        width,
        height,
    }
}
