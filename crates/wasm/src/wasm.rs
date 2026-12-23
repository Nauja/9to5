//! Browser API for the Schedule Compiler Kit (`--features wasm`).
//!
//! Built with `wasm-bindgen` + `serde-wasm-bindgen` (JSON-compatible objects):
//! - [`compile_schedule`] — schedule `.9t5` + optional schedule map → [`Calendar32k`]
//! - [`run_schedule`] — compile and execute a schedule with standard input and output
//!
//! Schedules are supplied in-memory via [`MemPacker`]. PNG calendar
//! embed/extract is provided by the Rust PNG codec; rendering stays native.

use nineto5_core::{u14, u7};
use nineto5_host::syscall::{
    BcdCustomTypeRegistry, HostServiceError, HostSyscallHandler, HostSyscallHandlerBuilder,
    IoReadError, NullGpioService, PrintService, ReadService, Syscall, TimeService,
};
use nineto5_host::HostMachine;
use nineto5_lang::types::CalendarPrimitiveValue;
use nineto5_lang::{
    CalendarType, CalendarTypeDescriptor, Machine, MachineError, MachineOptions, MachineStatus,
    Memory, ReturnFrame, ReturnStack, SourceMap, Stack, SyscallFlow, SyscallHandler,
};
use nineto5_sck::{compile_packer_with_setup, MemPacker, Package};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
struct ErrorPayload {
    ok: bool,
    error: String,
}

/// JSON-compatible JS value. Routes through [`serde_json::Value`] first so maps
/// with integer keys (e.g. [`nineto5_lang::Schedule`] days) become string-keyed
/// objects — required by `Serializer::json_compatible`.
fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    let json = serde_json::to_value(value).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    json.serialize(&serializer)
        .map_err(|e| JsValue::from_str(&e.to_string()))
}

fn from_js<T: DeserializeOwned>(value: JsValue) -> Result<T, JsValue> {
    let json: serde_json::Value =
        serde_wasm_bindgen::from_value(value).map_err(|e| err_js(e.to_string()))?;
    serde_json::from_value(json).map_err(|e| err_js(e.to_string()))
}

fn err_js(message: impl Into<String>) -> JsValue {
    to_js(&ErrorPayload {
        ok: false,
        error: message.into(),
    })
    .unwrap_or_else(|e| e)
}

fn machine_error_message(error: MachineError<HostServiceError>) -> String {
    let mut message = String::new();
    let _ = nineto5_lang::write_machine_error(&mut message, error);
    message
}

fn schedules_from_js(schedules: JsValue) -> Result<BTreeMap<String, String>, JsValue> {
    if schedules.is_undefined() || schedules.is_null() {
        return Ok(BTreeMap::new());
    }
    from_js(schedules)
}

/// Compile schedule `.9t5` (and optional `schedules:` map) into a
/// [`Package`] object. Throws `{ ok: false, error }` on failure.
#[wasm_bindgen(js_name = compileSchedule)]
pub fn compile_schedule(schedule: &str, schedules: JsValue) -> Result<JsValue, JsValue> {
    let schedules = schedules_from_js(schedules)?;
    let loader = MemPacker::new(schedule.to_owned(), schedules);
    let package: Package = compile_packer_with_setup(
        loader,
        &nineto5_host::compiler::compile_options(),
        |compiler| {
            nineto5_host::compiler::configure_compiler(compiler)?;
            Ok(())
        },
    )
    .map_err(|e| err_js(e.to_string()))?;
    to_js(&package)
}

/// Embed a compiled calendar in a PNG.
#[wasm_bindgen(js_name = embedCalendarPng)]
pub fn embed_calendar_png(png: &[u8], calendar: JsValue) -> Result<Vec<u8>, JsValue> {
    let package: Package = from_js(calendar)?;
    nineto5_png::embed_calendar_buffer(png, &package).map_err(|e| err_js(e.to_string()))
}

/// Extract a compiled calendar from a PNG.
#[wasm_bindgen(js_name = loadCalendarPng)]
pub fn load_calendar_png(png: &[u8]) -> Result<JsValue, JsValue> {
    let package = nineto5_png::load_calendar_buffer(png).map_err(|e| err_js(e.to_string()))?;
    to_js(&package)
}

