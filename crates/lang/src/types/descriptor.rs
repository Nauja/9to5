use super::{CalendarType, DecodeCalendarValue};
use crate::{u14, u7, CalendarValue, MachineError, Memory, SourceMap};
use core::fmt::Write as FmtWrite;
use num_enum::{IntoPrimitive, TryFromPrimitive};

/// Index of a type in the seven-bit calendar type table.
pub type CalendarTypeIndex = u7;

/// Record-kind value added to tag 11 to form a record's seven-bit tag.
/// `Custom` values are offsets starting at 2; 116 is the largest valid offset
/// because the resulting tag must remain in the seven-bit range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum CalendarRecordType {
    Generic,
    Bcd,
    Custom(u7),
}
impl CalendarRecordType {
    pub const fn value(self) -> u8 {
        match self {
            Self::Generic => 0,
            Self::Bcd => 1,
            Self::Custom(value) => value,
        }
    }
}

/// Seven-bit type tag values stored in each calendar type descriptor.
///
/// Custom record tags have distinct variants so the enum remains one byte and
/// preserves the stable host-assigned numeric tags in the memory image.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    zerocopy::FromZeroes,
    zerocopy::FromBytes,
    IntoPrimitive,
    TryFromPrimitive,
)]
#[repr(u8)]
pub enum CalendarTypeTag {
    Label = 0,
    Bool = 1,
    Char = 2,
    U7 = 3,
    I7 = 4,
    U14 = 5,
    I14 = 6,
    F14 = 7,
    Type = 8,
    Array = 9,
    Pointer = 10,
    GenericRecord = 11,
    Bcd = 12,
    CustomType13 = 13,
    CustomType14 = 14,
    CustomType15 = 15,
    CustomType16 = 16,
    CustomType17 = 17,
    CustomType18 = 18,
    CustomType19 = 19,
    CustomType20 = 20,
    CustomType21 = 21,
    CustomType22 = 22,
    CustomType23 = 23,
    CustomType24 = 24,
    CustomType25 = 25,
    CustomType26 = 26,
    CustomType27 = 27,
    CustomType28 = 28,
    CustomType29 = 29,
    CustomType30 = 30,
    CustomType31 = 31,
    CustomType32 = 32,
    CustomType33 = 33,
    CustomType34 = 34,
    CustomType35 = 35,
    CustomType36 = 36,
    CustomType37 = 37,
    CustomType38 = 38,
    CustomType39 = 39,
    CustomType40 = 40,
    CustomType41 = 41,
    CustomType42 = 42,
    CustomType43 = 43,
    CustomType44 = 44,
    CustomType45 = 45,
    CustomType46 = 46,
    CustomType47 = 47,
    CustomType48 = 48,
    CustomType49 = 49,
    CustomType50 = 50,
    CustomType51 = 51,
    CustomType52 = 52,
    CustomType53 = 53,
    CustomType54 = 54,
    CustomType55 = 55,
    CustomType56 = 56,
    CustomType57 = 57,
    CustomType58 = 58,
    CustomType59 = 59,
    CustomType60 = 60,
    CustomType61 = 61,
    CustomType62 = 62,
    CustomType63 = 63,
    CustomType64 = 64,
    CustomType65 = 65,
    CustomType66 = 66,
    CustomType67 = 67,
    CustomType68 = 68,
    CustomType69 = 69,
    CustomType70 = 70,
    CustomType71 = 71,
    CustomType72 = 72,
    CustomType73 = 73,
    CustomType74 = 74,
    CustomType75 = 75,
    CustomType76 = 76,
    CustomType77 = 77,
    CustomType78 = 78,
    CustomType79 = 79,
    CustomType80 = 80,
    CustomType81 = 81,
    CustomType82 = 82,
    CustomType83 = 83,
    CustomType84 = 84,
    CustomType85 = 85,
    CustomType86 = 86,
    CustomType87 = 87,
    CustomType88 = 88,
    CustomType89 = 89,
    CustomType90 = 90,
    CustomType91 = 91,
    CustomType92 = 92,
    CustomType93 = 93,
    CustomType94 = 94,
    CustomType95 = 95,
    CustomType96 = 96,
    CustomType97 = 97,
    CustomType98 = 98,
    CustomType99 = 99,
    CustomType100 = 100,
    CustomType101 = 101,
    CustomType102 = 102,
    CustomType103 = 103,
    CustomType104 = 104,
    CustomType105 = 105,
    CustomType106 = 106,
    CustomType107 = 107,
    CustomType108 = 108,
    CustomType109 = 109,
    CustomType110 = 110,
    CustomType111 = 111,
    CustomType112 = 112,
    CustomType113 = 113,
    CustomType114 = 114,
    CustomType115 = 115,
    CustomType116 = 116,
    CustomType117 = 117,
    CustomType118 = 118,
    CustomType119 = 119,
    CustomType120 = 120,
    CustomType121 = 121,
    CustomType122 = 122,
    CustomType123 = 123,
    CustomType124 = 124,
    CustomType125 = 125,
    CustomType126 = 126,
    CustomType127 = 127,
    Invalid128 = 128,
    Invalid129 = 129,
    Invalid130 = 130,
    Invalid131 = 131,
    Invalid132 = 132,
    Invalid133 = 133,
    Invalid134 = 134,
    Invalid135 = 135,
    Invalid136 = 136,
    Invalid137 = 137,
    Invalid138 = 138,
    Invalid139 = 139,
    Invalid140 = 140,
    Invalid141 = 141,
    Invalid142 = 142,
    Invalid143 = 143,
    Invalid144 = 144,
    Invalid145 = 145,
    Invalid146 = 146,
    Invalid147 = 147,
    Invalid148 = 148,
    Invalid149 = 149,
    Invalid150 = 150,
    Invalid151 = 151,
    Invalid152 = 152,
    Invalid153 = 153,
    Invalid154 = 154,
    Invalid155 = 155,
    Invalid156 = 156,
    Invalid157 = 157,
    Invalid158 = 158,
    Invalid159 = 159,
    Invalid160 = 160,
    Invalid161 = 161,
    Invalid162 = 162,
    Invalid163 = 163,
    Invalid164 = 164,
    Invalid165 = 165,
    Invalid166 = 166,
    Invalid167 = 167,
    Invalid168 = 168,
    Invalid169 = 169,
    Invalid170 = 170,
    Invalid171 = 171,
    Invalid172 = 172,
    Invalid173 = 173,
    Invalid174 = 174,
    Invalid175 = 175,
    Invalid176 = 176,
    Invalid177 = 177,
    Invalid178 = 178,
    Invalid179 = 179,
    Invalid180 = 180,
    Invalid181 = 181,
    Invalid182 = 182,
    Invalid183 = 183,
    Invalid184 = 184,
    Invalid185 = 185,
    Invalid186 = 186,
    Invalid187 = 187,
    Invalid188 = 188,
    Invalid189 = 189,
    Invalid190 = 190,
    Invalid191 = 191,
    Invalid192 = 192,
    Invalid193 = 193,
    Invalid194 = 194,
    Invalid195 = 195,
    Invalid196 = 196,
    Invalid197 = 197,
    Invalid198 = 198,
    Invalid199 = 199,
    Invalid200 = 200,
    Invalid201 = 201,
    Invalid202 = 202,
    Invalid203 = 203,
    Invalid204 = 204,
    Invalid205 = 205,
    Invalid206 = 206,
    Invalid207 = 207,
    Invalid208 = 208,
    Invalid209 = 209,
    Invalid210 = 210,
    Invalid211 = 211,
    Invalid212 = 212,
    Invalid213 = 213,
    Invalid214 = 214,
    Invalid215 = 215,
    Invalid216 = 216,
    Invalid217 = 217,
    Invalid218 = 218,
    Invalid219 = 219,
    Invalid220 = 220,
    Invalid221 = 221,
    Invalid222 = 222,
    Invalid223 = 223,
    Invalid224 = 224,
    Invalid225 = 225,
    Invalid226 = 226,
    Invalid227 = 227,
    Invalid228 = 228,
    Invalid229 = 229,
    Invalid230 = 230,
    Invalid231 = 231,
    Invalid232 = 232,
    Invalid233 = 233,
    Invalid234 = 234,
    Invalid235 = 235,
    Invalid236 = 236,
    Invalid237 = 237,
    Invalid238 = 238,
    Invalid239 = 239,
    Invalid240 = 240,
    Invalid241 = 241,
    Invalid242 = 242,
    Invalid243 = 243,
    Invalid244 = 244,
    Invalid245 = 245,
    Invalid246 = 246,
    Invalid247 = 247,
    Invalid248 = 248,
    Invalid249 = 249,
    Invalid250 = 250,
    Invalid251 = 251,
    Invalid252 = 252,
    Invalid253 = 253,
    Invalid254 = 254,
    Invalid255 = 255,
}

