use nineto5_core::{U14, U14_MAX};

/// Compile-time shape used while lowering source types into the type table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TypeExpr {
    #[default]
    Label,
    Bool,
    Char,
    U7,
    I7,
    U14,
    I14,
    F14,
    Type,
    Record(U14),
    ArrayBool(U14),
    ArrayChar(U14),
    ArrayU7(U14),
    ArrayI7(U14),
    ArrayU14(U14),
    ArrayI14(U14),
    ArrayType(U14),
    ArrayRecord(U14, U14),
    BoolPtr,
    CharPtr,
    U7Ptr,
    I7Ptr,
    U14Ptr,
    I14Ptr,
    F14Ptr,
    RecordPtr(U14),
    ArrayBoolPtr(U14),
    ArrayCharPtr(U14),
    ArrayU7Ptr(U14),
    ArrayI7Ptr(U14),
    ArrayU14Ptr(U14),
    ArrayI14Ptr(U14),
    ArrayRecordPtr(U14, U14),
    LabelPtr,
    BoolPtrPtr,
    CharPtrPtr,
    U7PtrPtr,
    I7PtrPtr,
    U14PtrPtr,
    I14PtrPtr,
    F14PtrPtr,
    RecordPtrPtr(U14),
    ArrayBoolPtrPtr(U14),
    ArrayCharPtrPtr(U14),
    ArrayU7PtrPtr(U14),
    ArrayI7PtrPtr(U14),
    ArrayU14PtrPtr(U14),
    ArrayI14PtrPtr(U14),
    ArrayRecordPtrPtr(U14, U14),
    LabelPtrPtr,
    /// Pointer chain deeper than the two legacy inline pointer variants.
    /// `base_code` and metadata describe the non-pointer pointee type.
    PointerChain {
        base_code: u8,
        metadata_a: U14,
        metadata_b: U14,
        depth: U14,
    },
}

impl TypeExpr {
    /// Return the non-pointer base type and pointer depth for a generic chain.
    pub fn pointer_chain_base_depth(self) -> Option<(Self, U14)> {
        let Self::PointerChain {
            base_code,
            metadata_a,
            metadata_b,
            depth,
        } = self
        else {
            return None;
        };
        Some((
            kind_from_metadata(base_code, metadata_a, metadata_b)?,
            depth,
        ))
    }

    pub const fn array_count(self) -> Option<U14> {
        Some(match self {
            Self::ArrayBool(n)
            | Self::ArrayChar(n)
            | Self::ArrayU7(n)
            | Self::ArrayI7(n)
            | Self::ArrayU14(n)
            | Self::ArrayI14(n)
            | Self::ArrayType(n)
            | Self::ArrayBoolPtr(n)
            | Self::ArrayCharPtr(n)
            | Self::ArrayU7Ptr(n)
            | Self::ArrayI7Ptr(n)
            | Self::ArrayU14Ptr(n)
            | Self::ArrayI14Ptr(n) => n,
            Self::ArrayRecord(_, n) | Self::ArrayRecordPtr(_, n) => n,
            _ => return None,
        })
    }

