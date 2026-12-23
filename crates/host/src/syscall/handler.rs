//! Shared syscall dispatch and builtin behavior.

use super::bcd::Bcd;
use super::gpio::{GpioService, NullGpioService};
use super::i2c::I2cService;
use super::id::Syscall;
use super::print::{DefaultPrintService, PrintService};
use super::read::{DefaultReadService, IoReadError, ReadService};
use super::service_error::HostServiceError;
use super::spi::SpiService;
use super::time::{DefaultTimeService, TimeService};
use crate::HostReturnFrame;
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::any::Any;
use nineto5_core::{u14, u7};
use nineto5_lang::machine::{MachineStatus, RETURN_STACK_CAPACITY};
use nineto5_lang::types::{CalendarType, CalendarTypeDescriptor, PtrType, Type, TypeType, F14};
use nineto5_lang::{
    CalendarTypeIndex, Machine, MachineError, Memory, ReturnFrame, ReturnStack, Stack, SyscallFlow,
    TypedMemory,
};

/// CLI builtin dispatcher. Returns `None` for IDs not handled here so a host
/// dispatcher can handle extensions before falling back to this handler.
#[derive(derive_builder::Builder)]
#[builder(pattern = "owned", no_std)]
pub struct HostSyscallHandler<
    P: PrintService = DefaultPrintService,
    R: ReadService = DefaultReadService,
    G: GpioService = NullGpioService,
    T: TimeService = DefaultTimeService,
> {
    print_service: P,
    read_service: R,
    gpio_service: G,
    time_service: T,
    #[builder(default)]
    i2c_service: Option<Box<dyn I2cService>>,
    #[builder(default)]
    spi_service: Option<Box<dyn SpiService>>,
}

