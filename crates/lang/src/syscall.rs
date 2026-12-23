//! The host syscall dispatch interface.

use crate::{HostError, Machine, MachineError, Memory, ReturnFrame, ReturnStack, SyscallFlow};
use nineto5_core::{u14, u7};

/// Host-provided syscall dispatch. The language crate defines the execution
/// contract but leaves syscall behavior and host services to the embedding
/// crate. `argument_count` is the inline argument count read from the dispatch
/// opcode. The runtime also places it on the stack; the host dispatch loop
/// pops that copy before calling this method.
pub trait SyscallHandler<E: HostError = core::convert::Infallible> {
    fn dispatch<M: Memory, F: ReturnFrame, S: ReturnStack<F> + Default>(
        &self,
        id: u14,
        argument_count: u7,
        machine: &mut Machine<M, F, S, E>,
    ) -> Result<Option<SyscallFlow>, MachineError<E>>;
}