impl CalendarTypeTag {
    pub const fn from_raw(value: u8) -> Self {
        match value {
            0 => Self::Label,
            1 => Self::Bool,
            2 => Self::Char,
            3 => Self::U7,
            4 => Self::I7,
            5 => Self::U14,
            6 => Self::I14,
            7 => Self::F14,
            8 => Self::Type,
            9 => Self::Array,
            10 => Self::Pointer,
            11 => Self::GenericRecord,
            12 => Self::Bcd,
            13 => Self::CustomType13,
            14 => Self::CustomType14,
            15 => Self::CustomType15,
            16 => Self::CustomType16,
            17 => Self::CustomType17,
            18 => Self::CustomType18,
            19 => Self::CustomType19,
            20 => Self::CustomType20,
            21 => Self::CustomType21,
            22 => Self::CustomType22,
            23 => Self::CustomType23,
            24 => Self::CustomType24,
            25 => Self::CustomType25,
            26 => Self::CustomType26,
            27 => Self::CustomType27,
            28 => Self::CustomType28,
            29 => Self::CustomType29,
            30 => Self::CustomType30,
            31 => Self::CustomType31,
            32 => Self::CustomType32,
            33 => Self::CustomType33,
            34 => Self::CustomType34,
            35 => Self::CustomType35,
            36 => Self::CustomType36,
            37 => Self::CustomType37,
            38 => Self::CustomType38,
            39 => Self::CustomType39,
            40 => Self::CustomType40,
            41 => Self::CustomType41,
            42 => Self::CustomType42,
            43 => Self::CustomType43,
            44 => Self::CustomType44,
            45 => Self::CustomType45,
            46 => Self::CustomType46,
            47 => Self::CustomType47,
            48 => Self::CustomType48,
            49 => Self::CustomType49,
            50 => Self::CustomType50,
            51 => Self::CustomType51,
            52 => Self::CustomType52,
            53 => Self::CustomType53,
            54 => Self::CustomType54,
            55 => Self::CustomType55,
            56 => Self::CustomType56,
            57 => Self::CustomType57,
            58 => Self::CustomType58,
            59 => Self::CustomType59,
            60 => Self::CustomType60,
            61 => Self::CustomType61,
            62 => Self::CustomType62,
            63 => Self::CustomType63,
            64 => Self::CustomType64,
            65 => Self::CustomType65,
            66 => Self::CustomType66,
            67 => Self::CustomType67,
            68 => Self::CustomType68,
            69 => Self::CustomType69,
            70 => Self::CustomType70,
            71 => Self::CustomType71,
            72 => Self::CustomType72,
            73 => Self::CustomType73,
            74 => Self::CustomType74,
            75 => Self::CustomType75,
            76 => Self::CustomType76,
            77 => Self::CustomType77,
            78 => Self::CustomType78,
            79 => Self::CustomType79,
            80 => Self::CustomType80,
            81 => Self::CustomType81,
            82 => Self::CustomType82,
            83 => Self::CustomType83,
            84 => Self::CustomType84,
            85 => Self::CustomType85,
            86 => Self::CustomType86,
            87 => Self::CustomType87,
            88 => Self::CustomType88,
            89 => Self::CustomType89,
            90 => Self::CustomType90,
            91 => Self::CustomType91,
            92 => Self::CustomType92,
            93 => Self::CustomType93,
            94 => Self::CustomType94,
            95 => Self::CustomType95,
            96 => Self::CustomType96,
            97 => Self::CustomType97,
            98 => Self::CustomType98,
            99 => Self::CustomType99,
            100 => Self::CustomType100,
            101 => Self::CustomType101,
            102 => Self::CustomType102,
            103 => Self::CustomType103,
            104 => Self::CustomType104,
            105 => Self::CustomType105,
            106 => Self::CustomType106,
            107 => Self::CustomType107,
            108 => Self::CustomType108,
            109 => Self::CustomType109,
            110 => Self::CustomType110,
            111 => Self::CustomType111,
            112 => Self::CustomType112,
            113 => Self::CustomType113,
            114 => Self::CustomType114,
            115 => Self::CustomType115,
            116 => Self::CustomType116,
            117 => Self::CustomType117,
            118 => Self::CustomType118,
            119 => Self::CustomType119,
            120 => Self::CustomType120,
            121 => Self::CustomType121,
            122 => Self::CustomType122,
            123 => Self::CustomType123,
            124 => Self::CustomType124,
            125 => Self::CustomType125,
            126 => Self::CustomType126,
            127 => Self::CustomType127,
            128 => Self::Invalid128,
            129 => Self::Invalid129,
            130 => Self::Invalid130,
            131 => Self::Invalid131,
            132 => Self::Invalid132,
            133 => Self::Invalid133,
            134 => Self::Invalid134,
            135 => Self::Invalid135,
            136 => Self::Invalid136,
            137 => Self::Invalid137,
            138 => Self::Invalid138,
            139 => Self::Invalid139,
            140 => Self::Invalid140,
            141 => Self::Invalid141,
            142 => Self::Invalid142,
            143 => Self::Invalid143,
            144 => Self::Invalid144,
            145 => Self::Invalid145,
            146 => Self::Invalid146,
            147 => Self::Invalid147,
            148 => Self::Invalid148,
            149 => Self::Invalid149,
            150 => Self::Invalid150,
            151 => Self::Invalid151,
            152 => Self::Invalid152,
            153 => Self::Invalid153,
            154 => Self::Invalid154,
            155 => Self::Invalid155,
            156 => Self::Invalid156,
            157 => Self::Invalid157,
            158 => Self::Invalid158,
            159 => Self::Invalid159,
            160 => Self::Invalid160,
            161 => Self::Invalid161,
            162 => Self::Invalid162,
            163 => Self::Invalid163,
            164 => Self::Invalid164,
            165 => Self::Invalid165,
            166 => Self::Invalid166,
            167 => Self::Invalid167,
            168 => Self::Invalid168,
            169 => Self::Invalid169,
            170 => Self::Invalid170,
            171 => Self::Invalid171,
            172 => Self::Invalid172,
            173 => Self::Invalid173,
            174 => Self::Invalid174,
            175 => Self::Invalid175,
            176 => Self::Invalid176,
            177 => Self::Invalid177,
            178 => Self::Invalid178,
            179 => Self::Invalid179,
            180 => Self::Invalid180,
            181 => Self::Invalid181,
            182 => Self::Invalid182,
            183 => Self::Invalid183,
            184 => Self::Invalid184,
            185 => Self::Invalid185,
            186 => Self::Invalid186,
            187 => Self::Invalid187,
            188 => Self::Invalid188,
            189 => Self::Invalid189,
            190 => Self::Invalid190,
            191 => Self::Invalid191,
            192 => Self::Invalid192,
            193 => Self::Invalid193,
            194 => Self::Invalid194,
            195 => Self::Invalid195,
            196 => Self::Invalid196,
            197 => Self::Invalid197,
            198 => Self::Invalid198,
            199 => Self::Invalid199,
            200 => Self::Invalid200,
            201 => Self::Invalid201,
            202 => Self::Invalid202,
            203 => Self::Invalid203,
            204 => Self::Invalid204,
            205 => Self::Invalid205,
            206 => Self::Invalid206,
            207 => Self::Invalid207,
            208 => Self::Invalid208,
            209 => Self::Invalid209,
            210 => Self::Invalid210,
            211 => Self::Invalid211,
            212 => Self::Invalid212,
            213 => Self::Invalid213,
            214 => Self::Invalid214,
            215 => Self::Invalid215,
            216 => Self::Invalid216,
            217 => Self::Invalid217,
            218 => Self::Invalid218,
            219 => Self::Invalid219,
            220 => Self::Invalid220,
            221 => Self::Invalid221,
            222 => Self::Invalid222,
            223 => Self::Invalid223,
            224 => Self::Invalid224,
            225 => Self::Invalid225,
            226 => Self::Invalid226,
            227 => Self::Invalid227,
            228 => Self::Invalid228,
            229 => Self::Invalid229,
            230 => Self::Invalid230,
            231 => Self::Invalid231,
            232 => Self::Invalid232,
            233 => Self::Invalid233,
            234 => Self::Invalid234,
            235 => Self::Invalid235,
            236 => Self::Invalid236,
            237 => Self::Invalid237,
            238 => Self::Invalid238,
            239 => Self::Invalid239,
            240 => Self::Invalid240,
            241 => Self::Invalid241,
            242 => Self::Invalid242,
            243 => Self::Invalid243,
            244 => Self::Invalid244,
            245 => Self::Invalid245,
            246 => Self::Invalid246,
            247 => Self::Invalid247,
            248 => Self::Invalid248,
            249 => Self::Invalid249,
            250 => Self::Invalid250,
            251 => Self::Invalid251,
            252 => Self::Invalid252,
            253 => Self::Invalid253,
            254 => Self::Invalid254,
            255 => Self::Invalid255,
        }
    }

