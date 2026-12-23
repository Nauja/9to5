//! Compiler instruction representation before encoding into program words.

use nineto5_core::{decode_i14, f14, u14};
use nineto5_lang::bytecode::{
    Bytecode, ExtendedArgKind, ImmediateArgKind, LabelBase, RecordPathItem,
};
use nineto5_lang::{types, Numeric};
use serde::{Deserialize, Serialize};

/// A compiler instruction and its typed extension data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct BytecodeSlot<P = RecordPathItem> {
    pub bytecode: Bytecode,
    #[serde(default)]
    pub operand: Option<u14>,
    #[serde(default)]
    pub branch_expression: Option<nineto5_lang::BranchExpression>,
    #[serde(default)]
    pub branch_record_path: Vec<P>,
    #[serde(default)]
    pub branch_record_path_type: Option<u14>,
    #[serde(default)]
    pub extra_args: Vec<P>,
    #[serde(default)]
    pub extra_args_type: Option<u14>,
    /// Inline shelve instructions evaluated before this syscall is dispatched.
    #[serde(default)]
    pub syscall_args: Vec<BytecodeSlot<P>>,
    /// Total inline argument count, including arguments already on the stack.
    #[serde(default)]
    pub syscall_arg_count: nineto5_core::u7,
}

impl<P> BytecodeSlot<P> {
    pub fn new(bytecode: Bytecode) -> Self {
        Self {
            bytecode,
            operand: None,
            branch_expression: None,
            branch_record_path: Vec::new(),
            branch_record_path_type: None,
            extra_args: Vec::new(),
            extra_args_type: None,
            syscall_args: Vec::new(),
            syscall_arg_count: 0,
        }
    }

    pub fn with_operand(mut self, operand: u14) -> Self {
        self.operand = Some(operand);
        self
    }

    pub fn with_branch_expression(mut self, expression: nineto5_lang::BranchExpression) -> Self {
        self.branch_expression = Some(expression);
        self
    }

    pub fn with_branch_record_path(mut self, path: impl IntoIterator<Item = P>) -> Self {
        self.branch_record_path.extend(path);
        self
    }

    pub fn with_extra_args(mut self, args: impl IntoIterator<Item = P>) -> Self {
        self.extra_args.extend(args);
        self
    }

    pub fn with_syscall_args(mut self, args: impl IntoIterator<Item = BytecodeSlot<P>>) -> Self {
        self.syscall_args.extend(args);
        self
    }

    pub fn has_record_path(&self) -> bool {
        self.bytecode.extended_kind() == Some(ExtendedArgKind::RecordField)
    }

    pub fn label_base(&self) -> Option<LabelBase> {
        if matches!(self.bytecode, Bytecode::DispatchExtended(_)) {
            return self.operand.map(LabelBase::from_fields);
        }
        if let Some(index) = self.bytecode.small_label_index() {
            return Some(LabelBase::new(u14::from(index)));
        }
        (self.bytecode.immediate_kind() == Some(ImmediateArgKind::Label)
            || self.bytecode.extended_kind() == Some(ExtendedArgKind::RecordField))
        .then(|| self.operand.map(LabelBase::from_fields))?
    }

    pub fn immediate_value(&self) -> Option<Numeric> {
        use Bytecode::*;
        let small = match self.bytecode {
            BookChar(v) | BookNotChar(v) | BookFlipChar(v) | FreeChar(v) | MergeChar(v)
            | MergeOnlyOrChar(v) | MergeOnlyAndChar(v) | OverbookChar(v) | UnderbookChar(v)
            | RecurChar(v) | ShiftChar(v) | ShiftRollChar(v) | CompareChar(v) | ShelveChar(v) => {
                Some(v)
            }
            _ => None,
        };
        if let Some(value) = small {
            return Some(Numeric::Char(types::Char { value }));
        }
        let raw = self.operand?;
        match self.bytecode.immediate_kind()? {
            ImmediateArgKind::U14 | ImmediateArgKind::Type => {
                Some(Numeric::U14(types::U14 { value: raw }))
            }
            ImmediateArgKind::I14 => Some(Numeric::I14(types::I14 {
                value: decode_i14(raw),
            })),
            ImmediateArgKind::F14 => Some(Numeric::F14(types::F14 {
                value: f14::from_bits(raw),
            })),
            ImmediateArgKind::Label => None,
        }
    }
}
