//! Debug Adapter Protocol server for a single source schedule.
use crate::{
    host_services::{BriefQueue, CliReader, CliWriter},
    slot_for_program_counter,
    syscalls::CliSyscallHandler,
    value_format::format_value_at,
};
use anyhow::{anyhow, bail, Context, Result};
use nineto5_core::{CalendarDay, U14};
use nineto5_lang::{CalendarValueType, Machine, MachineOptions, MachineStatus, Memory, Package};
use nineto5_sck::{compile_packer, packer_from_path_with_home, unpack_path};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fmt::Write as FmtWrite,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
};

fn machine_error_message<M: Memory>(memory: &M, error: nineto5_lang::MachineError) -> String {
    let mut message = String::new();
    let _ =
        nineto5_lang::write_machine_error_with(&mut message, error, |output, index| {
            match memory.get_type(index) {
                Ok(kind) => write!(output, "{kind:?}"),
                Err(_) => write!(output, "type index {index}"),
            }
        });
    message
}

struct Protocol<W> {
    writer: W,
    sequence: u32,
}

const MACHINE_VARIABLES: u32 = 1;
const DATA_LABEL_VARIABLES: u32 = 2;
const OPERAND_STACK_VARIABLES: u32 = 3;

impl<W: Write> Protocol<W> {
    fn send(&mut self, mut message: Value) -> Result<()> {
        self.sequence += 1;
        message["seq"] = json!(self.sequence);
        let body = serde_json::to_vec(&message)?;
        write!(self.writer, "Content-Length: {}\r\n\r\n", body.len())?;
        self.writer.write_all(&body)?;
        self.writer.flush()?;
        Ok(())
    }

    fn event(&mut self, event: &str, body: Value) -> Result<()> {
        self.send(json!({"type":"event", "event":event, "body":body}))
    }

    fn response(&mut self, request: &Value, response: Result<Value>) -> Result<()> {
        let mut message = json!({
            "type":"response", "request_seq":request["seq"], "command":request["command"],
            "success":response.is_ok()
        });
        match response {
            Ok(body) => message["body"] = body,
            Err(error) => message["message"] = json!(format!("{error:#}")),
        }
        self.send(message)
    }
}