    pub const fn raw(self) -> u8 {
        self as u8
    }
}

/// Compact runtime type descriptor. Its C layout is exactly four bytes:
/// tag, payload, and a 14-bit value span.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    zerocopy::FromZeroes,
    zerocopy::FromBytes,
)]
#[repr(C)]
pub struct CalendarTypeDescriptor {
    pub tag: CalendarTypeTag,
    pub payload: u8,
    pub value_span: u14,
}

impl From<CalendarTypeDescriptor> for u14 {
    fn from(descriptor: CalendarTypeDescriptor) -> Self {
        u14::from(descriptor.tag.raw()) | (u14::from(descriptor.payload) << 7)
    }
}

impl From<CalendarTypeDescriptor> for [u14; 2] {
    fn from(descriptor: CalendarTypeDescriptor) -> Self {
        [u14::from(descriptor), descriptor.value_span]
    }
}

const _: [(); 4] = [(); core::mem::size_of::<CalendarTypeDescriptor>()];

#[allow(non_upper_case_globals, non_snake_case)]
impl CalendarTypeDescriptor {
    pub const Empty: Self = Self::new(CalendarTypeTag::CustomType127, 127, 0);
    pub const Label: Self = Self::new(CalendarTypeTag::Label, 0, 2);
    pub const Bool: Self = Self::new(CalendarTypeTag::Bool, 0, 1);
    pub const Char: Self = Self::new(CalendarTypeTag::Char, 0, 1);
    pub const U7: Self = Self::new(CalendarTypeTag::U7, 0, 1);
    pub const I7: Self = Self::new(CalendarTypeTag::I7, 0, 1);
    pub const U14: Self = Self::new(CalendarTypeTag::U14, 0, 2);
    pub const I14: Self = Self::new(CalendarTypeTag::I14, 0, 2);
    pub const F14: Self = Self::new(CalendarTypeTag::F14, 0, 2);
    pub const Type: Self = Self::new(CalendarTypeTag::Type, 0, 2);