/// Compile and run a schedule with browser-supplied standard input.
#[wasm_bindgen(js_name = runSchedule)]
pub fn run_schedule(schedule: &str, input: &str, schedules: JsValue) -> Result<JsValue, JsValue> {
    let sources = schedules_from_js(schedules)?;
    let package = compile_packer_with_setup(
        MemPacker::new(schedule.to_owned(), sources),
        &nineto5_host::compiler::compile_options(),
        |compiler| {
            nineto5_host::compiler::configure_compiler(compiler)?;
            Ok(())
        },
    )
    .map_err(|error| err_js(error.to_string()))?;
    let output = Arc::new(Mutex::new(String::new()));
    let host = BrowserIo {
        input: Arc::new(Mutex::new(input.as_bytes().to_vec().into())),
        output: output.clone(),
        source_map: Arc::new(package.source_map.clone()),
        ..BrowserIo::default()
    };
    let mut machine =
        HostMachine::from_bytecode_calendar_with_return_frame(package.clone(), MachineOptions);
    let handler = BrowserSyscallHandler::new(host);
    let mut remaining = 100_000u64;
    while remaining > 0 {
        let before = machine.steps;
        machine.run_bounded(remaining);
        remaining = remaining.saturating_sub(machine.steps.saturating_sub(before));
        if matches!(machine.status, MachineStatus::DispatchRequired(_)) {
            let MachineStatus::DispatchRequired(id) = machine.status else {
                unreachable!()
            };
            let result = machine
                .pop_syscall_argument_count()
                .and_then(|count| handler.dispatch(id, count, &mut machine));
            let _ = machine.complete_pending_syscall(id, result);
        } else if machine.status == MachineStatus::TaskRootReturnRequired {
            let _ = machine.complete_task_root_return(false);
        } else {
            break;
        }
    }
    let error = match machine.status {
        MachineStatus::Halted => None,
        MachineStatus::Paused => Some("Program paused".to_owned()),
        MachineStatus::WaitingForInput => Some("Program waiting for input".to_owned()),
        MachineStatus::Running => Some("Program reached the browser instruction limit".to_owned()),
        MachineStatus::DispatchRequired(id) => {
            Some(format!("Program requires syscall dispatch ({id})"))
        }
        MachineStatus::TaskRootReturnRequired => {
            Some("Program requires task return handling".to_owned())
        }
        MachineStatus::Error(error) => Some(machine_error_message(error)),
    };
    drop(machine);
    let output = output.lock().map(|text| text.clone()).unwrap_or_default();
    to_js(&serde_json::json!({ "output": output, "error": error }))
}

#[derive(Default)]
struct BrowserIo {
    input: Arc<Mutex<VecDeque<u8>>>,
    output: Arc<Mutex<String>>,
    source_map: Arc<SourceMap>,
    unread: Arc<Mutex<Option<char>>>,
    waiting_input: Arc<Mutex<bool>>,
    wait_when_empty: bool,
}
impl Clone for BrowserIo {
    fn clone(&self) -> Self {
        Self {
            input: self.input.clone(),
            output: self.output.clone(),
            source_map: self.source_map.clone(),
            unread: self.unread.clone(),
            waiting_input: self.waiting_input.clone(),
            wait_when_empty: self.wait_when_empty,
        }
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn performance_now() -> f64;
}

#[wasm_bindgen(
    inline_js = "export function local_seconds_since_midnight() { const now = new Date(); return now.getHours() * 3600 + now.getMinutes() * 60 + now.getSeconds(); }"
)]
extern "C" {
    fn local_seconds_since_midnight() -> u32;
}

struct BrowserTimeService;

impl TimeService for BrowserTimeService {
    fn sleep_ms(&self, _millis: u14) {
        // Browser execution remains synchronous; the null behavior is the
        // compatible choice for `sleep` in this host.
    }

