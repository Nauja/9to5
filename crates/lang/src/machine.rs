use crate::bytecode::{
    branch_expression_operand_words, decode_branch_expression, decode_record_path_step,
    decode_record_path_type, BranchCondition, BranchExpression, ImmediateArgKind, LabelBase,
    MergeMode, RecordPathStep,
};
use crate::bytecode::{Bytecode, ExtendedArgKind};
use crate::memory::MemoryError;
use crate::return_stack::ReturnStack;
use crate::stack::Stack;
use crate::types::{
    CalendarPrimitiveType, CalendarPrimitiveValue, CalendarType, CalendarTypeTag, CalendarValue,
    DecodeCalendarValue, Numeric, NumericType, Primitive, PrimitiveType, Ptr, PtrType, TypeType,
};
use crate::{CalendarTypeDescriptor, CalendarTypeIndex, Memory};
#[cfg(test)]
use alloc::string::String;
use nineto5_core::{decode_i14, f14, u14, u7, CalendarDay, DataPointer, U14_MAX};
use thiserror::Error;

/// A resolved label or record path, always pointing at a whole day.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Resolved {
    day: u14,
    label_kind: CalendarTypeDescriptor,
    type_index: CalendarTypeIndex,
    reference: bool,
    resolved_value: Option<Numeric>,
}

/// Compact instruction decoded by the runtime. Compiler path collections live
/// in SCK; runtime reads paths from ROM.
#[derive(Debug, Clone, Copy)]
struct RuntimeInstruction {
    bytecode: Bytecode,
    operand: Option<u14>,
    immediate_kind: Option<ImmediateArgKind>,
    extended_kind: Option<ExtendedArgKind>,
    small_label_index: Option<u7>,
    branch_info: Option<(BranchCondition, bool)>,
    has_branch_expression: bool,
}

impl RuntimeInstruction {
    fn new(bytecode: Bytecode) -> Self {
        Self {
            bytecode,
            operand: None,
            immediate_kind: bytecode.immediate_kind(),
            extended_kind: bytecode.extended_kind(),
            small_label_index: bytecode.small_label_index(),
            branch_info: bytecode.branch_info(),
            has_branch_expression: bytecode.has_branch_expression(),
        }
    }

    fn has_operand(self) -> bool {
        self.bytecode.has_operand()
            || self.extended_kind.is_some()
            || self.immediate_kind.is_some() && self.small_label_index.is_none()
    }

    fn label_base(self) -> Option<LabelBase> {
        if matches!(self.bytecode, Bytecode::DispatchExtended(_)) {
            return self.operand.map(LabelBase::from_fields);
        }
        if let Some(index) = self.small_label_index {
            return Some(LabelBase::new(u14::from(index)));
        }
        (self.immediate_kind == Some(ImmediateArgKind::Label)
            || self.extended_kind == Some(ExtendedArgKind::RecordField))
        .then(|| self.operand.map(LabelBase::from_fields))?
    }

    fn immediate_value(self) -> Option<Numeric> {
        use Bytecode::*;
        let small = match self.bytecode {
            BookChar(v) | BookNotChar(v) | BookFlipChar(v) | FreeChar(v) | OverbookChar(v)
            | UnderbookChar(v) | RecurChar(v) | ShiftChar(v) | ShiftRollChar(v)
            | CompareChar(v) | ShelveChar(v) => Some(v),
            _ => None,
        };
        if let Some(value) = small {
            return Some(Numeric::Char(crate::types::Char { value }));
        }
        let small_u7 = match self.bytecode {
            BookU7(v) | BookNotU7(v) | BookFlipU7(v) | FreeU7(v) | OverbookU7(v)
            | UnderbookU7(v) | RecurU7(v) | ShiftU7(v) | ShiftRollU7(v) | CompareU7(v)
            | ShelveU7(v) => Some(v),
            _ => None,
        };
        if let Some(value) = small_u7 {
            return Some(Numeric::U7(crate::types::U7 { value }));
        }
        let small_i7 = match self.bytecode {
            BookI7(v) | BookNotI7(v) | BookFlipI7(v) | FreeI7(v) | OverbookI7(v)
            | UnderbookI7(v) | RecurI7(v) | ShiftI7(v) | ShiftRollI7(v) | CompareI7(v)
            | ShelveI7(v) => Some(v),
            _ => None,
        };
        if let Some(value) = small_i7 {
            return Some(Numeric::I7(crate::types::I7 { value }));
        }
        let small_bool = match self.bytecode {
            BookBool(v) | BookNotBool(v) | BookFlipBool(v) | FreeBool(v) | OverbookBool(v)
            | UnderbookBool(v) | RecurBool(v) | ShiftBool(v) | ShiftRollBool(v)
            | CompareBool(v) | ShelveBool(v) => Some(v),
            _ => None,
        };
        if let Some(value) = small_bool {
            return Some(Numeric::Bool(crate::types::Bool { value }));
        }
        let raw = self.operand?;
        match self.immediate_kind? {
            ImmediateArgKind::Bool => Some(Numeric::Bool(crate::types::Bool { value: raw != 0 })),
            ImmediateArgKind::Char => Some(Numeric::Char(crate::types::Char { value: raw as u8 })),
            ImmediateArgKind::U7 => Some(Numeric::U7(crate::types::U7 { value: raw as u8 })),
            ImmediateArgKind::I7 => Some(Numeric::I7(crate::types::I7 {
                value: nineto5_core::decode_i7(raw as u8),
            })),
            ImmediateArgKind::U14 => Some(Numeric::U14(crate::types::U14 { value: raw })),
            ImmediateArgKind::Type => None,
            ImmediateArgKind::I14 => Some(Numeric::I14(crate::types::I14 {
                value: decode_i14(raw),
            })),
            ImmediateArgKind::F14 => Some(Numeric::F14(crate::types::F14 {
                value: f14::from_bits(raw),
            })),
            ImmediateArgKind::Label => None,
        }
    }
}

