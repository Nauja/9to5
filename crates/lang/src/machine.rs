use crate::bytecode::{
    branch_expression_operand_words, decode_branch_expression, decode_record_path_step,
    BranchArgKind, BranchCondition, BranchExpression, ImmediateArgKind, LabelBase, MergeMode,
    RecordPathItem, RecordPathStep,
};
use crate::bytecode::{Bytecode, BytecodeSlot, ExtendedArgKind};
use crate::memory::MemoryError;
use crate::syscall::{DefaultIoService, IoService};
use crate::syscall::{GpioService, NullGpioService, SyscallHandler, UnknownSyscallHandler};
use crate::ImmediateValue;
use crate::{CalendarValueType, Memory};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use nineto5_core::mask_for_width;
use nineto5_core::{
    cells_for_width, pack_u32_7, unpack_u32_7, ArenaIndex, ArenaWord, CalendarDay, DataPointer,
    U14, U14_MAX, U7, U7_MAX,
};

/// A resolved label or record path, always pointing at a whole day.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Resolved {
    day: U14,
    label_kind: Option<ArenaIndex>,
    reference: bool,
    resolved_value: Option<u32>,
}

fn truncate_u32(value: u32, width: u8) -> u32 {
    value & mask_for_width(width)
}

fn le_bytes_u32(value: u32, width: u8) -> Vec<u8> {
    let digits = pack_u32_7(truncate_u32(value, width));
    digits[..usize::from(cells_for_width(width))].to_vec()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineStatus {
    Running,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineError {
    InstructionMemoryEnded,
    InstructionAddressOverflow,
    StackOverflow,
    StackUnderflow,
    UnshelveAsTypeTooLargeForStack {
        type_index: ArenaIndex,
    },
    UnshelveAsCutsStackValue {
        type_index: ArenaIndex,
    },
    Syscall {
        id: U14,
    },
    UnknownSyscall {
        id: U14,
    },
    ExpectedTypeOnStack {
        syscall_id: U14,
        expected_type_index: ArenaIndex,
        actual_type_index: ArenaIndex,
    },
    Memory(MemoryError),
    InvalidValueSize,
    InvalidTypeIndex(ArenaIndex),
    UnknownLabelIndex {
        index: U14,
    },
    UnknownArrayIndexLabel,
    RecordPathAddressOverflow,
    RecordPathArrayOffsetOverflow,
    RecordPathAddressOutsideMemory,
    InvalidControlTransferTarget,
    Runtime,
}

impl MachineError {
    /// Format this error for a user-facing runtime report.
    pub fn message(self) -> String {
        match self {
            MachineError::InstructionMemoryEnded => "instruction memory ended before a return".into(),
            MachineError::InstructionAddressOverflow => "instruction address overflow".into(),
            MachineError::StackOverflow => "stack overflow".into(),
            MachineError::StackUnderflow => "stack underflow".into(),
            MachineError::UnshelveAsTypeTooLargeForStack { type_index } => {
                alloc::format!(
                    "type index {type_index} is too large for the available stack in unshelve as"
                )
            }
            MachineError::UnshelveAsCutsStackValue { type_index } => {
                alloc::format!("unshelve as type index {type_index} would cut through a stack value")
            }
            MachineError::Syscall { id } => alloc::format!("syscall {id} failed"),
            MachineError::UnknownSyscall { id } => alloc::format!("unknown syscall {id}"),
            MachineError::ExpectedTypeOnStack { syscall_id, expected_type_index, actual_type_index } => alloc::format!("syscall {syscall_id} expects type index {expected_type_index} on the stack, got type index {actual_type_index}"),
            MachineError::Memory(error) => error.message(),
            MachineError::InvalidValueSize => "typed value has an invalid size".into(),
            MachineError::InvalidTypeIndex(index) => alloc::format!("unknown calendar type index {index}"),
            MachineError::UnknownLabelIndex { index } => alloc::format!("unknown label index {index}"),
            MachineError::UnknownArrayIndexLabel => "unknown array index label".into(),
            MachineError::RecordPathAddressOverflow => "record path address overflow".into(),
            MachineError::RecordPathArrayOffsetOverflow => "record path array offset overflow".into(),
            MachineError::RecordPathAddressOutsideMemory => "record path address is outside memory".into(),
            MachineError::InvalidControlTransferTarget => "control transfer target is not an instruction label".into(),
            MachineError::Runtime => "runtime error".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyscallFlow {
    Advance,
    Keep,
    WaitForInput,
    Transferred,
}

pub trait SyscallContext {
    /// Width of the value selected by the data pointer.
    fn integer_width(&self) -> u8;
    /// Address selected by the data pointer.
    fn data_pointer(&self) -> DataPointer;
    fn pop_integer_width(&mut self, width: u8) -> Result<u32, MachineError>;
    /// Pop a scalar and return its arena-backed type descriptor.
    fn pop_scalar_calendar_type(&mut self) -> Result<(CalendarValueType, u32), MachineError>;
    fn push_scalar_value(
        &mut self,
        value: u32,
        kind: CalendarValueType,
    ) -> Result<(), MachineError>;
    fn read_data_value(&self) -> Result<(CalendarValueType, u32), MachineError>;
    fn write_data_value(&mut self, value: u32, kind: CalendarValueType)
        -> Result<(), MachineError>;
    fn push_value(&mut self, type_index: ArenaIndex, bytes: &[U7]) -> Result<(), MachineError>;
    fn read_cstring_bytes(&self, day: i32) -> Result<Vec<u8>, MachineError>;
    fn push_integer_width(&mut self, value: u32, width: u8) -> Result<(), MachineError>;
    fn push_stack_raw_byte(&mut self, value: u8) -> Result<(), MachineError>;
    fn read_day(&self, day: i32) -> Result<u8, MachineError>;
    fn write_day(&mut self, day: i32, value: u8) -> Result<(), MachineError>;
    /// Storage span of the typed value beginning at a calendar day.
    fn data_span_at(&self, day: i32) -> Option<U14>;
    /// Resolve a compact label-table index to its calendar target.
    fn get_label(&self, index: U14) -> Result<crate::Label, MemoryError>;
    fn read_typed_value_at(
        &self,
        day: i32,
        type_index: ArenaIndex,
    ) -> Result<Vec<U7>, MachineError>;
    fn pop_value(&mut self) -> Result<(ArenaIndex, Vec<U7>), MachineError>;
    fn stack_value(&self) -> Result<(ArenaIndex, Vec<U7>), MachineError>;
    fn stack_is_empty(&self) -> bool;
    fn stack_value_address(&self) -> U14;
    fn memory(&self) -> &dyn Memory;
    fn stack_trace(&self) -> Vec<ArenaIndex>;
    fn type_span(&self, index: ArenaIndex) -> Result<U14, MachineError>;
    fn same_type(&self, left: ArenaIndex, right: ArenaIndex) -> bool;
    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError>;
    fn set_status(&mut self, status: MachineStatus);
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
    pub pc: ArenaIndex,
}

#[derive(Debug, Clone)]
struct StackValue {
    type_index: ArenaIndex,
    bytes: Vec<U7>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ReturnFrame {
    pub instruction_pointer: ArenaIndex,
    pub call_site: ArenaIndex,
    pub compare_value: Option<(i32, CalendarValueType)>,
    pub data_pointer: DataPointer,
    pub data_pointer_kind: Option<ArenaIndex>,
}

/// Maximum number of nested calls supported by the machine.
pub const RETURN_STACK_CAPACITY: usize = 128;

/// Portable bytecode machine. Host I/O and other effects are delegated to `H`;
/// program storage is accessed only through `M`.
pub struct Machine<
    M: Memory,
    H: UnknownSyscallHandler = NoUnknownSyscalls,
    I: IoService = DefaultIoService,
    G: GpioService = NullGpioService,
> {
    pub memory: M,
    pub status: MachineStatus,
    pub steps: u64,
    pub blocked: bool,
    /// Small reserved message buffer so malformed bytecode can be reported
    /// even when decoding has nearly exhausted the allocator.
    /// Calendar16k day selected for data operations; never includes an hour.
    pub data_pointer: DataPointer,
    pub data_pointer_kind: Option<ArenaIndex>,
    pub compare_value: Option<(i32, CalendarValueType)>,
    pub(crate) syscall_handler: Option<SyscallHandler<H, I, G>>,
    pub instruction_pointer: ArenaIndex,
    next_instruction_pointer: ArenaIndex,
    /// Address of the first serialized value on the downward-growing stack.
    /// `U14_MAX` is the empty-stack boundary.
    pub stack_pointer: CalendarDay,
    pub return_stack: [ReturnFrame; RETURN_STACK_CAPACITY],
    return_stack_len: usize,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MachineOptions;

#[derive(Debug, Default, Clone, Copy)]
pub struct NoUnknownSyscalls;

impl UnknownSyscallHandler for NoUnknownSyscalls {
    fn dispatch_unknown(
        &self,
        _id: U14,
        _context: &mut dyn SyscallContext,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        Ok(None)
    }
}

impl<M: Memory> Machine<M, NoUnknownSyscalls, DefaultIoService> {
    pub fn from_bytecode_calendar(memory: M, options: MachineOptions) -> Self {
        Self::from_bytecode_calendar_with_services(
            memory,
            options,
            NoUnknownSyscalls,
            DefaultIoService::default(),
        )
    }
}

impl<M: Memory, I: IoService> Machine<M, NoUnknownSyscalls, I> {
    pub fn from_bytecode_calendar_with_io(memory: M, options: MachineOptions, io: I) -> Self {
        Self::from_bytecode_calendar_with_services(memory, options, NoUnknownSyscalls, io)
    }
}

impl<M: Memory, H: UnknownSyscallHandler> Machine<M, H, DefaultIoService> {
    pub fn from_bytecode_calendar_with_handler(
        memory: M,
        _options: MachineOptions,
        syscall_handler: H,
    ) -> Self {
        Self::from_bytecode_calendar_with_services(
            memory,
            _options,
            syscall_handler,
            DefaultIoService::default(),
        )
    }
}

impl<M: Memory, H: UnknownSyscallHandler, I: IoService> Machine<M, H, I> {
    pub fn from_bytecode_calendar_with_services(
        memory: M,
        _options: MachineOptions,
        syscall_handler: H,
        io_service: I,
    ) -> Self {
        Self::from_bytecode_calendar_with_services_gpio(
            memory,
            _options,
            syscall_handler,
            io_service,
            NullGpioService,
        )
    }
}

impl<M: Memory, H: UnknownSyscallHandler, I: IoService, G: GpioService> Machine<M, H, I, G> {
    pub fn return_stack_frames(&self) -> &[ReturnFrame] {
        &self.return_stack[..self.return_stack_len]
    }

    fn push_return_frame(&mut self, frame: ReturnFrame) -> Result<(), MachineError> {
        if self.return_stack_len == RETURN_STACK_CAPACITY {
            return Err(MachineError::StackOverflow);
        }
        self.return_stack[self.return_stack_len] = frame;
        self.return_stack_len += 1;
        Ok(())
    }

    /// Create a machine with default, empty memory. Hosts can fill `memory`
    /// in place, then call [`Self::start`] to begin at its configured entry.
    pub fn new_with_services_gpio(
        _options: MachineOptions,
        unknown_handler: H,
        io_service: I,
        gpio_service: G,
    ) -> Self
    where
        M: Default,
    {
        let memory = M::default();
        let syscall_handler = SyscallHandler::new(unknown_handler, io_service, gpio_service);
        syscall_handler.reset();
        let stack_pointer = memory.stack_pointer_start();
        Self {
            memory,
            status: MachineStatus::Halted,
            steps: 0,
            blocked: false,
            data_pointer: 0,
            data_pointer_kind: None,
            compare_value: None,
            syscall_handler: Some(syscall_handler),
            instruction_pointer: 0,
            next_instruction_pointer: 0,
            stack_pointer,
            return_stack: [ReturnFrame::default(); RETURN_STACK_CAPACITY],
            return_stack_len: 0,
        }
    }

    pub fn from_bytecode_calendar_with_services_gpio(
        memory: M,
        _options: MachineOptions,
        unknown_handler: H,
        io_service: I,
        gpio_service: G,
    ) -> Self {
        let syscall_handler = SyscallHandler::new(unknown_handler, io_service, gpio_service);
        syscall_handler.reset();
        let pc = ArenaIndex::from(memory.start_address());
        let stack_pointer = memory.stack_pointer_start();
        Self {
            memory,
            status: MachineStatus::Running,
            steps: 0,
            blocked: false,
            data_pointer: 0,
            data_pointer_kind: None,
            compare_value: None,
            syscall_handler: Some(syscall_handler),
            instruction_pointer: pc,
            next_instruction_pointer: pc,
            stack_pointer,
            return_stack: [ReturnFrame::default(); RETURN_STACK_CAPACITY],
            return_stack_len: 0,
        }
    }

    /// Restart execution from the entry address in the current memory image.
    /// Call this after loading an image into `memory` created with
    /// [`Self::new_with_services_gpio`].
    pub fn start(&mut self) {
        let pc = ArenaIndex::from(self.memory.start_address());
        self.instruction_pointer = pc;
        self.next_instruction_pointer = pc;
        self.status = MachineStatus::Running;
        self.steps = 0;
        self.blocked = false;
        self.data_pointer = 0;
        self.data_pointer_kind = None;
        self.compare_value = None;
        self.stack_pointer = self.memory.stack_pointer_start();
        self.return_stack_len = 0;
        if let Some(handler) = self.syscall_handler.as_ref() {
            handler.reset();
        }
    }

    /// Print the retained failure, including an address-only call trace, via
    /// the configured host I/O service. This uses a fixed stack buffer so the
    /// failure path does not need to allocate another trace vector.
    pub fn report_error(&self) {
        let MachineStatus::Error(error) = self.status else {
            return;
        };
        let Some(handler) = self.syscall_handler.as_ref() else {
            return;
        };
        let mut trace = [0; RETURN_STACK_CAPACITY + 1];
        let mut len = 0;
        for frame in self.return_stack_frames().iter().rev() {
            trace[len] = frame.call_site;
            len += 1;
        }
        trace[len] = self.instruction_pointer;
        len += 1;
        handler.report_machine_error(&trace[..len], error);
    }
}

impl<M: Memory, H: UnknownSyscallHandler, I: IoService> Machine<M, H, I, NullGpioService> {}

impl<M: Memory, H: UnknownSyscallHandler, I: IoService, G: GpioService> Machine<M, H, I, G> {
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
    pub fn consult_label(&mut self, index: U14) -> Result<(), MachineError> {
        let target = self
            .memory
            .get_label(index)
            .map_err(|_| MachineError::Runtime)?;
        if self.memory.get_type(ArenaIndex::from(target.kind)).ok()
            != Some(CalendarValueType::Label)
        {
            return Err(MachineError::Runtime);
        }
        let target_pc = ArenaIndex::from(target.day);
        self.push_return_frame(ReturnFrame {
            instruction_pointer: self.next_instruction_pointer,
            call_site: self.instruction_pointer,
            compare_value: self.compare_value,
            data_pointer: self.data_pointer,
            data_pointer_kind: self.data_pointer_kind,
        })?;
        self.commit_pc(target_pc);
        self.status = MachineStatus::Running;
        self.blocked = false;
        Ok(())
    }

    /// Syscall at the current instruction when it has a statically encoded ID.
    pub fn next_static_syscall(&self) -> Option<U14> {
        let (slot, _) = decode_instruction(&self.memory, self.instruction_pointer)?;
        match slot.bytecode {
            Bytecode::DispatchSyscall(id) => Some(U14::from(id)),
            Bytecode::DispatchImmediate(ImmediateArgKind::U14) => slot.operand,
            _ => None,
        }
    }

    /// Access the host syscall handler for lifecycle configuration.
    pub fn with_syscall_handler<Output>(&self, f: impl FnOnce(&H) -> Output) -> Output {
        f(&self
            .syscall_handler
            .as_ref()
            .expect("syscall handler is available")
            .unknown)
    }

    /// Dispatch a host syscall outside the instruction stream.
    /// Used by the host frame driver for presentation and vblank after Update.
    pub fn dispatch_host_syscall(&mut self, id: U14) -> Result<(), MachineError> {
        let handler = self
            .syscall_handler
            .take()
            .expect("syscall handler is available");
        let result = handler.dispatch(id, self);
        self.syscall_handler = Some(handler);
        match result? {
            Some(SyscallFlow::Advance) => Ok(()),
            Some(_) => Err(MachineError::Runtime),
            None => Err(MachineError::Runtime),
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
        self.data_kind().width_bits().unwrap_or(7)
    }
    fn commit(&mut self) {
        self.instruction_pointer = self.next_instruction_pointer;
    }
    fn commit_pc(&mut self, pc: ArenaIndex) {
        self.instruction_pointer = pc;
        self.next_instruction_pointer = pc;
    }
    fn halt(&mut self) {
        self.status = MachineStatus::Halted;
    }
    fn fail_at(&mut self, _instruction_pointer: ArenaIndex, error: MachineError) {
        self.status = MachineStatus::Error(error);
    }
    fn is_running(&self) -> bool {
        self.status == MachineStatus::Running
    }
    fn fetch_instruction(&self) -> Option<(BytecodeSlot, ArenaIndex)> {
        decode_instruction(&self.memory, self.instruction_pointer)
    }
    fn data_type_index(&self) -> ArenaIndex {
        self.data_pointer_kind.unwrap_or(3)
    }
    fn data_kind(&self) -> CalendarValueType {
        self.memory
            .get_type(self.data_type_index())
            .unwrap_or(CalendarValueType::U7)
    }
    fn aim_data_pointer(&mut self, target: &Resolved) -> Result<(), MachineError> {
        if target
            .label_kind
            .and_then(|kind| self.memory.get_type(kind).ok())
            == Some(CalendarValueType::Label)
        {
            return Err(MachineError::Runtime);
        }
        self.data_pointer = target.day;
        self.data_pointer_kind = target.label_kind;
        Ok(())
    }
    fn resolve_target(&self, base: LabelBase) -> Result<Resolved, MachineError> {
        let index = base.index();
        let label = self
            .memory
            .get_label(index)
            .map_err(|_| MachineError::UnknownLabelIndex { index })?;
        Ok(Resolved {
            day: label.day,
            label_kind: Some(ArenaIndex::from(label.kind)),
            reference: false,
            resolved_value: None,
        })
    }

    fn read_kind_u32(&self, day: i32, kind: CalendarValueType) -> Result<u32, MachineError> {
        let width = kind.width_bits().ok_or_else(|| MachineError::Runtime)?;
        let count = width_byte_count(width);
        let mut cells = [0u8; 4];
        let start = U14::try_from(day).map_err(|_| MachineError::Runtime)?;
        self.memory
            .read_low_bytes(start, &mut cells[..count])
            .map_err(|_| MachineError::Runtime)?;
        Ok(unpack_u32_7(&cells[..count]) & mask_for_width(width))
    }

    fn type_span(&self, type_index: ArenaIndex) -> Result<usize, MachineError> {
        self.memory
            .get_type_span(type_index)
            .map(|span| usize::from(span.max(1)))
            .map_err(|_| MachineError::Runtime)
    }

    fn calendar_type(&self, index: ArenaIndex) -> Option<CalendarValueType> {
        CalendarValueType::from_table(index, &mut |index| self.memory.get_type(index).ok())
    }

    fn memory_type_span(&self, type_index: ArenaIndex) -> Result<usize, MemoryOperationError> {
        self.memory
            .get_type_span(type_index)
            .map(|span| usize::from(span.max(1)))
            .map_err(|_| MemoryOperationError::InvalidValueSize)
    }

    fn write_bytes(
        &mut self,
        start: CalendarDay,
        bytes: &[U7],
    ) -> Result<(), MemoryOperationError> {
        if !valid_day_range(start, bytes.len()) {
            return Err(MemoryError::OutOfRange.into());
        }
        self.memory.write_low_bytes(start, bytes)?;
        Ok(())
    }

    fn clear_days(&mut self, start: CalendarDay, count: usize) -> Result<(), MemoryOperationError> {
        if !valid_day_range(start, count) {
            return Err(MemoryError::OutOfRange.into());
        }
        let zeros = vec![0; count];
        self.memory.write_low_bytes(start, &zeros)?;
        Ok(())
    }

    fn set_bits(&mut self, day: CalendarDay, mask: U7) -> Result<(), MemoryOperationError> {
        let value = self.memory.read_low_byte(day)? | (mask & 0x7f);
        self.memory.write_low_byte(day, value)?;
        Ok(())
    }

    fn clear_bits(&mut self, start: CalendarDay, masks: &[U7]) -> Result<(), MemoryOperationError> {
        if !valid_day_range(start, masks.len()) {
            return Err(MemoryError::OutOfRange.into());
        }
        if masks.iter().all(|&mask| mask == 0) {
            return Ok(());
        }
        let mut bytes = vec![0; masks.len()];
        self.memory.read_low_bytes(start, &mut bytes)?;
        for (value, &mask) in bytes.iter_mut().zip(masks) {
            *value &= !mask;
        }
        self.memory.write_low_bytes(start, &bytes)?;
        Ok(())
    }

    fn serialize_value(
        &mut self,
        source: CalendarDay,
        destination: CalendarDay,
        type_index: ArenaIndex,
    ) -> Result<(), MemoryOperationError> {
        self.calendar_type(type_index)
            .ok_or(MemoryOperationError::InvalidTypeIndex(type_index))?;
        let payload_len = self.memory_type_span(type_index)?;
        if !valid_day_range(source, payload_len) || !valid_day_range(destination, payload_len) {
            return Err(MemoryError::OutOfRange.into());
        }
        check_day_range(destination, payload_len)?;
        if let Some(kind) = self.calendar_type(type_index) {
            if !kind.is_composite() {
                if let Some(width) = kind.width_bits() {
                    let count = width_byte_count(width);
                    if count <= 4 && payload_len == count {
                        let mut payload = [0; 4];
                        self.memory.read_low_bytes(source, &mut payload[..count])?;
                        return self
                            .serialize_payload(destination, type_index, &payload[..count]);
                    }
                }
            }
        }
        let mut words = Vec::with_capacity(payload_len);
        words.resize(payload_len, 0);
        self.memory.read_words(source, &mut words)?;
        if let Some(first_word) = words.first_mut() {
            *first_word = (U14::from(type_index & 0x7f) << 7) | (*first_word & 0x7f);
        }
        self.memory.write_words(destination, &words)?;
        Ok(())
    }

    fn read_serialized_value(
        &self,
        source: CalendarDay,
    ) -> Result<(ArenaIndex, Vec<U7>, usize), MemoryOperationError> {
        let type_index = self.memory.read_high_byte(source)? as ArenaIndex;
        self.calendar_type(type_index)
            .ok_or(MemoryOperationError::InvalidTypeIndex(type_index))?;
        let payload_len = self.memory_type_span(type_index)?;
        if !valid_day_range(source, payload_len) {
            return Err(MemoryError::OutOfRange.into());
        }
        let mut payload = Vec::with_capacity(payload_len);
        payload.resize(payload_len, 0);
        self.memory.read_low_bytes(source, &mut payload)?;
        Ok((type_index, payload, payload_len))
    }

    fn deserialize_value(
        &mut self,
        destination: CalendarDay,
        destination_type: ArenaIndex,
        source: CalendarDay,
        source_type_override: Option<ArenaIndex>,
    ) -> Result<usize, MemoryOperationError> {
        let source_type = match source_type_override {
            Some(source_type) => source_type,
            None => self.memory.read_high_byte(source)? as ArenaIndex,
        };
        let source_kind = self
            .calendar_type(source_type)
            .ok_or(MemoryOperationError::InvalidTypeIndex(source_type))?;
        let destination_kind = self
            .calendar_type(destination_type)
            .ok_or(MemoryOperationError::InvalidTypeIndex(destination_type))?;
        let source_len = self.memory_type_span(source_type)?;
        if !valid_day_range(source, source_len) {
            return Err(MemoryError::OutOfRange.into());
        }
        if !source_kind.is_composite() && !destination_kind.is_composite() {
            if let (Some(source_width), Some(destination_width)) =
                (source_kind.width_bits(), destination_kind.width_bits())
            {
                let source_count = width_byte_count(source_width);
                let destination_count = width_byte_count(destination_width);
                if source_count <= 4
                    && destination_count <= 4
                    && source_len == source_count
                    && self.memory_type_span(destination_type)? == destination_count
                {
                    let mut source_payload = [0; 4];
                    self.memory
                        .read_low_bytes(source, &mut source_payload[..source_count])?;
                    let raw = decode_scalar(&source_payload[..source_count], source_kind)?;
                    let converted = source_kind
                        .cast_to(destination_kind, raw)
                        .ok_or(MemoryOperationError::InvalidValueSize)?;
                    let destination_payload = pack_u32_7(converted);
                    if !valid_day_range(destination, destination_count) {
                        return Err(MemoryError::OutOfRange.into());
                    }
                    check_day_range(destination, destination_count)?;
                    self.memory
                        .write_low_bytes(destination, &destination_payload[..destination_count])?;
                    return Ok(source_len);
                }
            }
        }
        let mut source_payload = Vec::with_capacity(source_len);
        source_payload.resize(source_len, 0);
        self.memory.read_low_bytes(source, &mut source_payload)?;
        let payload = if is_aggregate_type(destination_kind) {
            if !aggregate_types_compatible(destination_type, source_type) {
                return Err(MemoryOperationError::InvalidValueSize);
            }
            let destination_len = self.memory_type_span(destination_type)?;
            source_payload
                .into_iter()
                .take(destination_len)
                .chain(core::iter::repeat(0))
                .take(destination_len)
                .collect::<Vec<_>>()
        } else {
            if is_aggregate_type(source_kind) {
                return Err(MemoryOperationError::InvalidValueSize);
            }
            let raw = decode_scalar(&source_payload, source_kind)?;
            let converted = source_kind
                .cast_to(destination_kind, raw)
                .ok_or(MemoryOperationError::InvalidValueSize)?;
            encode_scalar(converted, destination_kind)?
        };
        if !valid_day_range(destination, payload.len()) {
            return Err(MemoryError::OutOfRange.into());
        }
        check_day_range(destination, payload.len())?;
        self.memory.write_low_bytes(destination, &payload)?;
        Ok(source_len)
    }

    fn serialize_payload(
        &mut self,
        destination: CalendarDay,
        type_index: ArenaIndex,
        payload: &[U7],
    ) -> Result<(), MemoryOperationError> {
        self.calendar_type(type_index)
            .ok_or(MemoryOperationError::InvalidTypeIndex(type_index))?;
        if payload.len() != self.memory_type_span(type_index)? {
            return Err(MemoryOperationError::InvalidValueSize);
        }
        if !valid_day_range(destination, payload.len()) {
            return Err(MemoryError::OutOfRange.into());
        }
        check_day_range(destination, payload.len())?;
        for (offset, &byte) in payload.iter().enumerate() {
            let type_bits = if offset == 0 {
                U14::from(type_index & 0x7f) << 7
            } else {
                0
            };
            self.memory.write_word(
                (usize::from(destination) + offset) as U14,
                type_bits | U14::from(byte & 0x7f),
            )?;
        }
        Ok(())
    }

    fn copy_days(
        &mut self,
        source: CalendarDay,
        destination: CalendarDay,
        count: usize,
    ) -> Result<(), MemoryOperationError> {
        if !valid_day_range(source, count) || !valid_day_range(destination, count) {
            return Err(MemoryError::OutOfRange.into());
        }
        check_day_range(destination, count)?;
        let snapshot = (0..count)
            .map(|offset| {
                self.memory
                    .read_low_byte((usize::from(source) + offset) as CalendarDay)
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.write_bytes(destination, &snapshot)
    }

    fn same_calendar_type(&self, left: ArenaIndex, right: ArenaIndex) -> bool {
        let mut pending = alloc::vec![(left, right)];
        let mut checked = Vec::new();

        while let Some((left_index, right_index)) = pending.pop() {
            if left_index == right_index || checked.contains(&(left_index, right_index)) {
                continue;
            }
            checked.push((left_index, right_index));

            let left_type = CalendarValueType::from_table(left_index, &mut |index| {
                self.memory.get_type(index).ok()
            });
            let right_type = CalendarValueType::from_table(right_index, &mut |index| {
                self.memory.get_type(index).ok()
            });
            let (Some(left_type), Some(right_type)) = (left_type, right_type) else {
                return false;
            };

            if let (Some(left_inner), Some(right_inner)) =
                (left_type.pointer_target(), right_type.pointer_target())
            {
                pending.push((ArenaIndex::from(left_inner), ArenaIndex::from(right_inner)));
            } else if let (Some(left_inner), Some(right_inner)) =
                (left_type.array_element(), right_type.array_element())
            {
                pending.push((ArenaIndex::from(left_inner), ArenaIndex::from(right_inner)));
            } else if let (Some(left_record), Some(right_record)) =
                (left_type.record_index(), right_type.record_index())
            {
                if left_record != right_record {
                    return false;
                }
            } else if left_type != right_type {
                return false;
            }
        }

        true
    }

    fn write_kind_u32(
        &mut self,
        day: i32,
        kind: CalendarValueType,
        value: u32,
    ) -> Result<(), MachineError> {
        let width = kind.width_bits().ok_or_else(|| MachineError::Runtime)?;
        let count = width_byte_count(width);
        let bytes = pack_u32_7(value & mask_for_width(width));
        let start = U14::try_from(day)
            .ok()
            .filter(|&day| day <= U14_MAX)
            .ok_or_else(|| MachineError::Runtime)?;
        self.write_bytes(start, &bytes[..count])
            .map_err(memory_operation_error)
    }

    fn read_width_u32(&self, day: i32) -> Result<u32, MachineError> {
        self.read_kind_u32(day, self.data_kind())
    }
    fn write_width_u32(&mut self, day: i32, value: u32) -> Result<(), MachineError> {
        self.write_kind_u32(day, self.data_kind(), value)
    }
    fn read_operand_u32(&self, source: &Resolved) -> Result<u32, MachineError> {
        if let Some(value) = source.resolved_value {
            return cast_type(CalendarValueType::U14, self.data_kind(), value);
        }
        if source.reference {
            return cast_type(
                CalendarValueType::U14,
                self.data_kind(),
                u32::from(source.day),
            );
        }
        let kind = self
            .memory
            .get_type(source.label_kind.unwrap_or_else(|| self.data_type_index()))
            .unwrap_or_else(|_| self.data_kind());
        let raw = self.read_kind_u32(i32::from(source.day), kind)?;
        cast_type(kind, self.data_kind(), raw)
    }
    fn read_dispatch_id(&self, source: &Resolved) -> Result<U14, MachineError> {
        let raw = self.read_operand_u32(source)?;
        U14::try_from(raw & U14_MAX as u32).map_err(|_| MachineError::Runtime)
    }

    fn store_book_result_u32(&mut self, value: u32) -> Result<(), MachineError> {
        let kind = self.data_kind();
        let start = self.data_pointer;
        let span = self.type_span(self.data_type_index())?;
        self.clear_days(start, span)
            .map_err(memory_operation_error)?;
        self.write_kind_u32(i32::from(start), kind, value)
    }

    fn book_not_u32(&mut self, value: u32) -> Result<(), MachineError> {
        let width = self.int_width();
        self.store_book_result_u32(u32::from(value & mask_for_width(width) == 0))
    }
    fn book_flip_u32(&mut self, value: u32) -> Result<(), MachineError> {
        let width = self.int_width();
        self.store_book_result_u32(!value & mask_for_width(width))
    }
    fn arith_book_u32(&mut self, value: u32, add: bool) -> Result<(), MachineError> {
        let day = i32::from(self.data_pointer);
        let width = self.int_width();
        let old = self.read_width_u32(day)?;
        let mask = mask_for_width(width);
        let result = if add {
            old.wrapping_add(value)
        } else {
            old.wrapping_sub(value)
        } & mask;
        self.write_width_u32(day, result)
    }
    fn arith_book_from_addr(&mut self, address: LabelBase, add: bool) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        let value = self.read_operand_u32(&source)?;
        self.arith_book_u32(value, add)
    }
    fn inc_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let day = i32::from(target.day);
        let value = self.read_width_u32(day)?.wrapping_add(1) & mask_for_width(self.int_width());
        self.write_width_u32(day, value)
    }
    fn dec_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let day = i32::from(target.day);
        let value = self.read_width_u32(day)?.wrapping_sub(1) & mask_for_width(self.int_width());
        self.write_width_u32(day, value)
    }

    fn transfer(&mut self, address: LabelBase, _move: bool) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        self.transfer_targets(source, false)
    }
    fn transfer_targets(&mut self, source: Resolved, _move: bool) -> Result<(), MachineError> {
        let destination = i32::from(self.data_pointer);
        let destination_kind = self.data_kind();
        if source.reference {
            let value = u32::from(source.day);
            let span = self.type_span(self.data_type_index())?;
            self.clear_days(self.data_pointer, span)
                .map_err(memory_operation_error)?;
            return self.write_kind_u32(
                destination,
                destination_kind,
                cast_type(CalendarValueType::U14, destination_kind, value)?,
            );
        }
        let source_type = source.label_kind.unwrap_or_else(|| self.data_type_index());
        let source_declared = self
            .memory
            .get_type(source_type)
            .map_err(|_| MachineError::Runtime)?;
        let is_aggregate = CalendarValueType::is_composite;
        if is_aggregate(source_declared) && is_aggregate(destination_kind) {
            if source_type != self.data_type_index() {
                return Err(MachineError::Runtime);
            }
            let span = self.type_span(self.data_type_index())?;
            return self
                .copy_days(source.day, self.data_pointer, span)
                .map_err(memory_operation_error);
        }
        if source_declared.is_record() || destination_kind.is_record() {
            return Err(MachineError::Runtime);
        }

        let raw = self.read_kind_u32(i32::from(source.day), source_declared)?;
        let value = cast_type(source_declared, destination_kind, raw)?;
        let span = self.type_span(self.data_type_index())?;
        self.clear_days(self.data_pointer, span)
            .map_err(memory_operation_error)?;
        self.write_kind_u32(destination, destination_kind, value)
    }
    fn combine(&mut self, op: CombineOp, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        self.combine_targets(op, source)
    }
    fn combine_targets(&mut self, op: CombineOp, source: Resolved) -> Result<(), MachineError> {
        let width = self.int_width();
        let destination = i32::from(self.data_pointer);
        let left = self.read_width_u32(destination)?;
        let right = self.read_operand_u32(&source)?;
        let value = match op {
            CombineOp::Union => left | right,
            CombineOp::Xor => left ^ right,
            CombineOp::Intersect => left & right,
        } & mask_for_width(width);
        self.write_width_u32(destination, value)
    }
    fn swap(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        self.swap_targets(source)
    }
    fn swap_targets(&mut self, a: Resolved) -> Result<(), MachineError> {
        let kind_a = self
            .memory
            .get_type(a.label_kind.unwrap_or_else(|| self.data_type_index()))
            .unwrap_or_else(|_| self.data_kind());
        let kind_b = self.data_kind();
        let a_day = i32::from(a.day);
        let b_day = i32::from(self.data_pointer);
        let va = self.read_kind_u32(a_day, kind_a)?;
        let vb = self.read_kind_u32(b_day, kind_b)?;
        self.write_kind_u32(a_day, kind_a, cast_type(kind_b, kind_a, vb)?)?;
        self.write_kind_u32(b_day, kind_b, cast_type(kind_a, kind_b, va)?)
    }
    fn shift_events_hours(&mut self, shift: i32, roll: bool) -> Result<(), MachineError> {
        let day = i32::from(self.data_pointer);
        let width = self.int_width();
        let bits = usize::from(width);
        let mask = mask_for_width(width);
        let value = self.read_width_u32(day)? & mask;
        let count = (shift.unsigned_abs() as usize).min(bits);
        let result = if count == 0 {
            value
        } else if shift >= 0 {
            if roll && bits != 0 {
                ((value << count) | (value >> (bits - count))) & mask
            } else {
                value.wrapping_shl(count as u32) & mask
            }
        } else if roll && bits != 0 {
            ((value >> count) | (value << (bits - count))) & mask
        } else {
            value >> count
        };
        self.write_width_u32(day, result)
    }
    fn shelve_range_typed(&mut self, day: i32, type_index: ArenaIndex) -> Result<(), MachineError> {
        let span = self.type_span(type_index)?;
        let source = U14::try_from(day).map_err(|_| MachineError::Runtime)?;
        let encoded_len = span;
        let destination = self.reserve_stack_range(encoded_len)?;
        self.serialize_value(source, destination, type_index)
            .map_err(memory_operation_error)?;
        self.stack_pointer = destination;
        Ok(())
    }
    fn unshelve_range_typed(
        &mut self,
        day: i32,
        destination_type: ArenaIndex,
        source_type_override: Option<ArenaIndex>,
    ) -> Result<(), MachineError> {
        if self.stack_is_empty() {
            return Err(MachineError::StackUnderflow);
        }
        let start = usize::try_from(day).map_err(|_| MachineError::Runtime)?;
        let source = self.stack_pointer;
        if let Some(source_type) = source_type_override {
            self.check_unshelve_as_span(source, source_type)?;
        }
        let encoded_len = self
            .deserialize_value(
                U14::try_from(start).map_err(|_| MachineError::Runtime)?,
                destination_type,
                source,
                source_type_override,
            )
            .map_err(memory_operation_error)?;
        self.clear_stack_top_word()?;
        self.advance_stack_pointer(encoded_len)
    }
    fn check_unshelve_as_span(
        &self,
        source: CalendarDay,
        source_type: ArenaIndex,
    ) -> Result<(), MachineError> {
        let span = self.type_span(source_type)?;
        let top = usize::from(source);
        let stack_end = usize::from(self.memory.stack_pointer_start());
        let available = stack_end.saturating_sub(top);
        if span > available {
            return Err(MachineError::UnshelveAsTypeTooLargeForStack {
                type_index: source_type,
            });
        }
        if span < available {
            let next =
                top.checked_add(span)
                    .ok_or(MachineError::UnshelveAsTypeTooLargeForStack {
                        type_index: source_type,
                    })?;
            let next =
                U14::try_from(next).map_err(|_| MachineError::UnshelveAsTypeTooLargeForStack {
                    type_index: source_type,
                })?;
            if self.memory.read_high_byte(next).map_err(memory_error)? == 0 {
                return Err(MachineError::UnshelveAsCutsStackValue {
                    type_index: source_type,
                });
            }
        }
        Ok(())
    }
    fn push_stack_integer(
        &mut self,
        value: u32,
        kind: CalendarValueType,
    ) -> Result<(), MachineError> {
        let width = kind.width_bits().ok_or_else(|| MachineError::Runtime)?;
        let count = width_byte_count(width);
        let packed = pack_u32_7(value & mask_for_width(width));
        self.push_stack_payload(kind, &packed[..count])
    }
    fn push_stack_width(&mut self, value: u32, width: u8) -> Result<(), MachineError> {
        self.push_stack_integer(value, integer_label_kind(width, false))
    }
    fn push_stack_payload(
        &mut self,
        kind: CalendarValueType,
        bytes: &[U7],
    ) -> Result<(), MachineError> {
        let type_index = CalendarValueType::index_of_type_with(kind, &mut |index| {
            self.memory.get_type(index).ok()
        })
        .ok_or_else(|| MachineError::Runtime)?;
        self.push_stack_payload_index(type_index, bytes)
    }

    fn push_stack_payload_index(
        &mut self,
        type_index: ArenaIndex,
        bytes: &[U7],
    ) -> Result<(), MachineError> {
        let destination = self.reserve_stack_range(bytes.len())?;
        self.serialize_payload(destination, type_index, bytes)
            .map_err(memory_operation_error)?;
        self.stack_pointer = destination;
        Ok(())
    }

    fn reserve_stack_range(&self, encoded_len: usize) -> Result<U14, MachineError> {
        let top = usize::from(self.stack_pointer);
        if encoded_len == 0 || encoded_len > top {
            return Err(MachineError::StackOverflow);
        }
        let new_top = top - encoded_len;
        let destination = U14::try_from(new_top).map_err(|_| MachineError::StackOverflow)?;
        Ok(destination)
    }

    fn advance_stack_pointer(&mut self, encoded_len: usize) -> Result<(), MachineError> {
        let next = usize::from(self.stack_pointer)
            .checked_add(encoded_len)
            .filter(|address| *address <= usize::from(self.memory.stack_pointer_start()))
            .ok_or(MachineError::StackOverflow)?;
        self.stack_pointer = next as U14;
        Ok(())
    }

    fn clear_stack_top_word(&mut self) -> Result<(), MachineError> {
        self.memory
            .write_word(self.stack_pointer, 0)
            .map_err(memory_error)
    }

    fn stack_is_empty(&self) -> bool {
        self.stack_pointer == self.memory.stack_pointer_start()
    }

    fn pop_stack_record(&mut self) -> Result<StackValue, MachineError> {
        if self.stack_is_empty() {
            return Err(MachineError::StackUnderflow);
        }
        let (type_index, bytes, encoded_len) = self
            .read_serialized_value(self.stack_pointer)
            .map_err(memory_operation_error)?;
        self.clear_stack_top_word()?;
        self.advance_stack_pointer(encoded_len)?;
        Ok(StackValue { type_index, bytes })
    }
    fn pop_return_frame(&mut self) -> Option<ReturnFrame> {
        if self.return_stack_len == 0 {
            return None;
        }
        self.return_stack_len -= 1;
        Some(self.return_stack[self.return_stack_len])
    }

    fn record_path_target(
        &self,
        base: LabelBase,
        path: &[RecordPathItem],
        final_type: U14,
    ) -> Result<Resolved, MachineError> {
        let index = base.index();
        let label = self
            .memory
            .get_label(index)
            .map_err(|_| MachineError::UnknownLabelIndex { index })?;
        let mut address = i32::from(label.day);
        let mut referenced = false;
        let mut resolved_value = None;
        for item in path {
            match item.step {
                RecordPathStep::Offset => {
                    let offset = item.operand.ok_or_else(|| MachineError::Runtime)?;
                    address = address
                        .checked_add(i32::from(offset))
                        .ok_or_else(|| MachineError::RecordPathAddressOverflow)?;
                }
                RecordPathStep::IndexLabel => {
                    let label_index = item.operand.ok_or_else(|| MachineError::Runtime)?;
                    let stride = item.scale.ok_or_else(|| MachineError::Runtime)?;
                    let limit = item.limit.ok_or_else(|| MachineError::Runtime)?;
                    let target = self
                        .memory
                        .get_label(label_index)
                        .map_err(|_| MachineError::UnknownArrayIndexLabel)?;
                    let index_kind =
                        CalendarValueType::from_table(ArenaIndex::from(target.kind), &mut |i| {
                            self.memory.get_type(i).ok()
                        })
                        .ok_or_else(|| MachineError::Runtime)?;
                    if !matches!(
                        index_kind,
                        CalendarValueType::U7
                            | CalendarValueType::I7
                            | CalendarValueType::U14
                            | CalendarValueType::I14
                    ) {
                        return Err(MachineError::Runtime);
                    }
                    let width = index_kind.width_bits().unwrap_or(14);
                    let raw = self.read_kind_u32(i32::from(target.day), index_kind)?;
                    let value = if index_kind.is_signed() {
                        signed_by_width(raw, width)
                    } else {
                        raw as i32
                    };
                    if value < 0 || value >= i32::from(limit) {
                        return Err(MachineError::Runtime);
                    }
                    let displacement = value
                        .checked_mul(i32::from(stride))
                        .ok_or_else(|| MachineError::RecordPathArrayOffsetOverflow)?;
                    address = address
                        .checked_add(displacement)
                        .ok_or_else(|| MachineError::RecordPathAddressOverflow)?;
                }
                RecordPathStep::Dereference => {
                    address = self.read_kind_u32(address, CalendarValueType::U14)? as i32;
                }
                RecordPathStep::Reference => referenced = true,
                RecordPathStep::Length => {
                    let length = item.operand.ok_or_else(|| MachineError::Runtime)?;
                    resolved_value = Some(u32::from(length));
                }
                RecordPathStep::Stop => break,
            }
        }
        let address =
            U14::try_from(address).map_err(|_| MachineError::RecordPathAddressOutsideMemory)?;
        let kind = CalendarValueType::from_table(final_type, &mut |index| {
            self.memory.get_type(index).ok()
        })
        .ok_or_else(|| MachineError::Runtime)?;
        if referenced && !kind.is_pointer() {
            return Err(MachineError::Runtime);
        }
        Ok(Resolved {
            day: address,
            label_kind: Some(final_type),
            reference: referenced,
            resolved_value,
        })
    }

    fn run_control_transfer_target(
        &mut self,
        target: Resolved,
        branch: BranchCond,
        consult: bool,
        here: ArenaIndex,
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
        if target
            .label_kind
            .and_then(|kind| self.memory.get_type(kind).ok())
            != Some(CalendarValueType::Label)
        {
            return Err(MachineError::InvalidControlTransferTarget);
        }
        let target_pc = ArenaIndex::from(day);
        if consult {
            self.push_return_frame(ReturnFrame {
                instruction_pointer: self.next_instruction_pointer,
                call_site: here,
                compare_value: self.compare_value,
                data_pointer: self.data_pointer,
                data_pointer_kind: self.data_pointer_kind,
            })?;
        }
        self.commit_pc(target_pc);
        Ok(())
    }
}

fn width_byte_count(width: u8) -> usize {
    usize::from(cells_for_width(width))
}

impl core::fmt::Display for MachineError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.message())
    }
}

impl core::error::Error for MachineError {}

fn read_arena_word<M: Memory>(memory: &M, cursor: &mut usize) -> Option<ArenaWord> {
    if *cursor >= memory.rom_end() {
        return None;
    }
    let index = U14::try_from(*cursor).ok()?;
    if index > U14_MAX {
        return None;
    }
    let word = memory.read_word(index).ok()?;
    *cursor = cursor.checked_add(1)?;
    Some(word)
}

fn read_branch_expression<M: Memory>(memory: &M, cursor: &mut usize) -> Option<BranchExpression> {
    let id = read_arena_word(memory, cursor)?;
    let operand_words = branch_expression_operand_words(id)?;
    let mut words = [0; 3];
    words[0] = id;
    for index in 1..=operand_words {
        words[index] = read_arena_word(memory, cursor)?;
    }
    decode_branch_expression(&words[..operand_words + 1]).map(|(expression, _)| expression)
}

fn read_record_path<M: Memory>(
    memory: &M,
    cursor: &mut usize,
) -> Option<(smallvec::SmallVec<[RecordPathItem; 4]>, U14)> {
    // A valid source path is normally only a few steps long. Bound malformed
    // bytecode that contains no Stop marker so it cannot consume the whole
    // heap while scanning zero-filled words that decode as Offset opcodes.
    const MAX_RECORD_PATH_ITEMS: usize = 256;
    let mut path = smallvec::SmallVec::new();
    loop {
        let step = decode_record_path_step(read_arena_word(memory, cursor)?)?;
        if matches!(step, RecordPathStep::Stop) {
            return Some((path, read_arena_word(memory, cursor)?));
        }
        let (operand, scale, limit) = match step {
            RecordPathStep::Offset | RecordPathStep::Length => {
                (Some(read_arena_word(memory, cursor)?), None, None)
            }
            RecordPathStep::IndexLabel => (
                Some(read_arena_word(memory, cursor)?),
                Some(read_arena_word(memory, cursor)?),
                Some(read_arena_word(memory, cursor)?),
            ),
            RecordPathStep::Reference => (None, None, None),
            _ => (None, None, None),
        };
        if path.len() >= MAX_RECORD_PATH_ITEMS {
            return None;
        }
        // A malformed or truncated path must fail decoding instead of growing
        // this Vec until the embedded host runs out of heap.
        path.try_reserve(1).ok()?;
        path.push(RecordPathItem {
            step,
            operand,
            scale,
            limit,
        });
        if matches!(step, RecordPathStep::Length) {
            // U14 is the sixth primitive type (primitive arena index 5).
            return Some((path, 5));
        }
    }
}

fn decode_instruction<M: Memory>(memory: &M, pc: ArenaIndex) -> Option<(BytecodeSlot, ArenaIndex)> {
    let start = usize::from(pc);
    let mut cursor = start;
    let opcode_id = read_arena_word(memory, &mut cursor)?;
    let opcode_argument = if Bytecode::opcode_has_argument(opcode_id) {
        Some(read_arena_word(memory, &mut cursor)?)
    } else {
        None
    };
    let compact = Bytecode::from_opcode_words(opcode_id, opcode_argument)?;
    let payload = if compact.has_operand() {
        Some(read_arena_word(memory, &mut cursor)?)
    } else {
        None
    };
    let (extra_args, extra_args_type) =
        if compact.extended_kind() == Some(ExtendedArgKind::RecordField) {
            read_record_path(memory, &mut cursor)?
        } else {
            (smallvec::SmallVec::new(), 0)
        };
    let branch_expression = if compact.has_branch_expression() {
        Some(read_branch_expression(memory, &mut cursor)?)
    } else {
        None
    };
    let (branch_record_path, branch_record_path_type) = if branch_expression
        .as_ref()
        .is_some_and(BranchExpression::has_record_field)
    {
        read_record_path(memory, &mut cursor)?
    } else {
        (smallvec::SmallVec::new(), 0)
    };
    if compact.extended_kind() != Some(ExtendedArgKind::RecordField) && !extra_args.is_empty() {
        return None;
    }
    let words = ArenaIndex::try_from(cursor.checked_sub(start)?).ok()?;
    let mut slot = BytecodeSlot::new(compact).with_extra_args(extra_args);
    slot.extra_args_type =
        (compact.extended_kind() == Some(ExtendedArgKind::RecordField)).then_some(extra_args_type);
    slot.operand = payload;
    slot.branch_expression = branch_expression;
    slot.branch_record_path = branch_record_path;
    slot.branch_record_path_type = branch_expression
        .as_ref()
        .is_some_and(BranchExpression::has_record_field)
        .then_some(branch_record_path_type);
    Some((slot, words))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MemoryOperationError {
    Memory(MemoryError),
    InvalidValueSize,
    InvalidTypeIndex(ArenaIndex),
}

impl From<MemoryError> for MemoryOperationError {
    fn from(error: MemoryError) -> Self {
        Self::Memory(error)
    }
}

fn memory_error(error: MemoryError) -> MachineError {
    MachineError::Memory(error)
}

fn memory_operation_error(error: MemoryOperationError) -> MachineError {
    let error = match error {
        MemoryOperationError::Memory(error) => MachineError::Memory(error),
        MemoryOperationError::InvalidValueSize => MachineError::InvalidValueSize,
        MemoryOperationError::InvalidTypeIndex(index) => MachineError::InvalidTypeIndex(index),
    };
    error
}

fn valid_day_range(start: CalendarDay, count: usize) -> bool {
    usize::from(start)
        .checked_add(count)
        .is_some_and(|end| end <= usize::from(U14_MAX) + 1)
}

fn check_day_range(start: CalendarDay, count: usize) -> Result<(), MemoryOperationError> {
    valid_day_range(start, count)
        .then_some(())
        .ok_or(MemoryError::OutOfRange.into())
}

fn is_aggregate_type(kind: CalendarValueType) -> bool {
    kind.is_composite()
}

fn aggregate_types_compatible(destination: ArenaIndex, source: ArenaIndex) -> bool {
    destination == source
}

fn decode_scalar(payload: &[U7], kind: CalendarValueType) -> Result<u32, MemoryOperationError> {
    let width = kind
        .width_bits()
        .ok_or(MemoryOperationError::InvalidValueSize)?;
    let required = usize::from(width.div_ceil(7));
    if payload.len() < required {
        return Err(MemoryOperationError::InvalidValueSize);
    }
    let raw = payload
        .iter()
        .take(required)
        .enumerate()
        .fold(0u32, |value, (index, byte)| {
            value | (u32::from(*byte & 0x7f) << (index * 7))
        });
    Ok(raw & ((1u32 << width) - 1))
}

fn encode_scalar(value: u32, kind: CalendarValueType) -> Result<Vec<U7>, MemoryOperationError> {
    match kind.width_bits() {
        Some(7) => Ok(alloc::vec![(value & 0x7f) as U7]),
        Some(14) => {
            let digits = pack_u32_7(value & 0x3fff);
            Ok(alloc::vec![digits[0], digits[1]])
        }
        _ => Err(MemoryOperationError::InvalidValueSize),
    }
}

impl<M: Memory, H: UnknownSyscallHandler, I: IoService, G: GpioService> SyscallContext
    for Machine<M, H, I, G>
{
    fn integer_width(&self) -> u8 {
        self.int_width()
    }

    fn data_pointer(&self) -> DataPointer {
        self.data_pointer
    }

    fn pop_integer_width(&mut self, width: u8) -> Result<u32, MachineError> {
        let (kind, value) = self.pop_scalar_calendar_type()?;
        if kind == CalendarValueType::F14 {
            return Err(MachineError::Runtime);
        }
        let target = match width {
            7 => CalendarValueType::U7,
            14 => CalendarValueType::U14,
            _ => return Err(MachineError::Runtime),
        };
        kind.cast_to(target, value)
            .ok_or_else(|| MachineError::Runtime)
    }

    fn pop_scalar_calendar_type(&mut self) -> Result<(CalendarValueType, u32), MachineError> {
        if self.stack_is_empty() {
            return Err(MachineError::Runtime);
        }
        let source = self.stack_pointer;
        let type_index = ArenaIndex::from(
            self.memory
                .read_high_byte(source)
                .map_err(|_| MachineError::Runtime)?,
        );
        let kind = self
            .calendar_type(type_index)
            .ok_or_else(|| MachineError::Runtime)?;
        let span = self.type_span(type_index)?;
        let Some(width) = kind.width_bits() else {
            // Preserve the prior behavior for an aggregate stack value: it is
            // consumed before reporting that a scalar was required.
            let _ = self.pop_stack_record()?;
            return Err(MachineError::Runtime);
        };
        let count = width_byte_count(width);
        if kind.is_composite() || span != count || count > 4 {
            let _ = self.pop_stack_record()?;
            return Err(MachineError::Runtime);
        }
        let mut bytes = [0; 4];
        self.memory
            .read_low_bytes(source, &mut bytes[..count])
            .map_err(|_| MachineError::Runtime)?;
        self.clear_stack_top_word()?;
        self.advance_stack_pointer(span)?;
        Ok((kind, unpack_u32_7(&bytes[..count])))
    }

    fn push_scalar_value(
        &mut self,
        value: u32,
        kind: CalendarValueType,
    ) -> Result<(), MachineError> {
        if kind.is_composite() {
            return Err(MachineError::Runtime);
        }
        let index = CalendarValueType::index_of_type_with(kind, &mut |index| {
            self.memory.get_type(index).ok()
        })
        .ok_or_else(|| MachineError::Runtime)?;
        let width = kind.width_bits().ok_or_else(|| MachineError::Runtime)?;
        let count = width_byte_count(width);
        let packed = pack_u32_7(value & mask_for_width(width));
        self.push_stack_payload_index(index, &packed[..count])
            .map_err(|_| MachineError::Runtime)
    }

    fn read_data_value(&self) -> Result<(CalendarValueType, u32), MachineError> {
        let kind = self
            .memory
            .get_type(self.data_type_index())
            .unwrap_or(CalendarValueType::U7);
        let width = kind.width_bits().ok_or_else(|| MachineError::Runtime)?;
        let count = width_byte_count(width);
        let mut cells = [0; 4];
        for (offset, cell) in cells.iter_mut().take(count).enumerate() {
            *cell = self
                .memory
                .read_low_byte(self.data_pointer + offset as U14)
                .map_err(|_| MachineError::Runtime)?;
        }
        let value = unpack_u32_7(&cells[..count]) & mask_for_width(width);
        Ok((kind, value))
    }

    fn write_data_value(
        &mut self,
        value: u32,
        kind: CalendarValueType,
    ) -> Result<(), MachineError> {
        let width = kind.width_bits().ok_or_else(|| MachineError::Runtime)?;
        let count = width_byte_count(width);
        let bytes = pack_u32_7(value & mask_for_width(width));
        self.write_bytes(self.data_pointer, &bytes[..count])
            .map_err(|_| MachineError::Runtime)
    }

    fn push_value(&mut self, type_index: ArenaIndex, bytes: &[U7]) -> Result<(), MachineError> {
        self.push_stack_payload_index(type_index, bytes)
            .map_err(|_| MachineError::Runtime)
    }

    fn read_cstring_bytes(&self, day: i32) -> Result<Vec<u8>, MachineError> {
        if !(0..=i32::from(U14_MAX)).contains(&day) {
            return Err(MachineError::Runtime);
        }
        let mut output = Vec::new();
        let day_address = day as U14;
        let type_index = self
            .memory
            .read_high_byte(day_address)
            .map_err(|_| MachineError::Runtime)? as ArenaIndex;
        let max_len = self
            .memory
            .get_type(type_index)
            .ok()
            .filter(|kind| *kind != CalendarValueType::Label)
            .and_then(|_| self.memory.get_type_span(type_index).ok())
            .map(usize::from)
            .unwrap_or_else(|| usize::try_from(i32::from(U14_MAX) - day + 1).unwrap_or(0));
        for offset in 0..max_len {
            let address = day.saturating_add(offset as i32);
            let byte = self.read_day(address)?;
            if byte == 0 {
                break;
            }
            output.push(byte);
        }
        Ok(output)
    }

    fn push_integer_width(&mut self, value: u32, width: u8) -> Result<(), MachineError> {
        self.push_stack_integer(value, integer_label_kind(width, false))
            .map_err(|_| MachineError::Runtime)
    }

    fn push_stack_raw_byte(&mut self, value: u8) -> Result<(), MachineError> {
        if value > U7_MAX {
            return Err(MachineError::Runtime);
        }
        self.push_stack_payload(CalendarValueType::U7, &[value])
            .map_err(|_| MachineError::Runtime)
    }

    fn read_day(&self, day: i32) -> Result<u8, MachineError> {
        let address = U14::try_from(day).map_err(|_| MachineError::Runtime)?;
        self.memory
            .read_low_byte(address)
            .map_err(|_| MachineError::Runtime)
    }

    fn write_day(&mut self, day: i32, value: u8) -> Result<(), MachineError> {
        if value > U7_MAX {
            return Err(MachineError::Runtime);
        }
        let address = U14::try_from(day).map_err(|_| MachineError::Runtime)?;
        self.memory
            .write_low_byte(address, value)
            .map_err(|_| MachineError::Runtime)
    }

    fn data_span_at(&self, day: i32) -> Option<U14> {
        let address = U14::try_from(day).ok()?;
        let type_index = self.memory.read_high_byte(address).ok()?.try_into().ok()?;
        self.memory.get_type_span(type_index).ok()
    }

    fn get_label(&self, index: U14) -> Result<crate::Label, MemoryError> {
        self.memory.get_label(index)
    }

    fn read_typed_value_at(
        &self,
        day: i32,
        type_index: ArenaIndex,
    ) -> Result<Vec<U7>, MachineError> {
        let start = U14::try_from(day).map_err(|_| MachineError::Runtime)?;
        let len = usize::from(
            self.memory
                .get_type_span(type_index)
                .map_err(|_| MachineError::Runtime)?,
        );
        let mut bytes = vec![0; len];
        self.memory
            .read_low_bytes(start, &mut bytes)
            .map_err(|_| MachineError::Runtime)?;
        Ok(bytes)
    }

    fn pop_value(&mut self) -> Result<(ArenaIndex, Vec<U7>), MachineError> {
        let value = self.pop_stack_record().map_err(|_| MachineError::Runtime)?;
        Ok((value.type_index, value.bytes))
    }

    fn stack_value(&self) -> Result<(ArenaIndex, Vec<U7>), MachineError> {
        if self.stack_is_empty() {
            return Err(MachineError::Runtime);
        }
        let (type_index, bytes, _) = self
            .read_serialized_value(self.stack_pointer)
            .map_err(|_| MachineError::Runtime)?;
        Ok((type_index, bytes))
    }

    fn stack_is_empty(&self) -> bool {
        Machine::stack_is_empty(self)
    }

    fn stack_value_address(&self) -> U14 {
        self.stack_pointer
    }

    fn memory(&self) -> &dyn Memory {
        &self.memory
    }

    fn stack_trace(&self) -> Vec<ArenaIndex> {
        let mut trace = self
            .return_stack_frames()
            .iter()
            .rev()
            .map(|frame| frame.call_site)
            .collect::<Vec<_>>();
        trace.push(self.instruction_pointer);
        trace
    }

    fn type_span(&self, index: ArenaIndex) -> Result<U14, MachineError> {
        self.memory
            .get_type_span(index)
            .map_err(|_| MachineError::Runtime)
    }

    fn same_type(&self, left: ArenaIndex, right: ArenaIndex) -> bool {
        self.same_calendar_type(left, right)
    }

    fn get_type(&self, index: U14) -> Result<CalendarValueType, MemoryError> {
        self.memory.get_type(index)
    }
    fn set_status(&mut self, status: MachineStatus) {
        self.status = status;
    }
}

fn integer_label_kind(width: u8, signed: bool) -> CalendarValueType {
    match (width, signed) {
        (7, false) => CalendarValueType::U7,
        (7, true) => CalendarValueType::I7,
        (14, false) => CalendarValueType::U14,
        (14, true) => CalendarValueType::I14,
        _ => CalendarValueType::U7,
    }
}

fn integer_label_type_index(width: u8, signed: bool) -> ArenaIndex {
    match (width, signed) {
        (7, false) => 3,
        (7, true) => 4,
        (14, false) => 5,
        (14, true) => 6,
        _ => 3,
    }
}

fn cast_type(
    source: CalendarValueType,
    destination: CalendarValueType,
    value: u32,
) -> Result<u32, MachineError> {
    source
        .cast_to(destination, value)
        .ok_or_else(|| MachineError::Runtime)
}

impl<M: Memory, H: UnknownSyscallHandler, I: IoService, G: GpioService> Machine<M, H, I, G> {
    fn recur_u32(&mut self, value: u32) -> Result<(), MachineError> {
        let day = i32::from(self.data_pointer);
        let width = self.int_width();
        let old = self.read_width_u32(day)?;
        let factor = truncate_u32(value, width);
        let mask = truncate_u32(u32::MAX, width);
        let product = u64::from(old) * u64::from(factor);
        self.write_width_u32(day, product as u32 & mask)?;
        Ok(())
    }
    fn recur_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        let factor = self.read_operand_u32(&source)?;
        self.recur_u32(factor)
    }
    fn settle_u32(&mut self) -> Result<(), MachineError> {
        let value = self.read_width_u32(i32::from(self.data_pointer))?;
        let width = self.int_width();
        let signed = signed_by_width(value, width);
        let result = signed.unsigned_abs() & truncate_u32(u32::MAX, width);
        self.store_book_result_u32(result)
    }
    fn settle_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        let value = self.read_operand_u32(&source)?;
        let width = self.int_width();
        let result = signed_by_width(value, width).unsigned_abs() & truncate_u32(u32::MAX, width);
        self.store_book_result_u32(result)
    }
    fn allot_u32(&mut self, divisor: u32) -> Result<(), MachineError> {
        let width = self.int_width();
        let mask = truncate_u32(u32::MAX, width);
        let day = i32::from(self.data_pointer);
        let dividend = self.read_width_u32(day)? & mask;
        let divisor = divisor & mask;
        let (quotient, remainder) = if divisor == 0 {
            (0, 0)
        } else {
            (dividend / divisor, dividend % divisor)
        };
        self.push_stack_width(remainder, width)?;
        self.write_width_u32(day, quotient)?;
        Ok(())
    }
    fn allot_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let source = self.resolve_target(address)?;
        let divisor = self.read_operand_u32(&source)?;
        self.allot_u32(divisor)
    }
    fn compare_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let src = self.resolve_target(address)?;
        let type_index = src.label_kind.unwrap_or_else(|| self.data_type_index());
        let kind = self
            .memory
            .get_type(type_index)
            .map_err(|_| MachineError::Runtime)?;
        let raw = self.read_kind_u32(i32::from(src.day), kind)?;
        let value = if kind.is_signed() {
            signed_by_width(raw, kind.width_bits().expect("scalar type"))
        } else {
            raw as i32
        };
        self.compare_value = Some((value, kind));
        Ok(())
    }

    fn branch_condition_taken(&self, condition: BranchCondition) -> Result<bool, MachineError> {
        use BranchCondition::*;
        if condition == Always {
            return Ok(true);
        }
        let kind = self.data_kind();
        let raw = self.read_kind_u32(i32::from(self.data_pointer), kind)?;
        let lhs = if kind == CalendarValueType::F14 {
            crate::syscall::f14_to_f64(raw)
        } else if kind.is_signed() {
            f64::from(signed_by_width(
                raw,
                kind.width_bits().expect("scalar type"),
            ))
        } else {
            f64::from(raw & mask_for_width(kind.width_bits().expect("scalar type")))
        };
        match condition {
            CompareTrue => return Ok(lhs != 0.0),
            CompareFalse => return Ok(lhs == 0.0),
            CompareExpr => {
                return Err(MachineError::Runtime);
            }
            _ => {}
        }
        let (rhs, rhs_kind, relation) = match condition {
            CompareEq | CompareNe | CompareLt | CompareGt | CompareLe | CompareGe => {
                let (value, compare_type) =
                    self.compare_value.ok_or_else(|| MachineError::Runtime)?;
                (value, compare_type, condition)
            }
            CompareTrue | CompareFalse => unreachable!(),
            CompareExpr => unreachable!("expression conditions use the arena operand"),
            Always => unreachable!(),
        };
        let rhs = if rhs_kind == CalendarValueType::F14 {
            crate::syscall::f14_to_f64(rhs as u32)
        } else if rhs_kind.is_signed() {
            f64::from(rhs)
        } else {
            f64::from((rhs as u32) & mask_for_width(rhs_kind.width_bits().expect("scalar type")))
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
        branch_record_path: &[RecordPathItem],
        branch_path_type: Option<U14>,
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
        let lhs_kind = self.data_kind();
        let lhs_raw = self.read_kind_u32(i32::from(self.data_pointer), lhs_kind)?;
        let (rhs_kind, rhs_raw) = if let Some(immediate) = immediate {
            match immediate {
                ImmediateValue::U7(value) => (CalendarValueType::U7, u32::from(value)),
                ImmediateValue::I7(value) => (CalendarValueType::I7, value.get() as i32 as u32),
                ImmediateValue::U14(value) => (CalendarValueType::U14, value as u32),
                ImmediateValue::Type(value) => (CalendarValueType::Type, value as u32),
                ImmediateValue::I14(value) => (CalendarValueType::I14, value.get() as i32 as u32),
                ImmediateValue::F14(value) => (CalendarValueType::F14, value.bits() as u32),
                ImmediateValue::Char(value) => (CalendarValueType::Char, u32::from(value)),
            }
        } else {
            let base = label.expect("label expression has a label operand");
            let target = if record_field {
                self.record_path_target(
                    base,
                    branch_record_path,
                    // The decoded branch path stores its final type separately.
                    branch_path_type.expect("record branch path type"),
                )?
            } else {
                self.resolve_target(base)?
            };
            let kind = if target.resolved_value.is_some() || target.reference {
                CalendarValueType::U14
            } else {
                self.memory
                    .get_type(target.label_kind.unwrap_or_else(|| self.data_type_index()))
                    .unwrap_or_else(|_| self.data_kind())
            };
            let raw = if target.reference {
                u32::from(target.day)
            } else if let Some(value) = target.resolved_value {
                value
            } else {
                self.read_operand_u32(&target)?
            };
            (kind, raw)
        };
        // An expression branch is also a comparison instruction: save its
        // resolved, typed RHS even when the condition is false. A following
        // handoff/consult without an expression then reuses this comparison.
        let compare_value = if rhs_kind.is_signed() {
            signed_by_width(rhs_raw, rhs_kind.width_bits().expect("scalar type"))
        } else {
            rhs_raw as i32
        };
        self.compare_value = Some((compare_value, rhs_kind));

        let as_f64 = |kind: CalendarValueType, raw: u32| match kind {
            CalendarValueType::F14 => crate::syscall::f14_to_f64(raw),
            signed if signed.is_signed() => f64::from(signed_by_width(
                raw,
                signed.width_bits().expect("scalar type"),
            )),
            unsigned => {
                f64::from(raw & mask_for_width(unsigned.width_bits().expect("scalar type")))
            }
        };
        let lhs = as_f64(lhs_kind, lhs_raw);
        let rhs = as_f64(rhs_kind, rhs_raw);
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

    fn free_mask_u32(&mut self, mask: u32) -> Result<(), MachineError> {
        let width = self.int_width();
        let bytes = le_bytes_u32(mask, width);
        self.clear_bits(self.data_pointer, &bytes)
            .map_err(memory_operation_error)
    }
    fn free_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let src = self.resolve_target(address)?;
        if let Some(type_index) = src.label_kind {
            let span = self.type_span(type_index)?;
            self.clear_days(src.day, span)
                .map_err(memory_operation_error)?;
            return Ok(());
        }
        let value = self.read_width_u32(i32::from(src.day))?;
        self.free_mask_u32(value)
    }

    fn shelve_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let day = i32::from(target.day);
        let type_index = target
            .label_kind
            .unwrap_or_else(|| integer_label_type_index(self.int_width(), false));
        if target.reference {
            let kind = self
                .memory
                .get_type(type_index)
                .unwrap_or(CalendarValueType::U14);
            return self.push_stack_integer(day as u32, kind);
        }
        self.shelve_range_typed(day, type_index)
    }
    fn unshelve_from_addr(&mut self, address: LabelBase) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let day = i32::from(target.day);
        let destination_type = target
            .label_kind
            .unwrap_or_else(|| integer_label_type_index(self.int_width(), false));
        self.unshelve_range_typed(day, destination_type, None)
    }
    fn unshelve_as_type_index(&mut self, source_type: ArenaIndex) -> Result<(), MachineError> {
        let day = i32::from(self.data_pointer);
        let destination_type = self.data_type_index();
        self.unshelve_range_typed(day, destination_type, Some(source_type))
    }
    fn unshelve_as_type_value(&mut self, source: &Resolved) -> Result<(), MachineError> {
        let type_kind = source.label_kind.ok_or(MachineError::Runtime)?;
        if self.memory.get_type(type_kind).ok() != Some(CalendarValueType::Type) {
            return Err(MachineError::Runtime);
        }
        let source_type =
            self.read_kind_u32(i32::from(source.day), CalendarValueType::Type)? as ArenaIndex;
        self.unshelve_as_type_index(source_type)
    }
    fn shift_events_from_addr(
        &mut self,
        address: LabelBase,
        roll: bool,
    ) -> Result<(), MachineError> {
        let target = self.resolve_target(address)?;
        let value = self.read_width_u32(i32::from(target.day))?;
        let count = signed_by_width(value, self.int_width());
        self.shift_events_hours(count, roll)
    }

    fn execute_record_field(
        &mut self,
        slot: &BytecodeSlot,
        here: ArenaIndex,
    ) -> Result<(), MachineError> {
        let opcode = slot.bytecode;
        let base = slot.label_base().expect("record opcode has base operand");
        let source = self.record_path_target(
            base,
            &slot.extra_args,
            slot.extra_args_type.expect("record path type"),
        )?;
        let day = i32::from(source.day);

        if opcode.has_branch_expression() {
            let expression = slot
                .branch_expression
                .ok_or_else(|| MachineError::Runtime)?;
            if !self.branch_expression_taken(
                expression,
                &slot.branch_record_path,
                slot.branch_record_path_type,
            )? {
                self.commit();
                return Ok(());
            }
            let consult = matches!(
                opcode,
                Bytecode::ConsultExpr(BranchArgKind::ExtendedRecordField)
            );
            self.run_control_transfer_target(source, BranchCond::Always, consult, here)?;
            return Ok(());
        }
        if let Some((condition, consult)) = opcode.branch_info() {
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
                let width = self.int_width();
                let old = self.read_width_u32(day)?;
                let next = if matches!(opcode, B::IncExtended(ExtendedArgKind::RecordField)) {
                    old.wrapping_add(1)
                } else {
                    old.wrapping_sub(1)
                } & truncate_u32(u32::MAX, width);
                self.write_width_u32(day, next)?;
            }
            B::BookExtended(ExtendedArgKind::RecordField) => {
                if source.resolved_value.is_some() {
                    self.store_book_result_u32(self.read_operand_u32(&source)?)?;
                } else if source.reference {
                    let kind = self.data_kind();
                    let start = i32::from(self.data_pointer);
                    let span = self.type_span(self.data_type_index())?;
                    self.clear_days(self.data_pointer, span)
                        .map_err(memory_operation_error)?;
                    self.write_kind_u32(
                        start,
                        kind,
                        cast_type(CalendarValueType::U14, kind, u32::from(source.day))?,
                    )?;
                } else {
                    self.transfer_targets(source, false)?;
                }
            }
            B::BookNotExtended(ExtendedArgKind::RecordField)
            | B::BookFlipExtended(ExtendedArgKind::RecordField) => {
                let value = self.read_operand_u32(&source)?;
                if matches!(opcode, B::BookNotExtended(ExtendedArgKind::RecordField)) {
                    self.book_not_u32(value)?;
                } else {
                    self.book_flip_u32(value)?;
                }
            }
            B::FreeExtended(ExtendedArgKind::RecordField) => {
                self.free_mask_u32(self.read_operand_u32(&source)?)?
            }
            B::MergeExtended(ExtendedArgKind::RecordField)
            | B::MergeOnlyOrExtended(ExtendedArgKind::RecordField)
            | B::MergeOnlyAndExtended(ExtendedArgKind::RecordField) => {
                let mode = match opcode {
                    B::MergeExtended(ExtendedArgKind::RecordField) => CombineOp::Union,
                    B::MergeOnlyOrExtended(ExtendedArgKind::RecordField) => CombineOp::Xor,
                    _ => CombineOp::Intersect,
                };
                self.combine_targets(mode, source)?;
            }
            B::SwapExtended(ExtendedArgKind::RecordField) => self.swap_targets(source)?,
            B::OverbookExtended(ExtendedArgKind::RecordField)
            | B::UnderbookExtended(ExtendedArgKind::RecordField) => self.arith_book_u32(
                self.read_operand_u32(&source)?,
                matches!(opcode, B::OverbookExtended(ExtendedArgKind::RecordField)),
            )?,
            B::RecurExtended(ExtendedArgKind::RecordField) => {
                self.recur_u32(self.read_operand_u32(&source)?)?
            }
            B::SettleExtended(ExtendedArgKind::RecordField) => {
                let value = self.read_operand_u32(&source)?;
                let result = signed_by_width(value, self.int_width()).unsigned_abs()
                    & truncate_u32(u32::MAX, self.int_width());
                self.store_book_result_u32(result)?;
            }
            B::AllotExtended(ExtendedArgKind::RecordField) => {
                self.allot_u32(self.read_operand_u32(&source)?)?
            }
            B::ShiftExtended(ExtendedArgKind::RecordField)
            | B::ShiftRollExtended(ExtendedArgKind::RecordField) => {
                let value = self.read_operand_u32(&source)?;
                self.shift_events_hours(
                    signed_by_width(value, self.int_width()),
                    matches!(opcode, B::ShiftRollExtended(ExtendedArgKind::RecordField)),
                )?;
            }
            B::CompareExtended(ExtendedArgKind::RecordField) => {
                let kind = if source.resolved_value.is_some() || source.reference {
                    CalendarValueType::U14
                } else {
                    self.memory
                        .get_type(source.label_kind.unwrap_or_else(|| self.data_type_index()))
                        .unwrap_or_else(|_| self.data_kind())
                };
                let raw = if source.reference {
                    u32::from(source.day)
                } else if let Some(value) = source.resolved_value {
                    value
                } else {
                    self.read_operand_u32(&source)?
                };
                let value = if kind.is_signed() {
                    signed_by_width(raw, kind.width_bits().unwrap_or(14))
                } else {
                    raw as i32
                };
                self.compare_value = Some((value, kind));
            }
            B::ShelveExtended(ExtendedArgKind::RecordField) => {
                if source.resolved_value.is_some() {
                    self.push_stack_integer(
                        source.resolved_value.expect("checked above"),
                        CalendarValueType::U14,
                    )?;
                    self.commit();
                    return Ok(());
                }
                let type_index = source
                    .label_kind
                    .unwrap_or_else(|| integer_label_type_index(self.int_width(), false));
                if source.reference {
                    let kind = self
                        .memory
                        .get_type(type_index)
                        .unwrap_or(CalendarValueType::U14);
                    self.push_stack_integer(u32::from(source.day), kind)?;
                } else {
                    self.shelve_range_typed(day, type_index)?;
                }
            }
            B::UnshelveExtended(ExtendedArgKind::RecordField) => {
                let type_index = source
                    .label_kind
                    .unwrap_or_else(|| integer_label_type_index(self.int_width(), false));
                self.unshelve_range_typed(day, type_index, None)?;
            }
            B::UnshelveAsExtended(ExtendedArgKind::RecordField) => {
                self.unshelve_as_type_value(&source)?;
            }
            B::DispatchExtended(ExtendedArgKind::RecordField) => {
                let id = self.read_dispatch_id(&source)?;
                self.dispatch_syscall(id)?;
                return Ok(());
            }
            _ => {
                return Err(MachineError::Runtime);
            }
        }
        self.commit();
        Ok(())
    }

    fn dispatch_syscall(&mut self, id: U14) -> Result<(), MachineError> {
        let handler = self
            .syscall_handler
            .take()
            .expect("syscall handler is available");
        let result = handler.dispatch(id, self);
        self.syscall_handler = Some(handler);
        let flow = result
            .map_err(|error| match error {
                mismatch @ MachineError::ExpectedTypeOnStack { .. } => mismatch,
                _ => MachineError::Syscall { id },
            })?
            .ok_or(MachineError::UnknownSyscall { id })?;
        match flow {
            SyscallFlow::Advance => self.commit(),
            SyscallFlow::Keep => {
                self.commit_pc(self.instruction_pointer);
                self.status = MachineStatus::Paused;
            }
            SyscallFlow::WaitForInput => {
                self.commit_pc(self.instruction_pointer);
                self.status = MachineStatus::WaitingForInput;
            }
            SyscallFlow::Transferred => {}
        }
        Ok(())
    }

    fn execute_inner(&mut self, slot: BytecodeSlot, here: ArenaIndex) -> Result<(), MachineError> {
        use Bytecode as B;
        let mut opcode = slot.bytecode;
        let kind = opcode.extended_kind();
        let operand = slot.operand;
        if kind == Some(ExtendedArgKind::RecordField) {
            return self.execute_record_field(&slot, here);
        }

        if opcode.has_branch_expression() {
            let expression = slot.branch_expression.ok_or(MachineError::Runtime)?;
            if !self.branch_expression_taken(
                expression,
                &slot.branch_record_path,
                slot.branch_record_path_type,
            )? {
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
                let consult = matches!(
                    opcode,
                    B::ConsultExpr(BranchArgKind::ImmediateLabel)
                        | B::ConsultExpr(BranchArgKind::ExtendedRecordField)
                );
                self.run_control_transfer_target(target, BranchCond::Always, consult, here)?;
                return Ok(());
            }
        }
        if let Some((condition, consult)) = opcode.branch_info() {
            let target = self.resolve_target(slot.label_base().expect("branch has label"))?;
            let branch = if condition == BranchCondition::Always {
                BranchCond::Always
            } else {
                BranchCond::If(condition)
            };
            self.run_control_transfer_target(target, branch, consult, here)?;
            return Ok(());
        }

        if opcode.immediate_kind() == Some(ImmediateArgKind::Label) {
            let base = slot.label_base().expect("label opcode has operand");
            match opcode {
                B::OnImmediate(ImmediateArgKind::Label) => {
                    let target = self.resolve_target(base)?;
                    self.aim_data_pointer(&target)?;
                }
                B::IncImmediate(ImmediateArgKind::Label) => self.inc_from_addr(base)?,
                B::DecImmediate(ImmediateArgKind::Label) => self.dec_from_addr(base)?,
                B::DispatchImmediate(ImmediateArgKind::Label) => {
                    let target = self.resolve_target(base)?;
                    let id = self.read_dispatch_id(&target)?;
                    return self.dispatch_syscall(id);
                }
                B::ShelveImmediate(ImmediateArgKind::Label) => self.shelve_from_addr(base)?,
                B::UnshelveImmediate(ImmediateArgKind::Label) => self.unshelve_from_addr(base)?,
                B::UnshelveAsImmediate(ImmediateArgKind::Label) => {
                    let target = self.resolve_target(base)?;
                    self.unshelve_as_type_value(&target)?;
                }
                B::BookImmediate(ImmediateArgKind::Label) => self.transfer(base, false)?,
                B::BookNotImmediate(ImmediateArgKind::Label)
                | B::BookFlipImmediate(ImmediateArgKind::Label) => {
                    let target = self.resolve_target(base)?;
                    let v = self.read_operand_u32(&target)?;
                    if matches!(opcode, B::BookNotImmediate(ImmediateArgKind::Label)) {
                        self.book_not_u32(v)?
                    } else {
                        self.book_flip_u32(v)?
                    }
                }
                B::FreeImmediate(ImmediateArgKind::Label) => self.free_from_addr(base)?,
                B::MergeImmediate(ImmediateArgKind::Label)
                | B::MergeOnlyOrImmediate(ImmediateArgKind::Label)
                | B::MergeOnlyAndImmediate(ImmediateArgKind::Label) => {
                    let mode = match opcode {
                        B::MergeImmediate(ImmediateArgKind::Label) => CombineOp::Union,
                        B::MergeOnlyOrImmediate(ImmediateArgKind::Label) => CombineOp::Xor,
                        _ => CombineOp::Intersect,
                    };
                    self.combine(mode, base)?;
                }
                B::SwapImmediate(ImmediateArgKind::Label) => self.swap(base)?,
                B::OverbookImmediate(ImmediateArgKind::Label) => {
                    self.arith_book_from_addr(base, true)?
                }
                B::UnderbookImmediate(ImmediateArgKind::Label) => {
                    self.arith_book_from_addr(base, false)?
                }
                B::RecurImmediate(ImmediateArgKind::Label) => self.recur_from_addr(base)?,
                B::SettleImmediate(ImmediateArgKind::Label) => self.settle_from_addr(base)?,
                B::AllotImmediate(ImmediateArgKind::Label) => self.allot_from_addr(base)?,
                B::ShiftImmediate(ImmediateArgKind::Label)
                | B::ShiftRollImmediate(ImmediateArgKind::Label) => self.shift_events_from_addr(
                    base,
                    matches!(opcode, B::ShiftRollImmediate(ImmediateArgKind::Label)),
                )?,
                B::CompareImmediate(ImmediateArgKind::Label) => self.compare_from_addr(base)?,
                _ => {
                    return Err(MachineError::Runtime);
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
                            let h = self
                                .syscall_handler
                                .take()
                                .expect("syscall handler is available");
                            let r = h.return_at_task_root(self);
                            self.syscall_handler = Some(h);
                            if r? {
                                return Ok(());
                            }
                        }
                        let frame = self
                            .pop_return_frame()
                            .ok_or_else(|| MachineError::StackUnderflow)?;
                        self.compare_value = frame.compare_value;
                        self.data_pointer = frame.data_pointer;
                        self.data_pointer_kind = frame.data_pointer_kind;
                        self.commit_pc(frame.instruction_pointer);
                    }
                } else {
                    self.commit();
                }
            }
            B::BookData => {
                let d = self.data_pointer;
                self.set_bits(d, 1).map_err(memory_operation_error)?;
                self.commit();
            }
            B::BookNotData | B::BookFlipData => {
                let v = self.read_width_u32(i32::from(self.data_pointer))?;
                if matches!(opcode, B::BookNotData) {
                    self.book_not_u32(v)?
                } else {
                    self.book_flip_u32(v)?
                };
                self.commit();
            }
            B::Settle => {
                self.settle_u32()?;
                self.commit();
            }
            B::ShelveData => {
                let day = i32::from(self.data_pointer);
                let k = self
                    .data_pointer_kind
                    .unwrap_or_else(|| integer_label_type_index(self.int_width(), false));
                self.shelve_range_typed(day, k)?;
                self.commit();
            }
            B::UnshelveData(discard) => {
                if discard {
                    self.pop_stack_record()?;
                } else {
                    let day = i32::from(self.data_pointer);
                    let k = self.data_type_index();
                    self.unshelve_range_typed(day, k, None)?;
                }
                self.commit();
            }
            B::UnshelveAsData => {
                let day = i32::from(self.data_pointer);
                let kind = self.data_type_index();
                self.unshelve_range_typed(day, kind, Some(kind))?;
                self.commit();
            }
            B::DispatchSyscall(id) => return self.dispatch_syscall(id as U14),
            B::DispatchImmediate(ImmediateArgKind::U14) => {
                return self.dispatch_syscall(operand.expect("extended syscall id"));
            }
            _ => {
                let value = slot.immediate_value();
                let raw = value.map(ImmediateValue::as_u32).unwrap_or(0);
                let value_type = value
                    .map(|v| match v {
                        ImmediateValue::U7(_) => CalendarValueType::U7,
                        ImmediateValue::I7(_) => CalendarValueType::I7,
                        ImmediateValue::U14(_) => CalendarValueType::U14,
                        ImmediateValue::Type(_) => CalendarValueType::Type,
                        ImmediateValue::I14(_) => CalendarValueType::I14,
                        ImmediateValue::F14(_) => CalendarValueType::F14,
                        ImmediateValue::Char(_) => CalendarValueType::Char,
                    })
                    .unwrap_or(CalendarValueType::U7);
                match opcode {
                    B::UnshelveImmediate(ImmediateArgKind::Type)
                    | B::UnshelveAsImmediate(ImmediateArgKind::Type) => {
                        self.unshelve_as_type_index(raw as ArenaIndex)?;
                    }
                    B::BookChar(_)
                    | B::BookImmediate(
                        ImmediateArgKind::U14
                        | ImmediateArgKind::Type
                        | ImmediateArgKind::I14
                        | ImmediateArgKind::F14,
                    ) => {
                        let dest = self.data_kind();
                        let start = i32::from(self.data_pointer);
                        let span = self.type_span(self.data_type_index())?;
                        self.clear_days(self.data_pointer, span)
                            .map_err(memory_operation_error)?;
                        self.write_kind_u32(start, dest, cast_type(value_type, dest, raw)?)?;
                    }
                    B::BookNotChar(_)
                    | B::BookNotImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.book_not_u32(raw)?,
                    B::BookFlipChar(_)
                    | B::BookFlipImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.book_flip_u32(raw)?,
                    B::FreeChar(v) => {
                        let bits = if v as U14 == crate::U14_MAX {
                            truncate_u32(u32::MAX, self.int_width())
                        } else {
                            u32::from(v)
                        };
                        self.free_mask_u32(bits)?;
                    }
                    B::FreeImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.free_mask_u32(raw)?,
                    B::MergeChar(_)
                    | B::MergeImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    )
                    | B::MergeOnlyOrChar(_)
                    | B::MergeOnlyOrImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    )
                    | B::MergeOnlyAndChar(_)
                    | B::MergeOnlyAndImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => {
                        let m = match opcode {
                            B::MergeChar(_) | B::MergeImmediate(_) => MergeMode::Or,
                            B::MergeOnlyOrChar(_) | B::MergeOnlyOrImmediate(_) => MergeMode::Xor,
                            _ => MergeMode::And,
                        };
                        let d = i32::from(self.data_pointer);
                        let lhs = self.read_width_u32(d)?;
                        let rhs = truncate_u32(raw, self.int_width());
                        let r = match m {
                            MergeMode::Or => lhs | rhs,
                            MergeMode::Xor => lhs ^ rhs,
                            MergeMode::And => lhs & rhs,
                        };
                        self.write_width_u32(d, r)?;
                    }
                    B::OverbookChar(_)
                    | B::OverbookImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.arith_book_u32(raw, true)?,
                    B::UnderbookChar(_)
                    | B::UnderbookImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.arith_book_u32(raw, false)?,
                    B::RecurChar(_)
                    | B::RecurImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.recur_u32(raw)?,
                    B::AllotChar(_)
                    | B::AllotImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.allot_u32(raw)?,
                    B::ShiftChar(_)
                    | B::ShiftImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    )
                    | B::ShiftRollChar(_)
                    | B::ShiftRollImmediate(
                        ImmediateArgKind::U14 | ImmediateArgKind::I14 | ImmediateArgKind::F14,
                    ) => self.shift_events_hours(
                        signed_by_width(raw, self.int_width()),
                        matches!(opcode, B::ShiftRollChar(_) | B::ShiftRollImmediate(_)),
                    )?,
                    B::CompareChar(_)
                    | B::CompareImmediate(
                        ImmediateArgKind::U14
                        | ImmediateArgKind::Type
                        | ImmediateArgKind::I14
                        | ImmediateArgKind::F14,
                    ) => {
                        self.compare_value = Some((raw as i32, value_type));
                    }
                    B::ShelveChar(_)
                    | B::ShelveImmediate(
                        ImmediateArgKind::U14
                        | ImmediateArgKind::Type
                        | ImmediateArgKind::I14
                        | ImmediateArgKind::F14,
                    ) => self.push_stack_integer(raw, value_type)?,
                    _ => {
                        return Err(MachineError::Runtime);
                    }
                }
                self.commit();
            }
        }
        let _ = operand;
        Ok(())
    }

    fn execute_instruction(
        &mut self,
        slot: BytecodeSlot,
        pc: ArenaIndex,
    ) -> Result<(), MachineError> {
        self.execute_inner(slot, pc)
    }
}

