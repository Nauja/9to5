//! Calendar bytecode: executable instructions stored in calendar slots.

use crate::types::Numeric;
use nineto5_core::{asciichar, decode_i14, decode_i7, f14, i7, u14, u7, U7_MAX};
use num_enum::{IntoPrimitive, TryFromPrimitive};
use serde::ser::SerializeTuple;
use serde::{Deserialize, Serialize};

/// One-byte relational condition used by control-flow instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TryFromPrimitive)]
#[repr(u8)]
pub enum BranchCondition {
    /// Unconditional transfer.
    #[default]
    Always = 0,
    CompareEq = 1,
    CompareNe = 2,
    CompareLt = 3,
    CompareGt = 4,
    CompareLe = 5,
    CompareGe = 6,
    CompareTrue = 7,
    CompareFalse = 8,
    /// Read a typed condition expression from the next word in the instruction program.
    CompareExpr = 9,
    // Typed inline expressions: six relations for each inline operand kind.
    // The first six codes per kind follow the ordinary conditions.
    CompareEqChar = 10,
    CompareNeChar = 11,
    CompareLtChar = 12,
    CompareGtChar = 13,
    CompareLeChar = 14,
    CompareGeChar = 15,
    CompareEqU7 = 16,
    CompareNeU7 = 17,
    CompareLtU7 = 18,
    CompareGtU7 = 19,
    CompareLeU7 = 20,
    CompareGeU7 = 21,
    CompareEqI7 = 22,
    CompareNeI7 = 23,
    CompareLtI7 = 24,
    CompareGtI7 = 25,
    CompareLeI7 = 26,
    CompareGeI7 = 27,
    CompareEqBool = 28,
    CompareNeBool = 29,
    CompareLtBool = 30,
    CompareGtBool = 31,
    CompareLeBool = 32,
    CompareGeBool = 33,
    CompareEqU14 = 34,
    CompareNeU14 = 35,
    CompareLtU14 = 36,
    CompareGtU14 = 37,
    CompareLeU14 = 38,
    CompareGeU14 = 39,
    CompareEqI14 = 40,
    CompareNeI14 = 41,
    CompareLtI14 = 42,
    CompareGtI14 = 43,
    CompareLeI14 = 44,
    CompareGeI14 = 45,
    CompareEqF14 = 46,
    CompareNeF14 = 47,
    CompareLtF14 = 48,
    CompareGtF14 = 49,
    CompareLeF14 = 50,
    CompareGeF14 = 51,
    CompareEqLabelValue = 52,
    CompareNeLabelValue = 53,
    CompareLtLabelValue = 54,
    CompareGtLabelValue = 55,
    CompareLeLabelValue = 56,
    CompareGeLabelValue = 57,
    CompareEqLabel = 58,
    CompareNeLabel = 59,
    CompareLtLabel = 60,
    CompareGtLabel = 61,
    CompareLeLabel = 62,
    CompareGeLabel = 63,
    CompareEqExtended = 64,
    CompareNeExtended = 65,
    CompareLtExtended = 66,
    CompareGtExtended = 67,
    CompareLeExtended = 68,
    CompareGeExtended = 69,
}

impl BranchCondition {
    pub fn from_expression_parts(relation: u8, kind: u8) -> Option<Self> {
        if relation > 5 || kind > 9 {
            return None;
        }
        Self::try_from(10 + kind * 6 + relation).ok()
    }
    pub fn expression_parts(self) -> Option<(u8, u8)> {
        let value = self as u8;
        (10..=69)
            .contains(&value)
            .then(|| ((value - 10) % 6, (value - 10) / 6))
    }
}

/// Set operation used when a `merge` instruction takes a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum MergeMode {
    Or,
    Xor,
    And,
}

/// Operation and operand form encoded by a Merge opcode. Merge operands follow
/// the opcode in the program stream, allowing the operation and operand kind
/// to share one opcode family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TryFromPrimitive)]
#[repr(u8)]
pub enum MergeArgKind {
    OrChar,
    OrU7,
    OrI7,
    OrBool,
    OrU14,
    OrType,
    OrI14,
    OrF14,
    OrLabel,
    OrRecordField,
    XorChar,
    XorU7,
    XorI7,
    XorBool,
    XorU14,
    XorType,
    XorI14,
    XorF14,
    XorLabel,
    XorRecordField,
    AndChar,
    AndU7,
    AndI7,
    AndBool,
    AndU14,
    AndType,
    AndI14,
    AndF14,
    AndLabel,
    AndRecordField,
}

impl MergeArgKind {
    pub fn mode(self) -> MergeMode {
        match self as u8 / 10 {
            0 => MergeMode::Or,
            1 => MergeMode::Xor,
            _ => MergeMode::And,
        }
    }

    pub fn word_kind(self) -> Option<WordArgKind> {
        use WordArgKind as I;
        match self as u8 % 10 {
            4 => Some(I::U14),
            6 => Some(I::I14),
            7 => Some(I::F14),
            5 => Some(I::Type),
            _ => None,
        }
    }

    /// Decode the numeric payload of an inline `merge` operand.
    pub fn numeric_value(self, raw: u14) -> Option<Numeric> {
        use crate::types::{Bool, Char, I14, I7, U14, U7};
        match self as u8 % 10 {
            0 => Some(Numeric::Char(Char { value: raw as u8 })),
            1 => Some(Numeric::U7(U7 { value: raw as u8 })),
            2 => Some(Numeric::I7(I7 {
                value: decode_i7(raw as u8),
            })),
            3 => Some(Numeric::Bool(Bool { value: raw != 0 })),
            4 | 5 => Some(Numeric::U14(U14 { value: raw })),
            6 => Some(Numeric::I14(I14 {
                value: decode_i14(raw),
            })),
            7 => Some(Numeric::F14(crate::types::F14 {
                value: f14::from_bits(raw),
            })),
            _ => None,
        }
    }

    pub fn is_record_field(self) -> bool {
        self as u8 % 10 == 9
    }

    pub fn is_label(self) -> bool {
        self as u8 % 10 == 8
    }
}

/// Expression operand attached to a dynamic handoff/consult opcode.
///
/// This is stored as its own typed program word, before any record-path steps.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum BranchExpression {
    Equal(Numeric),
    NotEqual(Numeric),
    Less(Numeric),
    Greater(Numeric),
    LessEqual(Numeric),
    GreaterEqual(Numeric),
    EqualLabel(LabelBase),
    NotEqualLabel(LabelBase),
    LessLabel(LabelBase),
    GreaterLabel(LabelBase),
    LessEqualLabel(LabelBase),
    GreaterEqualLabel(LabelBase),
    EqualRecordField(LabelBase),
    NotEqualRecordField(LabelBase),
    LessRecordField(LabelBase),
    GreaterRecordField(LabelBase),
    LessEqualRecordField(LabelBase),
    GreaterEqualRecordField(LabelBase),
}

