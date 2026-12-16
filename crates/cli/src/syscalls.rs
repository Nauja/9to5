//! CLI-specific syscalls that are not built into the language machine.

use crate::host_services::{CliReader, CliWriter};
use crate::syscall::{
    BuiltinSyscallHandler, BuiltinSyscallHandlerBuilder, CliCustomTypeRegistry, NullGpioService,
    StdReadService, StdTimeService, WritePrintService, WritePrintServiceBuilder,
};
use nineto5_lang::{Machine, MachineError, SourceMap, SyscallFlow, SyscallHandler};

/// CLI dispatcher. CLI-specific syscall IDs can be handled before falling
/// back to the language builtins.
pub struct CliSyscallHandler {
    language: BuiltinSyscallHandler<WritePrintService<CliWriter>, StdReadService<CliReader>>,
}

impl CliSyscallHandler {
    pub(crate) fn new(reader: CliReader, writer: CliWriter, source_map: &SourceMap) -> Self {
        let print_service = WritePrintServiceBuilder::default()
            .writer(writer)
            .custom_type_registry(CliCustomTypeRegistry)
            .source_map(Some(source_map.clone()))
            .build()
            .expect("CLI print service has a writer and source map");
        Self {
            language: BuiltinSyscallHandlerBuilder::default()
                .print_service(print_service)
                .read_service(StdReadService::new(reader))
                .gpio_service(NullGpioService)
                .time_service(StdTimeService)
                .build()
                .expect("CLI syscall handler has all required services"),
        }
    }

    pub fn dispatch<M: nineto5_lang::Memory>(
        &self,
        id: nineto5_core::u14,
        machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        let host_result = self.dispatch_extra(id, machine)?;
        host_result.map_or_else(
            || self.language.dispatch(id, machine),
            |result| Ok(Some(result)),
        )
    }

    fn dispatch_extra<M: nineto5_lang::Memory>(
        &self,
        _id: nineto5_core::u14,
        _machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        Ok(None)
    }
}

impl SyscallHandler for CliSyscallHandler {
    fn dispatch<M: nineto5_lang::Memory>(
        &self,
        id: nineto5_core::u14,
        machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        CliSyscallHandler::dispatch(self, id, machine)
    }
}