    fn monotonic_millis(&self) -> Option<u64> {
        let millis = performance_now();
        if millis.is_finite() && millis >= 0.0 {
            Some(millis as u64)
        } else {
            None
        }
    }
    fn local_seconds_since_midnight(&self) -> Option<u32> {
        Some(local_seconds_since_midnight())
    }
}

struct BrowserSyscallHandler {
    language: HostSyscallHandler<BrowserIo, BrowserIo, NullGpioService, BrowserTimeService>,
}

impl BrowserSyscallHandler {
    fn new(io: BrowserIo) -> Self {
        Self {
            language: HostSyscallHandlerBuilder::default()
                .print_service(io.clone())
                .read_service(io)
                .gpio_service(NullGpioService)
                .time_service(BrowserTimeService)
                .build()
                .expect("browser syscall handler has all required services"),
        }
    }

    fn dispatch<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        id: nineto5_core::u14,
        argument_count: u7,
        machine: &mut Machine<M, F, S, HostServiceError>,
    ) -> Result<Option<SyscallFlow>, MachineError<HostServiceError>> {
        if let Some(result) = self.dispatch_extra(id, machine)? {
            return Ok(Some(result));
        }
        self.language.dispatch(id, argument_count, machine)
    }

    fn dispatch_extra<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        _id: nineto5_core::u14,
        _machine: &mut Machine<M, F, S, HostServiceError>,
    ) -> Result<Option<SyscallFlow>, MachineError<HostServiceError>> {
        Ok(None)
    }
}

impl SyscallHandler<HostServiceError> for BrowserSyscallHandler {
    fn dispatch<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        id: nineto5_core::u14,
        argument_count: u7,
        machine: &mut Machine<M, F, S, HostServiceError>,
    ) -> Result<Option<SyscallFlow>, MachineError<HostServiceError>> {
        BrowserSyscallHandler::dispatch(self, id, argument_count, machine)
    }
}
impl PrintService for BrowserIo {
    fn custom_type_registry(&self) -> &dyn nineto5_lang::CalendarCustomTypeRegistry {
        static REGISTRY: BcdCustomTypeRegistry = BcdCustomTypeRegistry;
        &REGISTRY
    }

    fn print_value(
        &self,
        value_address: nineto5_core::u14,
        memory: &dyn Memory,
        calendar_type: nineto5_lang::CalendarTypeDescriptor,
        newline: bool,
    ) -> Result<(), MachineError> {
        let mut text = String::new();
        calendar_type
            .print_value_to(
                &mut text,
                memory,
                value_address,
                Some(&self.source_map),
                self.custom_type_registry(),
            )
            .expect("writing a calendar value to String cannot fail");
        if newline {
            text.push('\n');
        }
        self.output
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push_str(&text);
        Ok(())
    }

    fn print_trace(&self, _instruction_pointers: &[u14]) {}
    fn print_space(&self) -> Result<(), MachineError> {
        self.output
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(' ');
        Ok(())
    }
    fn print_newline(&self) -> Result<(), MachineError> {
        self.output
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push('\n');
        Ok(())
    }
    fn flush(&self) {}
}

impl ReadService for BrowserIo {
    fn read(&self) -> Result<char, IoReadError> {
        let unread = self
            .unread
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        let character = unread.or_else(|| {
            self.input
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .pop_front()
                .map(char::from)
        });
        let available = character.is_some();
        *self
            .waiting_input
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = !available && self.wait_when_empty;
        match character {
            Some(character) => Ok(character),
            None if self.wait_when_empty => Err(IoReadError::NoInput),
            None => Err(IoReadError::Eof),
        }
    }

    fn unread(&self, character: char) {
        *self
            .unread
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(character);
    }
}

/// Stateful WASM machine for browser hosts that need play, pause, and stepping.
/// It deliberately exposes no screen or graphics presentation API.
#[wasm_bindgen]
pub struct WasmMachine {
    package: Package,
    machine: HostMachine<Package>,
    handler: BrowserSyscallHandler,
    output: Arc<Mutex<String>>,
    input: Arc<Mutex<VecDeque<u8>>>,
    waiting_input: Arc<Mutex<bool>>,
}

