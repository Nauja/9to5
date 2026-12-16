use nineto5_core::u14;

/// Compile-time type shape used while lowering source types into the type table.
///
/// Arrays and pointers wrap another type instead of spelling out every
/// primitive/array/pointer combination as a separate variant.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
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
    Record(u14),
    /// Host-defined record identified by its stable descriptor tag.
    HostRecord(u14),
    Array(Box<Self>, u14),
    Pointer(Box<Self>),
}

impl TypeExpr {
    pub fn array(element: Self, count: u14) -> Self {
        Self::Array(Box::new(element), count)
    }

    pub fn pointer(target: Self) -> Self {
        Self::Pointer(Box::new(target))
    }

    /// Number of elements when this type is an array.
    pub const fn array_count(&self) -> Option<u14> {
        match self {
            Self::Array(_, count) => Some(*count),
            _ => None,
        }
    }

    /// Element type when this type is an array.
    pub fn array_elem(&self) -> Option<Self> {
        match self {
            Self::Array(element, _) => Some((**element).clone()),
            _ => None,
        }
    }

    /// Target type when this type is a pointer.
    pub fn pointer_target(&self) -> Option<Self> {
        match self {
            Self::Pointer(target) => Some((**target).clone()),
            _ => None,
        }
    }

    /// Pointer type that refers to this value type.
    pub fn pointer_kind(&self) -> Self {
        Self::pointer(self.clone())
    }

    pub const fn is_pointer(&self) -> bool {
        matches!(self, Self::Pointer(_))
    }

    /// Record declaration index represented by this type, including arrays
    /// and pointers to records.
    pub fn record_id(&self) -> Option<u14> {
        match self {
            Self::Record(id) => Some(*id),
            Self::Array(element, _) | Self::Pointer(element) => element.record_id(),
            _ => None,
        }
    }

    /// Number of consecutive calendar cells occupied by a value of this type.
    /// Record sizes are resolved from the compiler's record table.
    pub fn span(&self) -> u14 {
        match self {
            Self::Label | Self::U14 | Self::I14 | Self::F14 | Self::Type | Self::Pointer(_) => 2,
            Self::Bool | Self::Char | Self::U7 | Self::I7 => 1,
            Self::Record(_) | Self::HostRecord(_) => 1,
            Self::Array(element, count) => {
                if element.is_record() {
                    return 1;
                }
                element.span().saturating_mul(*count).max(1)
            }
        }
    }

    /// Scalar/element kind used when reading or writing one value at an
    /// addressed location.
    pub fn value_type(&self) -> Self {
        if self.is_pointer() {
            return Self::U14;
        }
        if let Some(element) = self.array_elem() {
            return element;
        }
        match self {
            Self::Label => Self::U14,
            other => other.clone(),
        }
    }

    /// Day stride for `Base[n]` indexing (wide values advance two cells).
    pub fn stride(&self) -> u14 {
        self.value_type().span()
    }

    pub fn is_signed(&self) -> bool {
        matches!(self.value_type(), Self::I7 | Self::I14)
    }

    /// Bit width of the scalar value represented at an address.
    pub fn width_bits(&self) -> u8 {
        match self.value_type() {
            Self::Label | Self::U14 | Self::I14 | Self::F14 | Self::Type | Self::Pointer(_) => 14,
            Self::Bool
            | Self::Char
            | Self::U7
            | Self::I7
            | Self::Record(_)
            | Self::HostRecord(_) => 7,
            Self::Array(element, _) => element.width_bits(),
        }
    }

    /// Default kind when no label/`on` type is in play.
    pub const fn default_op() -> Self {
        Self::U7
    }

    /// Cast `value` from this type into `dest`, applying width and signedness.
    pub fn cast_to(&self, dest: &Self, value: u32) -> u32 {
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

    /// True for record layouts stored inline, including arrays of records.
    pub fn is_record(&self) -> bool {
        match self {
            Self::Record(_) | Self::HostRecord(_) => true,
            Self::Array(element, _) => element.is_record(),
            _ => false,
        }
    }
}

const fn truncate_bits(value: u32, bits: u8) -> u32 {
    match bits {
        7 => value & 0x7f,
        14 => value & 0x3fff,
        21 => value & 0x1f_ffff,
        28 => value & 0x0fff_ffff,
        _ => value & 0x3fff,
    }
}

fn sign_extend_bits(value: u32, bits: u8) -> i32 {
    let shift = 32 - u32::from(bits);
    ((value << shift) as i32) >> shift
}
