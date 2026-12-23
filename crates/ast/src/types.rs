//! Instruction AST types for the 9to5 calendar language.
//! The machine / interpreter lives in `nineto5-lang`.

use hashbrown::HashMap;
use nineto5_core::std::boxed::Box;
use nineto5_core::std::string::String;
use nineto5_core::std::vec::Vec;
use nineto5_core::{f14, i14, u14, u7};
use serde::{Deserialize, Serialize};

/// Marks a type as a 9to5 AST node that parses from text
/// ([`core::str::FromStr`]).
///
/// `from_reader` is gated on `std`. It requires `R: Seek` so each type can
/// hand `reader` straight to chumsky's `IoInput`.
#[cfg(feature = "parser")]
pub trait AstNode: core::str::FromStr {
    /// Reads all of `reader` and parses it as this node's own 9to5 text form.
    #[cfg(feature = "std")]
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err>
    where
        Self: Sized;
}

/// Parses `s` as 9to5 source text. Equivalent to `s.parse::<T>()`.
#[cfg(feature = "parser")]
pub fn from_str<T: AstNode>(s: &str) -> Result<T, T::Err> {
    s.parse()
}

/// Reads all of `reader` and parses it as 9to5 source text.
#[cfg(feature = "std")]
#[cfg(feature = "parser")]
pub fn from_reader<T: AstNode, R: std::io::Read + std::io::Seek>(reader: R) -> Result<T, T::Err> {
    T::from_reader(reader)
}

/// Hour of day (0–23). Minutes are not addressable.
///
/// Authored forms are restricted to working-day spellings: `09:00`–`11:00`
/// and `13:00`–`16:00`, `9|10|11am`, or `1|2|3|4pm`. Noon is not addressable.
/// Bare numbers like `9` and wraparounds like
/// `13am` / `15pm` are rejected. See `doc/railroad/grammar.ebnf` (`time`).
pub type TimeOfDay = u32;

/// 0 = Monday … 6 = Sunday.
pub type Weekday = u8;

/// Merge mode. The default union corresponds to OR; the named forms select
/// exclusive OR and intersection.
///
/// - omitted modifier → [`Union`](Self::Union)
/// - `only-or` → [`Xor`](Self::Xor)
/// - `only-and` → [`Intersect`](Self::Intersect)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombineMode {
    Union,
    Xor,
    Intersect,
}

/// The input to a `merge` instruction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MergeSource {
    Value(ValueExpr),
    Address(AddressExpr),
}

/// One inline argument to a named syscall invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SyscallArgument {
    Value(ValueExpr),
    Address(AddressExpr),
    Unshelve,
    On,
}

/// Operand for shifting calendar events: either an immediate value or an address to read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ShiftOperand {
    Value(ValueExpr),
    Address(AddressExpr),
}

/// The radix an integer literal's digits were written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IntRadix {
    Decimal,
    Hex,
    Binary,
}

/// Comparison operator in a `ValueExpr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompareOp {
    Is,
    Has,
}

/// Condition used by conditional control-flow instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Relation {
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

/// A relational comparison uses the saved `compare` value; truth tests check
/// whether the data pointer value is nonzero or zero directly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BranchCondition {
    Relation(Relation),
    CompareTrue,
    CompareFalse,
    /// Compare the current data pointer value directly with an immediate.
    Expression {
        relation: Relation,
        value: ValueExpr,
    },
}

// ─── Address expressions ──────────────────────────────────────────────────────

/// Unit for an address index, scaled by the base label's span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffsetUnit {
    Days,
}

impl OffsetUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Days => "d",
        }
    }
}

/// Numeric or label value from a bracketed address index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelativeOffset {
    /// Unsigned seven-bit literal or label value inside `BaseLabel[...]`.
    pub value: Box<ValueExpr>,
    /// Offset unit. Kept explicit in the AST for serialization compatibility.
    pub unit: OffsetUnit,
}

/// A field or array-index step in a chained record address such as
/// `Account.owner[1].name`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RecordPathStep {
    Field(String),
    Index(RelativeOffset),
    /// Follow a typed pointer before resolving the next field or index.
    Dereference,
    /// Interpret the completed path as this record-field type.
    AsType(String),
}

/// A parsed label address, optionally qualified by its schedule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelExpr {
    /// Schedule calendar to search (`Some` for `Lib.Label`); `None` = cursor calendar.
    pub lib: Option<String>,
    pub name: String,
}

