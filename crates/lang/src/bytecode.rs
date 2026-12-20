//! Calendar bytecode: executable instructions stored in calendar slots.

use crate::types::Numeric;
use nineto5_core::{asciichar, decode_i14, decode_i7, f14, u14, u7, U7_MAX};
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
    BookChar(asciichar) = 12,
    BookImmediate(ImmediateArgKind) = 13,
    BookLabel(u7) = 14,
    BookExtended(ExtendedArgKind) = 15,
    BookNotData = 16,
    BookNotChar(asciichar) = 17,
    BookNotImmediate(ImmediateArgKind) = 18,
    BookNotLabel(u7) = 19,
    BookNotExtended(ExtendedArgKind) = 20,
    BookFlipData = 21,
    BookFlipChar(asciichar) = 22,
    BookFlipImmediate(ImmediateArgKind) = 23,
    BookFlipLabel(u7) = 24,
    BookFlipExtended(ExtendedArgKind) = 25,
    FreeChar(asciichar) = 26,
    FreeImmediate(ImmediateArgKind) = 27,
    FreeLabel(u7) = 28,
    FreeExtended(ExtendedArgKind) = 29,
    MergeChar(asciichar) = 30,
    MergeImmediate(ImmediateArgKind) = 31,
    MergeLabel(u7) = 32,
    MergeExtended(ExtendedArgKind) = 33,
    MergeOnlyOrChar(asciichar) = 34,
    MergeOnlyOrImmediate(ImmediateArgKind) = 35,
    MergeOnlyOrLabel(u7) = 36,
    MergeOnlyOrExtended(ExtendedArgKind) = 37,
    MergeOnlyAndChar(asciichar) = 38,
    MergeOnlyAndImmediate(ImmediateArgKind) = 39,
    MergeOnlyAndLabel(u7) = 40,
    MergeOnlyAndExtended(ExtendedArgKind) = 41,
    SwapImmediate(ImmediateArgKind) = 42,
    SwapLabel(u7) = 43,
    SwapExtended(ExtendedArgKind) = 44,
    OverbookChar(asciichar) = 45,
    OverbookImmediate(ImmediateArgKind) = 46,
    OverbookLabel(u7) = 47,
    OverbookExtended(ExtendedArgKind) = 48,
    UnderbookChar(asciichar) = 49,
    UnderbookImmediate(ImmediateArgKind) = 50,
    UnderbookLabel(u7) = 51,
    UnderbookExtended(ExtendedArgKind) = 52,
    RecurChar(asciichar) = 53,
    RecurImmediate(ImmediateArgKind) = 54,
    RecurLabel(u7) = 55,
    RecurExtended(ExtendedArgKind) = 56,
    Settle = 57,
    SettleImmediate(ImmediateArgKind) = 58,
    SettleLabel(u7) = 59,
    SettleExtended(ExtendedArgKind) = 60,
    ShiftChar(asciichar) = 61,
    ShiftImmediate(ImmediateArgKind) = 62,
    ShiftLabel(u7) = 63,
    ShiftExtended(ExtendedArgKind) = 64,
    ShiftRollChar(asciichar) = 65,
    ShiftRollImmediate(ImmediateArgKind) = 66,
    ShiftRollLabel(u7) = 67,
    ShiftRollExtended(ExtendedArgKind) = 68,
    CompareChar(asciichar) = 69,
    CompareImmediate(ImmediateArgKind) = 70,
    CompareLabel(u7) = 71,
    CompareExtended(ExtendedArgKind) = 72,
    Handoff(BranchArgKind) = 73,
    HandoffLabel(u7) = 74,
    HandoffEq(BranchArgKind) = 75,
    HandoffEqLabel(u7) = 76,
    HandoffNe(BranchArgKind) = 77,
    HandoffNeLabel(u7) = 78,
    HandoffLt(BranchArgKind) = 79,
    HandoffLtLabel(u7) = 80,
    HandoffGt(BranchArgKind) = 81,
    HandoffGtLabel(u7) = 82,
    HandoffLe(BranchArgKind) = 83,
    HandoffLeLabel(u7) = 84,
    HandoffGe(BranchArgKind) = 85,
    HandoffGeLabel(u7) = 86,
    HandoffTrue(BranchArgKind) = 87,
    HandoffTrueLabel(u7) = 88,
    HandoffFalse(BranchArgKind) = 89,
    HandoffFalseLabel(u7) = 90,
    HandoffExpr(BranchArgKind) = 91,
    Consult(BranchArgKind) = 92,
    ConsultLabel(u7) = 93,
    ConsultEq(BranchArgKind) = 94,
    ConsultEqLabel(u7) = 95,
    ConsultNe(BranchArgKind) = 96,
    ConsultNeLabel(u7) = 97,
    ConsultLt(BranchArgKind) = 98,
    ConsultLtLabel(u7) = 99,
    ConsultGt(BranchArgKind) = 100,
    ConsultGtLabel(u7) = 101,
    ConsultLe(BranchArgKind) = 102,
    ConsultLeLabel(u7) = 103,
    ConsultGe(BranchArgKind) = 104,
    ConsultGeLabel(u7) = 105,
    ConsultTrue(BranchArgKind) = 106,
    ConsultTrueLabel(u7) = 107,
    ConsultFalse(BranchArgKind) = 108,
    ConsultFalseLabel(u7) = 109,
    ConsultExpr(BranchArgKind) = 110,
    ShelveData = 111,
    ShelveChar(asciichar) = 112,
    ShelveImmediate(ImmediateArgKind) = 113,
    ShelveLabel(u7) = 114,
    ShelveExtended(ExtendedArgKind) = 115,
    UnshelveData(bool) = 116,
    UnshelveImmediate(ImmediateArgKind) = 117,
    UnshelveLabel(u7) = 118,
    UnshelveExtended(ExtendedArgKind) = 119,
    /// Dispatch a statically resolved syscall ID from the following word.
    /// The opcode payload is the number of inline arguments.
    DispatchSyscall(u7) = 120,
    /// Dispatch a raw ID from the following word. Payload is argument count.
    DispatchImmediate(u7) = 121,
    /// Read the syscall ID from the following label operand. Payload is count.
    DispatchLabel(u7) = 122,
    /// Read the syscall ID from the following record-path operand. Payload is count.
    DispatchExtended(u7) = 123,
    UnshelveAsImmediate(ImmediateArgKind) = 124,
    UnshelveAsLabel(u7) = 125,
    UnshelveAsExtended(ExtendedArgKind) = 126,
    /// Unshelve by interpreting the stack payload as the data-pointer type.
    UnshelveAsData = 127,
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
}

