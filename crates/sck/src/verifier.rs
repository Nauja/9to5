//! Pluggable, compiler-side abstract stack verification.
//!
//! This module operates on a small control-flow and stack-effect model. It
//! does not decode bytecode or depend on the language runtime; the compiler
//! translates its resolved instructions into [`StackProgram`].

use crate::TypeExpr;
use nineto5_core::U14;
use nineto5_lang::Syscall;
use std::collections::{HashMap, VecDeque};
use std::fmt;

/// A stack type accepted by an instruction or syscall input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StackInputType {
    /// Accept any value type.
    Any,
    /// Accept one of these exact source-level types.
    OneOf(Vec<TypeExpr>),
}

/// Whether an input is removed from the stack or only inspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackInputAccess {
    Consume,
    Peek,
}

/// One required input, ordered from the top of the stack downward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackInput {
    pub access: StackInputAccess,
    pub kind: StackInputType,
}

impl StackInput {
    pub fn consume_any() -> Self {
        Self {
            access: StackInputAccess::Consume,
            kind: StackInputType::Any,
        }
    }

    pub fn consume_one_of(kinds: impl Into<Vec<TypeExpr>>) -> Self {
        Self {
            access: StackInputAccess::Consume,
            kind: StackInputType::OneOf(kinds.into()),
        }
    }

    pub fn peek_any() -> Self {
        Self {
            access: StackInputAccess::Peek,
            kind: StackInputType::Any,
        }
    }

    pub fn peek_one_of(kinds: impl Into<Vec<TypeExpr>>) -> Self {
        Self {
            access: StackInputAccess::Peek,
            kind: StackInputType::OneOf(kinds.into()),
        }
    }
}

/// Abstract stack value. `Any` means the runtime type is not statically known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StackValueType {
    Any,
    OneOf(Vec<TypeExpr>),
}

impl StackValueType {
    pub fn known(kind: TypeExpr) -> Self {
        Self::OneOf(vec![kind])
    }
}

/// Stack effect of one instruction. Inputs are top-first; outputs are listed
/// in the order they are pushed, from the bottommost result to the topmost.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StackEffect {
    pub inputs: Vec<StackInput>,
    pub outputs: Vec<StackValueType>,
    /// An unknown syscall can arbitrarily consume and produce stack values.
    pub unknown: bool,
}

impl StackEffect {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn push(kind: TypeExpr) -> Self {
        Self {
            outputs: vec![StackValueType::known(kind)],
            ..Self::default()
        }
    }

    pub fn pop_any() -> Self {
        Self {
            inputs: vec![StackInput::consume_any()],
            ..Self::default()
        }
    }

    /// Forget the known stack shape after an operation without a declared
    /// stack contract.
    pub fn unknown() -> Self {
        Self {
            unknown: true,
            ..Self::default()
        }
    }
}

/// Control-flow behavior after an instruction's stack effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackFlow {
    Next,
    Jump(U14),
    Branch(U14),
    Call(U14),
    ConditionalCall(U14),
    Return {
        conditional: bool,
    },
    Halt {
        conditional: bool,
    },
    /// The destination is dynamic; the statically known fallthrough state is
    /// discarded because the host-selected code may change the stack.
    Dynamic,
}

/// Source detail retained for a verifier diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackSource {
    pub raw: String,
    /// Full authored source line containing the instruction.
    pub source_line: String,
    pub line: u32,
    pub column: u32,
    pub length: u32,
}

/// One instruction in the compiler-neutral verifier model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackInstruction {
    pub address: U14,
    pub next_address: U14,
    pub effect: StackEffect,
    pub flow: StackFlow,
    pub source: Option<StackSource>,
}

/// Resolved program slice passed to a verifier implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackProgram {
    pub entry: U14,
    pub instructions: Vec<StackInstruction>,
}

/// Error from abstract stack analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackVerificationError {
    pub address: U14,
    pub source: Option<StackSource>,
    pub message: String,
}

impl fmt::Display for StackVerificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(source) = &self.source {
            write!(
                f,
                "\n{}\n{}{}\n{}",
                source.source_line,
                " ".repeat(source.column.saturating_sub(1) as usize),
                "^".repeat(source.length.max(1) as usize),
                self.message,
            )
        } else {
            write!(
                f,
                "stack verification at program word 0x{:04X}: {}",
                self.address, self.message
            )
        }
    }
}

