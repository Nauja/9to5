//! Interactive Ratatui TUI for 9to5 schedules.
//!
//! A typed runtime wraps [`Machine`](nineto5_lang::Machine); the UI renders the calendar,
//! and printer tape. It has no graphical display adapter.

// Calendar/screen helpers and theme tokens are still growing with the TUI.
#![allow(dead_code)]

mod app;
mod lang;
pub(crate) mod runtime;
#[allow(dead_code)]
mod ui;

use std::io::{IsTerminal, Read, Stdout};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use app::{App, Mode};

pub use app::{STEP_DELAY_DEFAULT_MS, STEP_DELAY_MAX_MS, STEP_DELAY_MIN_MS};

pub type Term = Terminal<CrosstermBackend<Stdout>>;

/// Open the interactive TUI for a `.9t5c` or `.png` calendar. Source `.9t5`,
/// Brainfuck (`.b` / `.bf`), and Ook! (`.ook`) files are also accepted when the
/// `sck` feature is enabled.
///
/// `delay_ms` is the initial auto-run step delay (`0` = Instant), clamped to
/// [`STEP_DELAY_MIN_MS`]..=[`STEP_DELAY_MAX_MS`].
///
/// When stdin is piped (not a TTY), its contents seed the Brief tray — same role
/// stdin plays for `9to5 run`.
pub fn open(schedule: &Path, delay_ms: u64) -> Result<()> {
    // Must drain a piped brief before raw mode / alternate screen take over.
    let stdin_brief = read_piped_stdin()?;

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    stdout.execute(PushKeyboardEnhancementFlags(
        KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
            | KeyboardEnhancementFlags::REPORT_EVENT_TYPES,
    ))?;
    stdout.execute(EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut term = Terminal::new(backend)?;

    let result = open_schedule(&mut term, schedule, clamp_delay(delay_ms), stdin_brief);

    disable_raw_mode()?;
    term.backend_mut().execute(LeaveAlternateScreen)?;
    term.backend_mut().execute(PopKeyboardEnhancementFlags)?;
    term.show_cursor()?;
    result
}

/// Read stdin when it is a pipe/file; `None` when attached to a terminal.
fn read_piped_stdin() -> Result<Option<String>> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Ok(None);
    }
    let mut buf = String::new();
    stdin.lock().read_to_string(&mut buf)?;
    Ok(Some(buf))
}

fn clamp_delay(delay_ms: u64) -> u64 {
    delay_ms.clamp(STEP_DELAY_MIN_MS, STEP_DELAY_MAX_MS)
}

/// Read a schedule directly into its typed runtime input.
fn load_arg(path: &Path) -> Result<runtime::ScheduleInput> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "9t5c" | "png" => {
            let package = nineto5_sck::unpack_path(
                path.to_str()
                    .with_context(|| format!("path is not valid UTF-8: {}", path.display()))?,
            )
            .with_context(|| format!("loading {}", path.display()))?;
            let bytes = package
                .to_bytes()
                .with_context(|| format!("serializing calendar from {}", path.display()))?;
            Ok(runtime::ScheduleInput::Calendar(bytes))
        }
        #[cfg(feature = "sck")]
        "b" | "bf" | "ook" => {
            let source = nineto5_sck::BfPacker::from_path(path, None)
                .with_context(|| format!("converting {}", path.display()))?
                .source()
                .to_owned();
            Ok(runtime::ScheduleInput::Text(source))
        }
        #[cfg(feature = "sck")]
        _ => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("reading {}", path.display()))?;
            Ok(runtime::ScheduleInput::Text(text))
        }
        #[cfg(not(feature = "sck"))]
        _ => anyhow::bail!(
            "unsupported input {}: without the `sck` feature, nineto5-cli accepts only .9t5c or .png calendars",
            path.display()
        ),
    }
}

/// Open the selected schedule.
fn open_schedule(
    term: &mut Term,
    arg_path: &Path,
    delay_ms: u64,
    stdin_brief: Option<String>,
) -> Result<()> {
    let arg = load_arg(arg_path)?;
    let runtime = runtime::Runtime::new()?;
    let mut app = App::load(runtime, arg)?;
    app.step_delay_ms = delay_ms;
    if let Some(text) = stdin_brief {
        app.input_text = text;
    }

    app_loop(term, &mut app)
}

