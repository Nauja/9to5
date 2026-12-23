//! Storage and host-facing access to nested return frames.

use crate::{machine::ReturnFrame, MachineError};

/// Operations for inspecting and updating a return stack.
pub trait ReturnStack<F: ReturnFrame> {
    /// Return the active return frames, from the oldest to the newest.
    fn frames(&self) -> &[F];

    /// Return the number of active return frames.
    fn size(&self) -> usize;

    /// Push a frame, returning `ReturnStackOverflow` when full.
    fn push_frame(&mut self, frame: F) -> Result<(), MachineError>;

    /// Pop and return the newest frame, or `None` when the return stack is empty.
    fn pop_frame(&mut self) -> Option<F>;

    /// Remove all saved frames.
    fn clear(&mut self);
}

/// Fixed-capacity return stack backed by an array.
#[derive(Debug, Clone)]
pub struct ReturnStackArray<F: ReturnFrame, const N: usize> {
    frames: [F; N],
    len: usize,
}

impl<F: ReturnFrame, const N: usize> Default for ReturnStackArray<F, N> {
    fn default() -> Self {
        Self {
            frames: core::array::from_fn(|_| F::default()),
            len: 0,
        }
    }
}

impl<F: ReturnFrame, const N: usize> ReturnStack<F> for ReturnStackArray<F, N> {
    fn frames(&self) -> &[F] {
        &self.frames[..self.len]
    }

    fn size(&self) -> usize {
        self.len
    }

    fn push_frame(&mut self, frame: F) -> Result<(), MachineError> {
        if self.len == N {
            return Err(MachineError::ReturnStackOverflow);
        }
        self.frames[self.len] = frame;
        self.len += 1;
        Ok(())
    }

    fn pop_frame(&mut self) -> Option<F> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        Some(core::mem::take(&mut self.frames[self.len]))
    }

    fn clear(&mut self) {
        self.len = 0;
    }
}