impl BranchExpression {
    pub fn has_record_field(&self) -> bool {
        matches!(
            self,
            Self::EqualRecordField(_)
                | Self::NotEqualRecordField(_)
                | Self::LessRecordField(_)
                | Self::GreaterRecordField(_)
                | Self::LessEqualRecordField(_)
                | Self::GreaterEqualRecordField(_)
        )
    }

    pub fn record_field_base(&self) -> Option<LabelBase> {
        match *self {
            Self::EqualRecordField(base)
            | Self::NotEqualRecordField(base)
            | Self::LessRecordField(base)
            | Self::GreaterRecordField(base)
            | Self::LessEqualRecordField(base)
            | Self::GreaterEqualRecordField(base) => Some(base),
            _ => None,
        }
    }
}

/// U14 base stored in an instruction operand. It is a label-table index for
/// ordinary label operands and a precomputed RAM address for record paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C, packed)]
pub struct LabelBase {
    index: u14,
}

impl LabelBase {
    #[inline]
    pub const fn new(bits: u14) -> Self {
        Self { index: bits }
    }

    #[inline]
    pub const fn from_fields(index: u14) -> Self {
        Self { index }
    }

    #[inline]
    pub const fn get(self) -> u14 {
        self.index
    }

    #[inline]
    pub const fn index(&self) -> u14 {
        self.index
    }

    #[inline]
    pub fn set_index(&mut self, index: u14) {
        self.index = index;
    }
}

impl From<u14> for LabelBase {
    fn from(bits: u14) -> Self {
        Self::new(bits)
    }
}

impl From<LabelBase> for u14 {
    fn from(base: LabelBase) -> Self {
        base.get()
    }
}

impl Serialize for LabelBase {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let index = self.index;
        let [low, high] = index.to_le_bytes();
        let mut tuple = serializer.serialize_tuple(2)?;
        tuple.serialize_element(&low)?;
        tuple.serialize_element(&high)?;
        tuple.end()
    }
}

impl<'de> Deserialize<'de> for LabelBase {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct LabelBaseVisitor;
        impl<'de> serde::de::Visitor<'de> for LabelBaseVisitor {
            type Value = LabelBase;

            fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str("a label base (u14 index)")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let low = seq
                    .next_element::<u8>()?
                    .ok_or_else(|| serde::de::Error::invalid_length(0, &self))?;
                let high = seq
                    .next_element::<u8>()?
                    .ok_or_else(|| serde::de::Error::invalid_length(1, &self))?;
                Ok(LabelBase {
                    index: u16::from_le_bytes([low, high]),
                })
            }
        }

        deserializer.deserialize_tuple(2, LabelBaseVisitor)
    }
}

/// Calendar index stored in bytecode. Literal payloads are unsigned seven-bit
/// offsets; label payloads are plain seven-bit label indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Offset {
    DayValue(u7),
    DayLabel(u7),
}

impl Offset {
    /// Absent / zero day offset.
    pub const ZERO: Self = Self::DayValue(0);
}

/// One operation in the path attached to a long record-field instruction.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, IntoPrimitive, TryFromPrimitive,
)]
#[repr(u8)]
pub enum RecordPathStep {
    /// Add a precomputed day offset to the current base address. Payload is u14.
    Offset,
    /// Read a numeric array index from the referenced label, multiply by the
    /// following u14 stride, and add it to the current base address.
    IndexLabel,
    /// Follow a pointer at the current path location.
    Dereference,
    /// Resolve the path to its global day number instead of reading its value.
    /// The following program word is the type-table index for a pointer to the
    /// resolved value, and this step terminates the path.
    Reference,
    /// Resolve to the declared array length; this also terminates the path.
    Length,
    /// Legacy explicit terminator, retained for decoding older packages.
    Stop,
}

/// First word used for a terminal record-path type segment. The low seven bits
/// contain the type index, so this segment is also the path terminator.
pub const RECORD_PATH_TYPE_BASE: u14 = 0x80;

pub const fn encode_record_path_type(type_index: crate::CalendarTypeIndex) -> u14 {
    RECORD_PATH_TYPE_BASE | type_index as u14
}

pub fn decode_record_path_type(word: u14) -> Option<crate::CalendarTypeIndex> {
    if (RECORD_PATH_TYPE_BASE..=0xff).contains(&word) {
        crate::CalendarTypeIndex::try_from(word & 0x7f).ok()
    } else {
        None
    }
}

/// A record-path operation and its optional program payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordPathItem {
    pub step: RecordPathStep,
    pub operand: Option<u14>,
    /// Element stride paired with `IndexLabel`.
    pub scale: Option<u14>,
    /// Array length paired with `IndexLabel` for runtime bounds checking.
    pub limit: Option<u14>,
}

impl RecordPathItem {
    pub const fn new(step: RecordPathStep) -> Self {
        Self {
            step,
            operand: None,
            scale: None,
            limit: None,
        }
    }

    pub const fn payload(step: RecordPathStep, operand: u14) -> Self {
        Self {
            step,
            operand: Some(operand),
            scale: None,
            limit: None,
        }
    }

    pub const fn index_label(label_index: u14, stride: u14, length: u14) -> Self {
        Self {
            step: RecordPathStep::IndexLabel,
            operand: Some(label_index),
            scale: Some(stride),
            limit: Some(length),
        }
    }
}

const _: [(); 1] = [(); core::mem::size_of::<RecordPathStep>()];

/// Decode a record-path step stored as its direct program opcode.
pub fn decode_record_path_step(word: u14) -> Option<RecordPathStep> {
    RecordPathStep::try_from(u8::try_from(word).ok()?).ok()
}

/// Number of operand words following a direct branch-expression ID.
pub fn branch_expression_operand_words(id: u14) -> Option<usize> {
    let c = BranchCondition::try_from(u8::try_from(id).ok()?).ok()?;
    c.expression_parts().map(|_| 1)
}