    pub const fn Array(element: CalendarTypeIndex, value_span: u14) -> Self {
        Self::new(CalendarTypeTag::Array, element, value_span)
    }
    pub const fn Ptr(target: CalendarTypeIndex) -> Self {
        Self::new(CalendarTypeTag::Pointer, target, 2)
    }
    pub const fn Record(record: CalendarRecordType, value_span: u14) -> Self {
        Self::new(
            CalendarTypeTag::from_raw(11 + record.value()),
            0,
            value_span,
        )
    }
    const fn new(tag: CalendarTypeTag, payload: u8, value_span: u14) -> Self {
        Self {
            tag,
            payload,
            value_span,
        }
    }

    pub const fn from_words(tag_word: u14, value_span: u14) -> Option<Self> {
        let tag = (tag_word & 0x7f) as u8;
        let payload = ((tag_word >> 7) & 0x7f) as u8;
        if tag > 127 {
            return None;
        }
        if tag == 127 && payload == 127 {
            return Some(Self::Empty);
        }
        let value_span = match tag {
            0 => 2,
            1..=4 => 1,
            5..=8 | 10 => 2,
            _ => value_span,
        };
        Some(Self::new(
            CalendarTypeTag::from_raw(tag),
            payload,
            value_span,
        ))
    }
    pub const fn from_word(word: u14) -> Option<Self> {
        Self::from_words(word, 0)
    }
    pub const fn width_bits(self) -> Option<u8> {
        match self.tag {
            CalendarTypeTag::Label
            | CalendarTypeTag::U14
            | CalendarTypeTag::I14
            | CalendarTypeTag::F14
            | CalendarTypeTag::Type
            | CalendarTypeTag::Pointer => Some(14),
            CalendarTypeTag::Bool
            | CalendarTypeTag::Char
            | CalendarTypeTag::U7
            | CalendarTypeTag::I7 => Some(7),
            _ => None,
        }
    }
    pub fn cast_to(self, destination: Self, value: crate::u14) -> Option<crate::u14> {
        let source_width = self.width_bits()?;
        let destination_width = destination.width_bits()?;
        let source_mask = ((1u16 << source_width) - 1) as crate::u14;
        let destination_mask = ((1u16 << destination_width) - 1) as crate::u14;
        let raw = value & source_mask;
        let extended = if self.is_signed() {
            let sign_bit = 1u16 << (source_width - 1);
            if raw & sign_bit == 0 {
                raw
            } else {
                raw | (crate::U14_MAX & !source_mask)
            }
        } else {
            raw
        };
        Some(extended & destination_mask)
    }
    pub fn descriptor(self) -> Result<Self, MachineError> {
        if matches!(self.record_type(), Some(CalendarRecordType::Custom(value)) if value < 2) {
            Err(MachineError::Runtime)
        } else {
            Ok(self)
        }
    }
}

