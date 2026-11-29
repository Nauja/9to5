//! The main-menu file browser: navigate the filesystem and pick a schedule file.

use std::path::{Path, PathBuf};

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode};
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

use crate::tui::ui::theme;
use crate::tui::Term;

struct Entry {
    label: String,
    path: PathBuf,
    is_dir: bool,
}

pub struct Browser {
    dir: PathBuf,
    entries: Vec<Entry>,
    state: ListState,
}

impl Browser {
    pub fn new(start: &Path) -> Browser {
        let mut b = Browser {
            dir: start.to_path_buf(),
            entries: vec![],
            state: ListState::default(),
        };
        b.reload();
        b
    }

    fn reload(&mut self) {
        let mut entries = vec![];
        // Parent, unless at filesystem root.
        if self.dir.parent().is_some() {
            entries.push(Entry {
                label: "../".to_string(),
                path: self.dir.join(".."),
                is_dir: true,
            });
        }
        let mut dirs = vec![];
        let mut files = vec![];
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let path = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                if path.is_dir() {
                    dirs.push(Entry {
                        label: format!("{name}/"),
                        path,
                        is_dir: true,
                    });
                } else if path.extension().and_then(|x| x.to_str()).is_some_and(|x| {
                    x.eq_ignore_ascii_case("9t5c")
                        || x.eq_ignore_ascii_case("png")
                        || (cfg!(feature = "sck") && x.eq_ignore_ascii_case("9t5"))
                }) {
                    files.push(Entry {
                        label: name,
                        path,
                        is_dir: false,
                    });
                }
            }
        }
        dirs.sort_by(|a, b| a.label.cmp(&b.label));
        files.sort_by(|a, b| a.label.cmp(&b.label));
        entries.extend(dirs);
        entries.extend(files);
        self.entries = entries;
        self.state.select(if self.entries.is_empty() {
            None
        } else {
            Some(0)
        });
    }

    fn selected(&self) -> Option<&Entry> {
        self.state.selected().and_then(|i| self.entries.get(i))
    }

    fn move_by(&mut self, delta: isize) {
        if self.entries.is_empty() {
            return;
        }
        let n = self.entries.len() as isize;
        let cur = self.state.selected().unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(n);
        self.state.select(Some(next as usize));
    }

    /// Run the browser loop; returns a supported calendar path, or None if cancelled.
    pub fn pick(mut self, term: &mut Term) -> Result<Option<PathBuf>> {
        loop {
            term.draw(|f| self.draw(f))?;
            if let Event::Key(k) = event::read()? {
                if k.kind != event::KeyEventKind::Press {
                    continue;
                }
                match k.code {
                    KeyCode::Esc => return Ok(None),
                    KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
                    KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
                    KeyCode::Backspace | KeyCode::Left => {
                        if let Some(parent) = self.dir.parent() {
                            self.dir = parent.to_path_buf();
                            self.reload();
                        }
                    }
                    KeyCode::Enter | KeyCode::Right => {
                        if let Some(sel) = self.selected() {
                            if sel.is_dir {
                                // Canonicalise to keep `..` tidy.
                                self.dir = std::fs::canonicalize(&sel.path)
                                    .unwrap_or_else(|_| sel.path.clone());
                                self.reload();
                            } else {
                                return Ok(Some(sel.path.clone()));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn draw(&mut self, f: &mut Frame) {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(f.area());

        let head = Paragraph::new(vec![
            Line::from(Span::styled(
                "9to5 — select a schedule",
                Style::default().fg(theme::FG).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                self.dir.display().to_string(),
                Style::default().fg(theme::FG_SOFT),
            )),
        ]);
        f.render_widget(head, rows[0]);

        let items: Vec<ListItem> = self
            .entries
            .iter()
            .map(|e| {
                let color = if e.is_dir { theme::NAVY } else { theme::FG };
                ListItem::new(Line::from(Span::styled(
                    e.label.clone(),
                    Style::default().fg(color),
                )))
            })
            .collect();
        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(theme::LINE)),
            )
            .highlight_style(
                Style::default()
                    .fg(theme::FG)
                    .bg(theme::SELECT)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▶ ");
        f.render_stateful_widget(list, rows[1], &mut self.state);

        f.render_widget(
            Paragraph::new(Span::styled(
                " ↑/↓ move · Enter open · ← up · Esc back",
                Style::default().fg(theme::FG_SOFT),
            )),
            rows[2],
        );
    }
}