/// Decode a direct branch-expression ID and its operand words, returning the
/// expression and total number of words consumed.
pub fn decode_branch_expression(words: &[u14]) -> Option<(BranchExpression, usize)> {
    use BranchExpression as E;
    let condition = BranchCondition::try_from(u8::try_from(*words.first()?).ok()?).ok()?;
    let (relation, kind) = condition.expression_parts()?;
    let bits = *words.get(1)?;
    let operand = match kind {
        0..=7 => {
            let value = match kind {
                0 if bits <= u7::MAX.into() => Numeric::Char(crate::types::Char {
                    value: bits as asciichar,
                }),
                1 if bits <= u7::MAX.into() => Numeric::U7(crate::types::U7 { value: bits as u7 }),
                2 if bits <= u7::MAX.into() => Numeric::I7(crate::types::I7 {
                    value: decode_i7(bits as u8),
                }),
                3 if bits <= 1 => Numeric::Bool(crate::types::Bool { value: bits != 0 }),
                4 => Numeric::U14(crate::types::U14 { value: bits }),
                5 => Numeric::I14(crate::types::I14 {
                    value: decode_i14(bits),
                }),
                6 => Numeric::F14(crate::types::F14 {
                    value: f14::from_bits(bits),
                }),
                7 => Numeric::Label(crate::types::Label { value: bits }),
                8 | 9 => return None,
                _ => return None,
            };
            (Some(value), None)
        }
        8 | 9 => (None, Some(LabelBase::new(bits))),
        _ => return None,
    };
    let expression = match (relation, kind) {
        (0, 8) => E::EqualLabel(operand.1?),
        (1, 8) => E::NotEqualLabel(operand.1?),
        (2, 8) => E::LessLabel(operand.1?),
        (3, 8) => E::GreaterLabel(operand.1?),
        (4, 8) => E::LessEqualLabel(operand.1?),
        (5, 8) => E::GreaterEqualLabel(operand.1?),
        (0, 9) => E::EqualRecordField(operand.1?),
        (1, 9) => E::NotEqualRecordField(operand.1?),
        (2, 9) => E::LessRecordField(operand.1?),
        (3, 9) => E::GreaterRecordField(operand.1?),
        (4, 9) => E::LessEqualRecordField(operand.1?),
        (5, 9) => E::GreaterEqualRecordField(operand.1?),
        (0, _) => E::Equal(operand.0?),
        (1, _) => E::NotEqual(operand.0?),
        (2, _) => E::Less(operand.0?),
        (3, _) => E::Greater(operand.0?),
        (4, _) => E::LessEqual(operand.0?),
        (5, _) => E::GreaterEqual(operand.0?),
        _ => return None,
    };
    Some((expression, 2))
}

/// Payload-free opcode tag used to decode instruction words safely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, TryFromPrimitive)]
#[repr(u8)]
enum BytecodeTag {
    Halt = 0,
    Return = 1,
    OnLabel = 2,
    OnExtended = 3,
    IncLabel = 4,
    IncExtended = 5,
    DecLabel = 6,
    DecExtended = 7,
    BookData = 8,
    BookBool = 9,
    BookChar = 10,
    BookU7 = 11,
    BookI7 = 12,
    BookWord = 13,
    BookLabel = 14,
    BookExtended = 15,
    BookNotData = 16,
    BookNotBool = 17,
    BookNotChar = 18,
    BookNotU7 = 19,
    BookNotI7 = 20,
    BookNotWord = 21,
    BookNotLabel = 22,
    BookNotExtended = 23,
    BookFlipData = 24,
    BookFlipBool = 25,
    BookFlipChar = 26,
    BookFlipU7 = 27,
    BookFlipI7 = 28,
    BookFlipWord = 29,
    BookFlipLabel = 30,
    BookFlipExtended = 31,
    FreeBool = 32,
    FreeChar = 33,
    FreeU7 = 34,
    FreeI7 = 35,
    FreeWord = 36,
    FreeLabel = 37,
    FreeExtended = 38,
    Merge = 39,
    SwapWord = 40,
    SwapLabel = 41,
    SwapExtended = 42,
    OverbookBool = 43,
    OverbookChar = 44,
    OverbookU7 = 45,
    OverbookI7 = 46,
    OverbookWord = 47,
    OverbookLabel = 48,
    OverbookExtended = 49,
    UnderbookBool = 50,
    UnderbookChar = 51,
    UnderbookU7 = 52,
    UnderbookI7 = 53,
    UnderbookWord = 54,
    UnderbookLabel = 55,
    UnderbookExtended = 56,
    RecurBool = 57,
    RecurChar = 58,
    RecurU7 = 59,
    RecurI7 = 60,
    RecurWord = 61,
    RecurLabel = 62,
    RecurExtended = 63,
    Settle = 64,
    SettleWord = 65,
    SettleLabel = 66,
    SettleExtended = 67,
    ShiftBool = 68,
    ShiftChar = 69,
    ShiftU7 = 70,
    ShiftI7 = 71,
    ShiftWord = 72,
    ShiftLabel = 73,
    ShiftExtended = 74,
    ShiftRollBool = 75,
    ShiftRollChar = 76,
    ShiftRollU7 = 77,
    ShiftRollI7 = 78,
    ShiftRollWord = 79,
    ShiftRollLabel = 80,
    ShiftRollExtended = 81,
    CompareBool = 82,
    CompareChar = 83,
    CompareU7 = 84,
    CompareI7 = 85,
    CompareWord = 86,
    CompareLabel = 87,
    CompareExtended = 88,
    Handoff = 89,
    Consult = 90,
    DispatchSyscall = 91,
    DispatchWord = 92,
    DispatchLabel = 93,
    DispatchExtended = 94,
    ShelveData = 95,
    ShelveBool = 96,
    ShelveChar = 97,
    ShelveU7 = 98,
    ShelveI7 = 99,
    ShelveWord = 100,
    ShelveLabel = 101,
    ShelveExtended = 102,
    UnshelveData = 103,
    UnshelveLabel = 104,
    UnshelveExtended = 105,
    UnshelveAsData = 106,
    UnshelveAsWord = 107,
    UnshelveAsLabel = 108,
    UnshelveAsExtended = 109,
}