/// Execute one fetched instruction through the abstract machine interface.
fn step_machine<M: Memory, H: UnknownSyscallHandler, I: IoService, G: GpioService>(
    machine: &mut Machine<M, H, I, G>,
) {
    if !machine.is_running() {
        return;
    }
    let pc = machine.instruction_pointer;
    let Some((slot, words)) = machine.fetch_instruction() else {
        machine.status = MachineStatus::Error(MachineError::InstructionMemoryEnded);
        return;
    };
    machine.steps = machine.steps.saturating_add(1);
    let Some(next_pc) = pc.checked_add(words) else {
        machine.status = MachineStatus::Error(MachineError::InstructionAddressOverflow);
        return;
    };
    machine.next_instruction_pointer = next_pc;
    if let Err(error) = machine.execute_instruction(slot, pc) {
        machine.fail_at(pc, error);
    }
}

fn signed_by_width(value: u32, width: u8) -> i32 {
    let bits = width;
    if bits >= 32 {
        return value as i32;
    }
    let mask = (1u32 << bits) - 1;
    let value = value & mask;
    let sign = 1u32 << (bits - 1);
    if value & sign == 0 {
        value as i32
    } else {
        (value as i32) - (1i32 << bits)
    }
}

#[cfg(test)]
mod calendar_clear_tests {
    use super::*;
    use crate::Calendar16k;