/// An unresolved address expression.
///
/// See `doc/railroad/grammar.ebnf` (`address`) for the
/// reference grammar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AddressExpr {
    /// A direct label address, optionally offset by a value or direct label.
    Label {
        base: LabelExpr,
        offset: Option<RelativeOffset>,
    },
    /// A record path. Its base label and steps compile into one opcode plus
    /// instruction extension arguments.
    RecordPath {
        base: LabelExpr,
        steps: Vec<RecordPathStep>,
    },
}

/// A syscall resolved by name or by reading its ID from a typed address.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SyscallTarget {
    Name(String),
    Address(AddressExpr),
}

/// A kind of ID requested by `id(...)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IdOfTarget {
    TypeOrLabel(String),
    Syscall(String),
}

/// A user-defined, packed record layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordDecl {
    pub name: String,
    pub fields: Vec<RecordFieldDecl>,
}

/// One lowercase field and its type name (for example `i7 x`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordFieldDecl {
    pub name: String,
    pub kind: String,
    /// Optional default value applied to each record instance unless overridden.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<HeaderValue>,
}

// ─── Value expressions ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ValueExpr {
    Bool(bool),
    /// `'x'` — ASCII char literal.
    Char(u7),
    /// Unsigned integer literal without an explicit sign.
    Int(u14),
    /// Signed integer literal with an explicit sign.
    SignedInt(i14),
    /// Floating-point literal. The language layer encodes this as F14.
    Float(f14),
    /// `id(type | label | syscall)` resolves to the corresponding table ID.
    IdOf(IdOfTarget),
    /// `type(record-field-type)` — the SCK resolves and interns this type.
    TypeOf(String),
    /// `span(record-field-type | label)` — the SCK resolves its storage span.
    SpanOf(String),
    /// `length(record-field-type | label)` — the SCK resolves its array length.
    LengthOf(String),
    /// The byte stored at a given address (`day's byte` = working-hour
    /// bitmask). Always a whole-day address — no `at time` specificity.
    AddrValue {
        addr: AddressExpr,
    },
    /// `&address` — the global day number of the resolved address as u14.
    LabelReference {
        addr: AddressExpr,
    },
    /// `#address` — the string or array length at the resolved address.
    AddressLength {
        addr: AddressExpr,
    },
    /// `not <value>`.
    Not(Box<ValueExpr>),
    /// `~<value>` — bitwise complement, masked to the machine int width.
    BitNot(Box<ValueExpr>),
    /// `<atom> is|has <atom>` — operands are atoms (parser-enforced).
    Compare {
        value: Box<ValueExpr>,
        op: CompareOp,
        rhs: Box<ValueExpr>,
    },
}

impl ValueExpr {
    /// Whether this is a bare literal or address atom (not `not`/`~`/`is`/`has`).
    pub fn is_atom(&self) -> bool {
        matches!(
            self,
            ValueExpr::Bool(_)
                | ValueExpr::Char(_)
                | ValueExpr::Int(_)
                | ValueExpr::SignedInt(_)
                | ValueExpr::Float(_)
                | ValueExpr::IdOf(_)
                | ValueExpr::TypeOf(_)
                | ValueExpr::SpanOf(_)
                | ValueExpr::LengthOf(_)
                | ValueExpr::AddrValue { .. }
                | ValueExpr::LabelReference { .. }
                | ValueExpr::AddressLength { .. }
        )
    }

    /// Integer magnitude as `i64` for byte-shaped reductions (bool/char/ints).
    pub fn as_i64(&self) -> Option<i64> {
        Some(match self {
            ValueExpr::Bool(b) => *b as i64,
            ValueExpr::Char(c) => i64::from(*c),
            ValueExpr::Int(v) => i64::from(*v),
            ValueExpr::SignedInt(v) => i64::from(*v),
            _ => return None,
        })
    }
}

// ─── Instruction ─────────────────────────────────────────────────────────────

