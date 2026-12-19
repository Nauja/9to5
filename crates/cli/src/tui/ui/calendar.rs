//! The week calendar grid: hour gutter + 5 weekday columns, day-byte readouts, and
//! events coloured by instruction kind. Fed by [`App`]'s week view.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Cell, List, ListItem, ListState, Paragraph, Row, Table};
use ratatui::Frame;

use crate::tui::app::{App, Focus, Mode};
use crate::tui::lang::byte_format::format_byte;
use crate::tui::lang::time::{civil_from_days, day_month, weekday_name};
use crate::tui::ui::theme::{self, Kind};
use nineto5_core::working_hour_index;

/// Map a kind class string ("k-flow", …) to its colour.
fn kind_color(kind: &str) -> ratatui::style::Color {
    match kind {
        "k-flow" => Kind::Flow,
        "k-data" => Kind::Data,
        "k-out" => Kind::Out,
        "k-in" => Kind::In,
        "k-noop" => Kind::Noop,
        "k-bad" => Kind::Bad,
        _ => Kind::Busy,
    }
    .color()
}

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    // Schedule name + cursor date title.
    let display_name = if app.name.is_empty() {
        "Untitled".to_owned()
    } else {
        app.name.clone()
    };
    let title = format!(
        " {}{}   ·   {}   ·   {} ",
        display_name,
        if app.author.is_empty() {
            String::new()
        } else {
            format!(" — {}", app.author)
        },
        cursor_date_label(app.selected_day),
        match app.mode {
            Mode::Run => "RUN",
            Mode::Ready => "HOUR",
        },
    );
    let border = theme::NAVY;
    let title_style = Style::default()
        .fg(theme::PAPER)
        .bg(theme::NAVY_DEEP)
        .add_modifier(Modifier::BOLD);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .title(Span::styled(title, title_style));
    let inner = block.inner(area);
    f.render_widget(block, area);

    // Show the hour/day calendar above the office-closed banner.
    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(1)])
        .split(inner);
    let grid = parts[0];
    let closed_area = parts[1];
    let week_count = (grid.height / 10).clamp(1, 4) as usize;
    app.visible_week_count.set(week_count);
    let constraints = vec![Constraint::Ratio(1, week_count as u32); week_count];
    let week_areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(grid);
    for (index, week_area) in week_areas.iter().enumerate() {
        draw_compact_week(
            f,
            *week_area,
            app,
            app.visible_week_start + index as i64 * 7,
        );
    }
    f.render_widget(
        Paragraph::new(Span::styled(
            "17:00 · office closed · non-writable memory",
            Style::default().fg(theme::FG_SOFT).bg(theme::INK),
        ))
        .style(Style::default().bg(theme::INK)),
        closed_area,
    );
}

pub fn draw_schedule_navigation(f: &mut Frame, area: Rect, app: &App) {
    let columns = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(40), Constraint::Min(0)])
        .split(area);
    let (schedule_start, schedule_end) = visible_list_range(
        app.schedules.len(),
        app.selected_schedule,
        columns[0].height,
    );
    let items = app.schedules[schedule_start..schedule_end]
        .iter()
        .map(|schedule| ListItem::new(schedule.name.as_str()))
        .collect::<Vec<_>>();
    let mut state = ListState::default();
    if !items.is_empty() {
        state.select(Some(app.selected_schedule.saturating_sub(schedule_start)));
    }
    let schedule_focused = app.focus == Focus::Schedules;
    let schedule_list = List::new(items)
        .block(list_block("SCHEDULES", schedule_focused))
        .highlight_symbol("▶ ")
        .highlight_style(list_selection_style());
    f.render_stateful_widget(schedule_list, columns[0], &mut state);

    let schedule_labels = app.selected_schedule_labels();
    let (label_start, label_end) =
        visible_list_range(schedule_labels.len(), app.selected_label, columns[1].height);
    let labels: Vec<_> = schedule_labels[label_start..label_end]
        .iter()
        .map(|label| ListItem::new(label.name.as_str()))
        .collect();
    let mut state = ListState::default();
    if !labels.is_empty() {
        state.select(Some(app.selected_label.saturating_sub(label_start)));
    }
    let label_list = List::new(labels)
        .block(list_block("LABELS", app.focus == Focus::Labels))
        .highlight_symbol("▶ ")
        .highlight_style(list_selection_style());
    f.render_stateful_widget(label_list, columns[1], &mut state);
}

fn visible_list_range(total: usize, selected: usize, area_height: u16) -> (usize, usize) {
    let rows = area_height.saturating_sub(2).max(1) as usize;
    if total <= rows {
        return (0, total);
    }
    let selected = selected.min(total - 1);
    let start = selected.saturating_sub(rows / 2).min(total - rows);
    (start, start + rows)
}

fn list_block(title: &'static str, focused: bool) -> Block<'static> {
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if focused { theme::YELLOW } else { theme::LINE }))
}

fn list_selection_style() -> Style {
    Style::default()
        .fg(theme::PAPER)
        .bg(theme::SELECT)
        .add_modifier(Modifier::BOLD)
}