fn mask_for_width(width: u8) -> u14 {
    ((1u16 << width) - 1) as u14
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineStatus {
    Running,
    /// The machine reached a syscall and is waiting for its host to dispatch it.
    DispatchRequired(u14),
    /// The machine returned from its root and is waiting for host task handling.
    TaskRootReturnRequired,
    Paused,
    WaitingForInput,
    Halted,
    Error(MachineError),
}

impl MachineStatus {
    pub const fn error(self) -> Option<MachineError> {
        match self {
            Self::Error(error) => Some(error),
            _ => None,
        }
    }
}

/// Stable, allocation-free errors retained by the machine after execution fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MachineError {
    #[error("instruction memory ended before a return")]
    InstructionMemoryEnded,
    #[error("instruction address overflow")]
    InstructionAddressOverflow,
    #[error("stack overflow")]
    StackOverflow,
    #[error("stack underflow")]
    StackUnderflow,
    #[error("type index {type_index} is too large for the available stack in unshelve as")]
    UnshelveAsTypeTooLargeForStack { type_index: u14 },
    #[error("syscall {id} failed")]
    Syscall { id: u14 },
    #[error("syscall {syscall_id} received invalid argument value {value}")]
    InvalidSyscallArgument { syscall_id: u14, value: u14 },
    #[error("unknown syscall {id}")]
    UnknownSyscall { id: u14 },
    #[error("syscall {syscall_id} expected {expected_type:?} on the stack, got {actual_type:?}")]
    ExpectedTypeOnStack {
        syscall_id: u14,
        expected_type: CalendarTypeDescriptor,
        actual_type: CalendarTypeDescriptor,
    },
    #[error("expected {expected_type:?}, got {actual_type:?}")]
    TypeMismatch {
        expected_type: CalendarTypeDescriptor,
        actual_type: CalendarTypeDescriptor,
    },
    #[error("expected {expected}, got {actual_type:?}")]
    ExpectedTypeCategory {
        expected: &'static str,
        actual_type: CalendarTypeDescriptor,
    },
    #[error("invalid {type_tag} value encoding")]
    InvalidPrimitiveValue { type_tag: CalendarTypeTag },
    #[error("cannot cast {source_type:?} to {destination_type:?}")]
    InvalidTypeCast {
        source_type: CalendarTypeDescriptor,
        destination_type: CalendarTypeDescriptor,
    },
    #[error(transparent)]
    Memory(MemoryError),
    #[error("typed value has an invalid size")]
    InvalidValueSize,
    #[error("unknown calendar type index {0}")]
    InvalidTypeIndex(CalendarTypeIndex),
    #[error("unknown label index {index}")]
    UnknownLabelIndex { index: u14 },
    #[error("invalid instruction encoding")]
    InvalidInstructionEncoding,
    #[error("invalid record path")]
    InvalidRecordPath,
    #[error("array index {index} is outside 0..{length}")]
    ArrayIndexOutOfBounds { index: i32, length: u14 },
    #[error("record path address overflow")]
    RecordPathAddressOverflow,
    #[error("record path array offset overflow")]
    RecordPathArrayOffsetOverflow,
    #[error("record path address is outside memory")]
    RecordPathAddressOutsideMemory,
    #[error("control transfer target is not an instruction label")]
    InvalidControlTransferTarget,
    #[error("on cannot target a label with instructions")]
    InvalidDataPointerTarget,
    #[error("invalid machine execution state")]
    InvalidExecutionState,
    #[error("runtime error")]
    Runtime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyscallFlow {
    Advance,
    Keep,
    WaitForInput,
    Transferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchCond {
    Always,
    If(BranchCondition),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombineOp {
    Union,
    Xor,
    Intersect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionContextState {
    pub pc: u14,
}

#[derive(Debug, Clone, Copy)]
pub struct ReturnFrame {
    pub instruction_pointer: u14,
    pub call_site: u14,
    pub compare_value: Numeric,
    pub data_pointer: DataPointer,
    pub data_pointer_type: CalendarTypeDescriptor,
}

impl Default for ReturnFrame {
    fn default() -> Self {
        Self {
            instruction_pointer: 0,
            call_site: 0,
            compare_value: Numeric::U7(crate::types::U7 { value: 0 }),
            data_pointer: 0,
            data_pointer_type: CalendarTypeDescriptor::U7,
        }
    }
}

/// Maximum number of nested calls supported by the machine.
pub const RETURN_STACK_CAPACITY: usize = 128;

/// Portable bytecode machine. Host I/O and other effects are delegated to `H`;
/// program storage is accessed only through `M`.
pub struct Machine<M: Memory> {
    /// Kept private so callers interact with the backend through `Machine`'s
    /// `Memory` implementation.
    memory: M,
    pub status: MachineStatus,
    pub steps: u64,
    pub blocked: bool,
    /// Small reserved message buffer so malformed bytecode can be reported
    /// even when decoding has nearly exhausted the allocator.
    /// Zero-based RAM byte address selected for data operations.
    pub data_pointer: DataPointer,
    pub data_pointer_type: CalendarTypeDescriptor,
    pub compare_value: Numeric,
    pending_task_root_return: bool,
    pub instruction_pointer: u14,
    next_instruction_pointer: u14,
    /// Payload address of the top value on the downward-growing stack.
    /// `stack_pointer_start()` is the empty-stack boundary.
    pub stack_pointer: CalendarDay,
    pub return_stack: [ReturnFrame; RETURN_STACK_CAPACITY],
    pub return_stack_len: usize,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MachineOptions;

impl<M: Memory> Machine<M> {
    pub fn from_bytecode_calendar(memory: M, _options: MachineOptions) -> Self {
        let pc = u14::from(memory.start_address());
        let stack_pointer = memory.stack_pointer_start();
        Self {
            memory,
            status: MachineStatus::Running,
            steps: 0,
            blocked: false,
            data_pointer: 0,
            data_pointer_type: CalendarTypeDescriptor::U7,
            compare_value: Numeric::U7(crate::types::U7 { value: 0 }),
            pending_task_root_return: false,
            instruction_pointer: pc,
            next_instruction_pointer: pc,
            stack_pointer,
            return_stack: [ReturnFrame::default(); RETURN_STACK_CAPACITY],
            return_stack_len: 0,
        }
    }

    pub fn new_empty(_options: MachineOptions) -> Self
    where
        M: Default,
    {
        let memory = M::default();
        let stack_pointer = memory.stack_pointer_start();
        Self {
            memory,
            status: MachineStatus::Halted,
            steps: 0,
            blocked: false,
            data_pointer: 0,
            data_pointer_type: CalendarTypeDescriptor::U7,
            compare_value: Numeric::U7(crate::types::U7 { value: 0 }),
            pending_task_root_return: false,
            instruction_pointer: 0,
            next_instruction_pointer: 0,
            stack_pointer,
            return_stack: [ReturnFrame::default(); RETURN_STACK_CAPACITY],
            return_stack_len: 0,
        }
    }

    pub fn return_stack_frames(&self) -> &[ReturnFrame] {
        &self.return_stack[..self.return_stack_len]
    }

    /// Restart execution from the entry address in the current memory image.
    /// Call this after loading an image into `memory` created with
    /// [`Self::new_empty`].
    pub fn start(&mut self) {
        let pc = u14::from(self.start_address());
        self.instruction_pointer = pc;
        self.next_instruction_pointer = pc;
        self.status = MachineStatus::Running;
        self.steps = 0;
        self.blocked = false;
        self.data_pointer = 0;
        self.data_pointer_type = CalendarTypeDescriptor::U7;
        self.compare_value = Numeric::U7(crate::types::U7 { value: 0 });
        self.pending_task_root_return = false;
        self.stack_pointer = self.stack_pointer_start();
        self.return_stack_len = 0;
    }
}

impl<M: Memory> Machine<M> {
    /// Run until the program blocks, halts, fails, or reaches a host syscall.
    /// A [`MachineStatus::DispatchRequired`] result must be serviced by the
    /// host before execution can continue.
    pub fn run(&mut self) {
        while self.status == MachineStatus::Running && !self.blocked {
            self.step();
        }
    }
    pub fn run_bounded(&mut self, count: u64) {
        for _ in 0..count {
            if self.status != MachineStatus::Running || self.blocked {
                break;
            }
            self.step();
        }
    }
    pub fn step(&mut self) {
        step_machine(self);
    }

    /// Enter a label as a nested call, saving the current execution state for `return`.
    /// Hosts use this to run lifecycle callbacks without emitting a call instruction.
    pub fn consult_label(&mut self, index: u14) -> Result<(), MachineError> {
        let target = self
            .get_label(index)
            .map_err(|_| MachineError::UnknownLabelIndex { index })?;
        if !self.is_label_type(target.kind) {
            return Err(MachineError::InvalidControlTransferTarget);
        }
        let target_pc = u14::from(target.day);
        self.push_frame(ReturnFrame {
            instruction_pointer: self.next_instruction_pointer,
            call_site: self.instruction_pointer,
            compare_value: self.compare_value,
            data_pointer: self.data_pointer,
            data_pointer_type: self.data_pointer_type,
        })?;
        self.commit_pc(target_pc);
        self.status = MachineStatus::Running;
        self.blocked = false;
        Ok(())
    }

    /// Syscall at the current instruction when it has a statically encoded ID.
    pub fn next_static_syscall(&self) -> Option<u14> {
        let mut cursor = usize::from(self.instruction_pointer);
        let opcode_word = read_program_word(self, &mut cursor)?;
        let bytecode = Bytecode::from_opcode_word(opcode_word)?;
        let operand = if bytecode.has_operand() {
            Some(read_program_word(self, &mut cursor)?)
        } else {
            None
        };
        match bytecode {
            Bytecode::DispatchSyscall(id) => Some(u14::from(id)),
            Bytecode::DispatchImmediate(_) => operand,
            _ => None,
        }
    }

    /// Pop the syscall argument count shelved by a compiled dispatch. The
    /// count includes arguments represented by `unshelve`.
    pub fn pop_syscall_argument_count(&mut self) -> Result<u7, MachineError> {
        let count: u14 = self.pop_numeric()?.into();
        u7::try_from(count).map_err(|_| MachineError::InvalidInstructionEncoding)
    }

    /// Apply the host handler's result for the syscall currently pending.
    /// The host owns and invokes the handler, then passes its result here.
    pub fn complete_pending_syscall(
        &mut self,
        id: u14,
        result: Result<Option<SyscallFlow>, MachineError>,
    ) -> Result<(), MachineError> {
        if self.status != MachineStatus::DispatchRequired(id)
            && !matches!(
                self.status,
                MachineStatus::Paused | MachineStatus::WaitingForInput
            )
        {
            return Err(MachineError::InvalidExecutionState);
        }
        // A builtin may have changed the status while the host handler ran
        // (for example, `break` sets Paused). Clear only the pending marker.
        if self.status == MachineStatus::DispatchRequired(id) {
            self.status = MachineStatus::Running;
        }
        let flow = result
            .map_err(|error| match error {
                mismatch @ MachineError::StackOverflow => mismatch,
                mismatch @ MachineError::StackUnderflow => mismatch,
                mismatch @ MachineError::InvalidSyscallArgument { .. } => mismatch,
                mismatch @ MachineError::ExpectedTypeOnStack { .. } => mismatch,
                mismatch @ MachineError::TypeMismatch { .. } => mismatch,
                mismatch @ MachineError::ExpectedTypeCategory { .. } => mismatch,
                mismatch @ MachineError::InvalidPrimitiveValue { .. } => mismatch,
                mismatch @ MachineError::InvalidTypeCast { .. } => mismatch,
                _ => MachineError::Syscall { id },
            })
            .and_then(|flow| flow.ok_or(MachineError::UnknownSyscall { id }));
        match flow {
            Ok(SyscallFlow::Advance) => self.commit(),
            Ok(SyscallFlow::Keep) => {
                self.commit_pc(self.instruction_pointer);
                self.status = MachineStatus::Paused;
            }
            Ok(SyscallFlow::WaitForInput) => {
                self.commit_pc(self.instruction_pointer);
                self.status = MachineStatus::WaitingForInput;
            }
            Ok(SyscallFlow::Transferred) => {}
            Err(error) => {
                self.status = MachineStatus::Error(error);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Finish a host task-root callback. If it did not transfer control, the
    /// program attempted to return without a caller and fails with underflow.
    pub fn complete_task_root_return(&mut self, handled: bool) -> Result<(), MachineError> {
        if !self.pending_task_root_return {
            return Err(MachineError::InvalidExecutionState);
        }
        self.pending_task_root_return = false;
        if handled {
            if self.status == MachineStatus::TaskRootReturnRequired {
                self.status = MachineStatus::Running;
            }
            Ok(())
        } else {
            if let Some(frame) = self.pop_frame() {
                self.compare_value = frame.compare_value;
                self.data_pointer = frame.data_pointer;
                self.restore_data_pointer_type(frame.data_pointer_type);
                self.commit_pc(frame.instruction_pointer);
                self.status = MachineStatus::Running;
                Ok(())
            } else {
                self.status = MachineStatus::Error(MachineError::StackUnderflow);
                Err(MachineError::StackUnderflow)
            }
        }
    }
    pub fn resume(&mut self) {
        if matches!(
            self.status,
            MachineStatus::Paused | MachineStatus::WaitingForInput
        ) {
            self.status = MachineStatus::Running;
        }
        self.blocked = false;
    }
    pub fn int_width(&self) -> u8 {
        self.data_type().width_bits().unwrap_or(7)
    }
    fn commit(&mut self) {
        self.instruction_pointer = self.next_instruction_pointer;
    }
    fn commit_pc(&mut self, pc: u14) {
        self.instruction_pointer = pc;
        self.next_instruction_pointer = pc;
    }
    fn set_next_instruction_pointer(&mut self, cursor: usize) -> Result<(), MachineError> {
        self.next_instruction_pointer =
            u14::try_from(cursor).map_err(|_| MachineError::InstructionAddressOverflow)?;
        Ok(())
    }
    fn halt(&mut self) {
        self.status = MachineStatus::Halted;
    }
    fn fail_at(&mut self, _instruction_pointer: u14, error: MachineError) {
        self.status = MachineStatus::Error(error);
    }
    fn is_running(&self) -> bool {
        self.status == MachineStatus::Running
    }
    pub(crate) fn data_type_index(&self) -> CalendarTypeIndex {
        self.data_pointer_type.type_index
    }
    fn data_type(&self) -> CalendarTypeDescriptor {
        self.data_pointer_type
    }
    fn restore_data_pointer_type(&mut self, kind: CalendarTypeDescriptor) {
        self.data_pointer_type = kind;
    }
    fn push_bytes_with_type_index(
        &mut self,
        address: u14,
        type_index: CalendarTypeIndex,
    ) -> Result<(), MachineError> {
        let descriptor = self
            .get_type(type_index)
            .map_err(|_| MachineError::InvalidTypeIndex(type_index))?;
        let value_span = usize::from(descriptor.value_span());
        if value_span == 0 {
            return Err(MachineError::InvalidValueSize);
        }
        let destination = self.reserve(descriptor.type_span())?;
        let payload_destination = destination.checked_add(1).ok_or(MachineError::Runtime)?;
        self.write_ram_byte(destination, type_index)
            .map_err(MachineError::Memory)?;
        self.copy_ram_range(address, payload_destination, value_span)
            .map_err(MachineError::Memory)?;
        self.stack_pointer = payload_destination;
        Ok(())
    }
    fn aim_data_pointer(&mut self, target: &Resolved) -> Result<(), MachineError> {
        if target.label_kind.is_label() {
            return Err(MachineError::InvalidDataPointerTarget);
        }
        self.data_pointer = target.day;
        self.data_pointer_type = target.label_kind;
        Ok(())
    }
    fn resolve_target(&self, base: LabelBase) -> Result<Resolved, MachineError> {
        let index = base.index();
        let label = self
            .get_label(index)
            .map_err(|_| MachineError::UnknownLabelIndex { index })?;
        let label_kind = *self
            .get_type(label.kind)
            .map_err(|_| MachineError::InvalidTypeIndex(label.kind))?;
        let address = label.day;
        Ok(Resolved {
            day: address,
            label_kind,
            type_index: label.kind,
            reference: false,
            resolved_value: None,
        })
    }

    pub(crate) fn type_span(&self, type_index: CalendarTypeIndex) -> Result<usize, MachineError> {
        self.get_type(type_index)
            .map(|kind| usize::from(kind.value_span().max(1)))
            .map_err(|_| MachineError::InvalidTypeIndex(type_index))
    }

    fn read_operand(&self, source: &Resolved) -> Result<Primitive, MachineError> {
        let value = if let Some(value) = source.resolved_value {
            Primitive::from(value)
        } else if source.reference {
            Primitive::from(Numeric::from(source.day))
        } else {
            PrimitiveType::try_from(source.label_kind)?.decode_value_from(self, source.day)?
        };
        self.cast_to_data_type(value)
    }
    fn read_data_primitive(&self) -> Result<Primitive, MachineError> {
        PrimitiveType::try_from(self.data_type())?.decode_value_from(self, self.data_pointer)
    }
    fn cast_to_data_type(&self, value: Primitive) -> Result<Primitive, MachineError> {
        self.cast_primitive_to_type(value, self.data_type())
    }
    fn cast_primitive_to_type(
        &self,
        value: Primitive,
        destination: CalendarTypeDescriptor,
    ) -> Result<Primitive, MachineError> {
        let value = Numeric::from(value).cast_to_numeric(&destination)?;
        if destination.is_pointer() || destination.is_type() {
            PrimitiveType::try_from(destination)?.from_raw(u14::from(value))
        } else {
            Ok(Primitive::from(value))
        }
    }
    fn read_dispatch_id(&self, source: &Resolved) -> Result<u14, MachineError> {
        Ok(u14::from(self.read_operand(source)?) & U14_MAX)
    }

    fn store_book_result(&mut self, value: u14) -> Result<(), MachineError> {
        let kind = self.data_type();
        let start = self.data_pointer;
        let span = self.type_span(self.data_type_index())?;
        self.clear_ram_range(start, span)
            .map_err(MachineError::Memory)?;
        let value = PrimitiveType::try_from(kind)?.from_raw(value)?;
        self.write_value(start, &value)
    }

    fn book_not(&mut self, value: Primitive) -> Result<(), MachineError> {
        self.store_book_result(u14::from(!value))
    }
    fn book_flip(&mut self, value: Primitive) -> Result<(), MachineError> {
        let width = self.int_width();
        self.store_book_result(!u14::from(value) & mask_for_width(width))
    }
    fn arith_book(&mut self, value: Primitive, add: bool) -> Result<(), MachineError> {
        let value = self.cast_to_data_type(value)?;
        let current = self.read_data_primitive()?;
        let result = if add {
            current + value
        } else {
            current - value
        };
        self.write_value(self.data_pointer, &result)
    }
    fn arith_book_from_addr(&mut self, address: LabelBase, add: bool) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        let value = self.read_operand(&source)?;
        self.arith_book(value, add)
    }
    fn inc_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let current =
            PrimitiveType::try_from(target.label_kind)?.decode_value_from(self, target.day)?;
        let kind = *current.calendar_type().descriptor();
        let one = self.cast_primitive_to_type(Primitive::from(Numeric::from(1u16)), kind)?;
        let result = current + one;
        self.write_value(target.day, &result)
    }
    fn dec_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let current =
            PrimitiveType::try_from(target.label_kind)?.decode_value_from(self, target.day)?;
        let kind = *current.calendar_type().descriptor();
        let one = self.cast_primitive_to_type(Primitive::from(Numeric::from(1u16)), kind)?;
        let result = current - one;
        self.write_value(target.day, &result)
    }

    fn transfer(&mut self, address: LabelBase, _move: bool) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        self.transfer_targets(source, false)
    }
    fn transfer_targets(&mut self, source: Resolved, _move: bool) -> Result<(), MachineError> {
        let destination_kind = self.data_type();
        if source.reference {
            let value = self.cast_primitive_to_type(
                Primitive::from(Numeric::from(source.day)),
                destination_kind,
            )?;
            let span = self.type_span(self.data_type_index())?;
            self.clear_ram_range(self.data_pointer, span)
                .map_err(MachineError::Memory)?;
            return self.write_value(self.data_pointer, &value);
        }
        let source_declared = source.label_kind;
        if source_declared.is_composite() && destination_kind.is_composite() {
            if source_declared != destination_kind {
                return Err(MachineError::TypeMismatch {
                    expected_type: destination_kind,
                    actual_type: source_declared,
                });
            }
            let span = self.type_span(self.data_type_index())?;
            return self
                .copy_ram_range(source.day, self.data_pointer, span)
                .map_err(MachineError::Memory);
        }
        if source_declared.is_record() || destination_kind.is_record() {
            return Err(MachineError::TypeMismatch {
                expected_type: destination_kind,
                actual_type: source_declared,
            });
        }

        let value =
            PrimitiveType::try_from(source.label_kind)?.decode_value_from(self, source.day)?;
        let value = self.cast_primitive_to_type(value, destination_kind)?;
        let span = self.type_span(self.data_type_index())?;
        self.clear_ram_range(self.data_pointer, span)
            .map_err(MachineError::Memory)?;
        self.write_value(self.data_pointer, &value)
    }
    fn combine(&mut self, op: CombineOp, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        self.combine_targets(op, source)
    }
    fn combine_targets(&mut self, op: CombineOp, source: Resolved) -> Result<(), MachineError> {
        let left = self.read_data_primitive()?;
        let right = self.read_operand(&source)?;
        let value = match op {
            CombineOp::Union => left | right,
            CombineOp::Xor => left ^ right,
            CombineOp::Intersect => left & right,
        };
        self.write_value(self.data_pointer, &value)
    }
    fn swap(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        self.swap_targets(source)
    }
    fn swap_targets(&mut self, a: Resolved) -> Result<(), MachineError> {
        let kind_a = a.label_kind;
        let kind_b = self.data_type();
        let va = PrimitiveType::try_from(kind_a)?.decode_value_from(self, a.day)?;
        let vb = self.read_data_primitive()?;
        let value_a = self.cast_primitive_to_type(vb, kind_a)?;
        let value_b = self.cast_primitive_to_type(va, kind_b)?;
        self.write_value(a.day, &value_a)?;
        self.write_value(self.data_pointer, &value_b)
    }
    fn shift_events_hours(&mut self, shift: Primitive, roll: bool) -> Result<(), MachineError> {
        let width = self.int_width();
        let shift = signed_by_width(u14::from(shift), width);
        let bits = usize::from(width);
        let value = self.read_data_primitive()?;
        let count = (shift.unsigned_abs() as usize).min(bits);
        let result = if count == 0 {
            value
        } else if shift >= 0 {
            if roll && bits != 0 {
                (value << count) | (value >> (bits - count))
            } else {
                value << count
            }
        } else if roll && bits != 0 {
            (value >> count) | (value << (bits - count))
        } else {
            value >> count
        };
        self.write_value(self.data_pointer, &result)
    }
    fn record_path_target(
        &self,
        base_address: u14,
        cursor: &mut usize,
    ) -> Result<Resolved, MachineError> {
        const MAX_RECORD_PATH_ITEMS: usize = 256;
        // The SCK resolves the label and folds any leading static offset into
        // this RAM address, so record paths need no runtime label lookup.
        let mut address = i32::from(base_address);
        let mut referenced = false;
        let mut resolved_value = None;
        let final_type = 'path: {
            for _ in 0..MAX_RECORD_PATH_ITEMS {
                let word = read_program_word(self, cursor)
                    .ok_or(MachineError::InvalidInstructionEncoding)?;
                if let Some(type_index) = decode_record_path_type(word) {
                    break 'path type_index;
                }
                let step = decode_record_path_step(word)
                    .ok_or(MachineError::InvalidInstructionEncoding)?;
                match step {
                    RecordPathStep::Offset => {
                        let offset = read_program_word(self, cursor)
                            .ok_or(MachineError::InvalidInstructionEncoding)?;
                        address = address
                            .checked_add(i32::from(offset))
                            .ok_or(MachineError::RecordPathAddressOverflow)?;
                    }
                    RecordPathStep::IndexLabel => {
                        let label_index = read_program_word(self, cursor)
                            .ok_or(MachineError::InvalidInstructionEncoding)?;
                        let stride = read_program_word(self, cursor)
                            .ok_or(MachineError::InvalidInstructionEncoding)?;
                        let limit = read_program_word(self, cursor)
                            .ok_or(MachineError::InvalidInstructionEncoding)?;
                        let target = self
                            .get_label(label_index)
                            .map_err(|_| MachineError::UnknownLabelIndex { index: label_index })?;
                        let index_kind = self
                            .get_type(target.kind)
                            .map_err(|_| MachineError::InvalidTypeIndex(target.kind))?;
                        if !matches!(
                            index_kind.tag(),
                            CalendarTypeTag::U7
                                | CalendarTypeTag::I7
                                | CalendarTypeTag::U14
                                | CalendarTypeTag::I14
                        ) {
                            return Err(MachineError::ExpectedTypeCategory {
                                expected: "a valid integer index",
                                actual_type: *index_kind,
                            });
                        }
                        let width = index_kind.width_bits().unwrap_or(14);
                        let index_value = NumericType::try_from(*index_kind)?
                            .decode_value_from(self, target.day)?;
                        let raw = u14::from(Primitive::from(index_value));
                        let value = if index_kind.is_signed() {
                            signed_by_width(raw, width)
                        } else {
                            raw as i32
                        };
                        if value < 0 || value >= i32::from(limit) {
                            return Err(MachineError::ArrayIndexOutOfBounds {
                                index: value,
                                length: limit,
                            });
                        }
                        let displacement = value
                            .checked_mul(i32::from(stride))
                            .ok_or(MachineError::RecordPathArrayOffsetOverflow)?;
                        address = address
                            .checked_add(displacement)
                            .ok_or(MachineError::RecordPathAddressOverflow)?;
                    }
                    RecordPathStep::Dereference => {
                        let pointer_address = u14::try_from(address)
                            .map_err(|_| MachineError::RecordPathAddressOutsideMemory)?;
                        // Pointer fields contain only the address payload. Their
                        // surrounding record layout does not store a type-index
                        // cell before each field.
                        address = i32::from(
                            self.read_ram_word(pointer_address)
                                .map_err(MachineError::Memory)?,
                        );
                    }
                    RecordPathStep::Reference => referenced = true,
                    RecordPathStep::Length => {
                        let length = read_program_word(self, cursor)
                            .ok_or(MachineError::InvalidInstructionEncoding)?;
                        resolved_value = Some(Numeric::from(length));
                        break 'path CalendarTypeDescriptor::U14.type_index;
                    }
                    RecordPathStep::Stop => {
                        break 'path CalendarTypeIndex::try_from(
                            read_program_word(self, cursor)
                                .ok_or(MachineError::InvalidInstructionEncoding)?,
                        )
                        .map_err(|_| MachineError::InvalidInstructionEncoding)?;
                    }
                }
            }
            return Err(MachineError::InvalidRecordPath);
        };
        let address =
            u14::try_from(address).map_err(|_| MachineError::RecordPathAddressOutsideMemory)?;
        let kind = self
            .get_type(final_type)
            .map_err(|_| MachineError::InvalidTypeIndex(final_type))?;
        if referenced && !kind.is_pointer() {
            return Err(MachineError::ExpectedTypeCategory {
                expected: "a pointer type",
                actual_type: *kind,
            });
        }
        Ok(Resolved {
            day: address,
            label_kind: *kind,
            type_index: final_type,
            reference: referenced,
            resolved_value,
        })
    }

    fn run_control_transfer_target(
        &mut self,
        target: Resolved,
        branch: BranchCond,
        consult: bool,
        here: u14,
    ) -> Result<(), MachineError> {
        let taken = match branch {
            BranchCond::Always => true,
            BranchCond::If(condition) => self.branch_condition_taken(condition)?,
        };
        if !taken {
            self.commit();
            return Ok(());
        }
        let day = target.day;
        if !target.label_kind.is_label() {
            return Err(MachineError::InvalidControlTransferTarget);
        }
        let target_pc = u14::from(day);
        if consult {
            self.push_frame(ReturnFrame {
                instruction_pointer: self.next_instruction_pointer,
                call_site: here,
                compare_value: self.compare_value,
                data_pointer: self.data_pointer,
                data_pointer_type: self.data_pointer_type,
            })?;
        }
        self.commit_pc(target_pc);
        Ok(())
    }
}

fn read_runtime_instruction<M: Memory>(
    memory: &M,
    cursor: &mut usize,
) -> Result<RuntimeInstruction, MachineError> {
    let opcode_word =
        read_program_word(memory, cursor).ok_or(MachineError::InstructionMemoryEnded)?;
    let bytecode =
        Bytecode::from_opcode_word(opcode_word).ok_or(MachineError::InvalidInstructionEncoding)?;
    let mut slot = RuntimeInstruction::new(bytecode);
    if slot.has_operand() {
        slot.operand =
            Some(read_program_word(memory, cursor).ok_or(MachineError::InstructionMemoryEnded)?);
    }
    Ok(slot)
}

fn read_program_word<M: Memory>(memory: &M, cursor: &mut usize) -> Option<u14> {
    let index = u14::try_from(*cursor).ok()?;
    if index > U14_MAX {
        return None;
    }
    let word = memory.read_rom_word(index).ok()?;
    *cursor = cursor.checked_add(1)?;
    Some(word)
}

fn read_branch_expression<M: Memory>(memory: &M, cursor: &mut usize) -> Option<BranchExpression> {
    let id = read_program_word(memory, cursor)?;
    let operand_words = branch_expression_operand_words(id)?;
    let mut words = [0; 3];
    words[0] = id;
    for index in 1..=operand_words {
        words[index] = read_program_word(memory, cursor)?;
    }
    decode_branch_expression(&words[..operand_words + 1]).map(|(expression, _)| expression)
}

impl<M: Memory> Machine<M> {
    pub(crate) fn stack_value_type_index(&self) -> Result<CalendarTypeIndex, MachineError> {
        if self.is_empty() {
            return Err(MachineError::StackUnderflow);
        }
        let header = self
            .stack_pointer
            .checked_sub(1)
            .ok_or(MachineError::StackUnderflow)?;
        let type_index = self.read_ram_byte(header).map_err(MachineError::Memory)?;
        self.get_type(type_index)
            .map_err(|_| MachineError::InvalidTypeIndex(type_index))?;
        Ok(type_index)
    }
}

impl<M: Memory> Memory for Machine<M> {
    fn start_address(&self) -> u14 {
        self.memory.start_address()
    }

    fn stack_pointer_start(&self) -> u14 {
        self.memory.stack_pointer_start()
    }

    fn get_type(
        &self,
        index: crate::CalendarTypeIndex,
    ) -> Result<&CalendarTypeDescriptor, crate::MemoryError> {
        self.memory.get_type(index)
    }

    fn get_label(&self, index: u14) -> Result<crate::calendar::Label, crate::MemoryError> {
        self.memory.get_label(index)
    }

    fn read_rom_word(&self, index: u14) -> Result<u14, crate::MemoryError> {
        self.memory.read_rom_word(index)
    }

    fn read_ram_word(&self, address: u14) -> Result<u14, crate::MemoryError> {
        self.memory.read_ram_word(address)
    }

    fn read_ram_byte(&self, address: u14) -> Result<u7, crate::MemoryError> {
        self.memory.read_ram_byte(address)
    }

    fn write_ram_byte(&mut self, address: u14, value: u7) -> Result<(), crate::MemoryError> {
        self.memory.write_ram_byte(address, value)
    }

    fn read_ram_bytes(&self, start: u14, output: &mut [u7]) -> Result<(), crate::MemoryError> {
        self.memory.read_ram_bytes(start, output)
    }

    fn write_ram_bytes(&mut self, start: u14, values: &[u7]) -> Result<(), crate::MemoryError> {
        self.memory.write_ram_bytes(start, values)
    }

    fn clear_ram_range(&mut self, start: u14, count: usize) -> Result<(), crate::MemoryError> {
        self.memory.clear_ram_range(start, count)
    }

    fn clear_ram_bits(&mut self, start: u14, masks: &[u7]) -> Result<(), crate::MemoryError> {
        self.memory.clear_ram_bits(start, masks)
    }

    fn copy_ram_range(
        &mut self,
        source: u14,
        destination: u14,
        count: usize,
    ) -> Result<(), crate::MemoryError> {
        self.memory.copy_ram_range(source, destination, count)
    }
}

impl<M: Memory> crate::stack::Stack for Machine<M> {
    fn is_empty(&self) -> bool {
        self.stack_pointer == self.stack_pointer_start()
    }

    fn position(&self) -> u14 {
        self.stack_pointer
    }

    fn reserve(&self, encoded_len: u14) -> Result<u14, MachineError> {
        let top = usize::from(self.stack_pointer);
        let encoded_len = usize::from(encoded_len);
        let previous_header_gap = usize::from(!self.is_empty());
        let required = encoded_len
            .checked_add(previous_header_gap)
            .ok_or(MachineError::StackOverflow)?;
        if encoded_len == 0 || required > top {
            return Err(MachineError::StackOverflow);
        }
        let new_top = top - required;
        let destination = u14::try_from(new_top).map_err(|_| MachineError::StackOverflow)?;
        Ok(destination)
    }

    fn advance(&mut self, encoded_len: u14) -> Result<(), MachineError> {
        let next = usize::from(self.stack_pointer)
            .checked_add(usize::from(encoded_len))
            .ok_or(MachineError::StackOverflow)?;
        let end = usize::from(self.stack_pointer_start());
        let next = if next == end + 1 {
            end
        } else if next <= end {
            next
        } else {
            return Err(MachineError::StackOverflow);
        };
        self.stack_pointer = next as u14;
        Ok(())
    }

    fn push_bytes<C: CalendarType + ?Sized>(
        &mut self,
        address: u14,
        calendar_type: &C,
    ) -> Result<(), MachineError> {
        if calendar_type.value_span() == 0 {
            return Err(MachineError::InvalidValueSize);
        }
        let type_index = calendar_type.descriptor().type_index;
        self.push_bytes_with_type_index(address, type_index)
    }

    fn pop_bytes_into(
        &mut self,
        destination: u14,
        destination_type: CalendarTypeIndex,
        source_type_override: Option<CalendarTypeIndex>,
    ) -> Result<(), MachineError> {
        if self.is_empty() {
            return Err(MachineError::StackUnderflow);
        }
        let source = self.stack_pointer;
        let source_header = source.checked_sub(1).ok_or(MachineError::StackUnderflow)?;
        if let Some(source_type) = source_type_override {
            let top = usize::from(source);
            let stack_end = usize::from(self.stack_pointer_start());
            let available = stack_end.saturating_sub(top);
            if usize::from(
                self.get_type(source_type)
                    .map_err(MachineError::Memory)?
                    .value_span(),
            ) > available
            {
                return Err(MachineError::UnshelveAsTypeTooLargeForStack {
                    type_index: u14::from(source_type),
                });
            }
        }
        let encoded_len = (|| -> Result<usize, MachineError> {
            let source_type = match source_type_override {
                Some(source_type) => source_type,
                None => self
                    .read_ram_byte(source_header)
                    .map_err(MachineError::Memory)?,
            };
            let source_kind = *self
                .get_type(source_type)
                .map_err(|_| MachineError::InvalidTypeIndex(source_type))?;
            let destination_kind = *self
                .get_type(destination_type)
                .map_err(|_| MachineError::InvalidTypeIndex(destination_type))?;
            let source_len = self.type_span(source_type)?;
            if source_kind.is_composite() || destination_kind.is_composite() {
                if source_type != destination_type || !destination_kind.is_composite() {
                    return Err(MachineError::InvalidValueSize);
                }
                let destination_len = self.type_span(destination_type)?;
                if source_len != destination_len {
                    return Err(MachineError::InvalidValueSize);
                }
                self.copy_ram_range(source, destination, destination_len)
                    .map_err(MachineError::Memory)?;
                return Ok(source_len + 1);
            }
            if source_kind == destination_kind {
                self.copy_ram_range(source, destination, source_len)
                    .map_err(MachineError::Memory)?;
                return Ok(source_len + 1);
            }
            let source_payload = source;
            let primitive_type =
                <PrimitiveType as TryFrom<CalendarTypeDescriptor>>::try_from(source_kind)
                    .map_err(|_| MachineError::InvalidValueSize)?;
            let primitive = primitive_type.decode_value_from(self, source_payload)?;
            let converted = self.cast_primitive_to_type(primitive, destination_kind)?;
            converted.encode_value_to(self, destination)?;
            Ok(source_len + 1)
        })()?;
        self.advance(u14::try_from(encoded_len).map_err(|_| MachineError::StackOverflow)?)
    }

    fn pop_bytes(&mut self, address: u14) -> Result<CalendarTypeDescriptor, MachineError> {
        if self.is_empty() {
            return Err(MachineError::StackUnderflow);
        }

        let type_index = self.stack_value_type_index()?;
        let descriptor = *self.get_type(type_index).map_err(MachineError::Memory)?;
        let value_span = usize::from(descriptor.value_span());
        if value_span == 0 {
            return Err(MachineError::InvalidValueSize);
        }

        self.copy_ram_range(self.stack_pointer, address, value_span)
            .map_err(MachineError::Memory)?;
        self.advance(descriptor.type_span())?;
        Ok(descriptor)
    }

    fn pop_discard(&mut self) -> Result<CalendarTypeDescriptor, MachineError> {
        let descriptor = self.peek_type()?.ok_or(MachineError::StackUnderflow)?;
        self.advance(descriptor.type_span())?;
        Ok(descriptor)
    }

    fn push_primitive<V: CalendarPrimitiveValue>(
        &mut self,
        value: impl Into<V::Scalar>,
    ) -> Result<(), MachineError> {
        let value: V::Scalar = value.into();
        let span = <V::Type as CalendarPrimitiveType<V::Scalar>>::TYPE_SPAN;
        if span == 0 {
            return Err(MachineError::InvalidValueSize);
        }
        let destination = self.reserve(span)?;
        let payload = destination.checked_add(1).ok_or(MachineError::Runtime)?;
        self.write_primitive_with_type::<V>(payload, value)?;
        self.stack_pointer = payload;
        Ok(())
    }

    fn peek_type(&self) -> Result<Option<CalendarTypeDescriptor>, MachineError> {
        if self.is_empty() {
            return Ok(None);
        }
        let type_index = self.read_type(self.stack_pointer)?;
        let descriptor = *self
            .get_type(type_index)
            .map_err(|_| MachineError::InvalidTypeIndex(type_index))?;
        Ok(Some(descriptor))
    }

    fn push_value<V: CalendarValue>(&mut self, value: &V) -> Result<(), MachineError> {
        let kind = *value.calendar_type().descriptor();
        let span = kind.type_span();
        if span == 0 {
            return Err(MachineError::InvalidValueSize);
        }
        let destination = self.reserve(span)?;
        let payload = destination.checked_add(1).ok_or(MachineError::Runtime)?;
        self.write_value_with_type(payload, value)?;
        self.stack_pointer = payload;
        Ok(())
    }

    fn pop_value<T: crate::types::DecodeCalendarValue>(
        &mut self,
    ) -> Result<T::Value, MachineError> {
        let value = self.peek_value::<T>()?;
        let span = value.calendar_type().type_span();
        self.advance(span)?;
        Ok(value)
    }

    fn peek_value<T: crate::types::DecodeCalendarValue>(
        &mut self,
    ) -> Result<T::Value, MachineError> {
        if self.is_empty() {
            return Err(MachineError::StackUnderflow);
        }
        self.read_value_with_type::<T>(self.stack_pointer)
    }

    fn pop_primitive<V: CalendarPrimitiveValue>(&mut self) -> Result<V::Scalar, MachineError> {
        let value = self.peek_primitive::<V>()?;
        self.advance(<V::Type as CalendarPrimitiveType<V::Scalar>>::TYPE_SPAN)?;
        Ok(value)
    }

    fn peek_primitive<V: CalendarPrimitiveValue>(&mut self) -> Result<V::Scalar, MachineError> {
        if self.is_empty() {
            return Err(MachineError::StackUnderflow);
        }
        self.read_value_with_type::<V::Type>(self.stack_pointer)
            .map(Into::into)
    }

    fn pop_numeric(&mut self) -> Result<crate::Numeric, MachineError> {
        self.pop_value::<crate::types::NumericType>()
    }

    fn peek_numeric(&mut self) -> Result<crate::Numeric, MachineError> {
        self.peek_value::<crate::types::NumericType>()
    }
}

impl<M: Memory> ReturnStack for Machine<M> {
    fn frames(&self) -> &[ReturnFrame] {
        &self.return_stack[..self.return_stack_len]
    }

    fn size(&self) -> usize {
        self.return_stack_len
    }

    fn push_frame(&mut self, frame: ReturnFrame) -> Result<(), MachineError> {
        if self.return_stack_len == RETURN_STACK_CAPACITY {
            return Err(MachineError::StackOverflow);
        }
        self.return_stack[self.return_stack_len] = frame;
        self.return_stack_len += 1;
        Ok(())
    }

    fn pop_frame(&mut self) -> Option<ReturnFrame> {
        if self.return_stack_len == 0 {
            return None;
        }
        self.return_stack_len -= 1;
        Some(self.return_stack[self.return_stack_len])
    }
}

impl<M: Memory> Machine<M> {
    fn recur(&mut self, value: Primitive) -> Result<(), MachineError> {
        let value = self.cast_to_data_type(value)?;
        let current = self.read_data_primitive()?;
        let product = current * value;
        self.write_value(self.data_pointer, &product)
    }
    fn recur_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        let factor = self.read_operand(&source)?;
        self.recur(factor)
    }
    fn settle(&mut self) -> Result<(), MachineError> {
        let value = u14::from(self.read_data_primitive()?);
        let width = self.int_width();
        let signed = signed_by_width(value, width);
        let result = (signed.unsigned_abs() as u14) & mask_for_width(width);
        self.store_book_result(result)
    }
    fn settle_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        let value = u14::from(self.read_operand(&source)?);
        let width = self.int_width();
        let result = (signed_by_width(value, width).unsigned_abs() as u14) & mask_for_width(width);
        self.store_book_result(result)
    }
    fn compare_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let src = self.resolve_target(address)?;
        let kind = src.label_kind;
        let value = NumericType::try_from(kind)?.decode_value_from(self, src.day)?;
        self.compare_value = value;
        Ok(())
    }

    fn branch_condition_taken(&self, condition: BranchCondition) -> Result<bool, MachineError> {
        use BranchCondition::*;
        if condition == Always {
            return Ok(true);
        }
        // The data pointer addresses the value payload directly. In arrays,
        // elements do not carry their own type-index byte, so decode using
        // the type already selected by `on` instead of reading a serialized
        // value header from the preceding byte.
        let lhs =
            NumericType::try_from(self.data_type())?.decode_value_from(self, self.data_pointer)?;
        match condition {
            CompareTrue => return Ok(u14::from(Primitive::from(lhs)) != 0),
            CompareFalse => return Ok(u14::from(Primitive::from(lhs)) == 0),
            CompareExpr => {
                return Err(MachineError::InvalidInstructionEncoding);
            }
            _ => {}
        }
        let (rhs, relation) = match condition {
            CompareEq | CompareNe | CompareLt | CompareGt | CompareLe | CompareGe => {
                (self.compare_value, condition)
            }
            CompareTrue | CompareFalse => unreachable!(),
            CompareExpr => unreachable!("expression conditions use the program operand"),
            Always => unreachable!(),
        };
        Ok(match relation {
            CompareEq => lhs == rhs,
            CompareNe => lhs != rhs,
            CompareLt => lhs < rhs,
            CompareGt => lhs > rhs,
            CompareLe => lhs <= rhs,
            CompareGe => lhs >= rhs,
            _ => unreachable!(),
        })
    }

    fn branch_expression_taken(
        &mut self,
        expression: BranchExpression,
        branch_record_target: Option<Resolved>,
    ) -> Result<bool, MachineError> {
        let (relation, immediate, label, record_field) = match expression {
            BranchExpression::Equal(value) => {
                (BranchCondition::CompareEq, Some(value), None, false)
            }
            BranchExpression::NotEqual(value) => {
                (BranchCondition::CompareNe, Some(value), None, false)
            }
            BranchExpression::Less(value) => (BranchCondition::CompareLt, Some(value), None, false),
            BranchExpression::Greater(value) => {
                (BranchCondition::CompareGt, Some(value), None, false)
            }
            BranchExpression::LessEqual(value) => {
                (BranchCondition::CompareLe, Some(value), None, false)
            }
            BranchExpression::GreaterEqual(value) => {
                (BranchCondition::CompareGe, Some(value), None, false)
            }
            BranchExpression::EqualLabel(base) => {
                (BranchCondition::CompareEq, None, Some(base), false)
            }
            BranchExpression::NotEqualLabel(base) => {
                (BranchCondition::CompareNe, None, Some(base), false)
            }
            BranchExpression::LessLabel(base) => {
                (BranchCondition::CompareLt, None, Some(base), false)
            }
            BranchExpression::GreaterLabel(base) => {
                (BranchCondition::CompareGt, None, Some(base), false)
            }
            BranchExpression::LessEqualLabel(base) => {
                (BranchCondition::CompareLe, None, Some(base), false)
            }
            BranchExpression::GreaterEqualLabel(base) => {
                (BranchCondition::CompareGe, None, Some(base), false)
            }
            BranchExpression::EqualRecordField(base) => {
                (BranchCondition::CompareEq, None, Some(base), true)
            }
            BranchExpression::NotEqualRecordField(base) => {
                (BranchCondition::CompareNe, None, Some(base), true)
            }
            BranchExpression::LessRecordField(base) => {
                (BranchCondition::CompareLt, None, Some(base), true)
            }
            BranchExpression::GreaterRecordField(base) => {
                (BranchCondition::CompareGt, None, Some(base), true)
            }
            BranchExpression::LessEqualRecordField(base) => {
                (BranchCondition::CompareLe, None, Some(base), true)
            }
            BranchExpression::GreaterEqualRecordField(base) => {
                (BranchCondition::CompareGe, None, Some(base), true)
            }
        };
        let lhs =
            NumericType::try_from(self.data_type())?.decode_value_from(self, self.data_pointer)?;
        let rhs = if let Some(immediate) = immediate {
            immediate
        } else {
            let base = label.expect("label expression has a label operand");
            let target = if record_field {
                branch_record_target.ok_or(MachineError::InvalidInstructionEncoding)?
            } else {
                self.resolve_target(base)?
            };
            if target.reference {
                Numeric::from(target.day)
            } else if let Some(value) = target.resolved_value {
                value
            } else {
                Numeric::from(self.read_operand(&target)?)
            }
        };
        // An expression branch is also a comparison instruction: save its
        // resolved, typed RHS even when the condition is false. A following
        // handoff/consult without an expression then reuses this comparison.
        self.compare_value = rhs;
        Ok(match relation {
            BranchCondition::CompareEq => lhs == rhs,
            BranchCondition::CompareNe => lhs != rhs,
            BranchCondition::CompareLt => lhs < rhs,
            BranchCondition::CompareGt => lhs > rhs,
            BranchCondition::CompareLe => lhs <= rhs,
            BranchCondition::CompareGe => lhs >= rhs,
            _ => unreachable!(),
        })
    }

    fn free_mask(&mut self, mask: Primitive) -> Result<(), MachineError> {
        let kind = self.data_type();
        let width = kind
            .width_bits()
            .ok_or(MachineError::ExpectedTypeCategory {
                expected: "a numeric type",
                actual_type: kind,
            })?;
        let mask = u14::from(mask) & mask_for_width(width);
        let digits = [mask as u7 & 0x7f, (mask >> 7) as u7 & 0x7f];
        let byte_count = usize::from(kind.value_span());
        if byte_count == 0 || byte_count > digits.len() {
            return Err(MachineError::InvalidValueSize);
        }
        self.clear_ram_bits(self.data_pointer, &digits[..byte_count])
            .map_err(MachineError::Memory)
    }
    fn free_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let src = self.resolve_target(address)?;
        let span = self.type_span(src.type_index)?;
        self.clear_ram_range(src.day, span)
            .map_err(MachineError::Memory)
    }

    fn shelve_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let kind = target.label_kind;
        if target.reference {
            let value = Ptr::new(
                <PtrType as TryFrom<CalendarTypeDescriptor>>::try_from(kind)?,
                target.day,
            );
            return self.push_value(&value);
        }
        self.push_bytes_with_type_index(target.day, target.type_index)
    }
    fn unshelve_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let destination_kind = target.label_kind;
        let destination_type = target.type_index;
        if self.peek_type()?.as_ref() == Some(&destination_kind) {
            self.pop_bytes(target.day)?;
            return Ok(());
        }
        self.pop_bytes_into(target.day, destination_type, None)
    }

    fn unshelve_as_type_index(&mut self, source_type: u14) -> Result<(), MachineError> {
        let destination_type = self.data_type_index();
        let source_type = CalendarTypeIndex::try_from(source_type).map_err(|_| {
            MachineError::UnshelveAsTypeTooLargeForStack {
                type_index: source_type,
            }
        })?;
        self.pop_bytes_into(self.data_pointer, destination_type, Some(source_type))
    }
    fn unshelve_as_type_value(&mut self, source: &Resolved) -> Result<(), MachineError> {
        let type_kind = source.label_kind;
        if !type_kind.is_type() {
            return Err(MachineError::ExpectedTypeCategory {
                expected: "a type descriptor",
                actual_type: type_kind,
            });
        }
        let source_type = TypeType::try_from(type_kind)?
            .decode_value_from(self, source.day)?
            .value;
        self.unshelve_as_type_index(source_type)
    }
    fn shift_events_from_addr(
        &mut self,
        address: LabelBase,
        roll: bool,
    ) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let value = self.read_operand(&target)?;
        self.shift_events_hours(value, roll)
    }

    fn execute_record_field(
        &mut self,
        slot: RuntimeInstruction,
        here: u14,
        cursor: &mut usize,
    ) -> Result<(), MachineError> {
        let opcode = slot.bytecode;
        let base = slot.label_base().expect("record opcode has base operand");
        let source = self.record_path_target(base.get(), cursor)?;

        if slot.has_branch_expression {
            let expression = read_branch_expression(self, cursor)
                .ok_or(MachineError::InvalidInstructionEncoding)?;
            let branch_record_target = if expression.has_record_field() {
                let base = expression
                    .record_field_base()
                    .ok_or(MachineError::InvalidInstructionEncoding)?;
                Some(self.record_path_target(base.get(), cursor)?)
            } else {
                None
            };
            self.set_next_instruction_pointer(*cursor)?;
            if !self.branch_expression_taken(expression, branch_record_target)? {
                self.commit();
                return Ok(());
            }
            let consult = matches!(opcode, Bytecode::Consult(kind) if kind.condition() == BranchCondition::CompareExpr);
            self.run_control_transfer_target(source, BranchCond::Always, consult, here)?;
            return Ok(());
        }
        self.set_next_instruction_pointer(*cursor)?;
        if let Some((condition, consult)) = slot.branch_info {
            let branch = if condition == BranchCondition::Always {
                BranchCond::Always
            } else {
                BranchCond::If(condition)
            };
            self.run_control_transfer_target(source, branch, consult, here)?;
            return Ok(());
        }

        use Bytecode as B;
        match opcode {
            B::OnExtended(ExtendedArgKind::RecordField) => self.aim_data_pointer(&source)?,
            B::IncExtended(ExtendedArgKind::RecordField)
            | B::DecExtended(ExtendedArgKind::RecordField) => {
                let old = PrimitiveType::try_from(source.label_kind)?
                    .decode_value_from(self, source.day)?;
                let one = self.cast_primitive_to_type(
                    Primitive::from(Numeric::from(1u16)),
                    *old.calendar_type().descriptor(),
                )?;
                let next = if matches!(opcode, B::IncExtended(ExtendedArgKind::RecordField)) {
                    old + one
                } else {
                    old - one
                };
                self.write_value(source.day, &next)?;
            }
            B::BookExtended(ExtendedArgKind::RecordField) => {
                if source.resolved_value.is_some() {
                    self.store_book_result(u14::from(self.read_operand(&source)?))?;
                } else if source.reference {
                    let kind = self.data_type();
                    let span = self.type_span(self.data_type_index())?;
                    self.clear_ram_range(self.data_pointer, span)
                        .map_err(MachineError::Memory)?;
                    let value = self
                        .cast_primitive_to_type(Primitive::from(Numeric::from(source.day)), kind)?;
                    self.write_value(self.data_pointer, &value)?;
                } else {
                    self.transfer_targets(source, false)?;
                }
            }
            B::BookNotExtended(ExtendedArgKind::RecordField)
            | B::BookFlipExtended(ExtendedArgKind::RecordField) => {
                let value = self.read_operand(&source)?;
                if matches!(opcode, B::BookNotExtended(ExtendedArgKind::RecordField)) {
                    self.book_not(value)?;
                } else {
                    self.book_flip(value)?;
                }
            }
            B::FreeExtended(ExtendedArgKind::RecordField) => {
                self.free_mask(self.read_operand(&source)?)?
            }
            B::Merge(kind) if kind.is_record_field() => {
                let mode = match kind.mode() {
                    MergeMode::Or => CombineOp::Union,
                    MergeMode::Xor => CombineOp::Xor,
                    MergeMode::And => CombineOp::Intersect,
                };
                self.combine_targets(mode, source)?;
            }
            B::SwapExtended(ExtendedArgKind::RecordField) => self.swap_targets(source)?,
            B::OverbookExtended(ExtendedArgKind::RecordField)
            | B::UnderbookExtended(ExtendedArgKind::RecordField) => self.arith_book(
                self.read_operand(&source)?,
                matches!(opcode, B::OverbookExtended(ExtendedArgKind::RecordField)),
            )?,
            B::RecurExtended(ExtendedArgKind::RecordField) => {
                self.recur(self.read_operand(&source)?)?
            }
            B::SettleExtended(ExtendedArgKind::RecordField) => {
                let value = u14::from(self.read_operand(&source)?);
                let result = (signed_by_width(value, self.int_width()).unsigned_abs() as u14)
                    & mask_for_width(self.int_width());
                self.store_book_result(result)?;
            }
            B::ShiftExtended(ExtendedArgKind::RecordField)
            | B::ShiftRollExtended(ExtendedArgKind::RecordField) => {
                self.shift_events_hours(
                    self.read_operand(&source)?,
                    matches!(opcode, B::ShiftRollExtended(ExtendedArgKind::RecordField)),
                )?;
            }
            B::CompareExtended(ExtendedArgKind::RecordField) => {
                self.compare_value = if source.reference {
                    Numeric::from(source.day)
                } else if let Some(value) = source.resolved_value {
                    value
                } else {
                    Numeric::from(self.read_operand(&source)?)
                };
            }
            B::ShelveExtended(ExtendedArgKind::RecordField) => {
                if source.resolved_value.is_some() {
                    self.push_value(&source.resolved_value.expect("checked above"))?;
                    self.commit();
                    return Ok(());
                }
                let kind = source.label_kind;
                if source.reference {
                    let value = <PrimitiveType as TryFrom<CalendarTypeDescriptor>>::try_from(kind)?
                        .from_raw(source.day)?;
                    self.push_value(&value)?;
                } else {
                    self.push_bytes_with_type_index(source.day, source.type_index)?;
                }
            }
            B::UnshelveExtended(ExtendedArgKind::RecordField) => {
                self.pop_bytes_into(source.day, source.type_index, None)?;
            }
            B::UnshelveAsExtended(ExtendedArgKind::RecordField) => {
                self.unshelve_as_type_value(&source)?;
            }
            B::DispatchExtended(_) => {
                let id = self.read_dispatch_id(&source)?;
                self.execute_syscall_arguments(cursor)?;
                self.dispatch_syscall(id)?;
                return Ok(());
            }
            _ => {
                return Err(MachineError::InvalidInstructionEncoding);
            }
        }
        self.commit();
        Ok(())
    }

    fn dispatch_syscall(&mut self, id: u14) -> Result<(), MachineError> {
        self.status = MachineStatus::DispatchRequired(id);
        Ok(())
    }

    fn execute_syscall_arguments(&mut self, cursor: &mut usize) -> Result<(), MachineError> {
        use Bytecode as B;
        let call_site = self.instruction_pointer;
        loop {
            let argument = read_runtime_instruction(self, cursor)?;
            if argument.bytecode.opcode_id() == 0 {
                self.set_next_instruction_pointer(*cursor)?;
                break;
            }
            if !matches!(
                argument.bytecode,
                B::ShelveChar(_)
                    | B::ShelveBool(_)
                    | B::ShelveU7(_)
                    | B::ShelveI7(_)
                    | B::ShelveData
                    | B::ShelveImmediate(_)
                    | B::ShelveLabel(_)
                    | B::ShelveExtended(ExtendedArgKind::RecordField)
            ) {
                return Err(MachineError::InvalidInstructionEncoding);
            }
            self.set_next_instruction_pointer(*cursor)?;
            self.execute_inner(argument, call_site, cursor)?;
            self.instruction_pointer = call_site;
        }
        Ok(())
    }

    fn execute_inner(
        &mut self,
        slot: RuntimeInstruction,
        here: u14,
        cursor: &mut usize,
    ) -> Result<(), MachineError> {
        use Bytecode as B;
        let mut opcode = slot.bytecode;
        let kind = slot.extended_kind;
        let operand = slot.operand;
        if kind == Some(ExtendedArgKind::RecordField) {
            return self.execute_record_field(slot, here, cursor);
        }

        if slot.has_branch_expression {
            let expression = read_branch_expression(self, cursor)
                .ok_or(MachineError::InvalidInstructionEncoding)?;
            let branch_record_target = if expression.has_record_field() {
                let base = expression
                    .record_field_base()
                    .ok_or(MachineError::InvalidInstructionEncoding)?;
                Some(self.record_path_target(base.get(), cursor)?)
            } else {
                None
            };
            self.set_next_instruction_pointer(*cursor)?;
            if !self.branch_expression_taken(expression, branch_record_target)? {
                self.commit();
                return Ok(());
            }
            if matches!(
                opcode,
                B::Halt(BranchCondition::CompareExpr) | B::Return(BranchCondition::CompareExpr)
            ) {
                // The expression was evaluated above and stored in the
                // compare register. Let the normal return/halt arm perform
                // its action unconditionally when it succeeded.
                opcode = if opcode.is_halt() {
                    B::Halt(BranchCondition::Always)
                } else {
                    B::Return(BranchCondition::Always)
                };
            } else {
                let target =
                    self.resolve_target(slot.label_base().expect("expression branch has label"))?;
                let consult = matches!(opcode, B::Consult(kind) if kind.condition() == BranchCondition::CompareExpr);
                self.run_control_transfer_target(target, BranchCond::Always, consult, here)?;
                return Ok(());
            }
        }
        if let Some((condition, consult)) = slot.branch_info {
            let target = self.resolve_target(slot.label_base().expect("branch has label"))?;
            let branch = if condition == BranchCondition::Always {
                BranchCond::Always
            } else {
                BranchCond::If(condition)
            };
            self.run_control_transfer_target(target, branch, consult, here)?;
            return Ok(());
        }

        if slot.immediate_kind == Some(ImmediateArgKind::Label) {
            let base = slot.label_base().expect("label opcode has operand");
            match opcode {
                B::OnImmediate(ImmediateArgKind::Label) | B::OnLabel(_) => {
                    let target = self.resolve_target(base)?;
                    self.aim_data_pointer(&target)?;
                }
                B::IncImmediate(ImmediateArgKind::Label) | B::IncLabel(_) => {
                    self.inc_from_addr(base)?
                }
                B::DecImmediate(ImmediateArgKind::Label) | B::DecLabel(_) => {
                    self.dec_from_addr(base)?
                }
                B::ShelveImmediate(ImmediateArgKind::Label) | B::ShelveLabel(_) => {
                    self.shelve_from_addr(base)?
                }
                B::UnshelveImmediate(ImmediateArgKind::Label) | B::UnshelveLabel(_) => {
                    self.unshelve_from_addr(base)?
                }
                B::UnshelveAsImmediate(ImmediateArgKind::Label) | B::UnshelveAsLabel(_) => {
                    let target = self.resolve_target(base)?;
                    self.unshelve_as_type_value(&target)?;
                }
                B::BookImmediate(ImmediateArgKind::Label) | B::BookLabel(_) => {
                    self.transfer(base, false)?
                }
                B::BookNotImmediate(ImmediateArgKind::Label)
                | B::BookFlipImmediate(ImmediateArgKind::Label)
                | B::BookNotLabel(_)
                | B::BookFlipLabel(_) => {
                    let target = self.resolve_target(base)?;
                    let v = self.read_operand(&target)?;
                    if matches!(
                        opcode,
                        B::BookNotImmediate(ImmediateArgKind::Label) | B::BookNotLabel(_)
                    ) {
                        self.book_not(v)?
                    } else {
                        self.book_flip(v)?
                    }
                }
                B::FreeImmediate(ImmediateArgKind::Label) | B::FreeLabel(_) => {
                    self.free_from_addr(base)?
                }
                B::Merge(kind) if kind.immediate_kind() == Some(ImmediateArgKind::Label) => {
                    let mode = match kind.mode() {
                        MergeMode::Or => CombineOp::Union,
                        MergeMode::Xor => CombineOp::Xor,
                        MergeMode::And => CombineOp::Intersect,
                    };
                    self.combine(mode, base)?;
                }
                B::SwapImmediate(ImmediateArgKind::Label) | B::SwapLabel(_) => self.swap(base)?,
                B::OverbookImmediate(ImmediateArgKind::Label) | B::OverbookLabel(_) => {
                    self.arith_book_from_addr(base, true)?
                }
                B::UnderbookImmediate(ImmediateArgKind::Label) | B::UnderbookLabel(_) => {
                    self.arith_book_from_addr(base, false)?
                }
                B::RecurImmediate(ImmediateArgKind::Label) | B::RecurLabel(_) => {
                    self.recur_from_addr(base)?
                }
                B::SettleImmediate(ImmediateArgKind::Label) | B::SettleLabel(_) => {
                    self.settle_from_addr(base)?
                }
                B::ShiftImmediate(ImmediateArgKind::Label)
                | B::ShiftRollImmediate(ImmediateArgKind::Label)
                | B::ShiftLabel(_)
                | B::ShiftRollLabel(_) => self.shift_events_from_addr(
                    base,
                    matches!(
                        opcode,
                        B::ShiftRollImmediate(ImmediateArgKind::Label) | B::ShiftRollLabel(_)
                    ),
                )?,
                B::CompareImmediate(ImmediateArgKind::Label) | B::CompareLabel(_) => {
                    self.compare_from_addr(base)?
                }
                _ => {
                    return Err(MachineError::InvalidInstructionEncoding);
                }
            }
            self.commit();
            return Ok(());
        }

        match opcode {
            op if op.branch_condition().is_some() => {
                let cond = op.branch_condition().expect("checked above");
                if self.branch_condition_taken(cond)? {
                    if op.is_halt() {
                        self.halt();
                    } else {
                        if self.return_stack_len == 0 {
                            self.pending_task_root_return = true;
                            self.status = MachineStatus::TaskRootReturnRequired;
                            return Ok(());
                        }
                        let frame = self
                            .pop_frame()
                            .ok_or_else(|| MachineError::StackUnderflow)?;
                        self.compare_value = frame.compare_value;
                        self.data_pointer = frame.data_pointer;
                        self.restore_data_pointer_type(frame.data_pointer_type);
                        self.commit_pc(frame.instruction_pointer);
                    }
                } else {
                    self.commit();
                }
            }
            B::BookData => {
                let d = self.data_pointer;
                self.or_ram_byte(d, 1).map_err(MachineError::Memory)?;
                self.commit();
            }
            B::BookNotData | B::BookFlipData => {
                let v = self.read_data_primitive()?;
                if matches!(opcode, B::BookNotData) {
                    self.book_not(v)?
                } else {
                    self.book_flip(v)?
                };
                self.commit();
            }
            B::Settle => {
                self.settle()?;
                self.commit();
            }
            B::ShelveData => {
                let address = self.data_pointer;
                let type_index = self.data_type_index();
                self.push_bytes_with_type_index(address, type_index)?;
                self.commit();
            }
            B::UnshelveData(discard) => {
                if discard {
                    self.pop_discard()?;
                } else {
                    let k = self.data_type_index();
                    self.pop_bytes_into(self.data_pointer, k, None)?;
                }
                self.commit();
            }
            B::UnshelveAsData => {
                let kind = self.data_type_index();
                self.pop_bytes_into(self.data_pointer, kind, Some(kind))?;
                self.commit();
            }
            B::DispatchSyscall(id) => {
                self.execute_syscall_arguments(cursor)?;
                return self.dispatch_syscall(u14::from(id));
            }
            B::DispatchImmediate(_) => {
                let id = operand.ok_or(MachineError::InvalidInstructionEncoding)?;
                self.execute_syscall_arguments(cursor)?;
                return self.dispatch_syscall(id);
            }
            B::DispatchLabel(_) => {
                let base = slot
                    .label_base()
                    .ok_or(MachineError::InvalidInstructionEncoding)?;
                let target = self.resolve_target(base)?;
                let id = self.read_dispatch_id(&target)?;
                self.execute_syscall_arguments(cursor)?;
                return self.dispatch_syscall(id);
            }
            _ => {
                let value = slot.immediate_value();
                let is_type_immediate = slot.immediate_kind == Some(ImmediateArgKind::Type);
                let raw = value
                    .map(|value| u14::from(Primitive::from(value)))
                    .or_else(|| if is_type_immediate { operand } else { None })
                    .unwrap_or(0);
                let value_type = value
                    .map(|value| *value.calendar_type().descriptor())
                    .or_else(|| is_type_immediate.then_some(CalendarTypeDescriptor::Type))
                    .unwrap_or(CalendarTypeDescriptor::U7);
                match opcode {
                    B::UnshelveImmediate(ImmediateArgKind::Type)
                    | B::UnshelveAsImmediate(ImmediateArgKind::Type) => {
                        self.unshelve_as_type_index(raw as u14)?;
                    }
                    B::BookChar(_)
                    | B::BookU7(_)
                    | B::BookI7(_)
                    | B::BookBool(_)
                    | B::BookImmediate(
                        ImmediateArgKind::U14
                        | ImmediateArgKind::Type
                        | ImmediateArgKind::I14
                        | ImmediateArgKind::F14,
                    ) => {
                        let dest = self.data_type();
                        let span = self.type_span(self.data_type_index())?;
                        self.clear_ram_range(self.data_pointer, span)
                            .map_err(MachineError::Memory)?;
                        let source_value = if let Some(value) = value {
                            Primitive::from(value)
                        } else {
                            PrimitiveType::try_from(value_type)?.from_raw(raw)?
                        };
                        let value = self.cast_primitive_to_type(source_value, dest)?;
                        self.write_value(self.data_pointer, &value)?;
                    }
                    B::BookNotChar(_)
                    | B::BookNotU7(_)
                    | B::BookNotI7(_)
                    | B::BookNotBool(_)
                    | B::BookNotImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.book_not(Primitive::from(
                        value.ok_or(MachineError::InvalidInstructionEncoding)?,
                    ))?,
                    B::BookFlipChar(_)
                    | B::BookFlipU7(_)
                    | B::BookFlipI7(_)
                    | B::BookFlipBool(_)
                    | B::BookFlipImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.book_flip(Primitive::from(
                        value.ok_or(MachineError::InvalidInstructionEncoding)?,
                    ))?,
                    B::FreeChar(v) => {
                        let mask = if v as u14 == crate::U14_MAX {
                            Primitive::from(Numeric::from(mask_for_width(self.int_width())))
                        } else {
                            Primitive::from(Numeric::from(v))
                        };
                        self.free_mask(mask)?;
                    }
                    B::FreeU7(_) => self.free_mask(Primitive::from(
                        value.ok_or(MachineError::InvalidInstructionEncoding)?,
                    ))?,
                    B::FreeBool(_) => self.free_mask(Primitive::from(
                        value.ok_or(MachineError::InvalidInstructionEncoding)?,
                    ))?,
                    B::FreeImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.free_mask(Primitive::from(
                        value.ok_or(MachineError::InvalidInstructionEncoding)?,
                    ))?,
                    B::Merge(kind)
                        if kind.immediate_kind() != Some(ImmediateArgKind::Label)
                            && !kind.is_record_field() =>
                    {
                        let rhs = self.cast_to_data_type(Primitive::from(
                            value.ok_or(MachineError::InvalidInstructionEncoding)?,
                        ))?;
                        let lhs = self.read_data_primitive()?;
                        let B::Merge(kind) = opcode else {
                            unreachable!()
                        };
                        let m = kind.mode();
                        let result = match m {
                            MergeMode::Or => lhs | rhs,
                            MergeMode::Xor => lhs ^ rhs,
                            MergeMode::And => lhs & rhs,
                        };
                        self.write_value(self.data_pointer, &result)?;
                    }
                    B::OverbookChar(_)
                    | B::OverbookU7(_)
                    | B::OverbookI7(_)
                    | B::OverbookBool(_)
                    | B::OverbookImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.arith_book(
                        Primitive::from(value.ok_or(MachineError::InvalidInstructionEncoding)?),
                        true,
                    )?,
                    B::UnderbookChar(_)
                    | B::UnderbookU7(_)
                    | B::UnderbookI7(_)
                    | B::UnderbookBool(_)
                    | B::UnderbookImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.arith_book(
                        Primitive::from(value.ok_or(MachineError::InvalidInstructionEncoding)?),
                        false,
                    )?,
                    B::RecurChar(_)
                    | B::RecurU7(_)
                    | B::RecurI7(_)
                    | B::RecurBool(_)
                    | B::RecurImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.recur(Primitive::from(
                        value.ok_or(MachineError::InvalidInstructionEncoding)?,
                    ))?,
                    B::ShiftChar(_)
                    | B::ShiftU7(_)
                    | B::ShiftI7(_)
                    | B::ShiftBool(_)
                    | B::ShiftImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    )
                    | B::ShiftRollChar(_)
                    | B::ShiftRollU7(_)
                    | B::ShiftRollI7(_)
                    | B::ShiftRollBool(_)
                    | B::ShiftRollImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.shift_events_hours(
                        self.cast_to_data_type(Primitive::from(
                            value.ok_or(MachineError::InvalidInstructionEncoding)?,
                        ))?,
                        matches!(
                            opcode,
                            B::ShiftRollChar(_)
                                | B::ShiftRollU7(_)
                                | B::ShiftRollI7(_)
                                | B::ShiftRollBool(_)
                                | B::ShiftRollImmediate(_)
                        ),
                    )?,
                    B::CompareChar(_)
                    | B::CompareU7(_)
                    | B::CompareI7(_)
                    | B::CompareBool(_)
                    | B::CompareImmediate(
                        ImmediateArgKind::U14
                        | ImmediateArgKind::Type
                        | ImmediateArgKind::I14
                        | ImmediateArgKind::F14,
                    ) => {
                        self.compare_value = match value {
                            Some(value) => value,
                            None => Numeric::from(
                                PrimitiveType::try_from(value_type)?.from_raw(raw as u14)?,
                            ),
                        };
                    }
                    B::ShelveChar(_)
                    | B::ShelveU7(_)
                    | B::ShelveI7(_)
                    | B::ShelveBool(_)
                    | B::ShelveImmediate(
                        ImmediateArgKind::U14
                        | ImmediateArgKind::Type
                        | ImmediateArgKind::I14
                        | ImmediateArgKind::F14,
                    ) => {
                        if let Some(value) = value {
                            self.push_value(&value)?;
                        } else if value_type.is_type() {
                            self.push_value(&crate::types::Type { value: raw as u14 })?;
                        } else {
                            return Err(MachineError::InvalidInstructionEncoding);
                        }
                    }
                    _ => {
                        return Err(MachineError::InvalidInstructionEncoding);
                    }
                }
                self.commit();
            }
        }
        let _ = operand;
        Ok(())
    }
}

