//! CLI-specific syscalls that are not built into the language machine.

use nineto5_core::U14;
use nineto5_lang::{MachineError, SyscallContext, SyscallFlow, UnknownSyscallHandler};

#[derive(Default)]
pub struct CliSyscalls;

impl UnknownSyscallHandler for CliSyscalls {
    fn dispatch_unknown(
        &self,
        _syscall_id: U14,
        context: &mut dyn SyscallContext,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        let _ = context;
        Ok(None)
    }
}