impl std::error::Error for StackVerificationError {}

/// Strategy used by the compiler to validate the abstract stack program.
///
/// A different implementation can be installed on [`crate::Compiler`] without
/// changing bytecode lowering or the standard verifier's control-flow model.
pub trait StackVerifier {
    fn verify(&self, program: &StackProgram) -> Result<(), StackVerificationError>;
}

/// Default worklist-based stack and type verifier.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultStackVerifier;

#[derive(Debug, Clone, PartialEq, Eq)]
struct AbstractStack {
    /// There may be any number of untracked values below `values`.
    unknown_prefix: bool,
    /// Values are stored bottom-to-top.
    values: Vec<StackValueType>,
}

impl AbstractStack {
    fn empty() -> Self {
        Self {
            unknown_prefix: false,
            values: Vec::new(),
        }
    }

    fn unknown() -> Self {
        Self {
            unknown_prefix: true,
            values: Vec::new(),
        }
    }
}

impl StackVerifier for DefaultStackVerifier {
    fn verify(&self, program: &StackProgram) -> Result<(), StackVerificationError> {
        if program.instructions.is_empty() {
            return Ok(());
        }
        let by_address: HashMap<_, _> = program
            .instructions
            .iter()
            .enumerate()
            .map(|(index, instruction)| (instruction.address, index))
            .collect();
        let Some(&entry_index) = by_address.get(&program.entry) else {
            return Err(StackVerificationError {
                address: program.entry,
                source: None,
                message: "entry address does not point to an instruction".into(),
            });
        };

        let mut states: Vec<Option<AbstractStack>> = vec![None; program.instructions.len()];
        let mut loose_joins = vec![false; program.instructions.len()];
        let mut queue = VecDeque::new();
        states[entry_index] = Some(AbstractStack::empty());
        queue.push_back(entry_index);

        while let Some(index) = queue.pop_front() {
            let instruction = &program.instructions[index];
            let mut state = states[index].as_ref().expect("queued state").clone();
            apply_effect(instruction, &mut state)?;

            match instruction.flow {
                StackFlow::Next => enqueue_address(
                    instruction.next_address,
                    state,
                    false,
                    program,
                    &by_address,
                    &mut states,
                    &mut loose_joins,
                    &mut queue,
                )?,
                StackFlow::Jump(target) => enqueue_address(
                    target,
                    state,
                    false,
                    program,
                    &by_address,
                    &mut states,
                    &mut loose_joins,
                    &mut queue,
                )?,
                StackFlow::Branch(target) => {
                    enqueue_address(
                        target,
                        state.clone(),
                        false,
                        program,
                        &by_address,
                        &mut states,
                        &mut loose_joins,
                        &mut queue,
                    )?;
                    enqueue_address(
                        instruction.next_address,
                        state,
                        false,
                        program,
                        &by_address,
                        &mut states,
                        &mut loose_joins,
                        &mut queue,
                    )?;
                }
                StackFlow::Call(target) => {
                    enqueue_address(
                        target,
                        state,
                        true,
                        program,
                        &by_address,
                        &mut states,
                        &mut loose_joins,
                        &mut queue,
                    )?;
                    enqueue_address(
                        instruction.next_address,
                        AbstractStack::unknown(),
                        false,
                        program,
                        &by_address,
                        &mut states,
                        &mut loose_joins,
                        &mut queue,
                    )?;
                }
                StackFlow::ConditionalCall(target) => {
                    enqueue_address(
                        target,
                        state,
                        true,
                        program,
                        &by_address,
                        &mut states,
                        &mut loose_joins,
                        &mut queue,
                    )?;
                    enqueue_address(
                        instruction.next_address,
                        AbstractStack::unknown(),
                        false,
                        program,
                        &by_address,
                        &mut states,
                        &mut loose_joins,
                        &mut queue,
                    )?;
                }
                StackFlow::Return { conditional } | StackFlow::Halt { conditional } => {
                    if conditional {
                        enqueue_address(
                            instruction.next_address,
                            state,
                            false,
                            program,
                            &by_address,
                            &mut states,
                            &mut loose_joins,
                            &mut queue,
                        )?;
                    }
                }
                StackFlow::Dynamic => enqueue_address(
                    instruction.next_address,
                    AbstractStack::unknown(),
                    false,
                    program,
                    &by_address,
                    &mut states,
                    &mut loose_joins,
                    &mut queue,
                )?,
            }
        }
        Ok(())
    }
}