    /// Number of consecutive days occupied by a value of this kind
    /// (empty array → 1).
    pub const fn span(self) -> U14 {
        match self {
            Self::Label => 2,
            Self::ArrayBool(count)
            | Self::ArrayChar(count)
            | Self::ArrayU7(count)
            | Self::ArrayI7(count) => {
                if count == 0 {
                    1
                } else {
                    count
                }
            }
            Self::ArrayU14(count) | Self::ArrayI14(count) | Self::ArrayType(count) => {
                let span = count.saturating_mul(2);
                if span == 0 {
                    1
                } else {
                    span
                }
            }
            Self::Bool | Self::Char | Self::U7 | Self::I7 => 1,
            Self::Record(_) | Self::ArrayRecord(_, _) => 1,
            Self::U14 | Self::I14 => 2,
            Self::F14 => 2,
            Self::Type => 2,
            Self::BoolPtr
            | Self::CharPtr
            | Self::U7Ptr
            | Self::I7Ptr
            | Self::U14Ptr
            | Self::I14Ptr
            | Self::F14Ptr
            | Self::ArrayU7Ptr(_)
            | Self::ArrayI7Ptr(_)
            | Self::ArrayU14Ptr(_)
            | Self::ArrayI14Ptr(_)
            | Self::RecordPtr(_)
            | Self::ArrayRecordPtr(_, _)
            | Self::ArrayCharPtr(_)
            | Self::ArrayBoolPtr(_)
            | Self::BoolPtrPtr
            | Self::CharPtrPtr
            | Self::U7PtrPtr
            | Self::I7PtrPtr
            | Self::U14PtrPtr
            | Self::I14PtrPtr
            | Self::F14PtrPtr
            | Self::ArrayU7PtrPtr(_)
            | Self::ArrayI7PtrPtr(_)
            | Self::ArrayU14PtrPtr(_)
            | Self::ArrayI14PtrPtr(_)
            | Self::RecordPtrPtr(_)
            | Self::ArrayRecordPtrPtr(_, _)
            | Self::ArrayCharPtrPtr(_)
            | Self::ArrayBoolPtrPtr(_)
            | Self::LabelPtrPtr
            | Self::PointerChain { .. }
            | Self::LabelPtr => 2,
        }
    }

    /// Element kind for an array label (`None` when this is not an array).
    pub const fn array_elem(self) -> Option<Self> {
        match self {
            Self::ArrayBool(_) => Some(Self::Bool),
            Self::ArrayU7(_) => Some(Self::U7),
            Self::ArrayChar(_) => Some(Self::Char),
            Self::ArrayI7(_) => Some(Self::I7),
            Self::ArrayU14(_) => Some(Self::U14),
            Self::ArrayI14(_) => Some(Self::I14),
            Self::ArrayType(_) => Some(Self::Type),
            Self::ArrayRecord(id, _) => Some(Self::Record(id)),
            _ => None,
        }
    }

    /// Scalar/element kind used when reading or writing one value at a resolved address.
    pub const fn value_type(self) -> Self {
        if self.is_pointer() {
            return Self::U14;
        }
        match self.array_elem() {
            Some(elem) => elem,
            None => match self {
                Self::Label => Self::U14,
                other => other,
            },
        }
    }

    /// Day stride for `Base[n]` indexing (two-cell values advance two days).
    pub const fn stride(self) -> U14 {
        self.value_type().span()
    }

    pub const fn is_pointer(self) -> bool {
        matches!(
            self,
            Self::BoolPtr
                | Self::CharPtr
                | Self::U7Ptr
                | Self::I7Ptr
                | Self::U14Ptr
                | Self::I14Ptr
                | Self::F14Ptr
                | Self::ArrayU7Ptr(_)
                | Self::ArrayI7Ptr(_)
                | Self::ArrayU14Ptr(_)
                | Self::ArrayI14Ptr(_)
                | Self::RecordPtr(_)
                | Self::ArrayRecordPtr(_, _)
                | Self::ArrayCharPtr(_)
                | Self::ArrayBoolPtr(_)
                | Self::LabelPtr
                | Self::BoolPtrPtr
                | Self::CharPtrPtr
                | Self::U7PtrPtr
                | Self::I7PtrPtr
                | Self::U14PtrPtr
                | Self::I14PtrPtr
                | Self::F14PtrPtr
                | Self::RecordPtrPtr(_)
                | Self::ArrayBoolPtrPtr(_)
                | Self::ArrayCharPtrPtr(_)
                | Self::ArrayU7PtrPtr(_)
                | Self::ArrayI7PtrPtr(_)
                | Self::ArrayU14PtrPtr(_)
                | Self::ArrayI14PtrPtr(_)
                | Self::ArrayRecordPtrPtr(_, _)
                | Self::LabelPtrPtr
                | Self::PointerChain { .. }
        )
    }

