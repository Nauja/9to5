//! Load schedule sources, resolve schedule dependencies, and compile them into
//! the smallest fitting fixed profile or an explicitly requested profile. The
//! host loads that package into a `Machine`.

#[cfg(feature = "parser")]
mod bytecode_slot;
#[cfg(feature = "parser")]
mod c_string;
#[cfg(feature = "parser")]
mod compiler;
#[cfg(feature = "parser")]
mod constants;
#[cfg(feature = "parser")]
mod host_labels;
#[cfg(feature = "parser")]
pub use host_labels::LabelModifier;
#[cfg(feature = "parser")]
pub use nineto5_ast::{HeaderRecordField, HeaderValue};
#[cfg(feature = "parser")]
mod days;
#[cfg(feature = "parser")]
mod loader;
#[cfg(feature = "parser")]
mod lower;
#[cfg(feature = "parser")]
pub use lower::{PendingRecordPathItem, PendingRecordPathStep};
#[cfg(all(test, feature = "parser"))]
mod package_display;
#[cfg(feature = "parser")]
mod type_expr;
mod unpacker;
#[cfg(feature = "parser")]
mod verifier;

#[cfg(feature = "packer")]
pub mod packer;

use std::path::Path;
#[cfg(feature = "parser")]
use std::path::PathBuf;

use anyhow::{Context, Result};
#[cfg(feature = "parser")]
use nineto5_lang::CalendarTypeDescriptor;

#[cfg(feature = "parser")]
use anyhow::ensure;
#[cfg(feature = "parser")]
use days::day_index;
#[cfg(feature = "parser")]
use nineto5_ast::{
    parse_schedule, RecordPathStep as AstRecordPathStep, SourceSchedule, SourceScheduleHeader,
    ValueExpr,
};
#[cfg(feature = "parser")]
use nineto5_core::{cells_for_width, encode_f14, pack_u32_7, u14, u7, weekday_of, U14_MAX};
#[cfg(feature = "parser")]
use nineto5_lang::{day_to_iso, ScheduleHeaderValue};
#[cfg(feature = "parser")]
use std::collections::{BTreeSet, HashMap};

#[cfg(feature = "parser")]
pub use bytecode_slot::BytecodeSlot;
#[cfg(feature = "parser")]
pub use compiler::{CompileDiagnostic, CompileDiagnosticsError, Compiler, CompilerBuilder};
#[cfg(feature = "parser")]
pub use verifier::{
    DefaultStackVerifier, StackEffect, StackFlow, StackInput, StackInputAccess, StackInputType,
    StackInstruction, StackProgram, StackSource, StackValueType, StackVerificationError,
    StackVerifier,
};
/// A host syscall's numeric dispatch ID and optional stack contract.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, Default)]
pub struct SyscallMapping {
    entries: HashMap<String, SyscallDefinition>,
}

/// Shared configuration for compiling schedule sources.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, derive_builder::Builder)]
#[builder(pattern = "owned", default)]
pub struct CompileOptions {
    /// Home directory used to resolve `schedules:` dependencies.
    #[builder(default, setter(strip_option))]
    pub home_dir: Option<PathBuf>,
    /// Include per-instruction source locations in the package.
    #[builder(default = "true")]
    pub include_source_map: bool,
    /// Include the full source text in the package.
    #[builder(default = "true")]
    pub include_source: bool,
    /// Host-defined source syscall names and IDs.
    #[builder(default)]
    pub syscalls: SyscallMapping,
}

#[cfg(feature = "parser")]
impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            home_dir: None,
            include_source_map: true,
            include_source: true,
            syscalls: SyscallMapping::new(),
        }
    }
}

#[cfg(feature = "parser")]
impl CompileOptions {
    /// Start configuring compile options with their defaults.
    pub fn builder() -> CompileOptionsBuilder {
        CompileOptionsBuilder::default()
    }
}

#[cfg(feature = "parser")]
#[derive(Debug, Clone, PartialEq, Eq, derive_builder::Builder)]
#[builder(pattern = "owned")]
pub struct SyscallDefinition {
    #[builder(setter(into))]
    pub name: String,
    #[builder(setter(into))]
    pub id: u14,
    /// Shorthand for consumed inputs and pushed outputs.
    #[builder(default)]
    pub inputs: Vec<HostFieldType>,
    #[builder(default)]
    pub outputs: Vec<HostFieldType>,
    /// Full effect for syscalls with peeked or unconstrained values.
    #[builder(default)]
    pub effect: Option<SyscallStackEffect>,
}

#[cfg(feature = "parser")]
impl SyscallDefinition {
    pub fn builder() -> SyscallDefinitionBuilder {
        SyscallDefinitionBuilder::default()
    }
}

/// A stack type accepted by a host syscall. `OneOf` lists runtime descriptors
/// that the handler accepts.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyscallStackInputType {
    Any,
    Value(CalendarTypeDescriptor),
    OneOrMore(CalendarTypeDescriptor),
    ZeroOrMore(CalendarTypeDescriptor),
    OneOrMoreAny,
    ZeroOrMoreAny,
}

#[cfg(feature = "parser")]
impl From<CalendarTypeDescriptor> for SyscallStackInputType {
    fn from(value: CalendarTypeDescriptor) -> Self {
        Self::Value(value)
    }
}

/// One named syscall input, ordered from the top of the stack downward.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyscallStackInput {
    /// Name shown in syscall signatures, documentation, and LSP help.
    pub name: &'static str,
    /// What this argument means, shown in syscall documentation and LSP help.
    pub description: &'static str,
    pub access: StackInputAccess,
    pub kind: SyscallStackInputType,
}

/// Input specification for a syscall contract. Optional groups must be wholly
/// present or wholly absent, and groups are considered in declaration order.
/// For example, `drawcircle(x, y, [w, h], [col])` can be described with two
/// required inputs followed by two optional groups. This accepts argument
/// counts 2, 4, and 5, while rejecting 3.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyscallStackInputSpec {
    Input(SyscallStackInput),
    OneOf {
        name: &'static str,
        description: &'static str,
        access: StackInputAccess,
        kinds: Vec<HostFieldType>,
    },
    /// Inputs that are either all omitted or all supplied together.
    OptionalGroup(Vec<SyscallStackInput>),
}

#[cfg(feature = "parser")]
impl From<SyscallStackInput> for SyscallStackInputSpec {
    fn from(value: SyscallStackInput) -> Self {
        Self::Input(value)
    }
}

#[cfg(feature = "parser")]
impl From<CalendarTypeDescriptor> for SyscallStackInputSpec {
    fn from(value: CalendarTypeDescriptor) -> Self {
        Self::Input(value.into())
    }
}

#[cfg(feature = "parser")]
impl SyscallStackInputSpec {
    /// Assign a source-level name used in syscall signatures and LSP help.
    pub fn named(self, name: &'static str) -> Self {
        match self {
            Self::OneOf {
                access,
                kinds,
                description,
                ..
            } => Self::OneOf {
                name,
                description,
                access,
                kinds,
            },
            other => other,
        }
    }

    /// Set a parameter name and its user-facing description.
    pub fn documented(self, name: &'static str, description: &'static str) -> Self {
        match self {
            Self::Input(input) => Self::Input(input.documented(name, description)),
            Self::OneOf { access, kinds, .. } => Self::OneOf {
                name,
                description,
                access,
                kinds,
            },
            Self::OptionalGroup(inputs) => Self::OptionalGroup(inputs),
        }
    }
}

#[cfg(feature = "parser")]
impl SyscallStackInput {
    pub fn consume(kind: impl Into<SyscallStackInputType>) -> Self {
        Self {
            name: "value",
            description: "",
            access: StackInputAccess::Consume,
            kind: kind.into(),
        }
    }
    pub fn one_or_more(kind: impl Into<SyscallStackInputType>) -> Self {
        match kind.into() {
            SyscallStackInputType::Value(value) => {
                Self::consume(SyscallStackInputType::OneOrMore(value))
            }
            _ => Self::one_or_more_any(),
        }
    }
    pub fn zero_or_more(kind: impl Into<SyscallStackInputType>) -> Self {
        match kind.into() {
            SyscallStackInputType::Value(value) => {
                Self::consume(SyscallStackInputType::ZeroOrMore(value))
            }
            _ => Self::zero_or_more_any(),
        }
    }
    pub fn one_or_more_any() -> Self {
        Self::consume(SyscallStackInputType::OneOrMoreAny)
    }
    pub fn zero_or_more_any() -> Self {
        Self::consume(SyscallStackInputType::ZeroOrMoreAny)
    }
    pub fn consume_any() -> Self {
        Self {
            name: "value",
            description: "",
            access: StackInputAccess::Consume,
            kind: SyscallStackInputType::Any,
        }
    }
    pub fn peek_any() -> Self {
        Self {
            name: "value",
            description: "",
            access: StackInputAccess::Peek,
            kind: SyscallStackInputType::Any,
        }
    }
    pub fn consume_one_of(kinds: impl Into<Vec<HostFieldType>>) -> SyscallStackInputSpec {
        SyscallStackInputSpec::OneOf {
            name: "value",
            description: "",
            access: StackInputAccess::Consume,
            kinds: kinds.into(),
        }
    }
    pub fn peek_one_of(kinds: impl Into<Vec<HostFieldType>>) -> SyscallStackInputSpec {
        SyscallStackInputSpec::OneOf {
            name: "value",
            description: "",
            access: StackInputAccess::Peek,
            kinds: kinds.into(),
        }
    }

    pub fn named(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }

    /// Set a parameter name and its user-facing description.
    pub fn documented(mut self, name: &'static str, description: &'static str) -> Self {
        self.name = name;
        self.description = description;
        self
    }

    /// Declare parameters that can only be supplied together.
    pub fn optional_group(inputs: impl Into<Vec<SyscallStackInput>>) -> SyscallStackInputSpec {
        SyscallStackInputSpec::OptionalGroup(inputs.into())
    }
}

#[cfg(feature = "parser")]
impl From<CalendarTypeDescriptor> for SyscallStackInput {
    fn from(value: CalendarTypeDescriptor) -> Self {
        Self::consume(value)
    }
}

/// An output type from a host syscall.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyscallStackValueType {
    Any,
    OneOf(Vec<HostFieldType>),
}

#[cfg(feature = "parser")]
impl SyscallStackValueType {
    pub fn known(kind: impl Into<HostFieldType>) -> Self {
        Self::OneOf(vec![kind.into()])
    }
}

/// Host-declared syscall stack contract. Inputs are top-first; outputs are
/// ordered from the bottommost result to the topmost.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, Default, PartialEq, Eq, derive_builder::Builder)]
#[builder(pattern = "owned", default)]
pub struct SyscallStackEffect {
    #[builder(default, setter(each(name = "input", into)))]
    pub inputs: Vec<SyscallStackInputSpec>,
    #[builder(default, setter(each(name = "output")))]
    pub outputs: Vec<SyscallStackValueType>,
    #[builder(default)]
    pub unknown: bool,
}

#[cfg(feature = "parser")]
impl SyscallStackEffect {
    pub fn builder() -> SyscallStackEffectBuilder {
        SyscallStackEffectBuilder::default()
    }
}

/// Field layout type accepted when registering a host record. Recursive
/// variants carry descriptors for their nested value type, so hosts do not
/// need to construct SCK's internal `TypeExpr` values.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostFieldType {
    Value(CalendarTypeDescriptor),
    Array {
        element: Box<HostFieldType>,
        length: u14,
    },
    Pointer(Box<HostFieldType>),
}

#[cfg(feature = "parser")]
impl From<CalendarTypeDescriptor> for HostFieldType {
    fn from(value: CalendarTypeDescriptor) -> Self {
        Self::Value(value)
    }
}

#[cfg(feature = "parser")]
impl SyscallMapping {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a syscall assembled with [`SyscallDefinitionBuilder`].
    pub fn register(&mut self, definition: SyscallDefinition) -> Result<Option<SyscallDefinition>> {
        if let Some(effect) = &definition.effect {
            let mut saw_optional = false;
            for (index, input) in effect.inputs.iter().enumerate() {
                if matches!(
                    input,
                    SyscallStackInputSpec::Input(SyscallStackInput {
                        kind: SyscallStackInputType::OneOrMore(_)
                            | SyscallStackInputType::ZeroOrMore(_)
                            | SyscallStackInputType::OneOrMoreAny
                            | SyscallStackInputType::ZeroOrMoreAny,
                        ..
                    })
                ) {
                    ensure!(
                        index + 1 == effect.inputs.len(),
                        "a repeated syscall input must be the final input"
                    );
                }
                match input {
                    SyscallStackInputSpec::OptionalGroup(inputs) => {
                        ensure!(
                            !inputs.is_empty(),
                            "an optional syscall input group cannot be empty"
                        );
                        ensure!(
                            inputs.iter().all(
                                |input| !input.name.is_empty() && !input.description.is_empty()
                            ),
                            "all syscall inputs must have names and descriptions"
                        );
                        ensure!(
                            inputs.iter().all(|input| matches!(
                                input.kind,
                                SyscallStackInputType::Any | SyscallStackInputType::Value(_)
                            )),
                            "optional syscall group members must be single-value inputs"
                        );
                        saw_optional = true;
                    }
                    SyscallStackInputSpec::Input(input) => {
                        ensure!(
                            !input.name.is_empty() && !input.description.is_empty(),
                            "all syscall inputs must have names and descriptions"
                        );
                        if saw_optional {
                            ensure!(
                                matches!(
                                    input.kind,
                                    SyscallStackInputType::ZeroOrMore(_)
                                        | SyscallStackInputType::OneOrMore(_)
                                        | SyscallStackInputType::ZeroOrMoreAny
                                        | SyscallStackInputType::OneOrMoreAny
                                ),
                                "required syscall inputs cannot follow optional groups"
                            );
                            ensure!(
                                index + 1 == effect.inputs.len(),
                                "a repeated syscall input must be the final input"
                            );
                        }
                    }
                    SyscallStackInputSpec::OneOf {
                        name, description, ..
                    } => {
                        ensure!(
                            !name.is_empty() && !description.is_empty(),
                            "all syscall inputs must have names and descriptions"
                        );
                        ensure!(
                            !saw_optional,
                            "required syscall inputs cannot follow optional groups"
                        );
                    }
                }
            }
        }
        Ok(self.entries.insert(definition.name.clone(), definition))
    }

    /// Add a syscall without a declared typed stack contract.
    pub fn insert(&mut self, name: String, id: u14) -> Option<SyscallDefinition> {
        self.entries.insert(
            name.clone(),
            SyscallDefinition {
                name,
                id,
                inputs: Vec::new(),
                outputs: Vec::new(),
                effect: None,
            },
        )
    }

    /// Add a syscall and declare the value layouts its handler consumes and shelves.
    pub fn insert_typed(
        &mut self,
        name: String,
        id: u14,
        inputs: impl Into<Vec<HostFieldType>>,
        outputs: impl Into<Vec<HostFieldType>>,
    ) -> Option<SyscallDefinition> {
        let definition_name = name.clone();
        self.entries.insert(
            name,
            SyscallDefinition {
                name: definition_name,
                id,
                inputs: inputs.into(),
                outputs: outputs.into(),
                effect: None,
            },
        )
    }

    /// Add a syscall with a complete stack effect, including peeked inputs or
    /// inputs that accept any runtime type.
    pub fn insert_effect(
        &mut self,
        name: String,
        id: u14,
        effect: SyscallStackEffect,
    ) -> Option<SyscallDefinition> {
        let definition_name = name.clone();
        self.entries.insert(
            name,
            SyscallDefinition {
                name: definition_name,
                id,
                inputs: Vec::new(),
                outputs: Vec::new(),
                effect: Some(effect),
            },
        )
    }

    pub(crate) fn definition_for_id(&self, id: u14) -> Option<&SyscallDefinition> {
        let mut matches = self
            .entries
            .values()
            .filter(|definition| definition.id == id);
        let first = matches.next()?;
        matches
            .all(|definition| {
                definition.inputs == first.inputs
                    && definition.outputs == first.outputs
                    && definition.effect == first.effect
            })
            .then_some(first)
    }

    pub fn get(&self, name: &str) -> Option<&SyscallDefinition> {
        self.entries.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &SyscallDefinition)> {
        self.entries.iter()
    }

    pub fn drain(&mut self) -> impl Iterator<Item = (String, SyscallDefinition)> + '_ {
        self.entries.drain()
    }

    pub fn contains_key(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }
}

#[cfg(feature = "parser")]
impl SyscallDefinition {
    pub(crate) fn stack_effect(
        &self,
        records: &[LinkedRecordType],
        argument_count: u7,
    ) -> StackEffect {
        if let Some(effect) = &self.effect {
            return syscall_effect_to_internal(effect, records, argument_count);
        }
        if self.inputs.is_empty() && self.outputs.is_empty() {
            return StackEffect::unknown();
        }
        StackEffect {
            initial_pushes: Vec::new(),
            inputs: self
                .inputs
                .iter()
                .filter_map(|kind| host_field_type_expr(kind, records))
                .map(|kind| StackInput::consume_one_of(vec![kind]))
                .collect(),
            outputs: self
                .outputs
                .iter()
                .filter_map(|kind| host_field_type_expr(kind, records))
                .map(StackValueType::known)
                .collect(),
            unknown: false,
        }
    }

    pub(crate) fn referenced_types(&self, records: &[LinkedRecordType]) -> Vec<TypeExpr> {
        let mut types = self
            .inputs
            .iter()
            .filter_map(|kind| host_field_type_expr(kind, records))
            .collect::<Vec<_>>();
        types.extend(
            self.outputs
                .iter()
                .filter_map(|kind| host_field_type_expr(kind, records)),
        );
        if let Some(effect) = &self.effect {
            for input in &effect.inputs {
                match input {
                    SyscallStackInputSpec::Input(input) => {
                        collect_syscall_input_types(input.kind, &mut types)
                    }
                    SyscallStackInputSpec::OneOf { kinds, .. } => types.extend(
                        kinds
                            .iter()
                            .filter_map(|kind| host_field_type_expr(kind, records)),
                    ),
                    SyscallStackInputSpec::OptionalGroup(inputs) => {
                        types.extend(inputs.iter().filter_map(|input| match input.kind {
                            SyscallStackInputType::Value(kind) => {
                                host_field_type_expr(&HostFieldType::Value(kind), records)
                            }
                            _ => None,
                        }))
                    }
                }
            }
            for output in &effect.outputs {
                if let SyscallStackValueType::OneOf(kinds) = output {
                    types.extend(
                        kinds
                            .iter()
                            .filter_map(|kind| host_field_type_expr(kind, records)),
                    );
                }
            }
        }
        // The generic-record contract marker is only a verifier wildcard; it
        // is not a concrete type-table entry to intern.
        types.retain(|kind| *kind != TypeExpr::HostRecord(11));
        types
    }
}

#[cfg(feature = "parser")]
fn collect_syscall_input_types(kind: SyscallStackInputType, types: &mut Vec<TypeExpr>) {
    match kind {
        SyscallStackInputType::Any => {}
        SyscallStackInputType::Value(descriptor) => {
            types.extend(descriptor_type_expr(descriptor));
        }
        SyscallStackInputType::OneOrMore(descriptor)
        | SyscallStackInputType::ZeroOrMore(descriptor) => {
            types.extend(descriptor_type_expr(descriptor));
        }
        SyscallStackInputType::OneOrMoreAny | SyscallStackInputType::ZeroOrMoreAny => {}
    }
}

#[cfg(feature = "parser")]
fn descriptor_type_expr(descriptor: CalendarTypeDescriptor) -> Option<TypeExpr> {
    use nineto5_lang::CalendarTypeTag as Tag;
    Some(match descriptor.tag() {
        Tag::Label => TypeExpr::Label,
        Tag::Bool => TypeExpr::Bool,
        Tag::Char => TypeExpr::Char,
        Tag::U7 => TypeExpr::U7,
        Tag::I7 => TypeExpr::I7,
        Tag::U14 => TypeExpr::U14,
        Tag::I14 => TypeExpr::I14,
        Tag::F14 => TypeExpr::F14,
        Tag::Type => TypeExpr::Type,
        // Tag 11 identifies the source-defined generic-record family. The
        // verifier treats this marker as matching any such record layout.
        Tag::GenericRecord => TypeExpr::HostRecord(11),
        tag if tag.raw() >= 12 => TypeExpr::HostRecord(tag.raw()),
        _ => return None,
    })
}

#[cfg(feature = "parser")]
fn syscall_effect_to_internal(
    effect: &SyscallStackEffect,
    records: &[LinkedRecordType],
    argument_count: u7,
) -> StackEffect {
    let mut expanded_inputs = Vec::new();
    let first_optional = effect
        .inputs
        .iter()
        .position(|input| matches!(input, SyscallStackInputSpec::OptionalGroup(_)));
    if let Some(first_optional) = first_optional {
        let fixed = &effect.inputs[..first_optional];
        let fixed_len = fixed.len();
        let mut remaining = usize::from(argument_count).saturating_sub(fixed_len);
        expanded_inputs.extend(
            fixed
                .iter()
                .map(|input| internal_stack_input(input, records)),
        );
        let mut group_mismatch = false;
        for input in &effect.inputs[first_optional..] {
            let SyscallStackInputSpec::OptionalGroup(group) = input else {
                // A repeated tail is intentionally not combined with optional groups.
                group_mismatch = true;
                break;
            };
            if remaining == 0 {
                break;
            }
            if remaining < group.len() {
                expanded_inputs.extend(group.iter().map(|input| {
                    internal_stack_input(&SyscallStackInputSpec::Input(*input), records)
                }));
                remaining = 0;
                group_mismatch = true;
                break;
            }
            expanded_inputs.extend(
                group.iter().map(|input| {
                    internal_stack_input(&SyscallStackInputSpec::Input(*input), records)
                }),
            );
            remaining -= group.len();
        }
        if remaining != 0 || group_mismatch {
            // Empty type sets are deliberately unmatchable by any stack value.
            let extra = remaining.max(usize::from(group_mismatch && remaining == 0));
            expanded_inputs.extend((0..extra).map(|_| StackInput {
                access: StackInputAccess::Consume,
                kind: StackInputType::OneOf(Vec::new()),
            }));
        }
    } else {
        let repeated = effect.inputs.last().and_then(|input| match input {
            SyscallStackInputSpec::Input(input) => match input.kind {
                SyscallStackInputType::OneOrMore(kind) => {
                    Some((input.access, SyscallStackInputType::Value(kind), true))
                }
                SyscallStackInputType::ZeroOrMore(kind) => {
                    Some((input.access, SyscallStackInputType::Value(kind), false))
                }
                SyscallStackInputType::OneOrMoreAny => {
                    Some((input.access, SyscallStackInputType::Any, true))
                }
                SyscallStackInputType::ZeroOrMoreAny => {
                    Some((input.access, SyscallStackInputType::Any, false))
                }
                _ => None,
            },
            _ => None,
        });
        let fixed_len = effect.inputs.len() - usize::from(repeated.is_some());
        let remaining = usize::from(argument_count).saturating_sub(fixed_len);
        expanded_inputs.extend(
            effect
                .inputs
                .iter()
                .take(fixed_len)
                .map(|input| internal_stack_input(input, records)),
        );
        if let Some((access, kind, required)) = repeated {
            let repeat_count = if required {
                remaining.max(1)
            } else {
                remaining
            };
            for _ in 0..repeat_count {
                expanded_inputs.push(internal_stack_input(
                    &SyscallStackInputSpec::Input(SyscallStackInput {
                        name: "values",
                        description: "Repeated syscall argument.",
                        access,
                        kind,
                    }),
                    records,
                ));
            }
        } else if remaining != 0 {
            return StackEffect::unknown();
        }
    }
    StackEffect {
        initial_pushes: Vec::new(),
        inputs: expanded_inputs,
        outputs: effect
            .outputs
            .iter()
            .map(|output| match output {
                SyscallStackValueType::Any => StackValueType::Any,
                SyscallStackValueType::OneOf(kinds) => StackValueType::OneOf(
                    kinds
                        .iter()
                        .filter_map(|kind| host_field_type_expr(kind, records))
                        .collect(),
                ),
            })
            .collect(),
        unknown: effect.unknown,
    }
}