fn apply_effect(
    instruction: &StackInstruction,
    state: &mut AbstractStack,
) -> Result<(), StackVerificationError> {
    for input in &instruction.effect.inputs {
        let actual = match input.access {
            StackInputAccess::Consume => state.values.pop(),
            StackInputAccess::Peek => state.values.last().cloned(),
        };
        let Some(actual) = actual else {
            if state.unknown_prefix {
                continue;
            }
            return Err(error(
                instruction,
                format!(
                    "needs another {:?} input, but the stack is empty",
                    input.kind
                ),
            ));
        };
        if let (StackValueType::OneOf(actual_types), StackInputType::OneOf(expected)) =
            (&actual, &input.kind)
        {
            if !actual_types.iter().all(|kind| expected.contains(kind)) {
                return Err(error(
                    instruction,
                    format!(
                        "expects {:?}, but the stack contains {:?}",
                        expected, actual_types
                    ),
                ));
            }
        }
    }
    if instruction.effect.unknown {
        // Check any known minimum inputs before forgetting the stack shape.
        *state = AbstractStack::unknown();
        return Ok(());
    }
    state
        .values
        .extend(instruction.effect.outputs.iter().cloned());
    Ok(())
}

fn enqueue_address(
    address: U14,
    incoming: AbstractStack,
    loose: bool,
    program: &StackProgram,
    by_address: &HashMap<U14, usize>,
    states: &mut [Option<AbstractStack>],
    loose_joins: &mut [bool],
    queue: &mut VecDeque<usize>,
) -> Result<(), StackVerificationError> {
    let Some(&index) = by_address.get(&address) else {
        // A terminal fallthrough can point just past the final program word.
        return Ok(());
    };
    let Some(existing) = states[index].as_ref() else {
        states[index] = Some(incoming);
        loose_joins[index] = loose;
        queue.push_back(index);
        return Ok(());
    };
    let allow_unknown_join =
        loose || loose_joins[index] || existing.unknown_prefix || incoming.unknown_prefix;
    let merged = merge_states(
        existing,
        &incoming,
        allow_unknown_join,
        &program.instructions[index],
    )?;
    if merged != *existing || (loose && !loose_joins[index]) {
        states[index] = Some(merged);
        loose_joins[index] |= loose;
        queue.push_back(index);
    }
    Ok(())
}

fn merge_states(
    left: &AbstractStack,
    right: &AbstractStack,
    allow_unknown_join: bool,
    at: &StackInstruction,
) -> Result<AbstractStack, StackVerificationError> {
    if left.values.len() != right.values.len() && !allow_unknown_join {
        return Err(error(
            at,
            format!(
                "control-flow paths reach this instruction with different stack depths ({} and {})",
                left.values.len(),
                right.values.len()
            ),
        ));
    }
    let common = left.values.len().min(right.values.len());
    let left_start = left.values.len() - common;
    let right_start = right.values.len() - common;
    let mut values = Vec::with_capacity(common);
    for (a, b) in left.values[left_start..]
        .iter()
        .zip(&right.values[right_start..])
    {
        values.push(merge_value_types(a, b));
    }
    Ok(AbstractStack {
        unknown_prefix: left.unknown_prefix
            || right.unknown_prefix
            || left.values.len() != right.values.len(),
        values,
    })
}

fn merge_value_types(left: &StackValueType, right: &StackValueType) -> StackValueType {
    match (left, right) {
        (StackValueType::Any, _) | (_, StackValueType::Any) => StackValueType::Any,
        (StackValueType::OneOf(a), StackValueType::OneOf(b)) => {
            let mut merged = a.clone();
            for kind in b {
                if !merged.contains(kind) {
                    merged.push(*kind);
                }
            }
            StackValueType::OneOf(merged)
        }
    }
}

fn error(instruction: &StackInstruction, message: String) -> StackVerificationError {
    StackVerificationError {
        address: instruction.address,
        source: instruction.source.clone(),
        message,
    }
}