    /// The declared value kind reached after following this pointer.
    pub fn pointer_target(self) -> Option<Self> {
        if let Self::PointerChain {
            base_code,
            metadata_a,
            metadata_b,
            depth,
        } = self
        {
            if depth == 0 {
                return None;
            }
            return pointer_kind_at_depth(base_code, metadata_a, metadata_b, depth - 1);
        }
        Some(match self {
            Self::BoolPtr => Self::Bool,
            Self::CharPtr => Self::Char,
            Self::U7Ptr => Self::U7,
            Self::I7Ptr => Self::I7,
            Self::U14Ptr => Self::U14,
            Self::I14Ptr => Self::I14,
            Self::F14Ptr => Self::F14,
            Self::ArrayCharPtr(span) => Self::ArrayChar(span),
            Self::ArrayBoolPtr(span) => Self::ArrayBool(span),
            Self::ArrayU7Ptr(span) => Self::ArrayU7(span),
            Self::ArrayI7Ptr(span) => Self::ArrayI7(span),
            Self::ArrayU14Ptr(span) => Self::ArrayU14(span),
            Self::ArrayI14Ptr(span) => Self::ArrayI14(span),
            Self::RecordPtr(id) => Self::Record(id),
            Self::ArrayRecordPtr(id, count) => Self::ArrayRecord(id, count),
            Self::LabelPtr => Self::Label,
            Self::BoolPtrPtr => Self::BoolPtr,
            Self::CharPtrPtr => Self::CharPtr,
            Self::U7PtrPtr => Self::U7Ptr,
            Self::I7PtrPtr => Self::I7Ptr,
            Self::U14PtrPtr => Self::U14Ptr,
            Self::I14PtrPtr => Self::I14Ptr,
            Self::F14PtrPtr => Self::F14Ptr,
            Self::ArrayCharPtrPtr(span) => Self::ArrayCharPtr(span),
            Self::ArrayBoolPtrPtr(span) => Self::ArrayBoolPtr(span),
            Self::ArrayU7PtrPtr(span) => Self::ArrayU7Ptr(span),
            Self::ArrayI7PtrPtr(span) => Self::ArrayI7Ptr(span),
            Self::ArrayU14PtrPtr(span) => Self::ArrayU14Ptr(span),
            Self::ArrayI14PtrPtr(span) => Self::ArrayI14Ptr(span),
            Self::RecordPtrPtr(id) => Self::RecordPtr(id),
            Self::ArrayRecordPtrPtr(id, count) => Self::ArrayRecordPtr(id, count),
            Self::LabelPtrPtr => Self::LabelPtr,
            _ => return None,
        })
    }