fn draw_compact_week(f: &mut Frame, area: Rect, app: &App, monday: i64) {
    let days: Vec<_> = (0..5).map(|offset| monday + offset).collect();
    let selected_column_bg = theme::LABEL_SPAN;
    let day_col_chars = (area.width.saturating_sub(6 + 5) / 5).max(1) as usize;
    let pc_slot = (app.mode == crate::tui::app::Mode::Run && app.run.status != "ready")
        .then_some(app.run.cursor)
        .flatten();
    let header = Row::new(
        std::iter::once(Cell::from("")).chain(days.iter().map(|day| {
            let selected = *day == app.selected_day;
            let today = *day == app.today;
            let byte = format_byte(app.view.byte_of(*day), app.byte_format);
            let is_data_day =
                app.mode == crate::tui::app::Mode::Run && app.run.data_day == Some(*day);
            let (label_text, in_label_span) = compact_label_caption(*day, app, day_col_chars);
            let label_style = if in_label_span {
                Style::default().fg(theme::NAVY).bg(theme::LABEL_SPAN)
            } else {
                Style::default().fg(theme::NAVY)
            };
            let lines = vec![
                Line::from(vec![
                    Span::styled(
                        format!("{} {} ", weekday_name(*day), day_month(*day)),
                        Style::default()
                            .fg(if today { theme::RED } else { theme::PAPER })
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("{byte}{}", if is_data_day { " ◈" } else { "" }),
                        if is_data_day {
                            Style::default()
                                .fg(theme::NAVY)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(theme::FG_SOFT)
                        },
                    ),
                ]),
                Line::from(Span::styled(label_text, label_style)),
            ];
            let cell = Cell::from(Text::from(lines));
            if selected {
                cell.style(Style::default().bg(selected_column_bg))
            } else if in_label_span {
                cell.style(Style::default().bg(theme::LABEL_SPAN))
            } else {
                cell
            }
        })),
    )
    .height(2);
    let mut rows = Vec::new();
    for hour in App::hours() {
        let lunch = hour == 12;
        let mut cells = vec![Cell::from(Span::styled(
            format!("{hour:02}:00"),
            Style::default().fg(if lunch { theme::LINE } else { theme::FG_SOFT }),
        ))];
        let height = 1u16;
        for day in &days {
            if lunch {
                cells.push(Cell::from("").style(Style::default().fg(theme::LINE).bg(theme::INK)));
                continue;
            }
            let selected_day = *day == app.selected_day;
            let is_pc = pc_slot == Some(*day * 24 + hour);
            let selected_hour = if app.mode == Mode::Run {
                is_pc
            } else {
                selected_day && hour == app.selected_hour
            };
            let has_cursor_marker = is_pc || selected_hour;
            let background = if selected_hour {
                theme::SELECT
            } else {
                if working_hour_index(hour as u32).unwrap_or(0) % 2 == 1 {
                    theme::CELL_ALT
                } else {
                    theme::INK
                }
            };
            let cell_style = Style::default().bg(background).fg(theme::FG);
            if let Some(event) = app.view.event_at(*day, hour) {
                let day_width = area.width.saturating_sub(6 + 5) / 5;
                let width = (day_width as usize).saturating_sub(2).max(1);
                let marker_width = usize::from(has_cursor_marker) * 2;
                let title = event
                    .title
                    .chars()
                    .take(width.saturating_sub(marker_width))
                    .collect::<String>();
                let event_style = if selected_hour || is_pc {
                    Style::default()
                        .fg(kind_color(&event.kind))
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(kind_color(&event.kind))
                };
                if has_cursor_marker {
                    cells.push(
                        Cell::from(Line::from(vec![
                            Span::styled("▶ ", Style::default().fg(theme::RED)),
                            Span::styled(title, event_style),
                        ]))
                        .style(cell_style),
                    );
                } else {
                    cells.push(Cell::from(Span::styled(title, event_style)).style(cell_style));
                }
            } else {
                let cell = if has_cursor_marker {
                    Cell::from(Span::styled("▶", Style::default().fg(theme::RED)))
                } else {
                    Cell::from("")
                };
                cells.push(cell.style(cell_style));
            }
        }
        rows.push(Row::new(cells).height(height));
    }
    let widths = std::iter::once(Constraint::Length(6))
        .chain((0..5).map(|_| Constraint::Fill(1)))
        .collect::<Vec<_>>();
    f.render_widget(
        Table::new(rows, widths).header(header).column_spacing(1),
        area,
    );
}

/// Caption + whether `day` falls inside a label span for the compact week header.
fn compact_label_caption(day: i64, app: &App, width: usize) -> (String, bool) {
    let Some(label) = app.view.label_of(day) else {
        return (String::new(), false);
    };
    let is_start = label.day == day;
    let is_end = app.view.label_ends.contains(&day);
    let text = if is_start && is_end {
        let name_budget = width.saturating_sub(2).max(1);
        let name: String = label.name.chars().take(name_budget).collect();
        format!("▸{name}◂")
    } else if is_start {
        let name_budget = width.saturating_sub(1).max(1);
        let name: String = label.name.chars().take(name_budget).collect();
        format!("▸{name}")
    } else if is_end {
        format!("{:>width$}", "◂")
    } else {
        String::new()
    };
    (text, true)
}

/// Cursor date for the calendar title, e.g. "Mon 7 July 2026".
fn cursor_date_label(day: i64) -> String {
    let (year, month, dom) = civil_from_days(day);
    let weekday = weekday_name(day);
    let full = nineto5_core::MONTHS_FULL[(month - 1).clamp(0, 11) as usize];
    format!("{weekday} {dom} {full} {year}")
}

/// Split `s` into lines of at most `width` Unicode scalars (terminal cells ≈ chars).
#[cfg(test)]
fn wrap_chars(s: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let chars: Vec<char> = s.chars().collect();
    if chars.is_empty() {
        return vec![String::new()];
    }
    chars
        .chunks(width)
        .map(|chunk| chunk.iter().collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::wrap_chars;

    #[test]
    fn wrap_chars_splits_on_width() {
        assert_eq!(wrap_chars("abcdef", 3), vec!["abc", "def"]);
        assert_eq!(wrap_chars("hi", 5), vec!["hi"]);
        assert_eq!(wrap_chars("", 4), vec![String::new()]);
    }
}
