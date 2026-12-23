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

    pub fn immediate_kind(self) -> Option<ImmediateArgKind> {
        use ImmediateArgKind as I;
        match self as u8 % 10 {
            0 => Some(I::Char),
            1 => Some(I::U7),
            2 => Some(I::I7),
            3 => Some(I::Bool),
            4 => Some(I::U14),
            5 => Some(I::Type),
            6 => Some(I::I14),
            7 => Some(I::F14),
            8 => Some(I::Label),
            _ => None,
        }
    }

    pub fn is_record_field(self) -> bool {
        self as u8 % 10 == 9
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
    match id {
        0..=5 => Some(2),
        6..=17 => Some(1),
        _ => None,
    }
}

/// Decode a direct branch-expression ID and its operand words, returning the
/// expression and total number of words consumed.
pub fn decode_branch_expression(words: &[u14]) -> Option<(BranchExpression, usize)> {
    use BranchExpression as E;
    let id = *words.first()?;
    let operand = match id {
        0..=5 => {
            let kind = *words.get(1)?;
            let bits = *words.get(2)?;
            let value = match kind {
                0 if bits <= u7::MAX.into() => Numeric::U7(crate::types::U7 { value: bits as u7 }),
                1 if bits <= u7::MAX.into() => Numeric::I7(crate::types::I7 {
                    value: decode_i7(bits as u8),
                }),
                2 => Numeric::U14(crate::types::U14 { value: bits }),
                3 => Numeric::Label(crate::types::Label { value: bits }),
                4 => Numeric::I14(crate::types::I14 {
                    value: decode_i14(bits),
                }),
                5 => Numeric::F14(crate::types::F14 {
                    value: f14::from_bits(bits),
                }),
                6 if bits <= u7::MAX.into() => Numeric::Char(crate::types::Char {
                    value: bits as asciichar,
                }),
                7 if bits <= 1 => Numeric::Bool(crate::types::Bool { value: bits != 0 }),
                _ => return None,
            };
            (Some(value), None)
        }
        6..=17 => (None, Some(LabelBase::new(*words.get(1)?))),
        _ => return None,
    };
    let expression = match id {
        0 => E::Equal(operand.0?),
        1 => E::NotEqual(operand.0?),
        2 => E::Less(operand.0?),
        3 => E::Greater(operand.0?),
        4 => E::LessEqual(operand.0?),
        5 => E::GreaterEqual(operand.0?),
        6 => E::EqualLabel(operand.1?),
        7 => E::NotEqualLabel(operand.1?),
        8 => E::LessLabel(operand.1?),
        9 => E::GreaterLabel(operand.1?),
        10 => E::LessEqualLabel(operand.1?),
        11 => E::GreaterEqualLabel(operand.1?),
        12 => E::EqualRecordField(operand.1?),
        13 => E::NotEqualRecordField(operand.1?),
        14 => E::LessRecordField(operand.1?),
        15 => E::GreaterRecordField(operand.1?),
        16 => E::LessEqualRecordField(operand.1?),
        17 => E::GreaterEqualRecordField(operand.1?),
        _ => return None,
    };
    Some((expression, if id <= 5 { 3 } else { 2 }))
}