    /// Pointer kind that can represent the address of a value of this kind.
    pub fn pointer_kind(self) -> Option<Self> {
        if let Self::PointerChain {
            base_code,
            metadata_a,
            metadata_b,
            depth,
        } = self
        {
            if depth >= U14_MAX {
                return None;
            }
            return Some(Self::PointerChain {
                base_code,
                metadata_a,
                metadata_b,
                depth: depth + 1,
            });
        }
        if is_legacy_double_pointer(self) {
            let (base_code, metadata_a, metadata_b, depth) = pointer_chain_parts(self)?;
            return Some(Self::PointerChain {
                base_code,
                metadata_a,
                metadata_b,
                depth: depth.checked_add(1).filter(|next| *next <= U14_MAX)?,
            });
        }
        if matches!(self, Self::Type | Self::ArrayType(_)) {
            let (base_code, metadata_a, metadata_b, _) = pointer_chain_parts(self)?;
            return Some(Self::PointerChain {
                base_code,
                metadata_a,
                metadata_b,
                depth: 1,
            });
        }
        Some(match self {
            Self::Bool => Self::BoolPtr,
            Self::Char => Self::CharPtr,
            Self::U7 => Self::U7Ptr,
            Self::I7 => Self::I7Ptr,
            Self::U14 => Self::U14Ptr,
            Self::I14 => Self::I14Ptr,
            Self::F14 => Self::F14Ptr,
            Self::ArrayChar(span) => Self::ArrayCharPtr(span),
            Self::ArrayBool(span) => Self::ArrayBoolPtr(span),
            Self::ArrayU7(span) => Self::ArrayU7Ptr(span),
            Self::ArrayI7(span) => Self::ArrayI7Ptr(span),
            Self::ArrayU14(span) => Self::ArrayU14Ptr(span),
            Self::ArrayI14(span) => Self::ArrayI14Ptr(span),
            Self::Record(id) => Self::RecordPtr(id),
            Self::ArrayRecord(id, count) => Self::ArrayRecordPtr(id, count),
            Self::Label => Self::LabelPtr,
            Self::BoolPtr => Self::BoolPtrPtr,
            Self::CharPtr => Self::CharPtrPtr,
            Self::U7Ptr => Self::U7PtrPtr,
            Self::I7Ptr => Self::I7PtrPtr,
            Self::U14Ptr => Self::U14PtrPtr,
            Self::I14Ptr => Self::I14PtrPtr,
            Self::F14Ptr => Self::F14PtrPtr,
            Self::ArrayCharPtr(span) => Self::ArrayCharPtrPtr(span),
            Self::ArrayBoolPtr(span) => Self::ArrayBoolPtrPtr(span),
            Self::ArrayU7Ptr(span) => Self::ArrayU7PtrPtr(span),
            Self::ArrayI7Ptr(span) => Self::ArrayI7PtrPtr(span),
            Self::ArrayU14Ptr(span) => Self::ArrayU14PtrPtr(span),
            Self::ArrayI14Ptr(span) => Self::ArrayI14PtrPtr(span),
            Self::RecordPtr(id) => Self::RecordPtrPtr(id),
            Self::ArrayRecordPtr(id, count) => Self::ArrayRecordPtrPtr(id, count),
            Self::LabelPtr => Self::LabelPtrPtr,
            _ => return None,
        })
    }

    /// True for signed integer kinds (and signed array elements).
    pub const fn is_signed(self) -> bool {
        matches!(self.value_type(), Self::I7 | Self::I14)
    }

    /// Bit width of the value kind (Bool/Char → 7).
    pub const fn width_bits(self) -> u8 {
        match self.value_type() {
            Self::Label | Self::U14 | Self::I14 | Self::F14 | Self::Type => 14,
            Self::Bool | Self::Char | Self::U7 | Self::I7 => 7,
            // Arrays are normalized by value_type(); keep arms exhaustive.
            Self::ArrayU7(_)
            | Self::ArrayI7(_)
            | Self::ArrayU14(_)
            | Self::ArrayI14(_)
            | Self::ArrayChar(_)
            | Self::ArrayBool(_) => 7,
            Self::ArrayType(_) => 14,
            Self::Record(_) | Self::ArrayRecord(_, _) => 7,
            Self::BoolPtr
            | Self::CharPtr
            | Self::U7Ptr
            | Self::I7Ptr
            | Self::U14Ptr
            | Self::I14Ptr
            | Self::F14Ptr
            | Self::ArrayU7Ptr(_)
            | Self::ArrayI7Ptr(_)
            | Self::ArrayU14Ptr(_)
            | Self::ArrayI14Ptr(_)
            | Self::RecordPtr(_)
            | Self::ArrayRecordPtr(_, _)
            | Self::ArrayCharPtr(_)
            | Self::ArrayBoolPtr(_)
            | Self::LabelPtr
            | Self::BoolPtrPtr
            | Self::CharPtrPtr
            | Self::U7PtrPtr
            | Self::I7PtrPtr
            | Self::U14PtrPtr
            | Self::I14PtrPtr
            | Self::F14PtrPtr
            | Self::ArrayU7PtrPtr(_)
            | Self::ArrayI7PtrPtr(_)
            | Self::ArrayU14PtrPtr(_)
            | Self::ArrayI14PtrPtr(_)
            | Self::RecordPtrPtr(_)
            | Self::ArrayRecordPtrPtr(_, _)
            | Self::ArrayCharPtrPtr(_)
            | Self::ArrayBoolPtrPtr(_)
            | Self::LabelPtrPtr
            | Self::PointerChain { .. } => 14,
        }
    }

