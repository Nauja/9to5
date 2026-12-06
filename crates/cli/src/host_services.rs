use nineto5_lang::{IoReadError, MachineError, Memory, PrintService, ReadService, SourceMap};
use std::collections::VecDeque;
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

/// Character I/O adapter used by the machine's built-in I/O syscalls.
/// The optional queues keep the TUI's input popup and output panel nonblocking.
#[derive(Clone)]
pub struct CliIoService {
    input: Option<Arc<Mutex<BriefQueue>>>,
    output: Option<Arc<Mutex<Vec<String>>>>,
    unread: Arc<Mutex<Option<char>>>,
    pending_output: Arc<Mutex<String>>,
    source_map: Arc<Mutex<SourceMap>>,
}

impl Default for CliIoService {
    fn default() -> Self {
        Self {
            input: None,
            output: None,
            unread: Arc::new(Mutex::new(None)),
            pending_output: Arc::new(Mutex::new(String::new())),
            source_map: Arc::new(Mutex::new(SourceMap::default())),
        }
    }
}

impl CliIoService {
    #[cfg(any(feature = "tui", feature = "sck"))]
    pub(crate) fn with_queues(
        input: Arc<Mutex<BriefQueue>>,
        output: Arc<Mutex<Vec<String>>>,
        source_map: &SourceMap,
    ) -> Self {
        Self {
            input: Some(input),
            output: Some(output),
            source_map: Arc::new(Mutex::new(source_map.clone())),
            ..Self::default()
        }
    }

    pub fn set_source_map(&self, source_map: &SourceMap) {
        *self.source_map.lock().unwrap_or_else(|e| e.into_inner()) = source_map.clone();
    }
}

impl PrintService for CliIoService {
    fn print_trace(&self, instruction_pointers: &[u16]) {
        let source = self.source_map.lock().unwrap_or_else(|e| e.into_inner());
        self.pending_output
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_str(&crate::format_trace(instruction_pointers, &source));
    }

    fn print_value(
        &self,
        day_index: u16,
        type_index: u16,
        memory: &dyn Memory,
        newline: bool,
    ) -> Result<(), MachineError> {
        let source = self.source_map.lock().unwrap_or_else(|e| e.into_inner());
        let text = crate::value_format::format_value_at(
            day_index,
            type_index,
            memory,
            &source.record_types,
        )?;
        let mut output = self
            .pending_output
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        output.push_str(&text);
        if newline {
            output.push('\n');
        }
        Ok(())
    }

    fn flush(&self) {
        let mut pending = self
            .pending_output
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if pending.is_empty() {
            return;
        }
        if let Some(output) = &self.output {
            let mut output = output.lock().unwrap_or_else(|error| error.into_inner());
            output.push(std::mem::take(&mut *pending));
        } else {
            use std::io::Write;
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(std::mem::take(&mut *pending).as_bytes());
            let _ = stdout.flush();
        }
    }
}

impl ReadService for CliIoService {
    fn read(&self) -> Result<char, IoReadError> {
        if let Some(character) = self.unread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            return Ok(character);
        }
        if let Some(input) = &self.input {
            let mut input = input.lock().unwrap_or_else(|error| error.into_inner());
            if let Some(byte) = input.bytes.pop_front() {
                input.waiting = false;
                return Ok(char::from(byte));
            }
            if input.eof {
                input.waiting = false;
                return Err(IoReadError::Eof);
            }
            input.waiting = true;
            return Err(IoReadError::NoInput);
        }
        use std::io::Read;
        let mut byte = [0; 1];
        match std::io::stdin().lock().read(&mut byte) {
            Ok(0) | Err(_) => Err(IoReadError::Eof),
            Ok(_) => Ok(char::from(byte[0])),
        }
    }

    fn unread(&self, character: char) {
        *self.unread.lock().unwrap_or_else(|e| e.into_inner()) = Some(character);
    }
}