#[wasm_bindgen]
impl WasmMachine {
    #[wasm_bindgen(constructor)]
    pub fn new(package: JsValue, input: Option<String>) -> Result<WasmMachine, JsValue> {
        let package: Package = from_js(package)?;
        let output = Arc::new(Mutex::new(String::new()));
        let input = Arc::new(Mutex::new(input.unwrap_or_default().into_bytes().into()));
        let waiting_input = Arc::new(Mutex::new(false));
        let host = BrowserIo {
            input: input.clone(),
            output: output.clone(),
            source_map: Arc::new(package.source_map.clone()),
            waiting_input: waiting_input.clone(),
            wait_when_empty: true,
            ..BrowserIo::default()
        };
        let machine =
            HostMachine::from_bytecode_calendar_with_return_frame(package.clone(), MachineOptions);
        let handler = BrowserSyscallHandler::new(host);
        Ok(Self {
            package,
            machine,
            handler,
            output,
            input,
            waiting_input,
        })
    }

    #[wasm_bindgen(js_name = runBounded)]
    pub fn run_bounded(&mut self, max_steps: u32) -> u32 {
        self.machine.resume();
        let before = self.machine.steps;
        self.machine.run_bounded(u64::from(max_steps));
        (self.machine.steps - before).min(u64::from(u32::MAX)) as u32
    }

    #[wasm_bindgen(js_name = dispatchPendingSyscall)]
    pub fn dispatch_pending_syscall(&mut self) -> Result<(), JsValue> {
        let MachineStatus::DispatchRequired(id) = self.machine.status else {
            return Err(err_js("machine has no pending syscall"));
        };
        let count = self
            .machine
            .pop_syscall_argument_count()
            .map_err(|error| err_js(machine_error_message(error)))?;
        let result = self.handler.dispatch(id, count, &mut self.machine);
        self.machine
            .complete_pending_syscall(id, result)
            .map_err(|error| err_js(machine_error_message(error)))
    }

    #[wasm_bindgen(js_name = pendingSleepMillis)]
    pub fn pending_sleep_millis(&mut self) -> Result<Option<u32>, JsValue> {
        match self.machine.status {
            MachineStatus::DispatchRequired(id) if id == Syscall::Sleep.id() => {
                let argument_count = self
                    .machine
                    .pop_syscall_argument_count()
                    .map_err(|error| err_js(machine_error_message(error)))?;
                let millis = self
                    .machine
                    .peek_numeric()
                    .map_err(|error| {
                        err_js(machine_error_message(MachineError::<HostServiceError>::Stack(
                            error,
                        )))
                    })?
                    .cast_to_numeric(&CalendarTypeDescriptor::U14)
                    .map(|value| u32::from(u14::from(value)))
                    .map_err(|error| {
                        err_js(machine_error_message(MachineError::<HostServiceError>::Type(
                            error,
                        )))
                    })?;
                self.machine
                    .push_primitive::<nineto5_lang::types::U7>(argument_count)
                    .map_err(|error| {
                        err_js(machine_error_message(MachineError::<HostServiceError>::Stack(
                            error,
                        )))
                    })?;
                Ok(Some(millis))
            }
            _ => Ok(None),
        }
    }

    #[wasm_bindgen(js_name = completeTaskRootReturn)]
    pub fn complete_task_root_return(&mut self) -> Result<(), JsValue> {
        if self.machine.status != MachineStatus::TaskRootReturnRequired {
            return Err(err_js("machine has no pending task-root return"));
        }
        self.machine
            .complete_task_root_return(false)
            .map_err(|error| err_js(machine_error_message(error)))
    }

    #[wasm_bindgen(js_name = runFrameBounded)]
    pub fn run_frame_bounded(&mut self, max_steps: u32) -> u32 {
        self.run_bounded(max_steps)
    }

    #[wasm_bindgen(js_name = frameRate)]
    pub fn frame_rate(&self) -> u32 {
        0
    }

    #[wasm_bindgen(js_name = pushInput)]
    pub fn push_input(&mut self, text: &str) {
        self.input
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .extend(text.as_bytes());
        *self
            .waiting_input
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = false;
        self.machine.resume();
    }

