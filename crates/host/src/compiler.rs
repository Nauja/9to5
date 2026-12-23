//! Compiler configuration shared by hosts using the builtin syscall ABI.

use crate::syscall::{Syscall, BCD_TAG};
use alloc::{string::String, string::ToString};
use nineto5_lang::CalendarTypeDescriptor;
use nineto5_sck::{
    CompileOptions, Compiler, HostFieldType, SyscallDefinition, SyscallMapping, SyscallStackEffect,
    SyscallStackInput, SyscallStackInputSpec, SyscallStackValueType,
};

/// Failure while registering the standard host's compiler types.
#[derive(Debug, thiserror::Error)]
#[error("could not register builtin host record `{record}`: {message}")]
pub struct CompilerConfigurationError {
    record: &'static str,
    message: String,
}

/// Compile options configured for the standard host's builtin syscalls.
pub fn compile_options() -> CompileOptions {
    CompileOptions {
        syscalls: builtin_syscall_mapping(),
        ..CompileOptions::default()
    }
}

/// Register types and layouts supplied by the standard host runtime.
/// SCK deliberately starts with no host-specific record declarations.
pub fn configure_compiler(compiler: &mut Compiler) -> Result<(), CompilerConfigurationError> {
    if compiler.builtin_types.is_empty() {
        compiler.builtin_types = crate::types::BUILTIN_TYPES.into();
    }
    for record in crate::types::BUILTIN_RECORDS {
        compiler
            .register_record(
                record.name,
                record.tag,
                record
                    .fields
                    .iter()
                    .map(|(name, kind)| ((*name).into(), HostFieldType::Value(*kind)))
                    .collect(),
            )
            .map_err(|error| CompilerConfigurationError {
                record: record.name,
                message: error.to_string(),
            })?;
    }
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
    let mut add =
        |name: &str, syscall: Syscall, inputs: Vec<SyscallStackInputSpec>, outputs: &[T]| {
            let inputs = document_builtin_inputs(name, inputs);
            let effect = SyscallStackEffect::builder()
                .inputs(inputs)
                .outputs(
                    outputs
                        .iter()
                        .copied()
                        .map(SyscallStackValueType::known)
                        .collect(),
                )
                .build()
                .expect("builtin syscall effect is complete");
            let definition = SyscallDefinition::builder()
                .name(name)
                .id(syscall.id())
                .effect(Some(effect))
                .build()
                .expect("builtin syscall definition has a name and ID");
            mapping
                .register(definition)
                .expect("builtin syscall input patterns are valid");
        };
    let consumes = |types: &[T]| {
        SyscallStackInput::consume_one_of(types.iter().copied().map(Into::into).collect::<Vec<_>>())
    };
    let peeks = |types: &[T]| {
        SyscallStackInput::peek_one_of(types.iter().copied().map(Into::into).collect::<Vec<_>>())
    };
    let any_many: SyscallStackInputSpec = SyscallStackInput::one_or_more_any().into();
    let peek_any: SyscallStackInputSpec = SyscallStackInput::peek_any().into();
    let none = &[][..];

    add("noop", S::Noop, vec![], none);
    add("break", S::Break, vec![], none);
    add("print", S::Print, vec![any_many.clone()], none);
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
    add("println", S::Println, vec![any_many], none);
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
    add(
        "i2cselect",
        S::I2cSelect,
        vec![consumes(&[T::U7]), consumes(&[T::U14])],
        none,
    );
    add("i2cread", S::I2cRead, vec![], &[T::U14]);
    add("i2cwrite", S::I2cWrite, vec![consumes(&[T::U14])], none);
    add("spiselect", S::SpiSelect, vec![consumes(&[T::U14])], none);
    add(
        "spitransfer",
        S::SpiTransfer,
        vec![SyscallStackInput::consume_any().into()],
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

fn document_builtin_inputs(
    syscall: &str,
    inputs: Vec<SyscallStackInputSpec>,
) -> Vec<SyscallStackInputSpec> {
    let docs: &[(&str, &str)] = match syscall {
        "print" | "println" => &[("values", "Values to format in order, separated by spaces.")],
        "type" => &[(
            "value",
            "Value whose runtime type is returned; remains on the stack.",
        )],
        "isinstance" => &[
            ("expected", "Type value to match against."),
            ("value", "Value whose type is checked."),
        ],
        "span" => &[("type", "Type whose storage span is returned.")],
        "length" => &[("type", "Type whose array length is returned.")],
        "ffrom" => &[("value", "Numeric value converted to f14.")],
        "ftou" => &[("value", "f14 value converted to u14.")],
        "ftoi" => &[("value", "f14 value converted to i14.")],
        "fcmp" => &[
            ("left", "Left numeric operand."),
            ("right", "Right numeric operand."),
        ],
        "fadd" => &[
            ("left", "Left numeric operand."),
            ("right", "Right numeric operand."),
        ],
        "fsub" => &[
            ("left", "Value to subtract from."),
            ("right", "Value to subtract."),
        ],
        "fmul" => &[
            ("left", "Left numeric factor."),
            ("right", "Right numeric factor."),
        ],
        "fdiv" => &[
            ("dividend", "Numeric value to divide."),
            ("divisor", "Numeric divisor."),
        ],
        "flerp" => &[
            ("start", "Starting f14 value."),
            ("end", "Ending f14 value."),
            (
                "amount",
                "Interpolation amount; values outside 0–1 extrapolate.",
            ),
        ],
        "fsqrt" => &[("value", "Numeric value whose square root is returned.")],
        "ffloor" => &[("value", "Numeric value rounded down.")],
        "fceil" => &[("value", "Numeric value rounded up.")],
        "fmod" => &[
            ("dividend", "Numeric value whose remainder is calculated."),
            ("divisor", "Numeric divisor."),
        ],
        "isnumeric" | "isstring" | "isbool" | "istype" | "isfloat" | "issigned" | "isunsigned"
        | "isint" | "ispointer" | "isrecord" | "isarray" | "ischar" | "islabel" => {
            &[("type", "Type value to inspect.")]
        }
        "gpioget" => &[("pin", "Seven-bit GPIO pin number to read.")],
        "gpioset" => &[
            ("state", "Boolean output level to set."),
            ("pin", "Seven-bit GPIO pin number to update."),
        ],
        "gpiorelease" => &[("pin", "Seven-bit GPIO pin to release back to input mode.")],
        "i2cselect" => &[
            ("device_address", "Seven-bit I²C device address."),
            ("bus", "I²C bus index to select."),
        ],
        "i2cwrite" => &[("value", "Byte value from 0 through 255 to write.")],
        "spiselect" => &[("device", "Configured SPI device index to select.")],
        "spitransfer" => &[(
            "buffer",
            "Pointer to a u14 array of byte values; received bytes replace the transmitted values.",
        )],
        "sleep" => &[("duration", "Delay duration in milliseconds.")],
        "div" => &[
            ("dividend", "Integer value to divide."),
            ("divisor", "Integer divisor; zero produces zero results."),
        ],
        _ => &[],
    };
    assert_eq!(
        inputs.len(),
        docs.len(),
        "missing argument descriptions for syscall {syscall}"
    );
    inputs
        .into_iter()
        .zip(docs.iter().copied())
        .map(|(input, (name, description))| input.documented(name, description))
        .collect()
}
