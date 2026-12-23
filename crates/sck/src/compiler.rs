//! Compile session: sparse schedule drafts, an instruction buffer, and label-index cursors.

use crate::bytecode_slot::BytecodeSlot;
use crate::loader::{MemPacker, Packer};
use crate::verifier::{
    DefaultStackVerifier, StackEffect, StackFlow, StackInput, StackInputType, StackInstruction,
    StackProgram, StackSource, StackValueType, StackVerifier,
};
use crate::SlotAddress;
use crate::SyscallMapping;
use crate::TypeExpr;
use anyhow::Context;
use nineto5_ast::SourceSchedule;
use nineto5_core::{encode_i14, encode_i7, u14, u7, CalendarDay, U14_MAX, U7_MAX};
use nineto5_lang::bytecode::{
    BranchCondition, BranchExpression, Bytecode, ExtendedArgKind, LabelBase, WordArgKind,
};
use nineto5_lang::{
    CalendarMetadata, CalendarType, CalendarTypeDescriptor, InstructionRef, Label, MemoryType,
    Numeric, Package, RecordField as CalendarRecordField, RecordPathItem, RecordPathStep,
    RecordType as CalendarRecordType, Schedule, SourceMap, SourceMapInstruction, SourceMapLabel,
    BITS_PER_DAY,
};
use std::collections::HashSet;
use std::collections::{BTreeMap, HashMap};
use std::fmt;

fn primitive_type_expr(tag: nineto5_lang::CalendarTypeTag) -> Option<TypeExpr> {
    Some(match tag {
        nineto5_lang::CalendarTypeTag::Label => TypeExpr::Label,
        nineto5_lang::CalendarTypeTag::Bool => TypeExpr::Bool,
        nineto5_lang::CalendarTypeTag::Char => TypeExpr::Char,
        nineto5_lang::CalendarTypeTag::U7 => TypeExpr::U7,
        nineto5_lang::CalendarTypeTag::I7 => TypeExpr::I7,
        nineto5_lang::CalendarTypeTag::U14 => TypeExpr::U14,
        nineto5_lang::CalendarTypeTag::I14 => TypeExpr::I14,
        nineto5_lang::CalendarTypeTag::F14 => TypeExpr::F14,
        nineto5_lang::CalendarTypeTag::Type => TypeExpr::Type,
        _ => return None,
    })
}

fn builtin_type_expr_at(
    types: &[CalendarTypeDescriptor],
    index: usize,
    visiting: &mut HashSet<usize>,
    resolved: &mut HashMap<usize, TypeExpr>,
) -> anyhow::Result<Option<TypeExpr>> {
    if let Some(kind) = resolved.get(&index) {
        return Ok(Some(kind.clone()));
    }
    let descriptor = *types
        .get(index)
        .with_context(|| format!("built-in type references missing type index {index}"))?;
    if descriptor.is_empty() {
        return Ok(None);
    }
    anyhow::ensure!(
        visiting.insert(index),
        "built-in type descriptors contain a recursive array or pointer cycle at index {index}"
    );

    let kind = if let Some(kind) = primitive_type_expr(descriptor.tag()) {
        Some(kind)
    } else {
        use nineto5_lang::CalendarTypeTag as Tag;
        match descriptor.tag() {
            Tag::Array => {
                let element_index = usize::from(descriptor.payload);
                let element = builtin_type_expr_at(types, element_index, visiting, resolved)?
                    .with_context(|| {
                        format!(
                            "array type at index {index} references empty type index {element_index}"
                        )
                    })?;
                let element_span = types[element_index].value_span;
                anyhow::ensure!(
                    element_span > 0 && descriptor.value_span > 0,
                    "array type at index {index} must have nonzero element and value spans"
                );
                anyhow::ensure!(
                    descriptor.value_span % element_span == 0,
                    "array type at index {index} has a span not divisible by its element span"
                );
                Some(TypeExpr::array(
                    element,
                    descriptor.value_span / element_span,
                ))
            }
            Tag::Pointer => {
                anyhow::ensure!(
                    descriptor.value_span == 2,
                    "pointer type at index {index} must have a two-byte value span"
                );
                let target_index = usize::from(descriptor.payload);
                let target = builtin_type_expr_at(types, target_index, visiting, resolved)?
                    .with_context(|| {
                        format!(
                            "pointer type at index {index} references empty type index {target_index}"
                        )
                    })?;
                Some(TypeExpr::pointer(target))
            }
            Tag::GenericRecord => {
                anyhow::ensure!(
                    descriptor.payload == 0 && descriptor.value_span > 0,
                    "generic record type at index {index} must have zero payload and a nonzero value span"
                );
                // Generic records have per-source layouts; this descriptor is
                // not a unique source-level type expression.
                None
            }
            tag if tag.raw() >= 12 => {
                anyhow::ensure!(
                    descriptor.payload == 0 && descriptor.value_span > 0,
                    "custom record type at index {index} must have zero payload and a nonzero value span"
                );
                Some(TypeExpr::HostRecord(tag.raw()))
            }
            _ => anyhow::bail!("unsupported built-in type tag at index {index}"),
        }
    };
    visiting.remove(&index);
    if let Some(kind) = &kind {
        resolved.insert(index, kind.clone());
    }
    Ok(kind)
}

/// One source-local problem discovered while compiling a schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileDiagnostic {
    pub schedule: String,
    pub location: SourceMapInstruction,
    pub source_line: String,
    pub message: String,
}

/// A batch of independent source diagnostics from one compilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileDiagnosticsError {
    pub diagnostics: Vec<CompileDiagnostic>,
}

