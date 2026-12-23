//! Storage and host-facing access to nested return frames.

use crate::{u14, CalendarTypeDescriptor, DataPointer, Numeric, ReturnStackError};
use alloc::vec::Vec;

/// State a frame must preserve while a nested call is running. Hosts may add
/// their own data to a frame, but these accessors are required by the machine.
/// `Any` lets host-side syscall adapters inspect optional host-specific frame
/// state without adding device concepts to the language runtime.
pub trait ReturnFrame: Clone + Default + core::any::Any {
    fn instruction_pointer(&self) -> u14;
    fn set_instruction_pointer(&mut self, value: u14);

    fn next_instruction_pointer(&self) -> u14;
    fn set_next_instruction_pointer(&mut self, value: u14);

    fn call_site(&self) -> u14;
    fn set_call_site(&mut self, value: u14);

    fn compare_value(&self) -> Numeric;
    fn set_compare_value(&mut self, value: Numeric);

    fn data_pointer(&self) -> DataPointer;
    fn set_data_pointer(&mut self, value: DataPointer);

    fn data_pointer_type(&self) -> CalendarTypeDescriptor;
    fn set_data_pointer_type(&mut self, value: CalendarTypeDescriptor);
}

/// Built-in return frame used by default by [`crate::Machine`].
#[derive(Debug, Clone, Copy)]
pub struct DefaultReturnFrame {
    instruction_pointer: u14,
    next_instruction_pointer: u14,
    call_site: u14,
    compare_value: Numeric,
    data_pointer: DataPointer,
    data_pointer_type: CalendarTypeDescriptor,
}

impl Default for DefaultReturnFrame {
    fn default() -> Self {
        Self {
            instruction_pointer: 0,
            next_instruction_pointer: 0,
            call_site: 0,
            compare_value: Numeric::U7(crate::types::U7 { value: 0 }),
            data_pointer: 0,
            data_pointer_type: CalendarTypeDescriptor::U7,
        }
    }
}

impl ReturnFrame for DefaultReturnFrame {
    fn instruction_pointer(&self) -> u14 {
        self.instruction_pointer
    }
    fn set_instruction_pointer(&mut self, value: u14) {
        self.instruction_pointer = value;
    }
    fn next_instruction_pointer(&self) -> u14 {
        self.next_instruction_pointer
    }
    fn set_next_instruction_pointer(&mut self, value: u14) {
        self.next_instruction_pointer = value;
    }
    fn call_site(&self) -> u14 {
        self.call_site
    }
    fn set_call_site(&mut self, value: u14) {
        self.call_site = value;
    }
    fn compare_value(&self) -> Numeric {
        self.compare_value
    }
    fn set_compare_value(&mut self, value: Numeric) {
        self.compare_value = value;
    }
    fn data_pointer(&self) -> DataPointer {
        self.data_pointer
    }
    fn set_data_pointer(&mut self, value: DataPointer) {
        self.data_pointer = value;
    }
    fn data_pointer_type(&self) -> CalendarTypeDescriptor {
        self.data_pointer_type
    }
    fn set_data_pointer_type(&mut self, value: CalendarTypeDescriptor) {
        self.data_pointer_type = value;
    }
}

/// Operations for inspecting and updating a return stack.
pub trait ReturnStack<F: ReturnFrame> {
    /// Return the active return frames, from the oldest to the newest.
    fn frames(&self) -> &[F];

    /// Return the number of active return frames.
    fn size(&self) -> usize;

    /// Push a frame, returning `Overflow` when full.
    fn push_frame(&mut self, frame: F) -> Result<(), ReturnStackError>;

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

    fn push_frame(&mut self, frame: F) -> Result<(), ReturnStackError> {
        if self.len == N {
            return Err(ReturnStackError::Overflow);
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

/// Return stack backed by a growable vector.
#[derive(Debug, Clone)]
pub struct ReturnStackVec<F: ReturnFrame> {
    frames: Vec<F>,
}

impl<F: ReturnFrame> Default for ReturnStackVec<F> {
    fn default() -> Self {
        Self { frames: Vec::new() }
    }
}

impl<F: ReturnFrame> ReturnStack<F> for ReturnStackVec<F> {
    fn frames(&self) -> &[F] {
        &self.frames
    }

    fn size(&self) -> usize {
        self.frames.len()
    }

    fn push_frame(&mut self, frame: F) -> Result<(), ReturnStackError> {
        self.frames.push(frame);
        Ok(())
    }

    fn pop_frame(&mut self) -> Option<F> {
        self.frames.pop()
    }

    fn clear(&mut self) {
        self.frames.clear();
    }
}
