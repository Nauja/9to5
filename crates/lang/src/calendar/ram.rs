//! Fixed-capacity RAM calendar image and its memory implementation.

use crate::calendar::Label;
use crate::memory::{Memory, MemoryError};
use nineto5_core::{u14, u7, U14_MAX, U7_MAX};
use serde::{Deserialize, Serialize};
use zerocopy::{FromBytes, FromZeroes};

/// Fixed-capacity RAM image, independent of the ROM address space.
#[derive(Debug, Clone, Serialize, Deserialize, FromZeroes, FromBytes)]
#[repr(transparent)]
pub struct CalendarRam<const RAM_COUNT: usize = { U14_MAX as usize + 1 }> {
    /// Dedicated RAM bytes addressed from zero.
    #[serde(with = "calendar_ram_serde")]
    pub bytes: [u7; RAM_COUNT],
}

impl<const RAM_COUNT: usize> Default for CalendarRam<RAM_COUNT> {
    fn default() -> Self {
        Self {
            bytes: [0; RAM_COUNT],
        }
    }
}

impl<const RAM_COUNT: usize> Memory for CalendarRam<RAM_COUNT> {
    fn start_address(&self) -> u14 {
        0
    }

    fn stack_pointer_start(&self) -> u14 {
        RAM_COUNT.min(usize::from(U14_MAX)) as u14
    }

    fn get_type(
        &self,
        index: crate::CalendarTypeIndex,
    ) -> Result<&crate::CalendarTypeDescriptor, MemoryError> {
        Err(MemoryError::out_of_range(usize::from(index)))
    }

    fn get_label(&self, index: u14) -> Result<Label, MemoryError> {
        Err(MemoryError::out_of_range(usize::from(index)))
    }

    fn read_rom_word(&self, index: u14) -> Result<u14, MemoryError> {
        Err(MemoryError::out_of_range(usize::from(index)))
    }

    fn read_ram_byte(&self, address: u14) -> Result<u7, MemoryError> {
        self.bytes
            .get(usize::from(address))
            .copied()
            .ok_or_else(|| MemoryError::out_of_range(usize::from(address)))
    }

    fn read_ram_word(&self, address: u14) -> Result<u14, MemoryError> {
        let mut bytes = [0; 2];
        self.read_ram_bytes(address, &mut bytes)?;
        Ok(u16::from(bytes[0]) | (u16::from(bytes[1]) << 7))
    }

    fn write_ram_byte(&mut self, address: u14, value: u7) -> Result<(), MemoryError> {
        *self
            .bytes
            .get_mut(usize::from(address))
            .ok_or_else(|| MemoryError::out_of_range(usize::from(address)))? = value & U7_MAX;
        Ok(())
    }

    fn read_ram_bytes(&self, start: u14, output: &mut [u7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(output.len())
            .filter(|&end| end <= RAM_COUNT && end <= usize::from(U14_MAX) + 1)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(output.len())))?;
        output.copy_from_slice(
            self.bytes
                .get(start..end)
                .ok_or_else(|| MemoryError::out_of_range(start))?,
        );
        Ok(())
    }

    fn write_ram_bytes(&mut self, start: u14, values: &[u7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(values.len())
            .filter(|&end| end <= RAM_COUNT && end <= usize::from(U14_MAX) + 1)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(values.len())))?;
        let target = self
            .bytes
            .get_mut(start..end)
            .ok_or_else(|| MemoryError::out_of_range(start))?;
        for (target, value) in target.iter_mut().zip(values) {
            *target = value & U7_MAX;
        }
        Ok(())
    }

    fn clear_ram_range(&mut self, start: u14, count: usize) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(count)
            .filter(|&end| end <= RAM_COUNT && end <= usize::from(U14_MAX) + 1)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(count)))?;
        self.bytes
            .get_mut(start..end)
            .ok_or_else(|| MemoryError::out_of_range(start))?
            .fill(0);
        Ok(())
    }

    fn clear_ram_bits(&mut self, start: u14, masks: &[u7]) -> Result<(), MemoryError> {
        let start = usize::from(start);
        let end = start
            .checked_add(masks.len())
            .filter(|&end| end <= RAM_COUNT && end <= usize::from(U14_MAX) + 1)
            .ok_or_else(|| MemoryError::out_of_range(start.saturating_add(masks.len())))?;
        let bytes = self
            .bytes
            .get_mut(start..end)
            .ok_or_else(|| MemoryError::out_of_range(start))?;
        for (byte, &mask) in bytes.iter_mut().zip(masks) {
            *byte &= !(mask & U7_MAX);
        }
        Ok(())
    }

    fn copy_ram_range(
        &mut self,
        source: u14,
        destination: u14,
        count: usize,
    ) -> Result<(), MemoryError> {
        if count == 0 {
            return Ok(());
        }
        let source_start = usize::from(source);
        let destination_start = usize::from(destination);
        let max_end = usize::from(U14_MAX) + 1;
        let source_end = source_start
            .checked_add(count)
            .filter(|&end| end <= RAM_COUNT && end <= max_end)
            .ok_or_else(|| MemoryError::out_of_range(source_start.saturating_add(count)))?;
        let destination_end = destination_start
            .checked_add(count)
            .filter(|&end| end <= RAM_COUNT && end <= max_end)
            .ok_or_else(|| MemoryError::out_of_range(destination_start.saturating_add(count)))?;
        self.bytes
            .get(source_start..source_end)
            .ok_or_else(|| MemoryError::out_of_range(source_start))?;
        self.bytes
            .get(destination_start..destination_end)
            .ok_or_else(|| MemoryError::out_of_range(destination_start))?;
        self.bytes
            .copy_within(source_start..source_end, destination_start);
        Ok(())
    }
}

mod calendar_ram_serde {
    use crate::std::vec::Vec;
    use nineto5_core::u7;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S, const N: usize>(ram: &[u7; N], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        ram.as_slice().serialize(serializer)
    }

    pub fn deserialize<'de, D, const N: usize>(deserializer: D) -> Result<[u7; N], D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<u7>::deserialize(deserializer)?;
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