impl fmt::Display for CompileDiagnosticsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "compilation found {} errors", self.diagnostics.len())?;
        for diagnostic in &self.diagnostics {
            let location = &diagnostic.location;
            write!(
                f,
                "\n\n{}:{}:{}\n{}\n",
                diagnostic.schedule, location.line_no, location.column, diagnostic.source_line
            )?;
            if location.column > 0 {
                writeln!(
                    f,
                    "{}{}",
                    " ".repeat(location.column.saturating_sub(1) as usize),
                    "^".repeat(location.length.max(1) as usize)
                )?;
            }
            write!(f, "error: {}", diagnostic.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for CompileDiagnosticsError {}

/// Compile-time staging program shared by schedules before final calendar layout.
/// It stores pending SCK paths separately from the runtime path encoding.
#[derive(Debug, Clone)]
pub(crate) struct InstructionBuffer {
    next_offset: usize,
    instructions: HashMap<u14, BytecodeSlot<crate::lower::PendingRecordPathItem>>,
}

impl Default for InstructionBuffer {
    fn default() -> Self {
        Self {
            next_offset: 1,
            instructions: HashMap::new(),
        }
    }
}

impl InstructionBuffer {
    pub fn intern(
        &mut self,
        slot: &BytecodeSlot<crate::lower::PendingRecordPathItem>,
    ) -> InstructionRef {
        let word_offset =
            u14::try_from(self.next_offset).expect("instruction buffer exceeds u14 word offsets");
        assert!(self.next_offset <= usize::from(U14_MAX));
        self.next_offset += 1;
        self.instructions.insert(word_offset, slot.clone());
        InstructionRef {
            word_offset: Some(word_offset),
        }
    }

    pub fn instruction_at(
        &self,
        offset: u14,
    ) -> Option<&BytecodeSlot<crate::lower::PendingRecordPathItem>> {
        self.instructions.get(&offset)
    }
}

fn absolute_label_index(index: u14, label_start: usize) -> anyhow::Result<u14> {
    let absolute = label_start
        .checked_add(usize::from(index))
        .context("label index overflow")?;
    u14::try_from(absolute).context("absolute label index exceeds u14")
}

fn relocate_path_labels(path: &mut [RecordPathItem], label_start: usize) -> anyhow::Result<()> {
    for item in path {
        if matches!(item.step, RecordPathStep::IndexLabel) {
            let index = item
                .operand
                .context("label index path step has no operand")?;
            item.operand = Some(absolute_label_index(index, label_start)?);
        }
    }
    Ok(())
}

fn relocate_branch_expression_labels(
    expression: &mut BranchExpression,
    label_start: usize,
) -> anyhow::Result<()> {
    use BranchExpression::*;
    let base = match expression {
        EqualLabel(base)
        | NotEqualLabel(base)
        | LessLabel(base)
        | GreaterLabel(base)
        | LessEqualLabel(base)
        | GreaterEqualLabel(base) => Some(base),
        _ => None,
    };
    if let Some(base) = base {
        base.set_index(absolute_label_index(base.index(), label_start)?);
    }
    Ok(())
}

fn relocate_slot_labels(slot: &mut BytecodeSlot, label_start: usize) -> anyhow::Result<()> {
    if let Some(base) = slot.label_base().filter(|_| !slot.has_record_path()) {
        let index = absolute_label_index(base.index(), label_start)?;
        if index <= u14::from(U7_MAX) {
            if let Some(bytecode) = slot.bytecode.with_small_label(index as u7) {
                slot.bytecode = bytecode;
                slot.operand = None;
            } else {
                slot.operand = Some(index);
            }
        } else {
            slot.operand = Some(index);
        }
    }
    relocate_path_labels(&mut slot.extra_args, label_start)?;
    for argument in &mut slot.syscall_args {
        relocate_slot_labels(argument, label_start)?;
    }
    if let Some(expression) = &mut slot.branch_expression {
        relocate_branch_expression_labels(expression, label_start)?;
    }
    relocate_path_labels(&mut slot.branch_record_path, label_start)
}

fn compact_slot_paths(
    mut slot: BytecodeSlot<crate::lower::PendingRecordPathItem>,
    labels: &[Label],
    types: &[CalendarTypeDescriptor],
    type_spans: &[u14],
    records: &[CalendarRecordType],
    program_days: usize,
) -> anyhow::Result<BytecodeSlot> {
    let syscall_args = core::mem::take(&mut slot.syscall_args);
    let mut compiled = BytecodeSlot::new(slot.bytecode);
    compiled.operand = slot.operand;
    compiled.branch_expression = slot.branch_expression;
    if !slot.extra_args.is_empty() {
        let base = compiled
            .label_base()
            .context("record path has no base label")?;
        let root = labels
            .get(usize::from(base.index()))
            .context("record path base label is missing")?
            .kind;
        let root = u14::from(root);
        let (mut path, type_index) =
            compact_record_path(&slot.extra_args, root, labels, types, type_spans, records)
                .with_context(|| {
                    format!(
                "compacting record path from label index {} (type {}) with pending steps {:?}",
                base.index(),
                root,
                slot.extra_args
            )
                })?;
        let address = record_path_base_address(base, labels, types, program_days)?;
        compiled.operand = Some(fold_record_path_offset(address, &mut path)?);
        compiled.extra_args = path.into();
        compiled.extra_args_type = Some(type_index);
    }
    if !slot.branch_record_path.is_empty() {
        let base = match compiled.branch_expression.as_ref() {
            Some(
                BranchExpression::EqualRecordField(base)
                | BranchExpression::NotEqualRecordField(base)
                | BranchExpression::LessRecordField(base)
                | BranchExpression::GreaterRecordField(base)
                | BranchExpression::LessEqualRecordField(base)
                | BranchExpression::GreaterEqualRecordField(base),
            ) => *base,
            _ => anyhow::bail!("branch record path has no record-field expression"),
        };
        let root = labels
            .get(usize::from(base.index()))
            .context("branch record path base label is missing")?
            .kind;
        let root = u14::from(root);
        let (mut path, type_index) = compact_record_path(
            &slot.branch_record_path,
            root,
            labels,
            types,
            type_spans,
            records,
        )
        .with_context(|| {
            format!(
                "compacting branch record path from label index {} (type {}) with pending steps {:?}",
                base.index(), root, slot.branch_record_path
            )
        })?;
        let address = record_path_base_address(base, labels, types, program_days)?;
        let address = fold_record_path_offset(address, &mut path)?;
        set_branch_record_base(
            compiled
                .branch_expression
                .as_mut()
                .context("branch record path has no expression")?,
            address,
        )?;
        compiled.branch_record_path = path.into();
        compiled.branch_record_path_type = Some(type_index);
    }
    compiled.syscall_args = syscall_args
        .into_iter()
        .map(|argument| {
            compact_slot_paths(argument, labels, types, type_spans, records, program_days)
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    compiled.syscall_arg_count = slot.syscall_arg_count;
    Ok(compiled)
}

fn record_path_base_address(
    base: LabelBase,
    labels: &[Label],
    types: &[CalendarTypeDescriptor],
    program_days: usize,
) -> anyhow::Result<u14> {
    let label = labels
        .get(usize::from(base.index()))
        .context("record path base label is missing")?;
    let kind = types
        .get(usize::from(label.kind))
        .context("record path base label has an invalid type")?;
    anyhow::ensure!(!kind.is_label(), "record path base must be a RAM label");
    let logical_day = usize::try_from(label.day).context("record path label address overflow")?;
    let ram_address = logical_day
        .checked_sub(program_days)
        .context("record path label is outside RAM")?;
    u14::try_from(ram_address).context("record path RAM address exceeds u14")
}

fn fold_record_path_offset(
    base_address: u14,
    path: &mut Vec<RecordPathItem>,
) -> anyhow::Result<u14> {
    let offset = if path
        .first()
        .is_some_and(|item| matches!(item.step, RecordPathStep::Offset))
    {
        path.remove(0)
            .operand
            .context("record path offset is missing")?
    } else {
        0
    };
    u14::try_from(
        usize::from(base_address)
            .checked_add(usize::from(offset))
            .context("record path base address overflow")?,
    )
    .context("record path base address exceeds u14")
}

fn set_branch_record_base(expression: &mut BranchExpression, address: u14) -> anyhow::Result<()> {
    let base = match expression {
        BranchExpression::EqualRecordField(base)
        | BranchExpression::NotEqualRecordField(base)
        | BranchExpression::LessRecordField(base)
        | BranchExpression::GreaterRecordField(base)
        | BranchExpression::LessEqualRecordField(base)
        | BranchExpression::GreaterEqualRecordField(base) => base,
        _ => anyhow::bail!("branch record path has no record-field expression"),
    };
    *base = LabelBase::new(address);
    Ok(())
}

fn compact_record_path(
    path: &[crate::lower::PendingRecordPathItem],
    root_type: u14,
    labels: &[Label],
    types: &[CalendarTypeDescriptor],
    type_spans: &[u14],
    records: &[CalendarRecordType],
) -> anyhow::Result<(Vec<RecordPathItem>, u14)> {
    use crate::lower::PendingRecordPathStep as Pending;
    let type_segment_count = path
        .iter()
        .filter(|item| matches!(item.step, Pending::AsType))
        .count();
    anyhow::ensure!(
        type_segment_count <= 1
            && (type_segment_count == 0
                || matches!(path.last().map(|item| item.step), Some(Pending::AsType))),
        "record path type override must appear once at the end"
    );
    let decode = |index: u14| {
        types
            .get(usize::from(index))
            .copied()
            .ok_or_else(|| anyhow::anyhow!("invalid type index {index} in record path"))
    };
    let span = |index: u14| {
        type_spans
            .get(usize::from(index))
            .copied()
            .map(|span| usize::from(span.max(1)))
            .ok_or_else(|| anyhow::anyhow!("invalid element span for type {index}"))
    };
    let mut kind_index = root_type;
    let mut kind = decode(kind_index)?;
    let mut output = Vec::new();
    let mut offset = 0usize;
    let flush_offset =
        |offset: &mut usize, output: &mut Vec<RecordPathItem>| -> anyhow::Result<()> {
            if *offset != 0 {
                output.push(RecordPathItem::payload(
                    RecordPathStep::Offset,
                    u14::try_from(*offset).context("record path offset exceeds u14")?,
                ));
                *offset = 0;
            }
            Ok(())
        };

    for item in path {
        match item.step {
            Pending::AsType => {
                // Overrides change compile-time type resolution only. Keep the
                // accumulated offset so adjacent static steps collapse into one.
                kind_index = item
                    .operand
                    .context("record path type override is missing")?;
                kind = decode(kind_index)?;
            }
            Pending::Field(field_index) => {
                let record_index = (kind.is_record())
                    .then(|| {
                        records
                            .iter()
                            .position(|record| record.type_index.map(u14::from) == Some(kind_index))
                    })
                    .flatten()
                    .or_else(|| {
                        kind.is_custom_record()
                            .then(|| kind.tag().raw())
                            .and_then(|tag| {
                                records
                                    .iter()
                                    .position(|record| record.host_tag == Some(tag))
                            })
                    });
                let Some(record_index) = record_index else {
                    anyhow::bail!(
                        "field selection {field_index} in record path requires a record; current type {kind_index} is {kind:?}"
                    )
                };
                let field = records
                    .get(record_index)
                    .and_then(|record| record.fields.get(usize::from(field_index)))
                    .context("record field index is out of range")?;
                offset = offset
                    .checked_add(usize::from(field.offset))
                    .context("record field offset overflow")?;
                kind_index = field.kind.clone();
                kind = decode(kind_index)?;
            }
            Pending::LiteralIndex(index) => {
                let Some(element) = kind.array_element() else {
                    anyhow::bail!("indexing in record path requires an array")
                };
                let count = array_length(kind_index, types, type_spans)?;
                anyhow::ensure!(index < count, "record array index is out of range");
                offset = offset
                    .checked_add(
                        usize::from(index)
                            .checked_mul(span(u14::from(element))?)
                            .context("array offset overflow")?,
                    )
                    .context("record path offset overflow")?;
                kind_index = u14::from(element);
                kind = decode(kind_index)?;
            }
            Pending::LabelIndex(label_index) => {
                flush_offset(&mut offset, &mut output)?;
                let Some(element) = kind.array_element() else {
                    anyhow::bail!("indexing in record path requires an array")
                };
                let count = array_length(kind_index, types, type_spans)?;
                let target = labels
                    .get(usize::from(label_index))
                    .context("unknown label used as a record array index")?;
                anyhow::ensure!(
                    matches!(
                        decode(u14::from(target.kind))?.tag(),
                        nineto5_lang::types::CalendarTypeTag::U7
                            | nineto5_lang::types::CalendarTypeTag::I7
                            | nineto5_lang::types::CalendarTypeTag::U14
                            | nineto5_lang::types::CalendarTypeTag::I14
                    ),
                    "record array index label must be an integer"
                );
                output.push(RecordPathItem::index_label(
                    label_index,
                    u14::try_from(span(u14::from(element))?).context("array stride exceeds u14")?,
                    count,
                ));
                kind_index = u14::from(element);
                kind = decode(kind_index)?;
            }
            Pending::Dereference => {
                flush_offset(&mut offset, &mut output)?;
                let Some(target) = kind.pointer_target() else {
                    anyhow::bail!("dereference in record path requires a pointer")
                };
                output.push(RecordPathItem::new(RecordPathStep::Dereference));
                kind_index = u14::from(target);
                kind = decode(kind_index)?;
            }
            Pending::Reference => {
                flush_offset(&mut offset, &mut output)?;
                kind_index = item
                    .operand
                    .context("reference path is missing its result type")?;
                kind = decode(kind_index)?;
                output.push(RecordPathItem::new(RecordPathStep::Reference));
            }
            Pending::Length => {
                flush_offset(&mut offset, &mut output)?;
                let Some(element) = kind.array_element() else {
                    anyhow::bail!("length path requires an array")
                };
                let length = array_length(kind_index, types, type_spans)?;
                let _ = element;
                output.push(RecordPathItem::payload(RecordPathStep::Length, length));
                kind_index = 5;
                return Ok((output, kind_index));
            }
            Pending::Stop => break,
        }
    }
    flush_offset(&mut offset, &mut output)?;
    let _ = kind;
    Ok((output, kind_index))
}

fn array_length(
    type_index: u14,
    types: &[CalendarTypeDescriptor],
    type_spans: &[u14],
) -> anyhow::Result<u14> {
    let Some(element) = types
        .get(usize::from(type_index))
        .copied()
        .and_then(|kind| kind.array_element())
    else {
        anyhow::bail!("array length requested for a non-array type")
    };
    let array_span = type_spans
        .get(usize::from(type_index))
        .copied()
        .context("array type has no span entry")?;
    let element_span = type_spans
        .get(usize::from(element))
        .copied()
        .context("array element type has no span entry")?
        .max(1);
    Ok(array_span / element_span)
}

fn encode_path(words: &mut Vec<u14>, path: &[RecordPathItem], type_index: u14) {
    assert!(
        path.iter()
            .all(|item| !matches!(item.step, RecordPathStep::Stop)),
        "legacy Stop steps are not emitted in record paths"
    );
    for item in path {
        words.push(u14::from(u8::from(item.step)));
        match item.step {
            RecordPathStep::Offset | RecordPathStep::Length => {
                words.push(item.operand.expect("record path payload is missing"));
            }
            RecordPathStep::IndexLabel => {
                words.push(item.operand.expect("index label is missing"));
                words.push(item.scale.expect("index stride is missing"));
                words.push(item.limit.expect("index length is missing"));
            }
            RecordPathStep::Dereference | RecordPathStep::Reference => {
                assert!(item.operand.is_none() && item.scale.is_none());
            }
            RecordPathStep::Stop => unreachable!(),
        }
    }
    if !matches!(
        path.last().map(|item| item.step),
        Some(RecordPathStep::Length)
    ) {
        let type_index = nineto5_lang::CalendarTypeIndex::try_from(type_index)
            .expect("compiled record path type index must fit seven bits");
        words.push(nineto5_lang::encode_record_path_type(type_index));
    }
}

fn encode_branch_expression(value: &BranchExpression) -> Vec<u14> {
    use BranchExpression as E;
    enum Operand {
        Immediate(Numeric),
        Label(LabelBase),
    }
    let (relation, kind, operand) = match *value {
        E::Equal(value) => (0, numeric_kind(value), Operand::Immediate(value)),
        E::NotEqual(value) => (1, numeric_kind(value), Operand::Immediate(value)),
        E::Less(value) => (2, numeric_kind(value), Operand::Immediate(value)),
        E::Greater(value) => (3, numeric_kind(value), Operand::Immediate(value)),
        E::LessEqual(value) => (4, numeric_kind(value), Operand::Immediate(value)),
        E::GreaterEqual(value) => (5, numeric_kind(value), Operand::Immediate(value)),
        E::EqualLabel(value) => (0, 8, Operand::Label(value)),
        E::NotEqualLabel(value) => (1, 8, Operand::Label(value)),
        E::LessLabel(value) => (2, 8, Operand::Label(value)),
        E::GreaterLabel(value) => (3, 8, Operand::Label(value)),
        E::LessEqualLabel(value) => (4, 8, Operand::Label(value)),
        E::GreaterEqualLabel(value) => (5, 8, Operand::Label(value)),
        E::EqualRecordField(value) => (0, 9, Operand::Label(value)),
        E::NotEqualRecordField(value) => (1, 9, Operand::Label(value)),
        E::LessRecordField(value) => (2, 9, Operand::Label(value)),
        E::GreaterRecordField(value) => (3, 9, Operand::Label(value)),
        E::LessEqualRecordField(value) => (4, 9, Operand::Label(value)),
        E::GreaterEqualRecordField(value) => (5, 9, Operand::Label(value)),
    };
    let mut words = Vec::with_capacity(2);
    words.push(u14::from(
        BranchCondition::from_expression_parts(relation, kind).unwrap() as u8,
    ));
    match operand {
        Operand::Immediate(value) => {
            let bits = match value {
                Numeric::U7(bits) => u14::from(bits.value),
                Numeric::I7(bits) => u14::from(encode_i7(bits.value)),
                Numeric::U14(bits) => bits.value,
                Numeric::Bool(bits) => u14::from(u8::from(bits.value)),
                Numeric::I14(bits) => encode_i14(bits.value),
                Numeric::F14(bits) => bits.value.bits(),
                Numeric::Char(bits) => u14::from(bits.value),
                Numeric::Label(bits) => bits.value,
            };
            words.push(bits);
        }
        Operand::Label(label) => words.push(label.get()),
    }
    words
}

fn numeric_kind(value: Numeric) -> u8 {
    match value {
        Numeric::Char(_) => 0,
        Numeric::U7(_) => 1,
        Numeric::I7(_) => 2,
        Numeric::Bool(_) => 3,
        Numeric::U14(_) => 4,
        Numeric::I14(_) => 5,
        Numeric::F14(_) => 6,
        Numeric::Label(_) => 7,
    }
}

fn encode_instruction_words(slot: &BytecodeSlot) -> Vec<u14> {
    let mut words = vec![slot.bytecode.opcode_word()];
    if slot.bytecode.has_operand() {
        words.push(slot.operand.expect("typed opcode must have a payload"));
    }
    if slot.has_record_path() {
        encode_path(
            &mut words,
            &slot.extra_args,
            slot.extra_args_type.expect("record path type is missing"),
        );
    } else {
        assert!(slot.extra_args.is_empty());
    }
    if slot.bytecode.has_branch_expression() {
        let expression = slot
            .branch_expression
            .as_ref()
            .expect("expression opcode must have an expression");
        words.extend(encode_branch_expression(expression));
        if expression.has_record_field() {
            encode_path(
                &mut words,
                &slot.branch_record_path,
                slot.branch_record_path_type
                    .expect("branch record path type is missing"),
            );
        } else {
            assert!(slot.branch_record_path.is_empty());
        }
    } else {
        assert!(slot.branch_expression.is_none());
        assert!(slot.branch_record_path.is_empty());
    }
    if matches!(
        slot.bytecode,
        Bytecode::DispatchSyscall(_)
            | Bytecode::DispatchWord(_)
            | Bytecode::DispatchLabel(_)
            | Bytecode::DispatchExtended(_)
    ) {
        assert!(slot.syscall_arg_count <= nineto5_core::U7_MAX);
    } else {
        assert!(slot.syscall_args.is_empty());
        assert_eq!(slot.syscall_arg_count, 0);
    }
    for argument in &slot.syscall_args {
        words.extend(encode_instruction_words(argument));
    }
    if matches!(
        slot.bytecode,
        Bytecode::DispatchSyscall(_)
            | Bytecode::DispatchWord(_)
            | Bytecode::DispatchLabel(_)
            | Bytecode::DispatchExtended(_)
    ) {
        words.push(Bytecode::ShelveU7(slot.syscall_arg_count).opcode_word());
        words.push(0);
    }
    words
}

#[derive(Debug, Clone)]
struct DraftDay {
    byte: u7,
    source_day: Option<u32>,
    slots: [u14; BITS_PER_DAY as usize],
    sources: [Option<SourceMapInstruction>; BITS_PER_DAY as usize],
    source_lines: [Option<String>; BITS_PER_DAY as usize],
}

impl Default for DraftDay {
    fn default() -> Self {
        Self {
            byte: 0,
            source_day: None,
            slots: [0; BITS_PER_DAY as usize],
            sources: core::array::from_fn(|_| None),
            source_lines: core::array::from_fn(|_| None),
        }
    }
}

/// Mutable compile session with sparse schedule drafts and label-index cursors.
///
/// [`Self::compile`] loads the entry schedule and `schedules:` dependencies from
/// [`Self::packer`]. Finished calendars drop the session via
/// [`Self::into_package`].
///
/// The name→index maps live only on this session; the emitted calendar profile
/// addresses schedules and labels by dense index.
#[derive(derive_builder::Builder)]
#[builder(
    pattern = "owned",
    setter(skip),
    build_fn(name = "build_uninitialized", private)
)]
pub struct Compiler {
    /// Host-provided type descriptors to emit before types discovered in
    /// source. Descriptors are placed at the indices assigned by the host;
    /// additional types retain the order in which the compiler discovers them.
    #[builder(default, setter)]
    pub builtin_types: Vec<CalendarTypeDescriptor>,
    #[builder(default)]
    pub schedules: Vec<Schedule>,
    #[builder(default)]
    pub label_targets: Vec<Option<Label>>,
    #[builder(default)]
    pub(crate) label_kinds: Vec<Option<TypeExpr>>,
    /// Source identity for each allocated label-table index.
    #[builder(default)]
    pub label_sources: HashMap<u14, SourceMapLabel>,
    #[builder(default)]
    pub record_types: Vec<crate::LinkedRecordType>,
    /// Deduplicated type table under construction, populated on demand.
    #[builder(default)]
    pub(crate) types: Vec<CalendarTypeDescriptor>,
    #[builder(default)]
    type_spans: Vec<u14>,
    #[builder(default)]
    type_indices: HashMap<TypeExpr, u14>,
    /// Sparse bytes for deferred value labels.
    #[builder(default)]
    data_days: BTreeMap<i32, DraftDay>,
    /// Sparse day maps, one per schedule. Keys are day offsets from that
    /// schedule's provisional origin; finalization relocates them by start.
    #[builder(default)]
    schedule_days: Vec<BTreeMap<i32, DraftDay>>,
    #[builder(default)]
    pub(crate) schedule_origins: Vec<i32>,
    /// Shared sparse instruction stream. Slot maps only retain references into it.
    #[builder(default)]
    pub(crate) instruction_words: InstructionBuffer,
    #[builder(default)]
    pub data_start: i32,
    #[builder(default)]
    pub data_end: i32,
    #[builder(default)]
    pub entry: u32,
    /// Requested runtime image format. `compile` stages through Vec before it
    /// selects or validates the final output profile.
    #[builder(default, setter)]
    pub calendar_type: MemoryType,
    /// `Some(None)` selects the smallest fitting fixed profile; `Some(Some(..))`
    /// records an explicit requested profile while compiling through Vec.
    #[builder(default)]
    pub(crate) profile_selection: Option<Option<MemoryType>>,
    /// Compile-time schedule name → dense index (not serialized into the image).
    #[builder(default)]
    schedule_names: HashMap<String, u32>,
    /// Compile-time qualified label → dense index (not serialized into the image).
    #[builder(default)]
    pub labels: HashMap<String, u14>,
    /// Host-assigned indexes keyed by fully qualified source names, such as
    /// `Main.Counter`. Unmapped labels fill the lowest unreserved indexes.
    /// Every mapped label must exist and the final table must be contiguous.
    /// Configure through the builder or [`Self::set_label_indexes`] before
    /// registering any labels. Const labels cannot be assigned runtime indexes.
    #[builder(default, setter)]
    label_indexes: HashMap<String, u14>,
    #[builder(default)]
    reserved_label_indexes: HashSet<u14>,
    #[builder(default)]
    pub(crate) host_labels: Vec<(String, nineto5_ast::SourceScheduleEntry)>,
    #[builder(default)]
    pub(crate) host_global_labels: HashSet<String>,
    #[builder(default)]
    pub(crate) attached_host_labels: HashSet<String>,
    #[builder(default)]
    pub(crate) host_label_owners: HashMap<String, String>,
    /// Bare names exported by schedules registered through
    /// [`Compiler::add_global_schedule_source`].
    #[builder(default)]
    pub global_labels: HashMap<String, u14>,
    /// Schedule names whose labels are exported globally.
    #[builder(default)]
    pub global_schedules: HashSet<String>,
    /// First logical instruction day for each schedule with code.
    #[builder(default)]
    schedule_first_instructions: HashMap<String, (i32, u32)>,
    /// Authored global schedules queued before compiling the entry schedule.
    #[builder(default)]
    pub global_sources: Vec<(SourceSchedule, String)>,
    /// Compile-time record name → dense global type ID.
    #[builder(default)]
    pub record_names: HashMap<String, u16>,
    /// Number of source-defined records, whose legacy descriptor IDs occupy 0..128.
    #[builder(default)]
    pub(crate) source_record_count: u16,
    /// Compile-time qualified record-array label → record type ID.
    #[builder(default)]
    pub record_label_types: HashMap<String, (u16, bool)>,
    /// Schedule / schedule source packer used while compiling.
    #[builder(setter, default = "Box::new(MemPacker::default())")]
    pub packer: Box<dyn Packer>,
    #[builder(default = "true", setter)]
    pub include_source_map: bool,
    #[builder(default = "true", setter)]
    pub include_source: bool,
    /// Independent source-local diagnostics accumulated during schedule lowering.
    pub(crate) compile_diagnostics: Vec<CompileDiagnostic>,
    /// Source syscall name to numeric dispatch ID mapping used during lowering.
    #[builder(default, setter)]
    pub syscall_mapping: Option<SyscallMapping>,
    /// Stack verifier strategy, replaceable by compiler clients.
    #[builder(default = "Some(Box::new(DefaultStackVerifier))")]
    stack_verifier: Option<Box<dyn StackVerifier>>,
    /// Provisional next free schedule day; final positions are assigned when
    /// the accumulated drafts are converted into the selected calendar profile.
    #[builder(default)]
    pub layout_cursor: i32,
    /// Next address while allocating value labels in RAM.
    #[builder(default)]
    pub data_cursor: i32,
    /// Value declarations are held until every schedule's instructions have
    /// been laid out, so values cannot split the instruction region.
    #[builder(default)]
    pub(crate) pending_values: Vec<(String, SourceSchedule, Vec<u32>, String)>,
    #[builder(default)]
    pub(crate) values_finalized: bool,
    #[builder(default)]
    next_label_index: usize,
}

const FIXED_CALENDAR_TYPES: &[MemoryType] = &[
    MemoryType::Calendar128,
    MemoryType::Calendar256,
    MemoryType::Calendar512,
    MemoryType::Calendar1k,
    MemoryType::Calendar2k,
    MemoryType::CalendarRam256,
    MemoryType::CalendarRam512,
    MemoryType::CalendarRam1k,
    MemoryType::CalendarRam2k,
    MemoryType::Calendar4k,
    MemoryType::CalendarRam4k,
    MemoryType::Calendar8k,
    MemoryType::CalendarRam8k,
    MemoryType::Calendar16k,
    MemoryType::CalendarRam16k,
    MemoryType::CalendarRam32k,
    MemoryType::Calendar32k,
];

fn profile_fits(
    profile: MemoryType,
    type_count: usize,
    label_count: usize,
    program_count: usize,
    ram_required: usize,
) -> bool {
    profile != MemoryType::Vec
        && type_count <= profile.type_capacity()
        && label_count <= profile.label_capacity()
        && program_count <= profile.program_capacity()
        && profile.program_start() + program_count + CalendarMetadata::WORD_COUNT
            <= profile.memory_words()
        && ram_required <= profile.ram_capacity()
}

fn best_fitting_profile(
    type_count: usize,
    label_count: usize,
    program_count: usize,
    ram_required: usize,
) -> Option<MemoryType> {
    FIXED_CALENDAR_TYPES
        .iter()
        .copied()
        .filter(|profile| {
            profile_fits(
                *profile,
                type_count,
                label_count,
                program_count,
                ram_required,
            )
        })
        .min_by_key(|profile| profile.memory_words() * 2 + profile.ram_capacity())
}

fn reprofile_vec_package(
    package: Package,
    target: MemoryType,
    ram_used: usize,
) -> anyhow::Result<Package> {
    let old_type_count = package.type_count;
    let old_label_count = package.label_count;
    let old_program_count = package.program_count;
    let old_program_start = package.program_start();
    let old_program_end = package.program_end();
    let old_metadata_start = old_program_end;
    let old_labels_start = CalendarTypeDescriptor::WORD_COUNT * old_type_count;
    let old_label_kinds_start = old_labels_start + old_label_count;
    let words = package.rom;

    let mut image = vec![0; target.memory_words()];
    let new_types_start = target.types_start();
    let new_labels_start = target.labels_start();
    let new_label_kinds_start = target.label_kinds_start();
    let new_program_start = target.program_start();
    let new_metadata_start = target.metadata_start();

    let type_words = CalendarTypeDescriptor::WORD_COUNT * old_type_count;
    image[new_types_start..new_types_start + type_words].copy_from_slice(&words[..type_words]);
    image[new_labels_start..new_labels_start + old_label_count]
        .copy_from_slice(&words[old_labels_start..old_labels_start + old_label_count]);
    image[new_label_kinds_start..new_label_kinds_start + old_label_count]
        .copy_from_slice(&words[old_label_kinds_start..old_label_kinds_start + old_label_count]);
    image[new_program_start..new_program_start + old_program_count]
        .copy_from_slice(&words[old_program_start..old_program_start + old_program_count]);
    image[new_metadata_start..new_metadata_start + CalendarMetadata::WORD_COUNT].copy_from_slice(
        &words[old_metadata_start..old_metadata_start + CalendarMetadata::WORD_COUNT],
    );

    let relocate_pc = |address: u14| -> anyhow::Result<u14> {
        let address = usize::from(address);
        if (old_program_start..old_program_start + old_program_count).contains(&address) {
            u14::try_from(new_program_start + address - old_program_start)
                .context("relocated program address does not fit u14")
        } else {
            Ok(address as u14)
        }
    };

    for index in 0..old_label_count {
        let kind = usize::from(words[old_label_kinds_start + index]);
        let type_word = kind * CalendarTypeDescriptor::WORD_COUNT;
        if CalendarTypeDescriptor::from_word(words[type_word]).is_some_and(|kind| kind.is_label()) {
            let address = words[old_labels_start + index];
            image[new_labels_start + index] = relocate_pc(address)?;
        }
    }
    image[new_metadata_start] = relocate_pc(image[new_metadata_start])?;

    let mut source_map = package.source_map;
    for (day_index, day) in &mut source_map.days {
        let occupied = source_map.event_bytes.get(day_index).copied().unwrap_or(0);
        for (hour, slot) in day.slots.iter_mut().enumerate() {
            if occupied & (1 << hour) != 0 {
                slot.instruction = relocate_pc(slot.instruction)?;
            }
        }
    }
    for address in source_map.program_map.values_mut() {
        *address = relocate_pc(*address)?;
    }
    source_map.program_to_compiled_day = source_map
        .program_to_compiled_day
        .into_iter()
        .map(|(address, day)| Ok((relocate_pc(address)?, day)))
        .collect::<anyhow::Result<_>>()?;

    let ram = package.ram[..ram_used.min(package.ram.len())].to_vec();
    Ok(Package::new_with_ram(target, image, ram, source_map))
}

impl Default for Compiler {
    fn default() -> Self {
        Self::new()
    }
}

fn verifier_type_at(type_indices: &HashMap<TypeExpr, u14>, index: u14) -> Option<TypeExpr> {
    type_indices
        .iter()
        .find_map(|(kind, &candidate)| (candidate == index).then(|| kind.clone()))
}

fn verifier_effect(
    slot: &BytecodeSlot,
    type_indices: &HashMap<TypeExpr, u14>,
    syscall_mapping: Option<&SyscallMapping>,
    labels: &[Label],
    label_kinds: &[Option<TypeExpr>],
    record_types: &[crate::LinkedRecordType],
    data_pointer_kind: Option<TypeExpr>,
) -> StackEffect {
    use Bytecode as B;
    use TypeExpr as T;
    let mut effect = StackEffect::none();
    let known_label_type = |index: u14| {
        label_kinds
            .get(usize::from(index))
            .cloned()
            .flatten()
            .or_else(|| {
                labels
                    .get(usize::from(index))
                    .and_then(|label| verifier_type_at(type_indices, u14::from(label.kind)))
            })
    };
    match slot.bytecode {
        B::ShelveData => effect.outputs.push(StackValueType::Any),
        B::ShelveChar(_) => effect.outputs.push(StackValueType::known(T::Char)),
        B::ShelveU7(_) => effect.outputs.push(StackValueType::known(T::U7)),
        B::ShelveLabel(index) => effect.outputs.push(
            known_label_type(u14::from(index))
                .map(StackValueType::known)
                .unwrap_or(StackValueType::Any),
        ),
        B::ShelveExtended(ExtendedArgKind::Label) => {
            let kind = slot
                .label_base()
                .and_then(|base| known_label_type(base.index()));
            effect.outputs.push(
                kind.map(StackValueType::known)
                    .unwrap_or(StackValueType::Any),
            );
        }
        B::ShelveWord(_) => {
            let kind = if slot.bytecode.word_kind() == Some(WordArgKind::Type) {
                Some(T::Type)
            } else {
                slot.immediate_value().map(|value| match value {
                    Numeric::Bool(_) => T::Bool,
                    Numeric::Char(_) => T::Char,
                    Numeric::Label(_) => T::Label,
                    Numeric::U7(_) => T::U7,
                    Numeric::I7(_) => T::I7,
                    Numeric::U14(_) => T::U14,
                    Numeric::I14(_) => T::I14,
                    Numeric::F14(_) => T::F14,
                })
            };
            effect.outputs.push(
                kind.map(StackValueType::known)
                    .unwrap_or(StackValueType::Any),
            );
        }
        B::ShelveExtended(_) => {
            let kind = slot
                .extra_args_type
                .and_then(|index| verifier_type_at(type_indices, index));
            effect.outputs.push(
                kind.map(StackValueType::known)
                    .unwrap_or(StackValueType::Any),
            );
        }
        B::UnshelveData(_) | B::UnshelveLabel(_) | B::UnshelveExtended(_) => {
            effect.inputs.push(StackInput::consume_any())
        }
        B::UnshelveAsWord(_)
        | B::UnshelveAsLabel(_)
        | B::UnshelveAsExtended(_)
        | B::UnshelveAsData => {
            let kind = match slot.bytecode {
                B::UnshelveAsData => data_pointer_kind.clone(),
                B::UnshelveAsWord(WordArgKind::Type) => slot
                    .operand
                    .and_then(|index| verifier_type_at(type_indices, index)),
                B::UnshelveAsLabel(index) => known_label_type(u14::from(index)),
                B::UnshelveAsExtended(_) => slot
                    .extra_args_type
                    .and_then(|index| verifier_type_at(type_indices, index)),
                _ => None,
            };
            if let Some(kind) = kind {
                if let Some(fields) = verifier_record_fields(kind, record_types) {
                    effect
                        .inputs
                        .extend(fields.into_iter().rev().map(|_| StackInput::consume_any()));
                } else {
                    effect.inputs.push(StackInput::consume_any());
                }
            } else {
                effect.inputs.push(StackInput::consume_any());
            }
        }
        B::DispatchSyscall(id) => {
            effect = verifier_syscall_effect(
                u14::from(id),
                slot.syscall_arg_count,
                syscall_mapping,
                record_types,
            );
            effect
                .inputs
                .insert(0, StackInput::consume_one_of(vec![T::Char]));
        }
        B::DispatchWord(_) => {
            effect = slot
                .operand
                .map(|id| {
                    verifier_syscall_effect(
                        id,
                        slot.syscall_arg_count,
                        syscall_mapping,
                        record_types,
                    )
                })
                .unwrap_or_else(StackEffect::unknown);
            effect
                .inputs
                .insert(0, StackInput::consume_one_of(vec![T::Char]));
        }
        B::DispatchLabel(_) | B::DispatchExtended(_) => effect = StackEffect::unknown(),
        _ => {}
    }
    for argument in &slot.syscall_args {
        effect.initial_pushes.extend(
            verifier_effect(
                argument,
                type_indices,
                syscall_mapping,
                labels,
                label_kinds,
                record_types,
                data_pointer_kind.clone(),
            )
            .outputs,
        );
    }
    if matches!(
        slot.bytecode,
        B::DispatchSyscall(_) | B::DispatchWord(_) | B::DispatchLabel(_) | B::DispatchExtended(_)
    ) {
        effect.initial_pushes.push(StackValueType::known(T::Char));
    }
    effect
}

fn verifier_record_fields(
    kind: TypeExpr,
    record_types: &[crate::LinkedRecordType],
) -> Option<Vec<TypeExpr>> {
    let index = match &kind {
        TypeExpr::Record(index) => *index,
        TypeExpr::HostRecord(tag) => record_types
            .iter()
            .position(|record| record.host_tag == Some(*tag))?
            as u14,
        TypeExpr::Array(element, _) => {
            return verifier_record_fields((**element).clone(), record_types);
        }
        _ => return None,
    };
    let record = record_types.get(usize::from(index))?;
    Some(
        record
            .fields
            .iter()
            .map(|field| field.kind.clone())
            .collect(),
    )
}

fn record_id_in_type(mut kind: TypeExpr, records: &[crate::LinkedRecordType]) -> Option<u14> {
    while kind.is_pointer() {
        kind = kind.pointer_target()?;
    }
    match &kind {
        TypeExpr::Record(id) => Some(*id),
        TypeExpr::Array(element, _) => record_id_in_type((**element).clone(), records),
        TypeExpr::HostRecord(tag) => records
            .iter()
            .position(|record| record.host_tag == Some(*tag))
            .and_then(|index| u14::try_from(index).ok()),
        _ => None,
    }
}

fn verifier_syscall_effect(
    id: u14,
    argument_count: u7,
    mapping: Option<&SyscallMapping>,
    records: &[crate::LinkedRecordType],
) -> StackEffect {
    let Some(definition) = mapping.and_then(|mapping| mapping.definition_for_id(id)) else {
        return StackEffect::unknown();
    };
    let mut effect = definition.stack_effect(records, argument_count);
    for input in &mut effect.inputs {
        if let StackInputType::OneOf(kinds) = &mut input.kind {
            for kind in kinds {
                *kind = resolve_host_type(kind.clone(), records).unwrap_or_else(|| kind.clone());
            }
        }
    }
    for output in &mut effect.outputs {
        if let StackValueType::OneOf(kinds) = output {
            for kind in kinds {
                *kind = resolve_host_type(kind.clone(), records).unwrap_or_else(|| kind.clone());
            }
        }
    }
    effect
}

fn resolve_host_type(kind: TypeExpr, records: &[crate::LinkedRecordType]) -> Option<TypeExpr> {
    match kind {
        TypeExpr::HostRecord(tag) => records
            .iter()
            .position(|record| record.host_tag == Some(tag))
            .and_then(|index| u14::try_from(index).ok())
            .map(TypeExpr::Record),
        TypeExpr::Array(element, count) => Some(TypeExpr::array(
            resolve_host_type(*element, records)?,
            count,
        )),
        TypeExpr::Pointer(target) => Some(TypeExpr::pointer(resolve_host_type(*target, records)?)),
        other => Some(other),
    }
}

impl std::fmt::Debug for Compiler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compiler")
            .field("schedules", &self.schedules)
            .field("label_targets", &self.label_targets)
            .field("label_sources", &self.label_sources)
            .field("record_types", &self.record_types)
            .field("types", &self.types)
            .field("data_start", &self.data_start)
            .field("data_end", &self.data_end)
            .field("entry", &self.entry)
            .field("calendar_type", &self.calendar_type)
            .field("data_cursor", &self.data_cursor)
            .field("schedule_names", &self.schedule_names)
            .field("labels", &self.labels)
            .field("global_labels", &self.global_labels)
            .field("global_schedules", &self.global_schedules)
            .field(
                "schedule_first_instructions",
                &self.schedule_first_instructions,
            )
            .field("global_sources", &self.global_sources.len())
            .field("record_names", &self.record_names)
            .field("record_label_types", &self.record_label_types)
            .field("include_source_map", &self.include_source_map)
            .field("include_source", &self.include_source)
            .field("compile_diagnostics", &self.compile_diagnostics)
            .field("syscall_mapping", &self.syscall_mapping)
            .field("stack_verifier_enabled", &self.stack_verifier.is_some())
            .field("next_label_index", &self.next_label_index)
            .finish_non_exhaustive()
    }
}