/// A fully-parsed 9to5 instruction (mirrors `Instruction` from types.ts).
///
/// Forms and keyword shapes are documented in
/// `doc/railroad/grammar.ebnf` (hand-maintained reference; may drift from the
/// chumsky parser — treat it as readable documentation, not a spec).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Instruction {
    /// Aim the machine data pointer at `at` (may switch schedule calendar).
    On {
        at: AddressExpr,
    },
    /// Aim at a record field, optionally selecting a record-array element.
    OnRecordField {
        base: LabelExpr,
        offset: Option<RelativeOffset>,
        field: String,
    },

    // ── book variants (destination = data pointer) ──
    /// Books the data pointer slot busy (no value).
    Book,
    /// Books `value` onto the data pointer (whole-day; width-truncated at runtime).
    BookValue {
        value: ValueExpr,
    },
    /// Copies events from `at` to the data pointer.
    BookAddress {
        at: AddressExpr,
    },
    /// Logically negates the active-width value at the data pointer in place.
    BookNot,
    /// Books 1 for a zero operand and 0 otherwise.
    BookNotValue {
        value: ValueExpr,
    },
    /// Logically negates the integer at `at` and stores the result at the cursor.
    BookNotAddress {
        at: AddressExpr,
    },
    /// Bitwise-complements the active-width value at the data pointer in place.
    BookFlip,
    /// Books the bitwise complement of `value` at the data pointer.
    BookFlipValue {
        value: ValueExpr,
    },
    /// Bitwise-complements the integer at `at` and stores the result at the cursor.
    BookFlipAddress {
        at: AddressExpr,
    },

    // ── overbook / underbook ──
    /// Bare — lowers as `Overbook(1)` into the data pointer.
    Overbook,
    OverbookValue {
        value: ValueExpr,
    },
    /// ADC the addressed day’s width bytes into the data pointer.
    OverbookAddress {
        at: AddressExpr,
    },
    /// Bare — lowers as `Underbook(1)` into the data pointer.
    Underbook,
    UnderbookValue {
        value: ValueExpr,
    },
    /// SBC the addressed day’s width bytes from the data pointer.
    UnderbookAddress {
        at: AddressExpr,
    },

    /// Multiply the data pointer by `value` at the active width (wrapping).
    RecurValue {
        value: ValueExpr,
    },
    /// Multiply the data pointer by the addressed width-sized integer (wrapping).
    RecurAddress {
        at: AddressExpr,
    },

    /// Take the signed absolute value of a popped value and store it at DP,
    /// or update the addressed active-width value in place.
    Settle {
        at: Option<AddressExpr>,
    },
    /// Increment the active-width value at `at` in place without moving the data pointer.
    Inc {
        at: AddressExpr,
    },
    /// Decrement the active-width value at `at` in place without moving the data pointer.
    Dec {
        at: AddressExpr,
    },

    // ── compare: save a typed value without changing the data pointer ──
    CompareValue {
        value: ValueExpr,
    },
    CompareAddress {
        at: AddressExpr,
    },

    /// Invoke a named host syscall after shelving the supplied arguments.
    DispatchCall {
        syscall: SyscallTarget,
        args: Vec<SyscallArgument>,
    },

    // ── free (destination = data pointer) ──
    /// Bare — lowers as `Free(U14_MAX)`; at runtime clears all bits of the
    /// active integer width.
    Free,
    /// Clear hours from a value mask (time-list is a value) into the data pointer.
    FreeValue {
        value: ValueExpr,
    },
    /// Clear hours using width bytes from the address as the mask.
    FreeAddress {
        at: AddressExpr,
    },

    // ── merge (destination = data pointer) ──
    Merge {
        mode: CombineMode,
        source: MergeSource,
    },

    // ── shift (signed value selects direction; optional roll rotates) ──
    Shift {
        by: Option<ShiftOperand>,
        roll: bool,
    },

    // ── swap (second operand = data pointer) ──
    Swap {
        first: AddressExpr,
    },

    // ── control flow (execution cursor) ──
    Halt {
        #[serde(default)]
        cond: Option<BranchCondition>,
    },
    Handoff {
        to: AddressExpr,
        #[serde(default)]
        cond: Option<BranchCondition>,
    },
    Consult {
        to: AddressExpr,
        #[serde(default)]
        cond: Option<BranchCondition>,
    },
    Return {
        #[serde(default)]
        cond: Option<BranchCondition>,
    },

    // ── shelve / unshelve ──
    /// Push the data pointer day onto the stack (bare `shelve`).
    ShelveData,
    /// Push a width-truncated value onto the stack.
    ShelveValue {
        value: ValueExpr,
    },
    /// Push the addressed day's bytes onto the stack.
    ShelveAddress {
        at: AddressExpr,
    },
    /// Pop stack into the data pointer day.
    UnshelveData,
    /// Pop stack into the addressed day.
    UnshelveAt {
        at: AddressExpr,
    },
    /// Pop a stack value while interpreting its serialized payload as a
    /// specified type. A named type may also refer to a type-valued label.
    UnshelveAs {
        operand: UnshelveAsOperand,
    },
    UnshelveDiscard,
}