/// Addressing form carried by a handoff or consult opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TryFromPrimitive)]
#[repr(u8)]
pub enum BranchArgKind {
    ImmediateLabel,
    ExtendedRecordField,
}

/// Number of assigned opcodes.
pub const BYTECODE_OPCODE_COUNT: usize = 128;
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
            0..=10
                | 12..=15
                | 17..=20
                | 22..=56
                | 58..=110
                | 112..=126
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
            2 | 5 | 8 | 13 | 18 | 23 | 27 | 31 | 35 | 39 | 42 | 46 | 50 | 54 | 58 | 62 | 66
            | 70 | 113 | 117 | 124 => ImmediateArgKind::try_from(value).is_ok(),
            4 | 7 | 10 | 15 | 20 | 25 | 29 | 33 | 37 | 41 | 44 | 48 | 52 | 56 | 60 | 64 | 68
            | 72 | 115 | 119 | 126 => ExtendedArgKind::try_from(value).is_ok(),
            12 | 17 | 22 | 26 | 30 | 34 | 38 | 45 | 49 | 53 | 61 | 65 | 69 | 112 => value <= 0x7f, // Character literal
            73 | 75 | 77 | 79 | 81 | 83 | 85 | 87 | 89 | 91 | 92 | 94 | 96 | 98 | 100 | 102
            | 104 | 106 | 108 | 110 => BranchArgKind::try_from(value).is_ok(),
            74 | 76 | 78 | 80 | 82 | 84 | 86 | 88 | 90 | 93 | 95 | 97 | 99 | 101 | 103 | 105
            | 107 | 109 => value <= U7_MAX,
            116 => value <= 1, // bool
            3
            | 6
            | 9
            | 14
            | 19
            | 24
            | 28
            | 32
            | 36
            | 40
            | 43
            | 47
            | 51
            | 55
            | 59
            | 63
            | 67
            | 71
            | 114
            | 118
            | 125
            | 120..=123 => value <= U7_MAX,
            11 | 16 | 21 | 57 | 111 | 127 => true,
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
            | MergeExtended(k)
            | MergeOnlyOrExtended(k)
            | MergeOnlyAndExtended(k)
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
            DispatchExtended(_) => Some(ExtendedArgKind::RecordField),
            _ if self.branch_arg_kind() == Some(BranchArgKind::ExtendedRecordField) => {
                Some(ExtendedArgKind::RecordField)
            }
            _ => None,
        }
    }

    pub fn immediate_kind(self) -> Option<ImmediateArgKind> {
        use Bytecode::*;
        match self {
            OnLabel(_) | IncLabel(_) | DecLabel(_) | BookLabel(_) | BookNotLabel(_)
            | BookFlipLabel(_) | FreeLabel(_) | MergeLabel(_) | MergeOnlyOrLabel(_)
            | MergeOnlyAndLabel(_) | SwapLabel(_) | OverbookLabel(_) | UnderbookLabel(_)
            | RecurLabel(_) | SettleLabel(_) | ShiftLabel(_) | ShiftRollLabel(_)
            | CompareLabel(_) | ShelveLabel(_) | UnshelveLabel(_) | UnshelveAsLabel(_) => {
                Some(ImmediateArgKind::Label)
            }
            OnImmediate(kind) => Some(kind),
            IncImmediate(kind) => Some(kind),
            DecImmediate(kind) => Some(kind),
            BookImmediate(kind) => Some(kind),
            BookNotImmediate(kind) => Some(kind),
            BookFlipImmediate(kind) => Some(kind),
            FreeImmediate(kind) => Some(kind),
            MergeImmediate(kind) => Some(kind),
            MergeOnlyOrImmediate(kind) => Some(kind),
            MergeOnlyAndImmediate(kind) => Some(kind),
            SwapImmediate(kind) => Some(kind),
            OverbookImmediate(kind) => Some(kind),
            UnderbookImmediate(kind) => Some(kind),
            RecurImmediate(kind) => Some(kind),
            SettleImmediate(kind) => Some(kind),
            ShiftImmediate(kind) => Some(kind),
            ShiftRollImmediate(kind) => Some(kind),
            CompareImmediate(kind) => Some(kind),
            HandoffLabel(_) | HandoffEqLabel(_) | HandoffNeLabel(_) | HandoffLtLabel(_)
            | HandoffGtLabel(_) | HandoffLeLabel(_) | HandoffGeLabel(_) | ConsultLabel(_)
            | ConsultEqLabel(_) | ConsultNeLabel(_) | ConsultLtLabel(_) | ConsultGtLabel(_)
            | ConsultLeLabel(_) | ConsultGeLabel(_) | HandoffTrueLabel(_)
            | HandoffFalseLabel(_) | ConsultTrueLabel(_) | ConsultFalseLabel(_) => {
                Some(ImmediateArgKind::Label)
            }
            Handoff(_) | HandoffEq(_) | HandoffNe(_) | HandoffLt(_) | HandoffGt(_)
            | HandoffLe(_) | HandoffGe(_) | HandoffTrue(_) | HandoffFalse(_) | HandoffExpr(_)
            | Consult(_) | ConsultEq(_) | ConsultNe(_) | ConsultLt(_) | ConsultGt(_)
            | ConsultLe(_) | ConsultGe(_) | ConsultTrue(_) | ConsultFalse(_) | ConsultExpr(_) => {
                match self.branch_arg_kind()? {
                    BranchArgKind::ImmediateLabel => Some(ImmediateArgKind::Label),
                    BranchArgKind::ExtendedRecordField => None,
                }
            }
            ShelveImmediate(kind) => Some(kind),
            UnshelveImmediate(kind) => Some(kind),
            UnshelveAsImmediate(kind) => Some(kind),
            _ => None,
        }
    }

    pub fn has_operand(self) -> bool {
        matches!(
            self,
            Self::DispatchSyscall(_)
                | Self::DispatchImmediate(_)
                | Self::DispatchLabel(_)
                | Self::DispatchExtended(_)
        ) || self.extended_kind().is_some()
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
            | MergeLabel(index)
            | MergeOnlyOrLabel(index)
            | MergeOnlyAndLabel(index)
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
            | UnshelveAsLabel(index) => Some(index),
            HandoffLabel(index)
            | HandoffEqLabel(index)
            | HandoffNeLabel(index)
            | HandoffLtLabel(index)
            | HandoffGtLabel(index)
            | HandoffLeLabel(index)
            | HandoffGeLabel(index)
            | ConsultLabel(index)
            | ConsultEqLabel(index)
            | ConsultNeLabel(index)
            | ConsultLtLabel(index)
            | ConsultGtLabel(index)
            | ConsultLeLabel(index)
            | ConsultGeLabel(index)
            | HandoffTrueLabel(index)
            | HandoffFalseLabel(index)
            | ConsultTrueLabel(index)
            | ConsultFalseLabel(index) => Some(index),
            Handoff(_) | HandoffEq(_) | HandoffNe(_) | HandoffLt(_) | HandoffGt(_)
            | HandoffLe(_) | HandoffGe(_) | HandoffTrue(_) | HandoffFalse(_) | HandoffExpr(_)
            | Consult(_) | ConsultEq(_) | ConsultNe(_) | ConsultLt(_) | ConsultGt(_)
            | ConsultLe(_) | ConsultGe(_) | ConsultTrue(_) | ConsultFalse(_) | ConsultExpr(_) => {
                None
            }
            _ => None,
        }
    }

    pub fn branch_arg_kind(self) -> Option<BranchArgKind> {
        use Bytecode::*;
        match self {
            Handoff(argument)
            | HandoffEq(argument)
            | HandoffNe(argument)
            | HandoffLt(argument)
            | HandoffGt(argument)
            | HandoffLe(argument)
            | HandoffGe(argument)
            | HandoffTrue(argument)
            | HandoffFalse(argument)
            | HandoffExpr(argument)
            | Consult(argument)
            | ConsultEq(argument)
            | ConsultNe(argument)
            | ConsultLt(argument)
            | ConsultGt(argument)
            | ConsultLe(argument)
            | ConsultGe(argument)
            | ConsultTrue(argument)
            | ConsultFalse(argument)
            | ConsultExpr(argument) => Some(argument),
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
            MergeImmediate(ImmediateArgKind::Label) => MergeLabel(index),
            MergeOnlyOrImmediate(ImmediateArgKind::Label) => MergeOnlyOrLabel(index),
            MergeOnlyAndImmediate(ImmediateArgKind::Label) => MergeOnlyAndLabel(index),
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
            _ => return None,
        })
    }

    /// Convert a full direct-label branch to its 7-bit compact opcode form.
    pub fn with_compact_branch_label(self, index: u7) -> Option<Self> {
        use Bytecode::*;
        Some(match self {
            Handoff(_) => HandoffLabel(index),
            HandoffEq(_) => HandoffEqLabel(index),
            HandoffNe(_) => HandoffNeLabel(index),
            HandoffLt(_) => HandoffLtLabel(index),
            HandoffGt(_) => HandoffGtLabel(index),
            HandoffLe(_) => HandoffLeLabel(index),
            HandoffGe(_) => HandoffGeLabel(index),
            HandoffTrue(_) => HandoffTrueLabel(index),
            HandoffFalse(_) => HandoffFalseLabel(index),
            Consult(_) => ConsultLabel(index),
            ConsultEq(_) => ConsultEqLabel(index),
            ConsultNe(_) => ConsultNeLabel(index),
            ConsultLt(_) => ConsultLtLabel(index),
            ConsultGt(_) => ConsultGtLabel(index),
            ConsultLe(_) => ConsultLeLabel(index),
            ConsultGe(_) => ConsultGeLabel(index),
            ConsultTrue(_) => ConsultTrueLabel(index),
            ConsultFalse(_) => ConsultFalseLabel(index),
            _ => return None,
        })
    }

    pub fn has_branch_expression(self) -> bool {
        match self {
            Self::HandoffExpr(_) | Self::ConsultExpr(_)
                if self.small_label_index().is_some()
                    || matches!(
                        self.branch_arg_kind(),
                        Some(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                    ) =>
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
        use BranchCondition::*;
        use Bytecode::*;
        let valid_target = self.small_label_index().is_some()
            || matches!(
                self.branch_arg_kind(),
                Some(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            );
        if !valid_target {
            return None;
        }
        let condition = match self {
            Handoff(_) | Consult(_) | HandoffLabel(_) | ConsultLabel(_) => Always,
            HandoffEq(_) | ConsultEq(_) => CompareEq,
            HandoffNe(_) | ConsultNe(_) => CompareNe,
            HandoffLt(_) | ConsultLt(_) => CompareLt,
            HandoffGt(_) | ConsultGt(_) => CompareGt,
            HandoffLe(_) | ConsultLe(_) => CompareLe,
            HandoffGe(_) | ConsultGe(_) => CompareGe,
            HandoffEqLabel(_) | ConsultEqLabel(_) => CompareEq,
            HandoffNeLabel(_) | ConsultNeLabel(_) => CompareNe,
            HandoffLtLabel(_) | ConsultLtLabel(_) => CompareLt,
            HandoffGtLabel(_) | ConsultGtLabel(_) => CompareGt,
            HandoffLeLabel(_) | ConsultLeLabel(_) => CompareLe,
            HandoffGeLabel(_) | ConsultGeLabel(_) => CompareGe,
            HandoffTrue(_) | ConsultTrue(_) => CompareTrue,
            HandoffFalse(_) | ConsultFalse(_) => CompareFalse,
            HandoffTrueLabel(_) | ConsultTrueLabel(_) => CompareTrue,
            HandoffFalseLabel(_) | ConsultFalseLabel(_) => CompareFalse,
            _ => return None,
        };
        let consult = matches!(
            self,
            Consult(_)
                | ConsultEq(_)
                | ConsultNe(_)
                | ConsultLt(_)
                | ConsultGt(_)
                | ConsultLe(_)
                | ConsultGe(_)
                | ConsultLabel(_)
                | ConsultEqLabel(_)
                | ConsultNeLabel(_)
                | ConsultLtLabel(_)
                | ConsultGtLabel(_)
                | ConsultLeLabel(_)
                | ConsultGeLabel(_)
                | ConsultTrue(_)
                | ConsultFalse(_)
                | ConsultTrueLabel(_)
                | ConsultFalseLabel(_)
        );
        Some((condition, consult))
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