impl CalendarType for CalendarTypeDescriptor {
    type Value
        = alloc::boxed::Box<dyn CalendarValue>
    where
        Self: Sized;

    fn descriptor(&self) -> &CalendarTypeDescriptor {
        self
    }

    fn tag(&self) -> CalendarTypeTag {
        self.tag
    }

    fn value_span(&self) -> u14 {
        self.value_span
    }

    fn array_element(&self) -> Option<CalendarTypeIndex> {
        if matches!(self.tag, CalendarTypeTag::Array) {
            Some(self.payload)
        } else {
            None
        }
    }

    fn pointer_target(&self) -> Option<CalendarTypeIndex> {
        if matches!(self.tag, CalendarTypeTag::Pointer) {
            Some(self.payload)
        } else {
            None
        }
    }

    fn record_type(&self) -> Option<CalendarRecordType> {
        match self.tag {
            CalendarTypeTag::GenericRecord => Some(CalendarRecordType::Generic),
            CalendarTypeTag::Bcd => Some(CalendarRecordType::Bcd),
            tag if tag.raw() >= 13
                && tag.raw() <= 127
                && !(matches!(tag, CalendarTypeTag::CustomType127) && self.payload == 127) =>
            {
                Some(CalendarRecordType::Custom(tag.raw() - 11))
            }
            _ => None,
        }
    }