/// Type source for `unshelve as ...`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UnshelveAsOperand {
    /// Use the type tag stored at the data pointer to interpret the stack payload.
    StackTag,
    /// A built-in or record-field type, resolved by the compiler.
    Type(String),
    /// An immediate type value such as `type(u14)`.
    Value(ValueExpr),
    /// An address whose stored value must have type `type`.
    Address(AddressExpr),
}

impl Instruction {
    /// Short UI / calendar-slot label: the instruction keyword.
    pub fn title(&self) -> &str {
        match self {
            Instruction::Halt { .. } => "halt",
            Instruction::On { .. } => "on",
            Instruction::OnRecordField { .. } => "on",
            Instruction::Book | Instruction::BookValue { .. } | Instruction::BookAddress { .. } => {
                "book"
            }
            Instruction::BookNot
            | Instruction::BookNotValue { .. }
            | Instruction::BookNotAddress { .. } => "book not",
            Instruction::BookFlip
            | Instruction::BookFlipValue { .. }
            | Instruction::BookFlipAddress { .. } => "book flip",
            Instruction::Overbook
            | Instruction::OverbookValue { .. }
            | Instruction::OverbookAddress { .. } => "overbook",
            Instruction::Underbook
            | Instruction::UnderbookValue { .. }
            | Instruction::UnderbookAddress { .. } => "underbook",
            Instruction::RecurValue { .. } | Instruction::RecurAddress { .. } => "recur",
            Instruction::Settle { .. } => "settle",
            Instruction::Inc { .. } => "inc",
            Instruction::Dec { .. } => "dec",
            Instruction::CompareValue { .. } | Instruction::CompareAddress { .. } => "compare",
            Instruction::DispatchCall { .. } => "dispatch",
            Instruction::Free | Instruction::FreeValue { .. } | Instruction::FreeAddress { .. } => {
                "free"
            }
            Instruction::Merge { .. } => "merge",
            Instruction::Shift { .. } => "shift",
            Instruction::Swap { .. } => "swap",
            Instruction::Handoff { .. } => "handoff",
            Instruction::Consult { .. } => "consult",
            Instruction::Return { .. } => "return",
            Instruction::ShelveData
            | Instruction::ShelveValue { .. }
            | Instruction::ShelveAddress { .. } => "shelve",
            Instruction::UnshelveData
            | Instruction::UnshelveAt { .. }
            | Instruction::UnshelveAs { .. }
            | Instruction::UnshelveDiscard => "unshelve",
        }
    }
}

// ─── Schedule body ─────────────────────────────────────────────────────────────

/// An optional-`HH:MM` instruction event line under a day header.
///
/// `hour` is the working-hour index (`0` = 9am … `7` = 4pm) when the source
/// wrote an explicit time; [`None`] means the compiler should assign the next
/// free working hour (see [`assign_slot_positions`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceScheduleSlot {
    /// Trimmed comment text above this event (no `#` / indent). Successive
    /// source `#` lines (blanks between them dropped) are joined with `\n`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leading_comment: Option<String>,
    /// Explicit working-hour index, or [`None`] when the time was omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<u8>,
    pub instruction: Instruction,
    /// Exact authored instruction text this was parsed from, e.g. `"book +2h"`.
    pub raw: String,
    /// 1-based line number this was parsed from in the authored `.9t5` source.
    pub line_no: usize,
}

/// Resolve explicit and omitted event times into working-hour indices for one
/// day. This helper is useful for single-day views; schedule layout should use
/// [`assign_slot_positions`] so overflow and repeated times can advance days.
pub fn assign_slot_hours(slots: &[SourceScheduleSlot]) -> Result<Vec<u8>, String> {
    use alloc::borrow::ToOwned;
    use alloc::format;
    use nineto5_core::{working_hour_at, BITS_PER_DAY};

    let mut used = [false; BITS_PER_DAY as usize];
    let mut next_free = 0u8;
    let mut out = Vec::with_capacity(slots.len());

    for slot in slots {
        let hour = match slot.hour {
            Some(hour) => {
                if u32::from(hour) >= BITS_PER_DAY {
                    return Err(format!(
                        "slot hour {hour} is outside working hours (0–{})",
                        BITS_PER_DAY - 1
                    ));
                }
                if used[hour as usize] {
                    return Err(format!(
                        "{:02}:00 conflicts with a previous instruction on this day",
                        working_hour_at(u32::from(hour)).unwrap_or_default()
                    ));
                }
                hour
            }
            None => {
                while usize::from(next_free) < used.len() && used[next_free as usize] {
                    next_free += 1;
                }
                if u32::from(next_free) >= BITS_PER_DAY {
                    return Err(
                        "too many events for one working day (09:00–11:00, 13:00–16:00)".to_owned(),
                    );
                }
                next_free
            }
        };
        used[hour as usize] = true;
        // Catch the cursor up past this assignment (explicit or inferred).
        next_free = next_free.max(hour.saturating_add(1));
        out.push(hour);
    }
    Ok(out)
}