impl<P: PrintService, R: ReadService, G: GpioService, T: TimeService>
    HostSyscallHandler<P, R, G, T>
{
    pub fn print_service(&self) -> &P {
        &self.print_service
    }

    pub fn dispatch<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        id: u14,
        argument_count: u7,
        machine: &mut Machine<M, F, S, HostServiceError>,
    ) -> Result<Option<SyscallFlow>, MachineError<HostServiceError>> {
        let syscall = Syscall::try_from(id);
        if syscall.is_err() {
            return Ok(None);
        }
        match syscall {
            Ok(Syscall::Noop) => Ok(Some(SyscallFlow::Advance)),
            Ok(Syscall::Break) => {
                machine.status = MachineStatus::Paused;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(syscall @ (Syscall::Print | Syscall::Println)) => {
                for index in 0..usize::from(argument_count) {
                    let calendar_type = machine.peek_type()?.ok_or(
                        MachineError::<HostServiceError>::Stack(
                            nineto5_lang::StackError::Underflow(None),
                        ),
                    )?;
                    let value_address = machine.position();
                    self.print_service
                        .print_value(value_address, machine, calendar_type, false)
                        .map_err(MachineError::<HostServiceError>::from_standard)?;
                    machine.pop_discard()?;
                    if index + 1 < usize::from(argument_count) {
                        self.print_service
                            .print_space()
                            .map_err(MachineError::<HostServiceError>::from_standard)?;
                    }
                }
                if syscall == Syscall::Println {
                    self.print_service
                        .print_newline()
                        .map_err(MachineError::<HostServiceError>::from_standard)?;
                }
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Trace) => {
                let mut trace = [0; RETURN_STACK_CAPACITY + 1];
                let mut len = 0;
                let stack_len = machine.size().min(RETURN_STACK_CAPACITY);
                for frame in machine.frames()[..stack_len].iter().rev() {
                    trace[len] = frame.call_site();
                    len += 1;
                }
                trace[len] = machine.frame.instruction_pointer();
                len += 1;
                self.print_service.print_trace(&trace[..len]);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Brief) => match { self.read_service.read() } {
                Ok(character) if character.is_ascii() => {
                    machine.push_primitive::<nineto5_lang::types::Char>(character as u7)?;
                    Ok(Some(SyscallFlow::Advance))
                }
                Ok(_) => Err(MachineError::<HostServiceError>::Execution(
                    nineto5_lang::ExecutionError::Syscall { id },
                )),
                Err(IoReadError::NoInput) => Ok(Some(SyscallFlow::WaitForInput)),
                Err(IoReadError::Eof) => Err(MachineError::<HostServiceError>::Execution(
                    nineto5_lang::ExecutionError::Syscall { id },
                )),
            },
            Ok(Syscall::Peek) => match { self.read_service.read() } {
                Ok(character) if character.is_ascii() => {
                    self.read_service.unread(character);
                    machine.push_primitive::<nineto5_lang::types::Char>(character as u7)?;
                    Ok(Some(SyscallFlow::Advance))
                }
                Ok(character) => {
                    self.read_service.unread(character);
                    Err(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ))
                }
                Err(IoReadError::NoInput) => Ok(Some(SyscallFlow::WaitForInput)),
                Err(IoReadError::Eof) => Err(MachineError::<HostServiceError>::Execution(
                    nineto5_lang::ExecutionError::Syscall { id },
                )),
            },
            Ok(Syscall::Flush) => {
                self.print_service.flush();
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Sleep) => {
                let millis: u14 = machine.pop_numeric()?.into();
                self.time_service.sleep_ms(millis);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Time) => {
                let seconds = self
                    .time_service
                    .local_seconds_since_midnight()
                    .ok_or(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ))?
                        % 86_400;
                let bcd = |value: u7| ((value / 10) * 16 + value % 10) as u7;
                let bcd = Bcd {
                    second: bcd((seconds % 60) as u7),
                    minute: bcd(((seconds / 60) % 60) as u7),
                    hour: bcd((seconds / 3600) as u7),
                };
                machine.push_value(&bcd)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Millis) => {
                let millis = self.time_service.monotonic_millis().ok_or(MachineError::<
                    HostServiceError,
                >::Execution(
                    nineto5_lang::ExecutionError::Syscall { id },
                ))?;
                machine
                    .push_primitive::<nineto5_lang::types::U14>(((millis >> 14) & 0x3fff) as u14)?;
                machine.push_primitive::<nineto5_lang::types::U14>((millis & 0x3fff) as u14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Type) => {
                let type_index = machine
                    .peek_type()?
                    .ok_or(MachineError::<HostServiceError>::Stack(
                        nineto5_lang::StackError::Underflow(None),
                    ))?
                    .type_index;
                machine.push_value(&Type {
                    value: u14::from(type_index),
                })?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::DataType) => {
                machine.push_value(&Type {
                    value: u14::from(machine.frame.data_pointer_type().type_index),
                })?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Span) | Ok(Syscall::Length) => {
                let syscall = Syscall::try_from(id).expect("matched syscall id");
                let type_index = stack_type_argument(machine)?;
                let kind = machine.get_type(type_index).map_err(|_| {
                    MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    )
                })?;
                let value = if syscall == Syscall::Span {
                    kind.value_span()
                } else {
                    if let Some(element) = kind.array_element() {
                        let total = kind.value_span();
                        let stride = machine
                            .get_type(element)
                            .map_err(|_| {
                                MachineError::<HostServiceError>::Execution(
                                    nineto5_lang::ExecutionError::Syscall { id },
                                )
                            })?
                            .value_span()
                            .max(1);
                        total / stride
                    } else {
                        1
                    }
                };
                machine.push_primitive::<nineto5_lang::types::U14>(value)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::IsNumeric) => {
                type_predicate(machine, Syscall::IsNumeric, |_, kind| Ok(kind.is_numeric()))
            }
            Ok(Syscall::IsString) => type_predicate(machine, Syscall::IsString, |machine, kind| {
                Ok(kind.is_array()
                    && kind
                        .array_element()
                        .and_then(|element| {
                            u7::try_from(element).ok().and_then(|index| {
                                u7::try_from(index)
                                    .ok()
                                    .and_then(|index| machine.get_type(index).ok())
                            })
                        })
                        .is_some_and(|kind| kind.is_char()))
            }),
            Ok(Syscall::IsBool) => {
                type_predicate(machine, Syscall::IsBool, |_, kind| Ok(kind.is_bool()))
            }
            Ok(Syscall::IsType) => {
                type_predicate(machine, Syscall::IsType, |_, kind| Ok(kind.is_type()))
            }
            Ok(Syscall::IsFloat) => {
                type_predicate(machine, Syscall::IsFloat, |_, kind| Ok(kind.is_float()))
            }
            Ok(Syscall::IsSigned) => {
                type_predicate(machine, Syscall::IsSigned, |_, kind| Ok(kind.is_signed()))
            }
            Ok(Syscall::IsUnsigned) => type_predicate(machine, Syscall::IsUnsigned, |_, kind| {
                Ok(kind.is_unsigned())
            }),
            Ok(Syscall::IsInt) => {
                type_predicate(machine, Syscall::IsInt, |_, kind| Ok(kind.is_int()))
            }
            Ok(Syscall::IsPointer) => {
                type_predicate(machine, Syscall::IsPointer, |_, kind| Ok(kind.is_pointer()))
            }
            Ok(Syscall::IsRecord) => {
                type_predicate(machine, Syscall::IsRecord, |_, kind| Ok(kind.is_record()))
            }
            Ok(Syscall::IsArray) => {
                type_predicate(machine, Syscall::IsArray, |_, kind| Ok(kind.is_array()))
            }
            Ok(Syscall::IsChar) => {
                type_predicate(machine, Syscall::IsChar, |_, kind| Ok(kind.is_char()))
            }
            Ok(Syscall::IsLabel) => {
                type_predicate(machine, Syscall::IsLabel, |_, kind| Ok(kind.is_label()))
            }
            Ok(Syscall::IsInstance) => {
                let requested_index = stack_type_argument(machine)?;
                let value_type_index = machine
                    .peek_type()?
                    .ok_or(MachineError::<HostServiceError>::Stack(
                        nineto5_lang::StackError::Underflow(None),
                    ))?
                    .type_index;
                let value_kind = machine.get_type(value_type_index).map_err(|_| {
                    MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    )
                })?;
                if !value_kind.is_type() {
                    return Err(MachineError::<HostServiceError>::Stack(
                        nineto5_lang::StackError::Type(nineto5_lang::TypeError::Mismatch {
                            expected_type: CalendarTypeDescriptor::Type,
                            actual_type: *value_kind,
                        }),
                    ));
                }
                let actual_index = machine
                    .read_value_with_type::<TypeType>(machine.position())?
                    .value;
                let is_same_type = match (
                    u7::try_from(actual_index).ok().and_then(|index| {
                        u7::try_from(index)
                            .ok()
                            .and_then(|index| machine.get_type(index).ok())
                    }),
                    u7::try_from(requested_index).ok().and_then(|index| {
                        u7::try_from(index)
                            .ok()
                            .and_then(|index| machine.get_type(index).ok())
                    }),
                ) {
                    (Some(actual), Some(requested)) => actual.is_same_type(machine, requested),
                    _ => false,
                };
                machine.push_primitive::<nineto5_lang::types::Bool>(is_same_type)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FFrom) => {
                machine.cast_primitive_from::<nineto5_lang::types::NumericType, u14, _>(
                    &nineto5_lang::types::F14Type,
                )?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FToU) => {
                machine.cast_primitive_from::<nineto5_lang::types::F14Type, nineto5_core::f14, _>(
                    &nineto5_lang::types::U14Type,
                )?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FToI) => {
                machine.cast_primitive_from::<nineto5_lang::types::F14Type, nineto5_core::f14, _>(
                    &nineto5_lang::types::I14Type,
                )?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FCmp) => {
                let left = machine.pop_numeric_into::<F14>()?;
                let right = machine.pop_numeric_into::<F14>()?;
                let comparison = match left.partial_cmp(&right) {
                    Some(core::cmp::Ordering::Less) => -1,
                    Some(core::cmp::Ordering::Greater) => 1,
                    _ => 0,
                };
                machine
                    .push_primitive::<nineto5_lang::types::I14>(comparison as nineto5_lang::i14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FAdd) => {
                machine.pop_add_into::<F14>()?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FSub) => {
                let left = machine.pop_numeric_into::<F14>()?;
                let right = machine.pop_numeric_into::<F14>()?;
                machine.push_value(&(left - right))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FMul) => {
                machine.pop_mul_into::<F14>()?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FDiv) => {
                let left = machine.pop_numeric_into::<F14>()?;
                let right = machine.pop_numeric_into::<F14>()?;
                machine.push_value(&(left / right))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FLerp) => {
                let a = machine.pop_value::<nineto5_lang::types::F14Type>()?;
                let b = machine.pop_value::<nineto5_lang::types::F14Type>()?;
                let t = machine.pop_value::<nineto5_lang::types::F14Type>()?;
                machine.push_value(&(a + (b - a) * t))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FSqrt) => {
                let value = machine.pop_numeric_into::<F14>()?.sqrt();
                machine.push_value(&value)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FFloor) => {
                let value = machine.pop_numeric_into::<F14>()?.floor();
                machine.push_value(&value)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FCeil) => {
                let value = machine.pop_numeric_into::<F14>()?.ceil();
                machine.push_value(&value)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::FMod) => {
                let a = machine.pop_numeric_into::<F14>()?;
                let b = machine.pop_numeric_into::<F14>()?;
                machine.push_value(&(a % b))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::Div) => {
                let dividend: u14 = machine.pop_numeric()?.into();
                let divisor: u14 = machine.pop_numeric()?.into();
                let (quotient, remainder) = if divisor == 0 {
                    (0, 0)
                } else {
                    (dividend / divisor, dividend % divisor)
                };
                machine.push_primitive::<nineto5_lang::types::U14>(quotient as u14)?;
                machine.push_primitive::<nineto5_lang::types::U14>(remainder as u14)?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::GpioGet) => {
                let pin = machine.pop_primitive::<nineto5_lang::types::U7>()?;
                machine.push_primitive::<nineto5_lang::types::Bool>(self.gpio_service.get(pin))?;
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::GpioSet) => {
                let value = machine.pop_primitive::<nineto5_lang::types::Bool>()?;
                let pin = machine.pop_primitive::<nineto5_lang::types::U7>()?;
                self.gpio_service.set(pin, value);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::GpioRelease) => {
                let pin = machine.pop_primitive::<nineto5_lang::types::U7>()?;
                self.gpio_service.release(pin);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::I2cSelect) => {
                #[cfg(feature = "embedded")]
                {
                    let device_address = machine.pop_primitive::<nineto5_lang::types::U7>()?;
                    let bus = machine.pop_primitive::<nineto5_lang::types::U14>()?;
                    if !self
                        .i2c_service
                        .as_deref()
                        .ok_or(MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        ))?
                        .has_bus(bus)
                    {
                        return Err(MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        ));
                    }
                    let frame = (&mut machine.frame as &mut dyn Any)
                        .downcast_mut::<HostReturnFrame>()
                        .ok_or(MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        ))?;
                    frame.select_i2c_device(bus, device_address);
                    Ok(Some(SyscallFlow::Advance))
                }
                #[cfg(not(feature = "embedded"))]
                {
                    let _ = machine;
                    let _ = &self.i2c_service;
                    Err(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ))
                }
            }
            Ok(Syscall::I2cRead) => {
                #[cfg(feature = "embedded")]
                {
                    let (bus, device_address) = i2c_selection(&machine.frame)?;
                    let value = self
                        .i2c_service
                        .as_deref()
                        .ok_or(MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        ))?
                        .read_byte(bus, device_address)
                        .map_err(|error| MachineError::<HostServiceError>::Host(error.into()))?;
                    machine.push_primitive::<nineto5_lang::types::U14>(u14::from(value))?;
                    Ok(Some(SyscallFlow::Advance))
                }
                #[cfg(not(feature = "embedded"))]
                {
                    let _ = machine;
                    let _ = &self.i2c_service;
                    Err(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ))
                }
            }
            Ok(Syscall::I2cWrite) => {
                #[cfg(feature = "embedded")]
                {
                    let value = machine.pop_primitive::<nineto5_lang::types::U14>()?;
                    let value = u8::try_from(value).map_err(|_| {
                        MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        )
                    })?;
                    let (bus, device_address) = i2c_selection(&machine.frame)?;
                    self.i2c_service
                        .as_deref()
                        .ok_or(MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        ))?
                        .write_byte(bus, device_address, value)
                        .map_err(|error| MachineError::<HostServiceError>::Host(error.into()))?;
                    Ok(Some(SyscallFlow::Advance))
                }
                #[cfg(not(feature = "embedded"))]
                {
                    let _ = machine;
                    let _ = &self.i2c_service;
                    Err(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ))
                }
            }
            Ok(Syscall::SpiSelect) => {
                let device = machine.pop_primitive::<nineto5_lang::types::U14>()?;
                if !self
                    .spi_service
                    .as_deref()
                    .is_some_and(|service| service.has_device(device))
                {
                    return Err(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ));
                }
                let frame = (&mut machine.frame as &mut dyn Any)
                    .downcast_mut::<HostReturnFrame>()
                    .ok_or(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ))?;
                frame.select_spi_device(device);
                Ok(Some(SyscallFlow::Advance))
            }
            Ok(Syscall::SpiTransfer) => {
                let pointer = machine.peek_value::<PtrType>()?;
                let array_index =
                    pointer
                        .ptr_type
                        .descriptor
                        .pointer_target()
                        .ok_or(MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        ))?;
                let array_type = *machine.get_type(array_index)?;
                let element_index = array_type.array_element().ok_or(MachineError::<
                    HostServiceError,
                >::Execution(
                    nineto5_lang::ExecutionError::Syscall { id },
                ))?;
                let element_type = *machine.get_type(element_index)?;
                if !array_type.is_array() || !element_type.is_u14() {
                    return Err(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ));
                }
                let element_span = usize::from(element_type.value_span());
                let total_span = usize::from(array_type.value_span());
                if element_span == 0 || total_span % element_span != 0 {
                    return Err(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ));
                }
                let count = total_span / element_span;
                let mut bytes = Vec::with_capacity(count);
                for offset in 0..count {
                    let raw_address = usize::from(pointer.address) + offset * element_span;
                    let address = u14::try_from(raw_address).map_err(|_| {
                        MachineError::<HostServiceError>::Memory(
                            nineto5_lang::MemoryError::out_of_range(raw_address),
                        )
                    })?;
                    let value = machine.read_ram_word(address)?;
                    bytes.push(u8::try_from(value).map_err(|_| {
                        MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        )
                    })?);
                }
                let frame = (&machine.frame as &dyn Any)
                    .downcast_ref::<HostReturnFrame>()
                    .ok_or(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ))?;
                let device =
                    frame
                        .spi_device()
                        .ok_or(MachineError::<HostServiceError>::Execution(
                            nineto5_lang::ExecutionError::Syscall { id },
                        ))?;
                self.spi_service
                    .as_deref()
                    .ok_or(MachineError::<HostServiceError>::Execution(
                        nineto5_lang::ExecutionError::Syscall { id },
                    ))?
                    .transfer(device, &mut bytes)
                    .map_err(|error| MachineError::<HostServiceError>::Host(error.into()))?;
                for (offset, value) in bytes.into_iter().enumerate() {
                    let raw_address = usize::from(pointer.address) + offset * element_span;
                    let address = u14::try_from(raw_address).map_err(|_| {
                        MachineError::<HostServiceError>::Memory(
                            nineto5_lang::MemoryError::out_of_range(raw_address),
                        )
                    })?;
                    machine.write_ram_bytes(
                        address,
                        &[u7::from(value & 0x7f), u7::from(value >> 7)],
                    )?;
                }
                machine.pop_discard()?;
                Ok(Some(SyscallFlow::Advance))
            }
            _ => Ok(None),
        }
    }
}

