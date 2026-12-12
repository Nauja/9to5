//! Load schedule sources, resolve schedule dependencies, and compile them into
//! the smallest fitting fixed profile or an explicitly requested profile. The
//! host loads that package into a `Machine`.

#[cfg(feature = "parser")]
mod bytecode_slot;
#[cfg(feature = "parser")]
mod c_string;
#[cfg(feature = "parser")]
mod compiler;
#[cfg(feature = "parser")]
mod days;
#[cfg(feature = "parser")]
mod loader;
#[cfg(feature = "parser")]
mod lower;
#[cfg(feature = "parser")]
pub use lower::{PendingRecordPathItem, PendingRecordPathStep};
pub mod metadata;
#[cfg(test)]
mod package_display;
#[cfg(feature = "parser")]
mod type_expr;
mod unpacker;
pub mod value_format;
#[cfg(feature = "parser")]
mod verifier;

#[cfg(feature = "packer")]
pub mod packer;

pub use metadata::{print_calendar_metadata_with_limits, CalendarLimits};

#[cfg(feature = "cli")]
pub mod cli;

use std::path::Path;

use anyhow::{Context, Result};

#[cfg(feature = "parser")]
use anyhow::ensure;
#[cfg(feature = "parser")]
use days::day_index;
#[cfg(feature = "parser")]
use nineto5_ast::{
    parse_schedule, HeaderValue, RecordPathStep as AstRecordPathStep, SourceSchedule,
    SourceScheduleHeader, ValueExpr,
};
#[cfg(feature = "parser")]
use nineto5_core::{cells_for_width, encode_f14, pack_u32_7, u14, u7, weekday_of, U14_MAX};
#[cfg(feature = "parser")]
use nineto5_lang::{day_to_iso, ScheduleHeaderValue};
#[cfg(feature = "parser")]
use std::collections::{BTreeSet, HashMap};

#[cfg(feature = "parser")]
pub use bytecode_slot::BytecodeSlot;
#[cfg(feature = "parser")]
pub use compiler::{CompileDiagnostic, CompileDiagnosticsError, Compiler};
#[cfg(feature = "parser")]
pub use verifier::{
    DefaultStackVerifier, StackEffect, StackFlow, StackInput, StackInputAccess, StackInputType,
    StackInstruction, StackProgram, StackSource, StackValueType, StackVerificationError,
    StackVerifier,
};

/// A custom syscall's numeric dispatch ID and statically known typed stack
/// contract. `inputs` list consumed values from top of stack downward, while
/// `outputs` list values in the order the handler shelves them.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, Default)]
pub struct SyscallMapping {
    entries: HashMap<String, SyscallDefinition>,
}

#[cfg(feature = "parser")]
#[derive(Debug, Clone)]
pub struct SyscallDefinition {
    pub id: u14,
    pub inputs: Vec<TypeExpr>,
    pub outputs: Vec<TypeExpr>,
}

/// A stack input accepted by a syscall. These compiler-facing contracts stay
/// in SCK so the runtime crate does not depend on source type expressions.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SyscallInput {
    Any,
    OneOf(&'static [TypeExpr]),
}

#[cfg(feature = "parser")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SyscallSignature {
    /// Inputs ordered from the top of the stack downward.
    pub inputs: &'static [SyscallInput],
    /// Results ordered as the handler shelves them.
    pub outputs: &'static [TypeExpr],
}

#[cfg(feature = "parser")]
fn builtin_syscall_signature(syscall: nineto5_lang::Syscall) -> SyscallSignature {
    use nineto5_lang::Syscall as S;
    use SyscallInput::{Any, OneOf};
    const EMPTY: &[TypeExpr] = &[];
    const BOOL: &[TypeExpr] = &[TypeExpr::Bool];
    const TYPE: &[TypeExpr] = &[TypeExpr::Type];
    const U7: &[TypeExpr] = &[TypeExpr::U7];
    const U14: &[TypeExpr] = &[TypeExpr::U14];
    const I14: &[TypeExpr] = &[TypeExpr::I14];
    const F14: &[TypeExpr] = &[TypeExpr::F14];
    const CHAR: &[TypeExpr] = &[TypeExpr::Char];
    // Built-in host record ID 128 is the Bcd type registered by Compiler.
    const TIME: &[TypeExpr] = &[TypeExpr::Record(128)];
    const MILLIS: &[TypeExpr] = &[TypeExpr::U14, TypeExpr::U14];
    const NUMERIC: &[TypeExpr] = &[
        TypeExpr::U7,
        TypeExpr::I7,
        TypeExpr::U14,
        TypeExpr::I14,
        TypeExpr::F14,
    ];
    const INTEGER: &[TypeExpr] = &[TypeExpr::U7, TypeExpr::I7, TypeExpr::U14, TypeExpr::I14];
    const NONE: &[SyscallInput] = &[];
    const ANY: &[SyscallInput] = &[Any];
    const TYPE_IN: &[SyscallInput] = &[OneOf(TYPE)];
    const TYPE_PAIR: &[SyscallInput] = &[OneOf(TYPE), OneOf(TYPE)];
    const U7_IN: &[SyscallInput] = &[OneOf(U7)];
    const U14_IN: &[SyscallInput] = &[OneOf(U14)];
    const BOOL_U7_IN: &[SyscallInput] = &[OneOf(BOOL), OneOf(U7)];
    const NUMERIC_IN: &[SyscallInput] = &[OneOf(NUMERIC)];
    const NUMERIC_PAIR: &[SyscallInput] = &[OneOf(NUMERIC), OneOf(NUMERIC)];
    const INTEGER_PAIR: &[SyscallInput] = &[OneOf(INTEGER), OneOf(INTEGER)];
    const DIV_RESULTS: &[TypeExpr] = &[TypeExpr::U14, TypeExpr::U14];
    const FLOAT_IN: &[SyscallInput] = &[OneOf(F14)];
    const FLOAT_TRIPLE: &[SyscallInput] = &[OneOf(F14), OneOf(F14), OneOf(F14)];
    let (inputs, outputs) = match syscall {
        S::Brief | S::Peek => (NONE, CHAR),
        S::Time => (NONE, TIME),
        S::Millis => (NONE, MILLIS),
        S::Type => (ANY, TYPE),
        S::DataType => (NONE, TYPE),
        S::Span | S::Length => (TYPE_IN, U14),
        S::IsNumeric
        | S::IsString
        | S::IsBool
        | S::IsType
        | S::IsFloat
        | S::IsSigned
        | S::IsUnsigned
        | S::IsInt
        | S::IsPointer
        | S::IsRecord
        | S::IsArray
        | S::IsChar
        | S::IsLabel => (TYPE_IN, BOOL),
        S::IsInstance => (TYPE_PAIR, BOOL),
        S::Sleep => (U14_IN, EMPTY),
        S::Div => (INTEGER_PAIR, DIV_RESULTS),
        S::FToU => (FLOAT_IN, U14),
        S::FToI => (FLOAT_IN, I14),
        S::FCmp => (NUMERIC_PAIR, I14),
        S::FFrom | S::FSqrt | S::FFloor | S::FCeil => (NUMERIC_IN, F14),
        S::FAdd | S::FSub | S::FMul | S::FDiv | S::FMod => (NUMERIC_PAIR, F14),
        S::FLerp => (FLOAT_TRIPLE, F14),
        S::GpioGet => (U7_IN, BOOL),
        S::GpioSet => (BOOL_U7_IN, EMPTY),
        S::GpioRelease => (U7_IN, EMPTY),
        S::Print | S::Println => (ANY, EMPTY),
        S::Noop | S::Break | S::Trace | S::Flush => (NONE, EMPTY),
    };
    SyscallSignature { inputs, outputs }
}

#[cfg(feature = "parser")]
impl SyscallMapping {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a syscall without a declared typed stack contract.
    pub fn insert(&mut self, name: String, id: u14) -> Option<SyscallDefinition> {
        self.entries.insert(
            name,
            SyscallDefinition {
                id,
                inputs: Vec::new(),
                outputs: Vec::new(),
            },
        )
    }

    /// Add a syscall and declare the types its handler consumes and shelves.
    pub fn insert_typed(
        &mut self,
        name: String,
        id: u14,
        inputs: impl Into<Vec<TypeExpr>>,
        outputs: impl Into<Vec<TypeExpr>>,
    ) -> Option<SyscallDefinition> {
        self.entries.insert(
            name,
            SyscallDefinition {
                id,
                inputs: inputs.into(),
                outputs: outputs.into(),
            },
        )
    }

    pub fn get(&self, name: &str) -> Option<&SyscallDefinition> {
        self.entries.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &SyscallDefinition)> {
        self.entries.iter()
    }

    pub fn drain(&mut self) -> impl Iterator<Item = (String, SyscallDefinition)> + '_ {
        self.entries.drain()
    }

    pub fn contains_key(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }
}

#[cfg(feature = "parser")]
/// Compile-time record field representation before type-table indexing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedRecordField {
    pub name: String,
    pub kind: TypeExpr,
    pub offset: u14,
}

#[cfg(feature = "parser")]
/// Compile-time record layout before conversion to the calendar image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedRecordType {
    pub name: String,
    pub schedule: String,
    pub fields: Vec<LinkedRecordField>,
    pub span: u14,
    /// Stable host ABI tag for a host-provided record type.
    pub host_tag: Option<u8>,
}

/// Compiler-local calendar location; runtime code addresses day and hour
/// indices independently and does not need this source-layout helper.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct SlotAddress {
    pub day: u14,
    pub hour: u8,
}

#[cfg(feature = "parser")]
impl SlotAddress {
    pub(crate) fn at_index(day: i32, hour: u8) -> Self {
        Self {
            day: day as u14,
            hour,
        }
    }
}

#[cfg(feature = "parser")]
fn header_value(value: &impl serde::Serialize) -> ScheduleHeaderValue {
    // `SourceScheduleHeader::extra` may be backed by a separate serde_json
    // instance when SCK is embedded by another workspace. Normalize through
    // serde so the conversion below always matches SCK's local Value type.
    let value = serde_json::to_value(value).expect("a serde_json value must serialize");
    header_json_value(&value)
}

#[cfg(feature = "parser")]
fn source_schedule_version(header: &SourceScheduleHeader) -> Option<String> {
    match header.extra.get("version") {
        Some(serde_json::Value::String(version)) => Some(version.clone()),
        _ => None,
    }
}

#[cfg(feature = "parser")]
fn source_schedule_calendar_type(
    header: &SourceScheduleHeader,
) -> Option<nineto5_lang::MemoryType> {
    header
        .extra
        .get("memory")
        .or_else(|| header.extra.get("calendar"))
        .and_then(serde_json::Value::as_str)
        .and_then(nineto5_lang::MemoryType::parse)
}

/// Find the source position for the next authored instruction by matching its
/// exact text while walking the original schedule in source order.
#[cfg(feature = "parser")]
fn source_location_for_instruction(
    source: &str,
    next_line: &mut usize,
    raw: &str,
) -> Option<(usize, usize, usize)> {
    for (line_index, source_line) in source.lines().enumerate().skip(*next_line) {
        let line = source_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let instruction = if let Some((first, rest)) = line.split_once(char::is_whitespace) {
            let is_time = first.split_once(':').is_some_and(|(hour, minute)| {
                hour.parse::<u8>().is_ok() && minute.parse::<u8>().is_ok()
            });
            if is_time {
                rest.trim_start()
            } else {
                line
            }
        } else {
            line
        };
        if instruction == raw {
            *next_line = line_index + 1;
            let byte_column = source_line.find(raw)?;
            let column = source_line[..byte_column].chars().count() + 1;
            return Some((line_index + 1, column, raw.chars().count()));
        }
    }
    None
}

#[cfg(feature = "parser")]
fn header_json_value(value: &serde_json::Value) -> ScheduleHeaderValue {
    match value {
        serde_json::Value::Null => ScheduleHeaderValue::Null,
        serde_json::Value::Bool(value) => ScheduleHeaderValue::Bool(*value),
        serde_json::Value::Number(value) => ScheduleHeaderValue::Number(value.to_string()),
        serde_json::Value::String(value) => ScheduleHeaderValue::String(value.clone()),
        serde_json::Value::Array(values) => {
            ScheduleHeaderValue::Array(values.iter().map(header_json_value).collect())
        }
        serde_json::Value::Object(values) => ScheduleHeaderValue::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), header_json_value(value)))
                .collect(),
        ),
    }
}

#[cfg(feature = "parser")]
pub use days::{
    resolve_body_days, resolve_body_days_with_records, resolve_schedule_days,
    resolve_schedule_days_with_records, source_days, source_days_with_records,
};
#[cfg(feature = "parser")]
pub use lower::{
    lower_address, lower_instruction_with, lower_instruction_with_record_fields, lower_unlinked,
};
pub use nineto5_lang::{Calendar32k, Label, MemoryType, Package, SourceMapLabel};
#[cfg(feature = "parser")]
pub use nineto5_lang::{Schedule, ScheduleHeader};
#[cfg(feature = "packer")]
pub use packer::*;
#[cfg(feature = "parser")]
pub use type_expr::TypeExpr;

#[cfg(all(feature = "bf", feature = "parser"))]
pub use loader::BfPacker;
#[cfg(all(feature = "net", feature = "parser"))]
pub use loader::UrlPacker;
#[cfg(feature = "parser")]
pub use loader::{
    from_path as packer_from_path, from_path_with_home as packer_from_path_with_home,
    schedule_name_from_slug, HomeScheduleLoader, LoadedSchedule, MemPacker, Packer, PackerError,
    ScheduleLoader, SourcePacker,
};
#[cfg(feature = "net")]
pub use unpacker::UrlUnpacker;
pub use unpacker::{
    from_path as unpacker_from_path, unpack_path, PathUnpacker, UnpackError, Unpacker,
};

/// Load and compile sources via [`packer_from_path`], then [`compile_packer`].
///
/// Same as [`compile_path_with_home`] with no explicit home (falls back to
/// `$NINETO5_HOME` when set).
#[cfg(feature = "parser")]
pub fn compile_path(input_path: impl AsRef<Path>) -> Result<Package> {
    compile_path_with_home(input_path, None)
}

/// Load and compile sources, with an optional home for `schedules:` lookup.
///
/// When `home` is `Some`, `{home}/schedules/{name}.9t5` replaces
/// `$NINETO5_HOME/schedules`. Accepts local `.9t5` schedules, (with the `bf`
/// feature) `.b` / `.bf` Brainfuck files or `.ook` Ook! files. With `net`, it
/// also accepts `http(s)://` `.9t5` URLs.
/// Precompiled `.9t5c` / PNG calendars use [`load_path`].
#[cfg(feature = "parser")]
pub fn compile_path_with_home(
    input_path: impl AsRef<Path>,
    home: Option<&Path>,
) -> Result<Package> {
    compile_path_with_options(input_path, home, true)
}

/// Like [`compile_path_with_home`], optionally including per-slot source maps.
#[cfg(feature = "parser")]
pub fn compile_path_with_options(
    input_path: impl AsRef<Path>,
    home: Option<&Path>,
    include_source_map: bool,
) -> Result<Package> {
    compile_path_with_source_options(input_path, home, include_source_map, true)
}

/// Like [`compile_path_with_options`], also controlling full schedule source storage.
#[cfg(feature = "parser")]
pub fn compile_path_with_source_options(
    input_path: impl AsRef<Path>,
    home: Option<&Path>,
    include_source_map: bool,
    include_source: bool,
) -> Result<Package> {
    compile_path_with_source_options_and_syscalls(
        input_path,
        home,
        include_source_map,
        include_source,
        SyscallMapping::new(),
    )
}

/// Like [`compile_path_with_source_options`], parsing source-level syscall names
/// through a host-provided mapping.
#[cfg(feature = "parser")]
pub fn compile_path_with_source_options_and_syscalls(
    input_path: impl AsRef<Path>,
    home: Option<&Path>,
    include_source_map: bool,
    include_source: bool,
    syscalls: SyscallMapping,
) -> Result<Package> {
    let input_path = input_path.as_ref();
    let extension = input_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    match extension.as_str() {
        "9t5c" => anyhow::bail!(
            "{}: Package package; use load_path / Package::from_bytes",
            input_path.display()
        ),
        #[cfg(feature = "png")]
        "png" => anyhow::bail!(
            "{}: PNG input must contain a Calendar32k; use load_path",
            input_path.display()
        ),
        _ => {
            let loader = loader::from_path_with_home(input_path, home)
                .with_context(|| format!("opening {}", input_path.display()))?;
            compile_packer_with_source_options_and_syscalls(
                loader,
                include_source_map,
                include_source,
                syscalls,
            )
        }
    }
}

/// Load a runnable calendar from `input_path`.
///
/// Same as [`load_path_with_home`] with no explicit home.
pub fn load_path(input_path: impl AsRef<Path>) -> Result<Package> {
    load_path_with_home(input_path, None)
}

/// Load a runnable calendar from `input_path`.
///
/// - `.9t5c` / `.png` → [`unpack_path`] ([`Unpacker`])
/// - otherwise → [`compile_path_with_home`] (`.9t5` / http `.9t5`)
///
/// `home` is only used when compiling sources (not for calendard `.9t5c` / PNG).
pub fn load_path_with_home(input_path: impl AsRef<Path>, home: Option<&Path>) -> Result<Package> {
    let input_path = input_path.as_ref();
    let path_str = input_path
        .to_str()
        .with_context(|| format!("path is not valid UTF-8: {}", input_path.display()))?;
    let extension = input_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    match extension.as_str() {
        "9t5c" => {
            unpack_path(path_str).with_context(|| format!("unpacking {}", input_path.display()))
        }
        #[cfg(feature = "png")]
        "png" => {
            unpack_path(path_str).with_context(|| format!("unpacking {}", input_path.display()))
        }
        #[cfg(feature = "parser")]
        _ => compile_path_with_home(input_path, home),
        #[cfg(not(feature = "parser"))]
        _ => {
            let _ = home;
            anyhow::bail!("source schedules require the nineto5-sck `parser` feature")
        }
    }
}

