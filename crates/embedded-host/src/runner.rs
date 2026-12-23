//! Shared machine dispatch loop for embedded runtimes.

use nineto5_host::syscall::HostServiceError;
use nineto5_lang::{Machine, MachineStatus, Memory, ReturnFrame, ReturnStack, SyscallHandler};

/// Run a machine until it pauses, waits for input, halts, or fails.
///
/// The caller controls when a paused or input-waiting machine resumes and can
/// use its status to report errors or enter a low-power state. The machine is
/// not restarted; call [`Machine::start`] before the first run when needed.
pub fn run_machine<M, F, S, H>(
    machine: &mut Machine<M, F, S, HostServiceError>,
    handler: &H,
) -> MachineStatus<HostServiceError>
where
    M: Memory,
    F: ReturnFrame,
    S: ReturnStack<F> + Default,
    H: SyscallHandler<HostServiceError>,
{
    loop {
        match machine.status {
            MachineStatus::DispatchRequired(id) => {
                let result = machine.pop_syscall_argument_count().and_then(|count| {
                    let result = handler.dispatch(id, count, machine);
                    machine.complete_pending_syscall(id, result)
                });
                if let Err(error) = result {
                    machine.status = MachineStatus::Error(error);
                }
            }
            MachineStatus::TaskRootReturnRequired => {
                let _ = machine.complete_task_root_return(false);
            }
            MachineStatus::Running => {
                machine.run();
                if machine.status == MachineStatus::Running && machine.blocked {
                    machine.blocked = false;
                }
            }
            status => return status,
        }
    }
}
