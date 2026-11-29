//! Below the calendar: Operations Desk | Stack | (Brief above Printer).

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;

use crate::tui::app::{App, Mode};
use crate::tui::lang::time::{day_to_iso, format_slot};
use crate::tui::ui::theme;

/// Brief (3) + Printer borders (2) + Printer body (6). Desk / Stack stretch to match.
pub const PANEL_ROW_HEIGHT: u16 = 11;
/// Borders (2) + one content line for the Brief strip.
const BRIEF_HEIGHT: u16 = 3;

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Ratio(1, 3), // operations desk
            Constraint::Ratio(1, 3), // call stack
            Constraint::Ratio(1, 3), // brief + printer
        ])
        .split(area);

    operations_desk(f, cols[0], app);
    stack_trace(f, cols[1], app);

    let right = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(BRIEF_HEIGHT), Constraint::Min(0)])
        .split(cols[2]);

    brief(f, right[0], app);
    output(f, right[1], app);
}

fn panel(title: &str, focused: bool) -> Block<'_> {
    let border = if focused { theme::NAVY } else { theme::LINE };
    let title_style = if focused {
        Style::default()
            .fg(theme::PAPER)
            .bg(theme::NAVY_DEEP)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(theme::FG_SOFT)
            .add_modifier(Modifier::BOLD)
    };
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .title(Span::styled(format!(" {title} "), title_style))
}

fn stamp(app: &App) -> Span<'static> {
    let (text, color) = match app.run.status.as_str() {
        "running" if app.run.waiting_for_input => ("AWAITING", theme::NAVY_DEEP),
        "running" if app.ticking => ("RUNNING", theme::GREEN),
        "running" => ("PAUSED", theme::NAVY_DEEP),
        "halted" => ("HALTED", theme::LINE),
        "error" => ("FAULT", theme::RED),
        _ => ("READY", theme::LINE),
    };
    Span::styled(
        format!(" {text} "),
        Style::default()
            .fg(theme::PAPER)
            .bg(color)
            .add_modifier(Modifier::BOLD),
    )
}

fn operations_desk(f: &mut Frame, area: Rect, app: &App) {
    let block = panel("Operations Desk", false);
    let inner = block.inner(area);
    f.render_widget(block, area);

    // In Run mode (including halted), show the PC/DC where the machine stopped.
    let show_cursors = app.mode == Mode::Run && app.run.status != "ready";
    let pc = if show_cursors {
        app.run
            .cursor
            .map(format_slot)
            .unwrap_or_else(|| "—".to_string())
    } else {
        "—".to_string()
    };
    let dc = if show_cursors {
        app.run
            .data_day
            .map(day_to_iso)
            .unwrap_or_else(|| "—".to_string())
    } else {
        "—".to_string()
    };
    let controls = if app.mode == Mode::Ready {
        "▶ Run (R)   Step in (S)"
    } else if app.ticking {
        "❚❚ Hold (Space)   ⟲ Adjourn (A)"
    } else {
        "▶ Resume (Space)   Step (S)   ⟲ Adjourn (A)"
    };
    let delay_style = Style::default().fg(theme::FG);
    let lines = vec![
        Line::from(vec![
            stamp(app),
            Span::raw("  "),
            Span::styled(controls, Style::default().fg(theme::FG)),
        ]),
        Line::from(vec![
            Span::styled("delay  ", Style::default().fg(theme::FG_SOFT)),
            Span::styled(
                if app.step_delay_ms == 0 {
                    "< Instant >".to_string()
                } else {
                    format!("< {}ms >", app.step_delay_ms)
                },
                delay_style,
            ),
        ]),
        Line::from(Span::styled(
            format!("steps taken: {}", app.run.steps),
            Style::default().fg(theme::FG_SOFT),
        )),
        Line::from(Span::styled(
            format!("pc: {pc}"),
            Style::default().fg(theme::FG_SOFT),
        )),
        Line::from(Span::styled(
            format!("dc: {dc}"),
            Style::default().fg(theme::FG_SOFT),
        )),
    ];
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

fn stack_trace(f: &mut Frame, area: Rect, app: &App) {
    let block = panel("Stack", false);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let body = if app.run.stack.is_empty() {
        Paragraph::new(Span::styled(
            if app.mode == Mode::Ready {
                "call stack appears when you press Run."
            } else {
                "empty stack…"
            },
            Style::default()
                .fg(theme::FG_SOFT)
                .add_modifier(Modifier::ITALIC),
        ))
    } else {
        // Live stack: frame lines only. On fault, prefix the CLI traceback header
        // on its own line (still no Error: message).
        let mut lines: Vec<Line> = Vec::new();
        if app.run.status == "error" {
            lines.push(Line::from(Span::styled(
                "Traceback (most recent call last):",
                Style::default().fg(theme::FG),
            )));
        }
        lines.extend(
            app.run
                .stack
                .iter()
                .map(|l| Line::from(Span::styled(l.clone(), Style::default().fg(theme::FG)))),
        );
        // Keep the newest frames visible when the panel is short.
        let visible = inner.height.max(1) as usize;
        let start = lines.len().saturating_sub(visible);
        Paragraph::new(lines[start..].to_vec())
    };
    f.render_widget(body.wrap(Wrap { trim: false }), inner);
}

fn brief(f: &mut Frame, area: Rect, app: &App) {
    // Ready: seed tray. Run: remaining queue (shrinks as brief consumes input).
    // Live prompts use the popup.
    let block = panel("Brief", false);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let body = if app.run.waiting_for_input {
        Paragraph::new(Span::styled(
            "waiting for Input Brief…",
            Style::default()
                .fg(theme::YELLOW)
                .add_modifier(Modifier::ITALIC),
        ))
    } else if app.mode == Mode::Run {
        Paragraph::new(Span::styled(
            app.run.brief_remaining.clone(),
            Style::default().fg(theme::FG),
        ))
    } else if app.input_text.is_empty() {
        Paragraph::new(Span::styled(
            "seed input appears here; a popup opens when the schedule briefs",
            Style::default()
                .fg(theme::FG_SOFT)
                .add_modifier(Modifier::ITALIC),
        ))
    } else {
        Paragraph::new(Span::styled(
            app.input_text.clone(),
            Style::default().fg(theme::FG),
        ))
    };
    f.render_widget(body.wrap(Wrap { trim: false }), inner);
}

fn output(f: &mut Frame, area: Rect, app: &App) {
    let block = panel("Printer", false);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let body = if app.run.output.is_empty() {
        Paragraph::new(Span::styled(
            if app.mode == Mode::Ready {
                "the printer warms up when you press Run."
            } else {
                "no output yet…"
            },
            Style::default()
                .fg(theme::FG_SOFT)
                .add_modifier(Modifier::ITALIC),
        ))
    } else {
        // Keep the newest lines visible: pin the viewport to the bottom.
        let visible = inner.height.max(1) as usize;
        let start = app.run.output.len().saturating_sub(visible);
        let lines: Vec<Line> = app.run.output[start..]
            .iter()
            .map(|l| Line::from(Span::styled(l.clone(), Style::default().fg(theme::FG))))
            .collect();
        Paragraph::new(lines)
    };
    f.render_widget(body.wrap(Wrap { trim: false }), inner);
}
