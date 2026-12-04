//! Host syscall dispatch and language builtin syscall defaults.

use super::gpio::{GpioService, NullGpioService};
use super::print::{DefaultPrintService, PrintService};
use super::read::{DefaultReadService, IoReadError, ReadService};
use super::time::{DefaultTimeService, TimeService};
use crate::calendar::CalendarValueType;
use crate::machine::{Machine, MachineError, SyscallFlow, RETURN_STACK_CAPACITY};
use crate::Memory;
use nineto5_core::{mask_for_width, unpack_u32_7, U14, U7};
use num_enum::{IntoPrimitive, TryFromPrimitive};

/// System-call IDs shared by the compiler, language runtime, and host handlers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoPrimitive, TryFromPrimitive)]
#[repr(u16)]
pub enum Syscall {
    Noop,
    Break,
    Print,
    Brief,
    Peek,
    Flush,
    Type,
    IsInstance,
    Span,
    Length,
    Println,
    FFrom,
    FToU,
    FToI,
    FCmp,
    FAdd,
    FSub,
    FMul,
    FDiv,
    FLerp,
    FSqrt,
    FFloor,
    FCeil,
    FMod,
    Trace,
    IsNumeric,
    IsString,
    IsBool,
    IsType,
    IsFloat,
    IsSigned,
    IsUnsigned,
    IsInt,
    IsPointer,
    IsRecord,
    IsArray,
    IsChar,
    IsLabel,
    GpioGet,
    GpioSet,
    Sleep,
    Time,
    Millis,
    DataType,
}

/// Concrete primitive types a syscall handler expects to consume or produce.
/// Repeated entries represent repeated stack values, though the compiler only
/// needs their unique types when building the calendar table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyscallInput {
    /// Accept any runtime type. Its concrete type comes from the source value.
    Any,
    /// Accept one of these concrete primitive types.
    OneOf(&'static [CalendarValueType]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyscallSignature {
    /// Accepted types for each input stack value, ordered from the top of the
    /// stack downward. `OneOf` entries list alternatives.
    pub inputs: &'static [SyscallInput],
    /// Types shelved by the handler, in push order.
    pub outputs: &'static [CalendarValueType],
}

const EMPTY_TYPES: &[CalendarValueType] = &[];
const TYPE_INPUT: &[CalendarValueType] = &[CalendarValueType::Type];
const BOOL_OUTPUT: &[CalendarValueType] = &[CalendarValueType::Bool];
const TYPE_OUTPUT: &[CalendarValueType] = &[CalendarValueType::Type];
const TIME_OUTPUT: &[CalendarValueType] = &[
    CalendarValueType::U7,
    CalendarValueType::U7,
    CalendarValueType::U7,
];
const U14_OUTPUT: &[CalendarValueType] = &[CalendarValueType::U14];
const MILLIS_OUTPUT: &[CalendarValueType] = &[CalendarValueType::U14, CalendarValueType::U14];
const I14_OUTPUT: &[CalendarValueType] = &[CalendarValueType::I14];
const F14_OUTPUT: &[CalendarValueType] = &[CalendarValueType::F14];
const CHAR_OUTPUT: &[CalendarValueType] = &[CalendarValueType::Char];
const U14_INPUT: &[CalendarValueType] = &[CalendarValueType::U14];
const U7_INPUT: &[CalendarValueType] = &[CalendarValueType::U7];
const FLOAT_INPUT: &[CalendarValueType] = &[CalendarValueType::F14];
const NUMERIC_INPUT: &[CalendarValueType] = &[
    CalendarValueType::U7,
    CalendarValueType::I7,
    CalendarValueType::U14,
    CalendarValueType::I14,
    CalendarValueType::F14,
];
const NO_INPUTS: &[SyscallInput] = &[];
const ANY_INPUTS: &[SyscallInput] = &[SyscallInput::Any];
const TYPE_INPUTS: &[SyscallInput] = &[SyscallInput::OneOf(TYPE_INPUT)];
const TYPE_PAIR_INPUTS: &[SyscallInput] = &[
    SyscallInput::OneOf(TYPE_INPUT),
    SyscallInput::OneOf(TYPE_INPUT),
];
const U14_INPUTS: &[SyscallInput] = &[SyscallInput::OneOf(U14_INPUT)];
const U7_INPUTS: &[SyscallInput] = &[SyscallInput::OneOf(U7_INPUT)];
const BOOL_U7_INPUTS: &[SyscallInput] = &[
    SyscallInput::OneOf(&[CalendarValueType::Bool]),
    SyscallInput::OneOf(U7_INPUT),
];
const NUMERIC_INPUTS: &[SyscallInput] = &[SyscallInput::OneOf(NUMERIC_INPUT)];
const NUMERIC_PAIR_INPUTS: &[SyscallInput] = &[
    SyscallInput::OneOf(NUMERIC_INPUT),
    SyscallInput::OneOf(NUMERIC_INPUT),
];
const FLOAT_INPUTS: &[SyscallInput] = &[SyscallInput::OneOf(FLOAT_INPUT)];
const FLOAT_TRIPLE_INPUTS: &[SyscallInput] = &[
    SyscallInput::OneOf(FLOAT_INPUT),
    SyscallInput::OneOf(FLOAT_INPUT),
    SyscallInput::OneOf(FLOAT_INPUT),
];

