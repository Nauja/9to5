//! Typed TUI runtime backed directly by [`nineto5_lang::Machine`].

use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::host_services::{BriefQueue, CliReader, CliWriter};
use nineto5_core::u14;
use nineto5_host::HostMachine;
use nineto5_lang::{CalendarType, MachineOptions, MachineStatus, Memory, ReturnFrame};
use nineto5_lang::{Package, SourceMap, WORK_START};
#[cfg(feature = "sck")]
use nineto5_sck::SourcePacker;

type CliMachine = HostMachine<Package>;
type CliHandler = crate::host_services::CliSyscallHandler<CliReader, CliWriter>;

#[derive(Debug)]
pub enum ScheduleInput {
    Text(String),
    Calendar(Vec<u8>),
}

#[derive(Clone, Debug)]
pub struct ScheduleInfo {
    pub name: String,
    pub author: String,
    pub blurb: String,
    pub today: i64,
    pub monday: i64,
    pub schedules: Vec<ScheduleSummary>,
    pub selected_schedule: usize,
}

#[derive(Clone, Debug)]
pub struct ScheduleSummary {
    pub name: String,
    pub source_start_day: i64,
    pub labels: Vec<LabelSummary>,
}

#[derive(Clone, Debug)]
pub struct LabelSummary {
    pub name: String,
    pub source_day: i64,
}

#[derive(Clone, Debug)]
pub struct CalendarEvent {
    pub day: i64,
    pub hour: i64,
    pub title: String,
}

#[derive(Clone, Debug)]
pub struct CalendarLabel {
    pub day: i64,
    pub name: String,
    pub last_day: i64,
}

#[derive(Clone, Debug, Default)]
pub struct CalendarView {
    pub events: Vec<CalendarEvent>,
    pub day_bytes: Vec<(i64, u8)>,
    pub labels: BTreeMap<i64, CalendarLabel>,
    pub label_ends: BTreeSet<i64>,
}

#[derive(Default)]
struct CalendarIndex {
    code_events: BTreeMap<i64, Vec<(u14, u8)>>,
    code_bytes: BTreeMap<i64, u8>,
    source_to_addresses: BTreeMap<i64, Vec<i32>>,
    labels: Vec<CalendarLabel>,
    labels_by_day: BTreeMap<i64, Vec<usize>>,
    label_ends: BTreeSet<i64>,
}

