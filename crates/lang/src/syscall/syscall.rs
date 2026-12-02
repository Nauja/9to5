//! Host syscall dispatch and language builtin syscall defaults.

use super::gpio::{GpioService, NullGpioService};
use super::io::{DefaultIoService, IoReadError, IoService};
use crate::calendar::CalendarValueType;
use crate::machine::{MachineError, SyscallContext, SyscallFlow};
use nineto5_core::{mask_for_width, unpack_u32_7, ArenaIndex, U14, U7};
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
    TypeOf,
    IsInstanceOf,
    SpanOf,
    LengthOf,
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
}

impl Syscall {
    pub fn id(self) -> U14 {
        self.into()
    }
}

/// Host implementation for syscall IDs not recognized by the language.
/// Methods take shared references; hosts with mutable state use interior mutability.
pub trait UnknownSyscallHandler {
    fn dispatch_unknown(
        &self,
        id: U14,
        context: &mut dyn SyscallContext,
    ) -> Result<Option<SyscallFlow>, MachineError>;
    fn reset(&self) {}
    /// Wait for the requested number of milliseconds. Embedded hosts can
    /// override this with their platform timer; std builds sleep by default.
    fn sleep_ms(&self, millis: U14) {
        #[cfg(feature = "std")]
        std::thread::sleep(std::time::Duration::from_millis(u64::from(millis)));
        #[cfg(not(feature = "std"))]
        let _ = millis;
    }
    /// UTC seconds since midnight, or None when no wall clock is available.
    fn utc_seconds_since_midnight(&self) -> Option<u32> {
        #[cfg(all(feature = "std", not(target_arch = "wasm32")))]
        {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|duration| (duration.as_secs() % 86_400) as u32)
        }
        #[cfg(any(not(feature = "std"), target_arch = "wasm32"))]
        {
            None
        }
    }
    /// Monotonic milliseconds from an unspecified origin, or None if unavailable.
    fn monotonic_millis(&self) -> Option<u64> {
        #[cfg(all(feature = "std", not(target_arch = "wasm32")))]
        {
            static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            Some(
                ORIGIN
                    .get_or_init(std::time::Instant::now)
                    .elapsed()
                    .as_millis() as u64,
            )
        }
        #[cfg(any(not(feature = "std"), target_arch = "wasm32"))]
        {
            None
        }
    }
    fn return_at_task_root(&self, _context: &mut dyn SyscallContext) -> Result<bool, MachineError> {
        Ok(false)
    }
}

/// Language builtin dispatcher with host fallback for unknown syscall IDs.
pub struct SyscallHandler<
    U: UnknownSyscallHandler,
    I: IoService = DefaultIoService,
    G: GpioService = NullGpioService,
> {
    pub(crate) unknown: U,
    io_service: I,
    gpio_service: G,
}

impl<U: UnknownSyscallHandler, I: IoService, G: GpioService> SyscallHandler<U, I, G> {
    pub fn new(unknown: U, io_service: I, gpio_service: G) -> Self {
        Self {
            unknown,
            io_service,
            gpio_service,
        }
    }

    pub fn reset(&self) {
        self.unknown.reset();
    }

    pub(crate) fn report_machine_error(&self, trace: &[crate::ArenaIndex], error: MachineError) {
        self.io_service.report_machine_error(trace, error);
        self.io_service.flush();
    }

    pub fn return_at_task_root(
        &self,
        context: &mut dyn SyscallContext,
    ) -> Result<bool, MachineError> {
        self.unknown.return_at_task_root(context)
    }

