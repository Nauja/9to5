//! Calendar bytecode: executable instructions stored in calendar slots.

use crate::std::vec::Vec;
use crate::ImmediateValue;
use nineto5_core::{ArenaWord, Char, F14, I14, I7, U14, U7};
use serde::ser::SerializeTuple;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

/// One-byte relational condition used by control-flow instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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
    /// Read a typed condition expression from the next word in the instruction arena.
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
/// This is stored as its own typed arena word, before any record-path steps.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum BranchExpression {
    Equal(ImmediateValue),
    NotEqual(ImmediateValue),
    Less(ImmediateValue),
    Greater(ImmediateValue),
    LessEqual(ImmediateValue),
    GreaterEqual(ImmediateValue),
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
}

/// Label-table index stored in the three-byte instruction operand area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C, packed)]
pub struct LabelBase {
    index: U14,
}

impl LabelBase {
    #[inline]
    pub const fn new(bits: U14) -> Self {
        Self { index: bits }
    }

    #[inline]
    pub const fn from_fields(index: U14) -> Self {
        Self { index }
    }

    #[inline]
    pub const fn get(self) -> U14 {
        self.index
    }

    #[inline]
    pub const fn index(&self) -> U14 {
        self.index
    }

    #[inline]
    pub fn set_index(&mut self, index: U14) {
        self.index = index;
    }
}

impl From<U14> for LabelBase {
    fn from(bits: U14) -> Self {
        Self::new(bits)
    }
}

impl From<LabelBase> for U14 {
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
                formatter.write_str("a label base (U14 index)")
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
    DayValue(U7),
    DayLabel(U7),
}

impl Offset {
    /// Absent / zero day offset.
    pub const ZERO: Self = Self::DayValue(0);
}

/// One operation in the path attached to a long record-field instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum RecordPathStep {
    /// Add a precomputed day offset to the current base address. Payload is U14.
    Offset,
    /// Read a numeric array index from the referenced label, multiply by the
    /// following U14 stride, and add it to the current base address.
    IndexLabel,
    /// Follow a pointer at the current path location.
    Dereference,
    /// Resolve the path to its global day number instead of reading its value.
    /// The following arena word is the type-table index for a pointer to the
    /// resolved value, and this step terminates the path.
    Reference,
    /// Resolve to the declared array length; this also terminates the path.
    Length,
    /// Ends a variable-length record path in the instruction word arena.
    Stop,
}

/// A record-path operation and its optional arena payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordPathItem {
    pub step: RecordPathStep,
    pub operand: Option<U14>,
    /// Element stride paired with `IndexLabel`.
    pub scale: Option<U14>,
    /// Array length paired with `IndexLabel` for runtime bounds checking.
    pub limit: Option<U14>,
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

    pub const fn payload(step: RecordPathStep, operand: U14) -> Self {
        Self {
            step,
            operand: Some(operand),
            scale: None,
            limit: None,
        }
    }

    pub const fn index_label(label_index: U14, stride: U14, length: U14) -> Self {
        Self {
            step: RecordPathStep::IndexLabel,
            operand: Some(label_index),
            scale: Some(stride),
            limit: Some(length),
        }
    }
}

const _: [(); 1] = [(); core::mem::size_of::<RecordPathStep>()];

/// Decode a record-path step stored as its direct arena opcode.
pub fn decode_record_path_step(word: ArenaWord) -> Option<RecordPathStep> {
    match word {
        0 => Some(RecordPathStep::Offset),
        1 => Some(RecordPathStep::IndexLabel),
        2 => Some(RecordPathStep::Dereference),
        3 => Some(RecordPathStep::Reference),
        4 => Some(RecordPathStep::Length),
        5 => Some(RecordPathStep::Stop),
        _ => None,
    }
}