/// Program opcode. Its ID and any small enum/character argument are packed into
/// one u14 program word; the in-memory representation is exactly two bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Bytecode {
    Halt(BranchCondition) = BytecodeTag::Halt as u8,
    Return(BranchCondition) = BytecodeTag::Return as u8,
    OnLabel(u7) = BytecodeTag::OnLabel as u8,
    OnExtended(ExtendedArgKind) = BytecodeTag::OnExtended as u8,
    IncLabel(u7) = BytecodeTag::IncLabel as u8,
    IncExtended(ExtendedArgKind) = BytecodeTag::IncExtended as u8,
    DecLabel(u7) = BytecodeTag::DecLabel as u8,
    DecExtended(ExtendedArgKind) = BytecodeTag::DecExtended as u8,
    BookData = BytecodeTag::BookData as u8,
    BookBool(bool) = BytecodeTag::BookBool as u8,
    BookChar(asciichar) = BytecodeTag::BookChar as u8,
    BookU7(u7) = BytecodeTag::BookU7 as u8,
    BookI7(i7) = BytecodeTag::BookI7 as u8,
    BookWord(WordArgKind) = BytecodeTag::BookWord as u8,
    BookLabel(u7) = BytecodeTag::BookLabel as u8,
    BookExtended(ExtendedArgKind) = BytecodeTag::BookExtended as u8,
    BookNotData = BytecodeTag::BookNotData as u8,
    BookNotBool(bool) = BytecodeTag::BookNotBool as u8,
    BookNotChar(asciichar) = BytecodeTag::BookNotChar as u8,
    BookNotU7(u7) = BytecodeTag::BookNotU7 as u8,
    BookNotI7(i7) = BytecodeTag::BookNotI7 as u8,
    BookNotWord(WordArgKind) = BytecodeTag::BookNotWord as u8,
    BookNotLabel(u7) = BytecodeTag::BookNotLabel as u8,
    BookNotExtended(ExtendedArgKind) = BytecodeTag::BookNotExtended as u8,
    BookFlipData = BytecodeTag::BookFlipData as u8,
    BookFlipBool(bool) = BytecodeTag::BookFlipBool as u8,
    BookFlipChar(asciichar) = BytecodeTag::BookFlipChar as u8,
    BookFlipU7(u7) = BytecodeTag::BookFlipU7 as u8,
    BookFlipI7(i7) = BytecodeTag::BookFlipI7 as u8,
    BookFlipWord(WordArgKind) = BytecodeTag::BookFlipWord as u8,
    BookFlipLabel(u7) = BytecodeTag::BookFlipLabel as u8,
    BookFlipExtended(ExtendedArgKind) = BytecodeTag::BookFlipExtended as u8,
    FreeBool(bool) = BytecodeTag::FreeBool as u8,
    FreeChar(asciichar) = BytecodeTag::FreeChar as u8,
    FreeU7(u7) = BytecodeTag::FreeU7 as u8,
    FreeI7(i7) = BytecodeTag::FreeI7 as u8,
    FreeWord(WordArgKind) = BytecodeTag::FreeWord as u8,
    FreeLabel(u7) = BytecodeTag::FreeLabel as u8,
    FreeExtended(ExtendedArgKind) = BytecodeTag::FreeExtended as u8,
    Merge(MergeArgKind) = BytecodeTag::Merge as u8,
    SwapWord(WordArgKind) = BytecodeTag::SwapWord as u8,
    SwapLabel(u7) = BytecodeTag::SwapLabel as u8,
    SwapExtended(ExtendedArgKind) = BytecodeTag::SwapExtended as u8,
    OverbookBool(bool) = BytecodeTag::OverbookBool as u8,
    OverbookChar(asciichar) = BytecodeTag::OverbookChar as u8,
    OverbookU7(u7) = BytecodeTag::OverbookU7 as u8,
    OverbookI7(i7) = BytecodeTag::OverbookI7 as u8,
    OverbookWord(WordArgKind) = BytecodeTag::OverbookWord as u8,
    OverbookLabel(u7) = BytecodeTag::OverbookLabel as u8,
    OverbookExtended(ExtendedArgKind) = BytecodeTag::OverbookExtended as u8,
    UnderbookBool(bool) = BytecodeTag::UnderbookBool as u8,
    UnderbookChar(asciichar) = BytecodeTag::UnderbookChar as u8,
    UnderbookU7(u7) = BytecodeTag::UnderbookU7 as u8,
    UnderbookI7(i7) = BytecodeTag::UnderbookI7 as u8,
    UnderbookWord(WordArgKind) = BytecodeTag::UnderbookWord as u8,
    UnderbookLabel(u7) = BytecodeTag::UnderbookLabel as u8,
    UnderbookExtended(ExtendedArgKind) = BytecodeTag::UnderbookExtended as u8,
    RecurBool(bool) = BytecodeTag::RecurBool as u8,
    RecurChar(asciichar) = BytecodeTag::RecurChar as u8,
    RecurU7(u7) = BytecodeTag::RecurU7 as u8,
    RecurI7(i7) = BytecodeTag::RecurI7 as u8,
    RecurWord(WordArgKind) = BytecodeTag::RecurWord as u8,
    RecurLabel(u7) = BytecodeTag::RecurLabel as u8,
    RecurExtended(ExtendedArgKind) = BytecodeTag::RecurExtended as u8,
    Settle = BytecodeTag::Settle as u8,
    SettleWord(WordArgKind) = BytecodeTag::SettleWord as u8,
    SettleLabel(u7) = BytecodeTag::SettleLabel as u8,
    SettleExtended(ExtendedArgKind) = BytecodeTag::SettleExtended as u8,
    ShiftBool(bool) = BytecodeTag::ShiftBool as u8,
    ShiftChar(asciichar) = BytecodeTag::ShiftChar as u8,
    ShiftU7(u7) = BytecodeTag::ShiftU7 as u8,
    ShiftI7(i7) = BytecodeTag::ShiftI7 as u8,
    ShiftWord(WordArgKind) = BytecodeTag::ShiftWord as u8,
    ShiftLabel(u7) = BytecodeTag::ShiftLabel as u8,
    ShiftExtended(ExtendedArgKind) = BytecodeTag::ShiftExtended as u8,
    ShiftRollBool(bool) = BytecodeTag::ShiftRollBool as u8,
    ShiftRollChar(asciichar) = BytecodeTag::ShiftRollChar as u8,
    ShiftRollU7(u7) = BytecodeTag::ShiftRollU7 as u8,
    ShiftRollI7(i7) = BytecodeTag::ShiftRollI7 as u8,
    ShiftRollWord(WordArgKind) = BytecodeTag::ShiftRollWord as u8,
    ShiftRollLabel(u7) = BytecodeTag::ShiftRollLabel as u8,
    ShiftRollExtended(ExtendedArgKind) = BytecodeTag::ShiftRollExtended as u8,
    CompareBool(bool) = BytecodeTag::CompareBool as u8,
    CompareChar(asciichar) = BytecodeTag::CompareChar as u8,
    CompareU7(u7) = BytecodeTag::CompareU7 as u8,
    CompareI7(i7) = BytecodeTag::CompareI7 as u8,
    CompareWord(WordArgKind) = BytecodeTag::CompareWord as u8,
    CompareLabel(u7) = BytecodeTag::CompareLabel as u8,
    CompareExtended(ExtendedArgKind) = BytecodeTag::CompareExtended as u8,
    Handoff(BranchArgKind) = BytecodeTag::Handoff as u8,
    Consult(BranchArgKind) = BytecodeTag::Consult as u8,
    DispatchSyscall(u7) = BytecodeTag::DispatchSyscall as u8,
    DispatchWord(WordArgKind) = BytecodeTag::DispatchWord as u8,
    DispatchLabel(u7) = BytecodeTag::DispatchLabel as u8,
    DispatchExtended(ExtendedArgKind) = BytecodeTag::DispatchExtended as u8,
    ShelveData = BytecodeTag::ShelveData as u8,
    ShelveBool(bool) = BytecodeTag::ShelveBool as u8,
    ShelveChar(asciichar) = BytecodeTag::ShelveChar as u8,
    ShelveU7(u7) = BytecodeTag::ShelveU7 as u8,
    ShelveI7(i7) = BytecodeTag::ShelveI7 as u8,
    ShelveWord(WordArgKind) = BytecodeTag::ShelveWord as u8,
    ShelveLabel(u7) = BytecodeTag::ShelveLabel as u8,
    ShelveExtended(ExtendedArgKind) = BytecodeTag::ShelveExtended as u8,
    UnshelveData(bool) = BytecodeTag::UnshelveData as u8,
    UnshelveLabel(u7) = BytecodeTag::UnshelveLabel as u8,
    UnshelveExtended(ExtendedArgKind) = BytecodeTag::UnshelveExtended as u8,
    UnshelveAsData = BytecodeTag::UnshelveAsData as u8,
    UnshelveAsWord(WordArgKind) = BytecodeTag::UnshelveAsWord as u8,
    UnshelveAsLabel(u7) = BytecodeTag::UnshelveAsLabel as u8,
    UnshelveAsExtended(ExtendedArgKind) = BytecodeTag::UnshelveAsExtended as u8,
}