#[cfg(feature = "parser")]
fn internal_stack_input(input: &SyscallStackInputSpec, records: &[LinkedRecordType]) -> StackInput {
    let (access, kind) = match input {
        SyscallStackInputSpec::Input(input) => {
            let kind = match input.kind {
                SyscallStackInputType::Any
                | SyscallStackInputType::OneOrMoreAny
                | SyscallStackInputType::ZeroOrMoreAny => StackInputType::Any,
                SyscallStackInputType::Value(descriptor)
                | SyscallStackInputType::OneOrMore(descriptor)
                | SyscallStackInputType::ZeroOrMore(descriptor) => {
                    StackInputType::OneOf(descriptor_type_expr(descriptor).into_iter().collect())
                }
            };
            (input.access, kind)
        }
        SyscallStackInputSpec::OneOf { access, kinds, .. } => (
            *access,
            StackInputType::OneOf(
                kinds
                    .iter()
                    .filter_map(|kind| host_field_type_expr(kind, records))
                    .collect(),
            ),
        ),
        SyscallStackInputSpec::OptionalGroup(_) => {
            unreachable!("optional groups are expanded before input conversion")
        }
    };
    StackInput { access, kind }
}

#[cfg(feature = "parser")]
/// Compile-time record field representation before type-table indexing.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedRecordField {
    pub name: String,
    pub kind: TypeExpr,
    pub offset: u14,
    pub default_value: Option<HeaderValue>,
}

#[cfg(feature = "parser")]
/// Compile-time record layout before conversion to the calendar image.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedRecordType {
    pub name: String,
    pub schedule: String,
    pub fields: Vec<LinkedRecordField>,
    pub span: u14,
    /// Stable host ABI tag for a host-provided record type.
    pub host_tag: Option<nineto5_lang::u14>,
}

/// Compiler-local calendar location; runtime code addresses day and hour
/// indices independently and does not need this source-layout helper.
#[cfg(feature = "parser")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct SlotAddress {
    pub day: u14,
    pub hour: u8,
}

#[cfg(feature = "parser")]
impl SlotAddress {
    pub(crate) fn at_index(day: i32, hour: u8) -> Self {
        Self {
            day: day as u14,
            hour,
        }
    }
}

#[cfg(feature = "parser")]
fn header_value(value: &impl serde::Serialize) -> ScheduleHeaderValue {
    // `SourceScheduleHeader::extra` may be backed by a separate serde_json
    // instance when SCK is embedded by another workspace. Normalize through
    // serde so the conversion below always matches SCK's local Value type.
    let value = serde_json::to_value(value).expect("a serde_json value must serialize");
    header_json_value(&value)
}

#[cfg(feature = "parser")]
fn source_schedule_version(header: &SourceScheduleHeader) -> Option<String> {
    match header.extra.get("version") {
        Some(serde_json::Value::String(version)) => Some(version.clone()),
        _ => None,
    }
}

#[cfg(feature = "parser")]
fn source_schedule_calendar_type(
    header: &SourceScheduleHeader,
) -> Option<nineto5_lang::MemoryType> {
    header
        .extra
        .get("memory")
        .or_else(|| header.extra.get("calendar"))
        .and_then(serde_json::Value::as_str)
        .and_then(nineto5_lang::MemoryType::parse)
}

/// Find the source position for the next authored instruction by matching its
/// exact text while walking the original schedule in source order.
#[cfg(feature = "parser")]
fn source_location_for_instruction(
    source: &str,
    next_line: &mut usize,
    raw: &str,
) -> Option<(usize, usize, usize)> {
    for (line_index, source_line) in source.lines().enumerate().skip(*next_line) {
        let line = source_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let instruction = if let Some((first, rest)) = line.split_once(char::is_whitespace) {
            let is_time = first.split_once(':').is_some_and(|(hour, minute)| {
                hour.parse::<u8>().is_ok() && minute.parse::<u8>().is_ok()
            });
            if is_time {
                rest.trim_start()
            } else {
                line
            }
        } else {
            line
        };
        if instruction == raw {
            *next_line = line_index + 1;
            let byte_column = source_line.find(raw)?;
            let column = source_line[..byte_column].chars().count() + 1;
            return Some((line_index + 1, column, raw.chars().count()));
        }
    }
    None
}

#[cfg(feature = "parser")]
fn source_location_for_value_label(
    source: &str,
    label: &str,
) -> Option<(usize, usize, usize, String)> {
    source
        .lines()
        .enumerate()
        .find_map(|(line_index, source_line)| {
            let line = source_line.split('#').next()?.trim_end();
            let declaration = line
                .split_once('=')
                .map_or(line, |(left, _)| left)
                .trim_end();
            let start = declaration
                .char_indices()
                .rev()
                .find(|(_, ch)| !ch.is_ascii_whitespace())
                .map(|(index, ch)| index + ch.len_utf8())?;
            let label_start = declaration[..start].rfind(label)?;
            if declaration[label_start + label.len()..start]
                .trim()
                .is_empty()
                && declaration[..label_start]
                    .chars()
                    .last()
                    .is_some_and(|character| character.is_ascii_whitespace())
            {
                Some((
                    line_index + 1,
                    source_line[..label_start].chars().count() + 1,
                    label.chars().count(),
                    source_line.to_owned(),
                ))
            } else {
                None
            }
        })
}

#[cfg(feature = "parser")]
fn header_json_value(value: &serde_json::Value) -> ScheduleHeaderValue {
    match value {
        serde_json::Value::Null => ScheduleHeaderValue::Null,
        serde_json::Value::Bool(value) => ScheduleHeaderValue::Bool(*value),
        serde_json::Value::Number(value) => ScheduleHeaderValue::Number(value.to_string()),
        serde_json::Value::String(value) => ScheduleHeaderValue::String(value.clone()),
        serde_json::Value::Array(values) => {
            ScheduleHeaderValue::Array(values.iter().map(header_json_value).collect())
        }
        serde_json::Value::Object(values) => ScheduleHeaderValue::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), header_json_value(value)))
                .collect(),
        ),
    }
}

#[cfg(feature = "parser")]
pub use days::{
    resolve_body_days, resolve_body_days_with_records, resolve_schedule_days,
    resolve_schedule_days_with_records, source_days, source_days_with_records,
};
#[cfg(feature = "parser")]
pub use lower::{
    lower_address, lower_instruction_with, lower_instruction_with_record_fields, lower_unlinked,
};
pub use nineto5_lang::{Calendar32k, Label, MemoryType, Package, SourceMapLabel};
#[cfg(feature = "parser")]
pub use nineto5_lang::{Schedule, ScheduleHeader};
#[cfg(feature = "packer")]
pub use packer::*;
#[cfg(feature = "parser")]
pub use type_expr::TypeExpr;

#[cfg(all(feature = "bf", feature = "parser"))]
pub use loader::BfPacker;
#[cfg(all(feature = "net", feature = "parser"))]
pub use loader::UrlPacker;
#[cfg(feature = "parser")]
pub use loader::{
    from_path as packer_from_path, from_path_with_home as packer_from_path_with_home,
    schedule_name_from_slug, HomeScheduleLoader, LoadedSchedule, MemPacker, Packer, PackerError,
    ScheduleLoader, SourcePacker,
};
#[cfg(feature = "net")]
pub use unpacker::UrlUnpacker;
pub use unpacker::{
    from_path as unpacker_from_path, unpack_path, PathUnpacker, UnpackError, Unpacker,
};

/// Load and compile sources using default options.
#[cfg(feature = "parser")]
pub fn compile_path(input_path: impl AsRef<Path>) -> Result<Package> {
    compile_path_with_options(input_path, &CompileOptions::default())
}

/// Load and compile source schedules using `options`.
///
/// A configured home path resolves `schedules:` dependencies in
/// `{home}/schedules`; without one, `$NINETO5_HOME` is used when available.
/// Precompiled `.9t5c` / PNG calendars use [`load_path`].
#[cfg(feature = "parser")]
pub fn compile_path_with_options(
    input_path: impl AsRef<Path>,
    options: &CompileOptions,
) -> Result<Package> {
    compile_path_with_setup(input_path, options, |_| Ok(()))
}

/// Like [`compile_path_with_options`], with a callback to configure the
/// compiler before source schedules are compiled.
#[cfg(feature = "parser")]
pub fn compile_path_with_setup(
    input_path: impl AsRef<Path>,
    options: &CompileOptions,
    setup: impl FnOnce(&mut Compiler) -> Result<()>,
) -> Result<Package> {
    let input_path = input_path.as_ref();
    let extension = input_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    match extension.as_str() {
        "9t5c" => anyhow::bail!(
            "{}: Package package; use load_path / Package::from_bytes",
            input_path.display()
        ),
        #[cfg(feature = "png")]
        "png" => anyhow::bail!(
            "{}: PNG input must contain a Calendar32k; use load_path",
            input_path.display()
        ),
        _ => {
            let loader = loader::from_path_with_home(input_path, options.home_dir.as_deref())
                .with_context(|| format!("opening {}", input_path.display()))?;
            compile_packer_with_setup(loader, options, setup)
        }
    }
}

/// Load a runnable calendar from `input_path`.
///
/// Same as [`load_path_with_home`] with no explicit home.
pub fn load_path(input_path: impl AsRef<Path>) -> Result<Package> {
    load_path_with_home(input_path, None)
}

/// Load a runnable calendar from `input_path`.
///
/// - `.9t5c` / `.png` → [`unpack_path`] ([`Unpacker`])
/// - otherwise → [`compile_path_with_options`] (`.9t5` / http `.9t5`)
///
/// `home` is only used when compiling sources (not for calendard `.9t5c` / PNG).
pub fn load_path_with_home(input_path: impl AsRef<Path>, home: Option<&Path>) -> Result<Package> {
    let input_path = input_path.as_ref();
    let path_str = input_path
        .to_str()
        .with_context(|| format!("path is not valid UTF-8: {}", input_path.display()))?;
    let extension = input_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    match extension.as_str() {
        "9t5c" => {
            unpack_path(path_str).with_context(|| format!("unpacking {}", input_path.display()))
        }
        #[cfg(feature = "png")]
        "png" => {
            unpack_path(path_str).with_context(|| format!("unpacking {}", input_path.display()))
        }
        #[cfg(feature = "parser")]
        _ => compile_path_with_options(
            input_path,
            &CompileOptions {
                home_dir: home.map(Path::to_path_buf),
                ..CompileOptions::default()
            },
        ),
        #[cfg(not(feature = "parser"))]
        _ => {
            let _ = home;
            anyhow::bail!("source schedules require the nineto5-sck `parser` feature")
        }
    }
}

/// Install a prebuilt entry calendar (hosts that skip source compilation).
///
/// Uses schedule key `"schedule"` when no `name:` is available (tests / scratch).
#[cfg(feature = "parser")]
pub fn load_calendar(calendar: Schedule) -> Package {
    load_calendar_named("schedule", calendar)
}

/// Like [`load_calendar`], but registers the entry calendar under `entry_key`.
#[cfg(feature = "parser")]
pub fn load_calendar_named(entry_key: &str, calendar: Schedule) -> Package {
    let mut compiler = Compiler::new();
    compiler.profile_selection = Some(calendar.header.calendar_type);
    compiler.calendar_type = nineto5_lang::MemoryType::Vec;
    let mut entry_schedule = calendar;
    if entry_schedule.span == 0 {
        let base = compiler.layout_cursor.max(0);
        entry_schedule.start =
            u14::try_from(base).expect("new schedule start is within the 14-bit calendar range");
        entry_schedule.span = u14::try_from((U14_MAX as i32 - base).max(0))
            .expect("schedule span is within the 14-bit calendar range");
        compiler.layout_cursor = base + i32::from(entry_schedule.span);
    }
    let entry = compiler.insert_schedule(entry_key, entry_schedule);
    compiler.entry = entry;
    compiler.into_package()
}

#[cfg(feature = "parser")]
impl Compiler {
    /// Lower one additional instruction using this compiler's current label table.
    ///
    /// Unknown labels allocate a forward index (`calendar` stays `None` until
    /// the matching day header defines them).
    pub fn lower_instruction(
        &mut self,
        owner: &str,
        instruction: nineto5_ast::Instruction,
    ) -> Result<BytecodeSlot<PendingRecordPathItem>> {
        self.lower_instruction_entry(owner, instruction)
    }