/// Install a prebuilt entry calendar (hosts that skip source compilation).
///
/// Uses schedule key `"schedule"` when no `name:` is available (tests / scratch).
#[cfg(feature = "parser")]
pub fn load_calendar(calendar: Schedule) -> Package {
    load_calendar_named("schedule", calendar)
}

/// Like [`load_calendar`], but registers the entry calendar under `entry_key`.
#[cfg(feature = "parser")]
pub fn load_calendar_named(entry_key: &str, calendar: Schedule) -> Package {
    let mut compiler = Compiler::new();
    compiler.profile_selection = Some(calendar.header.calendar_type);
    compiler.calendar_type = nineto5_lang::MemoryType::Vec;
    let mut entry_schedule = calendar;
    if entry_schedule.span == 0 {
        let base = compiler.layout_cursor.max(0);
        entry_schedule.start =
            u14::try_from(base).expect("new schedule start is within the 14-bit calendar range");
        entry_schedule.span = u14::try_from((U14_MAX as i32 - base).max(0))
            .expect("schedule span is within the 14-bit calendar range");
        compiler.layout_cursor = base + i32::from(entry_schedule.span);
    }
    let entry = compiler.insert_schedule(entry_key, entry_schedule);
    compiler.entry = entry;
    compiler.into_package()
}

#[cfg(feature = "parser")]
impl Compiler {
    /// Lower one additional instruction using this compiler's current label table.
    ///
    /// Unknown labels allocate a forward index (`calendar` stays `None` until
    /// the matching day header defines them).
    pub fn lower_instruction(
        &mut self,
        owner: &str,
        instruction: nineto5_ast::Instruction,
    ) -> Result<BytecodeSlot<PendingRecordPathItem>> {
        self.lower_instruction_entry(owner, instruction)
    }