/// Resolve source events into `(working-day offset, hour)` positions.
///
/// Events proceed in source order. Omitted times use the next hour; if a day
/// fills, the event continues on the next working day. An explicit time that
/// is earlier than or equal to the preceding event starts on the next working
/// day. Offsets count weekdays from the authored day (`0` means that day).
pub fn assign_slot_positions(slots: &[SourceScheduleSlot]) -> Result<Vec<(u32, u8)>, String> {
    use alloc::format;
    use nineto5_core::BITS_PER_DAY;

    let mut day_offset = 0u32;
    let mut next_hour = 0u8;
    let mut previous_hour = None;
    let mut out = Vec::with_capacity(slots.len());

    for slot in slots {
        let hour = match slot.hour {
            Some(hour) => {
                if u32::from(hour) >= BITS_PER_DAY {
                    return Err(format!(
                        "slot hour {hour} is outside working hours (0–{})",
                        BITS_PER_DAY - 1
                    ));
                }
                if previous_hour.is_some_and(|previous| hour <= previous) {
                    day_offset = day_offset.saturating_add(1);
                }
                hour
            }
            None => {
                if u32::from(next_hour) >= BITS_PER_DAY {
                    day_offset = day_offset.saturating_add(1);
                    next_hour = 0;
                }
                next_hour
            }
        };
        out.push((day_offset, hour));
        previous_hour = Some(hour);
        next_hour = hour.saturating_add(1);
    }
    Ok(out)
}

/// A day-header's `= header-value` suffix — bool/string/char, an integer, or a
/// compact IEEE-754 half-precision float. When the header has a declared type,
/// the compiler converts the initializer to that type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HeaderValue {
    Bool(bool),
    /// Raw string content between the quotes — escape sequences, if any, are
    /// still literal (same convention as day-header string values).
    String(String),
    Char(u7),
    /// `u7` / unsuffixed unsigned digits.
    U7(u7),
    /// `i7` / explicitly signed digits without a suffix.
    I7(i8),
    U14(u14),
    I14(i16),
    /// Decimal float — IEEE-754 half precision stored in two seven-bit cells.
    F14(f32),
    /// A scalar/address value expression, resolved by the SCK at compile time.
    Expression(ValueExpr),
    /// Repeated integer value initialized across consecutive days.
    Array {
        value: Box<HeaderValue>,
        len: u32,
    },
    /// Integer values with an explicitly authored, homogeneous element list.
    ArrayValues(Vec<HeaderValue>),
    /// Zero-initialized array of user-defined records: `[Particle; 4]`.
    ArrayRecord {
        name: String,
        len: u32,
    },
    /// A value initialized in the declared field order of a user-defined record.
    Record {
        name: String,
        fields: Vec<HeaderRecordField>,
    },
}

/// One argument in a record type initializer. `name: None` is positional;
/// named and positional arguments can be mixed, with positional values filling
/// the next uninitialized field in declaration order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeaderRecordField {
    pub name: Option<String>,
    pub value: HeaderValue,
}

/// How a day header names its day in source — structural, not yet resolved
/// against prior headers (that is the compiler's job).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DayRef {
    /// `Mon 13 Apr 1970` — day index from the 1970-01-01 epoch.
    Absolute(i32),
    /// A label-only header — next available day, or day zero when it is first.
    Next,
}

