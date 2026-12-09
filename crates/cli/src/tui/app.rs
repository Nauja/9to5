//! Application state: wraps the typed runtime, loaded schedule + run state,
//! and exposes the operations the UI/event-loop drive (load, week nav, run/step).

use crate::tui::lang::byte_format::ByteFormat;
use crate::tui::lang::print_tape::append_print_text;
use crate::tui::lang::time::{day_of, hour_of, monday_of, WORK_START};
use crate::tui::runtime::{
    LabelSummary, MachineSnapshot, RunStatus, Runtime, ScheduleInput, ScheduleSummary,
};
use crate::tui::ui::theme::{self, Kind};
use anyhow::Result;
use nineto5_core::{working_hour_at, working_hour_index, BITS_PER_DAY};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

fn kind_class(title: &str) -> &'static str {
    match theme::kind_of(title) {
        Kind::Flow => "k-flow",
        Kind::Data => "k-data",
        Kind::Out => "k-out",
        Kind::In => "k-in",
        Kind::Noop => "k-noop",
        Kind::Busy => "k-noop",
        Kind::Bad => "k-bad",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Browse the compiled calendar.
    Ready,
    Run,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Calendar,
    Schedules,
    Labels,
}

/// One scheduled instruction on the grid.
pub struct Event {
    pub day: i64,
    pub hour: i64,
    pub title: String,
    pub kind: String, // "k-flow" | "k-data" | ...
}

/// A spanning named-day label overlapping the visible week.
pub struct LabelSeg {
    pub day: i64,
    pub name: String,
    pub last_day: i64,
}

/// The cached calendar view for the visible week.
#[derive(Default)]
pub struct WeekView {
    pub events: Vec<Event>,
    pub day_bytes: Vec<(i64, u8)>, // (day, byte)
    pub labels: BTreeMap<i64, LabelSeg>,
    pub label_ends: BTreeSet<i64>,
}

impl WeekView {
    /// The event scheduled at (day, hour), if any.
    pub fn event_at(&self, day: i64, hour: i64) -> Option<&Event> {
        self.events.iter().find(|e| e.day == day && e.hour == hour)
    }
    pub fn byte_of(&self, day: i64) -> u8 {
        self.day_bytes
            .iter()
            .find(|(d, _)| *d == day)
            .map(|(_, b)| *b)
            .unwrap_or(0)
    }
    pub fn label_of(&self, day: i64) -> Option<&LabelSeg> {
        self.labels.get(&day)
    }
}

/// Live run status pulled from the machine.
#[derive(Default)]
pub struct RunState {
    pub status: String, // "ready" | "running" | "halted" | "error"
    pub steps: i64,
    pub cursor: Option<i64>,
    /// Day index of the data pointer (`on` aim); kept through halt until Adjourn.
    pub data_day: Option<i64>,
    pub output: Vec<String>,
    pub waiting_for_input: bool,
    pub blocked: bool,
    pub error: Option<String>,
    /// Call-stack frames as traceback lines (`  at …`), newest last.
    pub stack: Vec<String>,
    /// Bytes still waiting in the brief queue (shrinks as the machine consumes input).
    pub brief_remaining: String,
}

pub struct App {
    pub runtime: Runtime,
    pub name: String,
    pub author: String,
    pub blurb: String,
    pub today: i64,
    /// Monday of the selected week.
    pub week_start: i64,
    /// First Monday shown in the multiweek calendar viewport.
    pub visible_week_start: i64,
    /// Number of weeks that fit in the current terminal viewport.
    pub visible_week_count: Cell<usize>,
    /// Monday of the compiled entry schedule start.
    pub home_monday: i64,
    /// Calendar selection: day index from 0001-01-01 + clock hour.
    pub selected_day: i64,
    pub selected_hour: i64,
    pub schedules: Vec<ScheduleSummary>,
    /// Schedule highlighted in the schedule list.
    pub selected_schedule: usize,
    /// Label highlighted in the selected schedule's label list.
    pub selected_label: usize,
    pub focus: Focus,
    /// Schedule-declared / seed brief tray (read-only in the UI; fed at run start).
    pub input_text: String,
    /// Open "Input Brief:" popup buffer while `run.waiting_for_input`.
    pub brief_popup: Option<String>,
    pub mode: Mode,
    pub byte_format: ByteFormat,
    pub ticking: bool,
    /// Delay between auto-run instruction steps (Operations Desk slider).
    pub step_delay_ms: u64,
    pub view: WeekView,
    pub run: RunState,
    pub should_quit: bool,
    pub status_line: String,
    temporary_status_until: Option<Instant>,
}