    /// Lower an instruction together with any extension arguments it needs.
    pub fn lower_instruction_entry(
        &mut self,
        owner: &str,
        instruction: nineto5_ast::Instruction,
    ) -> Result<BytecodeSlot<PendingRecordPathItem>> {
        if let nineto5_ast::Instruction::UnshelveAs {
            operand: nineto5_ast::UnshelveAsOperand::Value(value),
        } = &instruction
        {
            anyhow::ensure!(
                matches!(value, ValueExpr::TypeOf(_)),
                "the value in `unshelve as` must have type `type` (use typeof(...))"
            );
        }
        if let nineto5_ast::Instruction::UnshelveAs {
            operand: nineto5_ast::UnshelveAsOperand::Address(address),
        } = &instruction
        {
            let kind = self
                .header_address_kind(owner, address)
                .context("resolving the `unshelve as` address")?;
            anyhow::ensure!(
                kind == TypeExpr::Type,
                "the address in `unshelve as` must have type `type`"
            );
        }
        match &instruction {
            nineto5_ast::Instruction::ShelveValue { value } => {
                if let Some(kind) = value_expr_kind(value) {
                    self.intern_kind(kind)?;
                }
            }
            nineto5_ast::Instruction::ShelveData
            | nineto5_ast::Instruction::UnshelveData
            | nineto5_ast::Instruction::UnshelveAs {
                operand: nineto5_ast::UnshelveAsOperand::StackTag,
            } => {
                // These operations use the default data-pointer type if no
                // typed label has aimed the pointer yet.
                self.intern_kind(TypeExpr::U7)?;
            }
            _ => {}
        }
        let syscall_mapping = self.syscall_mapping.clone().unwrap_or_default();
        let compiler = std::cell::RefCell::new(self);
        let mut too_many_labels = None;
        let mut private_reference = None;
        let mut private_offset_reference = None;
        let mut unknown_record_field = None;
        let mut invalid_reference_type = None;
        let mut unknown_syscall = None;
        let mut unknown_type = None;
        let mut unshelve_type_label = None;
        let mut unknown_span = None;
        let mut unknown_length = None;
        let mut lookup = |lib: Option<&str>, name: &str| {
            let index = compiler
                .borrow_mut()
                .label_index(owner, lib, name, &mut private_reference);
            if index as usize >= compiler.borrow().calendar_type.label_capacity() {
                too_many_labels = Some((name.to_string(), index));
            }
            index
        };
        let mut lookup_offset = |lib: Option<&str>, name: &str| {
            let index =
                compiler
                    .borrow_mut()
                    .label_index(owner, lib, name, &mut private_offset_reference);
            index
        };
        let mut resolve_syscall = |name: &str| {
            if let Some(kind_name) = name.strip_prefix("\0unshelve_as_type:") {
                let resolved = {
                    let mut compiler = compiler.borrow_mut();
                    if let Some(kind) = record_field_kind(kind_name, &compiler.record_names) {
                        compiler.intern_kind(kind).ok()
                    } else {
                        let label_index = compiler.label_index_for_expression(owner, kind_name);
                        if let Some(index) = label_index.filter(|index| {
                            compiler.label_kinds.get(*index as usize).copied().flatten()
                                == Some(TypeExpr::Type)
                        }) {
                            unshelve_type_label = Some(index);
                            Some(0)
                        } else {
                            None
                        }
                    }
                };
                return match resolved {
                    Some(index) => index,
                    None => {
                        if unknown_type.is_none() {
                            unknown_type = Some(kind_name.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(kind_name) = name.strip_prefix("\0as_type:") {
                let resolved = {
                    let mut compiler = compiler.borrow_mut();
                    record_path_override_kind(kind_name, &compiler.record_names)
                        .and_then(|kind| compiler.intern_kind(kind).ok())
                };
                return match resolved {
                    Some(index) => index,
                    None => {
                        if unknown_type.is_none() {
                            unknown_type = Some(kind_name.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(argument) = name.strip_prefix("\0span:") {
                let span = compiler.borrow().resolve_span(owner, argument).ok();
                return match span {
                    Some(span) => span,
                    None => {
                        if unknown_span.is_none() {
                            unknown_span = Some(argument.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(argument) = name.strip_prefix("\0length:") {
                let length = compiler.borrow().resolve_length(owner, argument).ok();
                return match length {
                    Some(length) => length,
                    None => {
                        if unknown_length.is_none() {
                            unknown_length = Some(argument.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(kind_name) = name.strip_prefix("\0typeof:") {
                let resolved = {
                    let mut compiler = compiler.borrow_mut();
                    let kind = record_field_kind(kind_name, &compiler.record_names).or_else(|| {
                        let (schedule, label) = kind_name
                            .split_once('.')
                            .map_or((owner, kind_name), |(schedule, label)| (schedule, label));
                        let qname = format!("{schedule}.{label}");
                        let label_index = compiler.labels.get(&qname).copied().or_else(|| {
                            if kind_name.contains('.') {
                                None
                            } else {
                                compiler.global_labels.get(label).copied()
                            }
                        });
                        label_index
                            .and_then(|index| compiler.label_kinds.get(index as usize))
                            .and_then(|kind| *kind)
                    });
                    kind.and_then(|kind| compiler.intern_kind(kind).ok())
                };
                return match resolved {
                    Some(index) => index,
                    None => {
                        if unknown_type.is_none() {
                            unknown_type = Some(kind_name.to_string());
                        }
                        0
                    }
                };
            }
            let id = lower::resolve_syscall_id(&syscall_mapping, name);
            match id {
                Some(id) => {
                    let mut required = Vec::<TypeExpr>::new();
                    if let Some(definition) = syscall_mapping.get(name) {
                        if definition.id == id {
                            required.extend(definition.inputs.iter().copied());
                            required.extend(definition.outputs.iter().copied());
                        }
                    }
                    if let Ok(syscall) = nineto5_lang::Syscall::try_from(id) {
                        let signature = builtin_syscall_signature(syscall);
                        required.extend(
                            signature
                                .inputs
                                .iter()
                                .filter_map(|input| match input {
                                    SyscallInput::Any => None,
                                    SyscallInput::OneOf(kinds) => Some(*kinds),
                                })
                                .flat_map(|group| group.iter())
                                .copied(),
                        );
                        required.extend(signature.outputs.iter().copied());
                    }
                    let mut compiler = compiler.borrow_mut();
                    for kind in required {
                        if let Err(error) = compiler.intern_kind(kind) {
                            if unknown_syscall.is_none() {
                                unknown_syscall = Some(format!("{name} ({error})"));
                            }
                            break;
                        }
                    }
                    id
                }
                None => {
                    if unknown_syscall.is_none() {
                        unknown_syscall = Some(name.to_string());
                    }
                    0
                }
            }
        };
        let mut branch_expression = None;
        let mut branch_record_path = Vec::new();
        let mut extra_args = Vec::new();
        let bytecode =
            lower::lower_instruction_with_record_fields_and_extra_and_syscalls_and_reference_types(
                instruction,
                &mut lookup,
                &mut lookup_offset,
                &mut |lib, base, parent_fields, field| {
                    let compiler_ref = compiler.borrow();
                    let schedule = lib.unwrap_or(owner);
                    let qname = format!("{schedule}.{base}");
                    let cast_root = parent_fields
                        .iter()
                        .rposition(|entry| entry.starts_with("\0as:"));
                    let root = if let Some(index) = cast_root {
                        let kind = record_path_override_kind(
                            &parent_fields[index][4..],
                            &compiler_ref.record_names,
                        );
                        kind.map(|kind| (kind, &parent_fields[index + 1..]))
                    } else {
                        compiler_ref.record_label_types.get(&qname).map(
                            |(type_id, root_pointer)| {
                                (
                                    if *root_pointer {
                                        TypeExpr::RecordPtr(*type_id)
                                    } else {
                                        TypeExpr::Record(*type_id)
                                    },
                                    parent_fields,
                                )
                            },
                        )
                    };
                    let resolved = root.and_then(|(root_kind, parent_fields)| {
                        let layouts = &compiler_ref.record_types;
                        let mut current_kind = root_kind;
                        let mut current_type = match current_kind {
                            TypeExpr::Record(id)
                            | TypeExpr::RecordPtr(id)
                            | TypeExpr::ArrayRecord(id, _)
                            | TypeExpr::ArrayRecordPtr(id, _) => id,
                            _ => return None,
                        };
                        for parent_field in parent_fields {
                            if let Some(name) = parent_field.strip_prefix("\0as:") {
                                current_kind =
                                    record_path_override_kind(name, &compiler_ref.record_names)?;
                                current_type = match current_kind {
                                    TypeExpr::Record(id) | TypeExpr::ArrayRecord(id, _) => id,
                                    _ => return None,
                                };
                            } else if parent_field.is_empty() {
                                current_kind = current_kind.pointer_target()?;
                                current_type = match current_kind {
                                    TypeExpr::Record(id) => id,
                                    TypeExpr::ArrayRecord(id, _) => id,
                                    _ => return None,
                                };
                            } else {
                                current_type = match current_kind {
                                    TypeExpr::Record(id) => id,
                                    TypeExpr::ArrayRecord(id, _) => id,
                                    _ => return None,
                                };
                                let parent = layouts.get(current_type as usize)?;
                                let parent =
                                    parent.fields.iter().find(|f| f.name == *parent_field)?;
                                current_kind = parent.kind;
                                current_type = match parent.kind {
                                    TypeExpr::Record(id) | TypeExpr::RecordPtr(id) => id,
                                    TypeExpr::ArrayRecord(id, _)
                                    | TypeExpr::ArrayRecordPtr(id, _) => id,
                                    _ => current_type,
                                };
                            }
                        }
                        layouts
                            .get(current_type as usize)
                            .and_then(|record| record.fields.iter().position(|f| f.name == field))
                    });
                    if resolved.is_none() {
                        unknown_record_field = Some((qname, field.to_string()));
                    }
                    resolved.unwrap_or(0) as u8
                },
                &mut branch_expression,
                &mut branch_record_path,
                &mut extra_args,
                &mut resolve_syscall,
                &mut |lib, base, steps| {
                    let resolved_kind = {
                        let compiler_ref = compiler.borrow();
                        let schedule = lib.unwrap_or(owner);
                        let qname = format!("{schedule}.{base}");
                        let label_index = compiler_ref.labels.get(&qname).copied().or_else(|| {
                            if lib.is_none() {
                                compiler_ref.global_labels.get(base).copied()
                            } else {
                                None
                            }
                        });
                        label_index
                            .and_then(|index| compiler_ref.label_kinds.get(index as usize))
                            .and_then(|kind| *kind)
                            .and_then(|mut kind| {
                                for step in steps {
                                    kind = match step {
                                        AstRecordPathStep::AsType(name) => {
                                            record_path_override_kind(
                                                name,
                                                &compiler_ref.record_names,
                                            )?
                                        }
                                        AstRecordPathStep::Dereference => kind.pointer_target()?,
                                        AstRecordPathStep::Index(_) => kind.array_elem()?,
                                        AstRecordPathStep::Field(name) => {
                                            let record_id = match kind {
                                                TypeExpr::Record(id) | TypeExpr::RecordPtr(id) => {
                                                    id
                                                }
                                                _ => return None,
                                            };
                                            compiler_ref
                                                .record_types
                                                .get(record_id as usize)?
                                                .fields
                                                .iter()
                                                .find(|field| field.name == *name)?
                                                .kind
                                        }
                                    };
                                }
                                Some(kind)
                            })
                    };
                    let Some(pointer_kind) = resolved_kind.and_then(pointer_kind) else {
                        if invalid_reference_type.is_none() {
                            invalid_reference_type = Some(format!("{base} reference path"));
                        }
                        return 0;
                    };
                    match compiler.borrow_mut().intern_kind(pointer_kind) {
                        Ok(index) => index,
                        Err(error) => {
                            if invalid_reference_type.is_none() {
                                invalid_reference_type = Some(error.to_string());
                            }
                            0
                        }
                    }
                },
            );
        if let Some(name) = unknown_type {
            anyhow::bail!("unknown or invalid type in typeof({name})");
        }
        if let Some(name) = unknown_span {
            anyhow::bail!("unknown or invalid type or label in span({name})");
        }
        if let Some(name) = unknown_length {
            anyhow::bail!("unknown or invalid type or label in length({name})");
        }
        if let Some(name) = unknown_syscall {
            anyhow::bail!("unknown syscall or invalid syscall signature `{name}`");
        }
        if let Some((name, field)) = unknown_record_field {
            anyhow::bail!("unknown record field {name}.{field}");
        }
        if let Some(message) = invalid_reference_type {
            anyhow::bail!("cannot determine reference type for {message}");
        }
        if let Some((name, index)) = too_many_labels {
            anyhow::bail!(
                "too many labels: {name} would use index {index}, but the maximum is {}",
                compiler.borrow().calendar_type.label_capacity() - 1
            );
        }
        if let Some((schedule, name)) = private_reference.or(private_offset_reference) {
            anyhow::bail!("schedule {owner:?} cannot reference private label {schedule}.{name}");
        }
        // The lowerer already copied `branch_record_path` onto the returned
        // slot. Appending it here duplicates every field/index step and makes
        // paths such as `Ball.radius` attempt to select a field from `i14`.
        let mut slot = bytecode;
        if let Some(index) = unshelve_type_label {
            slot.bytecode =
                nineto5_lang::Bytecode::UnshelveAsImmediate(nineto5_lang::ImmediateArgKind::Label);
            slot.operand = Some(index);
        }
        if !extra_args.is_empty() {
            slot.extra_args = extra_args.into();
        }
        slot.branch_expression = branch_expression;
        Ok(slot)
    }
}

/// Compile sources into the smallest fitting fixed profile unless the entry
/// schedule explicitly selects a memory profile.
///
/// Stores `loader` on a [`Compiler`] and walks dependencies depth-first,
/// loading each `schedules:` name through [`Compiler::packer`]. Hosts may
/// register global schedule sources on the compiler before entry compilation.
#[cfg(feature = "parser")]
pub fn compile_packer(packer: impl Packer + 'static) -> Result<Package> {
    compile_packer_with_options(packer, true)
}

/// Compile source schedules, optionally attaching source maps to bytecode slots.
#[cfg(feature = "parser")]
pub fn compile_packer_with_options(
    packer: impl Packer + 'static,
    include_source_map: bool,
) -> Result<Package> {
    compile_packer_with_source_options(packer, include_source_map, true)
}

/// Compile source schedules, controlling source maps and full schedule source independently.
#[cfg(feature = "parser")]
pub fn compile_packer_with_source_options(
    packer: impl Packer + 'static,
    include_source_map: bool,
    include_source: bool,
) -> Result<Package> {
    compile_packer_with_source_options_and_syscalls(
        packer,
        include_source_map,
        include_source,
        SyscallMapping::new(),
    )
}

/// Compile source schedules using syscall names supplied by the embedding host.
#[cfg(feature = "parser")]
pub fn compile_packer_with_source_options_and_syscalls(
    packer: impl Packer + 'static,
    include_source_map: bool,
    include_source: bool,
    syscalls: SyscallMapping,
) -> Result<Package> {
    compile_packer_with_setup(packer, include_source_map, include_source, syscalls, |_| {
        Ok(())
    })
}

/// Compile a source graph after allowing the embedding host to configure the
/// compiler (for example, by registering global schedules).
#[cfg(feature = "parser")]
pub fn compile_packer_with_setup(
    packer: impl Packer + 'static,
    include_source_map: bool,
    include_source: bool,
    syscalls: SyscallMapping,
    setup: impl FnOnce(&mut Compiler) -> Result<()>,
) -> Result<Package> {
    let mut compiler = Compiler::with_packer(packer)
        .include_source_map(include_source_map)
        .include_source(include_source)
        .syscall_mapping(syscalls);
    setup(&mut compiler)?;
    compiler.compile()
}

#[cfg(feature = "parser")]
impl Compiler {
    /// Register a host-defined record type for schedules compiled by this
    /// session. Host tags 12..=127 are stable ABI identities; tag 11 remains
    /// reserved for source-defined generic records. Field types may refer to
    /// previously registered host records using their returned record ID.
    pub fn register_host_record_type(
        &mut self,
        name: impl Into<String>,
        tag: u8,
        fields: Vec<(String, TypeExpr)>,
    ) -> Result<u16> {
        let name = name.into();
        ensure!(!name.is_empty(), "host record name cannot be empty");
        ensure!(
            (12..=127).contains(&tag),
            "host record tags must be in the range 12..=127"
        );
        ensure!(
            !self.record_names.contains_key(&name),
            "duplicate record type {name:?}"
        );
        ensure!(
            !self
                .record_types
                .iter()
                .any(|record| record.host_tag == Some(tag)),
            "duplicate host record tag {tag}"
        );
        ensure!(
            fields.len() <= 128,
            "host record {name} has more than 128 fields"
        );

        let type_id = 128 + u16::from(tag - 12);
        let mut linked_fields = Vec::with_capacity(fields.len());
        let mut offset = 0u16;
        let mut names = BTreeSet::new();
        for (field_name, kind) in fields {
            ensure!(
                names.insert(field_name.clone()),
                "duplicate field {field_name} in host record {name}"
            );
            let span = label_storage_span(kind, &self.record_types).with_context(|| {
                format!("invalid type for host record field {name}.{field_name}")
            })?;
            ensure!(
                span > 0,
                "host record field {name}.{field_name} has zero span"
            );
            linked_fields.push(LinkedRecordField {
                name: field_name,
                kind,
                offset,
            });
            offset = offset
                .checked_add(span)
                .context("host record span exceeds u14")?;
        }
        ensure!(
            offset > 0,
            "host record {name} must have at least one field"
        );

        self.record_types
            .resize_with(type_id as usize + 1, || LinkedRecordType {
                name: String::new(),
                schedule: String::new(),
                fields: Vec::new(),
                span: 0,
                host_tag: None,
            });
        self.record_types[type_id as usize] = LinkedRecordType {
            name: name.clone(),
            schedule: String::new(),
            fields: linked_fields,
            span: offset,
            host_tag: Some(tag),
        };
        self.record_names.insert(name, type_id);
        Ok(type_id)
    }

    fn reserve_source_record(&mut self, name: &str, schedule: &str) -> Result<u16> {
        ensure!(
            !self
                .record_names
                .get(name)
                .and_then(|id| self.record_types.get(usize::from(*id)))
                .is_some_and(|record| record.host_tag.is_some()),
            "record type {name:?} is reserved by the host"
        );
        let type_id = self.source_record_count;
        ensure!(type_id < 128, "record type table exceeds 128 entries");
        self.source_record_count += 1;
        if self.record_types.len() <= type_id as usize {
            self.record_types
                .resize_with(type_id as usize + 1, || LinkedRecordType {
                    name: String::new(),
                    schedule: String::new(),
                    fields: Vec::new(),
                    span: 0,
                    host_tag: None,
                });
        }
        self.record_types[type_id as usize] = LinkedRecordType {
            name: name.to_owned(),
            schedule: schedule.to_owned(),
            fields: Vec::new(),
            span: 0,
            host_tag: None,
        };
        self.record_names.insert(name.to_owned(), type_id);
        Ok(type_id)
    }

    /// Read the entry schedule header without consuming the source packer.
    pub fn entry_schedule_header(&mut self) -> Result<nineto5_ast::SourceScheduleHeader> {
        let mut header = self
            .packer
            .load_entry_schedule_header()
            .context("reading entry schedule header")?;
        if header.name.is_empty() {
            header.name = self
                .packer
                .entry_schedule_name_hint()
                .unwrap_or_else(|| "Schedule".to_string());
        }
        validate_schedule_name(&header.name)?;
        Ok(header)
    }

    /// Queue a schedule whose bare label names will be exported to schedules
    /// compiled in this session. Queued global sources are compiled before the
    /// packer's entry schedule.
    pub fn add_global_schedule_source(&mut self, source: &str) -> Result<()> {
        let schedule = parse_schedule(source.as_bytes()).context("parsing global schedule")?;
        let key = schedule.header.name.clone();
        validate_schedule_name(&key)?;
        ensure!(!self.has_schedule(&key), "duplicate schedule name {key:?}");
        ensure!(
            self.global_schedules.insert(key.clone()),
            "duplicate global schedule name {key:?}"
        );
        self.global_sources.push((schedule, source.to_owned()));
        Ok(())
    }

    /// Parse, register, and compile one additional schedule against the
    /// compiler's current label/type tables. Schedules are laid out in
    /// relative sparse maps and relocated after all schedule bodies are known.
    /// The newly added schedule becomes the entry; call
    /// [`Self::set_entry_schedule`] to select another one explicitly.
    pub fn add_schedule_source(&mut self, source: &str) -> Result<u32> {
        self.add_schedule_source_with_visibility(source, false)
    }

    fn add_schedule_source_with_visibility(&mut self, source: &str, global: bool) -> Result<u32> {
        let mut schedule = parse_schedule(source.as_bytes()).context("parsing added schedule")?;
        let key = schedule.header.name.clone();
        validate_schedule_name(&key)?;
        ensure!(!self.has_schedule(&key), "duplicate schedule name {key:?}");
        if global {
            self.global_schedules.insert(key.clone());
        }

        // Reserve names first so record fields can refer to later declarations
        // in this same schedule. Layout then resolves each record from leaves up.
        let mut pending = Vec::new();
        for record in &schedule.body.records {
            ensure!(
                !self.record_names.contains_key(&record.name),
                "duplicate record type {:?}",
                record.name
            );
            let type_id = self.reserve_source_record(&record.name, &key)?;
            pending.push((type_id, record.clone()));
        }
        while !pending.is_empty() {
            let pending_before = pending.len();
            let mut deferred = Vec::new();
            for (type_id, record) in pending {
                let mut fields = Vec::new();
                let mut offset = 0u16;
                let mut names = BTreeSet::new();
                let mut wait_for_type = false;
                ensure!(
                    record.fields.len() <= 128,
                    "record {} has more than 128 fields",
                    record.name
                );
                for field in &record.fields {
                    ensure!(
                        names.insert(&field.name),
                        "duplicate field {} in record {}",
                        field.name,
                        record.name
                    );
                    let kind =
                        record_field_kind(&field.kind, &self.record_names).with_context(|| {
                            format!(
                                "unknown field type {:?} for {}.{}",
                                field.kind, record.name, field.name
                            )
                        })?;
                    ensure!(
                        kind.array_count() != Some(0) || kind.is_pointer(),
                        "record field {}.{} needs an explicit size for its array type",
                        record.name,
                        field.name
                    );
                    let span = match kind {
                        TypeExpr::Record(id) => {
                            let span = self.record_types[id as usize].span;
                            if span == 0 {
                                wait_for_type = true;
                                break;
                            }
                            span
                        }
                        TypeExpr::ArrayRecord(id, count) => {
                            let span = self.record_types[id as usize].span;
                            if span == 0 {
                                wait_for_type = true;
                                break;
                            }
                            span.checked_mul(count)
                                .context("record array is too large")?
                        }
                        _ => kind.span(),
                    };
                    fields.push(LinkedRecordField {
                        name: field.name.clone(),
                        kind,
                        offset,
                    });
                    offset = offset
                        .checked_add(span)
                        .context("record layout is too large")?;
                }
                if wait_for_type {
                    deferred.push((type_id, record));
                    continue;
                }
                ensure!(
                    offset > 0,
                    "record {} must have at least one field",
                    record.name
                );
                self.record_types[type_id as usize] = LinkedRecordType {
                    name: record.name,
                    schedule: key.clone(),
                    fields,
                    span: offset,
                    host_tag: None,
                };
            }
            ensure!(
                deferred.len() < pending_before,
                "record layouts contain a recursive type cycle"
            );
            pending = deferred;
        }

        let authored_days = source_days_with_records(&schedule.body, &self.record_types)?;

        let mut shell = Schedule::new();
        shell.header.name =
            (!schedule.header.name.is_empty()).then(|| schedule.header.name.clone());
        shell.header.version = source_schedule_version(&schedule.header);
        shell.header.calendar_type = source_schedule_calendar_type(&schedule.header);
        shell.source_start_day = authored_days.iter().copied().min().unwrap_or(0);
        shell.header.extra = schedule
            .header
            .extra
            .iter()
            .map(|(name, value)| (name.clone(), header_value(value)))
            .collect();
        shell.header.author = schedule.header.author.clone();
        shell.header.blurb = optional_blurb(&schedule.header.blurb);
        shell.source = self.include_source.then(|| source.to_owned());
        let index = self.insert_schedule(&key, shell);
        // Allocate all labels before lowering any instruction in this body.
        for entry in &schedule.body.entries {
            let Some(name) = entry.label.as_deref() else {
                continue;
            };
            ensure!(
                global || !self.global_labels.contains_key(name),
                "cannot define label {key}.{name}: {name} is already globally defined"
            );
            let index = self.alloc_forward(&key, name);
            ensure!(
                index != U14_MAX,
                "too many labels while declaring {key}.{name}"
            );
            let kind = self.source_entry_kind(&key, entry)?;
            self.label_kinds[index as usize] = Some(kind);
            if global {
                ensure!(
                    !self.global_labels.contains_key(name),
                    "duplicate global label {name:?}"
                );
                self.global_labels.insert(name.to_string(), index);
            }
            let type_id = match entry.value.as_ref() {
                Some(HeaderValue::Record { name, .. })
                | Some(HeaderValue::ArrayRecord { name, .. }) => {
                    self.record_names.get(name).copied()
                }
                _ => entry.declared_kind.as_deref().and_then(|kind| {
                    let unpointed = kind.strip_suffix('*').unwrap_or(kind);
                    match record_field_kind(unpointed, &self.record_names)? {
                        TypeExpr::Record(id) | TypeExpr::ArrayRecord(id, _) => Some(id),
                        _ => None,
                    }
                }),
            };
            if let Some(type_id) = type_id {
                let pointer = entry
                    .declared_kind
                    .as_deref()
                    .is_some_and(|kind| kind.ends_with('*'));
                self.record_label_types
                    .insert(format!("{key}.{name}"), (type_id, pointer));
            }
        }

        let original_schedule_for_values = schedule.clone();
        schedule.body.entries.retain(|entry| !is_value_label(entry));
        resolve_schedule_days_with_records(&mut schedule, &self.record_types)?;
        self.layout_schedule(
            &key,
            &schedule,
            source,
            self.include_source_map,
            self.include_source,
        )?;
        self.pending_values
            .push((key, original_schedule_for_values, authored_days));
        self.entry = index;
        Ok(index)
    }

    /// Allocate deferred values after all instruction labels. All values share
    /// the writable data region, so forward references can be resolved first.
    pub(crate) fn finalize_value_regions(&mut self) -> Result<()> {
        if self.values_finalized {
            return Ok(());
        }
        self.data_start = self.layout_cursor;
        self.data_cursor = self.layout_cursor;
        let pending_values = std::mem::take(&mut self.pending_values);

        // Resolve every value label's address before evaluating initializers,
        // allowing references to labels declared later in the source.
        for (key, schedule, authored_days) in &pending_values {
            for (entry_index, entry) in schedule.body.entries.iter().enumerate() {
                if !is_value_label(entry) {
                    continue;
                }
                let name = entry
                    .label
                    .as_deref()
                    .context("value label requires a name")?;
                ensure!(
                    entry.slots.is_empty(),
                    "value label {name} cannot have day content"
                );
                let source_day = authored_days[entry_index];
                let kind = self.source_entry_kind(key, entry)?;
                let day = self.data_cursor;
                let span = i32::from(label_storage_span(kind, &self.record_types)?) + 1;
                let end = day
                    .checked_add(span)
                    .context("data region exceeds the calendar address range")?;
                ensure!(
                    end <= U14_MAX as i32,
                    "data region exceeds the calendar address range (top day is reserved for the stack)"
                );
                self.define_label_at_source_day(key, name, day, kind, source_day)?;
                self.data_cursor = end;
            }
        }
        for (key, schedule, authored_days) in &pending_values {
            for (entry_index, entry) in schedule.body.entries.iter().enumerate() {
                if !is_value_label(entry) {
                    continue;
                }
                let name = entry.label.as_deref().expect("validated value label");
                let source_day = authored_days[entry_index];
                let index = self.labels[&format!("{key}.{name}")];
                let day = i32::from(
                    self.label_targets[index as usize]
                        .expect("preassigned value label")
                        .day,
                );
                let kind = self.source_entry_kind(key, entry)?;
                let type_index = self.intern_kind(kind)?;
                let bytes = match &entry.value {
                    Some(value) => self.header_entry_value_bytes(key, entry, value)?,
                    None => vec![0; usize::from(label_storage_span(kind, &self.record_types)?)],
                };
                ensure!(
                    bytes.len() <= usize::from(label_storage_span(kind, &self.record_types)?),
                    "initializer for {name} exceeds its declared storage span"
                );
                self.set_data_byte(
                    day,
                    u7::try_from(type_index).context("label type index exceeds seven bits")?,
                    source_day,
                );
                for (offset, byte) in bytes.into_iter().enumerate() {
                    self.set_data_byte(day + offset as i32 + 1, byte, source_day + offset as u32);
                }
            }
        }
        self.data_end = self.data_cursor;
        self.values_finalized = true;
        Ok(())
    }

    /// Select the schedule that hosts should start executing.
    pub fn set_entry_schedule(&mut self, name: &str) -> Result<()> {
        self.entry = self
            .schedule_index(name)
            .with_context(|| format!("unknown entry schedule {name:?}"))?;
        Ok(())
    }

    /// Load the entry schedule from [`Self::packer`], resolve dependencies the
    /// same way, and return the finished calendar.
    pub fn compile(mut self) -> Result<Package> {
        if let Some(mapping) = self.syscall_mapping.clone() {
            for (name, definition) in mapping.iter() {
                ensure!(
                    definition.id <= U14_MAX,
                    "syscall `{name}` has ID {}, which does not fit the 14-bit dispatch operand",
                    definition.id
                );
            }
        }
        let mut loaded = self
            .packer
            .load_entry_schedule()
            .context("loading entry schedule")?;
        if loaded.schedule.header.name.is_empty() {
            loaded.schedule.header.name = self
                .packer
                .entry_schedule_name_hint()
                .unwrap_or_else(|| "Schedule".to_string());
        }
        let requested_profile = if let Some(value) = loaded
            .schedule
            .header
            .extra
            .get("memory")
            .or_else(|| loaded.schedule.header.extra.get("calendar"))
        {
            let name = value
                .as_str()
                .context("entry schedule header `memory` must be a string")?;
            Some(
                nineto5_lang::MemoryType::parse(name)
                    .with_context(|| format!("unsupported calendar type {name:?}"))?,
            )
        } else if let Some(Some(profile)) = self.profile_selection {
            Some(profile)
        } else if self.calendar_type != nineto5_lang::MemoryType::default() {
            Some(self.calendar_type)
        } else {
            None
        };
        self.profile_selection = Some(requested_profile);
        // Compile in an unbounded Vec layout first. A concrete profile is
        // selected only after the complete ROM and RAM requirements are known.
        self.calendar_type = nineto5_lang::MemoryType::Vec;
        let entry_key = loaded.schedule.header.name.clone();
        validate_schedule_name(&entry_key)?;
        // Load the complete graph before assigning user label indices or
        // executable days so forward references resolve consistently.
        let mut sources = std::mem::take(&mut self.global_sources);
        let mut visited: BTreeSet<String> = self
            .global_schedules
            .iter()
            .map(|name| name.to_lowercase())
            .collect();
        let mut dependencies = Vec::new();
        for (global, _) in &sources {
            self.collect_dependencies(global, &mut visited, &mut dependencies)?;
        }
        sources.extend(dependencies);
        let mut dependencies = Vec::new();
        self.collect_dependencies(&loaded.schedule, &mut visited, &mut dependencies)?;
        sources.extend(dependencies);
        sources.push((loaded.schedule, loaded.source));
        for (schedule, _) in &sources {
            let key = &schedule.header.name;
            ensure!(!self.has_schedule(key), "duplicate schedule name {key:?}");
            self.insert_schedule(key, Schedule::new());
        }
        // Reserve every record type first so fields can refer forward to
        // nested records. Layouts are resolved after the complete name table
        // is available.
        let mut record_declarations = Vec::new();
        for (schedule, _) in &sources {
            for record in &schedule.body.records {
                ensure!(
                    !self.record_names.contains_key(&record.name),
                    "duplicate record type {:?}",
                    record.name
                );
                let type_id = self.reserve_source_record(&record.name, &schedule.header.name)?;
                record_declarations.push((type_id, record.clone()));
            }
        }
        let mut pending = record_declarations;
        while !pending.is_empty() {
            let pending_before = pending.len();
            let mut deferred = Vec::new();
            for (type_id, record) in pending {
                let mut fields = Vec::new();
                let mut offset = 0u16;
                let mut names = BTreeSet::new();
                ensure!(
                    record.fields.len() <= 128,
                    "record {} has more than 128 fields",
                    record.name
                );
                for field in &record.fields {
                    ensure!(
                        names.insert(&field.name),
                        "duplicate field {} in record {}",
                        field.name,
                        record.name
                    );
                    let kind =
                        record_field_kind(&field.kind, &self.record_names).with_context(|| {
                            format!(
                                "unknown field type {:?} for {}.{}",
                                field.kind, record.name, field.name
                            )
                        })?;
                    ensure!(
                        kind.array_count() != Some(0) || kind.is_pointer(),
                        "record field {}.{} needs an explicit size for its array type",
                        record.name,
                        field.name
                    );
                    let span = match kind {
                        TypeExpr::Record(id) => {
                            let span = self.record_types[id as usize].span;
                            if span == 0 {
                                deferred.push((type_id, record.clone()));
                                break;
                            }
                            span
                        }
                        TypeExpr::ArrayRecord(id, count) => {
                            let span = self.record_types[id as usize].span;
                            if span == 0 {
                                deferred.push((type_id, record.clone()));
                                break;
                            }
                            span.checked_mul(count)
                                .context("record array is too large")?
                        }
                        _ => kind.span(),
                    };
                    fields.push(LinkedRecordField {
                        name: field.name.clone(),
                        kind,
                        offset,
                    });
                    offset = offset
                        .checked_add(span)
                        .context("record layout is too large")?;
                }
                if deferred
                    .last()
                    .is_some_and(|(deferred_id, _)| *deferred_id == type_id)
                {
                    continue;
                }
                ensure!(
                    offset > 0,
                    "record {} must have at least one field",
                    record.name
                );
                let schedule_name = self.record_types[type_id as usize].schedule.clone();
                self.record_types[type_id as usize] = LinkedRecordType {
                    name: record.name,
                    schedule: schedule_name,
                    fields,
                    span: offset,
                    host_tag: None,
                };
            }
            ensure!(
                deferred.len() < pending_before,
                "record layouts contain a recursive type cycle"
            );
            pending = deferred;
        }
        let authored_days: HashMap<String, Vec<u32>> = sources
            .iter()
            .map(|(schedule, _)| {
                Ok((
                    schedule.header.name.clone(),
                    source_days_with_records(&schedule.body, &self.record_types)?,
                ))
            })
            .collect::<Result<_>>()?;
        for (schedule, _) in &sources {
            if let Some(index) = self.schedule_index(&schedule.header.name) {
                self.schedules[index as usize].source_start_day = authored_days
                    .get(&schedule.header.name)
                    .and_then(|days| days.iter().copied().min())
                    .unwrap_or(0);
            }
        }
        for (schedule, _) in &sources {
            let key = &schedule.header.name;
            let mut declared = BTreeSet::new();
            for entry in &schedule.body.entries {
                if let Some(name) = &entry.label {
                    ensure!(declared.insert(name), "duplicate label {key}.{name}");
                    ensure!(
                        self.global_schedules.contains(key)
                            || !self.global_labels.contains_key(name),
                        "cannot define label {key}.{name}: {name} is already globally defined"
                    );
                    let index = self.alloc_forward(key, name);
                    ensure!(
                        index != U14_MAX,
                        "too many labels while declaring {key}.{name}"
                    );
                    let kind = self.source_entry_kind(key, entry)?;
                    self.label_kinds[index as usize] = Some(kind);
                    if self.global_schedules.contains(key) {
                        ensure!(
                            !self.global_labels.contains_key(name),
                            "duplicate global label {name:?}"
                        );
                        self.global_labels.insert(name.clone(), index);
                    }
                    if let Some(
                        HeaderValue::ArrayRecord {
                            name: type_name, ..
                        }
                        | HeaderValue::Record {
                            name: type_name, ..
                        },
                    ) = &entry.value
                    {
                        let type_id = *self.record_names.get(type_name).with_context(|| {
                            format!("unknown record type {type_name:?} for {key}.{name}")
                        })?;
                        self.record_label_types
                            .insert(format!("{key}.{name}"), (type_id, false));
                    } else if let Some(declared_kind) = entry.declared_kind.as_deref() {
                        let pointer = declared_kind.ends_with('*');
                        let unpointed_kind =
                            declared_kind.strip_suffix('*').unwrap_or(declared_kind);
                        if let Some(TypeExpr::Record(type_id) | TypeExpr::ArrayRecord(type_id, _)) =
                            record_field_kind(unpointed_kind, &self.record_names)
                        {
                            self.record_label_types
                                .insert(format!("{key}.{name}"), (type_id, pointer));
                        }
                    }
                }
            }
        }
        for (mut schedule, source) in sources {
            let key = schedule.header.name.clone();
            let original_schedule = schedule.clone();
            schedule.body.entries.retain(|entry| !is_value_label(entry));
            resolve_schedule_days_with_records(&mut schedule, &self.record_types)?;
            let include_source_map = self.include_source_map;
            let include_source = self.include_source;
            self.layout_schedule(&key, &schedule, &source, include_source_map, include_source)?;
            self.pending_values
                .push((key.clone(), original_schedule, authored_days[&key].clone()));
        }
        self.fail_on_compile_diagnostics()?;
        self.finalize_value_regions()?;
        let entry_index = self
            .schedule_index(&entry_key)
            .expect("entry schedule was laid out");
        // Entry is set when the draft is finalized below.
        self.entry = entry_index;
        if let Some(index) = self.label_targets.iter().position(Option::is_none) {
            anyhow::bail!("label index {index} was referenced but never defined");
        }
        self.try_into_package()
    }

    fn collect_dependencies(
        &mut self,
        schedule: &SourceSchedule,
        visited: &mut BTreeSet<String>,
        sources: &mut Vec<(SourceSchedule, String)>,
    ) -> Result<()> {
        for dep in schedule.header.schedules.iter().flatten() {
            if !visited.insert(dep.to_lowercase()) {
                continue;
            }
            let mut loaded = self
                .packer
                .load_schedule(dep)
                .with_context(|| format!("schedule \"{dep}\""))?;
            if loaded.schedule.header.name.is_empty() {
                loaded.schedule.header.name = crate::loader::schedule_name_from_slug(dep);
            }
            validate_schedule_name(&loaded.schedule.header.name)
                .with_context(|| format!("schedule {dep:?}"))?;
            self.collect_dependencies(&loaded.schedule, visited, sources)?;
            sources.push((loaded.schedule, loaded.source));
        }
        Ok(())
    }
}

#[cfg(feature = "parser")]
fn is_value_label(entry: &nineto5_ast::SourceScheduleEntry) -> bool {
    entry.label.is_some() && (entry.value.is_some() || entry.declared_kind.is_some())
}

/// Layout `schedule`'s own body into a new schedule calendar on `compiler`.
#[cfg(feature = "parser")]
impl Compiler {
    fn layout_schedule(
        &mut self,
        key: &str,
        schedule: &SourceSchedule,
        source: &str,
        include_source_map: bool,
        include_source: bool,
    ) -> Result<()> {
        let compiler = self;
        let mut cal = Schedule::new();
        cal.header.name = (!schedule.header.name.is_empty()).then(|| schedule.header.name.clone());
        cal.header.version = source_schedule_version(&schedule.header);
        cal.header.calendar_type = source_schedule_calendar_type(&schedule.header);
        cal.header.extra = schedule
            .header
            .extra
            .iter()
            .map(|(key, value)| (key.clone(), header_value(value)))
            .collect();
        cal.header.author = schedule.header.author.clone();
        cal.header.blurb = optional_blurb(&schedule.header.blurb);
        cal.source_start_day = source_days_with_records(&schedule.body, &compiler.record_types)?
            .into_iter()
            .min()
            .unwrap_or(0);
        cal.source = include_source.then(|| source.to_owned());
        let index = compiler.insert_schedule(key, cal);

        let base = compiler.layout_cursor.max(0);
        compiler.set_schedule_layout(index, base);
        let end = compiler.layout_body(key, schedule, source, base, include_source_map)?;
        ensure!(
            end <= U14_MAX as i32,
            "schedule {key:?} exceeds the calendar address range (top day is reserved for the stack)"
        );
        let span = u14::try_from((end - base).max(0))
            .context("schedule span exceeds the 14-bit calendar range")?;

        {
            let cal = &mut compiler.schedules[index as usize];
            cal.start = u14::try_from(base)
                .context("schedule start exceeds the 14-bit calendar address range")?;
            cal.span = span;
        }
        compiler.layout_cursor = end;
        Ok(())
    }
}

/// Map a day-header value to its linked value kind. Array lengths are element counts.
#[cfg(feature = "parser")]
fn label_kind(value: Option<&HeaderValue>) -> TypeExpr {
    let Some(value) = value else {
        return TypeExpr::Label;
    };
    match value {
        HeaderValue::Bool(_) => TypeExpr::Bool,
        HeaderValue::Char(_) => TypeExpr::Char,
        HeaderValue::Byte(_) => TypeExpr::U7,
        HeaderValue::SignedByte(_) => TypeExpr::I7,
        HeaderValue::U14(_) => TypeExpr::U14,
        HeaderValue::I14(_) => TypeExpr::I14,
        HeaderValue::F14(_) => TypeExpr::F14,
        HeaderValue::Expression(value) => value_expr_kind(value).unwrap_or(TypeExpr::Label),
        HeaderValue::String(_) => {
            let len = header_value_bytes(value, true, &[])
                .map(|bytes| bytes.len().max(1).min(U14_MAX as usize) as u14)
                .unwrap_or(1);
            TypeExpr::ArrayChar(len)
        }
        HeaderValue::Array { value: elem, len } => {
            let len = (*len).min(U14_MAX as u32) as u14;
            match elem.as_ref() {
                HeaderValue::Bool(_) => TypeExpr::ArrayBool(len),
                HeaderValue::Char(_) => TypeExpr::ArrayChar(len),
                HeaderValue::Byte(_) => TypeExpr::ArrayU7(len),
                HeaderValue::SignedByte(_) => TypeExpr::ArrayI7(len),
                HeaderValue::U14(_) => TypeExpr::ArrayU14(len),
                HeaderValue::I14(_) => TypeExpr::ArrayI14(len),
                // Parser rejects non-integer array elements; fall back to u7.
                _ => TypeExpr::ArrayU7(len),
            }
        }
        HeaderValue::ArrayValues(values) => {
            let len = values.len().min(U14_MAX as usize) as u14;
            match values.first() {
                Some(HeaderValue::Bool(_)) => TypeExpr::ArrayBool(len),
                Some(HeaderValue::Char(_)) => TypeExpr::ArrayChar(len),
                Some(HeaderValue::Byte(_)) => TypeExpr::ArrayU7(len),
                Some(HeaderValue::SignedByte(_)) => TypeExpr::ArrayI7(len),
                Some(HeaderValue::U14(_)) => TypeExpr::ArrayU14(len),
                Some(HeaderValue::I14(_)) => TypeExpr::ArrayI14(len),
                _ => TypeExpr::ArrayU7(len),
            }
        }
        HeaderValue::ArrayRecord { .. } | HeaderValue::Record { .. } => TypeExpr::Label,
    }
}

#[cfg(feature = "parser")]
fn value_expr_kind(value: &ValueExpr) -> Option<TypeExpr> {
    Some(match value {
        ValueExpr::Bool(_) => TypeExpr::Bool,
        ValueExpr::Char(_) => TypeExpr::Char,
        ValueExpr::Int(_) => TypeExpr::U14,
        ValueExpr::SignedInt(_) => TypeExpr::I14,
        ValueExpr::Float(_) => TypeExpr::F14,
        ValueExpr::Syscall(_) => TypeExpr::U14,
        ValueExpr::TypeOf(_) => TypeExpr::Type,
        ValueExpr::SpanOf(_) => TypeExpr::U14,
        ValueExpr::LengthOf(_) => TypeExpr::U14,
        ValueExpr::AddrValue { .. } => TypeExpr::U7,
        ValueExpr::LabelReference { .. } | ValueExpr::AddressLength { .. } => TypeExpr::U14,
        ValueExpr::Not(_) | ValueExpr::Compare { .. } => TypeExpr::Bool,
        ValueExpr::BitNot(value) => value_expr_kind(value)?,
    })
}

#[cfg(feature = "parser")]
fn record_path_override_kind(name: &str, record_names: &HashMap<String, u16>) -> Option<TypeExpr> {
    record_field_kind(name, record_names).or_else(|| {
        let suffix = name.strip_prefix("u14")?;
        if !suffix.is_empty() && !suffix.starts_with('[') && !suffix.starts_with('*') {
            return None;
        }
        record_field_kind(&format!("u14{suffix}"), record_names)
    })
}

#[cfg(feature = "parser")]
fn record_field_kind(name: &str, record_names: &HashMap<String, u16>) -> Option<TypeExpr> {
    let pointer_depth = name.len() - name.trim_end_matches('*').len();
    let name = &name[..name.len() - pointer_depth];
    let (base_name, array_len) = if let Some(array_type) = name.strip_suffix(']') {
        let (base, count) = array_type.rsplit_once('[')?;
        let count = if count.is_empty() {
            0
        } else {
            let count = count.parse::<u14>().ok()?;
            if count == 0 {
                return None;
            }
            count
        };
        (base, Some(count))
    } else {
        if name.contains('[') {
            return None;
        }
        (name, None)
    };
    let kind = if let Some(type_id) = record_names.get(base_name) {
        match array_len {
            Some(count) => TypeExpr::ArrayRecord(*type_id, count),
            None => TypeExpr::Record(*type_id),
        }
    } else {
        let scalar = match base_name {
            "bool" => TypeExpr::Bool,
            "char" => TypeExpr::Char,
            "label" => TypeExpr::Label,
            "type" => TypeExpr::Type,
            "u7" => TypeExpr::U7,
            "i7" => TypeExpr::I7,
            "u14" => TypeExpr::U14,
            "i14" => TypeExpr::I14,
            "f14" => TypeExpr::F14,
            _ => return None,
        };
        match (scalar, array_len) {
            (kind, None) => kind,
            (TypeExpr::Bool, Some(len)) => TypeExpr::ArrayBool(len),
            (TypeExpr::Char, Some(len)) => TypeExpr::ArrayChar(len),
            (TypeExpr::U7, Some(len)) => TypeExpr::ArrayU7(len),
            (TypeExpr::I7, Some(len)) => TypeExpr::ArrayI7(len),
            (TypeExpr::U14, Some(len)) => TypeExpr::ArrayU14(len),
            (TypeExpr::I14, Some(len)) => TypeExpr::ArrayI14(len),
            (TypeExpr::Type, Some(len)) => TypeExpr::ArrayType(len),
            _ => return None,
        }
    };
    let mut result = kind;
    for _ in 0..pointer_depth {
        result = pointer_kind(result)?;
    }
    Some(result)
}

#[cfg(feature = "parser")]
fn pointer_kind(kind: TypeExpr) -> Option<TypeExpr> {
    kind.pointer_kind()
}

#[cfg(feature = "parser")]
impl Compiler {
    fn linked_label_kind(&self, value: Option<&HeaderValue>) -> TypeExpr {
        let compiler = self;
        match value {
            Some(HeaderValue::Record { name, .. }) => compiler
                .record_names
                .get(name)
                .copied()
                .map(TypeExpr::Record)
                .unwrap_or(TypeExpr::Label),
            Some(HeaderValue::ArrayRecord { name, len }) => compiler
                .record_names
                .get(name)
                .copied()
                .map(|id| TypeExpr::ArrayRecord(id, (*len).min(U14_MAX as u32) as u14))
                .unwrap_or(TypeExpr::Label),
            Some(HeaderValue::Expression(value)) => {
                value_expr_kind(value).unwrap_or(TypeExpr::Label)
            }
            _ => label_kind(value),
        }
    }

    fn source_entry_kind(
        &mut self,
        owner: &str,
        entry: &nineto5_ast::SourceScheduleEntry,
    ) -> Result<TypeExpr> {
        if let Some(kind) = entry.declared_kind.as_deref() {
            let mut label_kind = record_field_kind(kind, &self.record_names)
                .with_context(|| format!("unknown declared label type {kind:?}"))?;
            if kind.contains("[]") {
                let size = match entry.value.as_ref() {
                    Some(HeaderValue::Expression(ValueExpr::LabelReference { addr })) => {
                        let target_kind = self.header_address_kind(owner, addr)?;
                        target_kind.array_count().with_context(|| {
                            format!(
                                "pointer initializer for unsized array label {:?} must reference an array",
                                entry.label
                            )
                        })?
                    }
                    value => infer_array_size(value, &self.record_types).with_context(|| {
                        format!("inferring the array size for label {:?}", entry.label)
                    })?,
                };
                label_kind = with_array_count(label_kind, size)
                    .context("unsized array declaration is not an array type")?;
            }
            return Ok(label_kind);
        }
        Ok(self.linked_label_kind(entry.value.as_ref()))
    }
}

#[cfg(feature = "parser")]
fn with_array_count(kind: TypeExpr, count: u14) -> Option<TypeExpr> {
    use TypeExpr as T;
    if kind.is_pointer() {
        return with_array_count(kind.pointer_target()?, count)?.pointer_kind();
    }
    Some(match kind {
        T::ArrayBool(_) => T::ArrayBool(count),
        T::ArrayChar(_) => T::ArrayChar(count),
        T::ArrayU7(_) => T::ArrayU7(count),
        T::ArrayI7(_) => T::ArrayI7(count),
        T::ArrayU14(_) => T::ArrayU14(count),
        T::ArrayI14(_) => T::ArrayI14(count),
        T::ArrayRecord(record, _) => T::ArrayRecord(record, count),
        _ => return None,
    })
}

#[cfg(feature = "parser")]
fn infer_array_size(value: Option<&HeaderValue>, records: &[LinkedRecordType]) -> Result<u14> {
    let count = match value {
        Some(value @ HeaderValue::String(_)) => header_value_bytes(value, true, records)?.len(),
        Some(HeaderValue::Array { len, .. }) | Some(HeaderValue::ArrayRecord { len, .. }) => {
            usize::try_from(*len).context("array length does not fit in memory")?
        }
        Some(HeaderValue::ArrayValues(values)) => values.len(),
        _ => anyhow::bail!("an unsized array requires an array or string initializer"),
    };
    ensure!(
        count <= usize::from(U14_MAX),
        "inferred array size exceeds the u14 limit"
    );
    Ok(count as u14)
}

#[cfg(feature = "parser")]
fn label_storage_span(kind: TypeExpr, records: &[LinkedRecordType]) -> Result<u14> {
    Ok(match kind {
        TypeExpr::Record(type_id) => {
            records
                .get(type_id as usize)
                .context("label refers to an unknown record type")?
                .span
        }
        TypeExpr::ArrayRecord(type_id, count) => records
            .get(type_id as usize)
            .context("label refers to an unknown record type")?
            .span
            .checked_mul(count)
            .context("record array span is too large")?,
        _ => kind.span(),
    })
}

#[cfg(feature = "parser")]
fn decode_f14_value(value: nineto5_core::f14) -> Result<f32> {
    let half = value.bits() << 2;
    let sign = u32::from(half & 0x8000) << 16;
    let exponent = (half >> 10) & 0x1f;
    let fraction = u32::from(half & 0x03ff);
    if exponent == 0x1f {
        anyhow::bail!("non-finite f14 cannot be used as a header value");
    }
    if exponent == 0 {
        let subnormal = (fraction as f32) * (1.0 / 16_777_216.0);
        return Ok(if sign == 0 { subnormal } else { -subnormal });
    }
    let bits = sign | (u32::from(exponent + 112) << 23) | (fraction << 13);
    Ok(f32::from_bits(bits))
}

#[cfg(feature = "parser")]
fn validate_schedule_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|first| first.is_ascii_uppercase())
        && chars.all(|character| character.is_ascii_alphanumeric() || character == '_');
    ensure!(
        valid,
        "schedule name {name:?} must match lib-ident: an uppercase letter followed by alphanumeric characters or underscores"
    );
    Ok(())
}

#[cfg(feature = "parser")]
impl Compiler {
    fn header_entry_value_bytes(
        &mut self,
        owner: &str,
        entry: &nineto5_ast::SourceScheduleEntry,
        value: &HeaderValue,
    ) -> Result<Vec<u8>> {
        let value = self.resolve_header_value(owner, value)?;
        if entry.declared_kind.is_some() {
            record_field_value_bytes(
                &value,
                self.source_entry_kind(owner, entry)?,
                &self.record_types,
            )
        } else {
            header_value_bytes(&value, entry.label.is_some(), &self.record_types)
        }
    }

    fn label_index_for_expression(&self, owner: &str, name: &str) -> Option<u16> {
        let (schedule, label) = name
            .split_once('.')
            .map_or((None, name), |(schedule, label)| (Some(schedule), label));
        if let Some(schedule) = schedule {
            return self.labels.iter().find_map(|(qualified, &index)| {
                let (candidate_schedule, candidate_label) = qualified.split_once('.')?;
                (candidate_schedule.eq_ignore_ascii_case(schedule) && candidate_label == label)
                    .then_some(index)
            });
        }
        self.labels
            .iter()
            .find_map(|(qualified, &index)| {
                let (schedule, candidate) = qualified.split_once('.')?;
                (schedule.eq_ignore_ascii_case(owner) && candidate == label).then_some(index)
            })
            .or_else(|| self.global_labels.get(label).copied())
    }

    fn resolve_type_index(&mut self, owner: &str, name: &str) -> Result<u14> {
        let kind = record_field_kind(name, &self.record_names).or_else(|| {
            let index = self.label_index_for_expression(owner, name)?;
            self.label_kinds.get(index as usize).copied().flatten()
        });
        let kind = kind.with_context(|| format!("unknown type or label {name:?} in type"))?;
        self.intern_kind(kind)
            .with_context(|| format!("registering type for typeof({name})"))
    }

    fn resolve_span(&self, owner: &str, name: &str) -> Result<u14> {
        let kind = record_field_kind(name, &self.record_names).or_else(|| {
            let index = self.label_index_for_expression(owner, name)?;
            self.label_kinds.get(index as usize).copied().flatten()
        });
        let kind = kind.with_context(|| format!("unknown type or label {name:?}"))?;
        label_storage_span(kind, &self.record_types)
            .with_context(|| format!("cannot determine span({name})"))
    }

    fn resolve_length(&self, owner: &str, name: &str) -> Result<u14> {
        let kind = record_field_kind(name, &self.record_names).or_else(|| {
            let index = self.label_index_for_expression(owner, name)?;
            self.label_kinds.get(index as usize).copied().flatten()
        });
        let kind = kind.with_context(|| format!("unknown type or label {name:?}"))?;
        Ok(if kind.is_pointer() {
            1
        } else {
            kind.array_count().unwrap_or(1)
        })
    }

    fn resolve_header_value(&mut self, owner: &str, value: &HeaderValue) -> Result<HeaderValue> {
        Ok(match value {
            HeaderValue::Expression(expression) => {
                self.resolve_header_expression(owner, expression)?
            }
            HeaderValue::Array { value, len } => HeaderValue::Array {
                value: Box::new(self.resolve_header_value(owner, value)?),
                len: *len,
            },
            HeaderValue::ArrayValues(values) => HeaderValue::ArrayValues(
                values
                    .iter()
                    .map(|value| self.resolve_header_value(owner, value))
                    .collect::<Result<Vec<_>>>()?,
            ),
            HeaderValue::Record { name, fields } => HeaderValue::Record {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|field| {
                        Ok(nineto5_ast::HeaderRecordField {
                            name: field.name.clone(),
                            value: self.resolve_header_value(owner, &field.value)?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            },
            other => other.clone(),
        })
    }

    fn resolve_header_expression(&mut self, owner: &str, value: &ValueExpr) -> Result<HeaderValue> {
        Ok(match value {
            ValueExpr::Bool(value) => HeaderValue::Bool(*value),
            ValueExpr::Char(value) => HeaderValue::Char(*value),
            ValueExpr::Int(value) => HeaderValue::U14(*value),
            ValueExpr::SignedInt(value) => HeaderValue::I14(*value),
            ValueExpr::Float(value) => HeaderValue::F14(decode_f14_value(*value)?),
            ValueExpr::Syscall(name) => {
                let mapping = self.syscall_mapping.clone().unwrap_or_default();
                let id = lower::resolve_syscall_id(&mapping, name)
                    .with_context(|| format!("unknown syscall {name:?} in header value"))?;
                HeaderValue::U14(id)
            }
            ValueExpr::TypeOf(name) => HeaderValue::U14(self.resolve_type_index(owner, name)?),
            ValueExpr::SpanOf(name) => HeaderValue::U14(self.resolve_span(owner, name)?),
            ValueExpr::LengthOf(name) => HeaderValue::U14(self.resolve_length(owner, name)?),
            ValueExpr::LabelReference { addr } => {
                let day = self.header_address_day(owner, addr)?;
                ensure!(
                    (0..=i32::from(U14_MAX)).contains(&day),
                    "header label reference is outside the 14-bit address range"
                );
                HeaderValue::U14(day as u14)
            }
            ValueExpr::AddressLength { addr } => {
                let (_, _, kind) = self.resolve_header_address(owner, addr)?;
                HeaderValue::U14(
                    kind.array_count()
                        .context("header length expression requires an array or string label")?,
                )
            }
            ValueExpr::AddrValue { addr } => {
                let day = self.header_address_day(owner, addr)?;
                HeaderValue::Byte(self.header_address_byte(owner, addr, day)?)
            }
            ValueExpr::Not(inner) => {
                let inner = self.resolve_header_expression(owner, inner)?;
                HeaderValue::Bool(!header_value_truthy(&inner)?)
            }
            ValueExpr::BitNot(inner) => {
                let inner = self.resolve_header_expression(owner, inner)?;
                let (kind, bits) = header_value_integer(&inner)?;
                let mask = nineto5_core::mask_for_width(kind.width_bits());
                let bits = !bits & mask;
                match kind {
                    TypeExpr::I7 => {
                        let signed = if bits & 0x40 == 0 {
                            bits as i32
                        } else {
                            bits as i32 - 0x80
                        };
                        HeaderValue::SignedByte(signed as i8)
                    }
                    TypeExpr::I14 => {
                        let signed = if bits & 0x2000 == 0 {
                            bits as i32
                        } else {
                            bits as i32 - 0x4000
                        };
                        HeaderValue::I14(signed as i16)
                    }
                    TypeExpr::U14 => HeaderValue::U14(bits as u14),
                    _ => HeaderValue::Byte((bits & 0x7f) as u8),
                }
            }
            ValueExpr::Compare { value, op, rhs } => {
                let left = self.resolve_header_expression(owner, value)?;
                let right = self.resolve_header_expression(owner, rhs)?;
                let left = header_value_integer(&left)?.1;
                let right = header_value_integer(&right)?.1;
                HeaderValue::Bool(match op {
                    nineto5_ast::CompareOp::Is => left == right,
                    nineto5_ast::CompareOp::Has => left & right == right,
                })
            }
        })
    }

    fn header_address_label_index(
        &self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
    ) -> Result<u16> {
        match address {
            nineto5_ast::AddressExpr::Label { base, .. } => {
                let name = base.lib.as_ref().map_or_else(
                    || base.name.clone(),
                    |library| format!("{library}.{}", base.name),
                );
                self.label_index_for_expression(owner, &name)
                    .with_context(|| format!("unknown label {:?} in header value", base.name))
            }
            nineto5_ast::AddressExpr::RecordPath { base, .. } => {
                let name = base.lib.as_ref().map_or_else(
                    || base.name.clone(),
                    |library| format!("{library}.{}", base.name),
                );
                self.label_index_for_expression(owner, &name)
                    .with_context(|| format!("unknown label {:?} in header value", base.name))
            }
        }
    }

    fn header_address_kind(
        &self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
    ) -> Result<TypeExpr> {
        use nineto5_ast::{AddressExpr, RecordPathStep};

        let index = self.header_address_label_index(owner, address)?;
        let mut kind = self
            .label_kinds
            .get(index as usize)
            .copied()
            .flatten()
            .context("header address refers to a label with an unresolved type")?;
        if let AddressExpr::RecordPath { steps, .. } = address {
            for step in steps {
                kind = match step {
                    RecordPathStep::AsType(name) => {
                        record_path_override_kind(name, &self.record_names)
                            .with_context(|| format!("unknown record path type {name:?}"))?
                    }
                    RecordPathStep::Dereference => kind
                        .pointer_target()
                        .context("dereference in header address requires a pointer")?,
                    RecordPathStep::Index(_) => kind
                        .array_elem()
                        .context("index in header address requires an array")?,
                    RecordPathStep::Field(name) => {
                        let record_id = match kind {
                            TypeExpr::Record(id) | TypeExpr::ArrayRecord(id, _) => id,
                            _ => anyhow::bail!(
                                "field {name:?} follows a non-record value in header address"
                            ),
                        };
                        self.record_types
                            .get(record_id as usize)
                            .with_context(|| format!("unknown record type {record_id}"))?
                            .fields
                            .iter()
                            .find(|field| field.name == *name)
                            .with_context(|| format!("unknown field {name:?} in header address"))?
                            .kind
                    }
                };
            }
        }
        Ok(kind)
    }

    fn header_address_day(
        &mut self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
    ) -> Result<i32> {
        Ok(self.resolve_header_address(owner, address)?.1)
    }

    fn resolve_header_address(
        &mut self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
    ) -> Result<(u16, i32, TypeExpr)> {
        use nineto5_ast::{AddressExpr, RecordPathStep};
        let index = self.header_address_label_index(owner, address)?;
        let mut day = self
            .label_targets
            .get(index as usize)
            .and_then(|target| *target)
            .map(|target| i32::from(target.day))
            .with_context(|| {
                format!("header value refers to label index {index} before its address is known")
            })?;
        let mut kind = self
            .label_kinds
            .get(index as usize)
            .copied()
            .flatten()
            .context("header address refers to a label with an unresolved type")?;
        match address {
            AddressExpr::Label { offset, .. } => {
                if let Some(offset) = offset {
                    let value = self.resolve_header_expression(owner, &offset.value)?;
                    let (_, count) = header_value_integer(&value)?;
                    let count = i32::try_from(count).context("header offset is too large")?;
                    let span = i32::from(label_storage_span(kind, &self.record_types)?);
                    day = day
                        .checked_add(span.checked_mul(count).context("header offset overflows")?)
                        .context("header address is outside the calendar range")?;
                }
            }
            AddressExpr::RecordPath { steps, .. } => {
                for step in steps {
                    match step {
                        RecordPathStep::AsType(name) => {
                            kind = record_path_override_kind(name, &self.record_names)
                                .with_context(|| format!("unknown record path type {name:?}"))?;
                        }
                        RecordPathStep::Field(name) => {
                            let type_id = match kind {
                                TypeExpr::Record(type_id) | TypeExpr::ArrayRecord(type_id, _) => {
                                    type_id
                                }
                                _ => anyhow::bail!(
                                    "field {name:?} follows a non-record value in header address"
                                ),
                            };
                            let record = self
                                .record_types
                                .get(type_id as usize)
                                .with_context(|| format!("unknown record type {type_id}"))?;
                            let field = record
                                .fields
                                .iter()
                                .find(|field| field.name == *name)
                                .with_context(|| {
                                    format!("unknown field {name:?} in record {}", record.name)
                                })?;
                            day = day
                                .checked_add(i32::from(field.offset))
                                .context("record field address overflows")?;
                            kind = field.kind;
                        }
                        RecordPathStep::Index(offset) => {
                            let element = kind
                                .array_elem()
                                .context("index in header address requires an array")?;
                            let value = self.resolve_header_expression(owner, &offset.value)?;
                            let (_, count) = header_value_integer(&value)?;
                            let count =
                                i32::try_from(count).context("header array index is too large")?;
                            let span = i32::from(label_storage_span(element, &self.record_types)?);
                            day = day
                                .checked_add(
                                    span.checked_mul(count)
                                        .context("header array index overflows")?,
                                )
                                .context("header address is outside the calendar range")?;
                            kind = element;
                        }
                        RecordPathStep::Dereference => {
                            anyhow::bail!(
                                "dereferencing typed pointers is not supported in compile-time header values"
                            )
                        }
                    }
                }
            }
        }
        Ok((index, day, kind))
    }

    fn header_address_byte(
        &self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
        day: i32,
    ) -> Result<u8> {
        let index = self.header_address_label_index(owner, address)?;
        if day >= self.data_start {
            return Ok(self.data_byte_at(day));
        }
        let schedule = self
            .label_sources
            .get(&(index as u14))
            .map(|source| source.schedule)
            .context("header address has no owning schedule")?;
        Ok(self.schedule_byte_at(usize::try_from(schedule).unwrap_or(usize::MAX), day))
    }
}

#[cfg(feature = "parser")]
fn header_value_integer(value: &HeaderValue) -> Result<(TypeExpr, u32)> {
    Ok(match value {
        HeaderValue::Bool(v) => (TypeExpr::Bool, u32::from(*v)),
        HeaderValue::Char(v) | HeaderValue::Byte(v) => (TypeExpr::U7, u32::from(*v)),
        HeaderValue::SignedByte(v) => (TypeExpr::I7, *v as i32 as u32 & 0x7f),
        HeaderValue::U14(v) => (TypeExpr::U14, u32::from(*v)),
        HeaderValue::I14(v) => (TypeExpr::I14, *v as i32 as u32 & 0x3fff),
        _ => anyhow::bail!("compile-time operation requires an integer or boolean value"),
    })
}

#[cfg(feature = "parser")]
fn header_value_truthy(value: &HeaderValue) -> Result<bool> {
    Ok(header_value_integer(value)?.1 != 0)
}

/// Register or complete a label at `key.name` → (`calendar`, `day`).
///
/// If the name was already allocated as a forward reference, fills in the
/// target; otherwise takes the next free index.
#[cfg(feature = "parser")]
impl Compiler {
    #[cfg(test)]
    fn define_label(&mut self, key: &str, name: &str, day: i32, kind: TypeExpr) -> Result<()> {
        self.define_label_with_relocation(key, name, day, kind, day.max(0) as u32, true)
    }

    fn define_label_at_source_day(
        &mut self,
        key: &str,
        name: &str,
        day: i32,
        kind: TypeExpr,
        source_day: u32,
    ) -> Result<()> {
        self.define_label_with_relocation(key, name, day, kind, source_day, true)
    }

    fn define_schedule_label_at_source_day(
        &mut self,
        key: &str,
        name: &str,
        day: i32,
        kind: TypeExpr,
        source_day: u32,
    ) -> Result<()> {
        self.define_label_with_relocation(key, name, day, kind, source_day, false)
    }

    fn define_label_with_relocation(
        &mut self,
        key: &str,
        name: &str,
        day: i32,
        kind: TypeExpr,
        source_day: u32,
        is_data: bool,
    ) -> Result<()> {
        let compiler = self;
        if !compiler.global_schedules.contains(key) && compiler.global_labels.contains_key(name) {
            anyhow::bail!("cannot define label {key}.{name}: {name} is globally defined");
        }
        let qname = format!("{key}.{name}");
        let schedule = compiler
            .schedule_index(key)
            .unwrap_or_else(|| panic!("schedule calendar inserted"));
        let day =
            u14::try_from(day).context("label address is outside the 14-bit calendar range")?;
        let target = Label { day, kind: 0 };

        if let Some(&label_index) = compiler.labels.get(&qname) {
            if label_index as usize >= compiler.calendar_type.label_capacity() {
                anyhow::bail!(
                    "too many labels (max {})",
                    compiler.calendar_type.label_capacity()
                );
            }
            let index = label_index as usize;
            compiler.ensure_calendar_slot(index);
            if compiler.label_targets[index].is_some() {
                anyhow::bail!("duplicate label {qname}");
            }
            compiler.label_targets[index] = Some(target);
            compiler.label_kinds[index] = Some(kind);
            compiler.label_sources.insert(
                label_index,
                SourceMapLabel {
                    name: qname,
                    schedule,
                    source_day,
                    global: false,
                    is_data,
                },
            );
            return Ok(());
        }

        let next = compiler.allocate_label_index().ok_or_else(|| {
            anyhow::anyhow!(
                "too many labels (max {})",
                compiler.calendar_type.label_capacity()
            )
        })? as usize;
        compiler.ensure_calendar_slot(next);
        compiler.label_targets[next] = Some(target);
        compiler.label_kinds[next] = Some(kind);
        let label_index = next as u14;
        compiler.label_sources.insert(
            label_index,
            SourceMapLabel {
                name: qname.clone(),
                schedule,
                source_day,
                global: false,
                is_data,
            },
        );
        compiler.labels.insert(qname, label_index);
        Ok(())
    }

    /// Allocate a forward label index with no calendar/day yet.
    fn alloc_forward(&mut self, key: &str, name: &str) -> u14 {
        let compiler = self;
        let qname = format!("{key}.{name}");
        if let Some(label) = compiler.labels.get(&qname) {
            return *label;
        }
        let Some(next) = compiler.allocate_label_index() else {
            return U14_MAX;
        };
        // `calendar[next]` stays None until `define_label`.
        compiler.ensure_calendar_slot(next as usize);
        compiler.labels.insert(qname, next);
        next
    }

    fn ensure_calendar_slot(&mut self, index: usize) {
        let compiler = self;
        compiler.ensure_label_target_slot(index);
    }
}

/// Place `schedule`'s own entries onto schedule `key`.
///
/// Indices have already been reserved from declarations. Complete ordinary
/// label targets at executable days; value-label declarations are allocated
/// after the instruction region.
#[cfg(feature = "parser")]
impl Compiler {
    fn layout_body(
        &mut self,
        key: &str,
        schedule: &SourceSchedule,
        source: &str,
        base: i32,
        include_source_map: bool,
    ) -> Result<i32> {
        let compiler = self;
        let anchor = schedule
            .body
            .entries
            .iter()
            .filter(|entry| !entry.is_data() && !is_value_label(entry))
            .find_map(day_index)
            .unwrap_or(0);
        // Dated labeled values and unlabeled byte-valued headers retain their
        // calendar footprint. Apply initializers after lowering calendar events.
        let mut value_fills: Vec<(i32, Vec<u8>, u32)> = Vec::new();
        let mut end = base;
        let mut source_line_cursor = 0usize;

        for entry in schedule
            .body
            .entries
            .iter()
            .filter(|entry| !entry.is_data() && !is_value_label(entry))
        {
            let entry_day = day_index(entry).expect("resolve_schedule_days left Absolute days");
            let source_day = u32::try_from(entry_day).context("negative source calendar day")?;
            let day = base + workday_distance(anchor, entry_day);
            end = end.max(day + 1);

            ensure!(
                entry.value.is_none() || entry.slots.is_empty(),
                "{}: a day header with a value cannot have day content",
                day_to_iso(source_day)
            );

            if let Some(name) = &entry.label {
                let kind = compiler.source_entry_kind(key, entry)?;
                let label_span = match entry.value.as_ref() {
                    Some(value) => compiler
                        .header_entry_value_bytes(key, entry, value)?
                        .len()
                        .max(1) as i32,
                    None => i32::from(label_storage_span(kind, &compiler.record_types)?),
                };
                compiler.define_schedule_label_at_source_day(key, name, day, kind, source_day)?;
                end = end.max(day + label_span);
            }

            // Explicitly dated values retain ordinary calendar storage and span.
            if entry.label.is_some() {
                if let Some(value) = &entry.value {
                    let bytes = compiler.header_entry_value_bytes(key, entry, value)?;
                    end = end.max(day + bytes.len() as i32);
                    value_fills.push((day, bytes, source_day));
                    continue;
                }
            }

            if !entry.slots.is_empty() {
                let positions =
                    nineto5_ast::assign_slot_positions(&entry.slots).map_err(|error| {
                        anyhow::anyhow!(
                            "assigning event times on {}: {error}",
                            day_to_iso(source_day)
                        )
                    })?;
                if is_weekend(entry_day) {
                    anyhow::bail!("{}: no work is allowed on weekends", day_to_iso(source_day));
                }
                for (slot, (day_offset, hour)) in entry.slots.iter().zip(positions) {
                    // Source dates skip weekends, but compiled memory is a
                    // contiguous sequence of addressable days.
                    let event_day = day + day_offset as i32;
                    let source_event_day = advance_workdays(entry_day, day_offset);
                    let source_event_day =
                        u32::try_from(source_event_day).context("negative source event day")?;
                    end = end.max(event_day + 1);
                    let source_location =
                        source_location_for_instruction(source, &mut source_line_cursor, &slot.raw);
                    let bytecode =
                        match compiler.lower_instruction_entry(key, slot.instruction.clone()) {
                            Ok(bytecode) => bytecode,
                            Err(error) => {
                                let (line, column, length) = source_location.unwrap_or((
                                    slot.line_no,
                                    0,
                                    slot.raw.chars().count(),
                                ));
                                compiler.compile_diagnostics.push(crate::CompileDiagnostic {
                                    schedule: key.to_owned(),
                                    location: nineto5_lang::SourceMapInstruction {
                                        raw: slot.raw.clone(),
                                        line_no: u32::try_from(line).unwrap_or(u32::MAX),
                                        column: u32::try_from(column).unwrap_or(u32::MAX),
                                        length: u32::try_from(length).unwrap_or(u32::MAX),
                                        source_day: source_event_day,
                                    },
                                    source_line: source
                                        .lines()
                                        .nth(line.saturating_sub(1) as usize)
                                        .unwrap_or("")
                                        .to_owned(),
                                    message: format!("{error:#}"),
                                });
                                continue;
                            }
                        };
                    let (source_line, source_column, source_length) =
                        source_location.unwrap_or((slot.line_no, 0, 0));
                    let source_line_text = source
                        .lines()
                        .nth(source_line.saturating_sub(1) as usize)
                        .map(str::to_owned);
                    let source = include_source_map.then(|| nineto5_lang::SourceMapInstruction {
                        raw: slot.raw.clone(),
                        line_no: u32::try_from(source_line).unwrap_or(u32::MAX),
                        column: u32::try_from(source_column).unwrap_or(u32::MAX),
                        length: u32::try_from(source_length).unwrap_or(u32::MAX),
                        source_day: source_event_day,
                    });
                    compiler.note_schedule_instruction(key, event_day, source_event_day);
                    compiler.set_slot_entry(
                        compiler.schedule_index(key).expect("schedule exists"),
                        event_day,
                        usize::from(hour),
                        bytecode,
                        source,
                        source_line_text,
                        source_event_day,
                    );
                }
            } else if let Some(value) = &entry.value {
                let bytes = compiler
                    .header_entry_value_bytes(key, entry, value)
                    .with_context(|| format!("{}'s declared value", day_to_iso(source_day)))?;
                end = end.max(day + bytes.len() as i32);
                value_fills.push((day, bytes, source_day));
            }
        }

        for (day, bytes, source_day) in value_fills {
            for (i, byte) in bytes.into_iter().enumerate() {
                compiler.set_schedule_byte_source_day(
                    compiler.schedule_index(key).expect("schedule exists"),
                    day + i as i32,
                    byte,
                    source_day + i as u32,
                );
            }
        }

        Ok(end)
    }
}

/// Saturday and Sunday (weekday indices 5 and 6) are not working days.
#[cfg(feature = "parser")]
fn is_weekend(day: i32) -> bool {
    matches!(weekday_of(day as u32), 5 | 6)
}

/// Number of sequential workday positions between two authored calendar days.
/// Saturday and Sunday share the boundary position between Friday and Monday.
#[cfg(feature = "parser")]
fn workday_distance(from: i32, to: i32) -> i32 {
    fn ordinal(day: i32) -> i32 {
        // `weekday_of` accounts for the epoch starting on Thursday. A raw
        // `day % 7` is therefore not a weekday index and can collapse
        // adjacent schedule headers onto the same compiled day.
        let weekday = i32::from(weekday_of(day as u32));
        let monday = day - weekday;
        let week = (monday + 3).div_euclid(7);
        week * 5 + weekday.min(4)
    }

    ordinal(to) - ordinal(from)
}

/// Advance by `offset` working days, skipping Saturday and Sunday.
#[cfg(feature = "parser")]
fn advance_workdays(mut day: i32, offset: u32) -> i32 {
    for _ in 0..offset {
        day += 1;
        while is_weekend(day) {
            day += 1;
        }
    }
    day
}

#[cfg(feature = "parser")]
fn optional_blurb(blurb: &str) -> Option<String> {
    if blurb.is_empty() {
        None
    } else {
        Some(blurb.to_string())
    }
}

/// The bytes a day header's `= header-value` encodes to, spread across
/// `day, day + 1, ...` by the caller.
#[cfg(feature = "parser")]
fn header_value_bytes(
    value: &HeaderValue,
    has_label: bool,
    records: &[LinkedRecordType],
) -> Result<Vec<u8>> {
    let pack = |value: u32, width: u8| {
        let digits = pack_u32_7(value);
        digits[..usize::from(cells_for_width(width))].to_vec()
    };
    match value {
        HeaderValue::Bool(b) => Ok(vec![*b as u8]),
        HeaderValue::Char(c) | HeaderValue::Byte(c) => Ok(vec![*c & 0x7f]),
        HeaderValue::SignedByte(v) => Ok(pack(*v as i32 as u32, 7)),
        HeaderValue::U14(v) => Ok(pack(u32::from(*v), 14)),
        HeaderValue::I14(v) => Ok(pack(*v as i32 as u32, 14)),
        HeaderValue::F14(v) => Ok(pack(u32::from(encode_f14(*v)), 14)),
        HeaderValue::Expression(_) => {
            anyhow::bail!("header value expression was not resolved by the SCK")
        }
        HeaderValue::Array { value, len } => {
            let item = header_value_bytes(value, false, records)?;
            let count = usize::try_from(*len).context("array length does not fit in memory")?;
            let mut bytes = Vec::with_capacity(item.len().saturating_mul(count));
            for _ in 0..count {
                bytes.extend_from_slice(&item);
            }
            Ok(bytes)
        }
        HeaderValue::ArrayValues(values) => {
            let mut bytes = Vec::new();
            for value in values {
                bytes.extend_from_slice(&header_value_bytes(value, false, records)?);
            }
            Ok(bytes)
        }
        HeaderValue::Record { name, fields } => record_initializer_bytes(name, fields, records),
        HeaderValue::String(s) => {
            if has_label {
                // Quoted character-array initializers are NUL-terminated after
                // unescaping at layout time.
                let mut bytes = c_string::unescape_print_string(s).into_bytes();
                ensure!(
                    bytes.iter().all(|byte| *byte <= 0x7f),
                    "character arrays must contain only 7-bit ASCII"
                );
                bytes.push(0);
                Ok(bytes)
            } else {
                let bytes = s.clone().into_bytes();
                ensure!(
                    bytes.iter().all(|byte| *byte <= 0x7f),
                    "character values must contain only 7-bit ASCII"
                );
                Ok(bytes)
            }
        }
        HeaderValue::ArrayRecord { name, len } => {
            let record = records
                .iter()
                .find(|record| record.name == *name)
                .with_context(|| format!("unknown record type {name:?}"))?;
            ensure!(*len > 0, "record arrays must contain at least one element");
            let size = usize::from(record.span)
                .checked_mul(*len as usize)
                .context("record array is too large")?;
            ensure!(
                size <= U14_MAX as usize,
                "record array exceeds the calendar address range"
            );
            Ok(vec![0; size])
        }
    }
}

#[cfg(feature = "parser")]
fn record_initializer_bytes(
    name: &str,
    arguments: &[nineto5_ast::HeaderRecordField],
    records: &[LinkedRecordType],
) -> Result<Vec<u8>> {
    let record = records
        .iter()
        .find(|record| record.name == name)
        .with_context(|| format!("unknown record type {name:?}"))?;
    // Unspecified fields retain the type's zero value. Every supported scalar
    // type encodes zero as zero-filled seven-bit cells, as do nested records.
    let mut bytes = vec![0; usize::from(record.span)];
    let mut initialized = vec![false; record.fields.len()];
    let mut next_positional = 0;

    for argument in arguments {
        let index = if let Some(name) = &argument.name {
            record
                .fields
                .iter()
                .position(|field| field.name == *name)
                .with_context(|| format!("record {} has no field {name:?}", record.name))?
        } else {
            while next_positional < initialized.len() && initialized[next_positional] {
                next_positional += 1;
            }
            ensure!(
                next_positional < initialized.len(),
                "too many positional values for record {}",
                record.name
            );
            let index = next_positional;
            next_positional += 1;
            index
        };
        let field = &record.fields[index];
        ensure!(
            !initialized[index],
            "record {} field {} is initialized more than once",
            record.name,
            field.name
        );
        let field_bytes = record_field_value_bytes(&argument.value, field.kind, records)
            .with_context(|| format!("initializing {}.{}", record.name, field.name))?;
        let offset = usize::from(field.offset);
        let end = offset
            .checked_add(field_bytes.len())
            .context("record field offset overflow")?;
        ensure!(
            end <= bytes.len(),
            "record field {}.{} exceeds its declared layout",
            record.name,
            field.name
        );
        bytes[offset..end].copy_from_slice(&field_bytes);
        initialized[index] = true;
    }

    Ok(bytes)
}

#[cfg(feature = "parser")]
fn record_field_value_bytes(
    value: &HeaderValue,
    expected: TypeExpr,
    records: &[LinkedRecordType],
) -> Result<Vec<u8>> {
    let pack = |value: u32, width: u8| {
        let digits = pack_u32_7(value);
        digits[..usize::from(cells_for_width(width))].to_vec()
    };
    if expected.is_pointer() {
        let (source, value) = match value {
            HeaderValue::Byte(value) => (TypeExpr::U7, u32::from(*value)),
            HeaderValue::SignedByte(value) => (TypeExpr::I7, *value as i32 as u32),
            HeaderValue::U14(value) => (TypeExpr::U14, u32::from(*value)),
            HeaderValue::I14(value) => (TypeExpr::I14, *value as i32 as u32),
            _ => anyhow::bail!("expected an integer day address for a pointer"),
        };
        return Ok(pack(source.cast_to(TypeExpr::U14, value), 14));
    }
    if let Some(element_kind) = expected
        .array_elem()
        .filter(|_| !matches!(expected, TypeExpr::ArrayRecord(..)))
    {
        let element_count = match expected {
            TypeExpr::ArrayU7(n)
            | TypeExpr::ArrayBool(n)
            | TypeExpr::ArrayChar(n)
            | TypeExpr::ArrayI7(n)
            | TypeExpr::ArrayU14(n)
            | TypeExpr::ArrayI14(n)
            | TypeExpr::ArrayType(n) => usize::from(n),
            _ => unreachable!("only scalar arrays have an array element kind"),
        };
        let mut bytes = Vec::new();
        match value {
            HeaderValue::Array { value, len } => {
                ensure!(
                    usize::try_from(*len).ok() == Some(element_count),
                    "array initializer length does not match its declared type"
                );
                let item = record_field_value_bytes(value, element_kind, records)?;
                for _ in 0..element_count {
                    bytes.extend_from_slice(&item);
                }
            }
            HeaderValue::ArrayValues(values) => {
                ensure!(
                    values.len() == element_count,
                    "array initializer length does not match its declared type"
                );
                for item in values {
                    bytes.extend_from_slice(&record_field_value_bytes(
                        item,
                        element_kind,
                        records,
                    )?);
                }
            }
            HeaderValue::String(value) if element_kind == TypeExpr::Char => {
                let mut text = c_string::unescape_print_string(value).into_bytes();
                ensure!(
                    text.iter().all(|byte| *byte <= 0x7f),
                    "character arrays initialized from strings must contain only 7-bit ASCII"
                );
                text.push(0);
                ensure!(
                    text.len() <= element_count,
                    "string initializer exceeds its declared character-array length"
                );
                text.resize(element_count, 0);
                bytes = text;
            }
            _ => anyhow::bail!("expected an array initializer"),
        }
        return Ok(bytes);
    }
    let bytes = match expected {
        TypeExpr::Record(type_id) => {
            let HeaderValue::Record { name, fields } = value else {
                anyhow::bail!("expected a record initializer")
            };
            let expected_record = records
                .get(type_id as usize)
                .context("record field refers to an unknown type")?;
            ensure!(
                name == &expected_record.name,
                "expected record {}, got {name}",
                expected_record.name
            );
            record_initializer_bytes(name, fields, records)?
        }
        TypeExpr::ArrayRecord(type_id, count) => {
            let HeaderValue::ArrayRecord { name, len } = value else {
                anyhow::bail!("expected a zero-initialized record array")
            };
            let expected_record = records
                .get(type_id as usize)
                .context("record array field refers to an unknown type")?;
            ensure!(
                name == &expected_record.name && *len == u32::from(count),
                "expected [{}; {}], got [{name}; {len}]",
                expected_record.name,
                count
            );
            let span = usize::from(expected_record.span)
                .checked_mul(usize::from(count))
                .context("record array field is too large")?;
            vec![0; span]
        }
        TypeExpr::Bool => match value {
            HeaderValue::Bool(value) => vec![u8::from(*value)],
            _ => anyhow::bail!("expected a boolean value"),
        },
        TypeExpr::Char => match value {
            HeaderValue::Char(value) => vec![*value & 0x7f],
            _ => anyhow::bail!("expected a character value"),
        },
        TypeExpr::F14 => match value {
            HeaderValue::F14(value) => pack(u32::from(encode_f14(*value)), 14),
            _ => anyhow::bail!("expected an f14 value"),
        },
        destination => {
            let (source, raw) = match value {
                HeaderValue::Byte(value) => (TypeExpr::U7, u32::from(*value)),
                HeaderValue::SignedByte(value) => (TypeExpr::I7, *value as i32 as u32),
                HeaderValue::U14(value) => (TypeExpr::U14, u32::from(*value)),
                HeaderValue::I14(value) => (TypeExpr::I14, *value as i32 as u32),
                _ => anyhow::bail!("expected an integer value"),
            };
            let raw = source.cast_to(destination, raw);
            pack(raw, destination.width_bits())
        }
    };
    let expected_span = match expected {
        TypeExpr::Record(type_id) => {
            records
                .get(type_id as usize)
                .context("record field refers to an unknown type")?
                .span
        }
        TypeExpr::ArrayRecord(type_id, count) => records
            .get(type_id as usize)
            .context("record array field refers to an unknown type")?
            .span
            .checked_mul(count)
            .context("record array field is too large")?,
        _ => expected.span(),
    };
    ensure!(
        bytes.len() == usize::from(expected_span),
        "record field initializer encoded to {} cells, expected {}",
        bytes.len(),
        expected_span
    );
    Ok(bytes)
}

#[cfg(feature = "parser")]
impl Compiler {
    fn label_index(
        &mut self,
        owner: &str,
        lib: Option<&str>,
        name: &str,
        private_reference: &mut Option<(String, String)>,
    ) -> u14 {
        let compiler = self;
        let find = |labels: &std::collections::HashMap<String, u14>, key: &str| {
            labels.iter().find_map(|(qualified, &index)| {
                let (schedule, bare) = qualified.split_once('.')?;
                (schedule.eq_ignore_ascii_case(key) && bare == name).then_some(index)
            })
        };

        if let Some(lib) = lib {
            if name.starts_with('_') && !lib.eq_ignore_ascii_case(owner) {
                *private_reference = Some((lib.to_string(), name.to_string()));
                return 0;
            }
            if let Some(index) = find(&compiler.labels, lib) {
                return index;
            }
            return compiler.alloc_forward(lib, name);
        }
        if let Some(index) = find(&compiler.labels, owner) {
            return index;
        }
        if let Some(index) = compiler.global_labels.get(name) {
            return *index;
        }
        // A bare name is local to the current schedule unless a global schedule
        // has explicitly exported that name.
        // Allocate unresolved names here so later declarations complete this
        // schedule's forward reference instead of accidentally binding to a
        // dependency that registered the same name first.
        compiler.alloc_forward(owner, name)
    }
}

#[cfg(all(test, feature = "parser"))]
mod tests {
    use super::*;
    use crate::package_display::PackageDisplay;
    use nineto5_ast::{SourceScheduleBody, SourceScheduleHeader};
    use nineto5_lang::{Bytecode, Calendar, CalendarType, CalendarTypeDescriptor, Memory, Package};
    use std::collections::BTreeMap;

    fn low_ram_byte(memory: &impl Memory, index: u14) -> u7 {
        memory.read_ram_byte(index).unwrap()
    }

    fn assert_data_label(package: &Package, label: Label) {
        assert_ne!(
            package.get_type(label.kind).unwrap(),
            nineto5_lang::CalendarTypeDescriptor::Label
        );
    }

    fn run_machine<M: nineto5_lang::Memory>(machine: &mut nineto5_lang::Machine<M>, limit: u64) {
        let handler = nineto5_lang::SyscallHandlerBuilder::default()
            .print_service(nineto5_lang::NullPrintService)
            .read_service(nineto5_lang::NullReadService)
            .gpio_service(nineto5_lang::NullGpioService)
            .time_service(nineto5_lang::StdTimeService)
            .build()
            .unwrap();
        let end = machine.steps.saturating_add(limit);
        while machine.steps < end {
            match machine.status {
                nineto5_lang::MachineStatus::Running => machine.step(),
                nineto5_lang::MachineStatus::DispatchRequired(id) => {
                    let result = handler.dispatch(id, machine);
                    machine.complete_pending_syscall(id, result).unwrap();
                }
                nineto5_lang::MachineStatus::TaskRootReturnRequired => {
                    machine.complete_task_root_return(false).unwrap();
                }
                _ => break,
            }
        }
        if let nineto5_lang::MachineStatus::DispatchRequired(id) = machine.status {
            let result = handler.dispatch(id, machine);
            machine.complete_pending_syscall(id, result).unwrap();
        }
    }

    #[test]
    fn record_path_overrides_fold_static_offsets_into_one_encoded_step() {
        use nineto5_lang::{CalendarTypeDescriptor, RecordPathStep};

        for (suffix, expected_type) in [
            (" as u14", CalendarTypeDescriptor::U14),
            ("", CalendarTypeDescriptor::U7),
        ] {
            let source = format!(
                "name: FoldPath\n---\nrecord Raw:\n  u7[2] prefix\n  u7 x\nrecord View:\n  u7[3] prefix\n  u7 y\nMon 30 Nov 2026 Start:\n  on (Data.x as View).y{suffix}\n  halt\nRaw Data\n"
            );
            let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
            let words = package.calendar_words();
            let pc = usize::from(package.metadata().start_address);
            let opcode = words[pc];
            let has_argument = Bytecode::opcode_has_argument(opcode);
            let bytecode =
                Bytecode::from_opcode_words(opcode, has_argument.then(|| words[pc + 1])).unwrap();
            let path = pc + 1 + usize::from(has_argument) + usize::from(bytecode.has_operand());
            assert_eq!(words[path], RecordPathStep::Offset as u16);
            assert_eq!(words[path + 1], 5);
            assert_eq!(words[path + 2], RecordPathStep::Stop as u16);
            let type_index = words[path + 3];
            assert_eq!(
                package.types().get(usize::from(type_index)).copied(),
                Some(expected_type)
            );
        }
    }

    #[test]
    fn record_path_type_overrides_can_be_nested_and_executed() {
        use nineto5_lang::{Machine, MachineOptions, MachineStatus};
        let source = "name: CastTest\n---\nrecord Raw:\n  u7 x\n  u7 padding\n  u7 tail\nrecord View:\n  u7 a\n  u7 y\nMon 30 Nov 2026 Start:\n  on (Data.x as View).y as u14\n  book 300\n  on Result\n  book (Data.x as View).y as u14\n  halt\nRaw Data\nu14 Result\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let result = package.label_named("CastTest.Result").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        let actual = u16::from(low_ram_byte(&machine, result + 1))
            | (u16::from(low_ram_byte(&machine, result + 2)) << 7);
        assert_eq!(actual, 300);
        let formatted = nineto5_ast::dump::format_schedule(source).unwrap();
        assert!(formatted.contains("(Data.x as View).y as u14"));
        compile_packer(MemPacker::new(formatted, BTreeMap::new())).unwrap();
    }

    #[test]
    fn unshelve_as_overrides_stack_tag_and_resolves_type_labels() {
        use nineto5_lang::{Machine, MachineOptions, MachineStatus};

        let source = "name: UnshelveAs\n---\nrecord Pair:\n  u7 low\n  u7 high\nMon 30 Nov 2026 Start:\n  on Source\n  shelve\n  on Output\n  unshelve as u7\n  halt\nTue 1 Dec 2026 type MyLabel = typeof(u14)\nPair Source = Pair(low=5, high=2)\nu7 Output\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let output = package.label_named("UnshelveAs.Output").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(low_ram_byte(&machine, output + 1), 5);

        let source = "name: UnshelveAsTag\n---\nrecord Pair:\n  u7 low\n  u7 high\nMon 30 Nov 2026 Start:\n  on Source\n  shelve\n  on Output\n  unshelve as\n  halt\nTue 1 Dec 2026 u7 Output\nPair Source = Pair(low=5, high=2)\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let output = package.label_named("UnshelveAsTag.Output").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(low_ram_byte(&machine, output + 1), 5);

        let source = "name: UnshelveAsAlias\n---\nMon 30 Nov 2026 Start:\n  shelve 300\n  on Output\n  unshelve as MyLabel\n  halt\nTue 1 Dec 2026 type MyLabel = typeof(u14)\nu14 Output\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let output = package.label_named("UnshelveAsAlias.Output").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(
            u16::from(low_ram_byte(&machine, output + 1))
                | (u16::from(low_ram_byte(&machine, output + 2)) << 7),
            300
        );

        let source = "name: UnshelveAsField\n---\nrecord TypeBox:\n  type kind\nMon 30 Nov 2026 Start:\n  shelve 300\n  on Output\n  unshelve as Types.kind\n  halt\nTue 1 Dec 2026 TypeBox Types = TypeBox(kind=typeof(u14))\nu14 Output\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let output = package.label_named("UnshelveAsField.Output").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(
            u16::from(low_ram_byte(&machine, output + 1))
                | (u16::from(low_ram_byte(&machine, output + 2)) << 7),
            300
        );
    }

    #[test]
    fn record_path_override_allows_field_on_reinterpreted_array_element() {
        use nineto5_lang::{Machine, MachineOptions, MachineStatus};
        let source = "name: ArrayCast\n---\nrecord View:\n  u7 x\n  u7 y\nMon 30 Nov 2026 Start:\n  on (Bytes[0] as View).y\n  book 42\n  halt\nu7[4] Bytes\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let bytes = package.label_named("ArrayCast.Bytes").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(low_ram_byte(&machine, bytes + 2), 42);
    }

    #[test]
    fn record_path_override_rejects_unknown_types() {
        let source = "name: CastTest\n---\nrecord Raw:\n  u7 x\nMon 30 Nov 2026 Start:\n  on Data.x as Missing\n  halt\nRaw Data\n";
        assert!(compile_packer(MemPacker::new(source, BTreeMap::new())).is_err());
    }

    #[test]
    fn record_path_overrides_format_pointer_paths() {
        let source = "name: PointerCast\n---\nrecord Node:\n  u7 value\nMon 30 Nov 2026 Start:\n  on (*Ptr as Node).value as u14\n  on Ptr->value as u14\n  halt\nNode Data\nNode* Ptr = &Data\n";
        let formatted = nineto5_ast::dump::format_schedule(source).unwrap();
        assert!(formatted.contains("(*Ptr as Node).value as u14"));
        assert!(formatted.contains("Ptr->value as u14"));
        compile_packer(MemPacker::new(formatted, BTreeMap::new())).unwrap();
    }

    fn test_slot(
        calendar: &Package,
        day: nineto5_core::CalendarDay,
        hour: u32,
    ) -> Option<nineto5_lang::Bytecode> {
        if hour >= nineto5_lang::BITS_PER_DAY {
            return None;
        }
        let instruction = calendar.source_map.instruction_for_slot(day, hour as u8)?;
        let address = usize::from(instruction);
        let opcode_id = *calendar.rom.get(address)?;
        let argument = if nineto5_lang::Bytecode::opcode_has_argument(opcode_id) {
            Some(*calendar.rom.get(address + 1)?)
        } else {
            None
        };
        nineto5_lang::Bytecode::from_opcode_words(opcode_id, argument)
    }

    struct TestPacker {
        entry: SourceSchedule,
        schedules: BTreeMap<String, String>,
    }

    impl Packer for TestPacker {
        fn load_entry_schedule_header(&mut self) -> Result<SourceScheduleHeader, PackerError> {
            Ok(self.entry.header.clone())
        }

        fn load_entry_schedule(&mut self) -> Result<LoadedSchedule, PackerError> {
            Ok(LoadedSchedule {
                schedule: self.entry.clone(),
                source: String::new(),
            })
        }

        fn load_schedule(&mut self, name: &str) -> Result<LoadedSchedule, PackerError> {
            let key = name.trim_start_matches('/').to_lowercase();
            let source =
                self.schedules
                    .get(&key)
                    .cloned()
                    .ok_or_else(|| PackerError::ScheduleLoad {
                        name: name.to_string(),
                        message: "not found in test sources".into(),
                    })?;
            let schedule = source
                .parse::<SourceSchedule>()
                .map_err(|error| PackerError::SourceDecode(error.to_string()))?;
            Ok(LoadedSchedule { schedule, source })
        }
    }

    #[test]
    fn later_declarations_complete_earlier_references() {
        let source = "name: Main\n---\nMon 01 Jan 2024 Start:\n  on Index\n  book Buffer[Index]\n  halt\nu7 Index = 0\nu7[4] Buffer = [0; 4]\n";
        let calendar = compile_entry(source.parse().unwrap());
        let index = calendar.label_index("Main.Index").unwrap();
        assert!(calendar.get_label(index).is_ok());
        assert!(index <= U14_MAX);
        assert!(test_slot(&calendar, calendar.schedule().start_day(), 0).is_some());
    }

    #[test]
    fn instruction_region_precedes_value_regions() {
        let source = "name: Main\n---\nMon 01 Jan 2024 Start:\n  on Index\n  book Buffer[Index]\n  halt\nu14 Index = 0\nu7[4] Buffer = [3; 4]\n";
        let calendar = compile_entry(source.parse().unwrap());
        let index = calendar.label_named("Main.Index").unwrap();
        let buffer = calendar.label_named("Main.Buffer").unwrap();
        assert_data_label(&calendar, index);
        assert!(usize::from(index.day) < calendar.ram.len());
        assert_eq!(i32::from(buffer.day), i32::from(index.day) + 3);
        assert!(i32::from(buffer.day) + 4 <= U14_MAX as i32);
        assert!(calendar.schedule().start_day() < calendar.source_map.program_map_size);
        assert_eq!(calendar.schedule().span, 2);
        assert_eq!(
            calendar.label_location("Index"),
            Some((calendar.source_map.entry, i32::from(index.day)))
        );
        assert_eq!(
            calendar.types().get(usize::from(buffer.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::Array(1, 4))
        );
        let ram_start = i32::from(calendar.source_map.program_map_size);
        for day in ram_start + i32::from(buffer.day) + 1..ram_start + i32::from(buffer.day) + 5 {
            assert_eq!(calendar.get_byte(day), 3);
            assert!(calendar.get_day(day).is_none());
        }
        let loaded = Package::from_bytes(&calendar.to_bytes().unwrap()).unwrap();
        assert_eq!(loaded.get_byte(ram_start + i32::from(buffer.day) + 1), 3);
    }

    #[test]
    fn all_dependency_instructions_precede_value_regions() {
        let sources = BTreeMap::from([(
            "lib",
            "name: Lib\n---\nMon 01 Jan 2024 Start:\n  on Index\n  halt\nu7 Index = 1\n",
        )]);
        let source: SourceSchedule = "name: Main\nschedules: [lib]\n---\nMon 01 Jan 2024 Start:\n  on Lib.Index\n  halt\nu14[8] Buffer = [2; 8]\n".parse().unwrap();
        let calendar = compile_packer(mem_loader(source, sources)).unwrap();
        let index = calendar.label_named("Lib.Index").unwrap();
        let buffer = calendar.label_named("Main.Buffer").unwrap();
        assert_data_label(&calendar, index);
        assert!(usize::from(index.day) < calendar.ram.len());
        assert_eq!(buffer.day, index.day + 2);
        for schedule in &calendar.source_map.schedules {
            assert!(schedule.start < calendar.source_map.program_map_size);
            assert_eq!(schedule.span, 2);
        }
        assert_eq!(low_ram_byte(&calendar, index.day + 1), 1);
        assert_eq!(low_ram_byte(&calendar, buffer.day + 1), 2);
        assert_eq!(low_ram_byte(&calendar, buffer.day + 2), 0);
    }

    #[test]
    fn arithmetic_reads_packed_operands_at_their_declared_width() {
        use nineto5_lang::{Machine, MachineOptions, MachineStatus};
        for (op, expected) in [
            ("overbook", 302),
            ("underbook", 298),
            ("recur", 600),
            ("settle", 2),
        ] {
            let source = format!(
                "name: Main\n---\nMon 01 Jan 2024 u14 Wide = 300\nu7 Narrow = 2\nu7 Guard = 127\nStart:\n  on Wide\n  {op} Narrow\n  halt\n"
            );
            let calendar = compile_entry(source.parse().unwrap());
            let wide = i32::from(calendar.label_named("Main.Wide").unwrap().day);
            let guard = i32::from(calendar.label_named("Main.Guard").unwrap().day);
            let mut machine =
                Machine::from_bytecode_calendar(calendar.clone(), MachineOptions::default());
            run_machine(&mut machine, 100);
            assert_eq!(
                machine.status,
                MachineStatus::Halted,
                "{op}: {:?}",
                machine.status
            );
            let actual = u16::from(low_ram_byte(&machine, (wide + 1) as u14))
                | (u16::from(low_ram_byte(&machine, (wide + 2) as u14)) << 7);
            assert_eq!(actual, expected, "{op}");
            assert_eq!(low_ram_byte(&machine, (guard + 1) as u14), 127);
        }
    }

    #[test]
    fn code_labels_and_dated_values_use_separate_memory() {
        let schedule = "name: Main\n---\nMon 01 Jan 2024 Plain:\n  on Variable\n  halt\nu7 Variable = 2\nTue 02 Jan 2024 u7 Anonymous = 4\n"
            .parse().unwrap();
        let calendar = compile_entry(schedule);
        let data = calendar.label_named("Main.Variable").unwrap();
        let code = calendar.label_named("Main.Plain").unwrap();
        assert_data_label(&calendar, data);
        assert!(usize::from(data.day) < calendar.ram.len());
        assert!(code.day >= calendar.program_start() as u14);
        assert!(code.day < calendar.program_start() as u14 + calendar.source_map.opcode_end);
        assert_eq!(low_ram_byte(&calendar, data.day + 1), 2);
        assert_eq!(
            calendar
                .read_ram_byte(calendar.label_named("Main.Anonymous").unwrap().day + 1)
                .unwrap(),
            4
        );
        assert!(matches!(
            test_slot(&calendar, calendar.schedule().start_day(), 1),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn inferred_data_rejects_address_space_overflow() {
        let schedule = "name: Main\n---\nMon 01 Jan 2024 u7[16384] Buffer = [0; 16384]\n"
            .parse()
            .unwrap();
        assert!(compile_packer(mem_loader(schedule, BTreeMap::new())).is_err());
    }

    #[test]
    fn completing_forward_label_preserves_other_targets() {
        let mut compiler = Compiler::new();
        compiler.insert_schedule("schedule", Schedule::new());

        assert_eq!(compiler.alloc_forward("schedule", "First"), 0);
        assert_eq!(compiler.alloc_forward("schedule", "Second"), 1);
        compiler
            .define_label("schedule", "Second", 1, TypeExpr::Label)
            .unwrap();
        compiler
            .define_label("schedule", "First", 0, TypeExpr::Label)
            .unwrap();

        assert!(compiler.label_targets[0].is_some());
        assert!(compiler.label_targets[1].is_some());
    }

    #[test]
    fn labels_share_one_sequential_index_range() {
        let mut compiler = Compiler::new();
        compiler.insert_schedule("Lib", Schedule::new());
        compiler.insert_schedule("Entry", Schedule::new());

        compiler
            .define_label("Lib", "Ms", 10, TypeExpr::U14)
            .unwrap();
        let first = *compiler.labels.get("Lib.Ms").unwrap();
        assert_eq!(first, 0);
        assert!(compiler.label_targets[first as usize].is_some());

        compiler
            .define_label("Entry", "I", 0, TypeExpr::Label)
            .unwrap();
        assert_eq!(*compiler.labels.get("Entry.I").unwrap(), 1);
        assert!(
            compiler.label_targets[first as usize].is_some(),
            "defining another label must preserve prior targets"
        );
    }

    fn schedule_with_body(body: SourceScheduleBody) -> SourceSchedule {
        SourceSchedule {
            header: SourceScheduleHeader {
                name: "Test".into(),
                blurb: String::new(),
                author: None,
                schedules: None,
                extra: Default::default(),
            },
            body,
        }
    }

    fn mem_loader(
        schedule: SourceSchedule,
        sources: BTreeMap<&'static str, &'static str>,
    ) -> TestPacker {
        let schedules = sources
            .into_iter()
            .map(|(name, source)| (name.to_string(), source.to_string()))
            .collect();
        TestPacker {
            entry: schedule,
            schedules,
        }
    }

    fn compile_entry(schedule: SourceSchedule) -> Package {
        compile_packer(mem_loader(schedule, BTreeMap::new())).unwrap()
    }

    #[test]
    fn schedules_halt_at_authored_hour() {
        use nineto5_lang::Bytecode;
        let schedule = schedule_with_body(
            "Mon 13 Apr 1970:\n  10:00 halt"
                .parse::<SourceScheduleBody>()
                .unwrap(),
        );
        let calendar = compile_entry(schedule);
        let day = calendar.schedule().start_day();
        assert!(matches!(
            test_slot(&calendar, day, 1),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn labeled_byte_value_is_written() {
        let schedule = schedule_with_body(
            "Mon 13 Apr 1970 u7 Flag = 1"
                .parse::<SourceScheduleBody>()
                .unwrap(),
        );
        let calendar = compile_entry(schedule);
        let day = i32::from(calendar.label_named("Test.Flag").unwrap().day);
        assert_eq!(low_ram_byte(&calendar, day as u14 + 1), 1);
        assert_eq!(
            calendar
                .label_placements()
                .into_iter()
                .find(|(_, name, _)| name == "Flag")
                .map(|(_, _, day)| day),
            Some(day)
        );
        let target = calendar.label_named("Test.Flag").unwrap();
        assert_eq!(
            calendar.types().get(usize::from(target.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::U7)
        );
    }

    #[test]
    fn header_value_with_day_content_is_rejected() {
        let error = "name: Test\n---\nMon 13 Apr 1970 u7 Flag = 5\n  09:00 halt"
            .parse::<SourceSchedule>()
            .unwrap_err();
        assert!(error.to_string().contains("cannot have day content"));
    }

    #[test]
    fn dated_values_live_in_the_writable_value_region() {
        let schedule =
            "name: Test\n---\nMon 13 Apr 1970 u14 Wide = 0x0102\nTue 14 Apr 1970:\n  09:00 halt\n"
                .parse()
                .unwrap();
        let calendar = compile_entry(schedule);
        let day = calendar.label_named("Test.Wide").unwrap().day;
        assert!(usize::from(day) < calendar.ram.len());
        assert_eq!(low_ram_byte(&calendar, day + 1), 2);
        assert_eq!(low_ram_byte(&calendar, day + 2), 2);
        assert!(!matches!(
            test_slot(&calendar, day + 1, 0),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn labeled_header_keeps_kind_and_derived_span() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970 u14 Seed = 0\nNext:\n  09:00 halt\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let calendar = compile_entry(schedule);
        let target = calendar.label_named("Test.Seed").unwrap();
        assert_eq!(
            calendar.types().get(usize::from(target.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::U14)
        );
        assert_eq!(calendar.types()[usize::from(target.kind)].type_span(), 3);
    }

    #[test]
    fn array_label_keeps_element_typed_kind_and_span() {
        let schedule =
            "name: Test\n---\nMon 13 Apr 1970 u7[10] Screen = [0; 10]\nNext:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_entry(schedule);
        let target = calendar.label_named("Test.Screen").unwrap();
        assert_eq!(
            calendar.types().get(usize::from(target.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::Array(
                calendar
                    .get_type_index(&CalendarTypeDescriptor::U7)
                    .unwrap(),
                10
            ))
        );
        assert_eq!(
            calendar.types()[usize::from(target.kind)],
            nineto5_lang::CalendarTypeDescriptor::Array(
                calendar
                    .get_type_index(&CalendarTypeDescriptor::U7)
                    .unwrap(),
                10
            )
        );
        assert_eq!(calendar.types()[usize::from(target.kind)].type_span(), 11);

        let schedule =
            "name: Test\n---\nMon 13 Apr 1970 u14[3] Words = [0; 3]\nNext:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_entry(schedule);
        let target = calendar.label_named("Test.Words").unwrap();
        assert_eq!(
            calendar.types().get(usize::from(target.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::Array(
                calendar
                    .get_type_index(&CalendarTypeDescriptor::U14)
                    .unwrap(),
                6
            ))
        );
        assert_eq!(
            calendar.types()[usize::from(target.kind)],
            nineto5_lang::CalendarTypeDescriptor::Array(
                calendar
                    .get_type_index(&CalendarTypeDescriptor::U14)
                    .unwrap(),
                6
            )
        );
        assert_eq!(calendar.types()[usize::from(target.kind)].type_span(), 7);
    }

    #[test]
    fn omitted_event_times_are_inferred_from_nine_am() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970:\n  halt\n  11:00 return\n  break\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let calendar = compile_entry(schedule);
        let day = calendar.schedule().start_day();
        assert!(matches!(
            test_slot(&calendar, day, 0),
            Some(Bytecode::Halt(_))
        ));
        assert!(matches!(
            test_slot(&calendar, day, 2),
            Some(Bytecode::Return(_))
        ));
        // After an explicit 11:00, the next omitted time skips lunch to 13:00.
        assert!(matches!(
            test_slot(&calendar, day, 3),
            Some(Bytecode::DispatchSyscall(id)) if id == nineto5_lang::Syscall::Break as u8
        ));
        assert!(test_slot(&calendar, day, 1).is_none());
    }

    #[test]
    fn explicit_time_not_after_previous_event_moves_to_next_day() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970:\n  halt\n  09:00 return\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let calendar = compile_packer(TestPacker {
            entry: schedule,
            schedules: BTreeMap::new(),
        })
        .expect("the repeated time should continue on the next working day");
        let day = calendar.schedule().start_day();
        assert!(matches!(
            test_slot(&calendar, day, 0),
            Some(Bytecode::Halt(_))
        ));
        assert!(matches!(
            test_slot(&calendar, day + 1, 0),
            Some(Bytecode::Return(_))
        ));
    }

    #[test]
    fn weekend_rejects_work_instructions() {
        let schedule = "name: Test\n---\nSat 18 Apr 1970:\n  halt\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let error = compile_packer(TestPacker {
            entry: schedule,
            schedules: BTreeMap::new(),
        })
        .expect_err("halt on Saturday must fail");
        let message = error.to_string();
        assert!(
            message.contains("no work is allowed on weekends"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn weekend_allows_valued_labels() {
        let valued = "name: Test\n---\nSat 18 Apr 1970 u7 Flag = 3\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let calendar = compile_entry(valued);
        let day = i32::from(calendar.label_named("Test.Flag").unwrap().day);
        assert_eq!(low_ram_byte(&calendar, day as u14 + 1), 3);
    }

    #[test]
    fn dated_values_do_not_delay_instruction_layout() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970 u14 Register = 0\nNext:\n  09:00 halt\n"
            .parse()
            .unwrap();
        let calendar = compile_entry(schedule);
        let data = calendar.label_named("Test.Register").unwrap();
        assert_data_label(&calendar, data);
        assert!(usize::from(data.day) < calendar.ram.len());
        assert!(matches!(
            test_slot(&calendar, calendar.schedule().start_day(), 0),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn all_value_labels_share_the_ram_region() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970 u14 Dated = 1\nWed 15 Apr 1970 u14 Relative = 2\nu14 Packed = 3\nStart:\n  halt\n".parse().unwrap();
        let calendar = compile_entry(schedule);
        for name in ["Test.Dated", "Test.Relative"] {
            let label = calendar.label_named(name).unwrap();
            assert_data_label(&calendar, label);
            assert!(usize::from(label.day) < calendar.ram.len());
        }
        let packed = calendar.label_named("Test.Packed").unwrap();
        assert_data_label(&calendar, packed);
        assert!(usize::from(packed.day) < calendar.ram.len());
        assert_eq!(low_ram_byte(&calendar, packed.day + 1), 3);
    }

    #[test]
    fn labeled_character_array_is_nul_terminated() {
        let schedule = schedule_with_body(
            "Mon 13 Apr 1970 char[4] Greeting = \"hi\\n\""
                .parse::<SourceScheduleBody>()
                .unwrap(),
        );
        let calendar = compile_entry(schedule);
        let day = i32::from(calendar.label_named("Test.Greeting").unwrap().day);
        assert_eq!(low_ram_byte(&calendar, day as u14 + 1), b'h');
        assert_eq!(low_ram_byte(&calendar, day as u14 + 2), b'i');
        assert_eq!(low_ram_byte(&calendar, day as u14 + 3), b'\n');
        assert_eq!(low_ram_byte(&calendar, day as u14 + 4), 0);
        assert_eq!(
            calendar
                .label_placements()
                .into_iter()
                .find(|(_, name, _)| name == "Greeting")
                .map(|(_, _, day)| day),
            Some(day)
        );
    }

    #[test]
    fn schedule_preserves_metadata() {
        use nineto5_lang::Bytecode;
        let schedule =
            "name: Print\nauthor: Ada\nblurb: hello\n---\nMon 13 Apr 1970:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_entry(schedule);
        let day = calendar.schedule().start_day();
        assert_eq!(calendar.schedule().header.author.as_deref(), Some("Ada"));
        assert_eq!(calendar.schedule().header.blurb.as_deref(), Some("hello"));
        assert!(matches!(
            test_slot(&calendar, day, 0),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn rejects_absolute_date_instruction_addresses() {
        let source = "name: Dep\n---\nMon 27 Jul 2026:\n  09:00 on 28 Jul 2026\n";
        assert!(source.parse::<SourceSchedule>().is_err());
    }

    #[test]
    fn places_eager_dependency_as_standalone_calendar() {
        use nineto5_lang::Bytecode;
        let mut sources = BTreeMap::new();
        sources.insert(
            "print",
            "name: Print\n---\nMon 13 Apr 1970:\n  09:00 halt\n",
        );
        let schedule = SourceSchedule {
            header: SourceScheduleHeader {
                name: "Main".into(),
                blurb: String::new(),
                author: None,
                schedules: Some(vec!["print".into()]),
                extra: Default::default(),
            },
            body: "Mon 13 Apr 1970:\n  10:00 halt"
                .parse::<SourceScheduleBody>()
                .unwrap(),
        };
        let calendar = compile_packer(mem_loader(schedule, sources)).unwrap();
        assert!(calendar.schedule_named("Print").is_some());
        assert!(matches!(
            test_slot(&calendar, calendar.schedule().start_day(), 1),
            Some(Bytecode::Halt(_))
        ));
        assert!(matches!(
            test_slot(
                &calendar,
                calendar.schedule_named("Print").unwrap().start_day(),
                0,
            ),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn nested_dep_excludes_its_own_dependencies() {
        use nineto5_lang::Bytecode;
        let sources = BTreeMap::from([
            (
                "math",
                "name: Math\nschedules:\n  - trig\n---\nMon 13 Apr 1970:\n  09:00 shelve 5\n",
            ),
            ("trig", "name: Trig\n---\nMon 13 Apr 1970:\n  09:00 halt\n"),
        ]);
        let schedule =
            "name: Top\nschedules:\n  - math\n---\nMon 13 Apr 1970:\n  shelve 5\n  print\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_packer(mem_loader(schedule, sources)).unwrap();

        assert!(calendar.schedule_named("Math").is_some());
        assert!(calendar.schedule_named("Trig").is_some());
        assert!(matches!(
            test_slot(
                &calendar,
                calendar.schedule_named("Trig").unwrap().start_day(),
                0,
            ),
            Some(Bytecode::Halt(_))
        ));
        assert!(matches!(
            test_slot(
                &calendar,
                calendar.schedule_named("Math").unwrap().start_day(),
                0,
            ),
            Some(Bytecode::ShelveImmediate(_))
        ));
        assert!(matches!(
            test_slot(&calendar, calendar.schedule().start_day(), 1),
            Some(Bytecode::DispatchSyscall(id)) if id == nineto5_lang::Syscall::Print as u8
        ));
        // Math must not have baked Trig in — Math has no halt.
        let math = calendar.schedule_named("Math").unwrap();
        assert!((math.start_day()..math.end()).all(|day| {
            (0..nineto5_lang::BITS_PER_DAY as u32).all(|hour| {
                test_slot(&calendar, day, hour)
                    .is_none_or(|slot| !matches!(slot, Bytecode::Halt(_)))
            })
        }));
    }

    #[test]
    fn day_header_can_use_stack_pointer_name() {
        let schedule = "name: Main\n---\nMon 13 Apr 1970 SP:\n  09:00 halt\n"
            .parse::<SourceSchedule>()
            .unwrap();

        let calendar = compile_packer(mem_loader(schedule, BTreeMap::new())).unwrap();
        assert!(calendar.label_named("Main.SP").is_some());
    }

    #[test]
    fn dependencies_cannot_reference_another_schedules_private_label() {
        let sources = BTreeMap::from([(
            "lib",
            "name: Lib\n---\nMon 13 Apr 1970 _Secret:\n  09:00 halt\n",
        )]);
        let schedule =
            "name: Main\nschedules:\n  - lib\n---\nMon 13 Apr 1970:\n  09:00 on Lib._Secret\n"
                .parse::<SourceSchedule>()
                .unwrap();

        let error = match compile_packer(mem_loader(schedule, sources)) {
            Ok(_) => panic!("expected cross-schedule private-label reference to fail"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("private label Lib._Secret"));
    }

    #[test]
    fn schedule_can_reference_its_own_private_label() {
        let schedule =
            "name: Main\n---\nMon 13 Apr 1970 _Local:\n  09:00 on _Local\n  10:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();

        compile_entry(schedule);
    }

    #[test]
    fn distinct_schedules_may_reuse_the_same_private_bare_name() {
        // Two schedules use `_Remainder`; bare refs stay owner-local so each
        // schedule can forward-reference its own data label.
        let sources = BTreeMap::from([
            (
                "first",
                "name: First\n---\nMon 13 Apr 1970 _Remainder:\n  09:00 halt\n",
            ),
            (
                "second",
                "name: Second\n---\n\
Mon 13 Apr 1970 Div:\n\
  09:00 on _Remainder\n\
  10:00 return\n\
\n\
u14 _Remainder = 0\n",
            ),
        ]);
        let schedule =
            "name: Top\nschedules:\n  - first\n  - second\n---\nMon 13 Apr 1970:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();

        let calendar = compile_packer(mem_loader(schedule, sources))
            .expect("same private bare name in two schedules must compile");
        assert!(calendar.label_named("First._Remainder").is_some());
        assert!(calendar.label_named("Second._Remainder").is_some());
        assert_ne!(
            calendar.label_index("First._Remainder"),
            calendar.label_index("Second._Remainder")
        );
    }

    #[test]
    fn unresolved_bare_label_is_forward_registered_in_the_current_schedule() {
        use nineto5_lang::Bytecode;

        let sources = BTreeMap::from([
            ("first", "name: First\n---\nMon 13 Apr 1970 u14 Count = 8\n"),
            (
                "other",
                "name: Other\n---\nMon 13 Apr 1970 Entry:\n  09:00 on Count\nu14 Count = 16\n",
            ),
        ]);
        let schedule =
            "name: Top\nschedules:\n  - first\n  - other\n---\nMon 13 Apr 1970:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_packer(mem_loader(schedule, sources)).unwrap();

        let bytecode = test_slot(
            &calendar,
            calendar
                .schedule_named("Other")
                .expect("schedule")
                .start_day(),
            0,
        )
        .expect("Other's on instruction is laid out");
        assert_eq!(
            bytecode,
            Bytecode::OnLabel(
                calendar
                    .label_index("Other.Count")
                    .unwrap()
                    .try_into()
                    .unwrap()
            )
        );
        assert_ne!(
            calendar.label_index("Other.Count"),
            calendar.label_index("First.Count")
        );
    }
}