/// Encode a branch expression as a direct expression ID followed by its
/// separately stored operand words.
pub fn encode_branch_expression(value: &BranchExpression) -> Vec<ArenaWord> {
    use BranchExpression as E;
    enum Operand {
        Immediate(ImmediateValue),
        Label(LabelBase),
    }
    let (id, operand) = match *value {
        E::Equal(value) => (0, Operand::Immediate(value)),
        E::NotEqual(value) => (1, Operand::Immediate(value)),
        E::Less(value) => (2, Operand::Immediate(value)),
        E::Greater(value) => (3, Operand::Immediate(value)),
        E::LessEqual(value) => (4, Operand::Immediate(value)),
        E::GreaterEqual(value) => (5, Operand::Immediate(value)),
        E::EqualLabel(value) => (6, Operand::Label(value)),
        E::NotEqualLabel(value) => (7, Operand::Label(value)),
        E::LessLabel(value) => (8, Operand::Label(value)),
        E::GreaterLabel(value) => (9, Operand::Label(value)),
        E::LessEqualLabel(value) => (10, Operand::Label(value)),
        E::GreaterEqualLabel(value) => (11, Operand::Label(value)),
        E::EqualRecordField(value) => (12, Operand::Label(value)),
        E::NotEqualRecordField(value) => (13, Operand::Label(value)),
        E::LessRecordField(value) => (14, Operand::Label(value)),
        E::GreaterRecordField(value) => (15, Operand::Label(value)),
        E::LessEqualRecordField(value) => (16, Operand::Label(value)),
        E::GreaterEqualRecordField(value) => (17, Operand::Label(value)),
    };
    let mut words = Vec::with_capacity(3);
    words.push(id);
    match operand {
        Operand::Immediate(value) => {
            let (kind, bits) = match value {
                ImmediateValue::U7(bits) => (0, ArenaWord::from(bits)),
                ImmediateValue::I7(bits) => (1, ArenaWord::from(bits.bits())),
                ImmediateValue::U14(bits) => (2, bits),
                ImmediateValue::Type(bits) => (3, bits),
                ImmediateValue::I14(bits) => (4, bits.bits()),
                ImmediateValue::F14(bits) => (5, bits.bits()),
                ImmediateValue::Char(bits) => (6, ArenaWord::from(bits)),
            };
            words.push(kind);
            words.push(bits);
        }
        Operand::Label(label) => words.push(label.get()),
    }
    words
}

/// Number of operand words following a direct branch-expression ID.
pub fn branch_expression_operand_words(id: ArenaWord) -> Option<usize> {
    match id {
        0..=5 => Some(2),
        6..=17 => Some(1),
        _ => None,
    }
}