    fn is_same_type(&self, memory: &dyn Memory, other: &dyn CalendarType) -> bool {
        fn same_type(
            memory: &dyn Memory,
            left: &CalendarTypeDescriptor,
            right: &CalendarTypeDescriptor,
            depth: usize,
        ) -> bool {
            if left == right {
                return true;
            }
            if depth >= 128 {
                return false;
            }

            match (left.tag, right.tag) {
                (CalendarTypeTag::Array, CalendarTypeTag::Array) => {
                    let (Some(left_index), Some(right_index)) =
                        (left.array_element(), right.array_element())
                    else {
                        return false;
                    };
                    let Ok(left) = memory.get_type(left_index) else {
                        return false;
                    };
                    let Ok(right) = memory.get_type(right_index) else {
                        return false;
                    };
                    same_type(memory, &left, &right, depth + 1)
                }
                (CalendarTypeTag::Pointer, CalendarTypeTag::Pointer) => {
                    let (Some(left_index), Some(right_index)) =
                        (left.pointer_target(), right.pointer_target())
                    else {
                        return false;
                    };
                    let Ok(left) = memory.get_type(left_index) else {
                        return false;
                    };
                    let Ok(right) = memory.get_type(right_index) else {
                        return false;
                    };
                    same_type(memory, &left, &right, depth + 1)
                }
                (left_tag, right_tag)
                    if left_tag == right_tag && left.is_record() && right.is_record() =>
                {
                    left == right
                }
                _ => false,
            }
        }

        same_type(memory, self, other.descriptor(), 0)
    }

