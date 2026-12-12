use crate::{u7, CalendarTypeDescriptor, CalendarValue, MachineError, Memory};

static BCD_VALUE_DESCRIPTOR: CalendarTypeDescriptor =
    CalendarTypeDescriptor::Record(crate::CalendarRecordType::Bcd, 3);

/// Binary-coded decimal time returned by the built-in `time` syscall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bcd {
    pub second: u7,
    pub minute: u7,
    pub hour: u7,
}

impl super::calendar_type::DecodeCalendarValue for BcdType {
    type Value = Bcd;
    fn descriptor(&self) -> &CalendarTypeDescriptor {
        &Self::DESCRIPTOR
    }

    fn decode_value_from(
        &self,
        memory: &dyn Memory,
        address: crate::u14,
    ) -> Result<Self::Value, MachineError> {
        let mut values = [0; 3];
        memory
            .read_ram_bytes(address, &mut values)
            .map_err(MachineError::Memory)?;
        Ok(Bcd {
            second: values[0],
            minute: values[1],
            hour: values[2],
        })
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BcdType;

impl From<BcdType> for CalendarTypeDescriptor {
    fn from(_: BcdType) -> Self {
        BcdType::DESCRIPTOR
    }
}

impl BcdType {
    pub const DESCRIPTOR: CalendarTypeDescriptor =
        CalendarTypeDescriptor::Record(crate::CalendarRecordType::Bcd, 3);
}

impl TryFrom<CalendarTypeDescriptor> for BcdType {
    type Error = MachineError;
    fn try_from(value: CalendarTypeDescriptor) -> Result<Self, Self::Error> {
        if value == Self::DESCRIPTOR {
            Ok(Self)
        } else {
            Err(MachineError::Runtime)
        }
    }
}

impl Bcd {
    pub const TYPE: BcdType = BcdType;
}

impl CalendarValue for Bcd {
    fn calendar_type(&self) -> &dyn crate::types::CalendarType {
        &BCD_VALUE_DESCRIPTOR
    }

    fn write_value_to(
        &self,
        output: &mut dyn core::fmt::Write,
        _memory: &dyn Memory,
        _source_map: Option<&crate::SourceMap>,
        _custom_types: &dyn crate::types::CalendarCustomTypeRegistry,
    ) -> core::fmt::Result {
        write!(
            output,
            "Bcd(second={}, minute={}, hour={})",
            self.second, self.minute, self.hour
        )
    }

    fn encode_value_to(
        &self,
        memory: &mut dyn Memory,
        address: crate::u14,
    ) -> Result<(), MachineError> {
        memory
            .write_ram_bytes(address, &[self.second, self.minute, self.hour])
            .map_err(MachineError::Memory)
    }
}