    #[test]
    fn unshelve_as_requires_a_complete_stack_span() {
        let mut machine = Machine::from_bytecode_calendar(Calendar16k::new(), MachineOptions);
        machine.push_stack_width(0x1234, 14).unwrap();
        let top = machine.stack_pointer;
        assert_eq!(
            machine.unshelve_range_typed(0, 3, Some(3)),
            Err(MachineError::UnshelveAsCutsStackValue { type_index: 3 })
        );
        assert_eq!(
            MachineError::UnshelveAsCutsStackValue { type_index: 3 }.message(),
            "unshelve as type index 3 would cut through a stack value"
        );
        assert_eq!(machine.stack_pointer, top);

        let mut machine = Machine::from_bytecode_calendar(Calendar16k::new(), MachineOptions);
        machine.push_stack_width(5, 7).unwrap();
        assert_eq!(
            machine.unshelve_range_typed(0, 5, Some(5)),
            Err(MachineError::UnshelveAsTypeTooLargeForStack { type_index: 5 })
        );
        assert_eq!(
            MachineError::UnshelveAsTypeTooLargeForStack { type_index: 5 }.message(),
            "type index 5 is too large for the available stack in unshelve as"
        );

        let mut machine = Machine::from_bytecode_calendar(Calendar16k::new(), MachineOptions);
        machine.push_stack_width(5, 7).unwrap();
        machine.push_stack_width(0x1234, 14).unwrap();
        machine.unshelve_range_typed(0, 5, Some(5)).unwrap();
        assert_eq!(
            machine
                .memory
                .read_high_byte(machine.stack_pointer)
                .unwrap(),
            3
        );
    }