impl CalendarIndex {
    fn new(package: &Package) -> Self {
        let source_map = &package.source_map;
        let mut index = Self::default();
        for (&compiled_day, metadata) in &source_map.days {
            for (hour_index, slot) in metadata.slots.iter().enumerate() {
                if slot.instruction == 0 {
                    continue;
                }
                let day = i64::from(slot.source.source_day);
                *index.code_bytes.entry(day).or_default() |= 1 << hour_index;
                index
                    .code_events
                    .entry(day)
                    .or_default()
                    .push((compiled_day, hour_index as u8));
            }
        }

        for label_index in source_map.label_indices() {
            let Ok(label) = package.get_label(label_index) else {
                continue;
            };
            let Some(metadata) = source_map.labels.get(&label_index) else {
                continue;
            };
            let start_day = i64::from(metadata.source_day);
            let code_label = package.is_label_type(label.kind.into());
            let span = if code_label {
                1
            } else {
                i32::from(label_span(package, &label).max(1))
            };
            let last_day = advance_source_workdays(start_day, span - 1);
            let calendar_label = CalendarLabel {
                day: start_day,
                name: metadata.bare_name().to_string(),
                last_day,
            };
            let label_position = index.labels.len();
            index.labels.push(calendar_label);
            index.label_ends.insert(last_day);
            let mut day = start_day;
            while day <= last_day {
                index
                    .labels_by_day
                    .entry(day)
                    .or_default()
                    .push(label_position);
                day = advance_source_workdays(day, 1);
            }

            if !code_label {
                // RAM labels point directly at their payload; only stack
                // values carry a type-index prefix.
                for offset in 0..span {
                    let source_day = advance_source_workdays(start_day, offset);
                    index
                        .source_to_addresses
                        .entry(source_day)
                        .or_default()
                        .push(i32::from(label.day) + offset);
                }
            }
        }
        index
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Ready,
    Running,
    Paused,
    Halted,
    Error,
}

#[derive(Clone, Debug)]
pub struct MachineSnapshot {
    pub status: RunStatus,
    pub steps: i64,
    pub cursor: Option<i64>,
    pub data_day: Option<i64>,
    pub waiting_for_input: bool,
    pub blocked: bool,
    pub error: Option<String>,
    pub stack: Vec<String>,
    pub brief_remaining: String,
}

impl Default for MachineSnapshot {
    fn default() -> Self {
        Self {
            status: RunStatus::Ready,
            steps: 0,
            cursor: None,
            data_day: None,
            waiting_for_input: false,
            blocked: false,
            error: None,
            stack: Vec::new(),
            brief_remaining: String::new(),
        }
    }
}

fn schedule_root() -> PathBuf {
    if let Some(home) = std::env::var_os("NINETO5_HOME") {
        return PathBuf::from(home);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Advance a source date by calendar cells while omitting Saturday and Sunday
/// from the weekday-only TUI layout.
fn advance_source_workdays(mut day: i64, offset: i32) -> i64 {
    while is_source_weekend(day) {
        day += 1;
    }
    for _ in 0..offset {
        day += 1;
        while is_source_weekend(day) {
            day += 1;
        }
    }
    day
}

fn is_source_weekend(day: i64) -> bool {
    day >= 0 && nineto5_core::weekday_of(day as u32) >= 5
}

/// Resolve a compiled memory day to the date it represented in its source
/// schedule. Data labels have no instruction source map, so use label metadata
/// as a fallback for addresses within the label's storage span.
fn source_day_for_address<M: Memory>(memory: &M, source_map: &SourceMap, address: i32) -> i64 {
    // Program-map addresses are logical days, while compiled_to_source_day is
    // keyed by physical RAM addresses. Prefer instruction metadata here so a
    // RAM address with the same numeric value cannot misdate an instruction.
    if address >= 0 && address < i32::from(source_map.program_map_size) {
        if let Some(day) = source_map.days.get(&(address as u14)).and_then(|day| {
            day.slots
                .iter()
                .find(|slot| slot.instruction != 0)
                .map(|slot| slot.source.source_day)
        }) {
            return i64::from(day);
        }
        return i64::from(address);
    }
    if let Some((day, offset)) = source_map.label_indices().find_map(|index| {
        let label = memory.get_label(index).ok()?;
        let metadata = source_map.labels.get(&index)?;
        let offset = address.checked_sub(i32::from(label.day))?;
        let span = label_span(memory, &label);
        (offset >= 0 && offset < i32::from(span)).then_some((metadata.source_day, offset))
    }) {
        return advance_source_workdays(i64::from(day), offset);
    }
    if let Some(day) = u14::try_from(address)
        .ok()
        .and_then(|address| source_map.source_day_for_day(address))
    {
        return i64::from(day);
    }
    i64::from(address)
}

/// Resolve the source date for one executed instruction slot. Several source
/// dates can share a compiled day, so cursor and traceback locations must use
/// the specific slot's source metadata instead of the day's first instruction.
fn source_day_for_slot<M: Memory>(memory: &M, source_map: &SourceMap, slot: (u14, u8)) -> i64 {
    source_map
        .source_for_slot(slot.0, slot.1)
        .filter(|source| source.line_no != 0 || !source.raw.is_empty())
        .map(|source| i64::from(source.source_day))
        .unwrap_or_else(|| source_day_for_address(memory, source_map, i32::from(slot.0)))
}

fn label_span<M: Memory>(memory: &M, label: &nineto5_lang::Label) -> u14 {
    memory
        .get_type(label.kind)
        .map(|kind| kind.value_span())
        .unwrap_or(1)
}

struct LoadedState {
    /// Package-level source locations for the compiled calendar.
    package: Package,
    calendar_index: CalendarIndex,
    /// Live machine — `None` while browsing the compiled image.
    machine: Option<CliMachine>,
    handler: Option<CliHandler>,
}

impl LoadedState {
    fn service_machine_event(handler: &CliHandler, machine: &mut CliMachine) {
        match machine.status {
            MachineStatus::DispatchRequired(id) => {
                let result = machine
                    .pop_syscall_argument_count()
                    .and_then(|count| handler.dispatch(id, count, machine));
                let _ = machine.complete_pending_syscall(id, result);
            }
            MachineStatus::TaskRootReturnRequired => {
                let _ = machine.complete_task_root_return(false);
            }
            _ => {}
        }
    }
}

// ── TUI runtime ───────────────────────────────────────────────────────────────

pub struct Runtime {
    loaded: Option<LoadedState>,
    print_sink: Arc<Mutex<Vec<String>>>,
    input_queue: Arc<Mutex<BriefQueue>>,
}

impl Runtime {
    pub fn new() -> Result<Self> {
        Ok(Self {
            loaded: None,
            print_sink: Arc::new(Mutex::new(Vec::new())),
            input_queue: Arc::new(Mutex::new(BriefQueue::default())),
        })
    }

    /// Drain print-hook chunks since the last call.
    pub fn take_output_chunks(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.print_sink.lock().unwrap())
    }

    /// Enqueue bytes for `brief`/`brief-str`; normalises `\r\n` → `\n`.
    pub fn push_input(&mut self, bytes: &[u8]) {
        self.input_queue.lock().unwrap().push(bytes);
    }

    /// Discard all pending input (call before seeding a fresh run).
    pub fn clear_input(&mut self) {
        let mut q = self.input_queue.lock().unwrap();
        q.bytes.clear();
        q.pending_cr = false;
        q.eof = false;
        q.waiting = false;
    }

    pub fn cancel_brief_input(&mut self) {
        let mut queue = self.input_queue.lock().unwrap();
        queue.eof = true;
        queue.waiting = false;
        drop(queue);
        if let Some(m) = self.loaded.as_mut().and_then(|l| l.machine.as_mut()) {
            m.resume();
        }
    }

    pub fn load(&mut self, input: ScheduleInput) -> Result<ScheduleInfo> {
        #[cfg(feature = "sck")]
        let root = schedule_root();
        // Text is compiled once at the input boundary. The TUI retains and
        // runs only the resulting calendar image; embedded sources are not parsed as
        // schedules or used to rebuild a loaded compiled calendar.
        let package = match input {
            ScheduleInput::Calendar(calendar_bytes) => Package::from_bytes(&calendar_bytes)
                .map_err(|e| anyhow::anyhow!("deserializing Package: {e}"))?,
            #[cfg(feature = "sck")]
            ScheduleInput::Text(text) => nineto5_sck::compile_packer_with_setup(
                SourcePacker::from_source(root.clone(), text).with_home(root),
                &nineto5_host::compiler::compile_options(),
                |compiler| {
                    nineto5_host::compiler::configure_compiler(compiler)?;
                    Ok(())
                },
            )?,
            #[cfg(not(feature = "sck"))]
            ScheduleInput::Text(_) => {
                anyhow::bail!("source schedules require the nineto5-cli `sck` feature")
            }
        };
        let calendar_index = CalendarIndex::new(&package);
        let today = today_utc();
        let entry = &package.source_map.schedules
            [usize::try_from(package.source_map.entry).unwrap_or(usize::MAX)];
        let name = entry
            .header
            .name
            .as_deref()
            .unwrap_or("Untitled")
            .to_string();
        let schedules: Vec<_> = package
            .source_map
            .schedules
            .iter()
            .enumerate()
            .map(|(index, schedule)| {
                let mut labels: Vec<_> = package
                    .source_map
                    .labels
                    .values()
                    .filter_map(|metadata| {
                        (usize::try_from(metadata.schedule).unwrap_or(usize::MAX) == index).then(
                            || LabelSummary {
                                name: metadata.bare_name().to_string(),
                                source_day: i64::from(metadata.source_day),
                            },
                        )
                    })
                    .collect();
                labels.sort_by(|a, b| {
                    a.source_day
                        .cmp(&b.source_day)
                        .then_with(|| a.name.cmp(&b.name))
                });
                ScheduleSummary {
                    name: schedule
                        .header
                        .name
                        .as_deref()
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("Schedule {}", index + 1)),
                    source_start_day: i64::from(schedule.source_start_day),
                    labels,
                }
            })
            .collect();
        let monday = monday_of(i64::from(entry.source_start_day));
        let info = ScheduleInfo {
            name,
            author: entry.header.author.as_deref().unwrap_or("").to_string(),
            blurb: entry.header.blurb.as_deref().unwrap_or("").to_string(),
            today,
            monday,
            schedules,
            selected_schedule: package
                .source_map
                .entry
                .try_into()
                .unwrap_or(usize::MAX)
                .min(package.source_map.schedules.len().saturating_sub(1)),
        };
        self.loaded = Some(LoadedState {
            package,
            calendar_index,
            machine: None,
            handler: None,
        });
        Ok(info)
    }

    pub fn view(&self, from_day: i64, to_day: i64) -> CalendarView {
        let Some(l) = &self.loaded else {
            return CalendarView::default();
        };
        let memory = l
            .machine
            .as_ref()
            .map(|machine| machine as &dyn Memory)
            .unwrap_or(&l.package);
        let mut view = CalendarView::default();
        for (&day, events) in l.calendar_index.code_events.range(from_day..=to_day) {
            for &(compiled_day, hour_index) in events {
                let Some(slot) = l
                    .package
                    .source_map
                    .days
                    .get(&compiled_day)
                    .and_then(|metadata| metadata.slots.get(usize::from(hour_index)))
                else {
                    continue;
                };
                let hour = nineto5_core::working_hour_at(u32::from(hour_index))
                    .unwrap_or(WORK_START) as i64;
                view.events.push(CalendarEvent {
                    day,
                    hour,
                    title: slot.source.raw.clone(),
                });
            }
        }
        for day in from_day..=to_day {
            let code_byte = l.calendar_index.code_bytes.get(&day).copied().unwrap_or(0);
            let mut byte = code_byte;
            let mut value_byte = 0;
            if let Some(addresses) = l.calendar_index.source_to_addresses.get(&day) {
                for &address in addresses {
                    let address_byte = u14::try_from(address)
                        .ok()
                        .and_then(|address| memory.read_ram_byte(address).ok())
                        .unwrap_or(0);
                    byte |= address_byte;
                    value_byte |= address_byte;
                }
            }
            // Data-label bytes encode a day's busy slots. Surface those bits
            // in the same event grid as authored instructions.
            for slot in 0..nineto5_core::BITS_PER_DAY {
                if value_byte & (1 << slot) == 0 {
                    continue;
                }
                let hour = nineto5_core::working_hour_at(slot).unwrap_or(0) as i64;
                if code_byte & (1 << slot) == 0 {
                    view.events.push(CalendarEvent {
                        day,
                        hour,
                        title: "busy".to_string(),
                    });
                }
            }
            view.day_bytes.push((day, byte));
        }
        view.labels = l
            .calendar_index
            .labels_by_day
            .range(from_day..=to_day)
            .filter_map(|(day, labels)| {
                labels
                    .first()
                    .and_then(|index| l.calendar_index.labels.get(*index))
                    .cloned()
                    .map(|label| (*day, label))
            })
            .collect();
        view.label_ends = l
            .calendar_index
            .label_ends
            .range(from_day..=to_day)
            .copied()
            .collect();
        view
    }

    pub fn snapshot(&self) -> MachineSnapshot {
        let l = match &self.loaded {
            Some(l) => l,
            None => return MachineSnapshot::default(),
        };
        let m = match &l.machine {
            Some(m) => m,
            None => return MachineSnapshot::default(),
        };
        let waiting_for_input = self.input_queue.lock().unwrap().waiting;
        let status = match (m.status, waiting_for_input) {
            (MachineStatus::Paused, true) => RunStatus::Running,
            (MachineStatus::WaitingForInput, true) => RunStatus::Running,
            (MachineStatus::Running, _) => RunStatus::Running,
            (MachineStatus::DispatchRequired(_), _) => RunStatus::Running,
            (MachineStatus::TaskRootReturnRequired, _) => RunStatus::Running,
            (MachineStatus::Paused, _) => RunStatus::Paused,
            (MachineStatus::WaitingForInput, _) => RunStatus::Paused,
            (MachineStatus::Halted, _) => RunStatus::Halted,
            (MachineStatus::Error(_), _) => RunStatus::Error,
        };
        let cursor =
            crate::slot_for_program_counter(&l.package.source_map, m.frame.instruction_pointer())
                .map(|slot| {
                    let cursor_day = source_day_for_slot(m, &l.package.source_map, slot);
                    cursor_day * 24
                        + nineto5_core::working_hour_at(u32::from(slot.1)).unwrap_or(WORK_START)
                            as i64
                });
        let data_day =
            source_day_for_address(m, &l.package.source_map, i32::from(m.frame.data_pointer()));
        let stack = crate::stack_trace(m, &l.package.source_map)
            .into_iter()
            .map(|(slot, instruction)| {
                let source_day = source_day_for_slot(m, &l.package.source_map, slot);
                let location = crate::format_source_slot(source_day, slot.1);
                let mut line = format!("  at {location}");
                if let Some(instruction) = instruction {
                    line.push_str(": ");
                    line.push_str(&instruction);
                }
                line
            })
            .collect();
        let brief_remaining = {
            let q = self.input_queue.lock().unwrap();
            String::from_utf8_lossy(&q.remaining()).into_owned()
        };

        MachineSnapshot {
            status,
            steps: m.steps as i64,
            cursor,
            data_day: Some(data_day),
            waiting_for_input,
            blocked: m.blocked,
            error: m.status.error().map(|error| {
                let mut message = String::new();
                let _ = nineto5_lang::write_machine_error(&mut message, error);
                message
            }),
            stack,
            brief_remaining,
        }
    }

    pub fn start_run(&mut self) -> Result<MachineSnapshot> {
        let calendar = self
            .loaded
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("no schedule loaded"))?
            .package
            .clone();

        {
            let mut queue = self.input_queue.lock().unwrap();
            queue.waiting = false;
            queue.eof = false;
        }
        let reader = CliReader::new(Arc::clone(&self.input_queue));
        let writer = CliWriter::new(Arc::clone(&self.print_sink));
        let source_map = &self.loaded.as_ref().unwrap().package.source_map;
        let handler = crate::host_services::build_cli_syscall_handler(
            reader,
            writer,
            Some(source_map.clone()),
        );
        let machine =
            HostMachine::from_bytecode_calendar_with_return_frame(calendar, MachineOptions);
        let loaded = self.loaded.as_mut().unwrap();
        loaded.machine = Some(machine);
        loaded.handler = Some(handler);

        Ok(self.snapshot())
    }