pub(crate) fn builtin_stack_effect(id: U14) -> Option<StackEffect> {
    use StackInput as Input;
    use StackInputType as InputType;
    use TypeExpr as T;
    let syscall = Syscall::try_from(id).ok()?;
    let input = |access, kind| StackInput { access, kind };
    let consume =
        |kinds: &[TypeExpr]| input(StackInputAccess::Consume, InputType::OneOf(kinds.to_vec()));
    let peek = |kinds: &[TypeExpr]| input(StackInputAccess::Peek, InputType::OneOf(kinds.to_vec()));
    let numeric = [T::U7, T::I7, T::U14, T::I14, T::F14];
    let integer = [T::U7, T::I7, T::U14, T::I14];
    let output = |kinds: &[TypeExpr]| kinds.iter().copied().map(StackValueType::known).collect();
    let mut effect = StackEffect::none();
    match syscall {
        Syscall::Print | Syscall::Println => effect.inputs.push(Input::consume_any()),
        Syscall::Brief | Syscall::Peek => effect.outputs.push(StackValueType::known(T::Char)),
        Syscall::Type => {
            effect.inputs.push(Input::peek_any());
            effect.outputs.push(StackValueType::known(T::Type));
        }
        Syscall::Span | Syscall::Length => {
            effect.inputs.push(consume(&[T::Type]));
            effect.outputs.push(StackValueType::known(T::U14));
        }
        Syscall::IsNumeric
        | Syscall::IsString
        | Syscall::IsBool
        | Syscall::IsType
        | Syscall::IsFloat
        | Syscall::IsSigned
        | Syscall::IsUnsigned
        | Syscall::IsInt
        | Syscall::IsPointer
        | Syscall::IsRecord
        | Syscall::IsArray
        | Syscall::IsChar
        | Syscall::IsLabel => {
            effect.inputs.push(consume(&[T::Type]));
            effect.outputs.push(StackValueType::known(T::Bool));
        }
        Syscall::IsInstance => {
            effect.inputs.push(consume(&[T::Type]));
            effect.inputs.push(peek(&[T::Type]));
            effect.outputs.push(StackValueType::known(T::Bool));
        }
        Syscall::Sleep => effect.inputs.push(consume(&[T::U14])),
        Syscall::Time => effect.outputs = output(&[T::U7, T::U7, T::U7]),
        Syscall::Millis => effect.outputs = output(&[T::U14, T::U14]),
        Syscall::DataType => effect.outputs.push(StackValueType::known(T::Type)),
        Syscall::Div => {
            effect.inputs.push(consume(&integer));
            effect.inputs.push(consume(&integer));
            effect.outputs = output(&[T::U14, T::U14]);
        }
        Syscall::FFrom | Syscall::FSqrt | Syscall::FFloor | Syscall::FCeil => {
            effect.inputs.push(consume(&numeric));
            effect.outputs.push(StackValueType::known(T::F14));
        }
        Syscall::FToU => {
            effect.inputs.push(consume(&[T::F14]));
            effect.outputs.push(StackValueType::known(T::U14));
        }
        Syscall::FToI => {
            effect.inputs.push(consume(&[T::F14]));
            effect.outputs.push(StackValueType::known(T::I14));
        }
        Syscall::FCmp => {
            effect.inputs.push(consume(&numeric));
            effect.inputs.push(consume(&numeric));
            effect.outputs.push(StackValueType::known(T::I14));
        }
        Syscall::FAdd | Syscall::FSub | Syscall::FMul | Syscall::FDiv | Syscall::FMod => {
            effect.inputs.push(consume(&numeric));
            effect.inputs.push(consume(&numeric));
            effect.outputs.push(StackValueType::known(T::F14));
        }
        Syscall::FLerp => {
            effect.inputs.push(consume(&[T::F14]));
            effect.inputs.push(consume(&[T::F14]));
            effect.inputs.push(consume(&[T::F14]));
            effect.outputs.push(StackValueType::known(T::F14));
        }
        Syscall::GpioGet => {
            effect.inputs.push(consume(&[T::U7]));
            effect.outputs.push(StackValueType::known(T::Bool));
        }
        Syscall::GpioSet => {
            effect.inputs.push(consume(&[T::Bool]));
            effect.inputs.push(consume(&[T::U7]));
        }
        Syscall::GpioRelease => effect.inputs.push(consume(&[T::U7])),
        Syscall::Noop | Syscall::Break | Syscall::Flush | Syscall::Trace => {}
    }
    Some(effect)
}