impl Syscall {
    pub fn id(self) -> U14 {
        self.into()
    }

    /// Builtin syscall stack types, including generic inputs such as `print`.
    pub const fn signature(self) -> SyscallSignature {
        let (inputs, outputs) = match self {
            Self::Brief | Self::Peek => (NO_INPUTS, CHAR_OUTPUT),
            Self::Time => (NO_INPUTS, TIME_OUTPUT),
            Self::Millis => (NO_INPUTS, MILLIS_OUTPUT),
            Self::Type => (ANY_INPUTS, TYPE_OUTPUT),
            Self::DataType => (NO_INPUTS, TYPE_OUTPUT),
            Self::Span | Self::Length => (TYPE_INPUTS, U14_OUTPUT),
            Self::IsNumeric
            | Self::IsString
            | Self::IsBool
            | Self::IsType
            | Self::IsFloat
            | Self::IsSigned
            | Self::IsUnsigned
            | Self::IsInt
            | Self::IsPointer
            | Self::IsRecord
            | Self::IsArray
            | Self::IsChar
            | Self::IsLabel => (TYPE_INPUTS, BOOL_OUTPUT),
            Self::IsInstance => (TYPE_PAIR_INPUTS, BOOL_OUTPUT),
            Self::Sleep => (U14_INPUTS, EMPTY_TYPES),
            Self::FToU => (FLOAT_INPUTS, U14_OUTPUT),
            Self::FToI => (FLOAT_INPUTS, I14_OUTPUT),
            Self::FCmp => (NUMERIC_PAIR_INPUTS, I14_OUTPUT),
            Self::FFrom | Self::FSqrt | Self::FFloor | Self::FCeil => (NUMERIC_INPUTS, F14_OUTPUT),
            Self::FAdd | Self::FSub | Self::FMul | Self::FDiv | Self::FMod => {
                (NUMERIC_PAIR_INPUTS, F14_OUTPUT)
            }
            Self::FLerp => (FLOAT_TRIPLE_INPUTS, F14_OUTPUT),
            Self::GpioGet => (U7_INPUTS, BOOL_OUTPUT),
            Self::GpioSet => (BOOL_U7_INPUTS, EMPTY_TYPES),
            Self::Print | Self::Println => (ANY_INPUTS, EMPTY_TYPES),
            Self::Noop | Self::Break | Self::Trace | Self::Flush => (NO_INPUTS, EMPTY_TYPES),
        };
        SyscallSignature { inputs, outputs }
    }
}

/// Language builtin dispatcher. Returns `None` for IDs not defined here so a
/// host dispatcher can try its own syscalls and then fall back to this handler.
#[derive(derive_builder::Builder)]
#[builder(pattern = "owned", no_std)]
pub struct SyscallHandler<
    P: PrintService = DefaultPrintService,
    R: ReadService = DefaultReadService,
    G: GpioService = NullGpioService,
    T: TimeService = DefaultTimeService,
> {
    print_service: P,
    read_service: R,
    gpio_service: G,
    time_service: T,
}

impl<P: PrintService, R: ReadService, G: GpioService, T: TimeService> SyscallHandler<P, R, G, T> {
    pub fn print_service(&self) -> &P {
        &self.print_service
    }