/// Program opcode. Its ID and any small enum/character argument are packed into
/// one u14 program word; the in-memory representation is exactly two bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Bytecode {
    Halt(BranchCondition) = 0,
    Return(BranchCondition) = 1,
    OnImmediate(ImmediateArgKind) = 2,
    OnLabel(u7) = 3,
    OnExtended(ExtendedArgKind) = 4,
    IncImmediate(ImmediateArgKind) = 5,
    IncLabel(u7) = 6,
    IncExtended(ExtendedArgKind) = 7,
    DecImmediate(ImmediateArgKind) = 8,
    DecLabel(u7) = 9,
    DecExtended(ExtendedArgKind) = 10,
    BookData = 11,
    BookBool(bool) = 12,
    BookChar(asciichar) = 13,
    BookU7(u7) = 14,
    BookI7(i7) = 15,
    BookImmediate(ImmediateArgKind) = 16,
    BookLabel(u7) = 17,
    BookExtended(ExtendedArgKind) = 18,
    BookNotData = 19,
    BookNotBool(bool) = 20,
    BookNotChar(asciichar) = 21,
    BookNotU7(u7) = 22,
    BookNotI7(i7) = 23,
    BookNotImmediate(ImmediateArgKind) = 24,
    BookNotLabel(u7) = 25,
    BookNotExtended(ExtendedArgKind) = 26,
    BookFlipData = 27,
    BookFlipBool(bool) = 28,
    BookFlipChar(asciichar) = 29,
    BookFlipU7(u7) = 30,
    BookFlipI7(i7) = 31,
    BookFlipImmediate(ImmediateArgKind) = 32,
    BookFlipLabel(u7) = 33,
    BookFlipExtended(ExtendedArgKind) = 34,
    FreeBool(bool) = 35,
    FreeChar(asciichar) = 36,
    FreeU7(u7) = 37,
    FreeI7(i7) = 38,
    FreeImmediate(ImmediateArgKind) = 39,
    FreeLabel(u7) = 40,
    FreeExtended(ExtendedArgKind) = 41,
    Merge(MergeArgKind) = 42,
    SwapImmediate(ImmediateArgKind) = 43,
    SwapLabel(u7) = 44,
    SwapExtended(ExtendedArgKind) = 45,
    OverbookBool(bool) = 46,
    OverbookChar(asciichar) = 47,
    OverbookU7(u7) = 48,
    OverbookI7(i7) = 49,
    OverbookImmediate(ImmediateArgKind) = 50,
    OverbookLabel(u7) = 51,
    OverbookExtended(ExtendedArgKind) = 52,
    UnderbookBool(bool) = 53,
    UnderbookChar(asciichar) = 54,
    UnderbookU7(u7) = 55,
    UnderbookI7(i7) = 56,
    UnderbookImmediate(ImmediateArgKind) = 57,
    UnderbookLabel(u7) = 58,
    UnderbookExtended(ExtendedArgKind) = 59,
    RecurBool(bool) = 60,
    RecurChar(asciichar) = 61,
    RecurU7(u7) = 62,
    RecurI7(i7) = 63,
    RecurImmediate(ImmediateArgKind) = 64,
    RecurLabel(u7) = 65,
    RecurExtended(ExtendedArgKind) = 66,
    Settle = 67,
    SettleImmediate(ImmediateArgKind) = 68,
    SettleLabel(u7) = 69,
    SettleExtended(ExtendedArgKind) = 70,
    ShiftBool(bool) = 71,
    ShiftChar(asciichar) = 72,
    ShiftU7(u7) = 73,
    ShiftI7(i7) = 74,
    ShiftImmediate(ImmediateArgKind) = 75,
    ShiftLabel(u7) = 76,
    ShiftExtended(ExtendedArgKind) = 77,
    ShiftRollBool(bool) = 78,
    ShiftRollChar(asciichar) = 79,
    ShiftRollU7(u7) = 80,
    ShiftRollI7(i7) = 81,
    ShiftRollImmediate(ImmediateArgKind) = 82,
    ShiftRollLabel(u7) = 83,
    ShiftRollExtended(ExtendedArgKind) = 84,
    CompareBool(bool) = 85,
    CompareChar(asciichar) = 86,
    CompareU7(u7) = 87,
    CompareI7(i7) = 88,
    CompareImmediate(ImmediateArgKind) = 89,
    CompareLabel(u7) = 90,
    CompareExtended(ExtendedArgKind) = 91,
    Handoff(BranchArgKind) = 92,
    Consult(BranchArgKind) = 93,
    DispatchSyscall(u7) = 94,
    DispatchImmediate(ImmediateArgKind) = 95,
    DispatchLabel(u7) = 96,
    DispatchExtended(ExtendedArgKind) = 97,
    ShelveData = 98,
    ShelveBool(bool) = 99,
    ShelveChar(asciichar) = 100,
    ShelveU7(u7) = 101,
    ShelveI7(i7) = 102,
    ShelveImmediate(ImmediateArgKind) = 103,
    ShelveLabel(u7) = 104,
    ShelveExtended(ExtendedArgKind) = 105,
    UnshelveData(bool) = 106,
    UnshelveImmediate(ImmediateArgKind) = 107,
    UnshelveLabel(u7) = 108,
    UnshelveExtended(ExtendedArgKind) = 109,
    UnshelveAsData = 110,
    UnshelveAsImmediate(ImmediateArgKind) = 111,
    UnshelveAsLabel(u7) = 112,
    UnshelveAsExtended(ExtendedArgKind) = 113,
}

/// Kind of payload stored in the program word following an `Extended` opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TryFromPrimitive)]
#[repr(u8)]
pub enum ExtendedArgKind {
    RecordField,
}

