//! Host-facing access to a machine's nested return frames.

use crate::{machine::ReturnFrame, MachineError};

/// Operations for inspecting and updating a machine's return stack.
pub trait ReturnStack {
    /// Return the active return frames, from the oldest to the newest.
    fn frames(&self) -> &[ReturnFrame];

    /// Return the number of active return frames.
    fn size(&self) -> usize;

    /// Push a frame, returning `StackOverflow` when the return stack is full.
    fn push_frame(&mut self, frame: ReturnFrame) -> Result<(), MachineError>;

    /// Pop and return the newest frame, or `None` when the return stack is empty.
    fn pop_frame(&mut self) -> Option<ReturnFrame>;
}
