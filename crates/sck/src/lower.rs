//! Lower parsed AST instructions directly into bytecode slots.
use crate::bytecode_slot::BytecodeSlot;
use nineto5_ast::{
    AddressExpr, BranchCondition as AstBranchCondition, CombineMode as AstCombineMode, Instruction,
    MergeSource, RecordPathStep as AstRecordPathStep, Relation, SyscallArgument, UnshelveAsOperand,
    ValueExpr,
};
use nineto5_core::{asciichar, encode_i14, encode_i7, u14, u7, U7_MAX};
use nineto5_lang::bytecode::{
    BranchArgKind, BranchCondition, BranchExpression, Bytecode as B, ExtendedArgKind as K,
    ImmediateArgKind as I, LabelBase, Offset,
};
use nineto5_lang::{types, Numeric};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingRecordPathStep {
    Field(u7),
    LiteralIndex(u14),
    LabelIndex(u14),
    Dereference,
    AsType,
    Reference,
    Length,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingRecordPathItem {
    pub step: PendingRecordPathStep,
    pub operand: Option<u14>,
}

impl PendingRecordPathItem {
    fn new(step: PendingRecordPathStep) -> Self {
        Self {
            step,
            operand: None,
        }
    }

    fn with_operand(step: PendingRecordPathStep, operand: u14) -> Self {
        Self {
            step,
            operand: Some(operand),
        }
    }
}

fn base(index: u14) -> LabelBase {
    LabelBase::new(index)
}
pub(crate) fn resolve_syscall_id(map: &crate::SyscallMapping, name: &str) -> Option<u14> {
    map.get(name).map(|definition| definition.id)
}
fn relation(r: &Relation) -> BranchCondition {
    match r {
        Relation::Eq => BranchCondition::CompareEq,
        Relation::Ne => BranchCondition::CompareNe,
        Relation::Lt => BranchCondition::CompareLt,
        Relation::Gt => BranchCondition::CompareGt,
        Relation::Le => BranchCondition::CompareLe,
        Relation::Ge => BranchCondition::CompareGe,
    }
}
fn condition(c: Option<&AstBranchCondition>) -> BranchCondition {
    match c {
        None => BranchCondition::Always,
        Some(AstBranchCondition::CompareTrue) => BranchCondition::CompareTrue,
        Some(AstBranchCondition::CompareFalse) => BranchCondition::CompareFalse,
        Some(AstBranchCondition::Relation(r)) => relation(r),
        Some(AstBranchCondition::Expression { .. }) => BranchCondition::CompareExpr,
    }
}
fn branch_opcode(condition: BranchCondition, halt: bool) -> B {
    if halt {
        B::Halt(condition)
    } else {
        B::Return(condition)
    }
}
fn immediate(
    v: Numeric,
    small: fn(asciichar) -> B,
    typed: fn(I) -> B,
) -> BytecodeSlot<PendingRecordPathItem> {
    match v {
        Numeric::Bool(n) => BytecodeSlot::new(typed(I::U14)).with_operand(u14::from(n.value)),
        Numeric::Char(n) => BytecodeSlot::new(small(n.value)),
        Numeric::Label(n) => BytecodeSlot::new(typed(I::U14)).with_operand(n.value),
        Numeric::U7(n) => BytecodeSlot::new(typed(I::U14)).with_operand(u14::from(n.value)),
        Numeric::I7(n) => {
            BytecodeSlot::new(typed(I::I14)).with_operand(encode_i14(i16::from(n.value)))
        }
        Numeric::U14(n) => BytecodeSlot::new(typed(I::U14)).with_operand(n.value),
        Numeric::I14(n) => BytecodeSlot::new(typed(I::I14)).with_operand(encode_i14(n.value)),
        Numeric::F14(n) => BytecodeSlot::new(typed(I::F14)).with_operand(n.value.bits()),
    }
}
fn type_immediate(value: u14, typed: fn(I) -> B) -> BytecodeSlot<PendingRecordPathItem> {
    BytecodeSlot::new(typed(I::Type)).with_operand(value)
}
fn val(v: &ValueExpr, syscall: &mut impl FnMut(&str) -> u14) -> Numeric {
    match v {
        ValueExpr::Bool(v) => Numeric::U14(types::U14 {
            value: u16::from(*v),
        }),
        ValueExpr::Char(v) => Numeric::Char(types::Char { value: *v }),
        ValueExpr::Int(v) => Numeric::U14(types::U14 { value: *v }),
        ValueExpr::SignedInt(v) => Numeric::I14(types::I14 { value: *v }),
        ValueExpr::Float(v) => Numeric::F14(types::F14 {
            value: nineto5_core::f14::from_bits(v.bits()),
        }),
        ValueExpr::Syscall(n) => Numeric::U14(types::U14 { value: syscall(n) }),
        // The resolver is shared with the SCK's compiler-owned type interner;
        // this sentinel cannot collide with a source syscall name.
        ValueExpr::TypeOf(kind) => Numeric::U14(types::U14 {
            value: syscall(&format!("\0typeof:{kind}")),
        }),
        ValueExpr::SpanOf(kind) => Numeric::U14(types::U14 {
            value: syscall(&format!("\0span:{kind}")),
        }),
        ValueExpr::LengthOf(kind) => Numeric::U14(types::U14 {
            value: syscall(&format!("\0length:{kind}")),
        }),
        _ => Numeric::U14(types::U14 { value: 0 }),
    }
}

fn index_item(value: Numeric) -> PendingRecordPathItem {
    let index = match value {
        Numeric::Bool(value) => u14::from(u8::from(value.value)),
        Numeric::U7(value) => u14::from(value.value),
        Numeric::I7(value) => u14::from(encode_i7(value.value)),
        Numeric::U14(value) => value.value,
        Numeric::Char(value) => u14::from(value.value),
        Numeric::Label(value) => value.value,
        Numeric::I14(value) => encode_i14(value.value),
        Numeric::F14(value) => value.value.bits(),
    };
    PendingRecordPathItem::new(PendingRecordPathStep::LiteralIndex(index))
}
fn path_steps(
    base_expr: &nineto5_ast::LabelExpr,
    steps: &[AstRecordPathStep],
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
) -> Vec<PendingRecordPathItem> {
    let mut out = Vec::new();
    let mut parent = Vec::new();
    for s in steps {
        match s {
            AstRecordPathStep::AsType(kind) => {
                out.push(PendingRecordPathItem::with_operand(
                    PendingRecordPathStep::AsType,
                    syscall(&format!("\0as_type:{kind}")),
                ));
                parent.push(format!("\0as:{kind}"));
            }
            AstRecordPathStep::Dereference => {
                out.push(PendingRecordPathItem::new(
                    PendingRecordPathStep::Dereference,
                ));
                parent.push(String::new());
            }
            AstRecordPathStep::Field(f) => {
                out.push(PendingRecordPathItem::new(PendingRecordPathStep::Field(
                    field(base_expr.lib.as_deref(), &base_expr.name, &parent, f) & U7_MAX,
                )));
                parent.push(f.clone())
            }
            AstRecordPathStep::Index(i) => match i.value.as_ref() {
                ValueExpr::AddrValue {
                    addr: AddressExpr::Label { base: b, .. },
                } => out.push(PendingRecordPathItem::new(
                    PendingRecordPathStep::LabelIndex(label(b.lib.as_deref(), &b.name)),
                )),
                x => out.push(index_item(val(x, syscall))),
            },
        }
    }
    out
}
fn address(
    a: &AddressExpr,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
    typed_op: fn(I) -> B,
    extended: fn(K) -> B,
) -> BytecodeSlot<PendingRecordPathItem> {
    match a {
        AddressExpr::Label { base: b, .. } => {
            BytecodeSlot::new(typed_op(I::Label)).with_operand(label(b.lib.as_deref(), &b.name))
        }
        AddressExpr::RecordPath { base: b, steps } => BytecodeSlot::new(extended(K::RecordField))
            .with_operand(label(b.lib.as_deref(), &b.name))
            .with_extra_args(path_steps(b, steps, label, syscall, field)),
    }
}

fn dispatch_address(
    a: &AddressExpr,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
) -> BytecodeSlot<PendingRecordPathItem> {
    match a {
        AddressExpr::Label { base: b, .. } => {
            BytecodeSlot::new(B::DispatchLabel(0)).with_operand(label(b.lib.as_deref(), &b.name))
        }
        AddressExpr::RecordPath { base: b, steps } => BytecodeSlot::new(B::DispatchExtended(0))
            .with_operand(label(b.lib.as_deref(), &b.name))
            .with_extra_args(path_steps(b, steps, label, syscall, field)),
    }
}
fn value_or_addr(
    v: &ValueExpr,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
    reference_type: &mut impl FnMut(Option<&str>, &str, &[AstRecordPathStep]) -> u14,
    small: fn(asciichar) -> B,
    typed_op: fn(I) -> B,
    extended: fn(K) -> B,
) -> BytecodeSlot<PendingRecordPathItem> {
    if let ValueExpr::AddressLength { addr } = v {
        let (b, steps) = length_path(addr, label, syscall, field);
        BytecodeSlot::new(extended(K::RecordField))
            .with_operand(b.get())
            .with_extra_args(steps)
    } else if let ValueExpr::LabelReference { addr: a } = v {
        let (b, steps) = reference_path(a, label, syscall, field, reference_type);
        BytecodeSlot::new(extended(K::RecordField))
            .with_operand(b.get())
            .with_extra_args(steps)
    } else if let ValueExpr::TypeOf(kind) = v {
        type_immediate(syscall(&format!("\0typeof:{kind}")), typed_op)
    } else {
        immediate(val(v, syscall), small, typed_op)
    }
}
fn reference_path(
    a: &AddressExpr,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
    reference_type: &mut impl FnMut(Option<&str>, &str, &[AstRecordPathStep]) -> u14,
) -> (LabelBase, Vec<PendingRecordPathItem>) {
    let (base_expr, steps) = match a {
        AddressExpr::Label { base, .. } => (base, &[][..]),
        AddressExpr::RecordPath { base, steps } => (base, steps.as_slice()),
    };
    let base_index = label(base_expr.lib.as_deref(), &base_expr.name);
    let mut path = path_steps(base_expr, steps, label, syscall, field);
    let type_index = reference_type(base_expr.lib.as_deref(), &base_expr.name, steps);
    path.push(PendingRecordPathItem::with_operand(
        PendingRecordPathStep::Reference,
        type_index,
    ));
    (base(base_index), path)
}
fn length_path(
    a: &AddressExpr,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
) -> (LabelBase, Vec<PendingRecordPathItem>) {
    path_with_terminal(a, PendingRecordPathStep::Length, label, syscall, field)
}
fn path_with_terminal(
    a: &AddressExpr,
    terminal: PendingRecordPathStep,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
) -> (LabelBase, Vec<PendingRecordPathItem>) {
    let (b, s) = match a {
        AddressExpr::Label { base, .. } => (base, &[][..]),
        AddressExpr::RecordPath { base, steps } => (base, steps.as_slice()),
    };
    let mut p = path_steps(b, s, label, syscall, field);
    p.push(PendingRecordPathItem::new(terminal));
    (base(label(b.lib.as_deref(), &b.name)), p)
}
fn branch_expr(
    c: Option<&AstBranchCondition>,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
    reference_type: &mut impl FnMut(Option<&str>, &str, &[AstRecordPathStep]) -> u14,
    path: &mut Vec<PendingRecordPathItem>,
) -> Option<BranchExpression> {
    let AstBranchCondition::Expression {
        relation: r,
        value: v,
    } = c?
    else {
        return None;
    };
    let operand = match v {
        ValueExpr::AddrValue {
            addr: AddressExpr::Label { base: b, .. },
        } => BranchOperand::Label(base(label(b.lib.as_deref(), &b.name))),
        ValueExpr::AddrValue {
            addr: AddressExpr::RecordPath { base: b, steps },
        } => {
            *path = path_steps(b, steps, label, syscall, field);
            BranchOperand::Record(base(label(b.lib.as_deref(), &b.name)))
        }
        ValueExpr::LabelReference { addr } => {
            let (b, p) = reference_path(addr, label, syscall, field, reference_type);
            *path = p;
            BranchOperand::Record(b)
        }
        ValueExpr::AddressLength { addr } => {
            let (b, p) = length_path(addr, label, syscall, field);
            *path = p;
            BranchOperand::Record(b)
        }
        _ => BranchOperand::Value(val(v, syscall)),
    };
    Some(match (r, operand) {
        (Relation::Eq, BranchOperand::Value(v)) => BranchExpression::Equal(v),
        (Relation::Ne, BranchOperand::Value(v)) => BranchExpression::NotEqual(v),
        (Relation::Lt, BranchOperand::Value(v)) => BranchExpression::Less(v),
        (Relation::Gt, BranchOperand::Value(v)) => BranchExpression::Greater(v),
        (Relation::Le, BranchOperand::Value(v)) => BranchExpression::LessEqual(v),
        (Relation::Ge, BranchOperand::Value(v)) => BranchExpression::GreaterEqual(v),
        (Relation::Eq, BranchOperand::Label(b)) => BranchExpression::EqualLabel(b),
        (Relation::Ne, BranchOperand::Label(b)) => BranchExpression::NotEqualLabel(b),
        (Relation::Lt, BranchOperand::Label(b)) => BranchExpression::LessLabel(b),
        (Relation::Gt, BranchOperand::Label(b)) => BranchExpression::GreaterLabel(b),
        (Relation::Le, BranchOperand::Label(b)) => BranchExpression::LessEqualLabel(b),
        (Relation::Ge, BranchOperand::Label(b)) => BranchExpression::GreaterEqualLabel(b),
        (Relation::Eq, BranchOperand::Record(b)) => BranchExpression::EqualRecordField(b),
        (Relation::Ne, BranchOperand::Record(b)) => BranchExpression::NotEqualRecordField(b),
        (Relation::Lt, BranchOperand::Record(b)) => BranchExpression::LessRecordField(b),
        (Relation::Gt, BranchOperand::Record(b)) => BranchExpression::GreaterRecordField(b),
        (Relation::Le, BranchOperand::Record(b)) => BranchExpression::LessEqualRecordField(b),
        (Relation::Ge, BranchOperand::Record(b)) => BranchExpression::GreaterEqualRecordField(b),
    })
}
enum BranchOperand {
    Value(Numeric),
    Label(LabelBase),
    Record(LabelBase),
}

fn branch(
    c: Option<&AstBranchCondition>,
    consult: bool,
    a: &AddressExpr,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    syscall: &mut impl FnMut(&str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
    reference_type: &mut impl FnMut(Option<&str>, &str, &[AstRecordPathStep]) -> u14,
    bexpr: &mut Option<BranchExpression>,
    bpath: &mut Vec<PendingRecordPathItem>,
) -> BytecodeSlot<PendingRecordPathItem> {
    let (b, is_record, steps) = match a {
        AddressExpr::Label { base, .. } => (base, false, Vec::new()),
        AddressExpr::RecordPath { base, steps } => {
            (base, true, path_steps(base, steps, label, syscall, field))
        }
    };
    let idx = label(b.lib.as_deref(), &b.name);
    let expr = branch_expr(c, label, syscall, field, reference_type, bpath);
    let arg = if is_record {
        BranchArgKind::ExtendedRecordField
    } else {
        BranchArgKind::ImmediateLabel
    };
    let relation = if expr.is_some() {
        BranchCondition::CompareExpr
    } else {
        condition(c)
    };
    let mut op = match (consult, relation) {
        (false, BranchCondition::Always) => B::Handoff(arg),
        (false, BranchCondition::CompareEq) => B::HandoffEq(arg),
        (false, BranchCondition::CompareNe) => B::HandoffNe(arg),
        (false, BranchCondition::CompareLt) => B::HandoffLt(arg),
        (false, BranchCondition::CompareGt) => B::HandoffGt(arg),
        (false, BranchCondition::CompareLe) => B::HandoffLe(arg),
        (false, BranchCondition::CompareGe) => B::HandoffGe(arg),
        (false, BranchCondition::CompareTrue) => B::HandoffTrue(arg),
        (false, BranchCondition::CompareFalse) => B::HandoffFalse(arg),
        (false, BranchCondition::CompareExpr) => B::HandoffExpr(arg),
        (true, BranchCondition::Always) => B::Consult(arg),
        (true, BranchCondition::CompareEq) => B::ConsultEq(arg),
        (true, BranchCondition::CompareNe) => B::ConsultNe(arg),
        (true, BranchCondition::CompareLt) => B::ConsultLt(arg),
        (true, BranchCondition::CompareGt) => B::ConsultGt(arg),
        (true, BranchCondition::CompareLe) => B::ConsultLe(arg),
        (true, BranchCondition::CompareGe) => B::ConsultGe(arg),
        (true, BranchCondition::CompareTrue) => B::ConsultTrue(arg),
        (true, BranchCondition::CompareFalse) => B::ConsultFalse(arg),
        (true, BranchCondition::CompareExpr) => B::ConsultExpr(arg),
    };
    if !is_record && idx <= u14::from(U7_MAX) && relation != BranchCondition::CompareExpr {
        op = op.with_compact_branch_label(idx as u7).unwrap_or(op);
    }
    *bexpr = expr;
    let mut slot = BytecodeSlot::new(op);
    if op.small_label_index().is_none() {
        slot = slot.with_operand(idx);
    }
    if is_record {
        slot.extra_args = steps.into();
    }
    slot
}

pub fn lower_address(
    address: &AddressExpr,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    _offset_label: &mut impl FnMut(Option<&str>, &str) -> u14,
) -> (u14, Offset) {
    match address {
        AddressExpr::Label { base: b, .. } => (label(b.lib.as_deref(), &b.name), Offset::ZERO),
        AddressExpr::RecordPath { base: b, .. } => (label(b.lib.as_deref(), &b.name), Offset::ZERO),
    }
}

pub fn lower_instruction_with(
    instruction: Instruction,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    _offset: &mut impl FnMut(Option<&str>, &str) -> u14,
) -> BytecodeSlot<PendingRecordPathItem> {
    lower_instruction_with_record_fields(instruction, label, _offset, &mut |_, _, _, _| 0)
}
pub fn lower_instruction_with_record_fields(
    instruction: Instruction,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    offset: &mut impl FnMut(Option<&str>, &str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
) -> BytecodeSlot<PendingRecordPathItem> {
    lower_instruction_with_record_fields_and_extra(
        instruction,
        label,
        offset,
        field,
        &mut None,
        &mut Vec::new(),
        &mut Vec::new(),
    )
}
pub fn lower_instruction_with_record_fields_and_extra(
    instruction: Instruction,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    offset: &mut impl FnMut(Option<&str>, &str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
    bexpr: &mut Option<BranchExpression>,
    bpath: &mut Vec<PendingRecordPathItem>,
    extra: &mut Vec<PendingRecordPathItem>,
) -> BytecodeSlot<PendingRecordPathItem> {
    lower_instruction_with_record_fields_and_extra_and_syscalls(
        instruction,
        label,
        offset,
        field,
        bexpr,
        bpath,
        extra,
        &mut |_| 0,
    )
}
pub fn lower_instruction_with_record_fields_and_extra_and_syscalls(
    instruction: Instruction,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    _offset: &mut impl FnMut(Option<&str>, &str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
    bexpr: &mut Option<BranchExpression>,
    bpath: &mut Vec<PendingRecordPathItem>,
    extra: &mut Vec<PendingRecordPathItem>,
    syscall: &mut impl FnMut(&str) -> u14,
) -> BytecodeSlot<PendingRecordPathItem> {
    lower_instruction_with_record_fields_and_extra_and_syscalls_and_reference_types(
        instruction,
        label,
        _offset,
        field,
        bexpr,
        bpath,
        extra,
        syscall,
        &mut |_, _, _| 0,
    )
}

pub fn lower_instruction_with_record_fields_and_extra_and_syscalls_and_reference_types(
    instruction: Instruction,
    label: &mut impl FnMut(Option<&str>, &str) -> u14,
    _offset: &mut impl FnMut(Option<&str>, &str) -> u14,
    field: &mut impl FnMut(Option<&str>, &str, &[String], &str) -> u7,
    bexpr: &mut Option<BranchExpression>,
    bpath: &mut Vec<PendingRecordPathItem>,
    extra: &mut Vec<PendingRecordPathItem>,
    syscall: &mut impl FnMut(&str) -> u14,
    reference_type: &mut impl FnMut(Option<&str>, &str, &[AstRecordPathStep]) -> u14,
) -> BytecodeSlot<PendingRecordPathItem> {
    macro_rules! addr {
        ($a:expr,$imm:ident,$ext:ident) => {
            address(&$a, label, syscall, field, B::$imm, B::$ext)
        };
    }
    macro_rules! valop {
        ($v:expr,$small:ident,$imm:ident,$ext:ident) => {
            value_or_addr(
                &$v,
                label,
                syscall,
                field,
                reference_type,
                B::$small,
                B::$imm,
                B::$ext,
            )
        };
    }
    let mut slot = match instruction {
        Instruction::Halt { cond } => {
            let c = if branch_expr(cond.as_ref(), label, syscall, field, reference_type, bpath)
                .map(|x| {
                    *bexpr = Some(x);
                    true
                })
                .unwrap_or(false)
            {
                BranchCondition::CompareExpr
            } else {
                condition(cond.as_ref())
            };
            BytecodeSlot::new(branch_opcode(c, true))
        }
        Instruction::Return { cond } => {
            let c = if branch_expr(cond.as_ref(), label, syscall, field, reference_type, bpath)
                .map(|x| {
                    *bexpr = Some(x);
                    true
                })
                .unwrap_or(false)
            {
                BranchCondition::CompareExpr
            } else {
                condition(cond.as_ref())
            };
            BytecodeSlot::new(branch_opcode(c, false))
        }
        Instruction::On { at } => addr!(at, OnImmediate, OnExtended),
        Instruction::OnRecordField {
            base: b,
            offset,
            field: f,
        } => {
            if let Some(i) = offset {
                extra.push(match i.value.as_ref() {
                    ValueExpr::AddrValue {
                        addr: AddressExpr::Label { base: ib, .. },
                    } => PendingRecordPathItem::new(PendingRecordPathStep::LabelIndex(label(
                        ib.lib.as_deref(),
                        &ib.name,
                    ))),
                    v => index_item(val(v, syscall)),
                });
            }
            extra.push(PendingRecordPathItem::new(PendingRecordPathStep::Field(
                field(b.lib.as_deref(), &b.name, &[], &f) & U7_MAX,
            )));
            BytecodeSlot::new(B::OnExtended(K::RecordField))
                .with_operand(label(b.lib.as_deref(), &b.name))
                .with_extra_args(core::mem::take(extra))
        }
        Instruction::Book => BytecodeSlot::new(B::BookData),
        Instruction::BookValue { value } => valop!(value, BookChar, BookImmediate, BookExtended),
        Instruction::BookAddress { at } => addr!(at, BookImmediate, BookExtended),
        Instruction::BookNot => BytecodeSlot::new(B::BookNotData),
        Instruction::BookNotValue { value } => {
            valop!(value, BookNotChar, BookNotImmediate, BookNotExtended)
        }
        Instruction::BookNotAddress { at } => addr!(at, BookNotImmediate, BookNotExtended),
        Instruction::BookFlip => BytecodeSlot::new(B::BookFlipData),
        Instruction::BookFlipValue { value } => {
            valop!(value, BookFlipChar, BookFlipImmediate, BookFlipExtended)
        }
        Instruction::BookFlipAddress { at } => addr!(at, BookFlipImmediate, BookFlipExtended),
        Instruction::Overbook => BytecodeSlot::new(B::OverbookImmediate(I::U14)).with_operand(1),
        Instruction::OverbookValue { value } => {
            valop!(value, OverbookChar, OverbookImmediate, OverbookExtended)
        }
        Instruction::OverbookAddress { at } => addr!(at, OverbookImmediate, OverbookExtended),
        Instruction::Underbook => BytecodeSlot::new(B::UnderbookImmediate(I::U14)).with_operand(1),
        Instruction::UnderbookValue { value } => {
            valop!(value, UnderbookChar, UnderbookImmediate, UnderbookExtended)
        }
        Instruction::UnderbookAddress { at } => addr!(at, UnderbookImmediate, UnderbookExtended),
        Instruction::RecurValue { value } => {
            valop!(value, RecurChar, RecurImmediate, RecurExtended)
        }
        Instruction::RecurAddress { at } => addr!(at, RecurImmediate, RecurExtended),
        Instruction::Settle { at: None } => BytecodeSlot::new(B::Settle),
        Instruction::Settle { at: Some(at) } => addr!(at, SettleImmediate, SettleExtended),
        Instruction::Inc { at } => addr!(at, IncImmediate, IncExtended),
        Instruction::Dec { at } => addr!(at, DecImmediate, DecExtended),
        Instruction::CompareValue { value } => {
            valop!(value, CompareChar, CompareImmediate, CompareExtended)
        }
        Instruction::CompareAddress { at } => addr!(at, CompareImmediate, CompareExtended),
        Instruction::Dispatch {
            syscall: Some(n), ..
        } => {
            let id = syscall(&n);
            if id <= U7_MAX as u14 {
                BytecodeSlot::new(B::DispatchSyscall(0)).with_operand(id)
            } else {
                BytecodeSlot::new(B::DispatchImmediate(0)).with_operand(id)
            }
        }
        Instruction::DispatchCall {
            syscall: n,
            args,
        } => {
            let id = syscall(&n);
            assert!(
                args.len() <= U7_MAX as usize,
                "syscall call has more than 127 inline arguments"
            );
            assert!(
                args.iter().take_while(|a| matches!(a, SyscallArgument::Unshelve)).count()
                    == args.iter().filter(|a| matches!(a, SyscallArgument::Unshelve)).count(),
                "syscall unshelve arguments must precede explicit arguments"
            );
            let count = args.len() as u7;
            let mut slot = if id <= U7_MAX as u14 {
                BytecodeSlot::new(B::DispatchSyscall(0)).with_operand(id)
            } else {
                BytecodeSlot::new(B::DispatchImmediate(0)).with_operand(id)
            };
            slot.bytecode = match slot.bytecode {
                B::DispatchSyscall(_) => B::DispatchSyscall(count),
                B::DispatchImmediate(_) => B::DispatchImmediate(count),
                _ => unreachable!(),
            };
            for argument in args {
                let instruction = match argument {
                    SyscallArgument::Value(value) => Instruction::ShelveValue { value },
                    SyscallArgument::Address(at) => Instruction::ShelveAddress { at },
                    SyscallArgument::Unshelve => {
                        slot.syscall_args.push(BytecodeSlot::new(B::UnshelveData(false)));
                        continue;
                    }
                    SyscallArgument::On => Instruction::ShelveData,
                };
                slot.syscall_args.push(
                    lower_instruction_with_record_fields_and_extra_and_syscalls_and_reference_types(
                        instruction,
                        label,
                        _offset,
                        field,
                        &mut None,
                        &mut Vec::new(),
                        &mut Vec::new(),
                        syscall,
                        reference_type,
                    ),
                );
            }
            slot
        }
        Instruction::Dispatch { at: Some(at), .. } => dispatch_address(&at, label, syscall, field),
        Instruction::Dispatch { .. } => unreachable!(),
        Instruction::Free => {
            BytecodeSlot::new(B::FreeImmediate(I::U14)).with_operand(nineto5_core::U14_MAX)
        }
        Instruction::FreeValue { value } => valop!(value, FreeChar, FreeImmediate, FreeExtended),
        Instruction::FreeAddress { at } => addr!(at, FreeImmediate, FreeExtended),
        Instruction::Merge { mode, source } => {
            let (small, imm, ext): (fn(asciichar) -> B, fn(I) -> B, fn(K) -> B) = match mode {
                AstCombineMode::Union => (B::MergeChar, B::MergeImmediate, B::MergeExtended),
                AstCombineMode::Xor => (
                    B::MergeOnlyOrChar,
                    B::MergeOnlyOrImmediate,
                    B::MergeOnlyOrExtended,
                ),
                AstCombineMode::Intersect => (
                    B::MergeOnlyAndChar,
                    B::MergeOnlyAndImmediate,
                    B::MergeOnlyAndExtended,
                ),
            };
            match source {
                MergeSource::Value(v) => {
                    match &v {
                        ValueExpr::Int(value) if *value <= u14::from(U7_MAX) => {
                            // Merge converts the operand to the destination type, so a small
                            // unsigned value can use the inline seven-bit immediate form.
                            BytecodeSlot::new(small(*value as asciichar))
                        }
                        _ => value_or_addr(
                            &v,
                            label,
                            syscall,
                            field,
                            reference_type,
                            small,
                            imm,
                            ext,
                        ),
                    }
                }
                MergeSource::Address(a) => address(&a, label, syscall, field, imm, ext),
            }
        }
        Instruction::Shift { by, roll } => {
            let (small, imm, ext): (fn(asciichar) -> B, fn(I) -> B, fn(K) -> B) = if roll {
                (
                    B::ShiftRollChar,
                    B::ShiftRollImmediate,
                    B::ShiftRollExtended,
                )
            } else {
                (B::ShiftChar, B::ShiftImmediate, B::ShiftExtended)
            };
            match by {
                None => immediate(Numeric::U14(types::U14 { value: 1 }), small, imm),
                Some(nineto5_ast::ShiftOperand::Value(v)) => {
                    value_or_addr(&v, label, syscall, field, reference_type, small, imm, ext)
                }
                Some(nineto5_ast::ShiftOperand::Address(a)) => {
                    address(&a, label, syscall, field, imm, ext)
                }
            }
        }
        Instruction::Swap { first } => addr!(first, SwapImmediate, SwapExtended),
        Instruction::Handoff { to, cond } => branch(
            cond.as_ref(),
            false,
            &to,
            label,
            syscall,
            field,
            reference_type,
            bexpr,
            bpath,
        ),
        Instruction::Consult { to, cond } => branch(
            cond.as_ref(),
            true,
            &to,
            label,
            syscall,
            field,
            reference_type,
            bexpr,
            bpath,
        ),
        Instruction::ShelveData => BytecodeSlot::new(B::ShelveData),
        Instruction::ShelveValue { value } => {
            valop!(value, ShelveChar, ShelveImmediate, ShelveExtended)
        }
        Instruction::ShelveAddress { at } => addr!(at, ShelveImmediate, ShelveExtended),
        Instruction::UnshelveData => BytecodeSlot::new(B::UnshelveData(false)),
        Instruction::UnshelveAt { at } => addr!(at, UnshelveImmediate, UnshelveExtended),
        Instruction::UnshelveAs { operand } => match operand {
            UnshelveAsOperand::StackTag => BytecodeSlot::new(B::UnshelveAsData),
            UnshelveAsOperand::Type(kind) => type_immediate(
                syscall(&format!("\0unshelve_as_type:{kind}")),
                B::UnshelveImmediate,
            ),
            UnshelveAsOperand::Value(value) => {
                immediate(val(&value, syscall), B::ShelveChar, B::UnshelveAsImmediate)
            }
            UnshelveAsOperand::Address(at) => address(
                &at,
                label,
                syscall,
                field,
                B::UnshelveAsImmediate,
                B::UnshelveAsExtended,
            ),
        },
        Instruction::UnshelveDiscard => BytecodeSlot::new(B::UnshelveData(true)),
    };
    if slot.extra_args.is_empty() && !extra.is_empty() {
        slot.extra_args = core::mem::take(extra).into();
    }
    slot.branch_expression = *bexpr;
    slot.branch_record_path = bpath.clone().into();
    slot
}
#[cfg(test)]
mod tests {
    use super::*;
    use nineto5_ast::parser::parse_instruction;

    fn lower_with_host_mapping(
        source: &[u8],
        name: &str,
        id: u14,
    ) -> BytecodeSlot<PendingRecordPathItem> {
        let instruction = parse_instruction(source).unwrap();
        let mut mapping = crate::SyscallMapping::new();
        mapping.insert(name.to_owned(), id);
        lower_instruction_with_record_fields_and_extra_and_syscalls(
            instruction,
            &mut |_, _| 0,
            &mut |_, _| 0,
            &mut |_, _, _, _| 0,
            &mut None,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut |name| resolve_syscall_id(&mapping, name).unwrap_or(0),
        )
    }

    #[test]
    fn time_resolves_from_the_host_syscall_mapping() {
        for source in [b"time".as_slice(), b"dispatch time".as_slice()] {
            let slot = lower_with_host_mapping(source, "time", 41);
            assert_eq!(slot.bytecode, B::DispatchSyscall(0));
            assert_eq!(slot.operand, Some(41));
        }
    }
    #[test]
    fn millis_resolves_from_the_host_syscall_mapping() {
        for source in [b"millis".as_slice(), b"dispatch millis".as_slice()] {
            let slot = lower_with_host_mapping(source, "millis", 42);
            assert_eq!(slot.bytecode, B::DispatchSyscall(0));
            assert_eq!(slot.operand, Some(42));
        }
    }
    #[test]
    fn datatype_resolves_from_the_host_syscall_mapping() {
        for source in [b"datatype".as_slice(), b"dispatch datatype".as_slice()] {
            let slot = lower_with_host_mapping(source, "datatype", 43);
            assert_eq!(slot.bytecode, B::DispatchSyscall(0));
            assert_eq!(slot.operand, Some(43));
        }
    }
    #[test]
    fn syscall_names_are_resolved_by_the_host_mapping() {
        for (source, name, id) in [
            (b"type".as_slice(), "type", 6),
            (b"isinstance".as_slice(), "isinstance", 7),
            (b"span".as_slice(), "span", 8),
            (b"length".as_slice(), "length", 9),
        ] {
            let slot = lower_with_host_mapping(source, name, id);
            assert_eq!(slot.bytecode, B::DispatchSyscall(0));
            assert_eq!(slot.operand, Some(id));
        }
    }
    #[test]
    fn reference_is_lowered_as_record_extension() {
        let mut l = |_: Option<&str>, _: &str| 0x35a;
        let mut o = |_: Option<&str>, _: &str| 0;
        let mut e = Vec::new();
        let slot = lower_instruction_with_record_fields_and_extra(
            parse_instruction(b"book &Base.field").unwrap(),
            &mut l,
            &mut o,
            &mut |_, _, _, _| 0,
            &mut None,
            &mut Vec::new(),
            &mut e,
        );
        assert_eq!(slot.bytecode, B::BookExtended(K::RecordField));
        assert_eq!(slot.operand, Some(0x35a));
        assert!(matches!(
            slot.extra_args.last(),
            Some(PendingRecordPathItem {
                step: PendingRecordPathStep::Reference,
                operand: Some(0),
            })
        ));
    }
}
pub fn lower_unlinked(instruction: Instruction) -> BytecodeSlot<PendingRecordPathItem> {
    lower_instruction_with(instruction, &mut |_, _| 0, &mut |_, _| 0)
}