    fn is_composite(&self) -> bool {
        self.is_array() || self.is_record()
    }
    fn is_byte(&self) -> bool {
        self.value_span == 1
    }
    fn is_word(&self) -> bool {
        self.value_span == 2
    }
    fn is_bool(&self) -> bool {
        self.tag == CalendarTypeTag::Bool
    }
    fn is_char(&self) -> bool {
        self.tag == CalendarTypeTag::Char
    }
    fn is_type(&self) -> bool {
        self.tag == CalendarTypeTag::Type
    }
    fn is_u7(&self) -> bool {
        self.tag == CalendarTypeTag::U7
    }
    fn is_i7(&self) -> bool {
        self.tag == CalendarTypeTag::I7
    }
    fn is_u14(&self) -> bool {
        self.tag == CalendarTypeTag::U14
    }
    fn is_i14(&self) -> bool {
        self.tag == CalendarTypeTag::I14
    }
    fn is_float(&self) -> bool {
        self.tag == CalendarTypeTag::F14
    }
    fn is_signed(&self) -> bool {
        matches!(self.tag, CalendarTypeTag::I7 | CalendarTypeTag::I14)
    }
    fn is_unsigned(&self) -> bool {
        matches!(
            self.tag,
            CalendarTypeTag::Bool
                | CalendarTypeTag::Char
                | CalendarTypeTag::U7
                | CalendarTypeTag::U14
        )
    }
    fn is_int(&self) -> bool {
        self.is_signed() || self.is_unsigned()
    }
    fn is_numeric(&self) -> bool {
        self.is_bool() || self.is_char() || self.is_int() || self.is_float()
    }
    fn is_pointer(&self) -> bool {
        self.tag == CalendarTypeTag::Pointer
    }
    fn is_record(&self) -> bool {
        self.record_type().is_some()
    }
    fn is_generic_record(&self) -> bool {
        self.tag == CalendarTypeTag::GenericRecord
    }
    fn is_bcd(&self) -> bool {
        self.tag == CalendarTypeTag::Bcd
    }
    fn is_custom_record(&self) -> bool {
        matches!(self.record_type(), Some(CalendarRecordType::Custom(_)))
    }
    fn is_array(&self) -> bool {
        self.tag == CalendarTypeTag::Array
    }
    fn is_label(&self) -> bool {
        self.tag == CalendarTypeTag::Label
    }