/// Decode a direct branch-expression ID and its operand words, returning the
/// expression and total number of words consumed.
pub fn decode_branch_expression(words: &[ArenaWord]) -> Option<(BranchExpression, usize)> {
    use BranchExpression as E;
    let id = *words.first()?;
    let operand = match id {
        0..=5 => {
            let kind = *words.get(1)?;
            let bits = *words.get(2)?;
            let value = match kind {
                0 if bits <= U7::MAX.into() => ImmediateValue::U7(bits as U7),
                1 if bits <= U7::MAX.into() => ImmediateValue::I7(I7::from_bits(bits as u8)),
                2 => ImmediateValue::U14(bits),
                3 => ImmediateValue::Type(bits),
                4 => ImmediateValue::I14(I14::from_bits(bits)),
                5 => ImmediateValue::F14(F14::from_bits(bits)),
                6 if bits <= U7::MAX.into() => ImmediateValue::Char(bits as Char),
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

/// Arena opcode. Its ID and any small enum/character argument are stored in
/// separate U14 arena words; the in-memory representation is exactly two bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Bytecode {
    Halt(BranchCondition) = 0,
    Return(BranchCondition) = 1,
    OnImmediate(ImmediateArgKind) = 2,
    OnExtended(ExtendedArgKind) = 3,
    IncImmediate(ImmediateArgKind) = 4,
    IncExtended(ExtendedArgKind) = 5,
    DecImmediate(ImmediateArgKind) = 6,
    DecExtended(ExtendedArgKind) = 7,
    BookData = 8,
    BookChar(Char) = 9,
    BookImmediate(ImmediateArgKind) = 10,
    BookExtended(ExtendedArgKind) = 11,
    BookNotData = 12,
    BookNotChar(Char) = 13,
    BookNotImmediate(ImmediateArgKind) = 14,
    BookNotExtended(ExtendedArgKind) = 15,
    BookFlipData = 16,
    BookFlipChar(Char) = 17,
    BookFlipImmediate(ImmediateArgKind) = 18,
    BookFlipExtended(ExtendedArgKind) = 19,
    FreeChar(Char) = 20,
    FreeImmediate(ImmediateArgKind) = 21,
    FreeExtended(ExtendedArgKind) = 22,
    MergeChar(Char) = 23,
    MergeImmediate(ImmediateArgKind) = 24,
    MergeExtended(ExtendedArgKind) = 25,
    MergeOnlyOrChar(Char) = 26,
    MergeOnlyOrImmediate(ImmediateArgKind) = 27,
    MergeOnlyOrExtended(ExtendedArgKind) = 28,
    MergeOnlyAndChar(Char) = 29,
    MergeOnlyAndImmediate(ImmediateArgKind) = 30,
    MergeOnlyAndExtended(ExtendedArgKind) = 31,
    SwapImmediate(ImmediateArgKind) = 32,
    SwapExtended(ExtendedArgKind) = 33,
    OverbookChar(Char) = 34,
    OverbookImmediate(ImmediateArgKind) = 35,
    OverbookExtended(ExtendedArgKind) = 36,
    UnderbookChar(Char) = 37,
    UnderbookImmediate(ImmediateArgKind) = 38,
    UnderbookExtended(ExtendedArgKind) = 39,
    RecurChar(Char) = 40,
    RecurImmediate(ImmediateArgKind) = 41,
    RecurExtended(ExtendedArgKind) = 42,
    Settle = 43,
    SettleImmediate(ImmediateArgKind) = 44,
    SettleExtended(ExtendedArgKind) = 45,
    AllotChar(Char) = 46,
    AllotImmediate(ImmediateArgKind) = 47,
    AllotExtended(ExtendedArgKind) = 48,
    ShiftChar(Char) = 49,
    ShiftImmediate(ImmediateArgKind) = 50,
    ShiftExtended(ExtendedArgKind) = 51,
    ShiftRollChar(Char) = 52,
    ShiftRollImmediate(ImmediateArgKind) = 53,
    ShiftRollExtended(ExtendedArgKind) = 54,
    CompareChar(Char) = 55,
    CompareImmediate(ImmediateArgKind) = 56,
    CompareExtended(ExtendedArgKind) = 57,
    Handoff(BranchArgKind) = 58,
    HandoffEq(BranchArgKind) = 59,
    HandoffNe(BranchArgKind) = 60,
    HandoffLt(BranchArgKind) = 61,
    HandoffGt(BranchArgKind) = 62,
    HandoffLe(BranchArgKind) = 63,
    HandoffGe(BranchArgKind) = 64,
    HandoffTrue(BranchArgKind) = 65,
    HandoffFalse(BranchArgKind) = 66,
    HandoffExpr(BranchArgKind) = 67,
    Consult(BranchArgKind) = 68,
    ConsultEq(BranchArgKind) = 69,
    ConsultNe(BranchArgKind) = 70,
    ConsultLt(BranchArgKind) = 71,
    ConsultGt(BranchArgKind) = 72,
    ConsultLe(BranchArgKind) = 73,
    ConsultGe(BranchArgKind) = 74,
    ConsultTrue(BranchArgKind) = 75,
    ConsultFalse(BranchArgKind) = 76,
    ConsultExpr(BranchArgKind) = 77,
    ShelveData = 78,
    ShelveChar(Char) = 79,
    ShelveImmediate(ImmediateArgKind) = 80,
    ShelveExtended(ExtendedArgKind) = 81,
    UnshelveData(bool) = 82,
    UnshelveImmediate(ImmediateArgKind) = 83,
    UnshelveExtended(ExtendedArgKind) = 84,
    DispatchSyscall(U7) = 85,
    DispatchImmediate(ImmediateArgKind) = 86,
    DispatchExtended(ExtendedArgKind) = 87,
    UnshelveAsImmediate(ImmediateArgKind) = 88,
    UnshelveAsExtended(ExtendedArgKind) = 89,
    /// Unshelve by interpreting the stack payload as the data-pointer type.
    UnshelveAsData = 90,
}

/// Kind of payload stored in the arena word following an `Extended` opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ExtendedArgKind {
    RecordField,
}

/// Type of the one-word operand that follows an `Immediate` opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ImmediateArgKind {
    U14,
    Type,
    I14,
    F14,
    Label,
}

/// Addressing form carried by a handoff or consult opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum BranchArgKind {
    ImmediateU14,
    ImmediateI14,
    ImmediateF14,
    ImmediateLabel,
    ExtendedRecordField,
}

