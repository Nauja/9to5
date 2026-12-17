//! Compiler configuration supplied by the CLI host.

use crate::syscall::{bcd::BCD_TYPE_NAME, Syscall, BCD_TAG};
use nineto5_lang::CalendarTypeDescriptor;
use nineto5_sck::{
    CompileOptions, Compiler, HostFieldType, SyscallMapping, SyscallStackEffect, SyscallStackInput,
    SyscallStackValueType,
};

/// Compile options configured for this host's built-in syscalls.
pub fn compile_options() -> CompileOptions {
    CompileOptions {
        syscalls: builtin_syscall_mapping(),
        ..CompileOptions::default()
    }
}

/// Primitive descriptors emitted by the CLI host. Indices 0 through 8 are the
/// CLI host's chosen assignment; SCK recognizes primitive tags independently
/// of their assigned indices.
pub fn primitive_calendar_types() -> [CalendarTypeDescriptor; 9] {
    [
        CalendarTypeDescriptor::Label.with_indices(0, 0),
        CalendarTypeDescriptor::Bool.with_indices(1, 1),
        CalendarTypeDescriptor::Char.with_indices(2, 2),
        CalendarTypeDescriptor::U7.with_indices(3, 3),
        CalendarTypeDescriptor::I7.with_indices(4, 4),
        CalendarTypeDescriptor::U14.with_indices(5, 5),
        CalendarTypeDescriptor::I14.with_indices(6, 6),
        CalendarTypeDescriptor::F14.with_indices(7, 7),
        CalendarTypeDescriptor::Type.with_indices(8, 8),
    ]
}

/// Register types and layouts required by the CLI host's built-in syscalls.
/// SCK deliberately starts with no host-specific record declarations.
pub fn configure_compiler(compiler: &mut Compiler) -> anyhow::Result<()> {
    if compiler.builtin_types.is_empty() {
        compiler.builtin_types = primitive_calendar_types().into();
    }
    compiler.register_host_record_type(
        BCD_TYPE_NAME,
        BCD_TAG,
        crate::syscall::bcd::BCD_FIELDS
            .iter()
            .map(|(name, kind)| ((*name).into(), HostFieldType::Value(*kind)))
            .collect(),
    )?;
    Ok(())
}