/// Kind of payload stored in the program word following an `Extended` opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TryFromPrimitive)]
#[repr(u8)]
pub enum ExtendedArgKind {
    RecordField = 0,
    Label = 1,
}

/// Type of the one-word operand that follows a `Word` opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TryFromPrimitive)]
#[repr(u8)]
pub enum WordArgKind {
    U14,
    I14,
    F14,
    Type,
}

/// Addressing form carried by a handoff or consult opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TryFromPrimitive)]
#[repr(u8)]
pub enum BranchArgKind {
    AlwaysLabel,
    AlwaysRecordField,
    EqualLabel,
    EqualRecordField,
    NotEqualLabel,
    NotEqualRecordField,
    LessLabel,
    LessRecordField,
    GreaterLabel,
    GreaterRecordField,
    LessEqualLabel,
    LessEqualRecordField,
    GreaterEqualLabel,
    GreaterEqualRecordField,
    TrueLabel,
    TrueRecordField,
    FalseLabel,
    FalseRecordField,
    ExprLabel,
    ExprRecordField,
}

impl BranchArgKind {
    pub fn condition(self) -> BranchCondition {
        use BranchArgKind::*;
        match self {
            AlwaysLabel | AlwaysRecordField => BranchCondition::Always,
            EqualLabel | EqualRecordField => BranchCondition::CompareEq,
            NotEqualLabel | NotEqualRecordField => BranchCondition::CompareNe,
            LessLabel | LessRecordField => BranchCondition::CompareLt,
            GreaterLabel | GreaterRecordField => BranchCondition::CompareGt,
            LessEqualLabel | LessEqualRecordField => BranchCondition::CompareLe,
            GreaterEqualLabel | GreaterEqualRecordField => BranchCondition::CompareGe,
            TrueLabel | TrueRecordField => BranchCondition::CompareTrue,
            FalseLabel | FalseRecordField => BranchCondition::CompareFalse,
            ExprLabel | ExprRecordField => BranchCondition::CompareExpr,
        }
    }

    pub fn is_record_field(self) -> bool {
        matches!(self as u8 % 2, 1)
    }
}

/// Number of assigned opcodes.
pub const BYTECODE_OPCODE_COUNT: usize = 110;
const _: () = assert!(BYTECODE_OPCODE_COUNT <= 1 << 8);
const _: [(); 2] = [(); core::mem::size_of::<Bytecode>()];

impl Bytecode {
    /// Read the explicit `repr(u8)` discriminant. The payload types are all
    /// one-byte values, and the size assertion below guarantees this layout.
    pub fn opcode_id(self) -> u14 {
        // SAFETY: `Bytecode` is `repr(u8)`, so its discriminant is the first
        // byte. The value is initialized because `self` is a valid enum.
        unsafe { core::ptr::addr_of!(self).cast::<u8>().read() as u14 }
    }

    /// Return the enum/character argument stored after this opcode, if any.
    pub fn opcode_argument(self) -> Option<u14> {
        self.opcode_has_argument().then(|| {
            // SAFETY: every argument-bearing variant has one initialized
            // `u8`-sized payload immediately after the `repr(u8)` tag.
            unsafe { core::ptr::addr_of!(self).cast::<u8>().add(1).read() as u14 }
        })
    }

    /// Pack the opcode tag and its seven-bit argument into one program word.
    pub fn opcode_word(self) -> u14 {
        let id = self.opcode_id();
        let argument = self.opcode_argument().unwrap_or(0);
        id | (argument << 7)
    }

