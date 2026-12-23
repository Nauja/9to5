//! Builtin syscall identifiers used by the CLI runtime and host adapters.

use nineto5_core::u14;
use num_enum::{IntoPrimitive, TryFromPrimitive};

/// Builtin syscall IDs. The discriminants are part of the compiled bytecode ABI.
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
    Div,
    GpioRelease,
    I2cSelect,
    I2cRead,
    I2cWrite,
    SpiSelect,
    SpiTransfer,
}

impl Syscall {
    pub fn id(self) -> u14 {
        self.into()
    }
}
