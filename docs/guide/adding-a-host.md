# Add a 9to5 host

A host connects the portable `nineto5-lang` runtime to an operating system,
board, browser, or application. It chooses how to load a compiled calendar,
provides device services, and runs the machine until it stops. The language
runtime does not own the host or its syscall handler; the host handles each
syscall and tells the machine when it can continue.

For the runtime contract behind this design, see
[ADR 013: Keep syscall dispatch outside the machine](../adrs/013-host-owned-syscall-dispatch.md).
The [CLI](../../crates/cli/src/main.rs), [Pico firmware](../../crates/pico/src/main.rs),
and [host integrations](display.md) are working examples.

## 1. Add the runtime dependency

Add `nineto5-lang` to the host crate. Enable only the features the host needs.
The runtime is `no_std` capable; `alloc` enables owned calendar and machine
types, and `std` enables standard-library services. The `embedded` feature
exposes the embedded-hal GPIO and SPI adapters, SD-card support, and the
embedded-io reader.

```toml
[dependencies]
nineto5-lang = { path = "../lang", default-features = false, features = ["alloc"] }
```

If the host compiles 9to5 source or loads SCK packages, it will also need the
appropriate compiler or package crate. Keep that choice separate from the
runtime integration when the host only needs to execute precompiled calendars.

## 2. Choose memory and load a calendar

Create a `Machine` from a calendar image and `MachineOptions`. The fixed-size
calendar types are useful on constrained targets; other hosts can use a
compatible `Memory` implementation. Load or compile the image before starting
execution, and retain package metadata such as the source map if the host will
show source locations in diagnostics.

```rust,ignore
let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
machine.start();
```

The CLI and Pico examples show different loading strategies: the CLI loads a
package for a desktop process, while Pico can load from an SD card or embed a
calendar in firmware.

## 3. Implement host services

`SyscallHandlerBuilder` needs an I/O service, a GPIO service, and a time
service. Implement the traits that match the host's capabilities:

- `IoService` provides typed value output, input, unread, flush, and optional
  trace/error reporting. Return `IoReadError::NoInput` when input may arrive
  later; the machine can wait and resume. Use `Eof` for a permanent end of
  input.
- `GpioService` reads and writes numbered pins. `NullGpioService` reads low
  and ignores writes. `HalGpioService` is a generic adapter when the host uses
  `embedded-hal` pins; the host still chooses its concrete pin type and array.
- `TimeService` supplies sleep, wall-clock time, and monotonic milliseconds as
  needed. `DefaultTimeService` selects the standard service with `std` and the
  null service without it. Embedded hosts commonly provide their own clock.

Construct the language handler with the builder. The builder takes owned
services, so they do not need to implement `Clone`:

```rust,ignore
let language = SyscallHandlerBuilder::default()
    .io_service(io_service)
    .gpio_service(gpio_service)
    .time_service(time_service)
    .build()?;
```

If the host does not support a service, use `NullIoService`,
`NullGpioService`, or `NullTimeService` as appropriate. These keep the service
interface explicit while providing the documented no-device behavior.

## 4. Add host-specific syscalls when needed

Most hosts can use the language `SyscallHandler` directly. If the host needs
additional syscall IDs, wrap it in a host handler. Check the host's IDs first,
then delegate unknown IDs to the language handler so built-ins continue to
work:

```rust,ignore
struct HostSyscalls<I, G, T> {
    language: SyscallHandler<I, G, T>,
}

impl<I: IoService, G: GpioService, T: TimeService> HostSyscalls<I, G, T> {
    fn dispatch<M: Memory>(
        &self,
        id: U14,
        machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        if let Some(result) = self.dispatch_extra(id, machine)? {
            return Ok(Some(result));
        }
        self.language.dispatch(id, machine)
    }

    fn dispatch_extra<M: Memory>(
        &self,
        _id: U14,
        _machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        Ok(None)
    }
}
```

For each custom syscall, document its numeric ID and the typed values it
expects on or leaves on the machine data stack. Choose IDs that do not collide
with the language's built-ins or other host extensions.

## 5. Run, dispatch, and resume

The host owns the run loop. Whenever a syscall suspends execution, invoke the
host handler and pass its result back to the machine with the same ID. Also
handle task-root returns, input waits, halts, pauses, and errors according to
the host's UI or device model:

```rust,ignore
loop {
    machine.run();
    match machine.status {
        MachineStatus::DispatchRequired(id) => {
            let result = handler.dispatch(id, &mut machine);
            machine.complete_pending_syscall(id, result)?;
        }
        MachineStatus::TaskRootReturnRequired => {
            machine.complete_task_root_return(false)?;
        }
        MachineStatus::WaitingForInput => {
            // Wait for input, then call machine.resume().
            break;
        }
        MachineStatus::Running => {}
        MachineStatus::Paused | MachineStatus::Halted => break,
        MachineStatus::Error(error) => return Err(error.into()),
    }
}
```

Use `run_bounded` instead of `run` when the host needs to interleave execution
with rendering, input polling, or a scheduler. `MachineStatus::Running` after
a bounded run means the instruction budget was reached; it is not a terminal
state.

For asynchronous devices, keep the machine and pending syscall ID while the
operation is in flight. Once the device produces a result, finish dispatch
and call `complete_pending_syscall` before running the machine again. This
lets the host use futures, an event loop, interrupts, or a blocking device API
without putting those scheduling choices in the language runtime.

## 6. Integrate and validate the host

Add the crate to the workspace if it belongs in this repository, document its
build and launch steps, and expose any hardware setup separately from runtime
configuration. Review these integration points before considering the host
complete:

- Calendar loading matches the selected memory size and preserves writable
  memory behavior.
- Every `DispatchRequired(id)` is handled and completed exactly once.
- Unknown custom IDs fall back to the language handler; truly unknown IDs
  surface as runtime errors.
- Input waits resume only when input is available, and asynchronous syscalls
  do not resume before their result is ready.
- Errors include useful host diagnostics, and source locations are shown when
  source-map metadata is available.
- Feature selection works for the host's `std` or `no_std` target.

See [text I/O and syscalls](syscalls.md) for builtin syscall behavior and
[host integrations](display.md) for notes on the existing desktop, Pico, and
browser hosts.