/// Default / bounds for [`App::step_delay_ms`].
pub const STEP_DELAY_DEFAULT_MS: u64 = 200;
pub const STEP_DELAY_MIN_MS: u64 = 0;
pub const STEP_DELAY_MAX_MS: u64 = 1000;
pub const STEP_DELAY_STEP_MS: u64 = 10;

impl App {
    /// Load a schedule and initialise the app. Dependencies are resolved from
    /// `$NINETO5_HOME/schedules`.
    pub fn load(mut runtime: Runtime, input: ScheduleInput) -> Result<App> {
        let loaded = runtime.load(input)?;
        let home_monday = loaded.monday;
        let mut app = App {
            runtime,
            name: loaded.name,
            author: loaded.author,
            blurb: loaded.blurb,
            today: loaded.today,
            week_start: home_monday,
            visible_week_start: home_monday,
            visible_week_count: Cell::new(4),
            home_monday,
            selected_day: home_monday,
            selected_hour: WORK_START,
            schedules: loaded.schedules,
            selected_schedule: loaded.selected_schedule,
            selected_label: 0,
            focus: Focus::Calendar,
            input_text: String::new(),
            brief_popup: None,
            mode: Mode::Ready,
            byte_format: ByteFormat::Ascii,
            ticking: false,
            step_delay_ms: STEP_DELAY_DEFAULT_MS,
            view: WeekView::default(),
            run: RunState::default(),
            should_quit: false,
            status_line: "Ready — ←/→/↑/↓ slot · +/-/0 delay · Esc quit".into(),
            temporary_status_until: None,
        };
        app.refresh_view()?;
        app.update_status_for_focus();
        Ok(app)
    }

    /// Re-query the visible week's events/bytes/labels from the runtime.
    pub fn refresh_view(&mut self) -> Result<()> {
        let (from, to) = self.selection_range();
        let v = self.runtime.view(from, to.saturating_sub(1));
        let events = v
            .events
            .into_iter()
            .map(|e| Event {
                day: e.day,
                hour: e.hour,
                kind: kind_class(&e.title).to_string(),
                title: e.title,
            })
            .collect();
        let day_bytes = v.day_bytes;
        let labels = v
            .labels
            .into_iter()
            .map(|(day, label)| {
                (
                    day,
                    LabelSeg {
                        day: label.day,
                        name: label.name,
                        last_day: label.last_day,
                    },
                )
            })
            .collect();
        self.view = WeekView {
            events,
            day_bytes,
            labels,
            label_ends: v.label_ends,
        };
        Ok(())
    }

    pub fn selection_range(&self) -> (i64, i64) {
        (
            self.visible_week_start,
            self.visible_week_start + self.visible_week_count.get().max(1) as i64 * 7,
        )
    }

    /// Apply a typed machine snapshot. Print output is drained from the machine hook.
    fn apply_state(&mut self, state: MachineSnapshot) {
        let mut output = std::mem::take(&mut self.run.output);
        for chunk in self.runtime.take_output_chunks() {
            append_print_text(&mut output, &chunk);
        }
        let status = match state.status {
            RunStatus::Ready => "ready",
            RunStatus::Running => "running",
            RunStatus::Paused => "paused",
            RunStatus::Halted => "halted",
            RunStatus::Error => "error",
        }
        .to_string();
        // Keep data pointer day through halt so the desk/calendar still show ◈ / dc.
        let data_day = if status == "ready" {
            None
        } else {
            state.data_day
        };
        let was_waiting = self.run.waiting_for_input;
        self.run = RunState {
            status,
            steps: state.steps,
            cursor: state.cursor,
            data_day,
            output,
            waiting_for_input: state.waiting_for_input,
            blocked: state.blocked,
            error: state.error,
            stack: state.stack,
            brief_remaining: state.brief_remaining,
        };
        if self.run.waiting_for_input {
            if self.brief_popup.is_none() {
                self.brief_popup = Some(String::new());
            }
            self.ticking = false;
            self.status_line = "Input Brief — type · Enter submit · Esc cancel".into();
        } else {
            self.brief_popup = None;
            if was_waiting {
                self.update_status_for_focus();
            }
        }
        // Keep calendar selection / visible week locked to the PC while a run is
        // live or finished (halted/error), until Adjourn returns to Ready.
        if matches!(self.run.status.as_str(), "running" | "halted" | "error") {
            if let Some(cursor) = self.run.cursor {
                self.selected_day = day_of(cursor);
                self.selected_hour = hour_of(cursor);
                if self.selected_day < self.week_start || self.selected_day > self.week_start + 4 {
                    self.week_start = monday_of(self.selected_day);
                }
                self.ensure_selected_week_visible();
            }
        }
    }