/// Number of assigned opcodes.
pub const BYTECODE_OPCODE_COUNT: usize = 91;
const _: () = assert!(BYTECODE_OPCODE_COUNT <= 1 << 14);
const _: [(); 2] = [(); core::mem::size_of::<Bytecode>()];

impl Bytecode {
    /// Read the explicit `repr(u8)` discriminant. The payload types are all
    /// one-byte values, and the size assertion below guarantees this layout.
    pub fn opcode_id(self) -> ArenaWord {
        // SAFETY: `Bytecode` is `repr(u8)`, so its discriminant is the first
        // byte. The value is initialized because `self` is a valid enum.
        unsafe { core::ptr::addr_of!(self).cast::<u8>().read() as ArenaWord }
    }

    /// Return the enum/character argument stored after this opcode, if any.
    pub fn opcode_argument(self) -> Option<ArenaWord> {
        Self::opcode_has_argument(self.opcode_id()).then(|| {
            // SAFETY: every argument-bearing variant has one initialized
            // `u8`-sized payload immediately after the `repr(u8)` tag.
            unsafe { core::ptr::addr_of!(self).cast::<u8>().add(1).read() as ArenaWord }
        })
    }

    pub fn opcode_has_argument(id: ArenaWord) -> bool {
        matches!(
            id,
            0..=7
                | 9..=11
                | 13..=15
                | 17..=42
                | 44..=77
                | 79..=89
        )
    }