    /// Lower an instruction together with any extension arguments it needs.
    pub fn lower_instruction_entry(
        &mut self,
        owner: &str,
        instruction: nineto5_ast::Instruction,
    ) -> Result<BytecodeSlot<PendingRecordPathItem>> {
        let (instruction, call_args) = match instruction {
            nineto5_ast::Instruction::DispatchCall { syscall, args } => (
                nineto5_ast::Instruction::DispatchCall {
                    syscall,
                    args: Vec::new(),
                },
                args,
            ),
            instruction => (instruction, Vec::new()),
        };
        let call_arg_count = call_args.len();
        let mut lowered_call_args = Vec::with_capacity(call_arg_count);
        for argument in call_args.into_iter().rev() {
            let instruction = match argument {
                nineto5_ast::SyscallArgument::Value(value) => {
                    nineto5_ast::Instruction::ShelveValue { value }
                }
                nineto5_ast::SyscallArgument::Address(at) => {
                    nineto5_ast::Instruction::ShelveAddress { at }
                }
                nineto5_ast::SyscallArgument::Unshelve => {
                    continue;
                }
                nineto5_ast::SyscallArgument::On => nineto5_ast::Instruction::ShelveData,
            };
            lowered_call_args.push(self.lower_instruction_entry(owner, instruction)?);
        }
        if let nineto5_ast::Instruction::UnshelveAs {
            operand: nineto5_ast::UnshelveAsOperand::Value(value),
        } = &instruction
        {
            anyhow::ensure!(
                matches!(value, ValueExpr::TypeOf(_)),
                "the value in `unshelve as` must have type `type` (use type(...))"
            );
        }
        if let nineto5_ast::Instruction::UnshelveAs {
            operand: nineto5_ast::UnshelveAsOperand::Address(address),
        } = &instruction
        {
            let kind = self
                .header_address_kind(owner, address)
                .context("resolving the `unshelve as` address")?;
            anyhow::ensure!(
                kind == TypeExpr::Type,
                "the address in `unshelve as` must have type `type`"
            );
        }
        match &instruction {
            nineto5_ast::Instruction::ShelveValue { value } => {
                if let Some(kind) = value_expr_kind(value) {
                    self.intern_kind(kind)?;
                }
            }
            nineto5_ast::Instruction::ShelveData
            | nineto5_ast::Instruction::UnshelveData
            | nineto5_ast::Instruction::UnshelveAs {
                operand: nineto5_ast::UnshelveAsOperand::StackTag,
            } => {
                // These operations use the default data-pointer type if no
                // typed label has aimed the pointer yet.
                self.intern_kind(TypeExpr::U7)?;
            }
            _ => {}
        }
        let syscall_mapping = self.syscall_mapping.clone().unwrap_or_default();
        let compiler = std::cell::RefCell::new(self);
        let mut too_many_labels = None;
        let mut private_reference = None;
        let mut private_offset_reference = None;
        let mut unknown_record_field = None;
        let mut invalid_reference_type = None;
        let mut unknown_syscall = None;
        let mut unknown_id = None;
        let mut unknown_type = None;
        let mut unshelve_type_label = None;
        let mut unknown_span = None;
        let mut unknown_length = None;
        let mut lookup = |lib: Option<&str>, name: &str| {
            let index = compiler
                .borrow_mut()
                .label_index(owner, lib, name, &mut private_reference);
            if index as usize >= compiler.borrow().calendar_type.label_capacity() {
                too_many_labels = Some((name.to_string(), index));
            }
            index
        };
        let mut lookup_offset = |lib: Option<&str>, name: &str| {
            let index =
                compiler
                    .borrow_mut()
                    .label_index(owner, lib, name, &mut private_offset_reference);
            index
        };
        let mut resolve_syscall = |name: &str| {
            if let Some(target) = name.strip_prefix("\0id:type-or-label:") {
                let resolved = compiler.borrow_mut().resolve_id(
                    owner,
                    &nineto5_ast::IdOfTarget::TypeOrLabel(target.to_string()),
                );
                return match resolved {
                    Ok(index) => index,
                    Err(_) => {
                        if unknown_id.is_none() {
                            unknown_id = Some(target.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(target) = name.strip_prefix("\0id:syscall:") {
                return match lower::resolve_syscall_id(&syscall_mapping, target) {
                    Some(index) => index,
                    None => {
                        if unknown_id.is_none() {
                            unknown_id = Some(target.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(kind_name) = name.strip_prefix("\0unshelve_as_type:") {
                let resolved = {
                    let mut compiler = compiler.borrow_mut();
                    if let Some(kind) = record_field_kind(kind_name, &compiler.record_names) {
                        compiler.intern_kind(kind).ok()
                    } else {
                        let label_index = compiler.label_index_for_expression(owner, kind_name);
                        if let Some(index) = label_index.filter(|index| {
                            compiler.label_kinds.get(*index as usize).cloned().flatten()
                                == Some(TypeExpr::Type)
                        }) {
                            unshelve_type_label = Some(index);
                            Some(0)
                        } else {
                            None
                        }
                    }
                };
                return match resolved {
                    Some(index) => index,
                    None => {
                        if unknown_type.is_none() {
                            unknown_type = Some(kind_name.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(kind_name) = name.strip_prefix("\0as_type:") {
                let resolved = {
                    let mut compiler = compiler.borrow_mut();
                    record_path_override_kind(kind_name, &compiler.record_names)
                        .and_then(|kind| compiler.intern_kind(kind).ok())
                };
                return match resolved {
                    Some(index) => index,
                    None => {
                        if unknown_type.is_none() {
                            unknown_type = Some(kind_name.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(argument) = name.strip_prefix("\0span:") {
                let span = compiler.borrow().resolve_span(owner, argument).ok();
                return match span {
                    Some(span) => span,
                    None => {
                        if unknown_span.is_none() {
                            unknown_span = Some(argument.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(argument) = name.strip_prefix("\0length:") {
                let length = compiler.borrow().resolve_length(owner, argument).ok();
                return match length {
                    Some(length) => length,
                    None => {
                        if unknown_length.is_none() {
                            unknown_length = Some(argument.to_string());
                        }
                        0
                    }
                };
            }
            if let Some(kind_name) = name.strip_prefix("\0type:") {
                let resolved = {
                    let mut compiler = compiler.borrow_mut();
                    let kind = record_field_kind(kind_name, &compiler.record_names).or_else(|| {
                        let (schedule, label) = kind_name
                            .split_once('.')
                            .map_or((owner, kind_name), |(schedule, label)| (schedule, label));
                        let qname = format!("{schedule}.{label}");
                        let label_index = compiler.labels.get(&qname).copied().or_else(|| {
                            if kind_name.contains('.') {
                                None
                            } else {
                                compiler.global_labels.get(label).copied()
                            }
                        });
                        label_index
                            .and_then(|index| compiler.label_kinds.get(index as usize))
                            .and_then(|kind| kind.clone())
                    });
                    kind.and_then(|kind| compiler.intern_kind(kind).ok())
                };
                return match resolved {
                    Some(index) => index,
                    None => {
                        if unknown_type.is_none() {
                            unknown_type = Some(kind_name.to_string());
                        }
                        0
                    }
                };
            }
            let id = lower::resolve_syscall_id(&syscall_mapping, name);
            match id {
                Some(id) => {
                    let mut compiler = compiler.borrow_mut();
                    let records = compiler.record_types.clone();
                    let required = syscall_mapping
                        .get(name)
                        .filter(|definition| definition.id == id)
                        .map(|definition| definition.referenced_types(&records))
                        .unwrap_or_default();
                    for kind in required {
                        if let Err(error) = compiler.intern_kind(kind) {
                            if unknown_syscall.is_none() {
                                unknown_syscall = Some(format!("{name} ({error})"));
                            }
                            break;
                        }
                    }
                    id
                }
                None => {
                    if unknown_syscall.is_none() {
                        unknown_syscall = Some(name.to_string());
                    }
                    0
                }
            }
        };
        let mut branch_expression = None;
        let mut branch_record_path = Vec::new();
        let mut extra_args = Vec::new();
        let bytecode =
            lower::lower_instruction_with_record_fields_and_extra_and_syscalls_and_reference_types(
                instruction,
                &mut lookup,
                &mut lookup_offset,
                &mut |lib, base, parent_fields, field| {
                    let compiler_ref = compiler.borrow();
                    let schedule = lib.unwrap_or(owner);
                    let qname = format!("{schedule}.{base}");
                    let cast_root = parent_fields
                        .iter()
                        .rposition(|entry| entry.starts_with("\0as:"));
                    let root = if let Some(index) = cast_root {
                        let kind = record_path_override_kind(
                            &parent_fields[index][4..],
                            &compiler_ref.record_names,
                        );
                        kind.map(|kind| (kind, &parent_fields[index + 1..]))
                    } else {
                        compiler_ref.record_label_types.get(&qname).map(
                            |(type_id, root_pointer)| {
                                (
                                    if *root_pointer {
                                        TypeExpr::pointer(TypeExpr::Record(*type_id))
                                    } else {
                                        TypeExpr::Record(*type_id)
                                    },
                                    parent_fields,
                                )
                            },
                        )
                    };
                    let resolved = root.and_then(|(root_kind, parent_fields)| {
                        let layouts = &compiler_ref.record_types;
                        let mut current_kind = root_kind;
                        let mut current_type = current_kind.record_id()?;
                        for parent_field in parent_fields {
                            if let Some(name) = parent_field.strip_prefix("\0as:") {
                                current_kind =
                                    record_path_override_kind(name, &compiler_ref.record_names)?;
                                current_type = current_kind.record_id()?;
                            } else if parent_field.is_empty() {
                                current_kind = current_kind.pointer_target()?;
                                current_type = current_kind.record_id()?;
                            } else {
                                current_type = match current_kind {
                                    _ if current_kind.is_record() => current_kind.record_id()?,
                                    _ => return None,
                                };
                                let parent = layouts.get(current_type as usize)?;
                                let parent =
                                    parent.fields.iter().find(|f| f.name == *parent_field)?;
                                current_kind = parent.kind.clone();
                                current_type = parent.kind.record_id().unwrap_or(current_type);
                            }
                        }
                        layouts
                            .get(current_type as usize)
                            .and_then(|record| record.fields.iter().position(|f| f.name == field))
                    });
                    if resolved.is_none() {
                        unknown_record_field = Some((qname, field.to_string()));
                    }
                    resolved.unwrap_or(0) as u8
                },
                &mut branch_expression,
                &mut branch_record_path,
                &mut extra_args,
                &mut resolve_syscall,
                &mut |lib, base, steps| {
                    let resolved_kind = {
                        let compiler_ref = compiler.borrow();
                        let schedule = lib.unwrap_or(owner);
                        let qname = format!("{schedule}.{base}");
                        let label_index = compiler_ref.labels.get(&qname).copied().or_else(|| {
                            if lib.is_none() {
                                compiler_ref.global_labels.get(base).copied()
                            } else {
                                None
                            }
                        });
                        label_index
                            .and_then(|index| compiler_ref.label_kinds.get(index as usize))
                            .and_then(|kind| kind.clone())
                            .and_then(|mut kind| {
                                for step in steps {
                                    kind = match step {
                                        AstRecordPathStep::AsType(name) => {
                                            record_path_override_kind(
                                                name,
                                                &compiler_ref.record_names,
                                            )?
                                        }
                                        AstRecordPathStep::Dereference => kind.pointer_target()?,
                                        AstRecordPathStep::Index(_) => kind.array_elem()?,
                                        AstRecordPathStep::Field(name) => {
                                            let record_id = kind.record_id()?;
                                            compiler_ref
                                                .record_types
                                                .get(record_id as usize)?
                                                .fields
                                                .iter()
                                                .find(|field| field.name == *name)?
                                                .kind
                                                .clone()
                                        }
                                    };
                                }
                                Some(kind)
                            })
                    };
                    let Some(pointer_kind) = resolved_kind.map(|kind| kind.pointer_kind()) else {
                        if invalid_reference_type.is_none() {
                            invalid_reference_type = Some(format!("{base} reference path"));
                        }
                        return 0;
                    };
                    match compiler.borrow_mut().intern_kind(pointer_kind) {
                        Ok(index) => index,
                        Err(error) => {
                            if invalid_reference_type.is_none() {
                                invalid_reference_type = Some(error.to_string());
                            }
                            0
                        }
                    }
                },
            );
        if let Some(name) = unknown_type {
            anyhow::bail!("unknown or invalid type in type({name})");
        }
        if let Some(name) = unknown_span {
            anyhow::bail!("unknown or invalid type or label in span({name})");
        }
        if let Some(name) = unknown_length {
            anyhow::bail!("unknown or invalid type or label in length({name})");
        }
        if let Some(name) = unknown_syscall {
            anyhow::bail!("unknown syscall or invalid syscall signature `{name}`");
        }
        if let Some(name) = unknown_id {
            anyhow::bail!("unknown type, label, or syscall in id({name})");
        }
        if let Some((name, field)) = unknown_record_field {
            anyhow::bail!("unknown record field {name}.{field}");
        }
        if let Some(message) = invalid_reference_type {
            anyhow::bail!("cannot determine reference type for {message}");
        }
        if let Some((name, index)) = too_many_labels {
            anyhow::bail!(
                "too many labels: {name} would use index {index}, but the maximum is {}",
                compiler.borrow().calendar_type.label_capacity() - 1
            );
        }
        if let Some((schedule, name)) = private_reference.or(private_offset_reference) {
            anyhow::bail!("schedule {owner:?} cannot reference private label {schedule}.{name}");
        }
        // The lowerer already copied `branch_record_path` onto the returned
        // slot. Appending it here duplicates every field/index step and makes
        // paths such as `Ball.radius` attempt to select a field from `i14`.
        let mut slot = bytecode;
        if let Some(index) = unshelve_type_label {
            slot.bytecode =
                nineto5_lang::Bytecode::UnshelveAsExtended(nineto5_lang::ExtendedArgKind::Label);
            slot.operand = Some(index);
        }
        if !extra_args.is_empty() {
            slot.extra_args = extra_args.into();
        }
        slot.branch_expression = branch_expression;
        if matches!(
            slot.bytecode,
            nineto5_lang::Bytecode::DispatchSyscall(_)
                | nineto5_lang::Bytecode::DispatchWord(_)
                | nineto5_lang::Bytecode::DispatchLabel(_)
                | nineto5_lang::Bytecode::DispatchExtended(_)
        ) {
            let count = u7::try_from(call_arg_count)
                .context("syscall call has more than 127 inline arguments")?;
            slot.syscall_arg_count = count;
            slot.syscall_args = lowered_call_args;
        } else {
            anyhow::ensure!(
                lowered_call_args.is_empty(),
                "inline syscall arguments were attached to a non-dispatch instruction"
            );
        }
        Ok(slot)
    }
}

/// Compile sources into the smallest fitting fixed profile unless the entry
/// schedule explicitly selects a memory profile.
///
/// Stores `loader` on a [`Compiler`] and walks dependencies depth-first,
/// loading each `schedules:` name through [`Compiler::packer`]. Hosts may
/// register global schedule sources on the compiler before entry compilation.
#[cfg(feature = "parser")]
pub fn compile_packer(packer: impl Packer + 'static) -> Result<Package> {
    compile_packer_with_setup(packer, &CompileOptions::default(), |_| Ok(()))
}

/// Compile a source graph after allowing the embedding host to configure the
/// compiler (for example, by registering global schedules).
#[cfg(feature = "parser")]
pub fn compile_packer_with_setup(
    packer: impl Packer + 'static,
    options: &CompileOptions,
    setup: impl FnOnce(&mut Compiler) -> Result<()>,
) -> Result<Package> {
    let mut compiler = Compiler::builder()
        .packer(Box::new(packer))
        .include_source_map(options.include_source_map)
        .include_source(options.include_source)
        .syscall_mapping(Some(options.syscalls.clone()))
        .build()?;
    setup(&mut compiler)?;
    compiler.compile()
}

#[cfg(feature = "parser")]
impl Compiler {
    /// Register a host-defined record type for schedules compiled by this
    /// session. Host tags 12..=16383 are stable ABI identities; tag 11 remains
    /// reserved for source-defined generic records. A bare name registers a
    /// global record type; `ScheduleName.RecordName` registers it for one
    /// schedule. Field types may refer to previously registered host records
    /// using their returned record ID.
    pub fn register_record(
        &mut self,
        name: impl Into<String>,
        tag: nineto5_lang::u14,
        fields: Vec<(String, HostFieldType)>,
    ) -> Result<u16> {
        let name = name.into();
        let (schedule_scope, local_name) = match name.split_once('.') {
            Some((schedule, record)) => {
                validate_schedule_name(schedule)?;
                ensure!(
                    !self.has_schedule(schedule),
                    "register host record {name} before loading its schedule"
                );
                ensure!(
                    nineto5_ast::parser::is_label_name(record),
                    "invalid host record name {name:?}"
                );
                (Some(schedule.to_owned()), record.to_owned())
            }
            None => {
                ensure!(!name.is_empty(), "host record name cannot be empty");
                (None, name.clone())
            }
        };
        let name = local_name;
        ensure!(
            (12..=nineto5_lang::U14_MAX).contains(&tag),
            "host record tags must be in the range 12..=16383"
        );
        let record_key = schedule_scope
            .as_ref()
            .map_or_else(|| name.clone(), |schedule| format!("{schedule}.{name}"));
        ensure!(
            !self.record_names.contains_key(&record_key),
            "duplicate record type {record_key:?}"
        );
        if schedule_scope.is_some() {
            ensure!(
                !self.record_names.contains_key(&name),
                "schedule-local host record {name:?} conflicts with an existing record name"
            );
        }
        ensure!(
            !self
                .record_types
                .iter()
                .any(|record| record.host_tag == Some(tag)),
            "duplicate host record tag {tag}"
        );
        ensure!(
            fields.len() <= 128,
            "host record {name} has more than 128 fields"
        );

        let type_id = 128 + (tag - 12);
        let mut linked_fields = Vec::with_capacity(fields.len());
        let mut offset = 0u16;
        let mut names = BTreeSet::new();
        for (field_name, field_type) in fields {
            let kind =
                host_field_type_expr(&field_type, &self.record_types).with_context(|| {
                    format!("unsupported field type for host record {name}.{field_name}")
                })?;
            ensure!(
                names.insert(field_name.clone()),
                "duplicate field {field_name} in host record {name}"
            );
            let span = label_storage_span(&kind, &self.record_types).with_context(|| {
                format!("invalid type for host record field {name}.{field_name}")
            })?;
            ensure!(
                span > 0,
                "host record field {name}.{field_name} has zero span"
            );
            linked_fields.push(LinkedRecordField {
                name: field_name,
                kind,
                offset,
                default_value: None,
            });
            offset = offset
                .checked_add(span)
                .context("host record span exceeds u14")?;
        }
        ensure!(
            offset > 0,
            "host record {name} must have at least one field"
        );

        self.record_types
            .resize_with(type_id as usize + 1, || LinkedRecordType {
                name: String::new(),
                schedule: String::new(),
                fields: Vec::new(),
                span: 0,
                host_tag: None,
            });
        self.record_types[type_id as usize] = LinkedRecordType {
            name: name.clone(),
            schedule: schedule_scope.clone().unwrap_or_default(),
            fields: linked_fields,
            span: offset,
            host_tag: Some(tag),
        };
        self.record_names.insert(record_key.clone(), type_id);
        self.record_names.insert(name, type_id);
        self.map_registered_host_record(type_id, tag, offset)?;
        Ok(type_id)
    }

    fn reserve_source_record(&mut self, name: &str, schedule: &str) -> Result<u16> {
        ensure!(
            !self
                .record_names
                .get(name)
                .and_then(|id| self.record_types.get(usize::from(*id)))
                .is_some_and(|record| record.host_tag.is_some()),
            "record type {name:?} is reserved by the host"
        );
        let type_id = self.source_record_count;
        ensure!(type_id < 128, "record type table exceeds 128 entries");
        self.source_record_count += 1;
        if self.record_types.len() <= type_id as usize {
            self.record_types
                .resize_with(type_id as usize + 1, || LinkedRecordType {
                    name: String::new(),
                    schedule: String::new(),
                    fields: Vec::new(),
                    span: 0,
                    host_tag: None,
                });
        }
        self.record_types[type_id as usize] = LinkedRecordType {
            name: name.to_owned(),
            schedule: schedule.to_owned(),
            fields: Vec::new(),
            span: 0,
            host_tag: None,
        };
        self.record_names.insert(name.to_owned(), type_id);
        Ok(type_id)
    }

    /// Read the entry schedule header without consuming the source packer.
    pub fn entry_schedule_header(&mut self) -> Result<nineto5_ast::SourceScheduleHeader> {
        let mut header = self
            .packer
            .load_entry_schedule_header()
            .context("reading entry schedule header")?;
        if header.name.is_empty() {
            header.name = self
                .packer
                .entry_schedule_name_hint()
                .unwrap_or_else(|| "Schedule".to_string());
        }
        validate_schedule_name(&header.name)?;
        Ok(header)
    }

    /// Queue a schedule whose bare label names will be exported to schedules
    /// compiled in this session. Queued global sources are compiled before the
    /// packer's entry schedule.
    pub fn add_global_schedule_source(&mut self, source: &str) -> Result<()> {
        let schedule = parse_schedule(source.as_bytes()).context("parsing global schedule")?;
        let key = schedule.header.name.clone();
        validate_schedule_name(&key)?;
        ensure!(!self.has_schedule(&key), "duplicate schedule name {key:?}");
        ensure!(
            self.global_schedules.insert(key.clone()),
            "duplicate global schedule name {key:?}"
        );
        self.global_sources.push((schedule, source.to_owned()));
        Ok(())
    }

    /// Parse, register, and compile one additional schedule against the
    /// compiler's current label/type tables. Schedules are laid out in
    /// relative sparse maps and relocated after all schedule bodies are known.
    /// The newly added schedule becomes the entry; call
    /// [`Self::set_entry_schedule`] to select another one explicitly.
    pub fn add_schedule_source(&mut self, source: &str) -> Result<u32> {
        self.add_schedule_source_with_visibility(source, false)
    }

    fn add_schedule_source_with_visibility(&mut self, source: &str, global: bool) -> Result<u32> {
        let mut schedule = parse_schedule(source.as_bytes()).context("parsing added schedule")?;
        let key = schedule.header.name.clone();
        validate_schedule_name(&key)?;
        ensure!(!self.has_schedule(&key), "duplicate schedule name {key:?}");
        if global {
            self.global_schedules.insert(key.clone());
        }

        // Reserve names first so record fields can refer to later declarations
        // in this same schedule. Layout then resolves each record from leaves up.
        let mut pending = Vec::new();
        for record in &schedule.body.records {
            ensure!(
                !self.record_names.contains_key(&record.name),
                "duplicate record type {:?}",
                record.name
            );
            let type_id = self.reserve_source_record(&record.name, &key)?;
            pending.push((type_id, record.clone()));
        }
        while !pending.is_empty() {
            let pending_before = pending.len();
            let mut deferred = Vec::new();
            for (type_id, record) in pending {
                let mut fields = Vec::new();
                let mut offset = 0u16;
                let mut names = BTreeSet::new();
                let mut wait_for_type = false;
                ensure!(
                    record.fields.len() <= 128,
                    "record {} has more than 128 fields",
                    record.name
                );
                for field in &record.fields {
                    ensure!(
                        names.insert(&field.name),
                        "duplicate field {} in record {}",
                        field.name,
                        record.name
                    );
                    let kind =
                        record_field_kind(&field.kind, &self.record_names).with_context(|| {
                            format!(
                                "unknown field type {:?} for {}.{}",
                                field.kind, record.name, field.name
                            )
                        })?;
                    ensure!(
                        kind.array_count() != Some(0) || kind.is_pointer(),
                        "record field {}.{} needs an explicit size for its array type",
                        record.name,
                        field.name
                    );
                    let span = record_layout_span(&kind, &self.record_types)?;
                    if span == 0 {
                        wait_for_type = true;
                        break;
                    }
                    fields.push(LinkedRecordField {
                        name: field.name.clone(),
                        kind,
                        offset,
                        default_value: field.default_value.clone(),
                    });
                    offset = offset
                        .checked_add(span)
                        .context("record layout is too large")?;
                }
                if wait_for_type {
                    deferred.push((type_id, record));
                    continue;
                }
                ensure!(
                    offset > 0,
                    "record {} must have at least one field",
                    record.name
                );
                self.record_types[type_id as usize] = LinkedRecordType {
                    name: record.name,
                    schedule: key.clone(),
                    fields,
                    span: offset,
                    host_tag: None,
                };
            }
            ensure!(
                deferred.len() < pending_before,
                "record layouts contain a recursive type cycle"
            );
            pending = deferred;
        }

        validate_record_defaults(&self.record_types)?;
        self.attach_host_labels(&mut schedule)?;
        self.fold_constants(std::slice::from_mut(&mut schedule), &[source])?;
        let authored_days = source_days_with_records(&schedule.body, &self.record_types)?;

        let mut shell = Schedule::new();
        shell.header.name =
            (!schedule.header.name.is_empty()).then(|| schedule.header.name.clone());
        shell.header.version = source_schedule_version(&schedule.header);
        shell.header.calendar_type = source_schedule_calendar_type(&schedule.header);
        shell.source_start_day = authored_days.iter().copied().min().unwrap_or(0);
        shell.header.extra = schedule
            .header
            .extra
            .iter()
            .map(|(name, value)| (name.clone(), header_value(value)))
            .collect();
        shell.header.author = schedule.header.author.clone();
        shell.header.blurb = optional_blurb(&schedule.header.blurb);
        shell.source = self.include_source.then(|| source.to_owned());
        let index = self.insert_schedule(&key, shell);
        // Allocate all labels before lowering any instruction in this body.
        for entry in &schedule.body.entries {
            let Some(name) = entry.label.as_deref() else {
                continue;
            };
            ensure!(
                self.is_global_label(&key, name) || !self.global_labels.contains_key(name),
                "cannot define label {key}.{name}: {name} is already globally defined"
            );
            let index = self.alloc_forward(&key, name);
            ensure!(
                index != U14_MAX,
                "too many labels while declaring {key}.{name}"
            );
            let kind = self.source_entry_kind(&key, entry)?;
            self.label_kinds[index as usize] = Some(kind);
            if self.is_global_label(&key, name) {
                ensure!(
                    !self.global_labels.contains_key(name),
                    "duplicate global label {name:?}"
                );
                self.global_labels.insert(name.to_string(), index);
            }
            let type_id = match entry.value.as_ref() {
                Some(HeaderValue::Record { name, .. })
                | Some(HeaderValue::ArrayRecord { name, .. }) => {
                    self.record_names.get(name).copied()
                }
                _ => entry.declared_kind.as_deref().and_then(|kind| {
                    let unpointed = kind.strip_suffix('*').unwrap_or(kind);
                    record_field_kind(unpointed, &self.record_names)?.record_id()
                }),
            };
            if let Some(type_id) = type_id {
                let pointer = entry
                    .declared_kind
                    .as_deref()
                    .is_some_and(|kind| kind.ends_with('*'));
                self.record_label_types
                    .insert(format!("{key}.{name}"), (type_id, pointer));
            }
        }

        let original_schedule_for_values = schedule.clone();
        schedule.body.entries.retain(|entry| !is_value_label(entry));
        resolve_schedule_days_with_records(&mut schedule, &self.record_types)?;
        self.layout_schedule(
            &key,
            &schedule,
            source,
            self.include_source_map,
            self.include_source,
        )?;
        self.pending_values.push((
            key,
            original_schedule_for_values,
            authored_days,
            source.to_owned(),
        ));
        self.entry = index;
        Ok(index)
    }

    /// Allocate deferred values after all instruction labels. All values share
    /// the writable data region, so forward references can be resolved first.
    pub(crate) fn finalize_value_regions(&mut self) -> Result<()> {
        if self.values_finalized {
            return Ok(());
        }
        self.data_start = self.layout_cursor;
        self.data_cursor = self.layout_cursor;
        let pending_values = std::mem::take(&mut self.pending_values);

        // Resolve every value label's address before evaluating initializers,
        // allowing references to labels declared later in the source.
        for (key, schedule, authored_days, _) in &pending_values {
            for (entry_index, entry) in schedule.body.entries.iter().enumerate() {
                if !is_value_label(entry) {
                    continue;
                }
                let name = entry
                    .label
                    .as_deref()
                    .context("value label requires a name")?;
                ensure!(
                    entry.slots.is_empty(),
                    "value label {name} cannot have day content"
                );
                let source_day = authored_days[entry_index];
                let kind = self.source_entry_kind(key, entry)?;
                let day = self.data_cursor;
                let span = i32::from(label_storage_span(&kind, &self.record_types)?);
                let end = day
                    .checked_add(span)
                    .context("data region exceeds the calendar address range")?;
                ensure!(
                    end <= U14_MAX as i32,
                    "data region exceeds the calendar address range (top day is reserved for the stack)"
                );
                self.define_label_at_source_day(key, name, day, kind, source_day)?;
                self.data_cursor = end;
            }
        }
        for (key, schedule, authored_days, source) in &pending_values {
            for (entry_index, entry) in schedule.body.entries.iter().enumerate() {
                if !is_value_label(entry) {
                    continue;
                }
                let name = entry.label.as_deref().expect("validated value label");
                let source_day = authored_days[entry_index];
                let index = self.labels[&format!("{key}.{name}")];
                let day = i32::from(
                    self.label_targets[index as usize]
                        .expect("preassigned value label")
                        .day,
                );
                let kind = self.source_entry_kind(key, entry)?;
                let storage_span = usize::from(label_storage_span(&kind, &self.record_types)?);
                let bytes = match &entry.value {
                    Some(value) => match self.header_entry_value_bytes(key, entry, value) {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            if let Some((line_no, column, length, source_line)) =
                                source_location_for_value_label(source, name)
                            {
                                self.compile_diagnostics.push(crate::CompileDiagnostic {
                                    schedule: key.clone(),
                                    location: nineto5_lang::SourceMapInstruction {
                                        raw: source_line.clone(),
                                        line_no: line_no as u32,
                                        column: column as u32,
                                        length: length as u32,
                                        source_day,
                                    },
                                    source_line,
                                    message: format!("{error:#}"),
                                });
                                continue;
                            }
                            return Err(error).with_context(|| format!("initializer for {name}"));
                        }
                    },
                    None => record_default_bytes(&kind, &self.record_types)?
                        .unwrap_or_else(|| vec![0; storage_span]),
                };
                if bytes.len() > usize::from(label_storage_span(&kind, &self.record_types)?) {
                    if let Some((line_no, column, length, source_line)) =
                        source_location_for_value_label(source, name)
                    {
                        self.compile_diagnostics.push(crate::CompileDiagnostic {
                            schedule: key.clone(),
                            location: nineto5_lang::SourceMapInstruction {
                                raw: source_line.clone(),
                                line_no: line_no as u32,
                                column: column as u32,
                                length: length as u32,
                                source_day,
                            },
                            source_line,
                            message: format!(
                                "initializer for {name} exceeds its declared storage span"
                            ),
                        });
                        continue;
                    }
                    anyhow::bail!("initializer for {name} exceeds its declared storage span");
                }
                for (offset, byte) in bytes.into_iter().enumerate() {
                    self.set_data_byte(day + offset as i32, byte, source_day + offset as u32);
                }
            }
        }
        self.data_end = self.data_cursor;
        self.values_finalized = true;
        self.fail_on_compile_diagnostics()
    }

    /// Select the schedule that hosts should start executing.
    pub fn set_entry_schedule(&mut self, name: &str) -> Result<()> {
        self.entry = self
            .schedule_index(name)
            .with_context(|| format!("unknown entry schedule {name:?}"))?;
        Ok(())
    }

    /// Load the entry schedule from [`Self::packer`], resolve dependencies the
    /// same way, and return the finished calendar.
    pub fn compile(mut self) -> Result<Package> {
        if self.types.is_empty() {
            let builtin_types = std::mem::take(&mut self.builtin_types);
            self.seed_builtin_types(&builtin_types)?;
        }
        if let Some(mapping) = self.syscall_mapping.clone() {
            for (name, definition) in mapping.iter() {
                ensure!(
                    definition.id <= U14_MAX,
                    "syscall `{name}` has ID {}, which does not fit the 14-bit dispatch operand",
                    definition.id
                );
            }
        }
        let mut loaded = self
            .packer
            .load_entry_schedule()
            .context("loading entry schedule")?;
        if loaded.schedule.header.name.is_empty() {
            loaded.schedule.header.name = self
                .packer
                .entry_schedule_name_hint()
                .unwrap_or_else(|| "Schedule".to_string());
        }
        let requested_profile = if let Some(value) = loaded
            .schedule
            .header
            .extra
            .get("memory")
            .or_else(|| loaded.schedule.header.extra.get("calendar"))
        {
            let name = value
                .as_str()
                .context("entry schedule header `memory` must be a string")?;
            Some(
                nineto5_lang::MemoryType::parse(name)
                    .with_context(|| format!("unsupported calendar type {name:?}"))?,
            )
        } else if let Some(Some(profile)) = self.profile_selection {
            Some(profile)
        } else if self.calendar_type != nineto5_lang::MemoryType::default() {
            Some(self.calendar_type)
        } else {
            None
        };
        self.profile_selection = Some(requested_profile);
        // Compile in an unbounded Vec layout first. A concrete profile is
        // selected only after the complete ROM and RAM requirements are known.
        self.calendar_type = nineto5_lang::MemoryType::Vec;
        let entry_key = loaded.schedule.header.name.clone();
        validate_schedule_name(&entry_key)?;
        // Load the complete graph before assigning user label indices or
        // executable days so forward references resolve consistently.
        let mut sources = std::mem::take(&mut self.global_sources);
        let mut visited: BTreeSet<String> = self
            .global_schedules
            .iter()
            .map(|name| name.to_lowercase())
            .collect();
        let mut dependencies = Vec::new();
        for (global, _) in &sources {
            self.collect_dependencies(global, &mut visited, &mut dependencies)?;
        }
        sources.extend(dependencies);
        let mut dependencies = Vec::new();
        self.collect_dependencies(&loaded.schedule, &mut visited, &mut dependencies)?;
        sources.extend(dependencies);
        sources.push((loaded.schedule, loaded.source));
        for (schedule, _) in &mut sources {
            self.attach_host_labels(schedule)?;
        }
        for (schedule, _) in &sources {
            let key = &schedule.header.name;
            ensure!(!self.has_schedule(key), "duplicate schedule name {key:?}");
            self.insert_schedule(key, Schedule::new());
        }
        // Reserve every record type first so fields can refer forward to
        // nested records. Layouts are resolved after the complete name table
        // is available.
        let mut record_declarations = Vec::new();
        for (schedule, _) in &sources {
            for record in &schedule.body.records {
                ensure!(
                    !self.record_names.contains_key(&record.name),
                    "duplicate record type {:?}",
                    record.name
                );
                let type_id = self.reserve_source_record(&record.name, &schedule.header.name)?;
                record_declarations.push((type_id, record.clone()));
            }
        }
        let mut pending = record_declarations;
        while !pending.is_empty() {
            let pending_before = pending.len();
            let mut deferred = Vec::new();
            for (type_id, record) in pending {
                let mut fields = Vec::new();
                let mut offset = 0u16;
                let mut names = BTreeSet::new();
                ensure!(
                    record.fields.len() <= 128,
                    "record {} has more than 128 fields",
                    record.name
                );
                for field in &record.fields {
                    ensure!(
                        names.insert(&field.name),
                        "duplicate field {} in record {}",
                        field.name,
                        record.name
                    );
                    let kind =
                        record_field_kind(&field.kind, &self.record_names).with_context(|| {
                            format!(
                                "unknown field type {:?} for {}.{}",
                                field.kind, record.name, field.name
                            )
                        })?;
                    ensure!(
                        kind.array_count() != Some(0) || kind.is_pointer(),
                        "record field {}.{} needs an explicit size for its array type",
                        record.name,
                        field.name
                    );
                    let span = record_layout_span(&kind, &self.record_types)?;
                    if span == 0 {
                        deferred.push((type_id, record.clone()));
                        break;
                    }
                    fields.push(LinkedRecordField {
                        name: field.name.clone(),
                        kind,
                        offset,
                        default_value: field.default_value.clone(),
                    });
                    offset = offset
                        .checked_add(span)
                        .context("record layout is too large")?;
                }
                if deferred
                    .last()
                    .is_some_and(|(deferred_id, _)| *deferred_id == type_id)
                {
                    continue;
                }
                ensure!(
                    offset > 0,
                    "record {} must have at least one field",
                    record.name
                );
                let schedule_name = self.record_types[type_id as usize].schedule.clone();
                self.record_types[type_id as usize] = LinkedRecordType {
                    name: record.name,
                    schedule: schedule_name,
                    fields,
                    span: offset,
                    host_tag: None,
                };
            }
            ensure!(
                deferred.len() < pending_before,
                "record layouts contain a recursive type cycle"
            );
            pending = deferred;
        }
        validate_record_defaults(&self.record_types)?;
        let mut constant_sources: Vec<_> = sources
            .iter()
            .map(|(schedule, _)| schedule.clone())
            .collect();
        self.fold_constants(
            &mut constant_sources,
            &sources
                .iter()
                .map(|(_, source)| source.as_str())
                .collect::<Vec<_>>(),
        )?;
        for ((schedule, _), folded) in sources.iter_mut().zip(constant_sources) {
            *schedule = folded;
        }
        let authored_days: HashMap<String, Vec<u32>> = sources
            .iter()
            .map(|(schedule, _)| {
                Ok((
                    schedule.header.name.clone(),
                    source_days_with_records(&schedule.body, &self.record_types)?,
                ))
            })
            .collect::<Result<_>>()?;
        for (schedule, _) in &sources {
            if let Some(index) = self.schedule_index(&schedule.header.name) {
                self.schedules[index as usize].source_start_day = authored_days
                    .get(&schedule.header.name)
                    .and_then(|days| days.iter().copied().min())
                    .unwrap_or(0);
            }
        }
        for (schedule, _) in &sources {
            let key = &schedule.header.name;
            let mut declared = BTreeSet::new();
            for entry in &schedule.body.entries {
                if let Some(name) = &entry.label {
                    ensure!(declared.insert(name), "duplicate label {key}.{name}");
                    ensure!(
                        self.is_global_label(key, name) || !self.global_labels.contains_key(name),
                        "cannot define label {key}.{name}: {name} is already globally defined"
                    );
                    let index = self.alloc_forward(key, name);
                    ensure!(
                        index != U14_MAX,
                        "too many labels while declaring {key}.{name}"
                    );
                    let kind = self.source_entry_kind(key, entry)?;
                    self.label_kinds[index as usize] = Some(kind);
                    if self.is_global_label(key, name) {
                        ensure!(
                            !self.global_labels.contains_key(name),
                            "duplicate global label {name:?}"
                        );
                        self.global_labels.insert(name.clone(), index);
                    }
                    if let Some(
                        HeaderValue::ArrayRecord {
                            name: type_name, ..
                        }
                        | HeaderValue::Record {
                            name: type_name, ..
                        },
                    ) = &entry.value
                    {
                        let type_id = *self.record_names.get(type_name).with_context(|| {
                            format!("unknown record type {type_name:?} for {key}.{name}")
                        })?;
                        self.record_label_types
                            .insert(format!("{key}.{name}"), (type_id, false));
                    } else if let Some(declared_kind) = entry.declared_kind.as_deref() {
                        let pointer = declared_kind.ends_with('*');
                        let unpointed_kind =
                            declared_kind.strip_suffix('*').unwrap_or(declared_kind);
                        if let Some(type_id) = record_field_kind(unpointed_kind, &self.record_names)
                            .and_then(|kind| kind.record_id())
                        {
                            self.record_label_types
                                .insert(format!("{key}.{name}"), (type_id, pointer));
                        }
                    }
                }
            }
        }
        for (mut schedule, source) in sources {
            let key = schedule.header.name.clone();
            let original_schedule = schedule.clone();
            schedule.body.entries.retain(|entry| !is_value_label(entry));
            resolve_schedule_days_with_records(&mut schedule, &self.record_types)?;
            let include_source_map = self.include_source_map;
            let include_source = self.include_source;
            self.layout_schedule(&key, &schedule, &source, include_source_map, include_source)?;
            self.pending_values.push((
                key.clone(),
                original_schedule,
                authored_days[&key].clone(),
                source,
            ));
        }
        self.fail_on_compile_diagnostics()?;
        self.finalize_value_regions()?;
        let entry_index = self
            .schedule_index(&entry_key)
            .expect("entry schedule was laid out");
        // Entry is set when the draft is finalized below.
        self.entry = entry_index;
        self.validate_host_labels()?;
        self.validate_host_label_indexes()?;
        self.try_into_package()
    }

    fn collect_dependencies(
        &mut self,
        schedule: &SourceSchedule,
        visited: &mut BTreeSet<String>,
        sources: &mut Vec<(SourceSchedule, String)>,
    ) -> Result<()> {
        for dep in schedule.header.schedules.iter().flatten() {
            if !visited.insert(dep.to_lowercase()) {
                continue;
            }
            let mut loaded = self
                .packer
                .load_schedule(dep)
                .with_context(|| format!("schedule \"{dep}\""))?;
            if loaded.schedule.header.name.is_empty() {
                loaded.schedule.header.name = crate::loader::schedule_name_from_slug(dep);
            }
            validate_schedule_name(&loaded.schedule.header.name)
                .with_context(|| format!("schedule {dep:?}"))?;
            self.collect_dependencies(&loaded.schedule, visited, sources)?;
            sources.push((loaded.schedule, loaded.source));
        }
        Ok(())
    }
}

#[cfg(feature = "parser")]
fn host_field_type_expr(field: &HostFieldType, records: &[LinkedRecordType]) -> Option<TypeExpr> {
    match field {
        HostFieldType::Value(descriptor) => {
            if descriptor.tag().raw() == 11 {
                return Some(TypeExpr::HostRecord(11));
            }
            let kind = if descriptor.tag().raw() >= 12 {
                records
                    .iter()
                    .position(|record| record.host_tag == Some(descriptor.tag().raw()))
                    .and_then(|index| u14::try_from(index).ok())
                    .map(TypeExpr::Record)
            } else {
                descriptor_type_expr(*descriptor)
            }?;
            let layout_span = label_storage_span(&kind, records).ok()?;
            (descriptor.value_span == layout_span).then_some(kind)
        }
        HostFieldType::Array { element, length } => {
            let element = host_field_type_expr(element, records)?;
            Some(TypeExpr::array(element, *length))
        }
        HostFieldType::Pointer(target) => {
            Some(host_field_type_expr(target, records)?.pointer_kind())
        }
    }
}

#[cfg(feature = "parser")]
fn is_value_label(entry: &nineto5_ast::SourceScheduleEntry) -> bool {
    entry.label.is_some() && (entry.value.is_some() || entry.declared_kind.is_some())
}

/// Layout `schedule`'s own body into a new schedule calendar on `compiler`.
#[cfg(feature = "parser")]
impl Compiler {
    fn layout_schedule(
        &mut self,
        key: &str,
        schedule: &SourceSchedule,
        source: &str,
        include_source_map: bool,
        include_source: bool,
    ) -> Result<()> {
        let compiler = self;
        let mut cal = Schedule::new();
        cal.header.name = (!schedule.header.name.is_empty()).then(|| schedule.header.name.clone());
        cal.header.version = source_schedule_version(&schedule.header);
        cal.header.calendar_type = source_schedule_calendar_type(&schedule.header);
        cal.header.extra = schedule
            .header
            .extra
            .iter()
            .map(|(key, value)| (key.clone(), header_value(value)))
            .collect();
        cal.header.author = schedule.header.author.clone();
        cal.header.blurb = optional_blurb(&schedule.header.blurb);
        cal.source_start_day = source_days_with_records(&schedule.body, &compiler.record_types)?
            .into_iter()
            .min()
            .unwrap_or(0);
        cal.source = include_source.then(|| source.to_owned());
        let index = compiler.insert_schedule(key, cal);

        let base = compiler.layout_cursor.max(0);
        compiler.set_schedule_layout(index, base);
        let end = compiler.layout_body(key, schedule, source, base, include_source_map)?;
        ensure!(
            end <= U14_MAX as i32,
            "schedule {key:?} exceeds the calendar address range (top day is reserved for the stack)"
        );
        let span = u14::try_from((end - base).max(0))
            .context("schedule span exceeds the 14-bit calendar range")?;

        {
            let cal = &mut compiler.schedules[index as usize];
            cal.start = u14::try_from(base)
                .context("schedule start exceeds the 14-bit calendar address range")?;
            cal.span = span;
        }
        compiler.layout_cursor = end;
        Ok(())
    }
}

/// Map a day-header value to its linked value kind. Array lengths are element counts.
#[cfg(feature = "parser")]
fn label_kind(value: Option<&HeaderValue>) -> TypeExpr {
    let Some(value) = value else {
        return TypeExpr::Label;
    };
    match value {
        HeaderValue::Bool(_) => TypeExpr::Bool,
        HeaderValue::Char(_) => TypeExpr::Char,
        HeaderValue::U7(_) => TypeExpr::U7,
        HeaderValue::I7(_) => TypeExpr::I7,
        HeaderValue::U14(_) => TypeExpr::U14,
        HeaderValue::I14(_) => TypeExpr::I14,
        HeaderValue::F14(_) => TypeExpr::F14,
        HeaderValue::Expression(value) => value_expr_kind(value).unwrap_or(TypeExpr::Label),
        HeaderValue::String(_) => {
            let len = header_value_bytes(value, true, &[])
                .map(|bytes| bytes.len().max(1).min(U14_MAX as usize) as u14)
                .unwrap_or(1);
            TypeExpr::array(TypeExpr::Char, len)
        }
        HeaderValue::Array { value: elem, len } => {
            let len = (*len).min(U14_MAX as u32) as u14;
            match elem.as_ref() {
                HeaderValue::Bool(_) => TypeExpr::array(TypeExpr::Bool, len),
                HeaderValue::Char(_) => TypeExpr::array(TypeExpr::Char, len),
                HeaderValue::U7(_) => TypeExpr::array(TypeExpr::U7, len),
                HeaderValue::I7(_) => TypeExpr::array(TypeExpr::I7, len),
                HeaderValue::U14(_) => TypeExpr::array(TypeExpr::U14, len),
                HeaderValue::I14(_) => TypeExpr::array(TypeExpr::I14, len),
                // Parser rejects non-integer array elements; fall back to u7.
                _ => TypeExpr::array(TypeExpr::U7, len),
            }
        }
        HeaderValue::ArrayValues(values) => {
            let len = values.len().min(U14_MAX as usize) as u14;
            match values.first() {
                Some(HeaderValue::Bool(_)) => TypeExpr::array(TypeExpr::Bool, len),
                Some(HeaderValue::Char(_)) => TypeExpr::array(TypeExpr::Char, len),
                Some(HeaderValue::U7(_)) => TypeExpr::array(TypeExpr::U7, len),
                Some(HeaderValue::I7(_)) => TypeExpr::array(TypeExpr::I7, len),
                Some(HeaderValue::U14(_)) => TypeExpr::array(TypeExpr::U14, len),
                Some(HeaderValue::I14(_)) => TypeExpr::array(TypeExpr::I14, len),
                _ => TypeExpr::array(TypeExpr::U7, len),
            }
        }
        HeaderValue::ArrayRecord { .. } | HeaderValue::Record { .. } => TypeExpr::Label,
    }
}

#[cfg(feature = "parser")]
fn value_expr_kind(value: &ValueExpr) -> Option<TypeExpr> {
    Some(match value {
        ValueExpr::Bool(_) => TypeExpr::Bool,
        ValueExpr::Char(_) => TypeExpr::Char,
        ValueExpr::Int(_) => TypeExpr::U14,
        ValueExpr::SignedInt(_) => TypeExpr::I14,
        ValueExpr::Float(_) => TypeExpr::F14,
        ValueExpr::IdOf(_) => TypeExpr::U14,
        ValueExpr::TypeOf(_) => TypeExpr::Type,
        ValueExpr::SpanOf(_) => TypeExpr::U14,
        ValueExpr::LengthOf(_) => TypeExpr::U14,
        ValueExpr::AddrValue { .. } => TypeExpr::U7,
        ValueExpr::LabelReference { .. } | ValueExpr::AddressLength { .. } => TypeExpr::U14,
        ValueExpr::Not(_) | ValueExpr::Compare { .. } => TypeExpr::Bool,
        ValueExpr::BitNot(value) => value_expr_kind(value)?,
    })
}

#[cfg(feature = "parser")]
fn record_path_override_kind(name: &str, record_names: &HashMap<String, u16>) -> Option<TypeExpr> {
    record_field_kind(name, record_names).or_else(|| {
        let suffix = name.strip_prefix("u14")?;
        if !suffix.is_empty() && !suffix.starts_with('[') && !suffix.starts_with('*') {
            return None;
        }
        record_field_kind(&format!("u14{suffix}"), record_names)
    })
}

#[cfg(feature = "parser")]
fn record_field_kind(name: &str, record_names: &HashMap<String, u16>) -> Option<TypeExpr> {
    #[derive(Clone, Copy)]
    enum Suffix {
        Pointer,
        Array(u14),
    }

    let suffix_start = name.find(['[', '*']).unwrap_or(name.len());
    let base_name = &name[..suffix_start];
    let mut remaining = &name[suffix_start..];
    let mut suffixes = Vec::new();
    while !remaining.is_empty() {
        if let Some(rest) = remaining.strip_prefix('*') {
            suffixes.push(Suffix::Pointer);
            remaining = rest;
        } else if let Some(rest) = remaining.strip_prefix('[') {
            let end = rest.find(']')?;
            let count = &rest[..end];
            let count = if count.is_empty() {
                0
            } else {
                let count = count.parse::<u14>().ok()?;
                if count == 0 {
                    return None;
                }
                count
            };
            suffixes.push(Suffix::Array(count));
            remaining = &rest[end + 1..];
        } else {
            return None;
        }
    }

    let mut kind = if let Some(type_id) = record_names.get(base_name) {
        TypeExpr::Record(*type_id)
    } else {
        match base_name {
            "bool" => TypeExpr::Bool,
            "char" => TypeExpr::Char,
            "label" => TypeExpr::Label,
            "type" => TypeExpr::Type,
            "u7" => TypeExpr::U7,
            "i7" => TypeExpr::I7,
            "u14" => TypeExpr::U14,
            "i14" => TypeExpr::I14,
            "f14" => TypeExpr::F14,
            _ => return None,
        }
    };

    let mut index = 0;
    while index < suffixes.len() {
        match suffixes[index] {
            Suffix::Pointer => {
                kind = kind.pointer_kind();
                index += 1;
            }
            Suffix::Array(_) => {
                let start = index;
                while matches!(suffixes.get(index), Some(Suffix::Array(_))) {
                    index += 1;
                }
                for suffix in suffixes[start..index].iter().rev() {
                    let Suffix::Array(count) = suffix else {
                        unreachable!()
                    };
                    kind = TypeExpr::array(kind, *count);
                }
            }
        }
    }
    Some(kind)
}

#[cfg(feature = "parser")]
impl Compiler {
    fn linked_label_kind(&self, value: Option<&HeaderValue>) -> TypeExpr {
        let compiler = self;
        match value {
            Some(HeaderValue::Record { name, .. }) => compiler
                .record_names
                .get(name)
                .copied()
                .map(TypeExpr::Record)
                .unwrap_or(TypeExpr::Label),
            Some(HeaderValue::ArrayRecord { name, len }) => compiler
                .record_names
                .get(name)
                .copied()
                .map(|id| TypeExpr::array(TypeExpr::Record(id), (*len).min(U14_MAX as u32) as u14))
                .unwrap_or(TypeExpr::Label),
            Some(HeaderValue::Expression(value)) => {
                value_expr_kind(value).unwrap_or(TypeExpr::Label)
            }
            _ => label_kind(value),
        }
    }

    fn source_entry_kind(
        &mut self,
        owner: &str,
        entry: &nineto5_ast::SourceScheduleEntry,
    ) -> Result<TypeExpr> {
        if let Some(kind) = entry.declared_kind.as_deref() {
            let mut label_kind = record_field_kind(kind, &self.record_names)
                .with_context(|| format!("unknown declared label type {kind:?}"))?;
            if kind.contains("[]") {
                let size = match entry.value.as_ref() {
                    Some(HeaderValue::Expression(ValueExpr::LabelReference { addr })) => {
                        let target_kind = self.header_address_kind(owner, addr)?;
                        target_kind.array_count().with_context(|| {
                            format!(
                                "pointer initializer for unsized array label {:?} must reference an array",
                                entry.label
                            )
                        })?
                    }
                    value => infer_array_size(value, &self.record_types).with_context(|| {
                        format!("inferring the array size for label {:?}", entry.label)
                    })?,
                };
                label_kind = with_array_count(label_kind, size)
                    .context("unsized array declaration is not an array type")?;
            }
            return Ok(label_kind);
        }
        Ok(self.linked_label_kind(entry.value.as_ref()))
    }
}

#[cfg(feature = "parser")]
fn with_array_count(kind: TypeExpr, count: u14) -> Option<TypeExpr> {
    match kind {
        TypeExpr::Pointer(target) => Some(TypeExpr::pointer(with_array_count(*target, count)?)),
        TypeExpr::Array(element, 0) => Some(TypeExpr::array(*element, count)),
        TypeExpr::Array(element, length) => {
            Some(TypeExpr::array(with_array_count(*element, count)?, length))
        }
        _ => None,
    }
}

#[cfg(feature = "parser")]
fn infer_array_size(value: Option<&HeaderValue>, records: &[LinkedRecordType]) -> Result<u14> {
    let count = match value {
        Some(value @ HeaderValue::String(_)) => header_value_bytes(value, true, records)?.len(),
        Some(HeaderValue::Array { len, .. }) | Some(HeaderValue::ArrayRecord { len, .. }) => {
            usize::try_from(*len).context("array length does not fit in memory")?
        }
        Some(HeaderValue::ArrayValues(values)) => values.len(),
        _ => anyhow::bail!("an unsized array requires an array or string initializer"),
    };
    ensure!(
        count <= usize::from(U14_MAX),
        "inferred array size exceeds the u14 limit"
    );
    ensure!(count > 0, "inferred array size must be at least one");
    Ok(count as u14)
}

#[cfg(feature = "parser")]
fn record_layout_span(kind: &TypeExpr, records: &[LinkedRecordType]) -> Result<u14> {
    Ok(match kind {
        TypeExpr::Record(type_id) => {
            records
                .get(*type_id as usize)
                .context("value refers to an unknown record type")?
                .span
        }
        TypeExpr::HostRecord(tag) if *tag != 11 => {
            records
                .iter()
                .find(|record| record.host_tag == Some(*tag))
                .context("value refers to an unknown host record type")?
                .span
        }
        TypeExpr::Array(element, count) => record_layout_span(element, records)?
            .checked_mul(*count)
            .context("array layout span is too large")?,
        _ => kind.span(),
    })
}

#[cfg(feature = "parser")]
fn label_storage_span(kind: &TypeExpr, records: &[LinkedRecordType]) -> Result<u14> {
    record_layout_span(kind, records)
}

#[cfg(feature = "parser")]
fn decode_f14_value(value: nineto5_core::f14) -> Result<f32> {
    let half = value.bits() << 2;
    let sign = u32::from(half & 0x8000) << 16;
    let exponent = (half >> 10) & 0x1f;
    let fraction = u32::from(half & 0x03ff);
    if exponent == 0x1f {
        anyhow::bail!("non-finite f14 cannot be used as a header value");
    }
    if exponent == 0 {
        let subnormal = (fraction as f32) * (1.0 / 16_777_216.0);
        return Ok(if sign == 0 { subnormal } else { -subnormal });
    }
    let bits = sign | (u32::from(exponent + 112) << 23) | (fraction << 13);
    Ok(f32::from_bits(bits))
}

#[cfg(feature = "parser")]
fn validate_schedule_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|first| first.is_ascii_uppercase())
        && chars.all(|character| character.is_ascii_alphanumeric() || character == '_');
    ensure!(
        valid,
        "schedule name {name:?} must match lib-ident: an uppercase letter followed by alphanumeric characters or underscores"
    );
    Ok(())
}

#[cfg(feature = "parser")]
impl Compiler {
    fn header_entry_value_bytes(
        &mut self,
        owner: &str,
        entry: &nineto5_ast::SourceScheduleEntry,
        value: &HeaderValue,
    ) -> Result<Vec<u8>> {
        let value = self.resolve_header_value(owner, value)?;
        if entry.declared_kind.is_some() {
            record_field_value_bytes(
                &value,
                &self.source_entry_kind(owner, entry)?,
                &self.record_types,
            )
        } else {
            header_value_bytes(&value, entry.label.is_some(), &self.record_types)
        }
    }

    fn label_index_for_expression(&self, owner: &str, name: &str) -> Option<u16> {
        let (schedule, label) = name
            .split_once('.')
            .map_or((None, name), |(schedule, label)| (Some(schedule), label));
        if let Some(schedule) = schedule {
            return self.labels.iter().find_map(|(qualified, &index)| {
                let (candidate_schedule, candidate_label) = qualified.split_once('.')?;
                (candidate_schedule.eq_ignore_ascii_case(schedule) && candidate_label == label)
                    .then_some(index)
            });
        }
        self.labels
            .iter()
            .find_map(|(qualified, &index)| {
                let (schedule, candidate) = qualified.split_once('.')?;
                (schedule.eq_ignore_ascii_case(owner) && candidate == label).then_some(index)
            })
            .or_else(|| self.global_labels.get(label).copied())
    }

    fn resolve_type_index(&mut self, owner: &str, name: &str) -> Result<u14> {
        let kind = record_field_kind(name, &self.record_names).or_else(|| {
            let index = self.label_index_for_expression(owner, name)?;
            self.label_kinds.get(index as usize).cloned().flatten()
        });
        let kind = kind.with_context(|| format!("unknown type or label {name:?} in type"))?;
        self.intern_kind(kind)
            .with_context(|| format!("registering type for type({name})"))
    }

    fn resolve_id(&mut self, owner: &str, target: &nineto5_ast::IdOfTarget) -> Result<u14> {
        match target {
            nineto5_ast::IdOfTarget::TypeOrLabel(name) => {
                if let Some(kind) = record_field_kind(name, &self.record_names) {
                    self.intern_kind(kind)
                } else {
                    self.label_index_for_expression(owner, name)
                        .map(u14::from)
                        .with_context(|| format!("unknown type or label {name:?} in id"))
                }
            }
            nineto5_ast::IdOfTarget::Syscall(name) => {
                let mapping = self.syscall_mapping.clone().unwrap_or_default();
                lower::resolve_syscall_id(&mapping, name)
                    .with_context(|| format!("unknown syscall {name:?} in id"))
            }
        }
    }

    fn resolve_span(&self, owner: &str, name: &str) -> Result<u14> {
        let kind = record_field_kind(name, &self.record_names).or_else(|| {
            let index = self.label_index_for_expression(owner, name)?;
            self.label_kinds.get(index as usize).cloned().flatten()
        });
        let kind = kind.with_context(|| format!("unknown type or label {name:?}"))?;
        label_storage_span(&kind, &self.record_types)
            .with_context(|| format!("cannot determine span({name})"))
    }

    fn resolve_length(&self, owner: &str, name: &str) -> Result<u14> {
        let kind = record_field_kind(name, &self.record_names).or_else(|| {
            let index = self.label_index_for_expression(owner, name)?;
            self.label_kinds.get(index as usize).cloned().flatten()
        });
        let kind = kind.with_context(|| format!("unknown type or label {name:?}"))?;
        Ok(if kind.is_pointer() {
            1
        } else {
            kind.array_count().unwrap_or(1)
        })
    }

    fn resolve_header_value(&mut self, owner: &str, value: &HeaderValue) -> Result<HeaderValue> {
        Ok(match value {
            HeaderValue::Expression(expression) => {
                self.resolve_header_expression(owner, expression)?
            }
            HeaderValue::Array { value, len } => HeaderValue::Array {
                value: Box::new(self.resolve_header_value(owner, value)?),
                len: *len,
            },
            HeaderValue::ArrayValues(values) => HeaderValue::ArrayValues(
                values
                    .iter()
                    .map(|value| self.resolve_header_value(owner, value))
                    .collect::<Result<Vec<_>>>()?,
            ),
            HeaderValue::Record { name, fields } => HeaderValue::Record {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|field| {
                        Ok(nineto5_ast::HeaderRecordField {
                            name: field.name.clone(),
                            value: self.resolve_header_value(owner, &field.value)?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            },
            other => other.clone(),
        })
    }

    fn resolve_header_expression(&mut self, owner: &str, value: &ValueExpr) -> Result<HeaderValue> {
        Ok(match value {
            ValueExpr::Bool(value) => HeaderValue::Bool(*value),
            ValueExpr::Char(value) => HeaderValue::Char(*value),
            ValueExpr::Int(value) => HeaderValue::U14(*value),
            ValueExpr::SignedInt(value) => HeaderValue::I14(*value),
            ValueExpr::Float(value) => HeaderValue::F14(decode_f14_value(*value)?),
            ValueExpr::IdOf(target) => HeaderValue::U14(self.resolve_id(owner, target)?),
            ValueExpr::TypeOf(name) => HeaderValue::U14(self.resolve_type_index(owner, name)?),
            ValueExpr::SpanOf(name) => HeaderValue::U14(self.resolve_span(owner, name)?),
            ValueExpr::LengthOf(name) => HeaderValue::U14(self.resolve_length(owner, name)?),
            ValueExpr::LabelReference { addr } => {
                let day = self.header_address_day(owner, addr)?;
                ensure!(
                    (0..=i32::from(U14_MAX)).contains(&day),
                    "header label reference is outside the 14-bit address range"
                );
                HeaderValue::U14(day as u14)
            }
            ValueExpr::AddressLength { addr } => {
                let (_, _, kind) = self.resolve_header_address(owner, addr)?;
                HeaderValue::U14(
                    kind.array_count()
                        .context("header length expression requires an array or string label")?,
                )
            }
            ValueExpr::AddrValue { addr } => {
                let day = self.header_address_day(owner, addr)?;
                HeaderValue::U7(self.header_address_byte(owner, addr, day)?)
            }
            ValueExpr::Not(inner) => {
                let inner = self.resolve_header_expression(owner, inner)?;
                HeaderValue::Bool(!header_value_truthy(&inner)?)
            }
            ValueExpr::BitNot(inner) => {
                let inner = self.resolve_header_expression(owner, inner)?;
                let (kind, bits) = header_value_integer(&inner)?;
                let mask = nineto5_core::mask_for_width(kind.width_bits());
                let bits = !bits & mask;
                match kind {
                    TypeExpr::I7 => {
                        let signed = if bits & 0x40 == 0 {
                            bits as i32
                        } else {
                            bits as i32 - 0x80
                        };
                        HeaderValue::I7(signed as i8)
                    }
                    TypeExpr::I14 => {
                        let signed = if bits & 0x2000 == 0 {
                            bits as i32
                        } else {
                            bits as i32 - 0x4000
                        };
                        HeaderValue::I14(signed as i16)
                    }
                    TypeExpr::U14 => HeaderValue::U14(bits as u14),
                    _ => HeaderValue::U7((bits & 0x7f) as u8),
                }
            }
            ValueExpr::Compare { value, op, rhs } => {
                let left = self.resolve_header_expression(owner, value)?;
                let right = self.resolve_header_expression(owner, rhs)?;
                let left = header_value_integer(&left)?.1;
                let right = header_value_integer(&right)?.1;
                HeaderValue::Bool(match op {
                    nineto5_ast::CompareOp::Is => left == right,
                    nineto5_ast::CompareOp::Has => left & right == right,
                })
            }
        })
    }

    fn header_address_label_index(
        &self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
    ) -> Result<u16> {
        match address {
            nineto5_ast::AddressExpr::Label { base, .. } => {
                let name = base.lib.as_ref().map_or_else(
                    || base.name.clone(),
                    |library| format!("{library}.{}", base.name),
                );
                self.label_index_for_expression(owner, &name)
                    .with_context(|| format!("unknown label {:?} in header value", base.name))
            }
            nineto5_ast::AddressExpr::RecordPath { base, .. } => {
                let name = base.lib.as_ref().map_or_else(
                    || base.name.clone(),
                    |library| format!("{library}.{}", base.name),
                );
                self.label_index_for_expression(owner, &name)
                    .with_context(|| format!("unknown label {:?} in header value", base.name))
            }
        }
    }

    fn header_address_kind(
        &self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
    ) -> Result<TypeExpr> {
        use nineto5_ast::{AddressExpr, RecordPathStep};

        let index = self.header_address_label_index(owner, address)?;
        let mut kind = self
            .label_kinds
            .get(index as usize)
            .cloned()
            .flatten()
            .context("header address refers to a label with an unresolved type")?;
        if let AddressExpr::RecordPath { steps, .. } = address {
            for step in steps {
                kind = match step {
                    RecordPathStep::AsType(name) => {
                        record_path_override_kind(name, &self.record_names)
                            .with_context(|| format!("unknown record path type {name:?}"))?
                    }
                    RecordPathStep::Dereference => kind
                        .pointer_target()
                        .context("dereference in header address requires a pointer")?,
                    RecordPathStep::Index(_) => kind
                        .array_elem()
                        .context("index in header address requires an array")?,
                    RecordPathStep::Field(name) => {
                        let record_id = if kind.is_record() {
                            kind.record_id().context("record path has no type id")?
                        } else {
                            anyhow::bail!(
                                "field {name:?} follows a non-record value in header address"
                            )
                        };
                        self.record_types
                            .get(record_id as usize)
                            .with_context(|| format!("unknown record type {record_id}"))?
                            .fields
                            .iter()
                            .find(|field| field.name == *name)
                            .with_context(|| format!("unknown field {name:?} in header address"))?
                            .kind
                            .clone()
                    }
                };
            }
        }
        Ok(kind)
    }

    fn header_address_day(
        &mut self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
    ) -> Result<i32> {
        Ok(self.resolve_header_address(owner, address)?.1)
    }

    fn resolve_header_address(
        &mut self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
    ) -> Result<(u16, i32, TypeExpr)> {
        use nineto5_ast::{AddressExpr, RecordPathStep};
        let index = self.header_address_label_index(owner, address)?;
        let mut day = self
            .label_targets
            .get(index as usize)
            .and_then(|target| *target)
            .map(|target| i32::from(target.day))
            .with_context(|| {
                format!("header value refers to label index {index} before its address is known")
            })?;
        let mut kind = self
            .label_kinds
            .get(index as usize)
            .cloned()
            .flatten()
            .context("header address refers to a label with an unresolved type")?;
        match address {
            AddressExpr::Label { offset, .. } => {
                if let Some(offset) = offset {
                    let value = self.resolve_header_expression(owner, &offset.value)?;
                    let (_, count) = header_value_integer(&value)?;
                    let count = i32::try_from(count).context("header offset is too large")?;
                    let span = i32::from(label_storage_span(&kind, &self.record_types)?);
                    day = day
                        .checked_add(span.checked_mul(count).context("header offset overflows")?)
                        .context("header address is outside the calendar range")?;
                }
            }
            AddressExpr::RecordPath { steps, .. } => {
                for step in steps {
                    match step {
                        RecordPathStep::AsType(name) => {
                            kind = record_path_override_kind(name, &self.record_names)
                                .with_context(|| format!("unknown record path type {name:?}"))?;
                        }
                        RecordPathStep::Field(name) => {
                            let type_id = if kind.is_record() {
                                kind.record_id().context("record path has no type id")?
                            } else {
                                anyhow::bail!(
                                    "field {name:?} follows a non-record value in header address"
                                )
                            };
                            let record = self
                                .record_types
                                .get(type_id as usize)
                                .with_context(|| format!("unknown record type {type_id}"))?;
                            let field = record
                                .fields
                                .iter()
                                .find(|field| field.name == *name)
                                .with_context(|| {
                                    format!("unknown field {name:?} in record {}", record.name)
                                })?;
                            day = day
                                .checked_add(i32::from(field.offset))
                                .context("record field address overflows")?;
                            kind = field.kind.clone();
                        }
                        RecordPathStep::Index(offset) => {
                            let element = kind
                                .array_elem()
                                .context("index in header address requires an array")?;
                            let value = self.resolve_header_expression(owner, &offset.value)?;
                            let (_, count) = header_value_integer(&value)?;
                            let count =
                                i32::try_from(count).context("header array index is too large")?;
                            let span = i32::from(label_storage_span(&element, &self.record_types)?);
                            day = day
                                .checked_add(
                                    span.checked_mul(count)
                                        .context("header array index overflows")?,
                                )
                                .context("header address is outside the calendar range")?;
                            kind = element;
                        }
                        RecordPathStep::Dereference => {
                            anyhow::bail!(
                                "dereferencing typed pointers is not supported in compile-time header values"
                            )
                        }
                    }
                }
            }
        }
        Ok((index, day, kind))
    }

    fn header_address_byte(
        &self,
        owner: &str,
        address: &nineto5_ast::AddressExpr,
        day: i32,
    ) -> Result<u8> {
        let index = self.header_address_label_index(owner, address)?;
        if day >= self.data_start {
            return Ok(self.data_byte_at(day));
        }
        let schedule = self
            .label_sources
            .get(&(index as u14))
            .map(|source| source.schedule)
            .context("header address has no owning schedule")?;
        Ok(self.schedule_byte_at(usize::try_from(schedule).unwrap_or(usize::MAX), day))
    }
}

#[cfg(feature = "parser")]
fn header_value_integer(value: &HeaderValue) -> Result<(TypeExpr, u32)> {
    Ok(match value {
        HeaderValue::Bool(v) => (TypeExpr::Bool, u32::from(*v)),
        HeaderValue::Char(v) | HeaderValue::U7(v) => (TypeExpr::U7, u32::from(*v)),
        HeaderValue::I7(v) => (TypeExpr::I7, *v as i32 as u32 & 0x7f),
        HeaderValue::U14(v) => (TypeExpr::U14, u32::from(*v)),
        HeaderValue::I14(v) => (TypeExpr::I14, *v as i32 as u32 & 0x3fff),
        _ => anyhow::bail!("compile-time operation requires an integer or boolean value"),
    })
}

#[cfg(feature = "parser")]
fn header_value_truthy(value: &HeaderValue) -> Result<bool> {
    Ok(header_value_integer(value)?.1 != 0)
}

/// Register or complete a label at `key.name` → (`calendar`, `day`).
///
/// If the name was already allocated as a forward reference, fills in the
/// target; otherwise takes the next free index.
#[cfg(feature = "parser")]
impl Compiler {
    #[cfg(test)]
    fn define_label(&mut self, key: &str, name: &str, day: i32, kind: TypeExpr) -> Result<()> {
        self.define_label_with_relocation(key, name, day, kind, day.max(0) as u32, true)
    }

    fn define_label_at_source_day(
        &mut self,
        key: &str,
        name: &str,
        day: i32,
        kind: TypeExpr,
        source_day: u32,
    ) -> Result<()> {
        self.define_label_with_relocation(key, name, day, kind, source_day, true)
    }

    fn define_schedule_label_at_source_day(
        &mut self,
        key: &str,
        name: &str,
        day: i32,
        kind: TypeExpr,
        source_day: u32,
    ) -> Result<()> {
        self.define_label_with_relocation(key, name, day, kind, source_day, false)
    }

    fn define_label_with_relocation(
        &mut self,
        key: &str,
        name: &str,
        day: i32,
        kind: TypeExpr,
        source_day: u32,
        is_data: bool,
    ) -> Result<()> {
        let compiler = self;
        if !compiler.is_global_label(key, name) && compiler.global_labels.contains_key(name) {
            anyhow::bail!("cannot define label {key}.{name}: {name} is globally defined");
        }
        let qname = format!("{key}.{name}");
        let schedule = compiler
            .schedule_index(key)
            .unwrap_or_else(|| panic!("schedule calendar inserted"));
        let day =
            u14::try_from(day).context("label address is outside the 14-bit calendar range")?;
        let target = Label { day, kind: 0 };

        if let Some(&label_index) = compiler.labels.get(&qname) {
            if label_index as usize >= compiler.calendar_type.label_capacity() {
                anyhow::bail!(
                    "too many labels (max {})",
                    compiler.calendar_type.label_capacity()
                );
            }
            let index = label_index as usize;
            compiler.ensure_calendar_slot(index);
            if compiler.label_targets[index].is_some() {
                anyhow::bail!("duplicate label {qname}");
            }
            compiler.label_targets[index] = Some(target);
            compiler.label_kinds[index] = Some(kind);
            compiler.label_sources.insert(
                label_index,
                SourceMapLabel {
                    name: qname,
                    schedule,
                    source_day,
                    global: compiler.is_global_label(key, name),
                    is_data,
                },
            );
            return Ok(());
        }

        let next = compiler.label_index_for_name(&qname).ok_or_else(|| {
            anyhow::anyhow!(
                "too many labels (max {})",
                compiler.calendar_type.label_capacity()
            )
        })? as usize;
        compiler.ensure_calendar_slot(next);
        compiler.label_targets[next] = Some(target);
        compiler.label_kinds[next] = Some(kind);
        let label_index = next as u14;
        compiler.label_sources.insert(
            label_index,
            SourceMapLabel {
                name: qname.clone(),
                schedule,
                source_day,
                global: compiler.is_global_label(key, name),
                is_data,
            },
        );
        compiler.labels.insert(qname, label_index);
        Ok(())
    }

    /// Allocate a forward label index with no calendar/day yet.
    fn alloc_forward(&mut self, key: &str, name: &str) -> u14 {
        let compiler = self;
        let qname = format!("{key}.{name}");
        if let Some(label) = compiler.labels.get(&qname) {
            return *label;
        }
        let Some(next) = compiler.label_index_for_name(&qname) else {
            return U14_MAX;
        };
        // `calendar[next]` stays None until `define_label`.
        compiler.ensure_calendar_slot(next as usize);
        compiler.labels.insert(qname, next);
        next
    }

    fn ensure_calendar_slot(&mut self, index: usize) {
        let compiler = self;
        compiler.ensure_label_target_slot(index);
    }
}

/// Place `schedule`'s own entries onto schedule `key`.
///
/// Indices have already been reserved from declarations. Complete ordinary
/// label targets at executable days; value-label declarations are allocated
/// after the instruction region.
#[cfg(feature = "parser")]
impl Compiler {
    fn layout_body(
        &mut self,
        key: &str,
        schedule: &SourceSchedule,
        source: &str,
        base: i32,
        include_source_map: bool,
    ) -> Result<i32> {
        let compiler = self;
        let anchor = schedule
            .body
            .entries
            .iter()
            .filter(|entry| !entry.is_data() && !is_value_label(entry))
            .find_map(day_index)
            .unwrap_or(0);
        // Dated labeled values and unlabeled byte-valued headers retain their
        // calendar footprint. Apply initializers after lowering calendar events.
        let mut value_fills: Vec<(i32, Vec<u8>, u32)> = Vec::new();
        let mut end = base;
        let mut source_line_cursor = 0usize;

        for entry in schedule
            .body
            .entries
            .iter()
            .filter(|entry| !entry.is_data() && !is_value_label(entry))
        {
            let entry_day = day_index(entry).expect("resolve_schedule_days left Absolute days");
            let source_day = u32::try_from(entry_day).context("negative source calendar day")?;
            let day = base + workday_distance(anchor, entry_day);
            end = end.max(day + 1);

            ensure!(
                entry.value.is_none() || entry.slots.is_empty(),
                "{}: a day header with a value cannot have day content",
                day_to_iso(source_day)
            );

            if let Some(name) = &entry.label {
                let kind = compiler.source_entry_kind(key, entry)?;
                let label_span = match entry.value.as_ref() {
                    Some(value) => compiler
                        .header_entry_value_bytes(key, entry, value)?
                        .len()
                        .max(1) as i32,
                    None => i32::from(label_storage_span(&kind, &compiler.record_types)?),
                };
                compiler.define_schedule_label_at_source_day(key, name, day, kind, source_day)?;
                end = end.max(day + label_span);
            }

            // Explicitly dated values retain ordinary calendar storage and span.
            if entry.label.is_some() {
                if let Some(value) = &entry.value {
                    let bytes = compiler.header_entry_value_bytes(key, entry, value)?;
                    end = end.max(day + bytes.len() as i32);
                    value_fills.push((day, bytes, source_day));
                    continue;
                } else {
                    let kind = compiler.source_entry_kind(key, entry)?;
                    if let Some(bytes) = record_default_bytes(&kind, &compiler.record_types)? {
                        end = end.max(day + bytes.len() as i32);
                        value_fills.push((day, bytes, source_day));
                    }
                }
            }

            if !entry.slots.is_empty() {
                let positions =
                    nineto5_ast::assign_slot_positions(&entry.slots).map_err(|error| {
                        anyhow::anyhow!(
                            "assigning event times on {}: {error}",
                            day_to_iso(source_day)
                        )
                    })?;
                if is_weekend(entry_day) {
                    anyhow::bail!("{}: no work is allowed on weekends", day_to_iso(source_day));
                }
                for (slot, (day_offset, hour)) in entry.slots.iter().zip(positions) {
                    // Source dates skip weekends, but compiled memory is a
                    // contiguous sequence of addressable days.
                    let event_day = day + day_offset as i32;
                    let source_event_day = advance_workdays(entry_day, day_offset);
                    let source_event_day =
                        u32::try_from(source_event_day).context("negative source event day")?;
                    end = end.max(event_day + 1);
                    let source_location =
                        source_location_for_instruction(source, &mut source_line_cursor, &slot.raw);
                    let bytecode =
                        match compiler.lower_instruction_entry(key, slot.instruction.clone()) {
                            Ok(bytecode) => bytecode,
                            Err(error) => {
                                let (line, column, length) = source_location.unwrap_or((
                                    slot.line_no,
                                    0,
                                    slot.raw.chars().count(),
                                ));
                                compiler.compile_diagnostics.push(crate::CompileDiagnostic {
                                    schedule: key.to_owned(),
                                    location: nineto5_lang::SourceMapInstruction {
                                        raw: slot.raw.clone(),
                                        line_no: u32::try_from(line).unwrap_or(u32::MAX),
                                        column: u32::try_from(column).unwrap_or(u32::MAX),
                                        length: u32::try_from(length).unwrap_or(u32::MAX),
                                        source_day: source_event_day,
                                    },
                                    source_line: source
                                        .lines()
                                        .nth(line.saturating_sub(1) as usize)
                                        .unwrap_or("")
                                        .to_owned(),
                                    message: format!("{error:#}"),
                                });
                                continue;
                            }
                        };
                    let (source_line, source_column, source_length) =
                        source_location.unwrap_or((slot.line_no, 0, 0));
                    let source_line_text = source
                        .lines()
                        .nth(source_line.saturating_sub(1) as usize)
                        .map(str::to_owned);
                    let source = include_source_map.then(|| nineto5_lang::SourceMapInstruction {
                        raw: slot.raw.clone(),
                        line_no: u32::try_from(source_line).unwrap_or(u32::MAX),
                        column: u32::try_from(source_column).unwrap_or(u32::MAX),
                        length: u32::try_from(source_length).unwrap_or(u32::MAX),
                        source_day: source_event_day,
                    });
                    compiler.note_schedule_instruction(key, event_day, source_event_day);
                    compiler.set_slot_entry(
                        compiler.schedule_index(key).expect("schedule exists"),
                        event_day,
                        usize::from(hour),
                        bytecode,
                        source,
                        source_line_text,
                        source_event_day,
                    );
                }
            } else if let Some(value) = &entry.value {
                let bytes = compiler
                    .header_entry_value_bytes(key, entry, value)
                    .with_context(|| format!("{}'s declared value", day_to_iso(source_day)))?;
                end = end.max(day + bytes.len() as i32);
                value_fills.push((day, bytes, source_day));
            }
        }

        for (day, bytes, source_day) in value_fills {
            for (i, byte) in bytes.into_iter().enumerate() {
                compiler.set_schedule_byte_source_day(
                    compiler.schedule_index(key).expect("schedule exists"),
                    day + i as i32,
                    byte,
                    source_day + i as u32,
                );
            }
        }

        Ok(end)
    }
}

/// Saturday and Sunday (weekday indices 5 and 6) are not working days.
#[cfg(feature = "parser")]
fn is_weekend(day: i32) -> bool {
    matches!(weekday_of(day as u32), 5 | 6)
}

/// Number of sequential workday positions between two authored calendar days.
/// Saturday and Sunday share the boundary position between Friday and Monday.
#[cfg(feature = "parser")]
fn workday_distance(from: i32, to: i32) -> i32 {
    fn ordinal(day: i32) -> i32 {
        // `weekday_of` accounts for the epoch starting on Thursday. A raw
        // `day % 7` is therefore not a weekday index and can collapse
        // adjacent schedule headers onto the same compiled day.
        let weekday = i32::from(weekday_of(day as u32));
        let monday = day - weekday;
        let week = (monday + 3).div_euclid(7);
        week * 5 + weekday.min(4)
    }

    ordinal(to) - ordinal(from)
}

/// Advance by `offset` working days, skipping Saturday and Sunday.
#[cfg(feature = "parser")]
fn advance_workdays(mut day: i32, offset: u32) -> i32 {
    for _ in 0..offset {
        day += 1;
        while is_weekend(day) {
            day += 1;
        }
    }
    day
}

#[cfg(feature = "parser")]
fn optional_blurb(blurb: &str) -> Option<String> {
    if blurb.is_empty() {
        None
    } else {
        Some(blurb.to_string())
    }
}

/// The bytes a day header's `= header-value` encodes to, spread across
/// `day, day + 1, ...` by the caller.
#[cfg(feature = "parser")]
fn header_value_bytes(
    value: &HeaderValue,
    has_label: bool,
    records: &[LinkedRecordType],
) -> Result<Vec<u8>> {
    let pack = |value: u32, width: u8| {
        let digits = pack_u32_7(value);
        digits[..usize::from(cells_for_width(width))].to_vec()
    };
    match value {
        HeaderValue::Bool(b) => Ok(vec![*b as u8]),
        HeaderValue::Char(c) | HeaderValue::U7(c) => Ok(vec![*c & 0x7f]),
        HeaderValue::I7(v) => Ok(pack(*v as i32 as u32, 7)),
        HeaderValue::U14(v) => Ok(pack(u32::from(*v), 14)),
        HeaderValue::I14(v) => Ok(pack(*v as i32 as u32, 14)),
        HeaderValue::F14(v) => Ok(pack(u32::from(encode_f14(*v)), 14)),
        HeaderValue::Expression(_) => {
            anyhow::bail!("header value expression was not resolved by the SCK")
        }
        HeaderValue::Array { value, len } => {
            let item = header_value_bytes(value, false, records)?;
            let count = usize::try_from(*len).context("array length does not fit in memory")?;
            let mut bytes = Vec::with_capacity(item.len().saturating_mul(count));
            for _ in 0..count {
                bytes.extend_from_slice(&item);
            }
            Ok(bytes)
        }
        HeaderValue::ArrayValues(values) => {
            let mut bytes = Vec::new();
            for value in values {
                bytes.extend_from_slice(&header_value_bytes(value, false, records)?);
            }
            Ok(bytes)
        }
        HeaderValue::Record { name, fields } => record_initializer_bytes(name, fields, records),
        HeaderValue::String(s) => {
            if has_label {
                // Quoted character-array initializers are NUL-terminated after
                // unescaping at layout time.
                let mut bytes = c_string::unescape_print_string(s).into_bytes();
                ensure!(
                    bytes.iter().all(|byte| *byte <= 0x7f),
                    "character arrays must contain only 7-bit ASCII"
                );
                bytes.push(0);
                Ok(bytes)
            } else {
                let bytes = s.clone().into_bytes();
                ensure!(
                    bytes.iter().all(|byte| *byte <= 0x7f),
                    "character values must contain only 7-bit ASCII"
                );
                Ok(bytes)
            }
        }
        HeaderValue::ArrayRecord { name, len } => {
            let record = records
                .iter()
                .find(|record| record.name == *name)
                .with_context(|| format!("unknown record type {name:?}"))?;
            ensure!(*len > 0, "record arrays must contain at least one element");
            let item = record_initializer_bytes(name, &[], records)?;
            ensure!(
                item.len() == usize::from(record.span),
                "record initializer span does not match its layout"
            );
            let size = usize::from(record.span)
                .checked_mul(usize::try_from(*len).context("record array is too large")?)
                .context("record array is too large")?;
            ensure!(
                size <= U14_MAX as usize,
                "record array exceeds the calendar address range"
            );
            let mut bytes = Vec::with_capacity(size);
            for _ in 0..*len {
                bytes.extend_from_slice(&item);
            }
            Ok(bytes)
        }
    }
}

#[cfg(feature = "parser")]
fn record_initializer_bytes(
    name: &str,
    arguments: &[nineto5_ast::HeaderRecordField],
    records: &[LinkedRecordType],
) -> Result<Vec<u8>> {
    let record = records
        .iter()
        .find(|record| record.name == name)
        .with_context(|| format!("unknown record type {name:?}"))?;
    // Apply each field's declared default first. Explicit record initializer
    // arguments below override these values; fields without defaults stay zero.
    let mut bytes = vec![0; usize::from(record.span)];
    let mut initialized = vec![false; record.fields.len()];
    let mut next_positional = 0;

    for field in &record.fields {
        let Some(value) = &field.default_value else {
            continue;
        };
        let field_bytes = record_field_value_bytes(value, &field.kind, records)
            .with_context(|| format!("default for {}.{}", record.name, field.name))?;
        let offset = usize::from(field.offset);
        let end = offset
            .checked_add(field_bytes.len())
            .context("record field offset overflow")?;
        ensure!(
            end <= bytes.len(),
            "record field {}.{} exceeds its declared layout",
            record.name,
            field.name
        );
        bytes[offset..end].copy_from_slice(&field_bytes);
    }

    for argument in arguments {
        let index = if let Some(name) = &argument.name {
            record
                .fields
                .iter()
                .position(|field| field.name == *name)
                .with_context(|| format!("record {} has no field {name:?}", record.name))?
        } else {
            while next_positional < initialized.len() && initialized[next_positional] {
                next_positional += 1;
            }
            ensure!(
                next_positional < initialized.len(),
                "too many positional values for record {}",
                record.name
            );
            let index = next_positional;
            next_positional += 1;
            index
        };
        let field = &record.fields[index];
        ensure!(
            !initialized[index],
            "record {} field {} is initialized more than once",
            record.name,
            field.name
        );
        let field_bytes = record_field_value_bytes(&argument.value, &field.kind, records)
            .with_context(|| format!("initializing {}.{}", record.name, field.name))?;
        let offset = usize::from(field.offset);
        let end = offset
            .checked_add(field_bytes.len())
            .context("record field offset overflow")?;
        ensure!(
            end <= bytes.len(),
            "record field {}.{} exceeds its declared layout",
            record.name,
            field.name
        );
        bytes[offset..end].copy_from_slice(&field_bytes);
        initialized[index] = true;
    }

    Ok(bytes)
}

#[cfg(feature = "parser")]
fn validate_record_defaults(records: &[LinkedRecordType]) -> Result<()> {
    for record in records.iter().filter(|record| {
        !record.name.is_empty()
            && record
                .fields
                .iter()
                .any(|field| field.default_value.is_some())
    }) {
        record_initializer_bytes(&record.name, &[], records)
            .with_context(|| format!("invalid field defaults in record {}", record.name))?;
    }
    Ok(())
}

#[cfg(feature = "parser")]
fn record_default_bytes(kind: &TypeExpr, records: &[LinkedRecordType]) -> Result<Option<Vec<u8>>> {
    match kind {
        TypeExpr::Record(type_id) => {
            let record = records
                .get(usize::from(*type_id))
                .context("record value refers to an unknown type")?;
            Ok(Some(record_initializer_bytes(&record.name, &[], records)?))
        }
        TypeExpr::Array(element, count) => {
            let Some(item) = record_default_bytes(element, records)? else {
                return Ok(None);
            };
            let size = item
                .len()
                .checked_mul(usize::from(*count))
                .context("record array is too large")?;
            let mut bytes = Vec::with_capacity(size);
            for _ in 0..*count {
                bytes.extend_from_slice(&item);
            }
            Ok(Some(bytes))
        }
        _ => Ok(None),
    }
}

#[cfg(feature = "parser")]
fn record_field_value_bytes(
    value: &HeaderValue,
    expected: &TypeExpr,
    records: &[LinkedRecordType],
) -> Result<Vec<u8>> {
    let pack = |value: u32, width: u8| {
        let digits = pack_u32_7(value);
        digits[..usize::from(cells_for_width(width))].to_vec()
    };
    if expected.is_pointer() {
        let (source, value) = match value {
            HeaderValue::U7(value) => (TypeExpr::U7, u32::from(*value)),
            HeaderValue::I7(value) => (TypeExpr::I7, *value as i32 as u32),
            HeaderValue::U14(value) => (TypeExpr::U14, u32::from(*value)),
            HeaderValue::I14(value) => (TypeExpr::I14, *value as i32 as u32),
            _ => anyhow::bail!("expected an integer day address for a pointer"),
        };
        return Ok(pack(source.cast_to(&TypeExpr::U14, value), 14));
    }
    if let Some(element_kind) = expected.array_elem() {
        let element_count = usize::from(expected.array_count().expect("array element exists"));
        let mut bytes = Vec::new();
        if let HeaderValue::ArrayRecord { name, len } = value {
            let TypeExpr::Record(type_id) = &element_kind else {
                anyhow::bail!("record-array initializer requires an array of records")
            };
            let expected_record = records
                .get(usize::from(*type_id))
                .context("record array refers to an unknown type")?;
            ensure!(
                name == &expected_record.name && *len == element_count as u32,
                "expected [{}; {}], got [{name}; {len}]",
                expected_record.name,
                element_count
            );
            let item = record_initializer_bytes(name, &[], records)?;
            let size = item
                .len()
                .checked_mul(element_count)
                .context("record array is too large")?;
            bytes.reserve(size);
            for _ in 0..element_count {
                bytes.extend_from_slice(&item);
            }
            return Ok(bytes);
        }
        match value {
            HeaderValue::Array { value, len } => {
                ensure!(
                    usize::try_from(*len).ok() == Some(element_count),
                    "array initializer length does not match its declared type"
                );
                let item = record_field_value_bytes(value, &element_kind, records)?;
                for _ in 0..element_count {
                    bytes.extend_from_slice(&item);
                }
            }
            HeaderValue::ArrayValues(values) => {
                ensure!(
                    values.len() == element_count,
                    "array initializer length does not match its declared type"
                );
                for item in values {
                    bytes.extend_from_slice(&record_field_value_bytes(
                        item,
                        &element_kind,
                        records,
                    )?);
                }
            }
            HeaderValue::String(value) if element_kind == TypeExpr::Char => {
                let mut text = c_string::unescape_print_string(value).into_bytes();
                ensure!(
                    text.iter().all(|byte| *byte <= 0x7f),
                    "character arrays initialized from strings must contain only 7-bit ASCII"
                );
                text.push(0);
                ensure!(
                    text.len() <= element_count,
                    "string initializer exceeds its declared character-array length"
                );
                text.resize(element_count, 0);
                bytes = text;
            }
            _ => anyhow::bail!("expected an array initializer"),
        }
        return Ok(bytes);
    }
    let bytes = match expected {
        TypeExpr::Record(type_id) => {
            let HeaderValue::Record { name, fields } = value else {
                anyhow::bail!("expected a record initializer")
            };
            let expected_record = records
                .get(*type_id as usize)
                .context("record field refers to an unknown type")?;
            ensure!(
                name == &expected_record.name,
                "expected record {}, got {name}",
                expected_record.name
            );
            record_initializer_bytes(name, fields, records)?
        }
        TypeExpr::Bool => match value {
            HeaderValue::Bool(value) => vec![u8::from(*value)],
            _ => anyhow::bail!("expected a boolean value"),
        },
        TypeExpr::Char => match value {
            HeaderValue::Char(value) => vec![*value & 0x7f],
            _ => anyhow::bail!("expected a character value"),
        },
        TypeExpr::F14 => match value {
            HeaderValue::F14(value) => pack(u32::from(encode_f14(*value)), 14),
            _ => anyhow::bail!("expected an f14 value"),
        },
        destination => {
            let (source, raw) = match value {
                HeaderValue::U7(value) => (TypeExpr::U7, u32::from(*value)),
                HeaderValue::I7(value) => (TypeExpr::I7, *value as i32 as u32),
                HeaderValue::U14(value) => (TypeExpr::U14, u32::from(*value)),
                HeaderValue::I14(value) => (TypeExpr::I14, *value as i32 as u32),
                _ => anyhow::bail!("expected an integer value"),
            };
            let raw = source.cast_to(&destination, raw);
            pack(raw, destination.width_bits())
        }
    };
    let expected_span = record_layout_span(expected, records)?;
    ensure!(
        bytes.len() == usize::from(expected_span),
        "record field initializer encoded to {} cells, expected {}",
        bytes.len(),
        expected_span
    );
    Ok(bytes)
}

#[cfg(feature = "parser")]
impl Compiler {
    fn label_index(
        &mut self,
        owner: &str,
        lib: Option<&str>,
        name: &str,
        private_reference: &mut Option<(String, String)>,
    ) -> u14 {
        let compiler = self;
        let find = |labels: &std::collections::HashMap<String, u14>, key: &str| {
            labels.iter().find_map(|(qualified, &index)| {
                let (schedule, bare) = qualified.split_once('.')?;
                (schedule.eq_ignore_ascii_case(key) && bare == name).then_some(index)
            })
        };

        if let Some(lib) = lib {
            if name.starts_with('_') && !lib.eq_ignore_ascii_case(owner) {
                *private_reference = Some((lib.to_string(), name.to_string()));
                return 0;
            }
            if let Some(index) = find(&compiler.labels, lib) {
                return index;
            }
            return compiler.alloc_forward(lib, name);
        }
        if let Some(index) = find(&compiler.labels, owner) {
            return index;
        }
        if let Some(index) = compiler.global_labels.get(name) {
            return *index;
        }
        // A bare name is local to the current schedule unless a global schedule
        // has explicitly exported that name.
        // Allocate unresolved names here so later declarations complete this
        // schedule's forward reference instead of accidentally binding to a
        // dependency that registered the same name first.
        compiler.alloc_forward(owner, name)
    }
}

#[cfg(all(test, feature = "parser"))]
mod tests {
    use super::*;
    use crate::package_display::PackageDisplay;
    use nineto5_ast::{SourceScheduleBody, SourceScheduleHeader};
    use nineto5_lang::{Bytecode, Calendar, CalendarType, CalendarTypeDescriptor, Memory, Package};
    use std::collections::BTreeMap;

    fn test_syscall_mapping() -> SyscallMapping {
        // A test host supplies these names and IDs, just as CLI/embedded hosts
        // supply their own mappings to the compiler.
        const NAMES: &[&str] = &[
            "noop",
            "break",
            "print",
            "brief",
            "peek",
            "flush",
            "type",
            "isinstance",
            "span",
            "length",
            "println",
            "ffrom",
            "ftou",
            "ftoi",
            "fcmp",
            "fadd",
            "fsub",
            "fmul",
            "fdiv",
            "flerp",
            "fsqrt",
            "ffloor",
            "fceil",
            "fmod",
            "trace",
            "isnumeric",
            "isstring",
            "isbool",
            "istype",
            "isfloat",
            "issigned",
            "isunsigned",
            "isint",
            "ispointer",
            "isrecord",
            "isarray",
            "ischar",
            "islabel",
            "gpioget",
            "gpioset",
            "sleep",
            "time",
            "millis",
            "datatype",
            "div",
            "gpiorelease",
        ];
        let mut mapping = SyscallMapping::new();
        for (id, name) in NAMES.iter().enumerate() {
            mapping.insert((*name).to_owned(), id as u14);
        }
        mapping
    }

    fn compile_packer(packer: impl Packer + 'static) -> Result<Package> {
        let options = CompileOptions {
            syscalls: test_syscall_mapping(),
            ..CompileOptions::default()
        };
        compile_packer_with_setup(packer, &options, |compiler| {
            compiler.builtin_types = vec![
                nineto5_lang::CalendarTypeDescriptor::Label,
                nineto5_lang::CalendarTypeDescriptor::Bool,
                nineto5_lang::CalendarTypeDescriptor::Char,
                nineto5_lang::CalendarTypeDescriptor::U7,
                nineto5_lang::CalendarTypeDescriptor::I7,
                nineto5_lang::CalendarTypeDescriptor::U14,
                nineto5_lang::CalendarTypeDescriptor::I14,
                nineto5_lang::CalendarTypeDescriptor::F14,
                nineto5_lang::CalendarTypeDescriptor::Type,
            ];
            Ok(())
        })
    }

    fn sparse_builtin_types() -> Vec<CalendarTypeDescriptor> {
        use nineto5_lang::CalendarTypeDescriptor as T;

        vec![
            T::Ptr(2).with_indices(0, 0),
            T::HostRecord(12, 2).unwrap().with_indices(1, 1),
            T::Array(1, 6).with_indices(2, 2),
            T::Array(20, 4).with_indices(3, 3),
            T::Type.with_indices(28, 28),
            T::I14.with_indices(26, 26),
            T::Bool.with_indices(22, 22),
            T::F14.with_indices(27, 27),
            T::U7.with_indices(20, 20),
            T::Char.with_indices(23, 23),
            T::Label.with_indices(21, 21),
            T::U14.with_indices(25, 25),
            T::I7.with_indices(24, 24),
        ]
    }

    #[test]
    fn host_assigned_sparse_primitive_and_nested_indices_are_reused() {
        let builtins = sparse_builtin_types();
        let mut compiler = Compiler::new();
        compiler.calendar_type = nineto5_lang::MemoryType::Vec;
        compiler.seed_builtin_types(&builtins).unwrap();

        assert!(compiler.types[19].is_empty());
        assert_eq!(compiler.intern_kind(TypeExpr::U7).unwrap(), 20);
        assert_eq!(
            compiler
                .intern_kind(TypeExpr::array(TypeExpr::U7, 4))
                .unwrap(),
            3
        );

        let record_id = compiler
            .register_record(
                "Position",
                12,
                vec![
                    ("x".into(), CalendarTypeDescriptor::U7.into()),
                    ("y".into(), CalendarTypeDescriptor::U7.into()),
                ],
            )
            .unwrap();
        let record = TypeExpr::Record(u14::try_from(record_id).unwrap());
        let array = TypeExpr::array(record.clone(), 3);
        let pointer = TypeExpr::pointer(array.clone());
        let seeded_len = compiler.types.len();

        assert_eq!(compiler.intern_kind(record).unwrap(), 1);
        assert_eq!(compiler.intern_kind(array).unwrap(), 2);
        assert_eq!(compiler.intern_kind(pointer).unwrap(), 0);
        let host_field = HostFieldType::Pointer(Box::new(HostFieldType::Array {
            element: Box::new(HostFieldType::Value(
                CalendarTypeDescriptor::HostRecord(12, 2).unwrap(),
            )),
            length: 3,
        }));
        let host_field_kind = host_field_type_expr(&host_field, &compiler.record_types).unwrap();
        assert_eq!(compiler.intern_kind(host_field_kind).unwrap(), 0);
        assert_eq!(compiler.types.len(), seeded_len);

        // Also cover the host API order where it registers layouts before
        // compilation seeds the configured descriptor table.
        let mut compiler = Compiler::new();
        compiler.calendar_type = nineto5_lang::MemoryType::Vec;
        compiler.builtin_types = builtins.clone();
        let record_id = compiler
            .register_record(
                "Position",
                12,
                vec![
                    ("x".into(), CalendarTypeDescriptor::U7.into()),
                    ("y".into(), CalendarTypeDescriptor::U7.into()),
                ],
            )
            .unwrap();
        compiler.seed_builtin_types(&builtins).unwrap();
        let record = TypeExpr::Record(u14::try_from(record_id).unwrap());
        let array = TypeExpr::array(record, 3);
        assert_eq!(compiler.intern_kind(TypeExpr::pointer(array)).unwrap(), 0);
    }

    #[test]
    fn rejects_invalid_builtin_primitive_and_nested_descriptors() {
        let mut wrong_primitive = sparse_builtin_types();
        let u7 = wrong_primitive
            .iter_mut()
            .find(|descriptor| descriptor.is_u7())
            .unwrap();
        u7.value_span = 2;
        let mut compiler = Compiler::new();
        compiler.calendar_type = nineto5_lang::MemoryType::Vec;
        assert!(compiler.seed_builtin_types(&wrong_primitive).is_err());

        let mut missing_target = sparse_builtin_types();
        missing_target[0] = CalendarTypeDescriptor::Ptr(127).with_indices(0, 0);
        let mut compiler = Compiler::new();
        compiler.calendar_type = nineto5_lang::MemoryType::Vec;
        assert!(compiler.seed_builtin_types(&missing_target).is_err());

        let mut incompatible_array_span = sparse_builtin_types();
        incompatible_array_span[2] = CalendarTypeDescriptor::Array(1, 7).with_indices(2, 2);
        let mut compiler = Compiler::new();
        compiler.calendar_type = nineto5_lang::MemoryType::Vec;
        assert!(compiler
            .seed_builtin_types(&incompatible_array_span)
            .is_err());

        let mut duplicate_index = sparse_builtin_types();
        duplicate_index[4] = CalendarTypeDescriptor::Type.with_indices(27, 27);
        let mut compiler = Compiler::new();
        compiler.calendar_type = nineto5_lang::MemoryType::Vec;
        assert!(compiler.seed_builtin_types(&duplicate_index).is_err());
    }

    #[test]
    fn host_record_descriptor_span_must_match_registered_layout() {
        let mut compiler = Compiler::new();
        compiler.calendar_type = nineto5_lang::MemoryType::Vec;
        let builtins = vec![
            CalendarTypeDescriptor::Label,
            CalendarTypeDescriptor::Bool,
            CalendarTypeDescriptor::Char,
            CalendarTypeDescriptor::U7,
            CalendarTypeDescriptor::I7,
            CalendarTypeDescriptor::U14,
            CalendarTypeDescriptor::I14,
            CalendarTypeDescriptor::F14,
            CalendarTypeDescriptor::Type,
            CalendarTypeDescriptor::HostRecord(12, 1)
                .unwrap()
                .with_indices(9, 9),
        ];
        compiler.seed_builtin_types(&builtins).unwrap();
        let error = compiler
            .register_record(
                "Position",
                12,
                vec![
                    ("x".into(), CalendarTypeDescriptor::U7.into()),
                    ("y".into(), CalendarTypeDescriptor::U7.into()),
                ],
            )
            .unwrap_err();
        assert!(error.to_string().contains("registered fields span"));
    }

    struct NoSyscalls;

    impl NoSyscalls {
        fn dispatch<M, F, S>(
            &self,
            _id: nineto5_core::u14,
            _argument_count: nineto5_core::u7,
            _machine: &mut nineto5_lang::Machine<M, F, S>,
        ) -> Result<Option<nineto5_lang::SyscallFlow>, nineto5_lang::MachineError>
        where
            M: nineto5_lang::Memory,
            F: nineto5_lang::ReturnFrame,
            S: nineto5_lang::ReturnStack<F> + Default,
        {
            Ok(None)
        }
    }

    fn low_ram_byte(memory: &impl Memory, index: u14) -> nineto5_core::u7 {
        memory.read_ram_byte(index).unwrap()
    }

    fn assert_data_label(package: &Package, label: Label) {
        assert_ne!(
            *package.get_type(label.kind).unwrap(),
            nineto5_lang::CalendarTypeDescriptor::Label
        );
    }

    fn run_machine<M: nineto5_lang::Memory>(machine: &mut nineto5_lang::Machine<M>, limit: u64) {
        let handler = NoSyscalls;
        let end = machine.steps.saturating_add(limit);
        while machine.steps < end {
            match machine.status {
                nineto5_lang::MachineStatus::Running => machine.step(),
                nineto5_lang::MachineStatus::DispatchRequired(id) => {
                    let count = machine.pop_syscall_argument_count().unwrap();
                    let result = handler.dispatch(id, count, machine);
                    machine.complete_pending_syscall(id, result).unwrap();
                }
                nineto5_lang::MachineStatus::TaskRootReturnRequired => {
                    machine.complete_task_root_return(false).unwrap();
                }
                _ => break,
            }
        }
        if let nineto5_lang::MachineStatus::DispatchRequired(id) = machine.status {
            let count = machine.pop_syscall_argument_count().unwrap();
            let result = handler.dispatch(id, count, machine);
            machine.complete_pending_syscall(id, result).unwrap();
        }
    }

    #[test]
    fn record_path_overrides_fold_static_offsets_into_one_encoded_step() {
        use nineto5_lang::{decode_record_path_type, CalendarTypeDescriptor};

        for (suffix, expected_type) in [
            (" as u14", CalendarTypeDescriptor::U14),
            ("", CalendarTypeDescriptor::U7),
        ] {
            let source = format!(
                "name: FoldPath\n---\nrecord View:\n  u7[3] prefix\n  u7 y\nrecord Raw:\n  u7[2] prefix\n  View x\nMon 30 Nov 2026 Start:\n  on Data.x.y{suffix}\n  halt\nRaw Data\n"
            );
            let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
            let words = package.calendar_words();
            let pc = usize::from(package.metadata().start_address);
            let bytecode = Bytecode::from_opcode_word(words[pc]).unwrap();
            let path = pc + 1 + usize::from(bytecode.has_operand());
            let data = package.label_named("FoldPath.Data").unwrap();
            let expected_base = u14::try_from(data.day).unwrap() + 5;
            assert_eq!(words[pc + 1], expected_base);
            let type_index = decode_record_path_type(words[path]).unwrap();
            assert_eq!(
                package.types().get(usize::from(type_index)).copied(),
                Some(expected_type)
            );
        }
    }

    #[test]
    fn terminal_record_path_type_override_executes() {
        use nineto5_lang::{Machine, MachineOptions, MachineStatus};
        let source = "name: CastTest\n---\nrecord Pair:\n  u7 x\n  u7 y\nrecord Raw:\n  Pair value\n  u7 tail\nMon 30 Nov 2026 Start:\n  on Data.value as u14\n  book 300\n  on Result\n  book Data.value as u14\n  halt\nRaw Data\nu14 Result\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let result = package.label_named("CastTest.Result").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        let actual = u16::from(low_ram_byte(&machine, result))
            | (u16::from(low_ram_byte(&machine, result + 1)) << 7);
        assert_eq!(actual, 300);
        let formatted = nineto5_ast::dump::format_schedule(source).unwrap();
        assert!(formatted.contains("Data.value as u14"));
        compile_packer(MemPacker::new(formatted, BTreeMap::new())).unwrap();
    }

    #[test]
    fn unshelve_as_overrides_stack_tag_and_resolves_type_labels() {
        use nineto5_lang::{Machine, MachineOptions, MachineStatus};

        let source = "name: UnshelveAs\n---\nrecord Pair:\n  u7 low\n  u7 high\nMon 30 Nov 2026 Start:\n  on Source\n  shelve\n  on Output\n  unshelve as u7\n  halt\nTue 1 Dec 2026 type MyLabel = type(u14)\nPair Source = Pair(low=5, high=2)\nu7 Output\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let output = package.label_named("UnshelveAs.Output").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(low_ram_byte(&machine, output), 5);

        let source = "name: UnshelveAsTag\n---\nrecord Pair:\n  u7 low\n  u7 high\nMon 30 Nov 2026 Start:\n  on Source\n  shelve\n  on Output\n  unshelve as\n  halt\nTue 1 Dec 2026 u7 Output\nPair Source = Pair(low=5, high=2)\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let output = package.label_named("UnshelveAsTag.Output").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(low_ram_byte(&machine, output), 5);

        let source = "name: UnshelveAsAlias\n---\nMon 30 Nov 2026 Start:\n  shelve 300\n  on Output\n  unshelve as MyLabel\n  halt\nTue 1 Dec 2026 type MyLabel = type(u14)\nu14 Output\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let output = package.label_named("UnshelveAsAlias.Output").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(
            u16::from(low_ram_byte(&machine, output))
                | (u16::from(low_ram_byte(&machine, output + 1)) << 7),
            300
        );

        let source = "name: UnshelveAsField\n---\nrecord TypeBox:\n  type kind\nMon 30 Nov 2026 Start:\n  shelve 300\n  on Output\n  unshelve as Types.kind\n  halt\nTue 1 Dec 2026 TypeBox Types = TypeBox(kind=type(u14))\nu14 Output\n";
        let package = compile_packer(MemPacker::new(source, BTreeMap::new())).unwrap();
        let output = package.label_named("UnshelveAsField.Output").unwrap().day;
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(machine.status, MachineStatus::Halted);
        assert_eq!(
            u16::from(low_ram_byte(&machine, output))
                | (u16::from(low_ram_byte(&machine, output + 1)) << 7),
            300
        );
    }

    #[test]
    fn record_path_type_override_cannot_precede_more_steps() {
        let source = "name: ArrayCast\n---\nrecord View:\n  u7 x\n  u7 y\nMon 30 Nov 2026 Start:\n  on (Bytes[0] as View).y\n  halt\nu7[4] Bytes\n";
        assert!(compile_packer(MemPacker::new(source, BTreeMap::new())).is_err());
    }

    #[test]
    fn record_path_override_rejects_unknown_types() {
        let source = "name: CastTest\n---\nrecord Raw:\n  u7 x\nMon 30 Nov 2026 Start:\n  on Data.x as Missing\n  halt\nRaw Data\n";
        assert!(compile_packer(MemPacker::new(source, BTreeMap::new())).is_err());
    }

    #[test]
    fn record_path_overrides_format_pointer_paths() {
        let source = "name: PointerCast\n---\nrecord Node:\n  u7 value\nMon 30 Nov 2026 Start:\n  on (*Ptr).value as u14\n  on Ptr->value as u14\n  halt\nNode Data\nNode* Ptr = &Data\n";
        let formatted = nineto5_ast::dump::format_schedule(source).unwrap();
        assert_eq!(formatted.matches("Ptr->value as u14").count(), 2);
        compile_packer(MemPacker::new(formatted, BTreeMap::new())).unwrap();
    }

    fn test_slot(
        calendar: &Package,
        day: nineto5_core::CalendarDay,
        hour: u32,
    ) -> Option<nineto5_lang::Bytecode> {
        if hour >= nineto5_lang::BITS_PER_DAY {
            return None;
        }
        let instruction = calendar.source_map.instruction_for_slot(day, hour as u8)?;
        let address = usize::from(instruction);
        nineto5_lang::Bytecode::from_opcode_word(*calendar.rom.get(address)?)
    }

    struct TestPacker {
        entry: SourceSchedule,
        schedules: BTreeMap<String, String>,
    }

    impl Packer for TestPacker {
        fn load_entry_schedule_header(&mut self) -> Result<SourceScheduleHeader, PackerError> {
            Ok(self.entry.header.clone())
        }

        fn load_entry_schedule(&mut self) -> Result<LoadedSchedule, PackerError> {
            Ok(LoadedSchedule {
                schedule: self.entry.clone(),
                source: String::new(),
            })
        }

        fn load_schedule(&mut self, name: &str) -> Result<LoadedSchedule, PackerError> {
            let key = name.trim_start_matches('/').to_lowercase();
            let source =
                self.schedules
                    .get(&key)
                    .cloned()
                    .ok_or_else(|| PackerError::ScheduleLoad {
                        name: name.to_string(),
                        message: "not found in test sources".into(),
                    })?;
            let schedule = source
                .parse::<SourceSchedule>()
                .map_err(|error| PackerError::SourceDecode(error.to_string()))?;
            Ok(LoadedSchedule { schedule, source })
        }
    }

    #[test]
    fn later_declarations_complete_earlier_references() {
        let source = "name: Main\n---\nMon 01 Jan 2024 Start:\n  on Index\n  book Buffer[Index]\n  halt\nu7 Index = 0\nu7[4] Buffer = [0; 4]\n";
        let calendar = compile_entry(source.parse().unwrap());
        let index = calendar.label_index("Main.Index").unwrap();
        assert!(calendar.get_label(index).is_ok());
        assert!(index <= U14_MAX);
        assert!(test_slot(&calendar, calendar.schedule().start_day(), 0).is_some());
    }

    #[test]
    fn instruction_region_precedes_value_regions() {
        let source = "name: Main\n---\nMon 01 Jan 2024 Start:\n  on Index\n  book Buffer[Index]\n  halt\nu14 Index = 0\nu7[4] Buffer = [3; 4]\n";
        let calendar = compile_entry(source.parse().unwrap());
        let index = calendar.label_named("Main.Index").unwrap();
        let buffer = calendar.label_named("Main.Buffer").unwrap();
        assert_data_label(&calendar, index);
        assert!(usize::from(index.day) < calendar.ram.len());
        assert_eq!(i32::from(buffer.day), i32::from(index.day) + 2);
        assert!(i32::from(buffer.day) + 4 <= U14_MAX as i32);
        assert!(calendar.schedule().start_day() < calendar.source_map.program_map_size);
        assert_eq!(calendar.schedule().span, 2);
        assert_eq!(
            calendar.label_location("Index"),
            Some((calendar.source_map.entry, i32::from(index.day)))
        );
        assert_eq!(
            calendar.types().get(usize::from(buffer.kind)).copied(),
            Some(
                nineto5_lang::CalendarTypeDescriptor::Array(
                    nineto5_lang::CalendarTypeDescriptor::U7.type_index,
                    4,
                )
                .with_indices(buffer.kind, buffer.kind)
            )
        );
        let ram_start = i32::from(calendar.source_map.program_map_size);
        for day in ram_start + i32::from(buffer.day)..ram_start + i32::from(buffer.day) + 4 {
            assert_eq!(calendar.get_byte(day), 3);
            assert!(calendar.get_day(day).is_none());
        }
        let loaded = Package::from_bytes(&calendar.to_bytes().unwrap()).unwrap();
        assert_eq!(loaded.get_byte(ram_start + i32::from(buffer.day)), 3);
    }

    #[test]
    fn all_dependency_instructions_precede_value_regions() {
        let sources = BTreeMap::from([(
            "lib",
            "name: Lib\n---\nMon 01 Jan 2024 Start:\n  on Index\n  halt\nu7 Index = 1\n",
        )]);
        let source: SourceSchedule = "name: Main\nschedules: [lib]\n---\nMon 01 Jan 2024 Start:\n  on Lib.Index\n  halt\nu14[8] Buffer = [2; 8]\n".parse().unwrap();
        let calendar = compile_packer(mem_loader(source, sources)).unwrap();
        let index = calendar.label_named("Lib.Index").unwrap();
        let buffer = calendar.label_named("Main.Buffer").unwrap();
        assert_data_label(&calendar, index);
        assert!(usize::from(index.day) < calendar.ram.len());
        assert_eq!(buffer.day, index.day + 1);
        for schedule in &calendar.source_map.schedules {
            assert!(schedule.start < calendar.source_map.program_map_size);
            assert_eq!(schedule.span, 2);
        }
        assert_eq!(low_ram_byte(&calendar, index.day), 1);
        assert_eq!(low_ram_byte(&calendar, buffer.day), 2);
        assert_eq!(low_ram_byte(&calendar, buffer.day + 1), 0);
    }

    #[test]
    fn arithmetic_reads_packed_operands_at_their_declared_width() {
        use nineto5_lang::{Machine, MachineOptions, MachineStatus};
        for (op, expected) in [
            ("overbook", 302),
            ("underbook", 298),
            ("recur", 600),
            ("settle", 2),
        ] {
            let source = format!(
                "name: Main\n---\nMon 01 Jan 2024 u14 Wide = 300\nu7 Narrow = 2\nu7 Guard = 127\nStart:\n  on Wide\n  {op} Narrow\n  halt\n"
            );
            let calendar = compile_entry(source.parse().unwrap());
            let wide = i32::from(calendar.label_named("Main.Wide").unwrap().day);
            let guard = i32::from(calendar.label_named("Main.Guard").unwrap().day);
            let mut machine =
                Machine::from_bytecode_calendar(calendar.clone(), MachineOptions::default());
            run_machine(&mut machine, 100);
            assert_eq!(
                machine.status,
                MachineStatus::Halted,
                "{op}: {:?}",
                machine.status
            );
            let actual = u16::from(low_ram_byte(&machine, wide as u14))
                | (u16::from(low_ram_byte(&machine, (wide + 1) as u14)) << 7);
            assert_eq!(actual, expected, "{op}");
            assert_eq!(low_ram_byte(&machine, guard as u14), 127);
        }
    }

    #[test]
    fn code_labels_and_dated_values_use_separate_memory() {
        let schedule = "name: Main\n---\nMon 01 Jan 2024 Plain:\n  on Variable\n  halt\nu7 Variable = 2\nTue 02 Jan 2024 u7 Anonymous = 4\n"
            .parse().unwrap();
        let calendar = compile_entry(schedule);
        let data = calendar.label_named("Main.Variable").unwrap();
        let code = calendar.label_named("Main.Plain").unwrap();
        assert_data_label(&calendar, data);
        assert!(usize::from(data.day) < calendar.ram.len());
        assert!(code.day >= calendar.program_start() as u14);
        assert!(code.day < calendar.program_start() as u14 + calendar.source_map.opcode_end);
        assert_eq!(low_ram_byte(&calendar, data.day), 2);
        assert_eq!(
            calendar
                .read_ram_byte(calendar.label_named("Main.Anonymous").unwrap().day)
                .unwrap(),
            4
        );
        assert!(matches!(
            test_slot(&calendar, calendar.schedule().start_day(), 1),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn inferred_data_rejects_address_space_overflow() {
        let schedule = "name: Main\n---\nMon 01 Jan 2024 u7[16384] Buffer = [0; 16384]\n"
            .parse()
            .unwrap();
        assert!(compile_packer(mem_loader(schedule, BTreeMap::new())).is_err());
    }

    fn compile_with_host_label_indexes(source: &str, indexes: &[(&str, u14)]) -> Result<Package> {
        use nineto5_lang::CalendarTypeDescriptor as T;
        compile_packer_with_setup(
            MemPacker::new(source, BTreeMap::new()),
            &CompileOptions::default(),
            |compiler| {
                compiler.builtin_types = vec![
                    T::Label,
                    T::Bool,
                    T::Char,
                    T::U7,
                    T::I7,
                    T::U14,
                    T::I14,
                    T::F14,
                    T::Type,
                ];
                compiler.set_label_indexes(
                    indexes
                        .iter()
                        .map(|(name, index)| (name.to_string(), *index))
                        .collect(),
                )
            },
        )
    }

    #[test]
    fn host_label_indexes_preserve_runtime_references_and_fill_gaps() {
        use nineto5_lang::{Machine, MachineOptions};
        let source = "name: Main\n---\nMon 30 Nov 2026 Start:\n  on Output\n  book Input\n  halt\nu14 Input = 1234\nu14 Output\n";
        for mappings in [
            vec![("Main.Input", 0), ("Main.Output", 2)],
            vec![("Main.Input", 2)],
        ] {
            let package = compile_with_host_label_indexes(source, &mappings).unwrap();
            for (name, index) in mappings {
                assert_eq!(package.label_index(name), Some(index));
            }
            let mut indexes: Vec<_> = package.source_map.labels.keys().copied().collect();
            indexes.sort();
            assert_eq!(indexes, vec![0, 1, 2]);
            let output = package.label_named("Main.Output").unwrap().day;
            let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
            run_machine(&mut machine, 100);
            let actual = u16::from(low_ram_byte(&machine, output))
                | (u16::from(low_ram_byte(&machine, output + 1)) << 7);
            assert_eq!(actual, 1234);
        }
    }

    #[test]
    fn host_label_indexes_work_across_dependencies_without_source_maps() {
        use nineto5_lang::{CalendarTypeDescriptor as T, Machine, MachineOptions};
        let source = "name: Main\nschedules: [helpers]\n---\nMon 30 Nov 2026 Start:\n  inc Input\n  halt\nu7 Input = 1\n";
        let helpers = "name: Helpers\n---\nMon 30 Nov 2026 Start:\n  halt\nu7 Input = 7\n";
        let options = CompileOptions {
            include_source_map: false,
            include_source: false,
            ..CompileOptions::default()
        };
        let mut package = compile_packer_with_setup(
            MemPacker::new(
                source,
                BTreeMap::from([("helpers".to_owned(), helpers.to_owned())]),
            ),
            &options,
            |compiler| {
                compiler.builtin_types = vec![
                    T::Label,
                    T::Bool,
                    T::Char,
                    T::U7,
                    T::I7,
                    T::U14,
                    T::I14,
                    T::F14,
                    T::Type,
                ];
                compiler.set_label_indexes(HashMap::from([
                    ("Helpers.Input".to_owned(), 0),
                    ("Main.Input".to_owned(), 3),
                ]))
            },
        )
        .unwrap();
        // The host can discard all source metadata and still use pinned indexes.
        package.source_map = Default::default();
        let main_input = package.get_label(3).unwrap();
        let helper_input = package.get_label(0).unwrap();
        assert_ne!(main_input.day, helper_input.day);
        package.write_ram_byte(main_input.day, 55).unwrap();
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        run_machine(&mut machine, 100);
        assert_eq!(low_ram_byte(&machine, main_input.day), 56);
        assert_eq!(low_ram_byte(&machine, helper_input.day), 7);
    }

    #[test]
    fn host_label_indexes_reject_missing_labels_and_unfilled_gaps() {
        let source = "name: Main\n---\nMon 30 Nov 2026 Start:\n  halt\nconst u14 Constant = 1\n";
        for (mappings, message) in [
            (vec![("Main.Missing", 0)], "was never registered"),
            (vec![("Main.Constant", 0)], "was never registered"),
            (vec![("Main.Start", 2)], "without gaps"),
        ] {
            let error = compile_with_host_label_indexes(source, &mappings).unwrap_err();
            assert!(format!("{error:#}").contains(message), "{error:#}");
        }
    }

    #[test]
    fn host_label_indexes_validate_builder_and_configuration() {
        let indexes = HashMap::from([("Main.First".to_owned(), 0), ("Main.Second".to_owned(), 0)]);
        assert!(Compiler::builder().label_indexes(indexes).build().is_err());
        assert!(Compiler::builder()
            .label_indexes(HashMap::from([("Unqualified".to_owned(), 0)]))
            .build()
            .is_err());
        assert!(Compiler::builder()
            .calendar_type(nineto5_lang::MemoryType::Calendar128)
            .label_indexes(HashMap::from([("Main.First".to_owned(), 2)]))
            .build()
            .is_err());
        let mut compiler = Compiler::builder()
            .label_indexes(HashMap::from([("Main.Pinned".to_owned(), 1)]))
            .build()
            .unwrap();
        compiler.insert_schedule("Main", Schedule::new());
        compiler
            .define_label("Main", "Pinned", 0, TypeExpr::U7)
            .unwrap();
        compiler
            .define_label("Main", "Generated", 1, TypeExpr::U7)
            .unwrap();
        assert_eq!(compiler.labels["Main.Pinned"], 1);
        assert_eq!(compiler.labels["Main.Generated"], 0);
        assert!(compiler.set_label_indexes(HashMap::new()).is_err());
        compiler.validate_host_label_indexes().unwrap();
    }

    #[test]
    fn completing_forward_label_preserves_other_targets() {
        let mut compiler = Compiler::new();
        compiler.insert_schedule("schedule", Schedule::new());

        assert_eq!(compiler.alloc_forward("schedule", "First"), 0);
        assert_eq!(compiler.alloc_forward("schedule", "Second"), 1);
        compiler
            .define_label("schedule", "Second", 1, TypeExpr::Label)
            .unwrap();
        compiler
            .define_label("schedule", "First", 0, TypeExpr::Label)
            .unwrap();

        assert!(compiler.label_targets[0].is_some());
        assert!(compiler.label_targets[1].is_some());
    }

    #[test]
    fn labels_share_one_sequential_index_range() {
        let mut compiler = Compiler::new();
        compiler.insert_schedule("Lib", Schedule::new());
        compiler.insert_schedule("Entry", Schedule::new());

        compiler
            .define_label("Lib", "Ms", 10, TypeExpr::U14)
            .unwrap();
        let first = *compiler.labels.get("Lib.Ms").unwrap();
        assert_eq!(first, 0);
        assert!(compiler.label_targets[first as usize].is_some());

        compiler
            .define_label("Entry", "I", 0, TypeExpr::Label)
            .unwrap();
        assert_eq!(*compiler.labels.get("Entry.I").unwrap(), 1);
        assert!(
            compiler.label_targets[first as usize].is_some(),
            "defining another label must preserve prior targets"
        );
    }

    fn schedule_with_body(body: SourceScheduleBody) -> SourceSchedule {
        SourceSchedule {
            header: SourceScheduleHeader {
                name: "Test".into(),
                blurb: String::new(),
                author: None,
                schedules: None,
                extra: Default::default(),
            },
            body,
        }
    }

    fn mem_loader(
        schedule: SourceSchedule,
        sources: BTreeMap<&'static str, &'static str>,
    ) -> TestPacker {
        let schedules = sources
            .into_iter()
            .map(|(name, source)| (name.to_string(), source.to_string()))
            .collect();
        TestPacker {
            entry: schedule,
            schedules,
        }
    }

    fn compile_entry(schedule: SourceSchedule) -> Package {
        compile_packer(mem_loader(schedule, BTreeMap::new())).unwrap()
    }

    #[test]
    fn const_labels_fold_without_calendar_storage() {
        let source = "name: Constants\n---\nrecord Pair:\n  u14 number\nMon 30 Nov 2026 Start:\n  shelve Constant\n  shelve Message[1]\n  shelve Settings.number\n  halt\nconst u14 Constant = 1234\nconst char[] Message = \"hello\"\nconst Pair Settings = Pair(number=42)\n";
        let package = compile_entry(source.parse().unwrap());
        assert!(package.label_named("Constants.Constant").is_none());
        assert!(package.label_named("Constants.Message").is_none());
        assert!(package.label_named("Constants.Settings").is_none());
        for operand in ["Message", "Message[Index]"] {
            let source = format!("name: Constants\n---\nMon 30 Nov 2026 Start:\n  shelve {operand}\n  halt\nconst char[] Message = \"hello\"\nu7 Index = 1\n");
            assert!(compile_packer(mem_loader(source.parse().unwrap(), BTreeMap::new())).is_err());
        }
    }

    #[test]
    fn schedules_halt_at_authored_hour() {
        use nineto5_lang::Bytecode;
        let schedule = schedule_with_body(
            "Mon 13 Apr 1970:\n  10:00 halt"
                .parse::<SourceScheduleBody>()
                .unwrap(),
        );
        let calendar = compile_entry(schedule);
        let day = calendar.schedule().start_day();
        assert!(matches!(
            test_slot(&calendar, day, 1),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn labeled_byte_value_is_written() {
        let schedule = schedule_with_body(
            "Mon 13 Apr 1970 u7 Flag = 1"
                .parse::<SourceScheduleBody>()
                .unwrap(),
        );
        let calendar = compile_entry(schedule);
        let day = i32::from(calendar.label_named("Test.Flag").unwrap().day);
        assert_eq!(low_ram_byte(&calendar, day as u14), 1);
        assert_eq!(
            calendar
                .label_placements()
                .into_iter()
                .find(|(_, name, _)| name == "Flag")
                .map(|(_, _, day)| day),
            Some(day)
        );
        let target = calendar.label_named("Test.Flag").unwrap();
        assert_eq!(
            calendar.types().get(usize::from(target.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::U7)
        );
    }

    #[test]
    fn header_value_with_day_content_is_rejected() {
        let error = "name: Test\n---\nMon 13 Apr 1970 u7 Flag = 5\n  09:00 halt"
            .parse::<SourceSchedule>()
            .unwrap_err();
        assert!(error.to_string().contains("cannot have day content"));
    }

    #[test]
    fn dated_values_live_in_the_writable_value_region() {
        let schedule =
            "name: Test\n---\nMon 13 Apr 1970 u14 Wide = 0x0102\nTue 14 Apr 1970:\n  09:00 halt\n"
                .parse()
                .unwrap();
        let calendar = compile_entry(schedule);
        let day = calendar.label_named("Test.Wide").unwrap().day;
        assert!(usize::from(day) < calendar.ram.len());
        assert_eq!(low_ram_byte(&calendar, day), 2);
        assert_eq!(low_ram_byte(&calendar, day + 1), 2);
        assert!(!matches!(
            test_slot(&calendar, day + 1, 0),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn labeled_header_keeps_kind_and_derived_span() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970 u14 Seed = 0\nNext:\n  09:00 halt\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let calendar = compile_entry(schedule);
        let target = calendar.label_named("Test.Seed").unwrap();
        assert_eq!(
            calendar.types().get(usize::from(target.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::U14)
        );
        assert_eq!(calendar.types()[usize::from(target.kind)].type_span(), 3);
    }

    #[test]
    fn array_label_keeps_element_typed_kind_and_span() {
        let schedule =
            "name: Test\n---\nMon 13 Apr 1970 u7[10] Screen = [0; 10]\nNext:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_entry(schedule);
        let target = calendar.label_named("Test.Screen").unwrap();
        assert_eq!(
            calendar.types().get(usize::from(target.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::Array(
                CalendarTypeDescriptor::U7.type_index,
                10
            ))
        );
        assert_eq!(
            calendar.types()[usize::from(target.kind)],
            nineto5_lang::CalendarTypeDescriptor::Array(CalendarTypeDescriptor::U7.type_index, 10)
        );
        assert_eq!(calendar.types()[usize::from(target.kind)].type_span(), 11);

        let schedule =
            "name: Test\n---\nMon 13 Apr 1970 u14[3] Words = [0; 3]\nNext:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_entry(schedule);
        let target = calendar.label_named("Test.Words").unwrap();
        assert_eq!(
            calendar.types().get(usize::from(target.kind)).copied(),
            Some(nineto5_lang::CalendarTypeDescriptor::Array(
                CalendarTypeDescriptor::U14.type_index,
                6
            ))
        );
        assert_eq!(
            calendar.types()[usize::from(target.kind)],
            nineto5_lang::CalendarTypeDescriptor::Array(CalendarTypeDescriptor::U14.type_index, 6)
        );
        assert_eq!(calendar.types()[usize::from(target.kind)].type_span(), 7);
    }

    #[test]
    fn omitted_event_times_are_inferred_from_nine_am() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970:\n  halt\n  11:00 return\n  break\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let calendar = compile_entry(schedule);
        let day = calendar.schedule().start_day();
        assert!(matches!(
            test_slot(&calendar, day, 0),
            Some(Bytecode::Halt(_))
        ));
        assert!(matches!(
            test_slot(&calendar, day, 2),
            Some(Bytecode::Return(_))
        ));
        // After an explicit 11:00, the next omitted time skips lunch to 13:00.
        assert!(matches!(
            test_slot(&calendar, day, 3),
            Some(Bytecode::DispatchSyscall(0))
        ));
        assert!(test_slot(&calendar, day, 1).is_none());
    }

    #[test]
    fn explicit_time_not_after_previous_event_moves_to_next_day() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970:\n  halt\n  09:00 return\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let calendar = compile_packer(TestPacker {
            entry: schedule,
            schedules: BTreeMap::new(),
        })
        .expect("the repeated time should continue on the next working day");
        let day = calendar.schedule().start_day();
        assert!(matches!(
            test_slot(&calendar, day, 0),
            Some(Bytecode::Halt(_))
        ));
        assert!(matches!(
            test_slot(&calendar, day + 1, 0),
            Some(Bytecode::Return(_))
        ));
    }

    #[test]
    fn weekend_rejects_work_instructions() {
        let schedule = "name: Test\n---\nSat 18 Apr 1970:\n  halt\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let error = compile_packer(TestPacker {
            entry: schedule,
            schedules: BTreeMap::new(),
        })
        .expect_err("halt on Saturday must fail");
        let message = error.to_string();
        assert!(
            message.contains("no work is allowed on weekends"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn weekend_allows_valued_labels() {
        let valued = "name: Test\n---\nSat 18 Apr 1970 u7 Flag = 3\n"
            .parse::<SourceSchedule>()
            .unwrap();
        let calendar = compile_entry(valued);
        let day = i32::from(calendar.label_named("Test.Flag").unwrap().day);
        assert_eq!(low_ram_byte(&calendar, day as u14), 3);
    }

    #[test]
    fn dated_values_do_not_delay_instruction_layout() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970 u14 Register = 0\nNext:\n  09:00 halt\n"
            .parse()
            .unwrap();
        let calendar = compile_entry(schedule);
        let data = calendar.label_named("Test.Register").unwrap();
        assert_data_label(&calendar, data);
        assert!(usize::from(data.day) < calendar.ram.len());
        assert!(matches!(
            test_slot(&calendar, calendar.schedule().start_day(), 0),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn all_value_labels_share_the_ram_region() {
        let schedule = "name: Test\n---\nMon 13 Apr 1970 u14 Dated = 1\nWed 15 Apr 1970 u14 Relative = 2\nu14 Packed = 3\nStart:\n  halt\n".parse().unwrap();
        let calendar = compile_entry(schedule);
        for name in ["Test.Dated", "Test.Relative"] {
            let label = calendar.label_named(name).unwrap();
            assert_data_label(&calendar, label);
            assert!(usize::from(label.day) < calendar.ram.len());
        }
        let packed = calendar.label_named("Test.Packed").unwrap();
        assert_data_label(&calendar, packed);
        assert!(usize::from(packed.day) < calendar.ram.len());
        assert_eq!(low_ram_byte(&calendar, packed.day), 3);
    }

    #[test]
    fn labeled_character_array_is_nul_terminated() {
        let schedule = schedule_with_body(
            "Mon 13 Apr 1970 char[4] Greeting = \"hi\\n\""
                .parse::<SourceScheduleBody>()
                .unwrap(),
        );
        let calendar = compile_entry(schedule);
        let day = i32::from(calendar.label_named("Test.Greeting").unwrap().day);
        assert_eq!(low_ram_byte(&calendar, day as u14), b'h');
        assert_eq!(low_ram_byte(&calendar, day as u14 + 1), b'i');
        assert_eq!(low_ram_byte(&calendar, day as u14 + 2), b'\n');
        assert_eq!(low_ram_byte(&calendar, day as u14 + 4), 0);
        assert_eq!(
            calendar
                .label_placements()
                .into_iter()
                .find(|(_, name, _)| name == "Greeting")
                .map(|(_, _, day)| day),
            Some(day)
        );
    }

    #[test]
    fn schedule_preserves_metadata() {
        use nineto5_lang::Bytecode;
        let schedule =
            "name: Print\nauthor: Ada\nblurb: hello\n---\nMon 13 Apr 1970:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_entry(schedule);
        let day = calendar.schedule().start_day();
        assert_eq!(calendar.schedule().header.author.as_deref(), Some("Ada"));
        assert_eq!(calendar.schedule().header.blurb.as_deref(), Some("hello"));
        assert!(matches!(
            test_slot(&calendar, day, 0),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn rejects_absolute_date_instruction_addresses() {
        let source = "name: Dep\n---\nMon 27 Jul 2026:\n  09:00 on 28 Jul 2026\n";
        assert!(source.parse::<SourceSchedule>().is_err());
    }

    #[test]
    fn places_eager_dependency_as_standalone_calendar() {
        use nineto5_lang::Bytecode;
        let mut sources = BTreeMap::new();
        sources.insert(
            "print",
            "name: Print\n---\nMon 13 Apr 1970:\n  09:00 halt\n",
        );
        let schedule = SourceSchedule {
            header: SourceScheduleHeader {
                name: "Main".into(),
                blurb: String::new(),
                author: None,
                schedules: Some(vec!["print".into()]),
                extra: Default::default(),
            },
            body: "Mon 13 Apr 1970:\n  10:00 halt"
                .parse::<SourceScheduleBody>()
                .unwrap(),
        };
        let calendar = compile_packer(mem_loader(schedule, sources)).unwrap();
        assert!(calendar.schedule_named("Print").is_some());
        assert!(matches!(
            test_slot(&calendar, calendar.schedule().start_day(), 1),
            Some(Bytecode::Halt(_))
        ));
        assert!(matches!(
            test_slot(
                &calendar,
                calendar.schedule_named("Print").unwrap().start_day(),
                0,
            ),
            Some(Bytecode::Halt(_))
        ));
    }

    #[test]
    fn nested_dep_excludes_its_own_dependencies() {
        use nineto5_lang::Bytecode;
        let sources = BTreeMap::from([
            (
                "math",
                "name: Math\nschedules:\n  - trig\n---\nMon 13 Apr 1970:\n  09:00 shelve 5\n",
            ),
            ("trig", "name: Trig\n---\nMon 13 Apr 1970:\n  09:00 halt\n"),
        ]);
        let schedule =
            "name: Top\nschedules:\n  - math\n---\nMon 13 Apr 1970:\n  shelve 5\n  print\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_packer(mem_loader(schedule, sources)).unwrap();

        assert!(calendar.schedule_named("Math").is_some());
        assert!(calendar.schedule_named("Trig").is_some());
        assert!(matches!(
            test_slot(
                &calendar,
                calendar.schedule_named("Trig").unwrap().start_day(),
                0,
            ),
            Some(Bytecode::Halt(_))
        ));
        assert!(matches!(
            test_slot(
                &calendar,
                calendar.schedule_named("Math").unwrap().start_day(),
                0,
            ),
            Some(Bytecode::ShelveWord(_))
        ));
        assert!(matches!(
            test_slot(&calendar, calendar.schedule().start_day(), 1),
            Some(Bytecode::DispatchSyscall(0))
        ));
        // Math must not have baked Trig in — Math has no halt.
        let math = calendar.schedule_named("Math").unwrap();
        assert!((math.start_day()..math.end()).all(|day| {
            (0..nineto5_lang::BITS_PER_DAY as u32).all(|hour| {
                test_slot(&calendar, day, hour)
                    .is_none_or(|slot| !matches!(slot, Bytecode::Halt(_)))
            })
        }));
    }

    #[test]
    fn day_header_can_use_stack_pointer_name() {
        let schedule = "name: Main\n---\nMon 13 Apr 1970 SP:\n  09:00 halt\n"
            .parse::<SourceSchedule>()
            .unwrap();

        let calendar = compile_packer(mem_loader(schedule, BTreeMap::new())).unwrap();
        assert!(calendar.label_named("Main.SP").is_some());
    }

    #[test]
    fn dependencies_cannot_reference_another_schedules_private_label() {
        let sources = BTreeMap::from([(
            "lib",
            "name: Lib\n---\nMon 13 Apr 1970 _Secret:\n  09:00 halt\n",
        )]);
        let schedule =
            "name: Main\nschedules:\n  - lib\n---\nMon 13 Apr 1970:\n  09:00 on Lib._Secret\n"
                .parse::<SourceSchedule>()
                .unwrap();

        let error = match compile_packer(mem_loader(schedule, sources)) {
            Ok(_) => panic!("expected cross-schedule private-label reference to fail"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("private label Lib._Secret"));
    }

    #[test]
    fn schedule_can_reference_its_own_private_label() {
        let schedule =
            "name: Main\n---\nMon 13 Apr 1970 _Local:\n  09:00 on _Local\n  10:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();

        compile_entry(schedule);
    }

    #[test]
    fn distinct_schedules_may_reuse_the_same_private_bare_name() {
        // Two schedules use `_Remainder`; bare refs stay owner-local so each
        // schedule can forward-reference its own data label.
        let sources = BTreeMap::from([
            (
                "first",
                "name: First\n---\nMon 13 Apr 1970 _Remainder:\n  09:00 halt\n",
            ),
            (
                "second",
                "name: Second\n---\n\
Mon 13 Apr 1970 Div:\n\
  09:00 on _Remainder\n\
  10:00 return\n\
\n\
u14 _Remainder = 0\n",
            ),
        ]);
        let schedule =
            "name: Top\nschedules:\n  - first\n  - second\n---\nMon 13 Apr 1970:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();

        let calendar = compile_packer(mem_loader(schedule, sources))
            .expect("same private bare name in two schedules must compile");
        assert!(calendar.label_named("First._Remainder").is_some());
        assert!(calendar.label_named("Second._Remainder").is_some());
        assert_ne!(
            calendar.label_index("First._Remainder"),
            calendar.label_index("Second._Remainder")
        );
    }

    #[test]
    fn unresolved_bare_label_is_forward_registered_in_the_current_schedule() {
        use nineto5_lang::Bytecode;

        let sources = BTreeMap::from([
            ("first", "name: First\n---\nMon 13 Apr 1970 u14 Count = 8\n"),
            (
                "other",
                "name: Other\n---\nMon 13 Apr 1970 Entry:\n  09:00 on Count\nu14 Count = 16\n",
            ),
        ]);
        let schedule =
            "name: Top\nschedules:\n  - first\n  - other\n---\nMon 13 Apr 1970:\n  09:00 halt\n"
                .parse::<SourceSchedule>()
                .unwrap();
        let calendar = compile_packer(mem_loader(schedule, sources)).unwrap();

        let bytecode = test_slot(
            &calendar,
            calendar
                .schedule_named("Other")
                .expect("schedule")
                .start_day(),
            0,
        )
        .expect("Other's on instruction is laid out");
        assert_eq!(
            bytecode,
            Bytecode::OnLabel(
                calendar
                    .label_index("Other.Count")
                    .unwrap()
                    .try_into()
                    .unwrap()
            )
        );
        assert_ne!(
            calendar.label_index("Other.Count"),
            calendar.label_index("First.Count")
        );
    }
}