fn read_request(input: &mut impl BufRead) -> Result<Option<Value>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") {
                length = Some(value.trim().parse::<usize>()?);
            }
        }
    }
    let length = length.context("Missing Content-Length")?;
    if length > 16 * 1024 * 1024 {
        bail!("Debug adapter message is too large");
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

#[derive(Clone, Copy)]
enum Execution {
    Continue,
    Step { target_depth: Option<usize> },
}

struct Session {
    program: PathBuf,
    package_source: Option<String>,
    machine: Machine<Package>,
    handler: CliSyscallHandler,
    output: Arc<Mutex<Vec<String>>>,
    executable_lines: HashSet<u64>,
    breakpoints: HashSet<u64>,
    execution: Option<Execution>,
    stop_on_entry: bool,
    skip_breakpoint: bool,
    stopped_on_error: bool,
}

impl Session {
    fn launch(args: &Value) -> Result<Self> {
        let program = PathBuf::from(args["program"].as_str().context("Missing program path")?)
            .canonicalize()
            .context("Opening the schedule")?;
        let is_package = program
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("9t5c"));
        let package = if is_package {
            unpack_path(
                program
                    .to_str()
                    .context("Package path is not valid UTF-8")?,
            )?
        } else {
            compile_packer(packer_from_path_with_home(&program, None)?)?
        };
        let source_map = &package.source_map;
        let entry = source_map
            .schedules
            .get(source_map.entry as usize)
            .context("The calendar has no entry schedule")?;
        let executable_lines: HashSet<_> = source_map
            .days
            .iter()
            .filter(|(day, _)| (entry.start_day()..entry.end()).contains(&i32::from(**day)))
            .flat_map(|(_, day)| &day.slots)
            .filter(|slot| slot.instruction != 0 && slot.source.line_no != 0)
            .map(|slot| u64::from(slot.source.line_no))
            .collect();
        let package_source = if is_package {
            if entry.source.is_none() {
                bail!(
                    "This package has no embedded entry source. Pack it with source to debug it."
                );
            }
            if executable_lines.is_empty() {
                bail!("This package has no executable source locations. Pack it with a source map to debug it.");
            }
            Some(
                args["packageSourceUri"]
                    .as_str()
                    .context("Open the package in the VS Code 9to5 extension to debug its source")?
                    .to_owned(),
            )
        } else {
            None
        };
        let input = Arc::new(Mutex::new(BriefQueue {
            bytes: args["input"].as_str().unwrap_or("").bytes().collect(),
            eof: true,
            ..BriefQueue::default()
        }));
        let output = Arc::new(Mutex::new(Vec::new()));
        let reader = CliReader::new(input);
        let writer = CliWriter::new(Arc::clone(&output));
        let handler = CliSyscallHandler::new(reader, writer, &package.source_map);
        Ok(Self {
            program,
            package_source,
            machine: Machine::from_bytecode_calendar(package, MachineOptions),
            handler,
            output,
            executable_lines,
            breakpoints: HashSet::new(),
            execution: None,
            stop_on_entry: args["stopOnEntry"].as_bool().unwrap_or(false),
            skip_breakpoint: false,
            stopped_on_error: false,
        })
    }

    fn set_breakpoints(&mut self, args: &Value) -> Value {
        let matches_entry = args["source"]["path"].as_str().is_some_and(|path| {
            if let Some(source) = &self.package_source {
                path == source
            } else {
                PathBuf::from(path)
                    .canonicalize()
                    .is_ok_and(|path| path == self.program)
            }
        });
        if matches_entry {
            self.breakpoints.clear();
        }
        let breakpoints: Vec<_> = args["breakpoints"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|point| {
                let line = point["line"].as_u64().unwrap_or(0);
                if matches_entry && self.executable_lines.contains(&line) {
                    self.breakpoints.insert(line);
                    json!({"verified":true, "line":line})
                } else {
                    json!({"verified":false, "line":line, "message":if matches_entry {
                        "No executable instruction on this line."
                    } else {
                        "Breakpoints are available in the launched schedule."
                    }})
                }
            })
            .collect();
        json!({"breakpoints":breakpoints})
    }

    fn depth(&self) -> usize {
        self.machine.return_stack_frames().len()
    }

    fn location(&self, pc: u16) -> Option<(usize, u32, &str)> {
        let map = &self.machine.memory.source_map;
        let (day, hour) = slot_for_program_counter(map, pc)?;
        let instruction = map.source_for_slot(day, hour)?;
        let index = map.schedules.iter().position(|schedule| {
            (schedule.start_day()..schedule.end()).contains(&i32::from(day))
        })?;
        Some((index, instruction.line_no, instruction.raw.as_str()))
    }

    fn stack_trace(&self) -> Value {
        let map = &self.machine.memory.source_map;
        let frames: Vec<_> = std::iter::once(self.machine.instruction_pointer)
            .chain(self.machine.return_stack_frames().iter().rev().map(|frame| frame.call_site))
            .enumerate()
            .map(|(index, pc)| {
                let mut frame = json!({"id":index + 1, "name":format!("Instruction {pc}"), "line":0, "column":0});
                if let Some((schedule, line, raw)) = self.location(pc) {
                    frame["name"] = json!(raw);
                    frame["line"] = json!(line);
                    frame["column"] = json!(1);
                    frame["source"] = if schedule == map.entry as usize {
                        self.package_source.as_ref().map_or_else(
                            || json!({"name":self.program.file_name(), "path":self.program}),
                            |source| json!({"name":self.program.file_name(), "path":source}),
                        )
                    } else {
                        let name = map.schedules[schedule].header.name.as_deref().unwrap_or("Schedule");
                        json!({"name":format!("{name}.9t5"), "sourceReference":schedule + 1})
                    };
                }
                frame
            })
            .collect();
        json!({"totalFrames":frames.len(), "stackFrames":frames})
    }

    fn source(&self, args: &Value) -> Result<Value> {
        let index = args["sourceReference"]
            .as_u64()
            .and_then(|value| value.checked_sub(1))
            .context("Invalid source reference")? as usize;
        let source = self
            .machine
            .memory
            .source_map
            .schedules
            .get(index)
            .and_then(|schedule| schedule.source.as_deref())
            .context("Source is unavailable")?;
        Ok(json!({"content":source, "mimeType":"text/plain"}))
    }

    fn stopped(&mut self, protocol: &mut Protocol<impl Write>, reason: &str) -> Result<()> {
        self.execution = None;
        self.skip_breakpoint = reason == "breakpoint";
        protocol.event(
            "stopped",
            json!({"reason":reason, "threadId":1, "allThreadsStopped":true}),
        )
    }

    fn execute_batch(&mut self, protocol: &mut Protocol<impl Write>) -> Result<bool> {
        let Some(execution) = self.execution else {
            return Ok(false);
        };
        for _ in 0..256 {
            if let MachineStatus::Error(error) = &self.machine.status {
                if self.stopped_on_error {
                    protocol.event("terminated", json!({}))?;
                    return Ok(true);
                }
                let message = machine_error_message(&self.machine.memory, *error);
                self.execution = None;
                self.stopped_on_error = true;
                protocol.event("stopped", json!({"reason":"exception", "text":message, "threadId":1, "allThreadsStopped":true}))?;
                return Ok(false);
            }
            if self.machine.status != MachineStatus::Running {
                protocol.event("terminated", json!({}))?;
                return Ok(true);
            }
            let at_breakpoint = self.location(self.machine.instruction_pointer).is_some_and(
                |(schedule, line, _)| {
                    schedule == self.machine.memory.source_map.entry as usize
                        && self.breakpoints.contains(&u64::from(line))
                },
            );
            if at_breakpoint && !std::mem::take(&mut self.skip_breakpoint) {
                self.stopped(protocol, "breakpoint")?;
                return Ok(false);
            }
            self.skip_breakpoint = false;
            self.machine.blocked = false;
            self.machine.step();
            match self.machine.status {
                MachineStatus::DispatchRequired(id) => {
                    let result = self.handler.dispatch(id, &mut self.machine);
                    let _ = self.machine.complete_pending_syscall(id, result);
                }
                MachineStatus::TaskRootReturnRequired => {
                    let _ = self.machine.complete_task_root_return(false);
                }
                _ => {}
            }
            let output = std::mem::take(&mut *self.output.lock().unwrap()).concat();
            if !output.is_empty() {
                protocol.event("output", json!({"category":"stdout", "output":output}))?;
            }
            if let Execution::Step { target_depth } = execution {
                if self.machine.status == MachineStatus::Running
                    && target_depth.is_none_or(|depth| self.depth() <= depth)
                {
                    self.stopped(protocol, "step")?;
                    return Ok(false);
                }
            }
        }
        Ok(false)
    }

    fn data_labels(&self) -> Vec<Value> {
        let memory = &self.machine.memory;
        let map = &memory.source_map;
        let mut labels: Vec<_> = map
            .labels
            .iter()
            .filter_map(|(&index, metadata)| {
                let label = memory.get_label(index).ok()?;
                metadata.is_data.then_some((metadata, label))
            })
            .collect();
        labels.sort_by_key(|(metadata, _)| &metadata.name);
        labels
            .into_iter()
            .map(|(metadata, label)| {
                let name = if metadata.schedule == map.entry {
                    metadata.bare_name()
                } else {
                    metadata.name.as_str()
                };
                json!({
                    "name":name,
                    "value":self.format_stored_value(label.day, label.kind.into()),
                    "evaluateName":metadata.name,
                    "variablesReference":0
                })
            })
            .collect()
    }

    fn format_stored_value(&self, address: CalendarDay, type_index: U14) -> String {
        let memory = &self.machine.memory;
        let kind = memory.get_type(type_index).ok();
        let is_text = kind == Some(CalendarValueType::Char)
            || kind
                .and_then(CalendarValueType::array_element)
                .and_then(|element| memory.get_type(element.into()).ok())
                == Some(CalendarValueType::Char);
        match format_value_at(address, type_index, memory, &memory.source_map.record_types) {
            Ok(value) if is_text => format!("{value:?}"),
            Ok(value) => value,
            Err(error) => format!("<{}>", machine_error_message(memory, error)),
        }
    }

    fn operand_stack(&self) -> Result<Value> {
        let entries = self
            .machine
            .operand_stack_entries()
            .map_err(|error| anyhow!(machine_error_message(&self.machine.memory, error)))?;
        let used = self.machine.memory.stack_pointer_start() - self.machine.stack_pointer;
        let mut variables = vec![
            json!({"name":"Value count", "value":entries.len().to_string(), "variablesReference":0}),
            json!({"name":"Size", "value":format!("{used} U7 bytes"), "variablesReference":0}),
        ];
        variables.extend(
            entries
                .into_iter()
                .enumerate()
                .map(|(index, (address, kind))| {
                    json!({
                        "name":format!("[{index}]"),
                        "value":self.format_stored_value(address, kind),
                        "variablesReference":0
                    })
                }),
        );
        Ok(json!({"variables":variables}))
    }

    fn evaluate(&self, args: &Value) -> Result<Value> {
        let expression = args["expression"].as_str().unwrap_or("").trim();
        let address_expression = expression.strip_prefix('&').map(str::trim);
        let path = address_expression.unwrap_or(expression);
        let memory = &self.machine.memory;
        let map = &memory.source_map;
        let parts: Vec<_> = path.split('.').collect();
        let (mut label, mut consumed) = (None, 0);
        for prefix_len in (1..=parts.len()).rev() {
            let candidate = parts[..prefix_len].join(".");
            let index = map
                .labels
                .iter()
                .find(|(_, metadata)| metadata.name == candidate)
                .or_else(|| {
                    map.labels.iter().find(|(_, metadata)| {
                        metadata.schedule == map.entry && metadata.bare_name() == candidate
                    })
                })
                .map(|(&index, _)| index);
            if let Some(found) = index.and_then(|index| memory.get_label(index).ok()) {
                if address_expression.is_some() || found.kind != 0 {
                    label = Some(found);
                    consumed = prefix_len;
                    break;
                }
            }
        }
        let label = label.with_context(|| {
            if address_expression.is_some() {
                format!("No label named {path:?}")
            } else {
                format!("No data label named {expression:?}")
            }
        })?;
        let mut address = label.day;
        let mut type_index: U14 = label.kind.into();
        for field_name in &parts[consumed..] {
            let record_id = memory
                .get_type(type_index)
                .ok()
                .and_then(CalendarValueType::record_index)
                .context("Watch field path traverses a non-record value")?;
            let field = map
                .record_types
                .get(usize::from(record_id))
                .and_then(|record| record.fields.iter().find(|field| field.name == *field_name))
                .with_context(|| format!("No field named {field_name:?}"))?;
            address = address
                .checked_add(field.offset)
                .context("Watch field address overflow")?;
            type_index = field.kind;
        }
        if address_expression.is_some() {
            return Ok(json!({"result":address.to_string(), "type":"u14", "variablesReference":0}));
        }
        Ok(
            json!({"result":self.format_stored_value(label.day, type_index), "variablesReference":0}),
        )
    }

    fn handle(&mut self, command: &str, args: &Value) -> Result<Value> {
        Ok(match command {
            "setBreakpoints" => self.set_breakpoints(args),
            "setExceptionBreakpoints" | "configurationDone" | "pause" => json!({}),
            "threads" => json!({"threads":[{"id":1, "name":"9to5 schedule"}]}),
            "stackTrace" => self.stack_trace(),
            "source" => self.source(args)?,
            "evaluate" => self.evaluate(args)?,
            "scopes" if args["frameId"].as_u64() == Some(1) => json!({"scopes":[
                {"name":"Data Labels", "variablesReference":DATA_LABEL_VARIABLES, "expensive":false},
                {"name":"Operand Stack", "variablesReference":OPERAND_STACK_VARIABLES, "expensive":false},
                {"name":"Machine", "variablesReference":MACHINE_VARIABLES, "expensive":false}
            ]}),
            "scopes" => json!({"scopes":[]}),
            "variables" if args["variablesReference"] == DATA_LABEL_VARIABLES => {
                json!({"variables":self.data_labels()})
            }
            "variables" if args["variablesReference"] == OPERAND_STACK_VARIABLES => {
                self.operand_stack()?
            }
            "variables" if args["variablesReference"] == MACHINE_VARIABLES => {
                let machine = &self.machine;
                let values = [
                    (
                        "Instruction pointer",
                        machine.instruction_pointer.to_string(),
                    ),
                    ("Data pointer", machine.data_pointer.to_string()),
                    ("Stack pointer", machine.stack_pointer.to_string()),
                    ("Steps", machine.steps.to_string()),
                ];
                let variables: Vec<_> = values
                    .into_iter()
                    .map(
                        |(name, value)| json!({"name":name, "value":value, "variablesReference":0}),
                    )
                    .collect();
                json!({"variables":variables})
            }
            "variables" => json!({"variables":[]}),
            "continue" | "next" | "stepIn" | "stepOut" => {
                if self.machine.status != MachineStatus::Running {
                    self.execution = Some(Execution::Continue);
                } else {
                    self.execution = Some(match command {
                        "next" => Execution::Step {
                            target_depth: Some(self.depth()),
                        },
                        "stepIn" => Execution::Step { target_depth: None },
                        "stepOut" => match self.depth().checked_sub(1) {
                            Some(depth) => Execution::Step {
                                target_depth: Some(depth),
                            },
                            None => Execution::Continue,
                        },
                        _ => Execution::Continue,
                    });
                    self.skip_breakpoint |= command != "continue";
                }
                json!({"allThreadsContinued":true})
            }
            _ => bail!("Unsupported request: {command}"),
        })
    }
}