/// One authored day-header's worth of content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceScheduleEntry {
    /// Trimmed comment text immediately before this day header (no `#` /
    /// indent). Successive source `#` lines (blanks between them dropped) are
    /// joined with `\n`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leading_comment: Option<String>,
    pub day: DayRef,
    /// Bare day-header label name (for example `Flag:`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Explicit label type, placed before its name in the source header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_kind: Option<String>,
    /// True for a compile-time value declaration written `const type name`.
    #[serde(default)]
    pub is_const: bool,
    #[serde(default)]
    pub slots: Vec<SourceScheduleSlot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<HeaderValue>,
    /// Trimmed comment text after this day's last event. Same storage rules as
    /// [`Self::leading_comment`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trailing_comment: Option<String>,
}

impl SourceScheduleEntry {
    /// A named value without an explicit calendar date owns Core data storage.
    pub fn is_data(&self) -> bool {
        matches!(self.day, DayRef::Next)
            && self.label.is_some()
            && (self.value.is_some() || self.declared_kind.is_some())
    }
}

/// Deserialized schedule body with nested parsed instructions.
///
/// See `doc/railroad/grammar.ebnf` (`schedule-body`) for the reference grammar.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceScheduleBody {
    /// Trimmed comment text before the first day header (no `#` / indent).
    /// Successive source `#` lines (blanks between them dropped) are joined
    /// with `\n`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leading_comment: Option<String>,
    pub entries: Vec<SourceScheduleEntry>,
    /// Record layouts declared before the first day block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<RecordDecl>,
    /// Trimmed comment text after the last entry. Same storage rules as
    /// [`Self::leading_comment`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trailing_comment: Option<String>,
}

impl SourceScheduleBody {
    /// Epoch day of the first explicitly dated header, if any.
    ///
    /// Label-only headers do not contribute — numeric folding of those
    /// shapes is done by the interpreter after parse.
    pub fn first_day(&self) -> Option<i32> {
        self.entries.iter().find_map(|entry| match entry.day {
            DayRef::Absolute(d) => Some(d),
            _ => None,
        })
    }
}

// ─── Source schedule ────────────────────────────────────────────────────────

/// YAML front-matter of a `.9t5` source schedule.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceScheduleHeader {
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default)]
    pub blurb: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedules: Option<Vec<String>>,
    /// Header entries that are not modeled directly by the language AST.
    #[serde(default, flatten, skip_serializing_if = "hashbrown::HashMap::is_empty")]
    pub extra: HashMap<String, serde_json::Value>,
}

/// A parsed `.9t5` source schedule.
/// Identity is `header.name` — there is no separate filename/slug field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceSchedule {
    pub header: SourceScheduleHeader,
    pub body: SourceScheduleBody,
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for CombineMode {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_combine_mode(chumsky::input::IoInput::new(reader)).ok_or_else(|| {
            crate::parser::error::ParseError::Message("unrecognized combine mode".into())
        })
    }
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for CompareOp {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_compare_op(chumsky::input::IoInput::new(reader)).ok_or_else(|| {
            crate::parser::error::ParseError::Message("unrecognized compare op".into())
        })
    }
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for AddressExpr {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_address(chumsky::input::IoInput::new(reader))
            .ok_or_else(|| crate::parser::error::ParseError::Message("invalid address".into()))
    }
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for ValueExpr {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_value(chumsky::input::IoInput::new(reader))
            .ok_or_else(|| crate::parser::error::ParseError::Message("invalid value".into()))
    }
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for Instruction {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_instruction(chumsky::input::IoInput::new(reader))
    }
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for HeaderValue {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_header_value(chumsky::input::IoInput::new(reader))
            .ok_or_else(|| crate::parser::error::ParseError::Message("invalid header value".into()))
    }
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for SourceScheduleBody {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_schedule_body(chumsky::input::IoInput::new(reader))
    }
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for SourceScheduleHeader {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_schedule_header(chumsky::input::IoInput::new(reader))
    }
}

#[cfg(all(feature = "std", feature = "parser"))]
impl AstNode for SourceSchedule {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, Self::Err> {
        crate::parser::parse_schedule(chumsky::input::IoInput::new(reader))
    }
}

/// Empty `AstNode` impls when `std` is off (`FromStr` still works; no `from_reader`).
#[cfg(all(feature = "parser", not(feature = "std")))]
mod ast_node_nostd {
    use super::*;
    impl AstNode for CombineMode {}
    impl AstNode for CompareOp {}
    impl AstNode for AddressExpr {}
    impl AstNode for ValueExpr {}
    impl AstNode for Instruction {}
    impl AstNode for HeaderValue {}
    impl AstNode for SourceScheduleBody {}
    impl AstNode for SourceScheduleHeader {}
    impl AstNode for SourceSchedule {}
}