    pub fn step(&mut self) -> MachineSnapshot {
        if let Some(l) = &mut self.loaded {
            if let Some(m) = &mut l.machine {
                let waiting = self.input_queue.lock().unwrap().waiting;
                if !waiting {
                    m.resume();
                }
                if !m.blocked && !waiting && m.status == MachineStatus::Running {
                    m.step();
                }
                if let Some(handler) = &l.handler {
                    LoadedState::service_machine_event(handler, m);
                }
            }
        }
        self.snapshot()
    }

    pub fn run_bounded(
        &mut self,
        max_steps: u64,
        max_duration: Option<std::time::Duration>,
    ) -> MachineSnapshot {
        let deadline = max_duration.map(|duration| Instant::now() + duration);

        if let Some(l) = &mut self.loaded {
            if let Some(m) = &mut l.machine {
                let waiting = self.input_queue.lock().unwrap().waiting;
                if !waiting {
                    m.resume();
                }
                let mut n = 0u64;
                while matches!(
                    m.status,
                    MachineStatus::Running
                        | MachineStatus::DispatchRequired(_)
                        | MachineStatus::TaskRootReturnRequired
                ) && !m.blocked
                    && !waiting
                    && n < max_steps
                {
                    if m.status == MachineStatus::Running {
                        m.step();
                    }
                    if let Some(handler) = &l.handler {
                        LoadedState::service_machine_event(handler, m);
                    }
                    n += 1;
                    if let Some(dl) = deadline {
                        if (n & 1023) == 0 && Instant::now() >= dl {
                            break;
                        }
                    }
                }
            }
        }
        self.snapshot()
    }

    pub fn vblank_tick(&mut self) {
        if let Some(l) = &mut self.loaded {
            if let Some(m) = &mut l.machine {
                if m.blocked {
                    m.blocked = false;
                }
            }
        }
    }

    pub fn feed_input(&mut self) -> MachineSnapshot {
        self.input_queue.lock().unwrap().waiting = false;
        if let Some(l) = &mut self.loaded {
            if let Some(m) = &mut l.machine {
                m.resume();
            }
        }
        self.snapshot()
    }

    pub fn halt_run(&mut self) -> MachineSnapshot {
        if let Some(l) = &mut self.loaded {
            if let Some(m) = &mut l.machine {
                if m.status == MachineStatus::Running {
                    m.status = MachineStatus::Halted;
                    m.blocked = false;
                }
            }
        }
        self.input_queue.lock().unwrap().waiting = false;
        self.snapshot()
    }

    pub fn reset(&mut self) {
        if let Some(l) = &mut self.loaded {
            l.machine = None;
            l.handler = None;
        }
    }
}

// ── Date helpers ──────────────────────────────────────────────────────────────

fn today_utc() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    secs / 86_400
}

fn monday_of(day: i64) -> i64 {
    nineto5_lang::monday_of(day.max(0) as u32) as i64
}