    /// Default kind when no label/`on` type is in play.
    pub const fn default_op() -> Self {
        Self::U7
    }

    /// Cast `value` from `self` (source) into `dest` bit width / signedness.
    ///
    /// Wider→narrower truncates low bits. Narrower→wider zero-extends (unsigned
    /// source) or sign-extends (signed source). Signedness mismatch reinterprets
    /// bits at the destination width.
    pub fn cast_to(self, dest: Self, value: u32) -> u32 {
        let src = self.value_type();
        let dst = dest.value_type();
        let src_bits = src.width_bits();
        let dst_bits = dst.width_bits();
        let truncated = truncate_bits(value, src_bits);
        let widened = if src.is_signed() {
            sign_extend_bits(truncated, src_bits) as u32
        } else {
            truncated
        };
        truncate_bits(widened, dst_bits)
    }

    /// Stable numeric kind tag for host-facing metadata.
    pub const fn kind_code(self) -> u8 {
        match self {
            Self::PointerChain { .. } => 66,
            Self::Label => 0,
            Self::Bool => 1,
            Self::Char => 2,
            Self::U7 => 3,
            Self::I7 => 4,
            Self::U14 => 5,
            Self::I14 => 6,
            Self::F14 => 11,
            Self::Type => 12,
            Self::ArrayU7(_) => 13,
            Self::ArrayI7(_) => 14,
            Self::ArrayU14(_) => 15,
            Self::ArrayI14(_) => 16,
            Self::Record(_) => 21,
            Self::ArrayRecord(_, _) => 22,
            Self::BoolPtr => 23,
            Self::CharPtr => 24,
            Self::U7Ptr => 25,
            Self::I7Ptr => 26,
            Self::U14Ptr => 27,
            Self::I14Ptr => 28,
            Self::F14Ptr => 33,
            Self::ArrayU7Ptr(_) => 35,
            Self::ArrayI7Ptr(_) => 36,
            Self::ArrayU14Ptr(_) => 37,
            Self::ArrayI14Ptr(_) => 38,
            Self::RecordPtr(_) => 43,
            Self::ArrayRecordPtr(_, _) => 44,
            Self::LabelPtr => 45,
            Self::ArrayChar(_) => 46,
            Self::ArrayCharPtr(_) => 47,
            Self::ArrayBool(_) => 48,
            Self::ArrayBoolPtr(_) => 49,
            Self::ArrayType(_) => 67,
            Self::BoolPtrPtr => 50,
            Self::CharPtrPtr => 51,
            Self::U7PtrPtr => 52,
            Self::I7PtrPtr => 53,
            Self::U14PtrPtr => 54,
            Self::I14PtrPtr => 55,
            Self::F14PtrPtr => 56,
            Self::RecordPtrPtr(_) => 57,
            Self::ArrayBoolPtrPtr(_) => 58,
            Self::ArrayCharPtrPtr(_) => 59,
            Self::ArrayU7PtrPtr(_) => 60,
            Self::ArrayI7PtrPtr(_) => 61,
            Self::ArrayU14PtrPtr(_) => 62,
            Self::ArrayI14PtrPtr(_) => 63,
            Self::ArrayRecordPtrPtr(_, _) => 64,
            Self::LabelPtrPtr => 65,
        }
    }