/// Run the adapter until VS Code disconnects or closes standard input.
pub fn run() -> Result<()> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            match read_request(&mut input) {
                Ok(Some(request)) => {
                    if sender.send(Ok(request)).is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    let _ = sender.send(Err(error));
                    break;
                }
            }
        }
    });
    let mut protocol = Protocol {
        writer: io::stdout().lock(),
        sequence: 0,
    };
    let mut session: Option<Session> = None;
    loop {
        let request = if session
            .as_ref()
            .is_some_and(|state| state.execution.is_some())
        {
            match receiver.try_recv() {
                Ok(request) => request?,
                Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                Err(mpsc::TryRecvError::Empty) => {
                    if session.as_mut().unwrap().execute_batch(&mut protocol)? {
                        session = None;
                    }
                    continue;
                }
            }
        } else {
            match receiver.recv() {
                Ok(request) => request?,
                Err(_) => return Ok(()),
            }
        };
        let command = request["command"].as_str().unwrap_or("");
        let args = &request["arguments"];
        match command {
            "initialize" => protocol.response(
                &request,
                Ok(json!({
                    "supportsConfigurationDoneRequest":true, "supportsTerminateRequest":true
                })),
            )?,
            "launch" => match Session::launch(args) {
                Ok(state) => {
                    session = Some(state);
                    protocol.response(&request, Ok(json!({})))?;
                    protocol.event("initialized", json!({}))?;
                }
                Err(error) => protocol.response(&request, Err(error))?,
            },
            "disconnect" | "terminate" => {
                protocol.response(&request, Ok(json!({})))?;
                if command == "terminate" {
                    protocol.event("terminated", json!({}))?;
                }
                return Ok(());
            }
            _ => {
                if let Some(state) = &mut session {
                    let response = state.handle(command, args);
                    protocol.response(&request, response)?;
                    if command == "configurationDone" {
                        if state.stop_on_entry {
                            state.stopped(&mut protocol, "entry")?;
                        } else {
                            state.execution = Some(Execution::Continue);
                        }
                    } else if command == "pause" && state.execution.is_some() {
                        state.stopped(&mut protocol, "pause")?;
                    }
                } else {
                    protocol.response(&request, Err(anyhow!("No schedule is running")))?;
                }
            }
        }
    }
}