/// Read and execute one instruction directly from the program at the current PC.
fn step_machine<M: Memory>(machine: &mut Machine<M>) {
    if !machine.is_running() {
        return;
    }
    let pc = machine.instruction_pointer;
    let opcode_word = match machine.read_rom_word(pc) {
        Ok(word) => word,
        // Falling off executable ROM is the implicit Halt Always at the end
        // of a program. Keep other backend errors visible to the caller.
        Err(MemoryError::OutOfRange { .. }) => {
            machine.status = MachineStatus::Halted;
            return;
        }
        Err(error) => {
            machine.status = MachineStatus::Error(MachineError::Memory(error));
            return;
        }
    };
    let mut cursor = usize::from(pc) + 1;
    let Some(bytecode) = Bytecode::from_opcode_word(opcode_word) else {
        machine.status = MachineStatus::Error(MachineError::InstructionMemoryEnded);
        return;
    };
    let mut slot = RuntimeInstruction::new(bytecode);
    let operand = if slot.has_operand() {
        let Some(operand) = read_program_word(machine, &mut cursor) else {
            machine.status = MachineStatus::Error(MachineError::InstructionMemoryEnded);
            return;
        };
        Some(operand)
    } else {
        None
    };
    slot.operand = operand;
    machine.steps = machine.steps.saturating_add(1);
    if let Err(error) = machine.set_next_instruction_pointer(cursor) {
        machine.status = MachineStatus::Error(error);
        return;
    }
    if let Err(error) = machine.execute_inner(slot, pc, &mut cursor) {
        machine.fail_at(pc, error);
    }
}