/// Type of the one-word operand that follows an `Immediate` opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TryFromPrimitive)]
#[repr(u8)]
pub enum ImmediateArgKind {
    U14,
    Type,
    I14,
    F14,
    Label,
    Char,
    U7,
    I7,
    Bool,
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
pub const BYTECODE_OPCODE_COUNT: usize = 114;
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
        Self::opcode_has_argument(self.opcode_id()).then(|| {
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

    pub fn opcode_has_argument(id: u14) -> bool {
        matches!(
            id,
            0 | 1
                | 2
                | 3
                | 4
                | 5
                | 6
                | 7
                | 8
                | 9
                | 10
                | 12
                | 13
                | 14
                | 15
                | 16
                | 17
                | 18
                | 20
                | 21
                | 22
                | 23
                | 24
                | 25
                | 26
                | 28
                | 29
                | 30
                | 31
                | 32
                | 33
                | 34
                | 35
                | 36
                | 37
                | 38
                | 39
                | 40
                | 41
                | 42
                | 43
                | 44
                | 45
                | 46
                | 47
                | 48
                | 49
                | 50
                | 51
                | 52
                | 53
                | 54
                | 55
                | 56
                | 57
                | 58
                | 59
                | 60
                | 61
                | 62
                | 63
                | 64
                | 65
                | 66
                | 68
                | 69
                | 70
                | 71
                | 72
                | 73
                | 74
                | 75
                | 76
                | 77
                | 78
                | 79
                | 80
                | 81
                | 82
                | 83
                | 84
                | 85
                | 86
                | 87
                | 88
                | 89
                | 90
                | 91
                | 92
                | 93
                | 94
                | 95
                | 96
                | 97
                | 99
                | 100
                | 101
                | 102
                | 103
                | 104
                | 105
                | 106
                | 107
                | 108
                | 109
                | 111
                | 112
                | 113
        )
    }

    /// Rebuild an opcode from its direct u14 ID and optional separate argument.
    pub fn from_opcode_words(id: u14, argument: Option<u14>) -> Option<Self> {
        let has_argument = Self::opcode_has_argument(id);
        Self::from_opcode_parts(id, argument, has_argument)
    }

    /// Validate and construct an opcode after the caller has determined
    /// whether this opcode carries an argument.
    fn from_opcode_parts(id: u14, argument: Option<u14>, has_argument: bool) -> Option<Self> {
        let tag = u8::try_from(id).ok()?;
        let value = match (has_argument, argument) {
            (true, Some(value)) if value <= u8::MAX.into() => value as u8,
            (false, None) => 0,
            _ => return None,
        };

        // Validate every encoded payload before constructing the repr(u8)
        // enum. This keeps malformed package data from creating an invalid enum.
        let valid_payload = match tag {
            0 | 1 => BranchCondition::try_from(value).is_ok(),
            2 | 5 | 8 | 16 | 24 | 32 | 39 | 43 | 50 | 57 | 64 | 68 | 75 | 82 | 89 | 95 | 103
            | 107 | 111 => ImmediateArgKind::try_from(value).is_ok(),
            4 | 7 | 10 | 18 | 26 | 34 | 41 | 45 | 52 | 59 | 66 | 70 | 77 | 84 | 91 | 97 | 105
            | 109 | 113 => ExtendedArgKind::try_from(value).is_ok(),
            13 | 21 | 29 | 36 | 47 | 54 | 61 | 72 | 79 | 86 | 100 => value <= 0x7f,
            3 | 6 | 9 | 14 | 17 | 22 | 25 | 30 | 33 | 37 | 40 | 44 | 48 | 51 | 55 | 58 | 62
            | 65 | 69 | 73 | 76 | 80 | 83 | 87 | 90 | 94 | 96 | 101 | 104 | 108 | 112 => {
                value <= U7_MAX
            }
            15 | 23 | 31 | 38 | 49 | 56 | 63 | 74 | 81 | 88 | 102 => value <= 0x7f,
            12 | 20 | 28 | 35 | 46 | 53 | 60 | 71 | 78 | 85 | 99 | 106 => value <= 1,
            92 | 93 => BranchArgKind::try_from(value).is_ok(),
            42 => MergeArgKind::try_from(value).is_ok(),
            11 | 19 | 27 | 67 | 98 | 110 => true,
            _ => return None,
        };
        if !valid_payload {
            return None;
        }

        // SAFETY: Bytecode is repr(u8), all payload fields are one byte, and
        // the tag and argument were validated against the enum's declarations.
        // Its two-byte layout is enforced by the size assertion below.
        Some(unsafe { core::mem::transmute::<[u8; 2], Self>([tag, value]) })
    }

    /// Decode an opcode tag and argument packed into one program word.
    pub fn from_opcode_word(word: u14) -> Option<Self> {
        if word > nineto5_core::U14_MAX {
            return None;
        }
        let id = word & u14::from(U7_MAX);
        let argument = (word >> 7) & u14::from(U7_MAX);
        let has_argument = Self::opcode_has_argument(id);
        let argument = if has_argument {
            Some(u14::from(argument))
        } else if argument == 0 {
            None
        } else {
            return None;
        };
        Self::from_opcode_parts(id, argument, has_argument)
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
            Merge(kind) if kind.is_record_field() => Some(ExtendedArgKind::RecordField),
            _ if self
                .branch_arg_kind()
                .is_some_and(BranchArgKind::is_record_field) =>
            {
                Some(ExtendedArgKind::RecordField)
            }
            _ => None,
        }
    }

    pub fn immediate_kind(self) -> Option<ImmediateArgKind> {
        use Bytecode::*;
        match self {
            OnLabel(_) | IncLabel(_) | DecLabel(_) | BookLabel(_) | BookNotLabel(_)
            | BookFlipLabel(_) | FreeLabel(_) | SwapLabel(_) | OverbookLabel(_)
            | UnderbookLabel(_) | RecurLabel(_) | SettleLabel(_) | ShiftLabel(_)
            | ShiftRollLabel(_) | CompareLabel(_) | ShelveLabel(_) | UnshelveLabel(_)
            | UnshelveAsLabel(_) => Some(ImmediateArgKind::Label),
            OnImmediate(kind) | DispatchImmediate(kind) => Some(kind),
            IncImmediate(kind) => Some(kind),
            DecImmediate(kind) => Some(kind),
            BookImmediate(kind) => Some(kind),
            BookNotImmediate(kind) => Some(kind),
            BookFlipImmediate(kind) => Some(kind),
            FreeImmediate(kind) => Some(kind),
            Merge(kind) => kind.immediate_kind(),
            SwapImmediate(kind) => Some(kind),
            OverbookImmediate(kind) => Some(kind),
            UnderbookImmediate(kind) => Some(kind),
            RecurImmediate(kind) => Some(kind),
            SettleImmediate(kind) => Some(kind),
            ShiftImmediate(kind) => Some(kind),
            ShiftRollImmediate(kind) => Some(kind),
            CompareImmediate(kind) => Some(kind),
            Handoff(_) | Consult(_) => self
                .branch_arg_kind()
                .filter(|kind| !kind.is_record_field())
                .map(|_| ImmediateArgKind::Label),
            ShelveImmediate(kind) => Some(kind),
            UnshelveImmediate(kind) => Some(kind),
            UnshelveAsImmediate(kind) => Some(kind),
            _ => None,
        }
    }

    pub fn has_operand(self) -> bool {
        matches!(self, Self::DispatchImmediate(_) | Self::Merge(_))
            || self.extended_kind().is_some()
            || self.immediate_kind().is_some() && self.small_label_index().is_none()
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
            OnImmediate(ImmediateArgKind::Label) => OnLabel(index),
            IncImmediate(ImmediateArgKind::Label) => IncLabel(index),
            DecImmediate(ImmediateArgKind::Label) => DecLabel(index),
            BookImmediate(ImmediateArgKind::Label) => BookLabel(index),
            BookNotImmediate(ImmediateArgKind::Label) => BookNotLabel(index),
            BookFlipImmediate(ImmediateArgKind::Label) => BookFlipLabel(index),
            FreeImmediate(ImmediateArgKind::Label) => FreeLabel(index),
            SwapImmediate(ImmediateArgKind::Label) => SwapLabel(index),
            OverbookImmediate(ImmediateArgKind::Label) => OverbookLabel(index),
            UnderbookImmediate(ImmediateArgKind::Label) => UnderbookLabel(index),
            RecurImmediate(ImmediateArgKind::Label) => RecurLabel(index),
            SettleImmediate(ImmediateArgKind::Label) => SettleLabel(index),
            ShiftImmediate(ImmediateArgKind::Label) => ShiftLabel(index),
            ShiftRollImmediate(ImmediateArgKind::Label) => ShiftRollLabel(index),
            CompareImmediate(ImmediateArgKind::Label) => CompareLabel(index),
            ShelveImmediate(ImmediateArgKind::Label) => ShelveLabel(index),
            UnshelveImmediate(ImmediateArgKind::Label) => UnshelveLabel(index),
            UnshelveAsImmediate(ImmediateArgKind::Label) => UnshelveAsLabel(index),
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
            Self::Halt(BranchCondition::CompareExpr)
            | Self::Return(BranchCondition::CompareExpr) => true,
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
            Bytecode::ShelveImmediate(super::ImmediateArgKind::U14),
            Bytecode::DispatchSyscall(39),
            Bytecode::BookData,
        ] {
            let word = opcode.opcode_word();
            assert!(word <= nineto5_core::U14_MAX);
            assert_eq!(Bytecode::from_opcode_word(word), Some(opcode));
        }
    }
}