/// Build the source-name and stack-effect mapping for the syscalls implemented
/// by this host. Embedders can clone and extend the returned mapping before
/// compiling schedules.
pub fn builtin_syscall_mapping() -> SyscallMapping {
    use CalendarTypeDescriptor as T;
    use Syscall as S;

    const NUMERIC: &[T] = &[T::U7, T::I7, T::U14, T::I14, T::F14];
    const INTEGER: &[T] = &[T::U7, T::I7, T::U14, T::I14];

    let mut mapping = SyscallMapping::new();
    let mut add = |name: &str, syscall: Syscall, inputs: Vec<SyscallStackInput>, outputs: &[T]| {
        mapping.insert_effect(
            name.to_owned(),
            syscall.id(),
            SyscallStackEffect {
                inputs,
                outputs: outputs
                    .iter()
                    .copied()
                    .map(SyscallStackValueType::known)
                    .collect(),
                unknown: false,
            },
        );
    };
    let consumes = |types: &[T]| {
        SyscallStackInput::consume_one_of(types.iter().copied().map(Into::into).collect::<Vec<_>>())
    };
    let peeks = |types: &[T]| {
        SyscallStackInput::peek_one_of(types.iter().copied().map(Into::into).collect::<Vec<_>>())
    };
    let any = SyscallStackInput::consume_any();
    let peek_any = SyscallStackInput::peek_any();
    let none = &[][..];

    add("noop", S::Noop, vec![], none);
    add("break", S::Break, vec![], none);
    add("print", S::Print, vec![any.clone()], none);
    add("brief", S::Brief, vec![], &[T::Char]);
    add("peek", S::Peek, vec![], &[T::Char]);
    add("flush", S::Flush, vec![], none);
    add("type", S::Type, vec![peek_any], &[T::Type]);
    add(
        "isinstance",
        S::IsInstance,
        vec![consumes(&[T::Type]), peeks(&[T::Type])],
        &[T::Bool],
    );
    add("span", S::Span, vec![consumes(&[T::Type])], &[T::U14]);
    add("length", S::Length, vec![consumes(&[T::Type])], &[T::U14]);
    add("println", S::Println, vec![any], none);
    add("ffrom", S::FFrom, vec![consumes(NUMERIC)], &[T::F14]);
    add("ftou", S::FToU, vec![consumes(&[T::F14])], &[T::U14]);
    add("ftoi", S::FToI, vec![consumes(&[T::F14])], &[T::I14]);
    add(
        "fcmp",
        S::FCmp,
        vec![consumes(NUMERIC), consumes(NUMERIC)],
        &[T::I14],
    );
    add(
        "fadd",
        S::FAdd,
        vec![consumes(NUMERIC), consumes(NUMERIC)],
        &[T::F14],
    );
    add(
        "fsub",
        S::FSub,
        vec![consumes(NUMERIC), consumes(NUMERIC)],
        &[T::F14],
    );
    add(
        "fmul",
        S::FMul,
        vec![consumes(NUMERIC), consumes(NUMERIC)],
        &[T::F14],
    );
    add(
        "fdiv",
        S::FDiv,
        vec![consumes(NUMERIC), consumes(NUMERIC)],
        &[T::F14],
    );
    add(
        "flerp",
        S::FLerp,
        vec![
            consumes(&[T::F14]),
            consumes(&[T::F14]),
            consumes(&[T::F14]),
        ],
        &[T::F14],
    );
    add("fsqrt", S::FSqrt, vec![consumes(NUMERIC)], &[T::F14]);
    add("ffloor", S::FFloor, vec![consumes(NUMERIC)], &[T::F14]);
    add("fceil", S::FCeil, vec![consumes(NUMERIC)], &[T::F14]);
    add(
        "fmod",
        S::FMod,
        vec![consumes(NUMERIC), consumes(NUMERIC)],
        &[T::F14],
    );
    add("trace", S::Trace, vec![], none);
    for (name, syscall) in [
        ("isnumeric", S::IsNumeric),
        ("isstring", S::IsString),
        ("isbool", S::IsBool),
        ("istype", S::IsType),
        ("isfloat", S::IsFloat),
        ("issigned", S::IsSigned),
        ("isunsigned", S::IsUnsigned),
        ("isint", S::IsInt),
        ("ispointer", S::IsPointer),
        ("isrecord", S::IsRecord),
        ("isarray", S::IsArray),
        ("ischar", S::IsChar),
        ("islabel", S::IsLabel),
    ] {
        add(name, syscall, vec![consumes(&[T::Type])], &[T::Bool]);
    }
    add("gpioget", S::GpioGet, vec![consumes(&[T::U7])], &[T::Bool]);
    add(
        "gpioset",
        S::GpioSet,
        vec![consumes(&[T::Bool]), consumes(&[T::U7])],
        none,
    );
    add(
        "gpiorelease",
        S::GpioRelease,
        vec![consumes(&[T::U7])],
        none,
    );
    add("sleep", S::Sleep, vec![consumes(&[T::U14])], none);
    // The syscall contract uses the BCD host tag, not SCK's local record ID.
    add(
        "time",
        S::Time,
        vec![],
        &[T::HostRecord(BCD_TAG, 3).unwrap()],
    );
    add("millis", S::Millis, vec![], &[T::U14, T::U14]);
    add("datatype", S::DataType, vec![], &[T::Type]);
    add(
        "div",
        S::Div,
        vec![consumes(INTEGER), consumes(INTEGER)],
        &[T::U14, T::U14],
    );

    mapping
}