    /// Rebuild a kind from its stable stack tag and variable payload length.
    /// `length` is the number of seven-bit calendar cells for arrays.
    pub const fn from_kind_code(code: u8, length: U14) -> Option<Self> {
        Some(match code {
            0 => Self::Label,
            1 => Self::Bool,
            2 => Self::Char,
            3 => Self::U7,
            4 => Self::I7,
            5 => Self::U14,
            6 => Self::I14,
            11 => Self::F14,
            12 => Self::Type,
            13 => Self::ArrayU7(length),
            14 => Self::ArrayI7(length),
            15 => Self::ArrayU14(length),
            16 => Self::ArrayI14(length),
            7..=10 | 17..=22 => return None,
            23 => Self::BoolPtr,
            24 => Self::CharPtr,
            25 => Self::U7Ptr,
            26 => Self::I7Ptr,
            27 => Self::U14Ptr,
            28 => Self::I14Ptr,
            33 => Self::F14Ptr,
            35 => Self::ArrayU7Ptr(length),
            36 => Self::ArrayI7Ptr(length),
            37 => Self::ArrayU14Ptr(length),
            38 => Self::ArrayI14Ptr(length),
            43 => Self::RecordPtr(length),
            44 => Self::ArrayRecordPtr(length, 0),
            45 => Self::LabelPtr,
            29..=32 | 39..=42 => return None,
            46 => Self::ArrayChar(length),
            47 => Self::ArrayCharPtr(length),
            48 => Self::ArrayBool(length),
            49 => Self::ArrayBoolPtr(length),
            67 => Self::ArrayType(length),
            50 => Self::BoolPtrPtr,
            51 => Self::CharPtrPtr,
            52 => Self::U7PtrPtr,
            53 => Self::I7PtrPtr,
            54 => Self::U14PtrPtr,
            55 => Self::I14PtrPtr,
            56 => Self::F14PtrPtr,
            57 => Self::RecordPtrPtr(length),
            58 => Self::ArrayBoolPtrPtr(length),
            59 => Self::ArrayCharPtrPtr(length),
            60 => Self::ArrayU7PtrPtr(length),
            61 => Self::ArrayI7PtrPtr(length),
            62 => Self::ArrayU14PtrPtr(length),
            63 => Self::ArrayI14PtrPtr(length),
            64 => Self::ArrayRecordPtrPtr(length, 0),
            65 => Self::LabelPtrPtr,
            _ => return None,
        })
    }

    /// Whether the encoded value stores a following U14 cell length.
    pub const fn has_length_metadata(self) -> bool {
        matches!(
            self,
            Self::ArrayBool(_)
                | Self::ArrayChar(_)
                | Self::ArrayU7(_)
                | Self::ArrayI7(_)
                | Self::ArrayU14(_)
                | Self::ArrayI14(_)
                | Self::ArrayType(_)
        )
    }

    /// Whether encoded pointer values carry target metadata after their address.
    pub const fn has_pointer_metadata(self) -> bool {
        matches!(
            self,
            Self::ArrayBoolPtr(_)
                | Self::ArrayCharPtr(_)
                | Self::ArrayU7Ptr(_)
                | Self::ArrayI7Ptr(_)
                | Self::ArrayU14Ptr(_)
                | Self::ArrayI14Ptr(_)
                | Self::RecordPtr(_)
                | Self::ArrayRecordPtr(_, _)
                | Self::ArrayBoolPtrPtr(_)
                | Self::ArrayCharPtrPtr(_)
                | Self::ArrayU7PtrPtr(_)
                | Self::ArrayI7PtrPtr(_)
                | Self::ArrayU14PtrPtr(_)
                | Self::ArrayI14PtrPtr(_)
                | Self::RecordPtrPtr(_)
                | Self::ArrayRecordPtrPtr(_, _)
                | Self::PointerChain { .. }
        )
    }