impl CompilerBuilder {
    /// Validate the options and initialize a compile session.
    pub fn build(self) -> anyhow::Result<Compiler> {
        let use_fixed_profile = self.calendar_type.is_some();
        let use_custom_builtin_types = self.builtin_types.is_some();
        let mut compiler = self.build_uninitialized().map_err(anyhow::Error::from)?;
        let label_indexes = std::mem::take(&mut compiler.label_indexes);
        compiler.set_label_indexes(label_indexes)?;
        if use_fixed_profile {
            compiler.profile_selection = Some(Some(compiler.calendar_type));
        }

        let mut builtin_types = std::mem::take(&mut compiler.builtin_types);
        if use_custom_builtin_types {
            compiler.seed_builtin_types(&builtin_types)?;
        }
        compiler.builtin_types = std::mem::take(&mut builtin_types);
        Ok(compiler)
    }
}

impl Compiler {
    /// Create a builder for a compiler configured with host and output options.
    pub fn builder() -> CompilerBuilder {
        CompilerBuilder::default()
    }

    /// Reserve runtime label indexes for the host before registering labels.
    ///
    /// Names use the exact `ScheduleName.LabelName` spelling. Duplicate indexes,
    /// malformed names, and indexes outside the calendar capacity are rejected.
    /// Compilation also rejects mappings to absent or const labels and gaps in
    /// the completed table. Calling this replaces the previous mapping.
    pub fn set_label_indexes(&mut self, indexes: HashMap<String, u14>) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.next_label_index == 0 && self.labels.is_empty() && self.label_targets.is_empty(),
            "host label indexes must be configured before allocating labels"
        );
        let mut reserved = HashSet::new();
        for (name, &index) in &indexes {
            anyhow::ensure!(
                name.split_once('.')
                    .is_some_and(|(schedule, label)| !schedule.is_empty()
                        && !label.is_empty()
                        && !label.contains('.')),
                "host label name {name:?} must be fully qualified as ScheduleName.LabelName"
            );
            anyhow::ensure!(
                usize::from(index) < self.calendar_type.label_capacity(),
                "host label {name} index {index} exceeds calendar label capacity {}",
                self.calendar_type.label_capacity()
            );
            anyhow::ensure!(reserved.insert(index), "duplicate host label index {index}");
        }
        self.label_indexes = indexes;
        self.reserved_label_indexes = reserved;
        Ok(())
    }

    pub(crate) fn label_index_for_name(&mut self, name: &str) -> Option<u14> {
        self.label_indexes
            .get(name)
            .copied()
            .or_else(|| self.allocate_label_index())
    }

    pub(crate) fn validate_host_label_indexes(&self) -> anyhow::Result<()> {
        for (name, index) in &self.label_indexes {
            anyhow::ensure!(
                self.labels.get(name) == Some(index),
                "host-mapped label {name} was never registered (const labels have no runtime index)"
            );
        }
        if let Some(index) = self.label_targets.iter().position(Option::is_none) {
            if self
                .labels
                .values()
                .any(|&assigned| usize::from(assigned) == index)
            {
                anyhow::bail!("label index {index} was referenced but never defined");
            }
            anyhow::bail!(
                "label index {index} is unassigned; host label indexes must produce a contiguous table without gaps"
            );
        }
        Ok(())
    }

    /// Replace the compiler's stack verifier implementation.
    pub fn set_stack_verifier(&mut self, verifier: impl StackVerifier + 'static) {
        self.stack_verifier = Some(Box::new(verifier));
    }

    /// Disable stack verification for this compilation.
    pub fn disable_stack_verifier(&mut self) {
        self.stack_verifier = None;
    }

    pub(crate) fn fail_on_compile_diagnostics(&mut self) -> anyhow::Result<()> {
        if self.compile_diagnostics.is_empty() {
            return Ok(());
        }
        Err(anyhow::Error::new(CompileDiagnosticsError {
            diagnostics: std::mem::take(&mut self.compile_diagnostics),
        }))
    }

    /// Create a compiler with the default in-memory packer and primitive types.
    pub fn new() -> Self {
        Self::builder()
            .build()
            .expect("the default compiler configuration is valid")
    }

    pub(crate) fn seed_builtin_types(
        &mut self,
        builtin_types: &[CalendarTypeDescriptor],
    ) -> anyhow::Result<()> {
        // The compiler recognizes the nine primitive tags, but their indices
        // belong to the host. Require each tag once, then place every supplied
        // descriptor at its declared table index. Preserve unassigned indices
        // as empty slots so primitive indices need not be dense or start at 0.
        let primitives: Vec<_> = builtin_types
            .iter()
            .copied()
            .filter(|descriptor| primitive_type_expr(descriptor.tag()).is_some())
            .collect();
        let primitive_kinds: HashSet<_> = primitives
            .iter()
            .filter_map(|descriptor| primitive_type_expr(descriptor.tag()))
            .collect();
        anyhow::ensure!(
            primitives.len() == 9 && primitive_kinds.len() == 9,
            "built-in type configuration must include each primitive type exactly once"
        );

        let mut descriptors = builtin_types.to_vec();
        descriptors.sort_by_key(|descriptor| descriptor.type_index);
        for descriptor in descriptors {
            let target_index = usize::from(descriptor.type_index);
            anyhow::ensure!(
                target_index < self.calendar_type.type_capacity(),
                "host builtin type index {target_index} exceeds the calendar's type table capacity"
            );
            anyhow::ensure!(
                target_index >= self.types.len(),
                "host builtin type indices must be unique"
            );
            while self.types.len() < target_index {
                let index = nineto5_lang::CalendarTypeIndex::try_from(self.types.len())
                    .context("calendar type index exceeds seven bits")?;
                self.types
                    .push(CalendarTypeDescriptor::Empty.with_indices(index, index));
                self.type_spans.push(0);
            }
            if let Some(kind) = primitive_type_expr(descriptor.tag()) {
                anyhow::ensure!(
                    descriptor.payload == 0 && descriptor.value_span == kind.span(),
                    "primitive descriptor at index {target_index} has an invalid payload or value span"
                );
                let assigned_index = self.push_type(kind, descriptor, descriptor.value_span)?;
                anyhow::ensure!(
                    usize::from(assigned_index) == target_index,
                    "primitive descriptor index does not match its host-assigned index"
                );
            } else {
                anyhow::ensure!(
                    !descriptor.is_empty(),
                    "empty descriptors are reserved for unassigned type-table slots"
                );
                let assigned_index = self.append_type(descriptor, descriptor.value_span)?;
                anyhow::ensure!(
                    usize::from(assigned_index) == target_index,
                    "builtin descriptor index does not match its host-assigned index"
                );
            }
        }

        // Build expression-to-index mappings for configured composite and
        // host record descriptors. Resolving by table index allows nested
        // descriptors to refer forward to types assigned later in the table.
        let mut resolved = HashMap::new();
        let mut visiting = HashSet::new();
        for index in 0..self.types.len() {
            let Some(kind) =
                builtin_type_expr_at(&self.types, index, &mut visiting, &mut resolved)?
            else {
                continue;
            };
            self.type_indices
                .entry(kind)
                .or_insert(u14::try_from(index)?);
        }
        let registered_hosts: Vec<_> = self
            .record_types
            .iter()
            .enumerate()
            .filter_map(|(id, record)| {
                let id = u16::try_from(id).ok()?;
                record.host_tag.map(|tag| (id, tag, record.span))
            })
            .collect();
        for (record_id, tag, span) in registered_hosts {
            self.map_registered_host_record(record_id, tag, span)?;
        }
        Ok(())
    }

    /// Connect a registered host record layout to a descriptor assigned by
    /// the host. Also re-key previously seeded arrays and pointers that refer
    /// to the record's stable tag.
    pub(crate) fn map_registered_host_record(
        &mut self,
        record_id: u16,
        tag: u14,
        span: u14,
    ) -> anyhow::Result<()> {
        let descriptors = self.types.iter().chain(self.builtin_types.iter());
        let mut matching = descriptors.filter(|descriptor| descriptor.tag().raw() == tag);
        if let Some(descriptor) = matching.next() {
            anyhow::ensure!(
                descriptor.value_span == span,
                "host record tag {tag} has descriptor span {}, but its registered fields span {span}",
                descriptor.value_span
            );
            for other in matching {
                anyhow::ensure!(
                    other.value_span == span,
                    "host record tag {tag} has inconsistent descriptor spans"
                );
            }
            self.type_indices
                .entry(TypeExpr::Record(u14::from(record_id)))
                .or_insert(u14::from(descriptor.type_index));
        }

        let aliases: Vec<_> = self
            .type_indices
            .iter()
            .filter_map(|(kind, &index)| {
                resolve_host_type(kind.clone(), &self.record_types)
                    .map(|resolved| (resolved, index))
            })
            .collect();
        for (kind, index) in aliases {
            self.type_indices.entry(kind).or_insert(index);
        }
        Ok(())
    }

    /// Consume the session and return the finished package.
    pub fn into_package(self) -> Package {
        self.try_into_package()
            .expect("compiler value regions must fit the calendar address space")
    }

    /// Consume the session, allocating deferred values after all instruction
    /// regions and returning an error if the complete layout exceeds memory.
    pub fn try_into_package(mut self) -> anyhow::Result<Package> {
        self.fail_on_compile_diagnostics()?;
        let profile_selection = self.profile_selection;
        self.finalize_value_regions()?;
        self.validate_host_labels()?;
        self.validate_host_label_indexes()?;
        let used_host_records = self.intern_calendar_types()?;
        let mut compiled_labels = Vec::with_capacity(self.label_targets.len());
        let label_targets = self.label_targets.clone();
        let label_kinds = self.label_kinds.clone();
        for (target, kind) in label_targets.into_iter().zip(label_kinds) {
            let mut target = target.expect("compiler must resolve every allocated label");
            let kind = kind.expect("compiler must resolve label type");
            target.kind = nineto5_lang::CalendarTypeIndex::try_from(self.intern_kind(kind)?)
                .context("label type index exceeds seven bits")?;
            compiled_labels.push(target);
        }
        let mut compiled_records = Vec::with_capacity(self.record_types.len());
        let linked_records = self.record_types.clone();
        for (record_id, record) in linked_records.iter().enumerate() {
            let include_fields =
                record.host_tag.is_none() || used_host_records.contains(&(record_id as u16));
            let mut fields = Vec::with_capacity(if include_fields {
                record.fields.len()
            } else {
                0
            });
            if include_fields {
                for field in &record.fields {
                    fields.push(CalendarRecordField {
                        name: field.name.clone(),
                        kind: self.intern_kind(field.kind.clone())?,
                        offset: field.offset,
                    });
                }
            }
            compiled_records.push(CalendarRecordType {
                name: record.name.clone(),
                type_index: u14::try_from(record_id)
                    .ok()
                    .and_then(|record_id| {
                        self.type_indices.get(&TypeExpr::Record(record_id)).copied()
                    })
                    .and_then(|index| u7::try_from(index).ok()),
                schedule: record.schedule.clone(),
                fields,
                span: record.span,
                host_tag: record.host_tag,
            });
        }
        // Assemble the selected profile directly. The fixed Calendar32k type
        // has different table boundaries from Calendar8k, so using it as an
        // intermediate silently shifts the smaller profile's program.
        let calendar_type = self.calendar_type;
        let label_count = compiled_labels.len();
        let dynamic = calendar_type == MemoryType::Vec;
        let type_capacity = if dynamic {
            self.types.len()
        } else {
            calendar_type.type_capacity()
        };
        let label_capacity = if dynamic {
            label_count
        } else {
            calendar_type.label_capacity()
        };
        let program_start = CalendarTypeDescriptor::WORD_COUNT * type_capacity + 2 * label_capacity;
        let memory_words = if dynamic {
            usize::from(U14_MAX) + 1
        } else {
            calendar_type.memory_words()
        };
        let program_capacity = if dynamic {
            memory_words.saturating_sub(program_start)
        } else {
            calendar_type.program_capacity()
        };
        let mut type_table = vec![CalendarTypeDescriptor::Empty; type_capacity];
        type_table[..self.types.len()].copy_from_slice(&self.types);
        let mut type_spans = vec![0; type_capacity];
        type_spans[..self.type_spans.len()].copy_from_slice(&self.type_spans);
        let mut labels = vec![0; label_capacity];
        let mut label_kinds = vec![0; label_capacity];
        let mut metadata = CalendarMetadata { start_address: 0 };
        let mut source_map = SourceMap {
            entry: self.entry,
            schedules: self.schedules,
            ..SourceMap::default()
        };
        let label_start = 0;
        source_map.labels.extend(
            self.label_sources
                .into_iter()
                .map(|(index, label)| Ok((absolute_label_index(index, label_start)?, label)))
                .collect::<anyhow::Result<Vec<_>>>()?,
        );
        source_map.record_types = compiled_records;
        anyhow::ensure!(
            label_count <= label_capacity,
            "calendar has more than {} labels",
            label_capacity
        );
        let staged_program = self.instruction_words;
        anyhow::ensure!(
            self.types.len() <= type_capacity,
            "calendar has more than {} types",
            type_capacity
        );
        source_map.type_count =
            u32::try_from(self.types.len()).context("type count does not fit the source map")?;
        let program_days = self.data_start.clamp(0, memory_words as i32) as usize;
        source_map.program_map_size =
            u14::try_from(program_days).context("program day count does not fit the source map")?;
        anyhow::ensure!(
            compiled_labels.is_empty()
                || label_start + compiled_labels.len() - 1 <= usize::from(U14_MAX),
            "absolute label index exceeds u14"
        );
        let path_labels = compiled_labels.clone();
        let mut all_days = self.data_days;
        for (schedule_index, days) in self.schedule_days.into_iter().enumerate() {
            let Some(schedule) = source_map.schedules.get(schedule_index) else {
                continue;
            };
            for (relative_day, draft) in days {
                let target = all_days
                    .entry(i32::from(schedule.start_day()) + relative_day)
                    .or_default();
                target.byte |= draft.byte;
                if target.source_day.is_none() {
                    target.source_day = draft.source_day;
                }
                for (index, slot) in draft.slots.into_iter().enumerate() {
                    if slot != 0 {
                        target.slots[index] = slot;
                        target.sources[index] = draft.sources[index].clone();
                        target.source_lines[index] = draft.source_lines[index].clone();
                    }
                }
            }
        }
        let mut opcode_words = Vec::new();
        let mut verifier_slots = Vec::new();
        let mut program_map: Vec<Option<CalendarDay>> = vec![None; program_days];
        for day in 0..program_days {
            let Some(draft) = all_days.get(&(day as i32)) else {
                continue;
            };
            let first_opcode = opcode_words.len();
            for (hour, staged_offset) in draft.slots.iter().copied().enumerate() {
                if staged_offset == 0 {
                    continue;
                }
                let Some(slot) = staged_program.instruction_at(staged_offset).cloned() else {
                    anyhow::bail!("invalid staged instruction offset {staged_offset}");
                };
                let mut slot = compact_slot_paths(
                    slot,
                    &path_labels,
                    &type_table,
                    &type_spans,
                    &source_map.record_types,
                    program_days,
                )?;
                relocate_slot_labels(&mut slot, label_start)?;
                let words = encode_instruction_words(&slot);
                let offset = u14::try_from(opcode_words.len())
                    .context("opcode program exceeds u14 addresses")?;
                let end = opcode_words
                    .len()
                    .checked_add(words.len())
                    .ok_or_else(|| anyhow::anyhow!("instruction buffer length overflow"))?;
                anyhow::ensure!(
                    end <= usize::from(U14_MAX),
                    "opcode program exceeds u14 addresses"
                );
                opcode_words.extend_from_slice(&words);
                let absolute_address = program_start
                    .checked_add(usize::from(offset))
                    .context("instruction address overflow")?;
                let absolute_next = absolute_address
                    .checked_add(words.len())
                    .context("instruction end address overflow")?;
                let source = draft.sources[hour].as_ref().map(|source| StackSource {
                    raw: source.raw.clone(),
                    source_line: draft.source_lines[hour]
                        .clone()
                        .unwrap_or_else(|| source.raw.clone()),
                    line: usize::try_from(source.line_no).unwrap_or(usize::MAX),
                    column: usize::try_from(source.column).unwrap_or(usize::MAX),
                    length: usize::try_from(source.length).unwrap_or(usize::MAX),
                });
                verifier_slots.push((
                    u14::try_from(absolute_address)
                        .context("instruction address does not fit u14")?,
                    u14::try_from(absolute_next)
                        .context("instruction end address does not fit u14")?,
                    slot.clone(),
                    source,
                ));
                let slot_address = SlotAddress::at_index(day as i32, hour as u8);
                let source_slot =
                    &mut source_map.days.entry(slot_address.day).or_default().slots[hour];
                let instruction_address = program_start
                    .checked_add(usize::from(offset))
                    .context("instruction address overflow")?;
                source_slot.instruction = u14::try_from(instruction_address)
                    .context("instruction address does not fit u14")?;
                source_map
                    .program_to_compiled_day
                    .insert(source_slot.instruction, day as u14);
                source_slot.source = draft.sources[hour].clone().unwrap_or_default();
            }
            if opcode_words.len() > first_opcode {
                program_map[day] = Some(
                    u14::try_from(first_opcode).context("program map opcode day exceeds u14")?,
                );
            }
        }
        // The end address is a virtual Halt Always for control-flow analysis.
        // It is not emitted into the program; the runtime halts when it reaches
        // this address (or the ROM limit).
        let terminal_halt_pc = opcode_words.len();
        // Keep the SCK's logical-day lookup for tooling, but compile executable
        // labels to the instruction address itself so the runtime needs no map.
        let code_day_to_pc = program_map.clone();
        let mut data_end = program_days.max(usize::try_from(self.data_end.max(0)).unwrap_or(0));
        for label in &path_labels {
            if type_table[usize::from(label.kind)].is_label() {
                continue;
            }
            let span = type_spans
                .get(usize::from(label.kind))
                .copied()
                .context("label has an invalid data type")?;
            data_end = data_end.max(usize::from(label.day).saturating_add(usize::from(span)));
        }
        for (&day, _) in &all_days {
            if (0..memory_words as i32).contains(&day) {
                data_end = data_end.max(day as usize + 1);
            }
        }
        anyhow::ensure!(
            data_end <= usize::from(U14_MAX) + 1,
            "compiled data section exceeds the u14 RAM byte address space"
        );
        anyhow::ensure!(
            data_end.saturating_sub(program_days) <= usize::from(U14_MAX) + 1,
            "compiled RAM exceeds the u14 byte address space"
        );
        let ram_bytes_len = data_end.saturating_sub(program_days);
        let opcode_end = opcode_words.len();
        let program_end = opcode_end;
        let rom_required_words = program_start
            .saturating_add(program_end)
            .saturating_add(CalendarMetadata::WORD_COUNT);
        let ram_required_bytes = ram_bytes_len.saturating_add(3);
        let ram_capacity = if dynamic {
            usize::from(U14_MAX) + 1
        } else {
            calendar_type.ram_capacity()
        };
        let ram_storage_capacity = if dynamic {
            usize::from(U14_MAX) + 1
        } else {
            ram_bytes_len
        };
        if program_end > program_capacity
            || rom_required_words > memory_words
            || ram_required_bytes > ram_capacity
        {
            anyhow::bail!(
                "compiled image does not fit calendar type {}: ROM requires {rom_required_words}/{memory_words} words (program {program_end}/{program_capacity} words); RAM requires {ram_required_bytes}/{ram_capacity} bytes",
                calendar_type.name(),
            );
        }
        source_map.opcode_end =
            u14::try_from(opcode_end).context("opcode end does not fit in u14")?;
        source_map.program_size =
            u14::try_from(program_end).context("program size does not fit in u14")?;

        let empty_pc = u14::try_from(program_start + terminal_halt_pc)
            .context("empty program PC does not fit u14")?;
        for (day, pc) in program_map.into_iter().enumerate() {
            let Some(pc) = pc else {
                continue;
            };
            let day = u14::try_from(day).context("program map day does not fit in u14")?;
            let pc = pc
                .checked_add(program_start as u14)
                .context("program map opcode address overflow")?;
            source_map.program_map.insert(day, pc);
        }
        let mut ram = vec![0u8; ram_storage_capacity];
        let ram_byte_address = |logical_day: usize| -> Option<usize> {
            if (program_days..data_end).contains(&logical_day) {
                Some(logical_day - program_days)
            } else {
                None
            }
        };
        for (day, draft) in all_days {
            if day < 0 {
                continue;
            }
            let logical_day = day as usize;
            if logical_day < program_days {
                source_map
                    .event_bytes
                    .insert(logical_day as u14, draft.byte & nineto5_core::U7_MAX);
            }
            let Some(byte_address) = ram_byte_address(logical_day) else {
                continue;
            };
            ram[byte_address] = draft.byte & nineto5_core::U7_MAX;
            if let Some(source_day) = draft.source_day {
                source_map.compiled_to_source_day.insert(
                    u14::try_from(byte_address).context("RAM byte address does not fit in u14")?,
                    source_day,
                );
            }
        }
        for ((destination, kind_destination), label) in labels
            .iter_mut()
            .zip(label_kinds.iter_mut())
            .zip(path_labels.iter())
        {
            *kind_destination = u14::from(label.kind);
            let day = if type_table[usize::from(label.kind)].is_label() {
                let logical_day = usize::from(label.day);
                let pc = code_day_to_pc
                    .get(logical_day)
                    .and_then(|pc| *pc)
                    .with_context(|| {
                        format!("instruction label has no instruction on day {logical_day}")
                    })?;
                program_start
                    .checked_add(usize::from(pc))
                    .context("instruction label address overflow")?
            } else {
                ram_byte_address(usize::from(label.day))
                    .context("label address falls outside RAM allocation")?
            };
            if type_table[usize::from(label.kind)].is_label() {
                anyhow::ensure!(
                    day < program_start + program_capacity,
                    "code label address exceeds calendar program"
                );
            } else {
                anyhow::ensure!(day < ram.len(), "value label address exceeds RAM");
            }
            *destination = u14::try_from(day).context("label address does not fit in u14")?;
        }
        let program_words = opcode_words;
        let metadata_start = if dynamic {
            program_start + program_end
        } else {
            calendar_type.metadata_start()
        };
        let image_words = if dynamic {
            metadata_start + CalendarMetadata::WORD_COUNT
        } else {
            memory_words
        };
        let mut image = vec![0; image_words];
        for (index, kind) in type_table.iter().enumerate() {
            let [tag, payload, span, indices] = (*kind).into();
            let start = index * CalendarTypeDescriptor::WORD_COUNT;
            image[start] = tag;
            image[start + 1] = payload;
            image[start + 2] = span;
            image[start + 3] = indices;
        }
        let labels_start = CalendarTypeDescriptor::WORD_COUNT * type_capacity;
        image[labels_start..labels_start + label_capacity].copy_from_slice(&labels);
        let label_kinds_start = labels_start + label_capacity;
        image[label_kinds_start..label_kinds_start + label_capacity].copy_from_slice(&label_kinds);
        image[program_start..program_start + program_words.len()].copy_from_slice(&program_words);
        let entry_name = self
            .schedule_names
            .iter()
            .find_map(|(name, &index)| (index == self.entry).then_some(name.as_str()));
        let explicit_main = entry_name
            .and_then(|name| self.labels.get(&format!("{name}.Main")))
            .filter(|&&index| {
                self.label_kinds
                    .get(usize::from(index))
                    .is_some_and(|kind| kind.as_ref() == Some(&TypeExpr::Label))
            })
            .and_then(|&index| labels.get(usize::from(index)).copied());
        let first_instruction = entry_name
            .and_then(|name| self.schedule_first_instructions.get(name))
            .and_then(|(day, _)| usize::try_from(*day).ok())
            .and_then(|day| code_day_to_pc.get(day).copied().flatten())
            .map(|pc| pc.saturating_add(program_start as u14))
            .or_else(|| {
                // Search only populated days so an entry with gaps starts at
                // its first real instruction.
                let schedule = source_map.schedules.get(self.entry as usize)?;
                let start = usize::from(schedule.start);
                let end = start
                    .saturating_add(usize::from(schedule.span))
                    .min(code_day_to_pc.len());
                let day = code_day_to_pc
                    .get(start..end)?
                    .iter()
                    .position(Option::is_some)?
                    .saturating_add(start);
                code_day_to_pc
                    .get(day)
                    .copied()
                    .flatten()
                    .map(|pc| pc.saturating_add(program_start as u14))
            })
            .unwrap_or(empty_pc);
        metadata.start_address = explicit_main.unwrap_or(first_instruction);
        image[metadata_start] = metadata.start_address;
        if let Some(verifier) = &self.stack_verifier {
            let mut instructions = Vec::with_capacity(verifier_slots.len() + 1);
            let mut verifier_data_pointer_kind = None;
            for (address, next_address, slot, source) in verifier_slots {
                let effect = verifier_effect(
                    &slot,
                    &self.type_indices,
                    self.syscall_mapping.as_ref(),
                    &path_labels,
                    &self.label_kinds,
                    &self.record_types,
                    verifier_data_pointer_kind.clone(),
                );
                if matches!(
                    slot.bytecode,
                    Bytecode::OnLabel(_) | Bytecode::OnExtended(ExtendedArgKind::Label)
                ) {
                    verifier_data_pointer_kind = slot
                        .label_base()
                        .and_then(|base| {
                            self.label_kinds
                                .get(usize::from(base.index()))
                                .cloned()
                                .flatten()
                        })
                        .or_else(|| {
                            slot.label_base().and_then(|base| {
                                path_labels
                                    .get(usize::from(base.index()))
                                    .and_then(|label| {
                                        verifier_type_at(&self.type_indices, u14::from(label.kind))
                                    })
                            })
                        });
                }
                let target = slot.label_base().and_then(|base| {
                    let label = path_labels.get(usize::from(base.index()))?;
                    if !type_table
                        .get(usize::from(label.kind))
                        .is_some_and(|kind| kind.is_label())
                    {
                        return None;
                    }
                    let pc = code_day_to_pc
                        .get(usize::from(label.day))
                        .and_then(|pc| *pc)?;
                    u14::try_from(program_start.checked_add(usize::from(pc))?).ok()
                });
                let flow = match slot.bytecode {
                    Bytecode::Halt(condition) => StackFlow::Halt {
                        conditional: condition != BranchCondition::Always,
                    },
                    Bytecode::Return(condition) => StackFlow::Return {
                        conditional: condition != BranchCondition::Always,
                    },
                    opcode if opcode.branch_info().is_some() => {
                        let (condition, consult) = opcode.branch_info().expect("checked");
                        match (consult, condition == BranchCondition::Always, target) {
                            (true, true, Some(target)) => StackFlow::Call(target),
                            (true, false, Some(target)) => StackFlow::ConditionalCall(target),
                            (false, true, Some(target)) => StackFlow::Jump(target),
                            (false, false, Some(target)) => StackFlow::Branch(target),
                            _ => StackFlow::Dynamic,
                        }
                    }
                    Bytecode::DispatchSyscall(_) | Bytecode::DispatchWord(_) => {
                        if effect.unknown {
                            StackFlow::Dynamic
                        } else {
                            StackFlow::Next
                        }
                    }
                    Bytecode::DispatchLabel(_) | Bytecode::DispatchExtended(_) => {
                        StackFlow::Dynamic
                    }
                    Bytecode::Handoff(kind) | Bytecode::Consult(kind)
                        if kind.condition() == BranchCondition::CompareExpr =>
                    {
                        StackFlow::Dynamic
                    }
                    _ => StackFlow::Next,
                };
                instructions.push(StackInstruction {
                    address,
                    next_address,
                    effect,
                    flow,
                    source,
                });
            }
            let terminal_address = u14::try_from(program_start + terminal_halt_pc)
                .context("terminal halt address does not fit u14")?;
            instructions.push(StackInstruction {
                address: terminal_address,
                next_address: terminal_address.checked_add(1).unwrap_or(terminal_address),
                effect: StackEffect::none(),
                flow: StackFlow::Halt { conditional: false },
                source: None,
            });
            verifier
                .verify(&StackProgram {
                    entry: metadata.start_address,
                    instructions,
                })
                .map_err(|error| {
                    if let Some(source) = &error.source {
                        anyhow::Error::new(CompileDiagnosticsError {
                            diagnostics: vec![CompileDiagnostic {
                                schedule: entry_name.unwrap_or("Schedule").to_owned(),
                                location: SourceMapInstruction {
                                    raw: source.raw.clone(),
                                    line_no: u32::try_from(source.line).unwrap_or(u32::MAX),
                                    column: u32::try_from(source.column).unwrap_or(u32::MAX),
                                    length: u32::try_from(source.length).unwrap_or(u32::MAX),
                                    source_day: 0,
                                },
                                source_line: source.source_line.clone(),
                                message: error.message.clone(),
                            }],
                        })
                    } else {
                        anyhow::Error::new(error)
                    }
                })?;
        }
        let package = if dynamic {
            Package::new_vec_with_ram(
                type_capacity,
                label_capacity,
                program_end,
                image,
                ram,
                source_map,
            )
        } else {
            Package::new_with_ram(calendar_type, image, ram, source_map)
        };
        if dynamic {
            if let Some(requested) = profile_selection {
                let target = match requested {
                    Some(MemoryType::Vec) => None,
                    Some(profile) => Some(profile),
                    None => best_fitting_profile(
                        type_capacity,
                        label_capacity,
                        program_end,
                        ram_bytes_len.saturating_add(3),
                    ),
                };
                if let Some(target) = target.filter(|profile| {
                    profile_fits(
                        *profile,
                        type_capacity,
                        label_capacity,
                        program_end,
                        ram_bytes_len.saturating_add(3),
                    )
                }) {
                    return reprofile_vec_package(package, target, ram_bytes_len);
                }
            }
        }
        Ok(package)
    }

    fn intern_calendar_types(&mut self) -> anyhow::Result<HashSet<u16>> {
        let mut pending_hosts = Vec::new();
        let mut root_kinds: Vec<_> = self.label_kinds.iter().flatten().cloned().collect();
        root_kinds.extend(self.type_indices.keys().cloned());

        // Keep the existing source-record behavior. Host records are visited
        // only through used labels, syscall signatures, or another used record.
        for record_index in 0..usize::from(self.source_record_count) {
            let record = self.record_types.get(record_index);
            let (active, fields) = record.map_or((false, Vec::new()), |record| {
                (
                    !record.name.is_empty(),
                    record
                        .fields
                        .iter()
                        .map(|field| field.kind.clone())
                        .collect::<Vec<_>>(),
                )
            });
            if active {
                let record_id = u14::try_from(record_index)?;
                self.intern_kind(TypeExpr::Record(record_id))?;
                for kind in fields {
                    self.intern_kind(kind.clone())?;
                    if let Some(id) = record_id_in_type(kind, &self.record_types) {
                        if id >= 128 {
                            pending_hosts.push(id);
                        }
                    }
                }
            }
        }

        for kind in root_kinds {
            self.intern_kind(kind.clone())?;
            if let Some(id) = record_id_in_type(kind, &self.record_types) {
                if id >= 128 {
                    pending_hosts.push(id);
                }
            }
        }

        let mut used_hosts = HashSet::new();
        while let Some(record_id) = pending_hosts.pop() {
            let id = u16::try_from(record_id)?;
            if !used_hosts.insert(id) {
                continue;
            }
            let record = self
                .record_types
                .get(usize::from(record_id))
                .filter(|record| record.host_tag.is_some())
                .with_context(|| format!("unknown host record type {record_id}"))?;
            let fields: Vec<_> = record
                .fields
                .iter()
                .map(|field| field.kind.clone())
                .collect();
            self.intern_kind(TypeExpr::Record(record_id))?;
            for kind in fields {
                self.intern_kind(kind.clone())?;
                if let Some(id) = record_id_in_type(kind, &self.record_types) {
                    if id >= 128 {
                        pending_hosts.push(id);
                    }
                }
            }
        }

        Ok(used_hosts)
    }

    fn push_type(
        &mut self,
        key: TypeExpr,
        descriptor: CalendarTypeDescriptor,
        span: u14,
    ) -> anyhow::Result<u14> {
        if let Some(&index) = self.type_indices.get(&key) {
            return Ok(index);
        }
        let index = self.append_type(descriptor, span)?;
        self.type_indices.insert(key, index);
        Ok(index)
    }

    fn append_type(
        &mut self,
        descriptor: CalendarTypeDescriptor,
        span: u14,
    ) -> anyhow::Result<u14> {
        anyhow::ensure!(
            self.types.len() < self.calendar_type.type_capacity(),
            "calendar supports at most {} types",
            self.calendar_type.type_capacity()
        );
        let index = u14::try_from(self.types.len())?;
        let type_index = nineto5_lang::CalendarTypeIndex::try_from(index)
            .context("calendar type index exceeds seven bits")?;
        let canonical_index = self
            .types
            .iter()
            .position(|candidate| {
                if descriptor.tag() == nineto5_lang::types::CalendarTypeTag::Array {
                    candidate.tag() == descriptor.tag() && candidate.payload == descriptor.payload
                } else {
                    candidate == &descriptor
                }
            })
            .unwrap_or(usize::from(type_index));
        let canonical_type_index = nineto5_lang::CalendarTypeIndex::try_from(canonical_index)
            .context("canonical calendar type index exceeds seven bits")?;
        self.types
            .push(descriptor.with_indices(type_index, canonical_type_index));
        self.type_spans.push(span);
        Ok(index)
    }

    fn intern_array_type(
        &mut self,
        key: TypeExpr,
        element: TypeExpr,
        size: u14,
    ) -> anyhow::Result<u14> {
        if let Some(&index) = self.type_indices.get(&key) {
            return Ok(index);
        }
        let element = self.intern_kind(element)?;
        let element_span = (*self
            .type_spans
            .get(usize::from(element))
            .context("array element type has no span")?)
        .max(1);
        let span = element_span
            .checked_mul(size)
            .context("array type span exceeds u14")?;
        self.push_type(
            key,
            CalendarTypeDescriptor::Array(
                nineto5_lang::CalendarTypeIndex::try_from(element)
                    .context("array element type index exceeds seven bits")?,
                span,
            ),
            span,
        )
    }

    fn intern_pointer_type(&mut self, key: TypeExpr, target: TypeExpr) -> anyhow::Result<u14> {
        if let Some(&index) = self.type_indices.get(&key) {
            return Ok(index);
        }
        let target = self.intern_kind(target)?;
        self.push_type(
            key,
            CalendarTypeDescriptor::Ptr(
                nineto5_lang::CalendarTypeIndex::try_from(target)
                    .context("pointer target type index exceeds seven bits")?,
            ),
            2,
        )
    }

    pub(crate) fn intern_kind(&mut self, kind: TypeExpr) -> anyhow::Result<u14> {
        use TypeExpr as Kind;

        if let Some(&index) = self.type_indices.get(&kind) {
            return Ok(index);
        }

        match kind {
            Kind::HostRecord(tag) => {
                let record_id = self
                    .record_types
                    .iter()
                    .position(|record| record.host_tag == Some(tag))
                    .and_then(|id| u14::try_from(id).ok())
                    .with_context(|| format!("unknown host record tag {tag}"))?;
                let index = self.intern_kind(Kind::Record(record_id))?;
                self.type_indices.insert(kind, index);
                Ok(index)
            }
            Kind::Label
            | Kind::Bool
            | Kind::Char
            | Kind::U7
            | Kind::I7
            | Kind::U14
            | Kind::I14
            | Kind::F14
            | Kind::Type => {
                let descriptor = match kind {
                    Kind::Label => CalendarTypeDescriptor::Label,
                    Kind::Bool => CalendarTypeDescriptor::Bool,
                    Kind::Char => CalendarTypeDescriptor::Char,
                    Kind::U7 => CalendarTypeDescriptor::U7,
                    Kind::I7 => CalendarTypeDescriptor::I7,
                    Kind::U14 => CalendarTypeDescriptor::U14,
                    Kind::I14 => CalendarTypeDescriptor::I14,
                    Kind::F14 => CalendarTypeDescriptor::F14,
                    Kind::Type => CalendarTypeDescriptor::Type,
                    _ => unreachable!(),
                };
                let span = kind.span();
                self.push_type(kind, descriptor, span)
            }
            Kind::Record(id) => {
                let record = self
                    .record_types
                    .get(usize::from(id))
                    .context("unknown record type while interning its calendar type")?;
                let span = record.span;
                if let Some(tag) = record.host_tag {
                    return self.push_type(
                        kind,
                        CalendarTypeDescriptor::HostRecord(tag, span)
                            .context("invalid host record tag")?,
                        span,
                    );
                }
                self.push_type(
                    kind,
                    CalendarTypeDescriptor::Record(nineto5_lang::CalendarRecordType::Generic, span),
                    span,
                )
            }
            // Pointer-to-array types also carry the array length in their
            // TypeExpr variant. Intern them as pointers first so the target
            // is the complete array type, rather than treating the pointer
            // itself as an array value.
            _ if kind.is_pointer() => {
                let target = kind.pointer_target().context("pointer has no target")?;
                self.intern_pointer_type(kind, target)
            }
            _ if kind.array_count().is_some() => {
                let element = kind.array_elem().context("array type has no element")?;
                let count = kind.array_count().unwrap();
                self.intern_array_type(kind, element, count)
            }
            _ => anyhow::bail!("missing primitive type table entry for {kind:?}"),
        }
    }

    /// Insert or replace `schedule` under `key`, assigning a dense index on first insert.
    pub fn insert_schedule(&mut self, key: impl Into<String>, schedule: Schedule) -> u32 {
        let key = key.into();
        if let Some(&index) = self.schedule_names.get(&key) {
            self.schedules[index as usize] = schedule;
            return index;
        }
        let index = self.schedules.len() as u32;
        let origin = i32::from(schedule.start_day());
        self.schedule_names.insert(key, index);
        self.schedules.push(schedule);
        self.schedule_days.push(BTreeMap::new());
        self.schedule_origins.push(origin);
        index
    }

    pub(crate) fn set_schedule_layout(&mut self, schedule: u32, origin: i32) {
        if let Some(value) = self.schedule_origins.get_mut(schedule as usize) {
            *value = origin;
        }
    }

    pub(crate) fn set_data_byte(&mut self, day: i32, value: u7, _source_day: u32) {
        let draft = self.data_days.entry(day).or_default();
        draft.byte = value & 0x7f;
        draft.source_day.get_or_insert(_source_day);
    }

    pub(crate) fn data_byte_at(&self, day: i32) -> u7 {
        self.data_days.get(&day).map_or(0, |draft| draft.byte)
    }

    pub(crate) fn schedule_byte_at(&self, schedule: usize, day: i32) -> u7 {
        let Some(origin) = self.schedule_origins.get(schedule).copied() else {
            return 0;
        };
        self.schedule_days
            .get(schedule)
            .and_then(|days| days.get(&(day - origin)))
            .map_or(0, |draft| draft.byte)
    }

    pub(crate) fn set_schedule_byte_source_day(
        &mut self,
        schedule: u32,
        day: i32,
        value: u7,
        source_day: u32,
    ) {
        if let Some(days) = self.schedule_days.get_mut(schedule as usize) {
            let origin = self.schedule_origins[schedule as usize];
            let draft = days.entry(day - origin).or_default();
            draft.byte = value & 0x7f;
            draft.source_day.get_or_insert(source_day);
        }
    }

    pub(crate) fn set_slot_entry(
        &mut self,
        schedule: u32,
        day: i32,
        hour: usize,
        slot: BytecodeSlot<crate::lower::PendingRecordPathItem>,
        source: Option<SourceMapInstruction>,
        source_line: Option<String>,
        source_day: u32,
    ) {
        let Some(days) = self.schedule_days.get_mut(schedule as usize) else {
            return;
        };
        if hour >= nineto5_lang::BITS_PER_DAY as usize {
            return;
        }
        let instruction = self.instruction_words.intern(&slot);
        let origin = self.schedule_origins[schedule as usize];
        let draft = days.entry(day - origin).or_default();
        draft.source_day.get_or_insert(source_day);
        draft.byte |= 1 << hour;
        draft.slots[hour] = instruction.word_offset.unwrap_or(0);
        draft.sources[hour] = source;
        draft.source_lines[hour] = source_line;
    }

    /// Remember the earliest instruction day while the schedule is laid out.
    pub(crate) fn note_schedule_instruction(&mut self, name: &str, day: i32, source_day: u32) {
        self.schedule_first_instructions
            .entry(name.to_string())
            .and_modify(|current| {
                if day < current.0 {
                    *current = (day, source_day);
                }
            })
            .or_insert((day, source_day));
    }

    /// Dense index for a compile-time schedule name, if registered.
    pub fn schedule_index(&self, key: &str) -> Option<u32> {
        self.schedule_names.get(key).copied()
    }

    /// Whether `key` has already been inserted into this session.
    pub fn has_schedule(&self, key: &str) -> bool {
        self.schedule_names.contains_key(key)
    }

    /// Allocate the lowest free label index, skipping host reservations.
    pub fn allocate_label_index(&mut self) -> Option<u14> {
        while self.next_label_index < self.calendar_type.label_capacity()
            && self
                .reserved_label_indexes
                .contains(&(self.next_label_index as u14))
        {
            self.next_label_index += 1;
        }
        if self.next_label_index >= self.calendar_type.label_capacity() {
            return None;
        }
        let index = self.next_label_index;
        self.next_label_index += 1;
        Some(index as u14)
    }

    pub(crate) fn ensure_label_target_slot(&mut self, index: usize) {
        if self.label_targets.len() <= index {
            self.label_targets.resize(index + 1, None);
        }
        if self.label_kinds.len() <= index {
            self.label_kinds.resize(index + 1, None);
        }
    }
}