    fn write_value_to(
        &self,
        output: &mut dyn FmtWrite,
        memory: &dyn Memory,
        address: u14,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        use CalendarTypeTag as Tag;
        match self.tag {
            Tag::Bool => super::bool::Bool::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Char => super::char::Char::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Label => super::label::Label::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::U7 => super::u7::U7::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::I7 => super::i7::I7::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::U14 => super::u14::U14::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::I14 => super::i14::I14::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::F14 => super::f14::F14::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Type => super::r#type::Type::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Bcd => super::bcd::Bcd::TYPE.write_value_to(
                output,
                memory,
                address,
                source_map,
                custom_types,
            ),
            Tag::Array => {
                <super::array::ArrayType as TryFrom<CalendarTypeDescriptor>>::try_from(*self)
                    .map_err(|_| core::fmt::Error)?
                    .write_value_to(output, memory, address, source_map, custom_types)
            }
            Tag::Pointer => {
                <super::ptr::PtrType as TryFrom<CalendarTypeDescriptor>>::try_from(*self)
                    .map_err(|_| core::fmt::Error)?
                    .write_value_to(output, memory, address, source_map, custom_types)
            }
            Tag::GenericRecord => <super::record::GenericRecordType as TryFrom<
                CalendarTypeDescriptor,
            >>::try_from(*self)
            .map_err(|_| core::fmt::Error)?
            .write_value_to(output, memory, address, source_map, custom_types),
            _ => {
                let custom_type = custom_types.custom_type(self.tag).ok_or(core::fmt::Error)?;
                custom_type.write_value_to(output, memory, address, source_map, custom_types)
            }
        }
    }

    fn print_value_to(
        &self,
        output: &mut dyn FmtWrite,
        memory: &dyn Memory,
        address: u14,
        source_map: Option<&SourceMap>,
        custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        self.decode_value_from(memory, address, custom_types)
            .map_err(|_| core::fmt::Error)?
            .print_value_to(output, memory, source_map, custom_types)
    }
}

impl CalendarTypeDescriptor {
    /// Decode the payload beginning at `address` into an erased host value.
    pub fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: u14,
        custom_types: &dyn super::CalendarCustomTypeRegistry,
    ) -> Result<alloc::boxed::Box<dyn CalendarValue>, MachineError> {
        use CalendarTypeTag as Tag;

        let value: alloc::boxed::Box<dyn CalendarValue> = match self.tag() {
            Tag::Bool => {
                alloc::boxed::Box::new(super::bool::BoolType.decode_value_from(memory, address)?)
            }
            Tag::Char => {
                alloc::boxed::Box::new(super::char::CharType.decode_value_from(memory, address)?)
            }
            Tag::Label => {
                alloc::boxed::Box::new(super::label::LabelType.decode_value_from(memory, address)?)
            }
            Tag::U7 => {
                alloc::boxed::Box::new(super::u7::U7Type.decode_value_from(memory, address)?)
            }
            Tag::I7 => {
                alloc::boxed::Box::new(super::i7::I7Type.decode_value_from(memory, address)?)
            }
            Tag::U14 => {
                alloc::boxed::Box::new(super::u14::U14Type.decode_value_from(memory, address)?)
            }
            Tag::I14 => {
                alloc::boxed::Box::new(super::i14::I14Type.decode_value_from(memory, address)?)
            }
            Tag::F14 => {
                alloc::boxed::Box::new(super::f14::F14Type.decode_value_from(memory, address)?)
            }
            Tag::Type => {
                alloc::boxed::Box::new(super::r#type::TypeType.decode_value_from(memory, address)?)
            }
            Tag::Array => alloc::boxed::Box::new(
                <super::array::ArrayType as TryFrom<CalendarTypeDescriptor>>::try_from(*self)?
                    .decode_value_from(memory, address)?,
            ),
            Tag::Pointer => alloc::boxed::Box::new(
                <super::ptr::PtrType as TryFrom<CalendarTypeDescriptor>>::try_from(*self)?
                    .decode_value_from(memory, address)?,
            ),
            Tag::GenericRecord if self.is_generic_record() => alloc::boxed::Box::new(
                <super::record::GenericRecordType as TryFrom<CalendarTypeDescriptor>>::try_from(
                    *self,
                )?
                .decode_value_from(memory, address)?,
            ),
            Tag::Bcd if self.is_bcd() => {
                alloc::boxed::Box::new(super::bcd::BcdType.decode_value_from(memory, address)?)
            }
            _ => custom_types.decode_value_from(self.tag, memory, address)?,
        };
        Ok(value)
    }
}

impl TryFrom<u7> for CalendarTypeDescriptor {
    type Error = MachineError;
    fn try_from(value: u7) -> Result<Self, Self::Error> {
        let raw = u14::from_le_bytes([value, 0]);
        Self::from_words(raw, 0).ok_or(MachineError::Runtime)
    }
}