    /// Rebuild an opcode from its direct U14 ID and optional separate argument.
    pub fn from_opcode_words(id: ArenaWord, argument: Option<ArenaWord>) -> Option<Self> {
        let tag = u8::try_from(id).ok()?;
        let has_argument = Self::opcode_has_argument(id);
        let value = match (has_argument, argument) {
            (true, Some(value)) if value <= u8::MAX.into() => value as u8,
            (false, None) => 0,
            _ => return None,
        };

        // Validate every encoded payload before constructing the repr(u8)
        // enum. This keeps malformed package data from creating an invalid enum.
        let valid_payload = match tag {
            0 | 1 => value <= 9, // BranchCondition
            2 | 4 | 6 | 10 | 14 | 18 | 21 | 24 | 27 | 30 | 35 | 38 | 41 | 44 | 47 | 50 | 53
            | 56 | 80 | 83 | 86 | 88 => value <= 4, // ImmediateArgKind
            3 | 5 | 7 | 11 | 15 | 19 | 22 | 25 | 28 | 31 | 33 | 36 | 39 | 42 | 45 | 48 | 51
            | 54 | 57 | 81 | 84 | 87 | 89 => value == 0, // ExtendedArgKind
            9 | 13 | 17 | 20 | 23 | 26 | 29 | 34 | 37 | 40 | 46 | 49 | 52 | 55 | 79 | 85 => {
                value <= 0x7f
            } // Char / syscall ID
            58..=77 => value <= 4, // BranchArgKind
            82 => value <= 1,    // bool
            8 | 12 | 16 | 43 | 78 | 90 => true,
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
            | AllotExtended(k)
            | ShiftExtended(k)
            | ShiftRollExtended(k)
            | CompareExtended(k)
            | ShelveExtended(k)
            | UnshelveExtended(k)
            | UnshelveAsExtended(k)
            | DispatchExtended(k) => Some(k),
            Handoff(BranchArgKind::ExtendedRecordField)
            | HandoffEq(BranchArgKind::ExtendedRecordField)
            | HandoffNe(BranchArgKind::ExtendedRecordField)
            | HandoffLt(BranchArgKind::ExtendedRecordField)
            | HandoffGt(BranchArgKind::ExtendedRecordField)
            | HandoffLe(BranchArgKind::ExtendedRecordField)
            | HandoffGe(BranchArgKind::ExtendedRecordField)
            | HandoffTrue(BranchArgKind::ExtendedRecordField)
            | HandoffFalse(BranchArgKind::ExtendedRecordField)
            | HandoffExpr(BranchArgKind::ExtendedRecordField)
            | Consult(BranchArgKind::ExtendedRecordField)
            | ConsultEq(BranchArgKind::ExtendedRecordField)
            | ConsultNe(BranchArgKind::ExtendedRecordField)
            | ConsultLt(BranchArgKind::ExtendedRecordField)
            | ConsultGt(BranchArgKind::ExtendedRecordField)
            | ConsultLe(BranchArgKind::ExtendedRecordField)
            | ConsultGe(BranchArgKind::ExtendedRecordField)
            | ConsultTrue(BranchArgKind::ExtendedRecordField)
            | ConsultFalse(BranchArgKind::ExtendedRecordField)
            | ConsultExpr(BranchArgKind::ExtendedRecordField) => Some(ExtendedArgKind::RecordField),
            _ => None,
        }
    }

    pub fn immediate_kind(self) -> Option<ImmediateArgKind> {
        use Bytecode::*;
        match self {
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
            AllotImmediate(kind) => Some(kind),
            ShiftImmediate(kind) => Some(kind),
            ShiftRollImmediate(kind) => Some(kind),
            CompareImmediate(kind) => Some(kind),
            Handoff(kind) | HandoffEq(kind) | HandoffNe(kind) | HandoffLt(kind)
            | HandoffGt(kind) | HandoffLe(kind) | HandoffGe(kind) | HandoffTrue(kind)
            | HandoffFalse(kind) | HandoffExpr(kind) | Consult(kind) | ConsultEq(kind)
            | ConsultNe(kind) | ConsultLt(kind) | ConsultGt(kind) | ConsultLe(kind)
            | ConsultGe(kind) | ConsultTrue(kind) | ConsultFalse(kind) | ConsultExpr(kind) => {
                match kind {
                    BranchArgKind::ImmediateU14 => Some(ImmediateArgKind::U14),
                    BranchArgKind::ImmediateI14 => Some(ImmediateArgKind::I14),
                    BranchArgKind::ImmediateF14 => Some(ImmediateArgKind::F14),
                    BranchArgKind::ImmediateLabel => Some(ImmediateArgKind::Label),
                    BranchArgKind::ExtendedRecordField => None,
                }
            }
            ShelveImmediate(kind) => Some(kind),
            UnshelveImmediate(kind) => Some(kind),
            UnshelveAsImmediate(kind) => Some(kind),
            DispatchImmediate(kind) => Some(kind),
            _ => None,
        }
    }

    pub fn has_operand(self) -> bool {
        self.extended_kind().is_some() || self.immediate_kind().is_some()
    }