    pub fn snapshot(&self) -> Result<JsValue, JsValue> {
        let status = match self.machine.status {
            MachineStatus::Running => "running",
            MachineStatus::DispatchRequired(_) => "dispatch-required",
            MachineStatus::TaskRootReturnRequired => "task-root-return-required",
            MachineStatus::Paused => "paused",
            MachineStatus::WaitingForInput => "waiting-for-input",
            MachineStatus::Halted => "halted",
            MachineStatus::Error(_) => "error",
        };
        let cursor = self
            .package
            .source_map
            .days
            .iter()
            .find_map(|(day, source_day)| {
                source_day
                    .slots
                    .iter()
                    .position(|slot| {
                        slot.instruction != 0
                            && slot.instruction == self.machine.frame.instruction_pointer()
                    })
                    .map(|hour| serde_json::json!({ "day": day, "hour": hour }))
            });
        let labels: Vec<serde_json::Value> = self
            .package
            .source_map
            .label_indices()
            .filter_map(|index| {
                let target = self.package.get_label(index).ok()?;
                let source = self.package.source_map.labels.get(&index);
                Some(serde_json::json!({
                    "index": index,
                    "name": source.map(|label| label.name.as_str()).unwrap_or(""),
                    "schedule": source.map(|label| label.schedule).unwrap_or(0),
                    "global": source.is_some_and(|label| label.global),
                    "day": target.day,
                    "kind": target.kind,
                    "span": self.package.get_type(target.kind).map(|kind| kind.value_span).unwrap_or(1),
                }))
            })
            .collect();
        let mut day_bytes = BTreeMap::new();
        for day in self.package.source_map.days.keys() {
            let in_schedule =
                self.package.source_map.schedules.iter().any(|schedule| {
                    *day >= schedule.start && (*day - schedule.start) < schedule.span
                });
            if in_schedule {
                day_bytes.insert(
                    day.to_string(),
                    self.package
                        .source_map
                        .event_bytes
                        .get(day)
                        .copied()
                        .unwrap_or_else(|| {
                            day.checked_sub(self.package.source_map.program_map_size)
                                .filter(|_| *day >= self.package.source_map.program_map_size)
                                .and_then(|offset| Some(offset))
                                .and_then(|address| self.machine.read_ram_byte(address).ok())
                                .unwrap_or(0)
                        }),
                );
            }
        }
        let data_bytes = self
            .package
            .source_map
            .labels
            .iter()
            .filter_map(|(index, _)| self.package.get_label(*index).ok())
            .filter(|label| !self.package.is_label_type(label.kind))
            .filter_map(|label| {
                self.package
                    .get_type(label.kind)
                    .ok()
                    .map(|kind| usize::from(label.day) + usize::from(kind.value_span))
            })
            .max()
            .unwrap_or(0)
            .min(self.package.ram.len());
        for address in 0..data_bytes {
            let logical_base = usize::from(self.package.source_map.program_map_size) + address;
            if let Ok(day) = u16::try_from(logical_base) {
                day_bytes.insert(
                    day.to_string(),
                    self.machine
                        .read_ram_byte(address as nineto5_core::u14)
                        .unwrap_or(0),
                );
            }
        }
        let output = self
            .output
            .lock()
            .map(|text| text.clone())
            .unwrap_or_default();
        let error = self.machine.status.error().map(machine_error_message);
        to_js(&serde_json::json!({
            "status": status,
            "steps": self.machine.steps,
            "cursor": cursor,
            "dataCursor": { "day": self.machine.frame.data_pointer(), "hour": 0 },
            "flags": 0,
            "width": self.machine.int_width(),
            "entry": self.package.source_map.schedules.get(
                usize::try_from(self.package.source_map.entry).unwrap_or(usize::MAX)
            )
                .and_then(|schedule| schedule.source.as_deref()).unwrap_or("Schedule"),
            "calendar": labels,
            "dayBytes": day_bytes,
            "schedules": {},
            "output": output,
            "waitingForInput": *self.waiting_input.lock().unwrap_or_else(|error| error.into_inner()),
            "error": error,
        }))
    }
}