    struct FixedClock(Option<u32>);
    impl UnknownSyscallHandler for FixedClock {
        fn dispatch_unknown(
            &self,
            _: U14,
            _: &mut dyn SyscallContext,
        ) -> Result<Option<SyscallFlow>, MachineError> {
            Ok(None)
        }
        fn utc_seconds_since_midnight(&self) -> Option<u32> {
            self.0
        }
    }

    struct FixedMillis(Option<u64>);
    impl UnknownSyscallHandler for FixedMillis {
        fn dispatch_unknown(
            &self,
            _: U14,
            _: &mut dyn SyscallContext,
        ) -> Result<Option<SyscallFlow>, MachineError> {
            Ok(None)
        }
        fn monotonic_millis(&self) -> Option<u64> {
            self.0
        }
    }

    #[test]
    fn millis_returns_low_then_high_and_wraps_at_28_bits() {
        for (millis, high, low) in [
            (0, 0, 0),
            (0x1234567, 0x48d, 0x567),
            ((1 << 28) + 0x4001, 1, 1),
        ] {
            let mut machine = Machine::from_bytecode_calendar(Calendar16k::new(), MachineOptions);
            let handler = SyscallHandler::new(
                FixedMillis(Some(millis)),
                crate::NullIoService,
                NullGpioService,
            );
            assert_eq!(
                handler
                    .dispatch(crate::Syscall::Millis.id(), &mut machine)
                    .unwrap(),
                Some(SyscallFlow::Advance)
            );
            assert_eq!(
                machine.pop_scalar_calendar_type().unwrap(),
                (CalendarValueType::U14, low)
            );
            assert_eq!(
                machine.pop_scalar_calendar_type().unwrap(),
                (CalendarValueType::U14, high)
            );
        }
        let mut machine = Machine::from_bytecode_calendar(Calendar16k::new(), MachineOptions);
        let handler = SyscallHandler::new(FixedMillis(None), crate::NullIoService, NullGpioService);
        assert!(matches!(
            handler.dispatch(crate::Syscall::Millis.id(), &mut machine),
            Err(MachineError::Runtime)
        ));
    }