#[cfg(feature = "embedded")]
fn i2c_selection<F: ReturnFrame>(frame: &F) -> Result<(u14, u7), MachineError<HostServiceError>> {
    let frame = (frame as &dyn Any)
        .downcast_ref::<HostReturnFrame>()
        .ok_or(MachineError::<HostServiceError>::Execution(
            nineto5_lang::ExecutionError::InvalidExecutionState,
        ))?;
    Ok((
        frame
            .i2c_bus()
            .ok_or(MachineError::<HostServiceError>::Execution(
                nineto5_lang::ExecutionError::InvalidExecutionState,
            ))?,
        frame
            .i2c_device_address()
            .ok_or(MachineError::<HostServiceError>::Execution(
                nineto5_lang::ExecutionError::InvalidExecutionState,
            ))?,
    ))
}

fn stack_type_argument<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
    machine: &mut Machine<M, F, S, HostServiceError>,
) -> Result<CalendarTypeIndex, MachineError<HostServiceError>> {
    let value_type = machine
        .peek_type()?
        .ok_or(MachineError::<HostServiceError>::Stack(
            nineto5_lang::StackError::Underflow(None),
        ))?
        .type_index;
    match machine.pop_value::<TypeType>() {
        Ok(value) => CalendarTypeIndex::try_from(value.value).map_err(|_| {
            MachineError::<HostServiceError>::Execution(
                nineto5_lang::ExecutionError::InvalidExecutionState,
            )
        }),
        Err(_) => {
            let actual_type = machine
                .get_type(value_type)
                .copied()
                .unwrap_or(CalendarTypeDescriptor::Empty);
            Err(MachineError::<HostServiceError>::Stack(
                nineto5_lang::StackError::Type(nineto5_lang::TypeError::Mismatch {
                    expected_type: CalendarTypeDescriptor::Type,
                    actual_type,
                }),
            ))
        }
    }
}

fn type_predicate<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
    machine: &mut Machine<M, F, S, HostServiceError>,
    _syscall: Syscall,
    predicate: impl FnOnce(
        &mut Machine<M, F, S, HostServiceError>,
        CalendarTypeDescriptor,
    ) -> Result<bool, MachineError<HostServiceError>>,
) -> Result<Option<SyscallFlow>, MachineError<HostServiceError>> {
    let type_index = stack_type_argument(machine)?;
    let kind = *machine.get_type(type_index).map_err(|_| {
        MachineError::<HostServiceError>::Execution(
            nineto5_lang::ExecutionError::InvalidExecutionState,
        )
    })?;
    let result = predicate(machine, kind)?;
    machine.push_primitive::<nineto5_lang::types::Bool>(result)?;
    Ok(Some(SyscallFlow::Advance))
}
