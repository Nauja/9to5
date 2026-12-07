use std::collections::VecDeque;
use std::fmt::{self, Write as FmtWrite};
use std::sync::{Arc, Mutex};

/// Buffered input shared by the runner and optional TUI.
#[derive(Default)]
pub(crate) struct BriefQueue {
    pub(crate) bytes: VecDeque<u8>,
    /// Trailing `\r` held until the next byte so split `\r\n` becomes `\n`.
    #[cfg(feature = "tui")]
    pub(crate) pending_cr: bool,
    pub(crate) eof: bool,
    pub(crate) waiting: bool,
}

impl BriefQueue {
    #[cfg(feature = "tui")]
    pub(crate) fn push(&mut self, chunk: &[u8]) {
        self.eof = false;
        self.waiting = false;
        for &byte in chunk {
            if self.pending_cr {
                self.pending_cr = false;
                if byte == b'\n' {
                    self.bytes.push_back(b'\n');
                } else {
                    self.bytes.push_back(b'\r');
                    if byte == b'\r' {
                        self.pending_cr = true;
                    } else {
                        self.bytes.push_back(byte);
                    }
                }
            } else if byte == b'\r' {
                self.pending_cr = true;
            } else {
                self.bytes.push_back(byte);
            }
        }
    }

    #[cfg(feature = "tui")]
    pub(crate) fn remaining(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.bytes.len() + usize::from(self.pending_cr));
        if self.pending_cr {
            out.push(b'\r');
        }
        out.extend(self.bytes.iter().copied());
        out
    }
}

pub(crate) struct CliWriter {
    output: Arc<Mutex<Vec<String>>>,
}

pub(crate) struct CliReader {
    input: Arc<Mutex<BriefQueue>>,
}

impl CliWriter {
    pub(crate) fn new(output: Arc<Mutex<Vec<String>>>) -> Self {
        Self { output }
    }
}

impl CliReader {
    pub(crate) fn new(input: Arc<Mutex<BriefQueue>>) -> Self {
        Self { input }
    }
}

impl std::io::Read for CliReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let mut input = self.input.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(byte) = input.bytes.pop_front() {
            input.waiting = false;
            buffer[0] = byte;
            return Ok(1);
        }
        if input.eof {
            input.waiting = false;
            return Ok(0);
        }
        input.waiting = true;
        Err(std::io::ErrorKind::WouldBlock.into())
    }
}

impl FmtWrite for CliWriter {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.output
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(text.to_owned());
        Ok(())
    }
}