fn signed_by_width(value: u14, width: u8) -> i32 {
    let mask = mask_for_width(width);
    let value = value & mask;
    let sign = 1u16 << (width - 1);
    if value & sign == 0 {
        i32::from(value)
    } else {
        i32::from(decode_i14(value | (U14_MAX & !mask)))
    }
}

#[cfg(test)]
mod calendar_clear_tests {
    use super::*;
    use crate::{Calendar, Calendar32k};

    fn stack_test_calendar() -> Calendar32k {
        let mut calendar = Calendar32k::new();
        calendar
            .rom
            .set_type(3, crate::CalendarTypeDescriptor::U7.with_indices(3, 3))
            .unwrap();
        calendar
            .rom
            .set_type(5, crate::CalendarTypeDescriptor::U14.with_indices(5, 5))
            .unwrap();
        calendar
    }

    #[test]
    fn unshelve_as_uses_the_requested_stack_span() {
        let mut machine = Machine::from_bytecode_calendar(stack_test_calendar(), MachineOptions);
        machine
            .push_primitive::<crate::types::U14>(0x1234 as u14)
            .unwrap();
        let top = machine.stack_pointer;
        machine.pop_bytes_into(0, 3, Some(3)).unwrap();
        assert_eq!(machine.stack_pointer, top + 2);

        let mut machine = Machine::from_bytecode_calendar(stack_test_calendar(), MachineOptions);
        machine.push_primitive::<crate::types::U7>(5 as u7).unwrap();
        assert_eq!(
            machine.pop_bytes_into(0, 5, Some(5)),
            Err(MachineError::UnshelveAsTypeTooLargeForStack { type_index: 5 })
        );
        assert_eq!(
            {
                let mut message = String::new();
                let _ = crate::diagnostic::write_machine_error(
                    &mut message,
                    MachineError::UnshelveAsTypeTooLargeForStack { type_index: 5 },
                );
                message
            },
            "type index 5 is too large for the available stack in unshelve as"
        );

        let mut machine = Machine::from_bytecode_calendar(stack_test_calendar(), MachineOptions);
        machine.push_primitive::<crate::types::U7>(5 as u7).unwrap();
        machine
            .push_primitive::<crate::types::U14>(0x1234 as u14)
            .unwrap();
        machine.pop_bytes_into(0, 5, Some(5)).unwrap();
        assert_eq!(machine.read_ram_byte(machine.stack_pointer - 1).unwrap(), 3);
    }

