use crate::bytecode::{
    branch_expression_operand_words, decode_branch_expression, decode_record_path_step,
    decode_record_path_type, BranchCondition, BranchExpression, LabelBase, MergeMode,
    RecordPathStep, WordArgKind,
};
use crate::bytecode::{Bytecode, ExtendedArgKind};
use crate::memory::MemoryError;
use crate::return_stack::{ReturnStack, ReturnStackArray};
use crate::stack::Stack;
use crate::types::{
    CalendarPrimitiveType, CalendarPrimitiveValue, CalendarType, CalendarTypeTag, CalendarValue,
    DecodeCalendarValue, Numeric, NumericType, Primitive, PrimitiveType, Ptr, PtrType, TypeType,
};
use crate::{CalendarTypeDescriptor, CalendarTypeIndex, Memory, TypedMemory};
#[cfg(test)]
use alloc::string::String;
use nineto5_core::{decode_i14, f14, u14, u7, CalendarDay, DataPointer, U14_MAX};

pub use crate::error::{HostError, MachineError, MachineStatus};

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
    word_kind: Option<WordArgKind>,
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
            word_kind: bytecode.word_kind(),
            extended_kind: bytecode.extended_kind(),
            small_label_index: bytecode.small_label_index(),
            branch_info: bytecode.branch_info(),
            has_branch_expression: bytecode.has_branch_expression(),
        }
    }

    fn has_operand(self) -> bool {
        self.bytecode.has_operand()
            || self.extended_kind.is_some()
            || self.word_kind.is_some() && self.small_label_index.is_none()
    }

    fn label_base(self) -> Option<LabelBase> {
        if matches!(self.bytecode, Bytecode::DispatchExtended(_)) {
            return self.operand.map(LabelBase::from_fields);
        }
        if let Some(index) = self.small_label_index {
            return Some(LabelBase::new(u14::from(index)));
        }
        matches!(
            self.extended_kind,
            Some(ExtendedArgKind::Label | ExtendedArgKind::RecordField)
        )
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
        if let Bytecode::Merge(kind) = self.bytecode {
            return kind.numeric_value(raw);
        }
        match self.word_kind? {
            WordArgKind::U14 => Some(Numeric::U14(crate::types::U14 { value: raw })),
            WordArgKind::Type => None,
            WordArgKind::I14 => Some(Numeric::I14(crate::types::I14 {
                value: decode_i14(raw),
            })),
            WordArgKind::F14 => Some(Numeric::F14(crate::types::F14 {
                value: f14::from_bits(raw),
            })),
        }
    }
}