    pub fn has_branch_expression(self) -> bool {
        match self {
            Self::HandoffExpr(
                BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField,
            )
            | Self::ConsultExpr(
                BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField,
            )
            | Self::Halt(BranchCondition::CompareExpr)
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
        let condition = match self {
            Handoff(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | Consult(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => Always,
            HandoffEq(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | ConsultEq(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => {
                CompareEq
            }
            HandoffNe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | ConsultNe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => {
                CompareNe
            }
            HandoffLt(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | ConsultLt(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => {
                CompareLt
            }
            HandoffGt(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | ConsultGt(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => {
                CompareGt
            }
            HandoffLe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | ConsultLe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => {
                CompareLe
            }
            HandoffGe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | ConsultGe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => {
                CompareGe
            }
            HandoffTrue(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | ConsultTrue(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => {
                CompareTrue
            }
            HandoffFalse(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
            | ConsultFalse(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField) => {
                CompareFalse
            }
            _ => return None,
        };
        let consult = matches!(
            self,
            Consult(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                | ConsultEq(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                | ConsultNe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                | ConsultLt(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                | ConsultGt(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                | ConsultLe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                | ConsultGe(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                | ConsultTrue(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
                | ConsultFalse(BranchArgKind::ImmediateLabel | BranchArgKind::ExtendedRecordField)
        );
        Some((condition, consult))
    }
}

impl Default for Bytecode {
    fn default() -> Self {
        Self::Halt(BranchCondition::Always)
    }
}

/// An instruction and its typed extension data decoded from arena words.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct BytecodeSlot<P = RecordPathItem> {
    pub bytecode: Bytecode,
    #[serde(default)]
    pub operand: Option<U14>,
    #[serde(default)]
    pub branch_expression: Option<BranchExpression>,
    #[serde(default)]
    pub branch_record_path: SmallVec<[P; 4]>,
    #[serde(default)]
    pub branch_record_path_type: Option<U14>,
    #[serde(default)]
    pub extra_args: SmallVec<[P; 4]>,
    #[serde(default)]
    pub extra_args_type: Option<U14>,
}

impl<P> BytecodeSlot<P> {
    pub fn new(bytecode: Bytecode) -> Self {
        Self {
            bytecode,
            operand: None,
            branch_expression: None,
            branch_record_path: SmallVec::new(),
            branch_record_path_type: None,
            extra_args: SmallVec::new(),
            extra_args_type: None,
        }
    }
    pub fn with_operand(mut self, operand: U14) -> Self {
        self.operand = Some(operand);
        self
    }
    pub fn with_branch_expression(mut self, expression: BranchExpression) -> Self {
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

    pub fn has_record_path(&self) -> bool {
        self.bytecode.extended_kind() == Some(ExtendedArgKind::RecordField)
    }

    pub fn label_base(&self) -> Option<LabelBase> {
        (self.bytecode.immediate_kind() == Some(ImmediateArgKind::Label)
            || self.bytecode.extended_kind() == Some(ExtendedArgKind::RecordField))
        .then(|| self.operand.map(LabelBase::from_fields))?
    }

    pub fn immediate_value(&self) -> Option<ImmediateValue> {
        use Bytecode::*;
        let small = match self.bytecode {
            BookChar(v) | BookNotChar(v) | BookFlipChar(v) | FreeChar(v) | MergeChar(v)
            | MergeOnlyOrChar(v) | MergeOnlyAndChar(v) | OverbookChar(v) | UnderbookChar(v)
            | RecurChar(v) | AllotChar(v) | ShiftChar(v) | ShiftRollChar(v) | CompareChar(v)
            | ShelveChar(v) => Some(v),
            _ => None,
        };
        if let Some(value) = small {
            return Some(ImmediateValue::Char(value));
        }
        let raw = self.operand?;
        match self.bytecode.immediate_kind()? {
            ImmediateArgKind::U14 => Some(ImmediateValue::U14(raw)),
            ImmediateArgKind::Type => Some(ImmediateValue::Type(raw)),
            ImmediateArgKind::I14 => Some(ImmediateValue::I14(I14::from_bits(raw))),
            ImmediateArgKind::F14 => Some(ImmediateValue::F14(F14::from_bits(raw))),
            ImmediateArgKind::Label => None,
        }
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
}
