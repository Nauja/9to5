//! Fixed-capacity RAM calendar image and its memory implementation.

use crate::calendar::{CalendarValueType, Label};
use crate::memory::{Memory, MemoryError};
use crate::std::vec::Vec;
use nineto5_core::{U14, U14_MAX, U7, U7_MAX};
use serde::{Deserialize, Serialize};
use zerocopy::{FromBytes, FromZeroes};

/// Fixed-capacity RAM image, independent of the ROM address space.
#[derive(Debug, Clone, Serialize, Deserialize, FromZeroes, FromBytes)]
#[repr(transparent)]
pub struct CalendarFixedRam<const RAM_COUNT: usize = { U14_MAX as usize + 1 }> {
    /// Dedicated RAM bytes addressed from zero.
    #[serde(with = "calendar_ram_serde")]
    pub bytes: [U7; RAM_COUNT],
}

/// Dynamically sized RAM image stored as a vector of U7 bytes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CalendarRam {
    /// Dedicated RAM bytes addressed from zero.
    pub bytes: Vec<U7>,
}

impl CalendarRam {
    /// Create a RAM image with `byte_count` bytes, initialized to zero.
    pub fn new(byte_count: usize) -> Self {
        Self {
            bytes: crate::std::vec![0; byte_count],
        }
    }

    pub fn capacity(&self) -> usize {
        self.bytes.len()
    }
}

impl Memory for CalendarRam {
    fn start_address(&self) -> U14 {
        0
    }

    fn stack_pointer_start(&self) -> U14 {
        self.bytes.len().min(usize::from(U14_MAX)) as U14
    }

    fn get_type(&self, _index: U14) -> Result<CalendarValueType, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn get_type_span(&self, _index: U14) -> Result<U14, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn get_label(&self, _index: U14) -> Result<Label, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn read_rom_word(&self, _index: U14) -> Result<U14, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn read_ram_byte(&self, address: U14) -> Result<U7, MemoryError> {
        self.bytes
            .get(usize::from(address))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn write_ram_byte(&mut self, address: U14, value: U7) -> Result<(), MemoryError> {
        *self
            .bytes
            .get_mut(usize::from(address))
            .ok_or(MemoryError::OutOfRange)? = value & U7_MAX;
        Ok(())
    }

    fn read_ram_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(output.len())
            .filter(|&end| end <= self.bytes.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        output.copy_from_slice(self.bytes.get(start..end).ok_or(MemoryError::OutOfRange)?);
        Ok(())
    }

    fn write_ram_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(values.len())
            .filter(|&end| end <= self.bytes.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        let target = self
            .bytes
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?;
        for (target, value) in target.iter_mut().zip(values) {
            *target = value & U7_MAX;
        }
        Ok(())
    }

    fn clear_ram_range(&mut self, start: U14, count: usize) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(count)
            .filter(|&end| end <= self.bytes.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        self.bytes
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?
            .fill(0);
        Ok(())
    }

    fn clear_ram_bits(&mut self, start: U14, masks: &[U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(masks.len())
            .filter(|&end| end <= self.bytes.len() && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        let bytes = self
            .bytes
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?;
        for (byte, &mask) in bytes.iter_mut().zip(masks) {
            *byte &= !(mask & U7_MAX);
        }
        Ok(())
    }
}

impl<const RAM_COUNT: usize> Default for CalendarFixedRam<RAM_COUNT> {
    fn default() -> Self {
        Self {
            bytes: [0; RAM_COUNT],
        }
    }
}

impl<const RAM_COUNT: usize> Memory for CalendarFixedRam<RAM_COUNT> {
    fn start_address(&self) -> U14 {
        0
    }

    fn stack_pointer_start(&self) -> U14 {
        RAM_COUNT.min(usize::from(U14_MAX)) as U14
    }

    fn get_type(&self, _index: U14) -> Result<CalendarValueType, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn get_type_span(&self, _index: U14) -> Result<U14, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn get_label(&self, _index: U14) -> Result<Label, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn read_rom_word(&self, _index: U14) -> Result<U14, MemoryError> {
        Err(MemoryError::OutOfRange)
    }

    fn read_ram_byte(&self, address: U14) -> Result<U7, MemoryError> {
        self.bytes
            .get(usize::from(address))
            .copied()
            .ok_or(MemoryError::OutOfRange)
    }

    fn write_ram_byte(&mut self, address: U14, value: U7) -> Result<(), MemoryError> {
        *self
            .bytes
            .get_mut(usize::from(address))
            .ok_or(MemoryError::OutOfRange)? = value & U7_MAX;
        Ok(())
    }

    fn read_ram_bytes(&self, start: U14, output: &mut [U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(output.len())
            .filter(|&end| end <= RAM_COUNT && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        output.copy_from_slice(self.bytes.get(start..end).ok_or(MemoryError::OutOfRange)?);
        Ok(())
    }

    fn write_ram_bytes(&mut self, start: U14, values: &[U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(values.len())
            .filter(|&end| end <= RAM_COUNT && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        let target = self
            .bytes
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?;
        for (target, value) in target.iter_mut().zip(values) {
            *target = value & U7_MAX;
        }
        Ok(())
    }

    fn clear_ram_range(&mut self, start: U14, count: usize) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(count)
            .filter(|&end| end <= RAM_COUNT && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        self.bytes
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?
            .fill(0);
        Ok(())
    }

    fn clear_ram_bits(&mut self, start: U14, masks: &[U7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(masks.len())
            .filter(|&end| end <= RAM_COUNT && end <= usize::from(U14_MAX) + 1)
            .ok_or(MemoryError::OutOfRange)?;
        let bytes = self
            .bytes
            .get_mut(start..end)
            .ok_or(MemoryError::OutOfRange)?;
        for (byte, &mask) in bytes.iter_mut().zip(masks) {
            *byte &= !(mask & U7_MAX);
        }
        Ok(())
    }
}

mod calendar_ram_serde {
    use crate::std::vec::Vec;
    use nineto5_core::U7;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(ram: &[U7; N], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        ram.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(deserializer: D) -> Result<[U7; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<U7>::deserialize(deserializer)?;
        if values.len() != N {
            return Err(serde::de::Error::invalid_length(
                values.len(),
                &"the declared RAM capacity",
            ));
        }
        let mut ram = [0; N];
        ram.copy_from_slice(&values);
        Ok(ram)
    }
}
