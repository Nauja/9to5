//! Host-side character and value I/O services.

use crate::machine::MachineError;
use crate::{ArenaIndex, Memory, U14};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoReadError {
    NoInput,
    Eof,
}

/// Host I/O used by the language's text syscalls.
pub trait IoService {
    /// Print the typed value beginning at `day_index` using host-side display metadata.
    fn print_value(
        &self,
        _day_index: U14,
        _type_index: ArenaIndex,
        _memory: &dyn Memory,
        _newline: bool,
    ) -> Result<(), MachineError> {
        Ok(())
    }
    fn print_trace(&self, _instruction_pointers: &[ArenaIndex]) {}
    /// Report a failed machine execution. Hosts may print the address-only
    /// trace and error to a diagnostic console.
    fn report_machine_error(&self, _instruction_pointers: &[ArenaIndex], _error: MachineError) {}
    fn read(&self) -> Result<char, IoReadError>;
    fn unread(&self, character: char);
    fn flush(&self) {}
}

/// Standard input/output implementation used by the default `std` machine.
#[cfg(feature = "std")]
#[derive(Debug, Default)]
pub struct StdIoService {
    unread: std::sync::Mutex<Option<char>>,
}

#[cfg(feature = "std")]
impl IoService for StdIoService {
    fn read(&self) -> Result<char, IoReadError> {
        use std::io::Read;
        if let Some(character) = self.unread.lock().map_err(|_| IoReadError::Eof)?.take() {
            return Ok(character);
        }
        let mut byte = [0; 1];
        let stdin = std::io::stdin();
        let mut stdin = stdin.lock();
        match stdin.read(&mut byte) {
            Ok(0) | Err(_) => Err(IoReadError::Eof),
            Ok(_) => {
                let length = match byte[0] {
                    0x00..=0x7f => 1,
                    0xc2..=0xdf => 2,
                    0xe0..=0xef => 3,
                    0xf0..=0xf4 => 4,
                    _ => return Ok('\u{fffd}'),
                };
                let mut bytes = [0; 4];
                bytes[0] = byte[0];
                if length > 1 && stdin.read_exact(&mut bytes[1..length]).is_err() {
                    return Ok('\u{fffd}');
                }
                let character = std::str::from_utf8(&bytes[..length])
                    .ok()
                    .and_then(|text| text.chars().next())
                    .unwrap_or('\u{fffd}');
                Ok(character)
            }
        }
    }

    fn unread(&self, character: char) {
        if let Ok(mut unread) = self.unread.lock() {
            *unread = Some(character);
        }
    }

    fn flush(&self) {
        use std::io::Write;
        let _ = std::io::stdout().lock().flush();
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NullIoService;

impl IoService for NullIoService {
    fn read(&self) -> Result<char, IoReadError> {
        Err(IoReadError::Eof)
    }
    fn unread(&self, _character: char) {}
}

#[cfg(feature = "std")]
pub type DefaultIoService = StdIoService;
#[cfg(not(feature = "std"))]
pub type DefaultIoService = NullIoService;