    /// Enter run mode and build the machine.
    pub fn start_run(&mut self, ticking: bool) -> Result<()> {
        // A fresh run starts with a clean tape: drop any output left over from the
        // previous run (both our own tape and anything stray in the native sink).
        self.run.output.clear();
        self.runtime.take_output_chunks();
        // Seed brief input with the Brief tray text for this run.
        // Append a trailing newline when missing so typed brief conversions
        // see a terminator after input text.
        self.runtime.clear_input();
        let mut seed = self.input_text.clone();
        if !seed.is_empty() && !seed.ends_with('\n') {
            seed.push('\n');
        }
        self.runtime.push_input(seed.as_bytes());
        let state = self.runtime.start_run()?;
        self.apply_state(state);
        self.mode = Mode::Run;
        self.ticking = ticking;
        self.refresh_view()?;
        self.update_status_for_focus();
        Ok(())
    }

    /// Feed more bytes for `brief`/`brief-str` to pull, and unblock a machine
    /// parked on `waitingForInput`.
    pub fn feed_input(&mut self, bytes: &[u8]) -> Result<()> {
        self.runtime.push_input(bytes);
        let state = self.runtime.feed_input();
        self.apply_state(state);
        self.refresh_view()?;
        Ok(())
    }

    fn update_status_for_focus(&mut self) {
        self.temporary_status_until = None;
        let delay = if self.step_delay_ms == 0 {
            "Instant".to_string()
        } else {
            format!("{}ms", self.step_delay_ms)
        };
        self.status_line = match self.focus {
            Focus::Schedules => "Schedules · ↑/↓ select · Tab labels · Esc close".to_owned(),
            Focus::Labels => "Labels · ↑/↓ select · Tab calendar · Esc close".to_owned(),
            Focus::Calendar => match self.mode {
                Mode::Ready => format!(
                    "Read-only · arrows navigate · Tab schedules · Space run · S step · +/- delay ({delay}) · Esc close"
                ),
                Mode::Run => format!(
                    "Run · arrows navigate · Tab schedules · Space play/pause · +/-/0 delay ({delay}) · A adjourn"
                ),
            },
        };
    }

    pub fn cycle_focus(&mut self, reverse: bool) {
        self.focus = match (self.focus, reverse) {
            (Focus::Calendar, false) => Focus::Schedules,
            (Focus::Schedules, false) => Focus::Labels,
            (Focus::Labels, false) => Focus::Calendar,
            (Focus::Calendar, true) => Focus::Labels,
            (Focus::Labels, true) => Focus::Schedules,
            (Focus::Schedules, true) => Focus::Calendar,
        };
        self.update_status_for_focus();
    }

    pub fn focus_calendar(&mut self) {
        if self.focus != Focus::Calendar {
            self.focus = Focus::Calendar;
            self.update_status_for_focus();
        }
    }

    /// Select a schedule and center the calendar on its authored start day.
    pub fn select_schedule(&mut self, delta: isize) -> Result<()> {
        if self.schedules.is_empty() {
            return Ok(());
        }
        let last = self.schedules.len() - 1;
        self.selected_schedule = self
            .selected_schedule
            .saturating_add_signed(delta)
            .min(last);
        self.selected_label = 0;
        let schedule = &self.schedules[self.selected_schedule];
        self.selected_day = schedule.source_start_day.max(0);
        self.selected_hour = WORK_START;
        self.week_start = monday_of(self.selected_day);
        self.ensure_selected_week_visible();
        self.refresh_view()?;
        Ok(())
    }

    /// Select a label in the active schedule and center the calendar on its source day.
    pub fn select_label(&mut self, delta: isize) -> Result<()> {
        let Some(schedule) = self.schedules.get(self.selected_schedule) else {
            return Ok(());
        };
        if schedule.labels.is_empty() {
            return Ok(());
        }
        self.selected_label = self
            .selected_label
            .saturating_add_signed(delta)
            .min(schedule.labels.len() - 1);
        self.selected_day = schedule.labels[self.selected_label].source_day.max(0);
        self.selected_hour = WORK_START;
        self.week_start = monday_of(self.selected_day);
        self.ensure_selected_week_visible();
        self.refresh_view()?;
        Ok(())
    }