    pub fn dispatch<M: Memory>(
        &self,
        id: U14,
        machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        match Syscall::try_from(id) {
            Ok(Syscall::Noop) => Ok(Some(SyscallFlow::Advance)),
            Ok(Syscall::Break) => {
                machine.set_status(crate::machine::MachineStatus::Paused);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(syscall @ (Syscall::Print | Syscall::Println)) => {
                print_stack_value(self, machine, syscall == Syscall::Println)
            }
            Ok(Syscall::Trace) => {
                let mut trace = [0; RETURN_STACK_CAPACITY + 1];
                let mut len = 0;
                let stack_len = machine.return_stack_len.min(RETURN_STACK_CAPACITY);
                for frame in machine.return_stack[..stack_len].iter().rev() {
                    trace[len] = frame.call_site;
                    len += 1;
                }
                trace[len] = machine.instruction_pointer;
                len += 1;
                self.print_service.print_trace(&trace[..len]);
                self.print_service.flush();
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Brief) => match { self.read_service.read() } {
                Ok(character) if character as u32 <= U7::MAX as u32 => {
                    machine.push_scalar_value(character as u32, CalendarValueType::Char)?;
                    Ok(Some(SyscallFlow::Advance))
                }
                Ok(_) => Err(MachineError::Runtime),
                Err(IoReadError::NoInput) => Ok(Some(SyscallFlow::WaitForInput)),
                Err(IoReadError::Eof) => Err(MachineError::Runtime),
            },
            Ok(Syscall::Peek) => match { self.read_service.read() } {
                Ok(character) if character as u32 <= U7::MAX as u32 => {
                    self.read_service.unread(character);
                    machine.push_scalar_value(character as u32, CalendarValueType::Char)?;
                    Ok(Some(SyscallFlow::Advance))
                }
                Ok(character) => {
                    self.read_service.unread(character);
                    Err(MachineError::Runtime)
                }
                Err(IoReadError::NoInput) => Ok(Some(SyscallFlow::WaitForInput)),
                Err(IoReadError::Eof) => Err(MachineError::Runtime),
            },
            Ok(Syscall::Flush) => {
                self.print_service.flush();
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Sleep) => {
                let millis = machine.pop_integer_width(14)? as U14;
                self.time_service.sleep_ms(millis);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Time) => {
                let seconds = self
                    .time_service
                    .utc_seconds_since_midnight()
                    .ok_or(MachineError::Runtime)?
                    % 86_400;
                for value in [seconds / 3600, (seconds / 60) % 60, seconds % 60] {
                    machine
                        .push_scalar_value((value / 10) * 16 + value % 10, CalendarValueType::U7)?;
                }
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Millis) => {
                let millis = self
                    .time_service
                    .monotonic_millis()
                    .ok_or(MachineError::Runtime)?;
                machine
                    .push_scalar_value(((millis >> 14) & 0x3fff) as u32, CalendarValueType::U14)?;
                machine.push_scalar_value((millis & 0x3fff) as u32, CalendarValueType::U14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Type) => {
                let type_index = machine.stack_value_type_index()?;
                machine.push_scalar_value(u32::from(type_index), CalendarValueType::Type)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::DataType) => {
                machine.push_scalar_value(
                    u32::from(machine.data_pointer_type_index()),
                    CalendarValueType::Type,
                )?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Span) | Ok(Syscall::Length) => {
                let syscall = Syscall::try_from(id).expect("matched syscall id");
                let type_index = stack_type_argument(machine, syscall)?;
                let value = if syscall == Syscall::Span {
                    u32::from(machine.syscall_type_span(type_index)?)
                } else {
                    let kind = machine
                        .get_type(type_index)
                        .map_err(|_| MachineError::Runtime)?;
                    if let Some(element) = kind.array_element() {
                        let total = machine.syscall_type_span(type_index)?;
                        let stride = machine.syscall_type_span(U14::from(element))?.max(1);
                        u32::from(total / stride)
                    } else {
                        1
                    }
                };
                machine.push_scalar_value(value, CalendarValueType::U14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::IsNumeric) => type_predicate(machine, Syscall::IsNumeric, |_, kind| {
                Ok(matches!(
                    kind,
                    CalendarValueType::I7
                        | CalendarValueType::U7
                        | CalendarValueType::I14
                        | CalendarValueType::U14
                        | CalendarValueType::F14
                ))
            }),
            Ok(Syscall::IsString) => type_predicate(machine, Syscall::IsString, |machine, kind| {
                Ok(kind
                    .array_element()
                    .and_then(|element| machine.get_type(U14::from(element)).ok())
                    == Some(CalendarValueType::Char))
            }),
            Ok(Syscall::IsBool) => type_predicate(machine, Syscall::IsBool, |_, kind| {
                Ok(kind == CalendarValueType::Bool)
            }),
            Ok(Syscall::IsType) => type_predicate(machine, Syscall::IsType, |_, kind| {
                Ok(kind == CalendarValueType::Type)
            }),
            Ok(Syscall::IsFloat) => type_predicate(machine, Syscall::IsFloat, |_, kind| {
                Ok(kind == CalendarValueType::F14)
            }),
            Ok(Syscall::IsSigned) => type_predicate(machine, Syscall::IsSigned, |_, kind| {
                Ok(matches!(
                    kind,
                    CalendarValueType::I7 | CalendarValueType::I14
                ))
            }),
            Ok(Syscall::IsUnsigned) => type_predicate(machine, Syscall::IsUnsigned, |_, kind| {
                Ok(matches!(
                    kind,
                    CalendarValueType::U7 | CalendarValueType::U14
                ))
            }),
            Ok(Syscall::IsInt) => type_predicate(machine, Syscall::IsInt, |_, kind| {
                Ok(matches!(
                    kind,
                    CalendarValueType::I7
                        | CalendarValueType::U7
                        | CalendarValueType::I14
                        | CalendarValueType::U14
                ))
            }),
            Ok(Syscall::IsPointer) => {
                type_predicate(machine, Syscall::IsPointer, |_, kind| Ok(kind.is_pointer()))
            }
            Ok(Syscall::IsRecord) => {
                type_predicate(machine, Syscall::IsRecord, |_, kind| Ok(kind.is_record()))
            }
            Ok(Syscall::IsArray) => {
                type_predicate(machine, Syscall::IsArray, |_, kind| Ok(kind.is_array()))
            }
            Ok(Syscall::IsChar) => type_predicate(machine, Syscall::IsChar, |_, kind| {
                Ok(kind == CalendarValueType::Char)
            }),
            Ok(Syscall::IsLabel) => type_predicate(machine, Syscall::IsLabel, |_, kind| {
                Ok(kind == CalendarValueType::Label)
            }),
            Ok(Syscall::IsInstance) => {
                let requested_type_index = machine.stack_value_type_index()?;
                let (requested_kind, requested_index) = machine.pop_scalar_calendar_type()?;
                if requested_kind != CalendarValueType::Type {
                    return Err(type_mismatch(
                        machine,
                        Syscall::IsInstance,
                        requested_type_index,
                    ));
                }
                let value_type_index = machine.stack_value_type_index()?;
                let value_kind = machine
                    .get_type(value_type_index)
                    .map_err(|_| MachineError::Runtime)?;
                if value_kind != CalendarValueType::Type {
                    return Err(type_mismatch(
                        machine,
                        Syscall::IsInstance,
                        value_type_index,
                    ));
                }
                let mut value_payload = [0; 2];
                let (_, value_payload_len) = machine.stack_value_into(&mut value_payload)?;
                let actual_index = unpack_u32_7(&value_payload[..value_payload_len]) as U14;
                machine.push_scalar_value(
                    u32::from(machine.same_type(actual_index, requested_index as U14)),
                    CalendarValueType::Bool,
                )?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FFrom) => {
                let value = pop_number(machine)?;
                push_f14(machine, value)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FToU) => {
                let value = pop_f14(machine)? as u32 & 0x3fff;
                machine.push_scalar_value(value, CalendarValueType::U14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FToI) => {
                let value = (pop_f14(machine)? as i32 as u32) & 0x3fff;
                machine.push_scalar_value(value, CalendarValueType::I14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FCmp) => {
                let b = pop_number(machine)?;
                let a = pop_number(machine)?;
                let comparison = if a.is_nan() || b.is_nan() {
                    0
                } else if a < b {
                    -1i32
                } else if a > b {
                    1
                } else {
                    0
                };
                machine.push_scalar_value((comparison as u32) & 0x3fff, CalendarValueType::I14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FAdd) => {
                let b = pop_number(machine)?;
                let a = pop_number(machine)?;
                push_f14(machine, a + b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FSub) => {
                let b = pop_number(machine)?;
                let a = pop_number(machine)?;
                push_f14(machine, a - b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FMul) => {
                let b = pop_number(machine)?;
                let a = pop_number(machine)?;
                push_f14(machine, a * b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FDiv) => {
                let b = pop_number(machine)?;
                let a = pop_number(machine)?;
                push_f14(machine, a / b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FLerp) => {
                let t = pop_f14(machine)?;
                let b = pop_f14(machine)?;
                let a = pop_f14(machine)?;
                push_f14(machine, a + (b - a) * t)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FSqrt) => {
                let value = pop_number(machine)?;
                push_f14(machine, sqrt(value))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FFloor) => {
                let value = pop_number(machine)?;
                push_f14(machine, floor(value))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FCeil) => {
                let value = pop_number(machine)?;
                push_f14(machine, ceil(value))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FMod) => {
                let b = pop_number(machine)?;
                let a = pop_number(machine)?;
                push_f14(machine, a % b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::GpioGet) => {
                let (kind, pin) = machine.pop_scalar_calendar_type()?;
                if kind != CalendarValueType::U7 {
                    return Err(MachineError::Runtime);
                }
                machine.push_scalar_value(
                    u32::from(self.gpio_service.get(pin as U7)),
                    CalendarValueType::Bool,
                )?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::GpioSet) => {
                let (value_kind, value) = machine.pop_scalar_calendar_type()?;
                if value_kind != CalendarValueType::Bool {
                    return Err(MachineError::Runtime);
                }
                let (pin_kind, pin) = machine.pop_scalar_calendar_type()?;
                if pin_kind != CalendarValueType::U7 {
                    return Err(MachineError::Runtime);
                }
                self.gpio_service.set(pin as U7, value != 0);
                Ok(Some(SyscallFlow::Advance))
            }
            _ => Ok(None),
        }
    }
}

fn stack_type_argument<M: Memory>(
    machine: &mut Machine<M>,
    syscall: Syscall,
) -> Result<U14, MachineError> {
    let value_type = machine.stack_value_type_index()?;
    let kind = machine
        .get_type(value_type)
        .map_err(|_| MachineError::Runtime)?;
    if kind != CalendarValueType::Type {
        return Err(type_mismatch(machine, syscall, value_type));
    }
    let mut payload = [0; 2];
    let (_, payload_len) = machine.stack_value_into(&mut payload)?;
    Ok(unpack_u32_7(&payload[..payload_len]) as U14)
}

fn type_mismatch<M: Memory>(
    machine: &mut Machine<M>,
    syscall: Syscall,
    actual_type_index: U14,
) -> MachineError {
    let expected_type_index =
        CalendarValueType::index_of_type_with(CalendarValueType::Type, &mut |index| {
            machine.get_type(index).ok()
        })
        .unwrap_or(nineto5_core::U7_MAX.into());
    MachineError::ExpectedTypeOnStack {
        syscall_id: syscall.id(),
        expected_type_index,
        actual_type_index,
    }
}

fn print_stack_value<M: Memory, P: PrintService, R: ReadService, G: GpioService, T: TimeService>(
    handler: &SyscallHandler<P, R, G, T>,
    machine: &mut Machine<M>,
    newline: bool,
) -> Result<Option<SyscallFlow>, MachineError> {
    let type_index = machine.stack_value_type_index()?;
    handler.print_service.print_value(
        machine.stack_value_address(),
        type_index,
        machine.syscall_memory(),
        newline,
    )?;
    machine.discard_stack_record()?;
    handler.print_service.flush();
    Ok(Some(SyscallFlow::Advance))
}

fn type_predicate<M: Memory>(
    machine: &mut Machine<M>,
    syscall: Syscall,
    predicate: impl FnOnce(&mut Machine<M>, CalendarValueType) -> Result<bool, MachineError>,
) -> Result<Option<SyscallFlow>, MachineError> {
    let type_index = stack_type_argument(machine, syscall)?;
    let kind = machine
        .get_type(type_index)
        .map_err(|_| MachineError::Runtime)?;
    let result = predicate(machine, kind)?;
    machine.push_scalar_value(u32::from(result), CalendarValueType::Bool)?;
    Ok(Some(SyscallFlow::Advance))
}

pub(crate) fn f14_to_f64(bits: u32) -> f64 {
    let half = ((bits & 0x3fff) << 2) as u16;
    let sign = u32::from(half & 0x8000) << 16;
    let exponent = (half >> 10) & 0x1f;
    let fraction = u32::from(half & 0x03ff);
    let result = match exponent {
        0 if fraction == 0 => sign,
        0 => {
            let leading = 31 - fraction.leading_zeros();
            let unbiased = leading as i32 - 24;
            let normalized = (fraction - (1 << leading)) << (23 - leading);
            sign | (((unbiased + 127) as u32) << 23) | normalized
        }
        0x1f => sign | (0xff << 23) | (fraction << 13),
        _ => {
            let exponent = u32::from(exponent) + (127 - 15);
            sign | (exponent << 23) | (fraction << 13)
        }
    };
    f64::from(f32::from_bits(result))
}

fn f64_to_f14(value: f64) -> u32 {
    let bits = value.to_bits();
    let sign = ((bits >> 48) & 0x8000) as u16;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    let half = if exponent == 0x7ff {
        let payload = if fraction == 0 {
            0
        } else {
            ((fraction >> 42) as u16).max(1)
        };
        sign | 0x7c00 | payload
    } else if exponent == 0 {
        sign
    } else {
        let unbiased = exponent - 1023;
        let significand = (1u64 << 52) | fraction;
        if unbiased > 15 {
            sign | 0x7c00
        } else if unbiased >= -14 {
            let truncated = significand >> 42;
            sign | (((unbiased + 15) as u16) << 10) | ((truncated as u16) & 0x03ff)
        } else if unbiased < -24 {
            sign
        } else {
            sign | (significand >> (28 - unbiased)) as u16
        }
    };
    u32::from(half >> 2)
}

fn signed_value(value: u32, width: u8) -> i32 {
    let shift = 32 - u32::from(width);
    ((value << shift) as i32) >> shift
}

fn pop_number<M: Memory>(machine: &mut Machine<M>) -> Result<f64, MachineError> {
    let (kind, value) = machine.pop_scalar_calendar_type()?;
    let number = match kind {
        CalendarValueType::F14 => f14_to_f64(value),
        CalendarValueType::U7 | CalendarValueType::U14 => {
            let width = kind.width_bits().expect("integer scalar type");
            f64::from(value & mask_for_width(width))
        }
        CalendarValueType::I7 | CalendarValueType::I14 => f64::from(signed_value(
            value,
            kind.width_bits().expect("integer scalar type"),
        )),
        _ => {
            return Err(MachineError::Runtime);
        }
    };
    Ok(number)
}

fn pop_f14<M: Memory>(machine: &mut Machine<M>) -> Result<f64, MachineError> {
    let (kind, value) = machine.pop_scalar_calendar_type()?;
    if kind != CalendarValueType::F14 {
        return Err(MachineError::Runtime);
    }
    Ok(f14_to_f64(value))
}

fn push_f14<M: Memory>(machine: &mut Machine<M>, value: f64) -> Result<(), MachineError> {
    machine.push_scalar_value(f64_to_f14(value), CalendarValueType::F14)
}

/// Square root using Newton iteration so the runtime remains `no_std`.
fn sqrt(value: f64) -> f64 {
    if value < 0.0 || value.is_nan() || value == 0.0 || value.is_infinite() {
        return if value < 0.0 { f64::NAN } else { value };
    }
    let mut estimate = f64::from_bits((value.to_bits() >> 1) + 0x1ff8_0000_0000_0000);
    for _ in 0..8 {
        estimate = 0.5 * (estimate + value / estimate);
    }
    estimate
}

fn floor(value: f64) -> f64 {
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    let truncated = f64::from(value as i32);
    if truncated > value {
        truncated - 1.0
    } else {
        truncated
    }
}

fn ceil(value: f64) -> f64 {
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    let truncated = f64::from(value as i32);
    if truncated < value {
        truncated + 1.0
    } else {
        truncated
    }
}