    fn set_byte(calendar: &mut Calendar32k, address: usize, value: u8) {
        calendar.ram_bytes_mut()[address] = nineto5_core::u7::from(value & 0x7f);
    }

    fn get_byte(memory: &impl Memory, address: usize) -> u8 {
        memory.read_ram_byte(address as u14).unwrap()
    }

    #[test]
    fn whole_day_clear_matches_slotwise_clear() {
        // Include busy no-ops, authored instructions/source metadata, and
        // dormant code on a zero-byte day, which must remain untouched.
        let first = 10;
        for bits in 0..=127 {
            let mut original = Calendar32k::new();
            set_byte(&mut original, first, bits);
            set_byte(&mut original, first + 1, 127);
            set_byte(&mut original, first + 2, 1);
            let mut expected = original.clone();
            for day in first..first + 2 {
                set_byte(&mut expected, day, 0);
            }
            let mut machine = Machine::from_bytecode_calendar(original, MachineOptions);
            machine.clear_ram_range(first as u14, 2).unwrap();
            let original = machine.memory;
            for day in first..first + 3 {
                assert_eq!(get_byte(&original, day), get_byte(&expected, day));
            }
            assert_eq!(original.rom.program, expected.rom.program);
        }
    }

    #[test]
    fn clear_ram_range_clears_the_full_span() {
        let mut calendar = Calendar32k::new();
        let first = 10;
        set_byte(&mut calendar, first, 127);
        set_byte(&mut calendar, first + 1, 127);
        let mut machine = Machine::from_bytecode_calendar(calendar, MachineOptions);
        machine.clear_ram_range(first as u14, 2).unwrap();
        assert_eq!(get_byte(&machine.memory, first), 0);
        assert_eq!(get_byte(&machine.memory, first + 1), 0);
    }
}