fn mask_for_width(width: u8) -> u14 {
    ((1u16 << width) - 1) as u14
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

/// State a frame must preserve while a nested call is running. Hosts may add
/// their own data to a frame, but these accessors are required by the machine.
/// `Any` lets host-side syscall adapters inspect optional host-specific frame
/// state without adding device concepts to the language runtime.
pub trait ReturnFrame: Clone + Default + core::any::Any {
    fn instruction_pointer(&self) -> u14;
    fn set_instruction_pointer(&mut self, value: u14);

    fn next_instruction_pointer(&self) -> u14;
    fn set_next_instruction_pointer(&mut self, value: u14);

    fn call_site(&self) -> u14;
    fn set_call_site(&mut self, value: u14);

    fn compare_value(&self) -> Numeric;
    fn set_compare_value(&mut self, value: Numeric);

    fn data_pointer(&self) -> DataPointer;
    fn set_data_pointer(&mut self, value: DataPointer);

    fn data_pointer_type(&self) -> CalendarTypeDescriptor;
    fn set_data_pointer_type(&mut self, value: CalendarTypeDescriptor);
}

/// Built-in return frame used by default by [`Machine`].
#[derive(Debug, Clone, Copy)]
pub struct DefaultReturnFrame {
    instruction_pointer: u14,
    next_instruction_pointer: u14,
    call_site: u14,
    compare_value: Numeric,
    data_pointer: DataPointer,
    data_pointer_type: CalendarTypeDescriptor,
}

impl Default for DefaultReturnFrame {
    fn default() -> Self {
        Self {
            instruction_pointer: 0,
            next_instruction_pointer: 0,
            call_site: 0,
            compare_value: Numeric::U7(crate::types::U7 { value: 0 }),
            data_pointer: 0,
            data_pointer_type: CalendarTypeDescriptor::U7,
        }
    }
}

impl ReturnFrame for DefaultReturnFrame {
    fn instruction_pointer(&self) -> u14 {
        self.instruction_pointer
    }
    fn set_instruction_pointer(&mut self, value: u14) {
        self.instruction_pointer = value;
    }
    fn next_instruction_pointer(&self) -> u14 {
        self.next_instruction_pointer
    }
    fn set_next_instruction_pointer(&mut self, value: u14) {
        self.next_instruction_pointer = value;
    }
    fn call_site(&self) -> u14 {
        self.call_site
    }
    fn set_call_site(&mut self, value: u14) {
        self.call_site = value;
    }
    fn compare_value(&self) -> Numeric {
        self.compare_value
    }
    fn set_compare_value(&mut self, value: Numeric) {
        self.compare_value = value;
    }
    fn data_pointer(&self) -> DataPointer {
        self.data_pointer
    }
    fn set_data_pointer(&mut self, value: DataPointer) {
        self.data_pointer = value;
    }
    fn data_pointer_type(&self) -> CalendarTypeDescriptor {
        self.data_pointer_type
    }
    fn set_data_pointer_type(&mut self, value: CalendarTypeDescriptor) {
        self.data_pointer_type = value;
    }
}

/// Maximum number of nested calls supported by the machine.
pub const RETURN_STACK_CAPACITY: usize = 128;

/// Portable bytecode machine. Program and data storage are provided by `M`,
/// and host effects are handled through the syscall interface.
pub struct Machine<
    M: Memory,
    F: ReturnFrame = DefaultReturnFrame,
    S: ReturnStack<F> = ReturnStackArray<F, RETURN_STACK_CAPACITY>,
    E: HostError = core::convert::Infallible,
> {
    /// Kept private so callers interact with the backend through `Machine`'s
    /// `Memory` implementation.
    memory: M,
    pub status: MachineStatus<E>,
    #[cfg(feature = "source-map")]
    pub steps: u64,
    pub blocked: bool,
    /// Small reserved message buffer so malformed bytecode can be reported
    /// even when decoding has nearly exhausted the allocator.
    pending_task_root_return: bool,
    /// Active execution state. Calls save a clone of this frame on the return
    /// stack, so state shared by active execution and return frames lives here
    /// only once.
    pub frame: F,
    /// Payload address of the top value on the downward-growing stack.
    /// `stack_pointer_start()` is the empty-stack boundary.
    pub stack_pointer: CalendarDay,
    /// Return-frame storage, restored by return instructions.
    pub return_stack: S,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MachineOptions;

fn initial_frame<F: ReturnFrame>(instruction_pointer: u14) -> F {
    let mut frame = F::default();
    frame.set_instruction_pointer(instruction_pointer);
    frame.set_next_instruction_pointer(instruction_pointer);
    frame.set_call_site(0);
    frame.set_compare_value(Numeric::U7(crate::types::U7 { value: 0 }));
    frame.set_data_pointer(0);
    frame.set_data_pointer_type(CalendarTypeDescriptor::U7);
    frame
}

impl<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default, E: HostError> Machine<M, F, S, E> {
    pub fn from_bytecode_calendar_with_return_frame(memory: M, _options: MachineOptions) -> Self {
        let pc = u14::from(memory.start_address());
        let stack_pointer = memory.stack_pointer_start();
        Self {
            memory,
            frame: initial_frame(pc),
            status: MachineStatus::Running,
            #[cfg(feature = "source-map")]
            steps: 0,
            blocked: false,
            pending_task_root_return: false,
            stack_pointer,
            return_stack: S::default(),
        }
    }

    pub fn new_empty_with_return_frame(_options: MachineOptions) -> Self
    where
        M: Default,
    {
        let memory = M::default();
        let stack_pointer = memory.stack_pointer_start();
        Self {
            memory,
            frame: initial_frame(0),
            status: MachineStatus::Halted,
            #[cfg(feature = "source-map")]
            steps: 0,
            blocked: false,
            pending_task_root_return: false,
            stack_pointer,
            return_stack: S::default(),
        }
    }

    pub fn return_stack_frames(&self) -> &[F] {
        self.return_stack.frames()
    }

    /// Restart execution from the entry address in the current memory image.
    /// Call this after loading an image into `memory` created with
    /// [`Self::new_empty`].
    pub fn start(&mut self) {
        let pc = u14::from(self.start_address());
        self.frame = initial_frame(pc);
        self.frame.set_next_instruction_pointer(pc);
        self.status = MachineStatus::Running;
        #[cfg(feature = "source-map")]
        {
            self.steps = 0;
        }
        self.blocked = false;
        self.pending_task_root_return = false;
        self.stack_pointer = self.stack_pointer_start();
        self.return_stack.clear();
    }
}

impl<M: Memory>
    Machine<M, DefaultReturnFrame, ReturnStackArray<DefaultReturnFrame, RETURN_STACK_CAPACITY>>
{
    /// Create a machine using the standard return-frame representation.
    pub fn from_bytecode_calendar(memory: M, options: MachineOptions) -> Self {
        Self::from_bytecode_calendar_with_return_frame(memory, options)
    }

    /// Create an empty machine using the standard return-frame representation.
    pub fn new_empty(options: MachineOptions) -> Self
    where
        M: Default,
    {
        Self::new_empty_with_return_frame(options)
    }
}

impl<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default, E: HostError> Machine<M, F, S, E> {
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
    pub fn consult_label(&mut self, index: u14) -> Result<(), MachineError<E>> {
        let target = self.get_label(index).map_err(|_| {
            MachineError::<E>::Execution(crate::ExecutionError::UnknownLabelIndex { index })
        })?;
        if !self.is_label_type(target.kind) {
            return Err(MachineError::<E>::Execution(
                crate::ExecutionError::InvalidControlTransferTarget,
            ));
        }
        let target_pc = u14::from(target.day);
        let mut frame = self.frame.clone();
        frame.set_instruction_pointer(self.frame.next_instruction_pointer());
        frame.set_next_instruction_pointer(self.frame.next_instruction_pointer());
        frame.set_call_site(self.frame.instruction_pointer());
        self.push_frame(frame)?;
        self.commit_pc(target_pc);
        self.status = MachineStatus::Running;
        self.blocked = false;
        Ok(())
    }

    /// Syscall at the current instruction when it has a statically encoded ID.
    pub fn next_static_syscall(&self) -> Option<u14> {
        let mut cursor = usize::from(self.frame.instruction_pointer());
        let opcode_word = read_program_word(self, &mut cursor)?;
        let bytecode = Bytecode::from_opcode_word(opcode_word)?;
        let operand = if bytecode.has_operand() {
            Some(read_program_word(self, &mut cursor)?)
        } else {
            None
        };
        match bytecode {
            Bytecode::DispatchSyscall(id) => Some(u14::from(id)),
            Bytecode::DispatchWord(_) => operand,
            _ => None,
        }
    }

    /// Pop the syscall argument count shelved by a compiled dispatch. The
    /// count includes arguments represented by `unshelve`.
    pub fn pop_syscall_argument_count(&mut self) -> Result<u7, MachineError<E>> {
        let count: u14 = self.pop_numeric()?.into();
        u7::try_from(count).map_err(|_| MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))
    }

    /// Apply the host handler's result for the syscall currently pending.
    /// The host owns and invokes the handler, then passes its result here.
    pub fn complete_pending_syscall(
        &mut self,
        id: u14,
        result: Result<Option<SyscallFlow>, MachineError<E>>,
    ) -> Result<(), MachineError<E>> {
        if self.status != MachineStatus::DispatchRequired(id)
            && !matches!(
                self.status,
                MachineStatus::Paused | MachineStatus::WaitingForInput
            )
        {
            return Err(MachineError::<E>::Execution(
                crate::ExecutionError::InvalidExecutionState,
            ));
        }
        // A builtin may have changed the status while the host handler ran
        // (for example, `break` sets Paused). Clear only the pending marker.
        if self.status == MachineStatus::DispatchRequired(id) {
            self.status = MachineStatus::Running;
        }
        let flow = result
            .map_err(|error| match error {
                host @ MachineError::<E>::Host(_) => host,
                mismatch @ MachineError::<E>::Type(_) => mismatch,
                mismatch @ MachineError::<E>::Stack(crate::StackError::Type(_)) => mismatch,
                _ => MachineError::<E>::Execution(crate::ExecutionError::Syscall { id }),
            })
            .and_then(|flow| {
                flow.ok_or(MachineError::<E>::Execution(
                    crate::ExecutionError::UnknownSyscall { id },
                ))
            });
        match flow {
            Ok(SyscallFlow::Advance) => self.commit(),
            Ok(SyscallFlow::Keep) => {
                self.commit_pc(self.frame.instruction_pointer());
                self.status = MachineStatus::Paused;
            }
            Ok(SyscallFlow::WaitForInput) => {
                self.commit_pc(self.frame.instruction_pointer());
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
    pub fn complete_task_root_return(&mut self, handled: bool) -> Result<(), MachineError<E>> {
        if !self.pending_task_root_return {
            return Err(MachineError::<E>::Execution(
                crate::ExecutionError::InvalidExecutionState,
            ));
        }
        self.pending_task_root_return = false;
        if handled {
            if self.status == MachineStatus::TaskRootReturnRequired {
                self.status = MachineStatus::Running;
            }
            Ok(())
        } else {
            if let Some(frame) = self.pop_frame() {
                self.frame = frame;
                self.commit_pc(self.frame.instruction_pointer());
                self.status = MachineStatus::Running;
                Ok(())
            } else {
                self.status = MachineStatus::Error(MachineError::<E>::Stack(
                    crate::StackError::Underflow(None),
                ));
                Err(MachineError::<E>::Stack(crate::StackError::Underflow(None)))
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
        self.frame
            .set_instruction_pointer(self.frame.next_instruction_pointer());
    }
    fn commit_pc(&mut self, pc: u14) {
        self.frame.set_instruction_pointer(pc);
        self.frame.set_next_instruction_pointer(pc);
    }
    fn set_next_instruction_pointer(&mut self, cursor: usize) -> Result<(), crate::DecodeError> {
        self.frame.set_next_instruction_pointer(
            u14::try_from(cursor).map_err(|_| crate::DecodeError::InstructionAddressOverflow)?,
        );
        Ok(())
    }
    fn halt(&mut self) {
        self.status = MachineStatus::Halted;
    }
    fn fail_at(&mut self, _instruction_pointer: u14, error: MachineError<E>) {
        self.status = MachineStatus::Error(error);
    }
    fn is_running(&self) -> bool {
        self.status == MachineStatus::Running
    }
    pub(crate) fn data_type_index(&self) -> CalendarTypeIndex {
        self.frame.data_pointer_type().type_index
    }
    fn data_type(&self) -> CalendarTypeDescriptor {
        self.frame.data_pointer_type()
    }
    fn push_bytes_with_type_index(
        &mut self,
        address: u14,
        type_index: CalendarTypeIndex,
    ) -> Result<(), crate::StackError> {
        let descriptor = self
            .get_type(type_index)
            .map_err(|_| crate::StackError::Type(crate::TypeError::InvalidIndex(type_index)))?;
        let value_span = usize::from(descriptor.value_span());
        let destination = self.reserve(descriptor.type_span())?;
        let payload_destination = destination
            .checked_add(1)
            .ok_or_else(|| crate::MemoryError::out_of_range(usize::from(destination) + 1))?;
        self.write_ram_byte(destination, type_index)?;
        self.copy_ram_range(address, payload_destination, value_span)?;
        self.stack_pointer = payload_destination;
        Ok(())
    }
    fn aim_data_pointer(&mut self, target: &Resolved) -> Result<(), MachineError<E>> {
        if target.label_kind.is_label() {
            return Err(MachineError::<E>::Execution(
                crate::ExecutionError::InvalidDataPointerTarget,
            ));
        }
        self.frame.set_data_pointer(target.day);
        self.frame.set_data_pointer_type(target.label_kind);
        Ok(())
    }
    fn resolve_target(&self, base: LabelBase) -> Result<Resolved, MachineError<E>> {
        let index = base.index();
        let label = self.get_label(index).map_err(|_| {
            MachineError::<E>::Execution(crate::ExecutionError::UnknownLabelIndex { index })
        })?;
        let label_kind = *self
            .get_type(label.kind)
            .map_err(|_| MachineError::<E>::Type(crate::TypeError::InvalidIndex(label.kind)))?;
        let address = label.day;
        Ok(Resolved {
            day: address,
            label_kind,
            type_index: label.kind,
            reference: false,
            resolved_value: None,
        })
    }

    pub(crate) fn type_span(
        &self,
        type_index: CalendarTypeIndex,
    ) -> Result<usize, MachineError<E>> {
        self.get_type(type_index)
            .map(|kind| usize::from(kind.value_span()))
            .map_err(|_| MachineError::<E>::Type(crate::TypeError::InvalidIndex(type_index)))
    }

    fn read_operand(&self, source: &Resolved) -> Result<Primitive, MachineError<E>> {
        let value = if let Some(value) = source.resolved_value {
            Primitive::from(value)
        } else if source.reference {
            Primitive::from(Numeric::from(source.day))
        } else {
            PrimitiveType::try_from(source.label_kind)?.decode_value_from(self, source.day)?
        };
        self.cast_to_data_type(value)
    }
    fn read_data_primitive(&self) -> Result<Primitive, MachineError<E>> {
        Ok(PrimitiveType::try_from(self.data_type())?
            .decode_value_from(self, self.frame.data_pointer())?)
    }
    fn cast_to_data_type(&self, value: Primitive) -> Result<Primitive, MachineError<E>> {
        Ok(self.cast_primitive_to_type(value, self.data_type())?)
    }
    fn cast_primitive_to_type(
        &self,
        value: Primitive,
        destination: CalendarTypeDescriptor,
    ) -> Result<Primitive, crate::MemoryError> {
        let value = Numeric::from(value).cast_to_numeric(&destination)?;
        if destination.is_pointer() || destination.is_type() {
            Ok(PrimitiveType::try_from(destination)?.from_raw(u14::from(value))?)
        } else {
            Ok(Primitive::from(value))
        }
    }
    fn read_dispatch_id(&self, source: &Resolved) -> Result<u14, MachineError<E>> {
        Ok(u14::from(self.read_operand(source)?) & U14_MAX)
    }

    fn store_book_result(&mut self, value: u14) -> Result<(), MachineError<E>> {
        let kind = self.data_type();
        let start = self.frame.data_pointer();
        let span = self.type_span(self.data_type_index())?;
        self.clear_ram_range(start, span)?;
        let value = PrimitiveType::try_from(kind)?.from_raw(value)?;
        Ok(self.write_value(start, &value)?)
    }

    fn book_not(&mut self, value: Primitive) -> Result<(), MachineError<E>> {
        self.store_book_result(u14::from(!value))
    }
    fn book_flip(&mut self, value: Primitive) -> Result<(), MachineError<E>> {
        let width = self.int_width();
        self.store_book_result(!u14::from(value) & mask_for_width(width))
    }
    fn arith_book(&mut self, value: Primitive, add: bool) -> Result<(), MachineError<E>> {
        let value = self.cast_to_data_type(value)?;
        let current = self.read_data_primitive()?;
        let result = if add {
            current + value
        } else {
            current - value
        };
        Ok(self.write_value(self.frame.data_pointer(), &result)?)
    }
    fn arith_book_from_addr(
        &mut self,
        address: LabelBase,
        add: bool,
    ) -> Result<(), MachineError<E>> {
        let source = self.resolve_target(address)?;
        let value = self.read_operand(&source)?;
        self.arith_book(value, add)
    }
    fn inc_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let target = self.resolve_target(address)?;
        let current =
            PrimitiveType::try_from(target.label_kind)?.decode_value_from(self, target.day)?;
        let kind = *current.calendar_type().descriptor();
        let one = self.cast_primitive_to_type(Primitive::from(Numeric::from(1u16)), kind)?;
        let result = current + one;
        Ok(self.write_value(target.day, &result)?)
    }
    fn dec_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let target = self.resolve_target(address)?;
        let current =
            PrimitiveType::try_from(target.label_kind)?.decode_value_from(self, target.day)?;
        let kind = *current.calendar_type().descriptor();
        let one = self.cast_primitive_to_type(Primitive::from(Numeric::from(1u16)), kind)?;
        let result = current - one;
        Ok(self.write_value(target.day, &result)?)
    }

    fn transfer(&mut self, address: LabelBase, _move: bool) -> Result<(), MachineError<E>> {
        let source = self.resolve_target(address)?;
        self.transfer_targets(source, false)
    }
    fn transfer_targets(&mut self, source: Resolved, _move: bool) -> Result<(), MachineError<E>> {
        let destination_kind = self.data_type();
        if source.reference {
            let value = self.cast_primitive_to_type(
                Primitive::from(Numeric::from(source.day)),
                destination_kind,
            )?;
            let span = self.type_span(self.data_type_index())?;
            self.clear_ram_range(self.frame.data_pointer(), span)?;
            return Ok(self.write_value(self.frame.data_pointer(), &value)?);
        }
        let source_declared = source.label_kind;
        if source_declared.is_composite() && destination_kind.is_composite() {
            if source_declared != destination_kind {
                return Err(MachineError::<E>::Type(crate::TypeError::Mismatch {
                    expected_type: destination_kind,
                    actual_type: source_declared,
                }));
            }
            let span = self.type_span(self.data_type_index())?;
            self.copy_ram_range(source.day, self.frame.data_pointer(), span)?;
            return Ok(());
        }
        if source_declared.is_record() || destination_kind.is_record() {
            return Err(MachineError::<E>::Type(crate::TypeError::Mismatch {
                expected_type: destination_kind,
                actual_type: source_declared,
            }));
        }

        let value =
            PrimitiveType::try_from(source.label_kind)?.decode_value_from(self, source.day)?;
        let value = self.cast_primitive_to_type(value, destination_kind)?;
        let span = self.type_span(self.data_type_index())?;
        self.clear_ram_range(self.frame.data_pointer(), span)?;
        Ok(self.write_value(self.frame.data_pointer(), &value)?)
    }
    fn combine(&mut self, op: CombineOp, address: LabelBase) -> Result<(), MachineError<E>> {
        let source = self.resolve_target(address)?;
        self.combine_targets(op, source)
    }
    fn combine_targets(&mut self, op: CombineOp, source: Resolved) -> Result<(), MachineError<E>> {
        let left = self.read_data_primitive()?;
        let right = self.read_operand(&source)?;
        let value = match op {
            CombineOp::Union => left | right,
            CombineOp::Xor => left ^ right,
            CombineOp::Intersect => left & right,
        };
        Ok(self.write_value(self.frame.data_pointer(), &value)?)
    }
    fn swap(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let source = self.resolve_target(address)?;
        self.swap_targets(source)
    }
    fn swap_targets(&mut self, a: Resolved) -> Result<(), MachineError<E>> {
        let kind_a = a.label_kind;
        let kind_b = self.data_type();
        let va = PrimitiveType::try_from(kind_a)?.decode_value_from(self, a.day)?;
        let vb = self.read_data_primitive()?;
        let value_a = self.cast_primitive_to_type(vb, kind_a)?;
        let value_b = self.cast_primitive_to_type(va, kind_b)?;
        self.write_value(a.day, &value_a)?;
        Ok(self.write_value(self.frame.data_pointer(), &value_b)?)
    }
    fn shift_events_hours(&mut self, shift: Primitive, roll: bool) -> Result<(), MachineError<E>> {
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
        Ok(self.write_value(self.frame.data_pointer(), &result)?)
    }
    fn record_path_target(
        &self,
        base_address: u14,
        cursor: &mut usize,
    ) -> Result<Resolved, MachineError<E>> {
        const MAX_RECORD_PATH_ITEMS: usize = 256;
        // The SCK resolves the label and folds any leading static offset into
        // this RAM address, so record paths need no runtime label lookup.
        let mut address = i32::from(base_address);
        let mut referenced = false;
        let mut resolved_value = None;
        let final_type = 'path: {
            for _ in 0..MAX_RECORD_PATH_ITEMS {
                let word = read_program_word(self, cursor).ok_or(MachineError::<E>::Decode(
                    crate::DecodeError::InvalidInstructionEncoding,
                ))?;
                if let Some(type_index) = decode_record_path_type(word) {
                    break 'path type_index;
                }
                let step = decode_record_path_step(word).ok_or(MachineError::<E>::Decode(
                    crate::DecodeError::InvalidInstructionEncoding,
                ))?;
                match step {
                    RecordPathStep::Offset => {
                        let offset =
                            read_program_word(self, cursor).ok_or(MachineError::<E>::Decode(
                                crate::DecodeError::InvalidInstructionEncoding,
                            ))?;
                        address = address.checked_add(i32::from(offset)).ok_or(
                            MachineError::<E>::Decode(
                                crate::DecodeError::RecordPathAddressOverflow,
                            ),
                        )?;
                    }
                    RecordPathStep::IndexLabel => {
                        let label_index =
                            read_program_word(self, cursor).ok_or(MachineError::<E>::Decode(
                                crate::DecodeError::InvalidInstructionEncoding,
                            ))?;
                        let stride =
                            read_program_word(self, cursor).ok_or(MachineError::<E>::Decode(
                                crate::DecodeError::InvalidInstructionEncoding,
                            ))?;
                        let limit =
                            read_program_word(self, cursor).ok_or(MachineError::<E>::Decode(
                                crate::DecodeError::InvalidInstructionEncoding,
                            ))?;
                        let target = self.get_label(label_index).map_err(|_| {
                            MachineError::<E>::Execution(crate::ExecutionError::UnknownLabelIndex {
                                index: label_index,
                            })
                        })?;
                        let index_kind = self.get_type(target.kind).map_err(|_| {
                            MachineError::<E>::Type(crate::TypeError::InvalidIndex(target.kind))
                        })?;
                        if !matches!(
                            index_kind.tag(),
                            CalendarTypeTag::U7
                                | CalendarTypeTag::I7
                                | CalendarTypeTag::U14
                                | CalendarTypeTag::I14
                        ) {
                            return Err(MachineError::<E>::Type(crate::TypeError::ExpectedTag {
                                expected: crate::CalendarTypeTag::U14,
                                actual_type: *index_kind,
                            }));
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
                            return Err(MachineError::<E>::Decode(
                                crate::DecodeError::ArrayIndexOutOfBounds {
                                    index: value,
                                    length: limit,
                                },
                            ));
                        }
                        let displacement = value.checked_mul(i32::from(stride)).ok_or(
                            MachineError::<E>::Decode(
                                crate::DecodeError::RecordPathArrayOffsetOverflow,
                            ),
                        )?;
                        address =
                            address
                                .checked_add(displacement)
                                .ok_or(MachineError::<E>::Decode(
                                    crate::DecodeError::RecordPathAddressOverflow,
                                ))?;
                    }
                    RecordPathStep::Dereference => {
                        let pointer_address = u14::try_from(address).map_err(|_| {
                            MachineError::<E>::Decode(
                                crate::DecodeError::RecordPathAddressOutsideMemory,
                            )
                        })?;
                        // Pointer fields contain only the address payload. Their
                        // surrounding record layout does not store a type-index
                        // cell before each field.
                        address = i32::from(self.read_ram_word(pointer_address)?);
                    }
                    RecordPathStep::Reference => referenced = true,
                    RecordPathStep::Length => {
                        let length =
                            read_program_word(self, cursor).ok_or(MachineError::<E>::Decode(
                                crate::DecodeError::InvalidInstructionEncoding,
                            ))?;
                        resolved_value = Some(Numeric::from(length));
                        break 'path CalendarTypeDescriptor::U14.type_index;
                    }
                    RecordPathStep::Stop => {
                        break 'path CalendarTypeIndex::try_from(
                            read_program_word(self, cursor).ok_or(MachineError::<E>::Decode(
                                crate::DecodeError::InvalidInstructionEncoding,
                            ))?,
                        )
                        .map_err(|_| {
                            MachineError::<E>::Decode(
                                crate::DecodeError::InvalidInstructionEncoding,
                            )
                        })?;
                    }
                }
            }
            return Err(MachineError::<E>::Decode(
                crate::DecodeError::InvalidRecordPath,
            ));
        };
        let address = u14::try_from(address).map_err(|_| {
            MachineError::<E>::Decode(crate::DecodeError::RecordPathAddressOutsideMemory)
        })?;
        let kind = self
            .get_type(final_type)
            .map_err(|_| MachineError::<E>::Type(crate::TypeError::InvalidIndex(final_type)))?;
        if referenced && !kind.is_pointer() {
            return Err(MachineError::<E>::Type(crate::TypeError::ExpectedTag {
                expected: crate::CalendarTypeTag::Pointer,
                actual_type: *kind,
            }));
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
    ) -> Result<(), MachineError<E>> {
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
            return Err(MachineError::<E>::Execution(
                crate::ExecutionError::InvalidControlTransferTarget,
            ));
        }
        let target_pc = u14::from(day);
        if consult {
            let mut frame = self.frame.clone();
            frame.set_instruction_pointer(self.frame.next_instruction_pointer());
            frame.set_next_instruction_pointer(self.frame.next_instruction_pointer());
            frame.set_call_site(here);
            self.push_frame(frame)?;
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
        read_program_word(memory, cursor).ok_or(MachineError::Decode(crate::DecodeError::InstructionMemoryEnded))?;
    let bytecode =
        Bytecode::from_opcode_word(opcode_word).ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?;
    let mut slot = RuntimeInstruction::new(bytecode);
    if slot.has_operand() {
        slot.operand =
            Some(read_program_word(memory, cursor).ok_or(MachineError::Decode(crate::DecodeError::InstructionMemoryEnded))?);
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

impl<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default, E: HostError> Machine<M, F, S, E> {
    pub(crate) fn stack_value_type_index(&self) -> Result<CalendarTypeIndex, crate::StackError> {
        if self.is_empty() {
            return Err(crate::StackError::Underflow(None));
        }
        let header = self
            .stack_pointer
            .checked_sub(1)
            .ok_or(crate::StackError::Underflow(None))?;
        let type_index = self.read_ram_byte(header)?;
        self.get_type(type_index)
            .map_err(|_| crate::StackError::Type(crate::TypeError::InvalidIndex(type_index)))?;
        Ok(type_index)
    }
}

impl<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default, E: HostError> Memory
    for Machine<M, F, S, E>
{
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

impl<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default, E: HostError> crate::stack::Stack
    for Machine<M, F, S, E>
{
    fn is_empty(&self) -> bool {
        self.stack_pointer == self.stack_pointer_start()
    }

    fn position(&self) -> u14 {
        self.stack_pointer
    }

    fn reserve(&self, encoded_len: u14) -> Result<u14, crate::StackError> {
        let top = usize::from(self.stack_pointer);
        let encoded_len = usize::from(encoded_len);
        let previous_header_gap = usize::from(!self.is_empty());
        let required = encoded_len
            .checked_add(previous_header_gap)
            .ok_or(crate::StackError::Overflow)?;
        if encoded_len == 0 || required > top {
            return Err(crate::StackError::Overflow);
        }
        let new_top = top - required;
        let destination = u14::try_from(new_top).map_err(|_| crate::StackError::Overflow)?;
        Ok(destination)
    }

    fn advance(&mut self, encoded_len: u14) -> Result<(), crate::StackError> {
        let next = usize::from(self.stack_pointer)
            .checked_add(usize::from(encoded_len))
            .ok_or(crate::StackError::Overflow)?;
        let end = usize::from(self.stack_pointer_start());
        let next = if next == end + 1 {
            end
        } else if next <= end {
            next
        } else {
            return Err(crate::StackError::Overflow);
        };
        self.stack_pointer = next as u14;
        Ok(())
    }

    fn push_bytes<C: CalendarType + ?Sized>(
        &mut self,
        address: u14,
        calendar_type: &C,
    ) -> Result<(), crate::StackError> {
        let type_index = calendar_type.descriptor().type_index;
        Ok(self.push_bytes_with_type_index(address, type_index)?)
    }

    fn pop_bytes_into(
        &mut self,
        destination: u14,
        destination_type: CalendarTypeIndex,
        source_type_override: Option<CalendarTypeIndex>,
    ) -> Result<(), crate::StackError> {
        if self.is_empty() {
            return Err(crate::StackError::Underflow(None));
        }
        let source = self.stack_pointer;
        let source_header = source
            .checked_sub(1)
            .ok_or(crate::StackError::Underflow(None))?;
        if let Some(source_type) = source_type_override {
            let top = usize::from(source);
            let stack_end = usize::from(self.stack_pointer_start());
            let available = stack_end.saturating_sub(top);
            let source_descriptor = *self.get_type(source_type)?;
            if usize::from(source_descriptor.value_span()) > available {
                return Err(crate::StackError::Underflow(Some(source_descriptor)));
            }
        }
        let encoded_len = (|| -> Result<usize, crate::StackError> {
            let source_type = match source_type_override {
                Some(source_type) => source_type,
                None => self.read_ram_byte(source_header)?,
            };
            let source_kind = *self.get_type(source_type).map_err(|_| {
                crate::StackError::Type(crate::TypeError::InvalidIndex(source_type))
            })?;
            let destination_kind = *self.get_type(destination_type).map_err(|_| {
                crate::StackError::Type(crate::TypeError::InvalidIndex(destination_type))
            })?;
            let source_len = usize::from(source_kind.value_span());
            if source_kind.is_composite() || destination_kind.is_composite() {
                if source_type != destination_type || !destination_kind.is_composite() {
                    return Err(crate::StackError::Type(crate::TypeError::InvalidCast {
                        source_type: source_kind,
                        destination_type: destination_kind,
                    }));
                }
                let destination_len = usize::from(destination_kind.value_span());
                self.copy_ram_range(source, destination, destination_len)?;
                return Ok(source_len + 1);
            }
            if source_kind == destination_kind {
                self.copy_ram_range(source, destination, source_len)?;
                return Ok(source_len + 1);
            }
            let source_payload = source;
            let primitive_type = <PrimitiveType as TryFrom<CalendarTypeDescriptor>>::try_from(
                source_kind,
            )
            .map_err(|_| {
                crate::StackError::Type(crate::TypeError::InvalidCast {
                    source_type: source_kind,
                    destination_type: destination_kind,
                })
            })?;
            let primitive = primitive_type.decode_value_from(self, source_payload)?;
            let converted = self.cast_primitive_to_type(primitive, destination_kind)?;
            converted.encode_value_to(self, destination)?;
            Ok(source_len + 1)
        })()?;
        self.advance(u14::try_from(encoded_len).map_err(|_| crate::StackError::Overflow)?)
    }

    fn pop_bytes(&mut self, address: u14) -> Result<CalendarTypeDescriptor, crate::StackError> {
        if self.is_empty() {
            return Err(crate::StackError::Underflow(None));
        }

        let type_index = self.stack_value_type_index()?;
        let descriptor = *self.get_type(type_index)?;
        let value_span = usize::from(descriptor.value_span());

        self.copy_ram_range(self.stack_pointer, address, value_span)?;
        self.advance(descriptor.type_span())?;
        Ok(descriptor)
    }

    fn pop_discard(&mut self) -> Result<CalendarTypeDescriptor, crate::StackError> {
        let descriptor = self
            .peek_type()?
            .ok_or(crate::StackError::Underflow(None))?;
        self.advance(descriptor.type_span())?;
        Ok(descriptor)
    }

    fn push_primitive<V: CalendarPrimitiveValue>(
        &mut self,
        value: impl Into<V::Scalar>,
    ) -> Result<(), crate::StackError> {
        let value: V::Scalar = value.into();
        let span = <V::Type as CalendarPrimitiveType<V::Scalar>>::TYPE_SPAN;
        if span == 0 {
            return Ok(());
        }
        let destination = self.reserve(span)?;
        let payload = destination
            .checked_add(1)
            .ok_or(crate::StackError::Underflow(None))?;
        self.write_primitive_with_type::<V>(payload, value)?;
        self.stack_pointer = payload;
        Ok(())
    }

    fn peek_type(&self) -> Result<Option<CalendarTypeDescriptor>, crate::StackError> {
        if self.is_empty() {
            return Ok(None);
        }
        let type_index = self.read_type(self.stack_pointer)?;
        let descriptor = *self
            .get_type(type_index)
            .map_err(|_| crate::StackError::Type(crate::TypeError::InvalidIndex(type_index)))?;
        Ok(Some(descriptor))
    }

    fn push_value<V: CalendarValue>(&mut self, value: &V) -> Result<(), crate::StackError> {
        let kind = *value.calendar_type().descriptor();
        let span = kind.type_span();
        if span == 0 {
            return Ok(());
        }
        let destination = self.reserve(span)?;
        let payload = destination
            .checked_add(1)
            .ok_or(crate::StackError::Underflow(None))?;
        self.write_value_with_type(payload, value)?;
        self.stack_pointer = payload;
        Ok(())
    }

    fn pop_value<T: crate::types::DecodeCalendarValue>(
        &mut self,
    ) -> Result<T::Value, crate::StackError> {
        let value = self.peek_value::<T>()?;
        let span = value.calendar_type().type_span();
        self.advance(span)?;
        Ok(value)
    }

    fn peek_value<T: crate::types::DecodeCalendarValue>(
        &mut self,
    ) -> Result<T::Value, crate::StackError> {
        if self.is_empty() {
            return Err(crate::StackError::Underflow(None));
        }
        Ok(self.read_value_with_type::<T>(self.stack_pointer)?)
    }

    fn pop_primitive<V: CalendarPrimitiveValue>(&mut self) -> Result<V::Scalar, crate::StackError> {
        let value = self.peek_primitive::<V>()?;
        self.advance(<V::Type as CalendarPrimitiveType<V::Scalar>>::TYPE_SPAN)?;
        Ok(value)
    }

    fn peek_primitive<V: CalendarPrimitiveValue>(
        &mut self,
    ) -> Result<V::Scalar, crate::StackError> {
        if self.is_empty() {
            return Err(crate::StackError::Underflow(None));
        }
        Ok(self
            .read_value_with_type::<V::Type>(self.stack_pointer)?
            .into())
    }

    fn pop_numeric(&mut self) -> Result<crate::Numeric, crate::StackError> {
        self.pop_value::<crate::types::NumericType>()
    }

    fn peek_numeric(&mut self) -> Result<crate::Numeric, crate::StackError> {
        self.peek_value::<crate::types::NumericType>()
    }
}

impl<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default, E: HostError> ReturnStack<F>
    for Machine<M, F, S, E>
{
    fn frames(&self) -> &[F] {
        self.return_stack.frames()
    }

    fn size(&self) -> usize {
        self.return_stack.size()
    }

    fn push_frame(&mut self, frame: F) -> Result<(), crate::ReturnStackError> {
        self.return_stack.push_frame(frame)
    }

    fn pop_frame(&mut self) -> Option<F> {
        self.return_stack.pop_frame()
    }

    fn clear(&mut self) {
        self.return_stack.clear();
    }
}

impl<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default, E: HostError> Machine<M, F, S, E> {
    fn recur(&mut self, value: Primitive) -> Result<(), MachineError<E>> {
        let value = self.cast_to_data_type(value)?;
        let current = self.read_data_primitive()?;
        let product = current * value;
        Ok(self.write_value(self.frame.data_pointer(), &product)?)
    }
    fn recur_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let source = self.resolve_target(address)?;
        let factor = self.read_operand(&source)?;
        self.recur(factor)
    }
    fn settle(&mut self) -> Result<(), MachineError<E>> {
        let value = u14::from(self.read_data_primitive()?);
        let width = self.int_width();
        let signed = signed_by_width(value, width);
        let result = (signed.unsigned_abs() as u14) & mask_for_width(width);
        self.store_book_result(result)
    }
    fn settle_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let source = self.resolve_target(address)?;
        let value = u14::from(self.read_operand(&source)?);
        let width = self.int_width();
        let result = (signed_by_width(value, width).unsigned_abs() as u14) & mask_for_width(width);
        self.store_book_result(result)
    }
    fn compare_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let src = self.resolve_target(address)?;
        let kind = src.label_kind;
        let value = NumericType::try_from(kind)?.decode_value_from(self, src.day)?;
        self.frame.set_compare_value(value);
        Ok(())
    }

    fn branch_condition_taken(&self, condition: BranchCondition) -> Result<bool, MachineError<E>> {
        use BranchCondition::*;
        if condition == Always {
            return Ok(true);
        }
        // The data pointer addresses the value payload directly. In arrays,
        // elements do not carry their own type-index byte, so decode using
        // the type already selected by `on` instead of reading a serialized
        // value header from the preceding byte.
        let lhs = NumericType::try_from(self.data_type())?
            .decode_value_from(self, self.frame.data_pointer())?;
        match condition {
            CompareTrue => return Ok(u14::from(Primitive::from(lhs)) != 0),
            CompareFalse => return Ok(u14::from(Primitive::from(lhs)) == 0),
            CompareExpr => {
                return Err(MachineError::<E>::Decode(
                    crate::DecodeError::InvalidInstructionEncoding,
                ));
            }
            _ => {}
        }
        let (rhs, relation) = match condition {
            CompareEq | CompareNe | CompareLt | CompareGt | CompareLe | CompareGe => {
                (self.frame.compare_value(), condition)
            }
            CompareTrue | CompareFalse => unreachable!(),
            CompareExpr => unreachable!("expression conditions use the program operand"),
            Always => unreachable!(),
            _ => return Err(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding)),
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
    ) -> Result<bool, MachineError<E>> {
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
        let lhs = NumericType::try_from(self.data_type())?
            .decode_value_from(self, self.frame.data_pointer())?;
        let rhs = if let Some(immediate) = immediate {
            immediate
        } else {
            let base = label.expect("label expression has a label operand");
            let target = if record_field {
                branch_record_target.ok_or(MachineError::<E>::Decode(
                    crate::DecodeError::InvalidInstructionEncoding,
                ))?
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
        self.frame.set_compare_value(rhs);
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

    fn free_mask(&mut self, mask: Primitive) -> Result<(), MachineError<E>> {
        let kind = self.data_type();
        let width =
            kind.width_bits()
                .ok_or(MachineError::<E>::Type(crate::TypeError::ExpectedTag {
                    expected: crate::CalendarTypeTag::U14,
                    actual_type: kind,
                }))?;
        let mask = u14::from(mask) & mask_for_width(width);
        let digits = [mask as u7 & 0x7f, (mask >> 7) as u7 & 0x7f];
        let byte_count = usize::from(width.saturating_add(6) / 7);
        self.clear_ram_bits(self.frame.data_pointer(), &digits[..byte_count])?;
        Ok(())
    }
    fn free_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let src = self.resolve_target(address)?;
        let span = self.type_span(src.type_index)?;
        self.clear_ram_range(src.day, span)?;
        Ok(())
    }

    fn shelve_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let target = self.resolve_target(address)?;
        let kind = target.label_kind;
        if target.reference {
            let value = Ptr::new(
                <PtrType as TryFrom<CalendarTypeDescriptor>>::try_from(kind)?,
                target.day,
            );
            return Ok(self.push_value(&value)?);
        }
        Ok(self.push_bytes_with_type_index(target.day, target.type_index)?)
    }
    fn unshelve_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError<E>> {
        let target = self.resolve_target(address)?;
        let destination_kind = target.label_kind;
        let destination_type = target.type_index;
        if self.peek_type()?.as_ref() == Some(&destination_kind) {
            self.pop_bytes(target.day)?;
            return Ok(());
        }
        Ok(self.pop_bytes_into(target.day, destination_type, None)?)
    }

    fn unshelve_as_type_index(&mut self, source_type: u14) -> Result<(), MachineError<E>> {
        let destination_type = self.data_type_index();
        let source_type = CalendarTypeIndex::try_from(source_type)
            .map_err(|_| MachineError::<E>::Stack(crate::StackError::Underflow(None)))?;
        Ok(self.pop_bytes_into(
            self.frame.data_pointer(),
            destination_type,
            Some(source_type),
        )?)
    }
    fn unshelve_as_type_value(&mut self, source: &Resolved) -> Result<(), MachineError<E>> {
        let type_kind = source.label_kind;
        if !type_kind.is_type() {
            return Err(MachineError::<E>::Type(crate::TypeError::ExpectedTag {
                expected: crate::CalendarTypeTag::Type,
                actual_type: type_kind,
            }));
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
    ) -> Result<(), MachineError<E>> {
        let target = self.resolve_target(address)?;
        let value = self.read_operand(&target)?;
        self.shift_events_hours(value, roll)
    }

    fn execute_record_field(
        &mut self,
        slot: RuntimeInstruction,
        here: u14,
        cursor: &mut usize,
    ) -> Result<(), MachineError<E>> {
        let opcode = slot.bytecode;
        let base = slot.label_base().expect("record opcode has base operand");
        let source = self.record_path_target(base.get(), cursor)?;

        if slot.has_branch_expression {
            let expression = read_branch_expression(self, cursor)
                .ok_or(MachineError::<E>::Decode(crate::DecodeError::InvalidInstructionEncoding))?;
            let branch_record_target = if expression.has_record_field() {
                let base = expression
                    .record_field_base()
                    .ok_or(MachineError::<E>::Decode(
                        crate::DecodeError::InvalidInstructionEncoding,
                    ))?;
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
                    self.clear_ram_range(self.frame.data_pointer(), span)?;
                    let value = self
                        .cast_primitive_to_type(Primitive::from(Numeric::from(source.day)), kind)?;
                    self.write_value(self.frame.data_pointer(), &value)?;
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
                self.frame.set_compare_value(if source.reference {
                    Numeric::from(source.day)
                } else if let Some(value) = source.resolved_value {
                    value
                } else {
                    Numeric::from(self.read_operand(&source)?)
                });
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
                return Err(MachineError::<E>::Decode(
                    crate::DecodeError::InvalidInstructionEncoding,
                ));
            }
        }
        self.commit();
        Ok(())
    }

    fn dispatch_syscall(&mut self, id: u14) -> Result<(), MachineError<E>> {
        self.status = MachineStatus::DispatchRequired(id);
        Ok(())
    }

    fn execute_syscall_arguments(&mut self, cursor: &mut usize) -> Result<(), MachineError<E>> {
        use Bytecode as B;
        let call_site = self.frame.instruction_pointer();
        loop {
            let argument = read_runtime_instruction(self, cursor)
                .map_err(MachineError::<E>::from_standard)?;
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
                    | B::ShelveWord(_)
                    | B::ShelveLabel(_)
                    | B::ShelveExtended(ExtendedArgKind::RecordField)
            ) {
                return Err(MachineError::<E>::Decode(
                    crate::DecodeError::InvalidInstructionEncoding,
                ));
            }
            self.set_next_instruction_pointer(*cursor)?;
            self.execute_inner(argument, call_site, cursor)?;
            self.frame.set_instruction_pointer(call_site);
        }
        Ok(())
    }

    fn execute_inner(
        &mut self,
        slot: RuntimeInstruction,
        here: u14,
        cursor: &mut usize,
    ) -> Result<(), MachineError<E>> {
        use Bytecode as B;
        let mut opcode = slot.bytecode;
        let kind = slot.extended_kind;
        let operand = slot.operand;
        if kind == Some(ExtendedArgKind::RecordField) {
            return self.execute_record_field(slot, here, cursor);
        }

        if slot.has_branch_expression {
            let expression = read_branch_expression(self, cursor)
                .ok_or(MachineError::<E>::Decode(crate::DecodeError::InvalidInstructionEncoding))?;
            let branch_record_target = if expression.has_record_field() {
                let base = expression
                    .record_field_base()
                    .ok_or(MachineError::<E>::Decode(
                        crate::DecodeError::InvalidInstructionEncoding,
                    ))?;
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

        if matches!(slot.extended_kind, Some(ExtendedArgKind::Label))
            || slot.small_label_index.is_some()
        {
            let base = slot.label_base().expect("label opcode has operand");
            match opcode {
                B::OnExtended(ExtendedArgKind::Label) | B::OnLabel(_) => {
                    let target = self.resolve_target(base)?;
                    self.aim_data_pointer(&target)?;
                }
                B::IncExtended(ExtendedArgKind::Label) | B::IncLabel(_) => {
                    self.inc_from_addr(base)?
                }
                B::DecExtended(ExtendedArgKind::Label) | B::DecLabel(_) => {
                    self.dec_from_addr(base)?
                }
                B::ShelveExtended(ExtendedArgKind::Label) | B::ShelveLabel(_) => {
                    self.shelve_from_addr(base)?
                }
                B::UnshelveExtended(ExtendedArgKind::Label) | B::UnshelveLabel(_) => {
                    self.unshelve_from_addr(base)?
                }
                B::UnshelveAsExtended(ExtendedArgKind::Label) | B::UnshelveAsLabel(_) => {
                    let target = self.resolve_target(base)?;
                    self.unshelve_as_type_value(&target)?;
                }
                B::BookExtended(ExtendedArgKind::Label) | B::BookLabel(_) => {
                    self.transfer(base, false)?
                }
                B::BookNotExtended(ExtendedArgKind::Label)
                | B::BookFlipExtended(ExtendedArgKind::Label)
                | B::BookNotLabel(_)
                | B::BookFlipLabel(_) => {
                    let target = self.resolve_target(base)?;
                    let v = self.read_operand(&target)?;
                    if matches!(
                        opcode,
                        B::BookNotExtended(ExtendedArgKind::Label) | B::BookNotLabel(_)
                    ) {
                        self.book_not(v)?
                    } else {
                        self.book_flip(v)?
                    }
                }
                B::FreeExtended(ExtendedArgKind::Label) | B::FreeLabel(_) => {
                    self.free_from_addr(base)?
                }
                B::Merge(kind) if kind.is_label() => {
                    let mode = match kind.mode() {
                        MergeMode::Or => CombineOp::Union,
                        MergeMode::Xor => CombineOp::Xor,
                        MergeMode::And => CombineOp::Intersect,
                    };
                    self.combine(mode, base)?;
                }
                B::SwapExtended(ExtendedArgKind::Label) | B::SwapLabel(_) => self.swap(base)?,
                B::OverbookExtended(ExtendedArgKind::Label) | B::OverbookLabel(_) => {
                    self.arith_book_from_addr(base, true)?
                }
                B::UnderbookExtended(ExtendedArgKind::Label) | B::UnderbookLabel(_) => {
                    self.arith_book_from_addr(base, false)?
                }
                B::RecurExtended(ExtendedArgKind::Label) | B::RecurLabel(_) => {
                    self.recur_from_addr(base)?
                }
                B::SettleExtended(ExtendedArgKind::Label) | B::SettleLabel(_) => {
                    self.settle_from_addr(base)?
                }
                B::ShiftExtended(ExtendedArgKind::Label)
                | B::ShiftRollExtended(ExtendedArgKind::Label)
                | B::ShiftLabel(_)
                | B::ShiftRollLabel(_) => self.shift_events_from_addr(
                    base,
                    matches!(
                        opcode,
                        B::ShiftRollExtended(ExtendedArgKind::Label) | B::ShiftRollLabel(_)
                    ),
                )?,
                B::CompareExtended(ExtendedArgKind::Label) | B::CompareLabel(_) => {
                    self.compare_from_addr(base)?
                }
                B::DispatchExtended(ExtendedArgKind::Label) => {
                    let target = self.resolve_target(base)?;
                    let id = self.read_dispatch_id(&target)?;
                    self.execute_syscall_arguments(cursor)?;
                    return self.dispatch_syscall(id);
                }
                _ => {
                    return Err(MachineError::<E>::Decode(
                        crate::DecodeError::InvalidInstructionEncoding,
                    ));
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
                        if self.return_stack.size() == 0 {
                            self.pending_task_root_return = true;
                            self.status = MachineStatus::TaskRootReturnRequired;
                            return Ok(());
                        }
                        let frame = self.pop_frame().ok_or_else(|| {
                            MachineError::<E>::Stack(crate::StackError::Underflow(None))
                        })?;
                        self.frame = frame;
                        self.commit_pc(self.frame.instruction_pointer());
                    }
                } else {
                    self.commit();
                }
            }
            B::BookData => {
                let d = self.frame.data_pointer();
                self.or_ram_byte(d, 1)?;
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
                let address = self.frame.data_pointer();
                let type_index = self.data_type_index();
                self.push_bytes_with_type_index(address, type_index)?;
                self.commit();
            }
            B::UnshelveData(discard) => {
                if discard {
                    self.pop_discard()?;
                } else {
                    let k = self.data_type_index();
                    self.pop_bytes_into(self.frame.data_pointer(), k, None)?;
                }
                self.commit();
            }
            B::UnshelveAsData => {
                let kind = self.data_type_index();
                self.pop_bytes_into(self.frame.data_pointer(), kind, Some(kind))?;
                self.commit();
            }
            B::DispatchSyscall(id) => {
                self.execute_syscall_arguments(cursor)?;
                return self.dispatch_syscall(u14::from(id));
            }
            B::DispatchWord(_) => {
                let id = operand.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?;
                self.execute_syscall_arguments(cursor)?;
                return self.dispatch_syscall(id);
            }
            B::DispatchLabel(_) => {
                let base = slot
                    .label_base()
                    .ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?;
                let target = self.resolve_target(base)?;
                let id = self.read_dispatch_id(&target)?;
                self.execute_syscall_arguments(cursor)?;
                return self.dispatch_syscall(id);
            }
            _ => {
                let value = slot.immediate_value();
                let is_type_immediate = slot.word_kind == Some(WordArgKind::Type);
                let raw = value
                    .map(|value| u14::from(Primitive::from(value)))
                    .or_else(|| if is_type_immediate { operand } else { None })
                    .unwrap_or(0);
                let value_type = value
                    .map(|value| *value.calendar_type().descriptor())
                    .or_else(|| is_type_immediate.then_some(CalendarTypeDescriptor::Type))
                    .unwrap_or(CalendarTypeDescriptor::U7);
                match opcode {
                    B::UnshelveAsWord(WordArgKind::Type) => {
                        self.unshelve_as_type_index(raw as u14)?;
                    }
                    B::BookChar(_)
                    | B::BookU7(_)
                    | B::BookI7(_)
                    | B::BookBool(_)
                    | B::BookWord(
                        WordArgKind::U14 | WordArgKind::Type | WordArgKind::I14 | WordArgKind::F14,
                    ) => {
                        let dest = self.data_type();
                        let span = self.type_span(self.data_type_index())?;
                        self.clear_ram_range(self.frame.data_pointer(), span)?;
                        let source_value = if let Some(value) = value {
                            Primitive::from(value)
                        } else {
                            PrimitiveType::try_from(value_type)?.from_raw(raw)?
                        };
                        let value = self.cast_primitive_to_type(source_value, dest)?;
                        self.write_value(self.frame.data_pointer(), &value)?;
                    }
                    B::BookNotChar(_)
                    | B::BookNotU7(_)
                    | B::BookNotI7(_)
                    | B::BookNotBool(_)
                    | B::BookNotWord(WordArgKind::U14 | WordArgKind::I14 | WordArgKind::F14) => {
                        self.book_not(Primitive::from(
                            value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?,
                        ))?
                    }
                    B::BookFlipChar(_)
                    | B::BookFlipU7(_)
                    | B::BookFlipI7(_)
                    | B::BookFlipBool(_)
                    | B::BookFlipWord(WordArgKind::U14 | WordArgKind::I14 | WordArgKind::F14) => {
                        self.book_flip(Primitive::from(
                            value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?,
                        ))?
                    }
                    B::FreeChar(v) => {
                        let mask = if v as u14 == crate::U14_MAX {
                            Primitive::from(Numeric::from(mask_for_width(self.int_width())))
                        } else {
                            Primitive::from(Numeric::from(v))
                        };
                        self.free_mask(mask)?;
                    }
                    B::FreeU7(_) => self.free_mask(Primitive::from(
                        value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?,
                    ))?,
                    B::FreeBool(_) => self.free_mask(Primitive::from(
                        value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?,
                    ))?,
                    B::FreeWord(WordArgKind::U14 | WordArgKind::I14 | WordArgKind::F14) => self
                        .free_mask(Primitive::from(
                            value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?,
                        ))?,
                    B::Merge(kind) if !kind.is_label() && !kind.is_record_field() => {
                        let rhs = self.cast_to_data_type(Primitive::from(
                            value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?,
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
                        self.write_value(self.frame.data_pointer(), &result)?;
                    }
                    B::OverbookChar(_)
                    | B::OverbookU7(_)
                    | B::OverbookI7(_)
                    | B::OverbookBool(_)
                    | B::OverbookWord(WordArgKind::U14 | WordArgKind::I14 | WordArgKind::F14) => {
                        self.arith_book(
                            Primitive::from(value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?),
                            true,
                        )?
                    }
                    B::UnderbookChar(_)
                    | B::UnderbookU7(_)
                    | B::UnderbookI7(_)
                    | B::UnderbookBool(_)
                    | B::UnderbookWord(WordArgKind::U14 | WordArgKind::I14 | WordArgKind::F14) => {
                        self.arith_book(
                            Primitive::from(value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?),
                            false,
                        )?
                    }
                    B::RecurChar(_)
                    | B::RecurU7(_)
                    | B::RecurI7(_)
                    | B::RecurBool(_)
                    | B::RecurWord(WordArgKind::U14 | WordArgKind::I14 | WordArgKind::F14) => self
                        .recur(Primitive::from(
                            value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?,
                        ))?,
                    B::ShiftChar(_)
                    | B::ShiftU7(_)
                    | B::ShiftI7(_)
                    | B::ShiftBool(_)
                    | B::ShiftWord(WordArgKind::U14 | WordArgKind::I14 | WordArgKind::F14)
                    | B::ShiftRollChar(_)
                    | B::ShiftRollU7(_)
                    | B::ShiftRollI7(_)
                    | B::ShiftRollBool(_)
                    | B::ShiftRollWord(WordArgKind::U14 | WordArgKind::I14 | WordArgKind::F14) => {
                        self.shift_events_hours(
                            self.cast_to_data_type(Primitive::from(
                                value.ok_or(MachineError::Decode(crate::DecodeError::InvalidInstructionEncoding))?,
                            ))?,
                            matches!(
                                opcode,
                                B::ShiftRollChar(_)
                                    | B::ShiftRollU7(_)
                                    | B::ShiftRollI7(_)
                                    | B::ShiftRollBool(_)
                                    | B::ShiftRollWord(_)
                            ),
                        )?
                    }
                    B::CompareChar(_)
                    | B::CompareU7(_)
                    | B::CompareI7(_)
                    | B::CompareBool(_)
                    | B::CompareWord(
                        WordArgKind::U14 | WordArgKind::Type | WordArgKind::I14 | WordArgKind::F14,
                    ) => {
                        self.frame.set_compare_value(match value {
                            Some(value) => value,
                            None => Numeric::from(
                                PrimitiveType::try_from(value_type)?.from_raw(raw as u14)?,
                            ),
                        });
                    }
                    B::ShelveChar(_)
                    | B::ShelveU7(_)
                    | B::ShelveI7(_)
                    | B::ShelveBool(_)
                    | B::ShelveWord(
                        WordArgKind::U14 | WordArgKind::Type | WordArgKind::I14 | WordArgKind::F14,
                    ) => {
                        if let Some(value) = value {
                            self.push_value(&value)?;
                        } else if value_type.is_type() {
                            self.push_value(&crate::types::Type { value: raw as u14 })?;
                        } else {
                            return Err(MachineError::<E>::Decode(
                                crate::DecodeError::InvalidInstructionEncoding,
                            ));
                        }
                    }
                    _ => {
                        return Err(MachineError::<E>::Decode(
                            crate::DecodeError::InvalidInstructionEncoding,
                        ));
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
fn step_machine<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default, E: HostError>(
    machine: &mut Machine<M, F, S, E>,
) {
    if !machine.is_running() {
        return;
    }
    let pc = machine.frame.instruction_pointer();
    let opcode_word = match machine.read_rom_word(pc) {
        Ok(word) => word,
        // Falling off executable ROM is the implicit Halt Always at the end
        // of a program. Keep other backend errors visible to the caller.
        Err(MemoryError::OutOfRange { .. }) => {
            machine.status = MachineStatus::Halted;
            return;
        }
        Err(error) => {
            machine.status = MachineStatus::Error(MachineError::<E>::Memory(error));
            return;
        }
    };
    let mut cursor = usize::from(pc) + 1;
    let Some(bytecode) = Bytecode::from_opcode_word(opcode_word) else {
        machine.status = MachineStatus::Error(MachineError::<E>::Decode(
            crate::DecodeError::InstructionMemoryEnded,
        ));
        return;
    };
    let mut slot = RuntimeInstruction::new(bytecode);
    let operand = if slot.has_operand() {
        let Some(operand) = read_program_word(machine, &mut cursor) else {
            machine.status = MachineStatus::Error(MachineError::<E>::Decode(
                crate::DecodeError::InstructionMemoryEnded,
            ));
            return;
        };
        Some(operand)
    } else {
        None
    };
    slot.operand = operand;
    #[cfg(feature = "source-map")]
    {
        machine.steps = machine.steps.saturating_add(1);
    }
    if let Err(error) = machine.set_next_instruction_pointer(cursor) {
        machine.status = MachineStatus::Error(MachineError::<E>::Decode(error));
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
            Err(MachineError::Stack(crate::StackError::Underflow(Some(
                CalendarTypeDescriptor::U14,
            ))))
        );
        assert_eq!(
            {
                let mut message = String::new();
                let _ = crate::diagnostic::write_machine_error(
                    &mut message,
                    MachineError::Stack(crate::StackError::Underflow(Some(
                        CalendarTypeDescriptor::U14,
                    ))),
                );
                message
            },
            alloc::format!(
                "stack underflow while expecting {:?}",
                CalendarTypeDescriptor::U14
            )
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