    pub fn selected_schedule_labels(&self) -> &[LabelSummary] {
        self.schedules
            .get(self.selected_schedule)
            .map(|schedule| schedule.labels.as_slice())
            .unwrap_or(&[])
    }

    fn show_temporary_status(&mut self, message: &str) {
        self.status_line = message.to_owned();
        self.temporary_status_until = Some(Instant::now() + Duration::from_millis(1500));
    }

    pub fn refresh_temporary_status(&mut self) -> bool {
        if self
            .temporary_status_until
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.update_status_for_focus();
            true
        } else {
            false
        }
    }

    pub fn temporary_status_remaining(&self) -> Option<Duration> {
        self.temporary_status_until
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
    }

    pub fn nudge_step_delay(&mut self, delta: i64) {
        let next = (self.step_delay_ms as i64 + delta)
            .clamp(STEP_DELAY_MIN_MS as i64, STEP_DELAY_MAX_MS as i64) as u64;
        // Snap to step grid when nudging by the usual step size.
        self.step_delay_ms = if delta.abs() == STEP_DELAY_STEP_MS as i64 {
            (next / STEP_DELAY_STEP_MS) * STEP_DELAY_STEP_MS
        } else {
            next
        };
        self.update_status_for_focus();
    }

    /// Jump to Instant (0ms) auto-run delay.
    pub fn set_instant_delay(&mut self) {
        self.step_delay_ms = 0;
        self.update_status_for_focus();
    }

    /// Type into the "Input Brief:" popup.
    pub fn brief_popup_type(&mut self, c: char) {
        if let Some(buf) = self.brief_popup.as_mut() {
            buf.push(c);
        }
    }

    pub fn brief_popup_backspace(&mut self) {
        if let Some(buf) = self.brief_popup.as_mut() {
            buf.pop();
        }
    }

    /// Submit the popup line (trailing newline added) and resume auto-run.
    pub fn brief_popup_submit(&mut self) -> Result<()> {
        let Some(mut text) = self.brief_popup.take() else {
            return Ok(());
        };
        if !text.ends_with('\n') {
            text.push('\n');
        }
        self.feed_input(text.as_bytes())?;
        if self.run.status == "running" && !self.run.waiting_for_input {
            self.ticking = true;
            // Kick execution immediately (batch when delay is 0ms).
            if self.step_delay_ms == 0 {
                self.frame()?;
            } else {
                self.step()?;
            }
        }
        Ok(())
    }

    /// Dismiss the popup and cancel the waiting brief (EOF). Does not resume play.
    pub fn brief_popup_cancel(&mut self) -> Result<()> {
        self.brief_popup = None;
        self.runtime.cancel_brief_input();
        let state = self.runtime.snapshot();
        self.apply_state(state);
        self.ticking = false;
        self.refresh_view()?;
        Ok(())
    }

    /// One interpreter step (manual).
    ///
    /// From Ready mode, only enters Run and points at the first instruction —
    /// the next `S` executes it.
    pub fn step(&mut self) -> Result<()> {
        if self.mode == Mode::Ready {
            return self.start_run(false);
        }
        let state = self.runtime.step();
        self.apply_state(state);
        // TUI runs have no graphical display; acknowledge vblank immediately.
        if self.run.blocked {
            self.runtime.vblank_tick();
            self.run.blocked = false;
        }
        self.refresh_view()?;
        Ok(())
    }

    /// Advance execution until the machine halts, waits for input, or reaches vblank.
    /// Vblank is acknowledged immediately because this runner has no graphical display.
    /// bounded so the UI event loop stays responsive to keypresses either way.
    pub fn frame(&mut self) -> Result<()> {
        // Time-bounded (not step-bounded): run ~one frame's worth, but never block the
        // UI for more than a few ms so keypresses stay responsive even in a tight loop.
        // A drawing schedule returns early when it blocks on vblank; a heavy frame simply
        // spans several ticks. (Each interpreter step re-parses, so a step cap here would
        // either freeze the UI or starve a big frame — wall-clock is the right budget.)
        // Larger budget for 0ms delay — still capped so Tab/Space/Esc stay snappy.
        let state = self
            .runtime
            .run_bounded(u64::MAX, Some(std::time::Duration::from_millis(32)));
        self.apply_state(state);
        if self.run.blocked {
            self.runtime.vblank_tick();
            self.run.blocked = false;
        }
        self.refresh_view()?;
        Ok(())
    }

    pub fn reset(&mut self) -> Result<()> {
        self.runtime.reset();
        self.runtime.take_output_chunks(); // discard anything stray in the native sink
        self.runtime.clear_input();
        self.mode = Mode::Ready;
        self.ticking = false;
        self.brief_popup = None;
        self.run = RunState::default();
        self.refresh_view()?;
        self.update_status_for_focus();
        Ok(())
    }

    pub fn is_terminal(&self) -> bool {
        self.run.status != "running" || self.run.waiting_for_input
    }

    /// Weekday index of the selection within the visible week (`0` = Mon … `4` = Fri).
    fn selection_weekday(&self) -> i64 {
        (self.selected_day - self.week_start).clamp(0, 4)
    }

    /// Scroll only when the selected week leaves the currently visible range.
    fn ensure_selected_week_visible(&mut self) -> bool {
        let count = self.visible_week_count.get().clamp(1, 4) as i64;
        let selected_week = monday_of(self.selected_day);
        let end = self.visible_week_start + count * 7;
        if selected_week < self.visible_week_start {
            self.visible_week_start = selected_week;
            true
        } else if selected_week >= end {
            self.visible_week_start = selected_week - (count - 1) * 7;
            true
        } else {
            false
        }
    }

    pub fn next_week(&mut self) -> Result<()> {
        self.week_start += 7;
        self.selected_day += 7;
        if self.ensure_selected_week_visible() {
            self.refresh_view()?;
        }
        Ok(())
    }
    pub fn prev_week(&mut self) -> Result<()> {
        self.selected_day = (self.selected_day - 7).max(0);
        self.week_start = monday_of(self.selected_day);
        if self.ensure_selected_week_visible() {
            self.refresh_view()?;
        }
        Ok(())
    }
    pub fn this_week(&mut self) -> Result<()> {
        let wd = self.selection_weekday();
        self.week_start = monday_of(self.today);
        self.selected_day = self.week_start + wd;
        if self.ensure_selected_week_visible() {
            self.refresh_view()?;
        }
        Ok(())
    }
    pub fn goto_home(&mut self) -> Result<()> {
        let wd = self.selection_weekday();
        self.week_start = self.home_monday;
        self.selected_day = self.week_start + wd;
        if self.ensure_selected_week_visible() {
            self.refresh_view()?;
        }
        Ok(())
    }

    /// Move the calendar selection one slot; left/right past week edges change the week.
    pub fn move_selection(&mut self, dx: i64, dy: i64) -> Result<()> {
        let previous_visible_start = self.visible_week_start;
        if dy != 0 {
            let hour_index = working_hour_index(self.selected_hour as u32).unwrap_or(0) as i64;
            if dy < 0 && hour_index == 0 {
                if self.selected_day >= 7 {
                    self.selected_day -= 7;
                    self.selected_hour = working_hour_at(BITS_PER_DAY - 1).unwrap_or(16) as i64;
                }
            } else if dy > 0 && hour_index >= i64::from(BITS_PER_DAY - 1) {
                self.selected_day += 7;
                self.selected_hour = working_hour_at(0).unwrap_or(9) as i64;
            } else {
                let next = (hour_index + dy).clamp(0, i64::from(BITS_PER_DAY - 1));
                self.selected_hour = working_hour_at(next as u32).unwrap_or(9) as i64;
            }
        }
        if dx != 0 {
            self.selected_day = move_workdays(self.selected_day, dx);
        }
        self.week_start = monday_of(self.selected_day);
        self.ensure_selected_week_visible();
        if self.visible_week_start != previous_visible_start {
            self.refresh_view()?;
        }
        Ok(())
    }

    pub fn select_first_hour(&mut self) {
        self.selected_hour = WORK_START;
    }

    pub fn select_last_hour(&mut self) {
        self.selected_hour = working_hour_at(BITS_PER_DAY - 1).unwrap_or(16) as i64;
    }

    pub fn cycle_byte_format(&mut self) {
        self.byte_format = self.byte_format.next();
    }

    /// Wall-clock rows shown in the grid, including disabled 12:00 lunch.
    pub fn hours() -> impl Iterator<Item = i64> {
        (9..=16).map(i64::from)
    }
}

fn move_workdays(day: i64, delta: i64) -> i64 {
    let direction = delta.signum();
    let mut day = day.max(0);
    let mut remaining = delta.unsigned_abs();
    while remaining > 0 {
        if day == 0 && direction < 0 {
            break;
        }
        day += direction;
        if nineto5_core::weekday_of(day as i32) < 5 {
            remaining -= 1;
        }
    }
    day
}
