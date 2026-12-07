//! CLI-specific syscalls that are not built into the language machine.

use crate::host_services::CliIoService;
use nineto5_lang::{
    Machine, MachineError, NullGpioService, PrintService, StdTimeService, SyscallFlow,
    SyscallHandler, SyscallHandlerBuilder,
};

/// CLI dispatcher. CLI-specific syscall IDs can be handled before falling
/// back to the language builtins.
pub struct CliSyscallHandler {
    language: SyscallHandler<CliIoService, CliIoService>,
}

impl CliSyscallHandler {
    pub fn new(io: CliIoService) -> Self {
        Self {
            language: SyscallHandlerBuilder::default()
                .print_service(io.clone())
                .read_service(io)
                .gpio_service(NullGpioService)
                .time_service(StdTimeService)
                .build()
                .expect("CLI syscall handler has all required services"),
        }
    }

    pub fn dispatch<M: nineto5_lang::Memory>(
        &self,
        id: nineto5_core::U14,
        machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        let host_result = self.dispatch_extra(id, machine)?;
        host_result.map_or_else(
            || self.language.dispatch(id, machine),
            |result| Ok(Some(result)),
        )
    }

    pub fn flush(&self) {
        self.language.print_service().flush();
    }

    fn dispatch_extra<M: nineto5_lang::Memory>(
        &self,
        _id: nineto5_core::U14,
        _machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        Ok(None)
    }
}
