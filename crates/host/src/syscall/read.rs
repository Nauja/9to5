//! Host-side character input services.

#[cfg(any(feature = "std", feature = "embedded"))]
use core::cell::Cell;
#[cfg(feature = "std")]
use core::cell::RefCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum IoReadError {
    #[error("no input is currently available")]
    NoInput,
    #[error("input has reached end-of-file")]
    Eof,
}

pub trait ReadService {
    fn read(&self) -> Result<char, IoReadError>;
    fn unread(&self, character: char);
}

impl<T: ReadService + ?Sized> ReadService for &T {
    fn read(&self) -> Result<char, IoReadError> {
        (**self).read()
    }
    fn unread(&self, character: char) {
        (**self).unread(character);
    }
}

/// Character reader for any `embedded-io` byte reader.
///
/// A zero-byte read or I/O error is treated as end-of-input. Non-ASCII bytes
/// are returned as the replacement character, matching the runtime's ASCII
/// input behavior.
#[cfg(feature = "embedded")]
pub struct EmbeddedReadService<R> {
    reader: core::cell::RefCell<R>,
    unread: Cell<Option<char>>,
}

#[cfg(feature = "embedded")]
impl<R> EmbeddedReadService<R> {
    pub const fn new(reader: R) -> Self {
        Self {
            reader: core::cell::RefCell::new(reader),
            unread: Cell::new(None),
        }
    }

    pub fn into_reader(self) -> R {
        self.reader.into_inner()
    }
}

#[cfg(feature = "embedded")]
impl<R: embedded_io::Read> ReadService for EmbeddedReadService<R> {
    fn read(&self) -> Result<char, IoReadError> {
        if let Some(character) = self.unread.take() {
            return Ok(character);
        }
        let mut byte = [0; 1];
        match self.reader.borrow_mut().read(&mut byte) {
            Ok(0) | Err(_) => Err(IoReadError::Eof),
            Ok(_) if byte[0].is_ascii() => Ok(char::from(byte[0])),
            Ok(_) => Ok('\u{fffd}'),
        }
    }

    fn unread(&self, character: char) {
        self.unread.set(Some(character));
    }
}

/// Standard input used by the default `std` machine.
#[derive(Debug)]
#[cfg(feature = "std")]
pub struct StdReadService<R = std::io::Stdin> {
    reader: RefCell<R>,
    unread: Cell<Option<char>>,
}

#[cfg(feature = "std")]
impl<R> StdReadService<R> {
    pub const fn new(reader: R) -> Self {
        Self {
            reader: RefCell::new(reader),
            unread: Cell::new(None),
        }
    }
}

#[cfg(feature = "std")]
impl Default for StdReadService<std::io::Stdin> {
    fn default() -> Self {
        Self::new(std::io::stdin())
    }
}

#[cfg(feature = "std")]
impl<R: std::io::Read> ReadService for StdReadService<R> {
    fn read(&self) -> Result<char, IoReadError> {
        if let Some(character) = self.unread.take() {
            return Ok(character);
        }
        let mut byte = [0; 1];
        match self.reader.borrow_mut().read(&mut byte) {
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                Err(IoReadError::NoInput)
            }
            Ok(0) | Err(_) => Err(IoReadError::Eof),
            Ok(_) if byte[0].is_ascii() => Ok(char::from(byte[0])),
            Ok(_) => Ok('\u{fffd}'),
        }
    }

    fn unread(&self, character: char) {
        self.unread.set(Some(character));
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NullReadService;

impl ReadService for NullReadService {
    fn read(&self) -> Result<char, IoReadError> {
        Err(IoReadError::Eof)
    }
    fn unread(&self, _character: char) {}
}

#[cfg(feature = "std")]
pub type DefaultReadService = StdReadService;
#[cfg(not(feature = "std"))]
pub type DefaultReadService = NullReadService;