    pub fn opcode_has_argument(self) -> bool {
        matches!(
            self,
            Self::Halt(_)
                | Self::Return(_)
                | Self::OnLabel(_)
                | Self::OnExtended(_)
                | Self::IncLabel(_)
                | Self::IncExtended(_)
                | Self::DecLabel(_)
                | Self::DecExtended(_)
                | Self::BookBool(_)
                | Self::BookChar(_)
                | Self::BookU7(_)
                | Self::BookI7(_)
                | Self::BookWord(_)
                | Self::BookLabel(_)
                | Self::BookExtended(_)
                | Self::BookNotBool(_)
                | Self::BookNotChar(_)
                | Self::BookNotU7(_)
                | Self::BookNotI7(_)
                | Self::BookNotWord(_)
                | Self::BookNotLabel(_)
                | Self::BookNotExtended(_)
                | Self::BookFlipBool(_)
                | Self::BookFlipChar(_)
                | Self::BookFlipU7(_)
                | Self::BookFlipI7(_)
                | Self::BookFlipWord(_)
                | Self::BookFlipLabel(_)
                | Self::BookFlipExtended(_)
                | Self::FreeBool(_)
                | Self::FreeChar(_)
                | Self::FreeU7(_)
                | Self::FreeI7(_)
                | Self::FreeWord(_)
                | Self::FreeLabel(_)
                | Self::FreeExtended(_)
                | Self::Merge(_)
                | Self::SwapWord(_)
                | Self::SwapLabel(_)
                | Self::SwapExtended(_)
                | Self::OverbookBool(_)
                | Self::OverbookChar(_)
                | Self::OverbookU7(_)
                | Self::OverbookI7(_)
                | Self::OverbookWord(_)
                | Self::OverbookLabel(_)
                | Self::OverbookExtended(_)
                | Self::UnderbookBool(_)
                | Self::UnderbookChar(_)
                | Self::UnderbookU7(_)
                | Self::UnderbookI7(_)
                | Self::UnderbookWord(_)
                | Self::UnderbookLabel(_)
                | Self::UnderbookExtended(_)
                | Self::RecurBool(_)
                | Self::RecurChar(_)
                | Self::RecurU7(_)
                | Self::RecurI7(_)
                | Self::RecurWord(_)
                | Self::RecurLabel(_)
                | Self::RecurExtended(_)
                | Self::SettleWord(_)
                | Self::SettleLabel(_)
                | Self::SettleExtended(_)
                | Self::ShiftBool(_)
                | Self::ShiftChar(_)
                | Self::ShiftU7(_)
                | Self::ShiftI7(_)
                | Self::ShiftWord(_)
                | Self::ShiftLabel(_)
                | Self::ShiftExtended(_)
                | Self::ShiftRollBool(_)
                | Self::ShiftRollChar(_)
                | Self::ShiftRollU7(_)
                | Self::ShiftRollI7(_)
                | Self::ShiftRollWord(_)
                | Self::ShiftRollLabel(_)
                | Self::ShiftRollExtended(_)
                | Self::CompareBool(_)
                | Self::CompareChar(_)
                | Self::CompareU7(_)
                | Self::CompareI7(_)
                | Self::CompareWord(_)
                | Self::CompareLabel(_)
                | Self::CompareExtended(_)
                | Self::Handoff(_)
                | Self::Consult(_)
                | Self::DispatchSyscall(_)
                | Self::DispatchWord(_)
                | Self::DispatchLabel(_)
                | Self::DispatchExtended(_)
                | Self::ShelveBool(_)
                | Self::ShelveChar(_)
                | Self::ShelveU7(_)
                | Self::ShelveI7(_)
                | Self::ShelveWord(_)
                | Self::ShelveLabel(_)
                | Self::ShelveExtended(_)
                | Self::UnshelveData(_)
                | Self::UnshelveLabel(_)
                | Self::UnshelveExtended(_)
                | Self::UnshelveAsWord(_)
                | Self::UnshelveAsLabel(_)
                | Self::UnshelveAsExtended(_)
        )
    }

    /// Rebuild an opcode from its direct u14 ID and optional separate argument.
    pub fn from_opcode_words(id: u14, argument: Option<u14>) -> Option<Self> {
        let bytecode = Self::from_opcode_parts(id, argument)?;
        (bytecode.opcode_has_argument() == argument.is_some()).then_some(bytecode)
    }