    pub fn dispatch(
        &self,
        id: U14,
        context: &mut dyn SyscallContext,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        match Syscall::try_from(id) {
            Ok(Syscall::Noop) => Ok(Some(SyscallFlow::Advance)),
            Ok(Syscall::Break) => {
                context.set_status(crate::machine::MachineStatus::Paused);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(syscall @ (Syscall::Print | Syscall::Println)) => {
                print_stack_value(self, context, syscall == Syscall::Println)
            }
            Ok(Syscall::Trace) => {
                let trace = context.stack_trace();
                self.io_service.print_trace(&trace);
                self.io_service.flush();
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Brief) => match { self.io_service.read() } {
                Ok(character) if character as u32 <= U7::MAX as u32 => {
                    context.push_scalar_value(character as u32, CalendarValueType::Char)?;
                    Ok(Some(SyscallFlow::Advance))
                }
                Ok(_) => Err(MachineError::Runtime),
                Err(IoReadError::NoInput) => Ok(Some(SyscallFlow::WaitForInput)),
                Err(IoReadError::Eof) => Err(MachineError::Runtime),
            },
            Ok(Syscall::Peek) => match { self.io_service.read() } {
                Ok(character) if character as u32 <= U7::MAX as u32 => {
                    self.io_service.unread(character);
                    context.push_scalar_value(character as u32, CalendarValueType::Char)?;
                    Ok(Some(SyscallFlow::Advance))
                }
                Ok(character) => {
                    self.io_service.unread(character);
                    Err(MachineError::Runtime)
                }
                Err(IoReadError::NoInput) => Ok(Some(SyscallFlow::WaitForInput)),
                Err(IoReadError::Eof) => Err(MachineError::Runtime),
            },
            Ok(Syscall::Flush) => {
                self.io_service.flush();
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Sleep) => {
                let millis = context.pop_integer_width(14)? as U14;
                self.unknown.sleep_ms(millis);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Time) => {
                let seconds = self
                    .unknown
                    .utc_seconds_since_midnight()
                    .ok_or(MachineError::Runtime)?
                    % 86_400;
                for value in [seconds / 3600, (seconds / 60) % 60, seconds % 60] {
                    context
                        .push_scalar_value((value / 10) * 16 + value % 10, CalendarValueType::U7)?;
                }
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Millis) => {
                let millis = self
                    .unknown
                    .monotonic_millis()
                    .ok_or(MachineError::Runtime)?;
                context
                    .push_scalar_value(((millis >> 14) & 0x3fff) as u32, CalendarValueType::U14)?;
                context.push_scalar_value((millis & 0x3fff) as u32, CalendarValueType::U14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::TypeOf) => {
                let (type_index, _) = context.stack_value()?;
                context.push_scalar_value(u32::from(type_index), CalendarValueType::Type)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::SpanOf) | Ok(Syscall::LengthOf) => {
                let syscall = Syscall::try_from(id).expect("matched syscall id");
                let type_index = stack_type_argument(context, syscall)?;
                let value = if syscall == Syscall::SpanOf {
                    u32::from(context.type_span(type_index)?)
                } else {
                    let kind = context
                        .get_type(type_index)
                        .map_err(|_| MachineError::Runtime)?;
                    if let Some(element) = kind.array_element() {
                        let total = context.type_span(type_index)?;
                        let stride = context.type_span(ArenaIndex::from(element))?.max(1);
                        u32::from(total / stride)
                    } else {
                        1
                    }
                };
                context.push_scalar_value(value, CalendarValueType::U14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::IsNumeric) => type_predicate(context, Syscall::IsNumeric, |_, kind| {
                Ok(matches!(
                    kind,
                    CalendarValueType::I7
                        | CalendarValueType::U7
                        | CalendarValueType::I14
                        | CalendarValueType::U14
                        | CalendarValueType::F14
                ))
            }),
            Ok(Syscall::IsString) => type_predicate(context, Syscall::IsString, |context, kind| {
                Ok(kind
                    .array_element()
                    .and_then(|element| context.get_type(ArenaIndex::from(element)).ok())
                    == Some(CalendarValueType::Char))
            }),
            Ok(Syscall::IsBool) => type_predicate(context, Syscall::IsBool, |_, kind| {
                Ok(kind == CalendarValueType::Bool)
            }),
            Ok(Syscall::IsType) => type_predicate(context, Syscall::IsType, |_, kind| {
                Ok(kind == CalendarValueType::Type)
            }),
            Ok(Syscall::IsFloat) => type_predicate(context, Syscall::IsFloat, |_, kind| {
                Ok(kind == CalendarValueType::F14)
            }),
            Ok(Syscall::IsSigned) => type_predicate(context, Syscall::IsSigned, |_, kind| {
                Ok(matches!(
                    kind,
                    CalendarValueType::I7 | CalendarValueType::I14
                ))
            }),
            Ok(Syscall::IsUnsigned) => type_predicate(context, Syscall::IsUnsigned, |_, kind| {
                Ok(matches!(
                    kind,
                    CalendarValueType::U7 | CalendarValueType::U14
                ))
            }),
            Ok(Syscall::IsInt) => type_predicate(context, Syscall::IsInt, |_, kind| {
                Ok(matches!(
                    kind,
                    CalendarValueType::I7
                        | CalendarValueType::U7
                        | CalendarValueType::I14
                        | CalendarValueType::U14
                ))
            }),
            Ok(Syscall::IsPointer) => {
                type_predicate(context, Syscall::IsPointer, |_, kind| Ok(kind.is_pointer()))
            }
            Ok(Syscall::IsRecord) => {
                type_predicate(context, Syscall::IsRecord, |_, kind| Ok(kind.is_record()))
            }
            Ok(Syscall::IsArray) => {
                type_predicate(context, Syscall::IsArray, |_, kind| Ok(kind.is_array()))
            }
            Ok(Syscall::IsChar) => type_predicate(context, Syscall::IsChar, |_, kind| {
                Ok(kind == CalendarValueType::Char)
            }),
            Ok(Syscall::IsLabel) => type_predicate(context, Syscall::IsLabel, |_, kind| {
                Ok(kind == CalendarValueType::Label)
            }),
            Ok(Syscall::IsInstanceOf) => {
                let (requested_type_index, _) = context.stack_value()?;
                let (requested_kind, requested_index) = context.pop_scalar_calendar_type()?;
                if requested_kind != CalendarValueType::Type {
                    return Err(type_mismatch(
                        context,
                        Syscall::IsInstanceOf,
                        requested_type_index,
                    ));
                }
                let (value_type_index, value_payload) = context.stack_value()?;
                let value_kind = context
                    .get_type(value_type_index)
                    .map_err(|_| MachineError::Runtime)?;
                if value_kind != CalendarValueType::Type {
                    return Err(type_mismatch(
                        context,
                        Syscall::IsInstanceOf,
                        value_type_index,
                    ));
                }
                let actual_index = unpack_u32_7(&value_payload) as ArenaIndex;
                context.push_scalar_value(
                    u32::from(context.same_type(actual_index, requested_index as ArenaIndex)),
                    CalendarValueType::Bool,
                )?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FFrom) => {
                let value = pop_number(context)?;
                push_f14(context, value)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FToU) => {
                let value = pop_f14(context)? as u32 & 0x3fff;
                context.push_scalar_value(value, CalendarValueType::U14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FToI) => {
                let value = (pop_f14(context)? as i32 as u32) & 0x3fff;
                context.push_scalar_value(value, CalendarValueType::I14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FCmp) => {
                let b = pop_number(context)?;
                let a = pop_number(context)?;
                let comparison = if a.is_nan() || b.is_nan() {
                    0
                } else if a < b {
                    -1i32
                } else if a > b {
                    1
                } else {
                    0
                };
                context.push_scalar_value((comparison as u32) & 0x3fff, CalendarValueType::I14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FAdd) => {
                let b = pop_number(context)?;
                let a = pop_number(context)?;
                push_f14(context, a + b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FSub) => {
                let b = pop_number(context)?;
                let a = pop_number(context)?;
                push_f14(context, a - b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FMul) => {
                let b = pop_number(context)?;
                let a = pop_number(context)?;
                push_f14(context, a * b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FDiv) => {
                let b = pop_number(context)?;
                let a = pop_number(context)?;
                push_f14(context, a / b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FLerp) => {
                let t = pop_f14(context)?;
                let b = pop_f14(context)?;
                let a = pop_f14(context)?;
                push_f14(context, a + (b - a) * t)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FSqrt) => {
                let value = pop_number(context)?;
                push_f14(context, sqrt(value))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FFloor) => {
                let value = pop_number(context)?;
                push_f14(context, floor(value))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FCeil) => {
                let value = pop_number(context)?;
                push_f14(context, ceil(value))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FMod) => {
                let b = pop_number(context)?;
                let a = pop_number(context)?;
                push_f14(context, a % b)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::GpioGet) => {
                let (kind, pin) = context.pop_scalar_calendar_type()?;
                if kind != CalendarValueType::U7 {
                    return Err(MachineError::Runtime);
                }
                context.push_scalar_value(
                    u32::from(self.gpio_service.get(pin as U7)),
                    CalendarValueType::Bool,
                )?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::GpioSet) => {
                let (value_kind, value) = context.pop_scalar_calendar_type()?;
                if value_kind != CalendarValueType::Bool {
                    return Err(MachineError::Runtime);
                }
                let (pin_kind, pin) = context.pop_scalar_calendar_type()?;
                if pin_kind != CalendarValueType::U7 {
                    return Err(MachineError::Runtime);
                }
                self.gpio_service.set(pin as U7, value != 0);
                Ok(Some(SyscallFlow::Advance))
            }
            _ => self.unknown.dispatch_unknown(id, context),
        }
    }
}

fn stack_type_argument(
    context: &mut dyn SyscallContext,
    syscall: Syscall,
) -> Result<ArenaIndex, MachineError> {
    let (value_type, payload) = context.stack_value()?;
    let kind = context
        .get_type(value_type)
        .map_err(|_| MachineError::Runtime)?;
    if kind != CalendarValueType::Type {
        return Err(type_mismatch(context, syscall, value_type));
    }
    Ok(unpack_u32_7(&payload) as ArenaIndex)
}

fn type_mismatch(
    context: &mut dyn SyscallContext,
    syscall: Syscall,
    actual_type_index: ArenaIndex,
) -> MachineError {
    let expected_type_index =
        CalendarValueType::index_of_type_with(CalendarValueType::Type, &mut |index| {
            context.get_type(index).ok()
        })
        .unwrap_or(8);
    MachineError::ExpectedTypeOnStack {
        syscall_id: syscall.id(),
        expected_type_index,
        actual_type_index,
    }
}

fn print_stack_value<U: UnknownSyscallHandler, I: IoService, G: GpioService>(
    handler: &SyscallHandler<U, I, G>,
    context: &mut dyn SyscallContext,
    newline: bool,
) -> Result<Option<SyscallFlow>, MachineError> {
    let (type_index, _) = context.stack_value()?;
    handler.io_service.print_value(
        context.stack_value_address(),
        type_index,
        context.memory(),
        newline,
    )?;
    context.pop_value()?;
    handler.io_service.flush();
    Ok(Some(SyscallFlow::Advance))
}

fn type_predicate(
    context: &mut dyn SyscallContext,
    syscall: Syscall,
    predicate: impl FnOnce(&mut dyn SyscallContext, CalendarValueType) -> Result<bool, MachineError>,
) -> Result<Option<SyscallFlow>, MachineError> {
    let type_index = stack_type_argument(context, syscall)?;
    let kind = context
        .get_type(type_index)
        .map_err(|_| MachineError::Runtime)?;
    let result = predicate(context, kind)?;
    context.push_scalar_value(u32::from(result), CalendarValueType::Bool)?;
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

fn pop_number(context: &mut dyn SyscallContext) -> Result<f64, MachineError> {
    let (kind, value) = context.pop_scalar_calendar_type()?;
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

fn pop_f14(context: &mut dyn SyscallContext) -> Result<f64, MachineError> {
    let (kind, value) = context.pop_scalar_calendar_type()?;
    if kind != CalendarValueType::F14 {
        return Err(MachineError::Runtime);
    }
    Ok(f14_to_f64(value))
}

fn push_f14(context: &mut dyn SyscallContext, value: f64) -> Result<(), MachineError> {
    context.push_scalar_value(f64_to_f14(value), CalendarValueType::F14)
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