    #[test]
    fn time_unshelves_bcd_in_second_minute_hour_order() {
        let mut machine = Machine::from_bytecode_calendar(Calendar16k::new(), MachineOptions);
        let handler = SyscallHandler::new(
            FixedClock(Some(23 * 3600 + 45 * 60 + 59)),
            crate::NullIoService,
            NullGpioService,
        );
        assert_eq!(
            handler
                .dispatch(crate::Syscall::Time.id(), &mut machine)
                .unwrap(),
            Some(SyscallFlow::Advance)
        );
        for expected in [0x59, 0x45, 0x23] {
            assert_eq!(
                machine.pop_scalar_calendar_type().unwrap(),
                (CalendarValueType::U7, expected)
            );
        }
        let unavailable =
            SyscallHandler::new(FixedClock(None), crate::NullIoService, NullGpioService);
        assert!(matches!(
            unavailable.dispatch(crate::Syscall::Time.id(), &mut machine),
            Err(MachineError::Runtime)
        ));
    }

    fn set_byte(calendar: &mut Calendar16k, address: usize, value: u8) {
        let word = &mut calendar.as_u14_words_mut()[address];
        *word = (*word & !nineto5_core::U14::from(0x7fu16)) | nineto5_core::U14::from(value & 0x7f);
    }