    /// Validate and construct an opcode using its payload-free tag.
    fn from_opcode_parts(id: u14, argument: Option<u14>) -> Option<Self> {
        let tag = BytecodeTag::try_from(u8::try_from(id).ok()?).ok()?;
        let value = argument.unwrap_or(0);
        if value > u14::from(u8::MAX) {
            return None;
        }
        let value = value as u8;

        Some(match tag {
            BytecodeTag::Halt => Self::Halt(BranchCondition::try_from(value).ok()?),
            BytecodeTag::Return => Self::Return(BranchCondition::try_from(value).ok()?),
            BytecodeTag::OnLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::OnLabel(value)
            }
            BytecodeTag::OnExtended => Self::OnExtended(ExtendedArgKind::try_from(value).ok()?),
            BytecodeTag::IncLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::IncLabel(value)
            }
            BytecodeTag::IncExtended => Self::IncExtended(ExtendedArgKind::try_from(value).ok()?),
            BytecodeTag::DecLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::DecLabel(value)
            }
            BytecodeTag::DecExtended => Self::DecExtended(ExtendedArgKind::try_from(value).ok()?),
            BytecodeTag::BookData => {
                if value != 0 {
                    return None;
                }
                Self::BookData
            }
            BytecodeTag::BookBool => Self::BookBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::BookChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookChar(value)
            }
            BytecodeTag::BookU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookU7(value)
            }
            BytecodeTag::BookI7 => Self::BookI7(decode_i7(value)),
            BytecodeTag::BookWord => Self::BookWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::BookLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookLabel(value)
            }
            BytecodeTag::BookExtended => Self::BookExtended(ExtendedArgKind::try_from(value).ok()?),
            BytecodeTag::BookNotData => {
                if value != 0 {
                    return None;
                }
                Self::BookNotData
            }
            BytecodeTag::BookNotBool => Self::BookNotBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::BookNotChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookNotChar(value)
            }
            BytecodeTag::BookNotU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookNotU7(value)
            }
            BytecodeTag::BookNotI7 => Self::BookNotI7(decode_i7(value)),
            BytecodeTag::BookNotWord => Self::BookNotWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::BookNotLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookNotLabel(value)
            }
            BytecodeTag::BookNotExtended => {
                Self::BookNotExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::BookFlipData => {
                if value != 0 {
                    return None;
                }
                Self::BookFlipData
            }
            BytecodeTag::BookFlipBool => Self::BookFlipBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::BookFlipChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookFlipChar(value)
            }
            BytecodeTag::BookFlipU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookFlipU7(value)
            }
            BytecodeTag::BookFlipI7 => Self::BookFlipI7(decode_i7(value)),
            BytecodeTag::BookFlipWord => Self::BookFlipWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::BookFlipLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::BookFlipLabel(value)
            }
            BytecodeTag::BookFlipExtended => {
                Self::BookFlipExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::FreeBool => Self::FreeBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::FreeChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::FreeChar(value)
            }
            BytecodeTag::FreeU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::FreeU7(value)
            }
            BytecodeTag::FreeI7 => Self::FreeI7(decode_i7(value)),
            BytecodeTag::FreeWord => Self::FreeWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::FreeLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::FreeLabel(value)
            }
            BytecodeTag::FreeExtended => Self::FreeExtended(ExtendedArgKind::try_from(value).ok()?),
            BytecodeTag::Merge => Self::Merge(MergeArgKind::try_from(value).ok()?),
            BytecodeTag::SwapWord => Self::SwapWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::SwapLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::SwapLabel(value)
            }
            BytecodeTag::SwapExtended => Self::SwapExtended(ExtendedArgKind::try_from(value).ok()?),
            BytecodeTag::OverbookBool => Self::OverbookBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::OverbookChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::OverbookChar(value)
            }
            BytecodeTag::OverbookU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::OverbookU7(value)
            }
            BytecodeTag::OverbookI7 => Self::OverbookI7(decode_i7(value)),
            BytecodeTag::OverbookWord => Self::OverbookWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::OverbookLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::OverbookLabel(value)
            }
            BytecodeTag::OverbookExtended => {
                Self::OverbookExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::UnderbookBool => Self::UnderbookBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::UnderbookChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::UnderbookChar(value)
            }
            BytecodeTag::UnderbookU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::UnderbookU7(value)
            }
            BytecodeTag::UnderbookI7 => Self::UnderbookI7(decode_i7(value)),
            BytecodeTag::UnderbookWord => Self::UnderbookWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::UnderbookLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::UnderbookLabel(value)
            }
            BytecodeTag::UnderbookExtended => {
                Self::UnderbookExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::RecurBool => Self::RecurBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::RecurChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::RecurChar(value)
            }
            BytecodeTag::RecurU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::RecurU7(value)
            }
            BytecodeTag::RecurI7 => Self::RecurI7(decode_i7(value)),
            BytecodeTag::RecurWord => Self::RecurWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::RecurLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::RecurLabel(value)
            }
            BytecodeTag::RecurExtended => {
                Self::RecurExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::Settle => {
                if value != 0 {
                    return None;
                }
                Self::Settle
            }
            BytecodeTag::SettleWord => Self::SettleWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::SettleLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::SettleLabel(value)
            }
            BytecodeTag::SettleExtended => {
                Self::SettleExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::ShiftBool => Self::ShiftBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::ShiftChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShiftChar(value)
            }
            BytecodeTag::ShiftU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShiftU7(value)
            }
            BytecodeTag::ShiftI7 => Self::ShiftI7(decode_i7(value)),
            BytecodeTag::ShiftWord => Self::ShiftWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::ShiftLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShiftLabel(value)
            }
            BytecodeTag::ShiftExtended => {
                Self::ShiftExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::ShiftRollBool => Self::ShiftRollBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::ShiftRollChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShiftRollChar(value)
            }
            BytecodeTag::ShiftRollU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShiftRollU7(value)
            }
            BytecodeTag::ShiftRollI7 => Self::ShiftRollI7(decode_i7(value)),
            BytecodeTag::ShiftRollWord => Self::ShiftRollWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::ShiftRollLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShiftRollLabel(value)
            }
            BytecodeTag::ShiftRollExtended => {
                Self::ShiftRollExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::CompareBool => Self::CompareBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::CompareChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::CompareChar(value)
            }
            BytecodeTag::CompareU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::CompareU7(value)
            }
            BytecodeTag::CompareI7 => Self::CompareI7(decode_i7(value)),
            BytecodeTag::CompareWord => Self::CompareWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::CompareLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::CompareLabel(value)
            }
            BytecodeTag::CompareExtended => {
                Self::CompareExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::Handoff => Self::Handoff(BranchArgKind::try_from(value).ok()?),
            BytecodeTag::Consult => Self::Consult(BranchArgKind::try_from(value).ok()?),
            BytecodeTag::DispatchSyscall => {
                if value > U7_MAX {
                    return None;
                }
                Self::DispatchSyscall(value)
            }
            BytecodeTag::DispatchWord => Self::DispatchWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::DispatchLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::DispatchLabel(value)
            }
            BytecodeTag::DispatchExtended => {
                Self::DispatchExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::ShelveData => {
                if value != 0 {
                    return None;
                }
                Self::ShelveData
            }
            BytecodeTag::ShelveBool => Self::ShelveBool(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::ShelveChar => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShelveChar(value)
            }
            BytecodeTag::ShelveU7 => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShelveU7(value)
            }
            BytecodeTag::ShelveI7 => Self::ShelveI7(decode_i7(value)),
            BytecodeTag::ShelveWord => Self::ShelveWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::ShelveLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::ShelveLabel(value)
            }
            BytecodeTag::ShelveExtended => {
                Self::ShelveExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::UnshelveData => Self::UnshelveData(match value {
                0 => false,
                1 => true,
                _ => return None,
            }),
            BytecodeTag::UnshelveLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::UnshelveLabel(value)
            }
            BytecodeTag::UnshelveExtended => {
                Self::UnshelveExtended(ExtendedArgKind::try_from(value).ok()?)
            }
            BytecodeTag::UnshelveAsData => {
                if value != 0 {
                    return None;
                }
                Self::UnshelveAsData
            }
            BytecodeTag::UnshelveAsWord => Self::UnshelveAsWord(WordArgKind::try_from(value).ok()?),
            BytecodeTag::UnshelveAsLabel => {
                if value > U7_MAX {
                    return None;
                }
                Self::UnshelveAsLabel(value)
            }
            BytecodeTag::UnshelveAsExtended => {
                Self::UnshelveAsExtended(ExtendedArgKind::try_from(value).ok()?)
            }
        })
    }

    /// Decode an opcode tag and argument packed into one program word.
    pub fn from_opcode_word(word: u14) -> Option<Self> {
        if word > nineto5_core::U14_MAX {
            return None;
        }
        let id = word & u14::from(U7_MAX);
        let argument = (word >> 7) & u14::from(U7_MAX);
        Self::from_opcode_parts(id, Some(u14::from(argument)))
    }

    pub fn extended_kind(self) -> Option<ExtendedArgKind> {
        use Bytecode::*;
        match self {
            OnExtended(k)
            | IncExtended(k)
            | DecExtended(k)
            | BookExtended(k)
            | BookNotExtended(k)
            | BookFlipExtended(k)
            | FreeExtended(k)
            | SwapExtended(k)
            | OverbookExtended(k)
            | UnderbookExtended(k)
            | RecurExtended(k)
            | SettleExtended(k)
            | ShiftExtended(k)
            | ShiftRollExtended(k)
            | CompareExtended(k)
            | ShelveExtended(k)
            | UnshelveExtended(k)
            | UnshelveAsExtended(k) => Some(k),
            DispatchExtended(kind) => Some(kind),
            Merge(kind) if kind.is_label() => Some(ExtendedArgKind::Label),
            Merge(kind) if kind.is_record_field() => Some(ExtendedArgKind::RecordField),
            _ if self
                .branch_arg_kind()
                .is_some_and(|kind| !kind.is_record_field()) =>
            {
                Some(ExtendedArgKind::Label)
            }
            _ if self
                .branch_arg_kind()
                .is_some_and(BranchArgKind::is_record_field) =>
            {
                Some(ExtendedArgKind::RecordField)
            }
            _ => None,
        }
    }

    pub fn word_kind(self) -> Option<WordArgKind> {
        use Bytecode::*;
        match self {
            DispatchWord(kind) => Some(kind),
            BookWord(kind) => Some(kind),
            BookNotWord(kind) => Some(kind),
            BookFlipWord(kind) => Some(kind),
            FreeWord(kind) => Some(kind),
            Merge(kind) => kind.word_kind(),
            SwapWord(kind) => Some(kind),
            OverbookWord(kind) => Some(kind),
            UnderbookWord(kind) => Some(kind),
            RecurWord(kind) => Some(kind),
            SettleWord(kind) => Some(kind),
            ShiftWord(kind) => Some(kind),
            ShiftRollWord(kind) => Some(kind),
            CompareWord(kind) => Some(kind),
            ShelveWord(kind) => Some(kind),
            UnshelveAsWord(kind) => Some(kind),
            _ => None,
        }
    }

    pub fn has_operand(self) -> bool {
        matches!(self, Self::DispatchWord(_) | Self::Merge(_))
            || self.extended_kind().is_some()
            || self.word_kind().is_some() && self.small_label_index().is_none()
    }

    /// Return the label index encoded directly in a compact label opcode.
    pub fn small_label_index(self) -> Option<u7> {
        use Bytecode::*;
        match self {
            OnLabel(index)
            | IncLabel(index)
            | DecLabel(index)
            | BookLabel(index)
            | BookNotLabel(index)
            | BookFlipLabel(index)
            | FreeLabel(index)
            | SwapLabel(index)
            | OverbookLabel(index)
            | UnderbookLabel(index)
            | RecurLabel(index)
            | SettleLabel(index)
            | ShiftLabel(index)
            | ShiftRollLabel(index)
            | CompareLabel(index)
            | ShelveLabel(index)
            | UnshelveLabel(index)
            | UnshelveAsLabel(index)
            | DispatchLabel(index) => Some(index),
            Handoff(_) | Consult(_) => None,
            _ => None,
        }
    }

    pub fn branch_arg_kind(self) -> Option<BranchArgKind> {
        use Bytecode::*;
        match self {
            Handoff(argument) | Consult(argument) => Some(argument),
            _ => None,
        }
    }

    /// Convert an immediate-label instruction to its compact opcode form.
    pub fn with_small_label(self, index: u7) -> Option<Self> {
        use Bytecode::*;
        Some(match self {
            OnExtended(ExtendedArgKind::Label) => OnLabel(index),
            IncExtended(ExtendedArgKind::Label) => IncLabel(index),
            DecExtended(ExtendedArgKind::Label) => DecLabel(index),
            BookExtended(ExtendedArgKind::Label) => BookLabel(index),
            BookNotExtended(ExtendedArgKind::Label) => BookNotLabel(index),
            BookFlipExtended(ExtendedArgKind::Label) => BookFlipLabel(index),
            FreeExtended(ExtendedArgKind::Label) => FreeLabel(index),
            SwapExtended(ExtendedArgKind::Label) => SwapLabel(index),
            OverbookExtended(ExtendedArgKind::Label) => OverbookLabel(index),
            UnderbookExtended(ExtendedArgKind::Label) => UnderbookLabel(index),
            RecurExtended(ExtendedArgKind::Label) => RecurLabel(index),
            SettleExtended(ExtendedArgKind::Label) => SettleLabel(index),
            ShiftExtended(ExtendedArgKind::Label) => ShiftLabel(index),
            ShiftRollExtended(ExtendedArgKind::Label) => ShiftRollLabel(index),
            CompareExtended(ExtendedArgKind::Label) => CompareLabel(index),
            ShelveExtended(ExtendedArgKind::Label) => ShelveLabel(index),
            UnshelveExtended(ExtendedArgKind::Label) => UnshelveLabel(index),
            UnshelveAsExtended(ExtendedArgKind::Label) => UnshelveAsLabel(index),
            DispatchLabel(_) => DispatchLabel(index),
            _ => return None,
        })
    }

    pub fn has_branch_expression(self) -> bool {
        match self {
            Self::Handoff(_) | Self::Consult(_)
                if self
                    .branch_arg_kind()
                    .is_some_and(|kind| kind.condition() == BranchCondition::CompareExpr) =>
            {
                true
            }
            Self::Halt(condition) | Self::Return(condition)
                if condition == BranchCondition::CompareExpr
                    || condition.expression_parts().is_some() =>
            {
                true
            }
            _ => false,
        }
    }

    pub fn branch_condition(self) -> Option<BranchCondition> {
        use Bytecode::*;
        match self {
            Halt(condition) | Return(condition) => Some(condition),
            _ => None,
        }
    }

    pub fn is_halt(self) -> bool {
        matches!(self, Self::Halt(_))
    }

    pub fn branch_info(self) -> Option<(BranchCondition, bool)> {
        if let Self::Handoff(kind) = self {
            return Some((kind.condition(), false));
        }
        if let Self::Consult(kind) = self {
            return Some((kind.condition(), true));
        }
        None
    }
}

impl Default for Bytecode {
    fn default() -> Self {
        Self::Halt(BranchCondition::Always)
    }
}

#[cfg(test)]
mod label_base_tests {
    use super::{Bytecode, LabelBase};

    #[test]
    fn label_base_stores_the_full_index_without_mode_flags() {
        assert_eq!(core::mem::size_of::<LabelBase>(), 2);
        assert_eq!(core::mem::align_of::<LabelBase>(), 1);
        assert_eq!(core::mem::size_of::<Bytecode>(), 2);
        for bits in 0..=u16::MAX {
            let base = LabelBase::new(bits);
            assert_eq!(base.get(), bits);
        }
    }

    #[test]
    fn opcode_tag_and_argument_round_trip_in_one_u14_word() {
        for opcode in [
            Bytecode::Halt(super::BranchCondition::Always),
            Bytecode::OnLabel(2),
            Bytecode::ShelveWord(super::WordArgKind::U14),
            Bytecode::DispatchSyscall(39),
            Bytecode::BookData,
        ] {
            let word = opcode.opcode_word();
            assert!(word <= nineto5_core::U14_MAX);
            assert_eq!(Bytecode::from_opcode_word(word), Some(opcode));
        }
    }
}