fn app_loop(term: &mut Term, app: &mut App) -> Result<()> {
    let mut redraw = true;
    while !app.should_quit {
        redraw |= app.refresh_temporary_status();
        if redraw {
            term.draw(|f| ui::render::draw(f, app))?;
            redraw = false;
        }

        let ticking = app.mode == Mode::Run && app.ticking && !app.is_terminal();
        let instant = ticking && app.step_delay_ms == 0;
        // 0ms: poll without sleeping and batch steps; otherwise one step per delay.
        let timeout = if instant {
            Duration::ZERO
        } else if ticking {
            Duration::from_millis(app.step_delay_ms.max(1))
        } else {
            app.temporary_status_remaining()
                .unwrap_or(Duration::from_secs(60 * 60))
        };

        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(k) => {
                    if k.kind == KeyEventKind::Press {
                        handle_key(app, k)?;
                    }
                }
                _ => {}
            }
            redraw = true;
        } else if ticking {
            if instant {
                app.frame()?;
            } else {
                app.step()?;
            }
            if app.is_terminal() {
                app.ticking = false;
            }
            redraw = true;
        }
    }
    Ok(())
}

fn handle_key(app: &mut App, key: KeyEvent) -> Result<()> {
    let code = key.code;
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

    // Brief is runtime input collected while the machine is waiting.
    if app.brief_popup.is_some() {
        match code {
            KeyCode::Esc => app.brief_popup_cancel()?,
            KeyCode::Enter => app.brief_popup_submit()?,
            KeyCode::Backspace => app.brief_popup_backspace(),
            KeyCode::Char(c) => app.brief_popup_type(c),
            _ => {}
        }
        return Ok(());
    }

    if matches!(code, KeyCode::Tab | KeyCode::BackTab) {
        app.cycle_focus(code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT));
        return Ok(());
    }

    match app.focus {
        app::Focus::Schedules => {
            match code {
                KeyCode::Up => app.select_schedule(-1)?,
                KeyCode::Down => app.select_schedule(1)?,
                KeyCode::Enter | KeyCode::Right => app.cycle_focus(false),
                KeyCode::Esc => app.should_quit = true,
                _ => {}
            }
            return Ok(());
        }
        app::Focus::Labels => {
            match code {
                KeyCode::Up => app.select_label(-1)?,
                KeyCode::Down => app.select_label(1)?,
                KeyCode::Enter | KeyCode::Right => app.focus_calendar(),
                KeyCode::Left => app.cycle_focus(true),
                KeyCode::Esc => app.should_quit = true,
                _ => {}
            }
            return Ok(());
        }
        app::Focus::Calendar => {}
    }

    if app.mode == Mode::Ready {
        match (code, ctrl) {
            (KeyCode::Char('?'), false) => {
                app.status_line =
                    "Read-only · arrows navigate · Tab schedules · Space run · S step · Esc close"
                        .into();
                return Ok(());
            }
            _ => {}
        }
    }

    match code {
        // `=` is unshifted `+` on many layouts; `0` jumps to Instant.
        KeyCode::Char('+') | KeyCode::Char('=') => {
            app.nudge_step_delay(app::STEP_DELAY_STEP_MS as i64);
        }
        KeyCode::Char('-') | KeyCode::Char('_') => {
            app.nudge_step_delay(-(app::STEP_DELAY_STEP_MS as i64));
        }
        KeyCode::Char('0') => app.set_instant_delay(),
        KeyCode::Esc => app.should_quit = true,
        KeyCode::Char('r') | KeyCode::Char('R') if app.mode == Mode::Ready => {
            app.start_run(true)?;
        }
        KeyCode::Char('a') | KeyCode::Char('A') if app.mode == Mode::Run => {
            app.reset()?;
        }
        KeyCode::Char('s') | KeyCode::Char('S') => app.step()?,
        KeyCode::Char(' ') => {
            if app.mode == Mode::Ready {
                app.start_run(true)?;
            } else {
                app.ticking = !app.ticking;
            }
        }
        KeyCode::Left if ctrl => app.prev_week()?,
        KeyCode::Right if ctrl => app.next_week()?,
        KeyCode::Up if ctrl => app.select_first_hour(),
        KeyCode::Down if ctrl => app.select_last_hour(),
        KeyCode::Left => app.move_selection(-1, 0)?,
        KeyCode::Right => app.move_selection(1, 0)?,
        KeyCode::Up => app.move_selection(0, -1)?,
        KeyCode::Down => app.move_selection(0, 1)?,
        KeyCode::Char('t') | KeyCode::Char('T') => app.this_week()?,
        KeyCode::Char('h') | KeyCode::Char('H') => app.goto_home()?,
        KeyCode::Char('b') | KeyCode::Char('B') => app.cycle_byte_format(),
        _ => {}
    }
    Ok(())
}