    fn get_byte(calendar: &Calendar16k, address: usize) -> u8 {
        (calendar.as_u14_words()[address] & nineto5_core::U14::from(0x7fu16)) as u8
    }

    #[test]
    fn whole_day_clear_matches_slotwise_clear() {
        // Include busy no-ops, authored instructions/source metadata, and
        // dormant code on a zero-byte day, which must remain untouched.
        let first = Calendar16k::ARENA_START + 10;
        for bits in 0..=127 {
            let mut original = Calendar16k::new();
            set_byte(&mut original, first, bits);
            set_byte(&mut original, first + 1, 127);
            set_byte(&mut original, first + 2, 1);
            let mut expected = original.clone();
            for day in first..first + 2 {
                set_byte(&mut expected, day, 0);
            }
            let mut machine = Machine::from_bytecode_calendar(original, MachineOptions);
            machine.clear_days(first as u16, 2).unwrap();
            let original = machine.memory;
            for day in first..first + 3 {
                assert_eq!(get_byte(&original, day), get_byte(&expected, day));
            }
            assert_eq!(original.arena, expected.arena);
        }
    }

    #[test]
    fn clear_days_clears_the_full_span() {
        let mut calendar = Calendar16k::new();
        let first = Calendar16k::ARENA_START + 10;
        set_byte(&mut calendar, first, 127);
        set_byte(&mut calendar, first + 1, 127);
        let mut machine = Machine::from_bytecode_calendar(calendar, MachineOptions);
        machine.clear_days(first as u16, 2).unwrap();
        assert_eq!(get_byte(&machine.memory, first), 0);
        assert_eq!(get_byte(&machine.memory, first + 1), 0);
    }
}