    /// True for record layouts stored as inline byte aggregates.
    pub const fn is_record(self) -> bool {
        matches!(self, Self::Record(_) | Self::ArrayRecord(_, _))
    }
}

fn is_legacy_double_pointer(kind: TypeExpr) -> bool {
    matches!(
        kind,
        TypeExpr::BoolPtrPtr
            | TypeExpr::CharPtrPtr
            | TypeExpr::U7PtrPtr
            | TypeExpr::I7PtrPtr
            | TypeExpr::U14PtrPtr
            | TypeExpr::I14PtrPtr
            | TypeExpr::F14PtrPtr
            | TypeExpr::RecordPtrPtr(_)
            | TypeExpr::ArrayBoolPtrPtr(_)
            | TypeExpr::ArrayCharPtrPtr(_)
            | TypeExpr::ArrayU7PtrPtr(_)
            | TypeExpr::ArrayI7PtrPtr(_)
            | TypeExpr::ArrayU14PtrPtr(_)
            | TypeExpr::ArrayI14PtrPtr(_)
            | TypeExpr::ArrayRecordPtrPtr(_, _)
            | TypeExpr::LabelPtrPtr
    )
}

fn base_metadata(kind: TypeExpr) -> Option<(u8, U14, U14)> {
    let (a, b) = match kind {
        TypeExpr::ArrayRecord(type_id, count) => (type_id, count),
        TypeExpr::ArrayBool(count) => (count, 0),
        TypeExpr::ArrayChar(count) => (count, 0),
        TypeExpr::ArrayU7(count) => (count, 0),
        TypeExpr::ArrayI7(count) => (count, 0),
        TypeExpr::ArrayU14(count) => (count, 0),
        TypeExpr::ArrayI14(count) => (count, 0),
        TypeExpr::ArrayType(count) => (count, 0),
        TypeExpr::Record(type_id) => (type_id, 0),
        TypeExpr::Label
        | TypeExpr::Bool
        | TypeExpr::Char
        | TypeExpr::U7
        | TypeExpr::I7
        | TypeExpr::U14
        | TypeExpr::I14
        | TypeExpr::F14
        | TypeExpr::Type => (0, 0),
        _ => return None,
    };
    Some((kind.kind_code(), a, b))
}

fn kind_from_metadata(code: u8, a: U14, b: U14) -> Option<TypeExpr> {
    if code == 22 {
        return Some(TypeExpr::ArrayRecord(a, b));
    }
    TypeExpr::from_kind_code(code, a)
}

fn pointer_kind_at_depth(code: u8, a: U14, b: U14, depth: U14) -> Option<TypeExpr> {
    let mut kind = kind_from_metadata(code, a, b)?;
    for _ in 0..depth {
        kind = kind.pointer_kind()?;
    }
    Some(kind)
}

fn pointer_chain_parts(kind: TypeExpr) -> Option<(u8, U14, U14, U14)> {
    if let TypeExpr::PointerChain {
        base_code,
        metadata_a,
        metadata_b,
        depth,
    } = kind
    {
        return Some((base_code, metadata_a, metadata_b, depth));
    }
    if kind.is_pointer() {
        let target = kind.pointer_target()?;
        let (code, a, b, depth) = pointer_chain_parts(target)?;
        return Some((code, a, b, depth.checked_add(1)?));
    }
    let (code, a, b) = base_metadata(kind)?;
    Some((code, a, b, 0))
}

const fn truncate_bits(value: u32, bits: u8) -> u32 {
    match bits {
        7 => value & 0x7f,
        14 => value & 0x3fff,
        21 => value & 0x1f_ffff,
        28 => value & 0x0fff_ffff,
        _ => 0,
    }
}

fn sign_extend_bits(value: u32, bits: u8) -> i32 {
    let shift = 32 - u32::from(bits);
    ((value << shift) as i32) >> shift
}
