//! The host syscall dispatch interface.

use crate::{Machine, MachineError, Memory, SyscallFlow};
use nineto5_core::u14;

/// Host-provided syscall dispatch. The language crate defines the execution
/// contract but leaves syscall behavior and host services to the embedding
/// crate. At dispatch, the top stack value is always the inline argument
/// count (`u7`); handlers should pop it with
/// [`Machine::pop_syscall_argument_count`] before consuming syscall values.
pub trait SyscallHandler {
    fn dispatch<M: Memory>(
        &self,
        id: u14,
        machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError>;
}
