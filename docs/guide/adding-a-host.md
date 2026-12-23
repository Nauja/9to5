# Add a 9to5 host

A host connects the portable `nineto5-lang` runtime to an operating system,
board, browser, or application. It chooses how to load a compiled calendar,
provides device services, and runs the machine until it stops. The language
runtime does not own the host or its syscall handler; the host handles each
syscall and tells the machine when it can continue.

For the runtime contract behind this design, see
[ADR 013: Keep syscall dispatch outside the machine](../adrs/013-host-owned-syscall-dispatch.md).
The [CLI](../../crates/cli/src/main.rs), [Pico firmware](../../crates/boards/pico/src/main.rs),
[Pico 2 firmware](../../crates/boards/pico2/src/main.rs), and
[host integrations](display.md) are working examples.

## 1. Add the runtime dependency

Add `nineto5-lang` for the machine and `nineto5-host` for the shared builtin
syscall services and dispatcher. Add `nineto5-embedded-host` when using
`embedded-hal` devices or its embedded machine runner. The host crate has
`std`, `source-map`, and SCK integration features; Pico and WebAssembly use the
shared host runtime with their own service adapters.

```toml
[dependencies]
nineto5-lang = { path = "../lang", default-features = false, features = ["alloc"] }
nineto5-host = { path = "../host", default-features = false }
nineto5-embedded-host = { path = "../embedded-host" }
```

If the host compiles 9to5 source, enable `nineto5-host`'s `sck` feature. It
provides the shared SCK configuration and builtin syscall mapping. The host
also exposes SCK's optional `parser`, `png`, `net`, `packer`, and `bf` features;
`net` and `packer` include parsing, while `bf` includes packing. Add a direct
`nineto5-sck` dependency when calling the SCK APIs yourself. A host that only
executes precompiled calendars can leave all SCK features disabled.
The language crate does not define syscall names, IDs, or service traits; it
only reports a numeric dispatch request to the host.

## 2. Choose memory and load a calendar

Create a `Machine` from a calendar image and `MachineOptions`. The fixed-size
calendar types are useful on constrained targets; other hosts can use a
compatible `Memory` implementation. Load or compile the image before starting
execution, and retain package metadata such as the source map if the host will
show source locations in diagnostics.

```rust
let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
machine.start();
```

The CLI and Pico examples show different loading strategies: the CLI loads a
package for a desktop process, while Pico can load from an SD card or embed a
calendar in firmware.

For embedded execution, `nineto5_embedded_host::run_machine` owns the shared
dispatch loop. It services syscall requests and task-root returns, then returns
when the machine waits for input, pauses, halts, or fails. The board resumes
input waits and decides how to report errors or enter a low-power state.

For embedded SPI storage, use the memory backends from
`nineto5_embedded_host::spi`: `SpiMemory`, `SpiZeroMemory`, and `SdMemory`.
These backends implement the language crate's `Memory` trait; SPI and SD-card
support is a host concern, so `nineto5-lang` has no SPI module or embedded SPI
feature.

## 3. Implement host services

`HostSyscallHandlerBuilder` needs print, read, GPIO, and time services. It can
also take `I2cService` and `SpiService` implementations.
Implement the service traits from `nineto5_host::syscall` that match the host's
capabilities:

- `PrintService` formats typed values and handles trace output; `ReadService`
  provides input and unread. Return `IoReadError::NoInput` when input may
  arrive later; the machine can wait and resume. Use `Eof` for permanent end
  of input.
- `GpioService` reads and writes numbered pins. `NullGpioService` reads low
  and ignores writes. `nineto5_embedded_host::HalGpioService` adapts
  `embedded-hal` pins; the host still chooses its concrete pin type and array.
- `TimeService` supplies sleep, local wall-clock seconds since midnight, and
  monotonic milliseconds as needed. `DefaultTimeService` selects the standard
  service with `std` and the null service without it. Embedded hosts commonly
  provide their own clock value through `local_seconds_since_midnight`.

Construct the shared builtin handler with the builder. The builder takes
owned services, so they do not need to implement `Clone`:

```rust,ignore
let builtins = HostSyscallHandlerBuilder::default()
    .print_service(print_service)
    .read_service(read_service)
    .gpio_service(gpio_service)
    .time_service(time_service)
    .build()?;
```

If the host does not support a service, use `NullPrintService`,
`NullReadService`, `NullGpioService`, or `NullTimeService` as appropriate.
These keep the service interface explicit while providing the documented
no-device behavior.

For embedded I²C, provide a fixed array of `embedded-hal` I²C buses through
`nineto5_embedded_host::HalI2cService`. The `i2cselect` syscall selects an
array index and device address in `HostReturnFrame`; subsequent `i2cread` and `i2cwrite` syscalls
operate on that selection. A host without a configured I²C service, a selected
bus, or an available bus reports a runtime error.

```rust,ignore
let i2c = HalI2cService::new([i2c_bus_0, i2c_bus_1]);
let builtins = HostSyscallHandlerBuilder::default()
    .print_service(print_service)
    .read_service(read_service)
    .gpio_service(gpio_service)
    .time_service(time_service)
    .i2c_service(Box::new(i2c))
    .build()?;

let mut machine = Machine::<_, HostReturnFrame>::from_bytecode_calendar_with_return_frame(
    memory,
    MachineOptions,
);
```

## 4. Add host-specific syscalls when needed

The language crate defines the small `SyscallHandler` dispatch contract. The
`nineto5-host` crate owns the standard `Syscall` ID enum, builtin handler, and
service traits. The `nineto5-host` `sck` feature provides the matching
source mapping and type configuration. SCK itself has no builtin syscall list:
source names, numeric IDs, and stack contracts come from the host. When
compiling with SCK, pass the same mapping whose IDs your runtime handler
implements. Start with `nineto5_host::compiler::builtin_syscall_mapping()` and
extend or change it as needed. A host that adds IDs can wrap the shared
handler; check host IDs first, then delegate unknown IDs so the builtins
continue to work:

```rust
struct HostSyscalls<P, R, G, T> {
    builtins: HostSyscallHandler<P, R, G, T>,
}

impl<P: PrintService, R: ReadService, G: GpioService, T: TimeService>
    HostSyscalls<P, R, G, T>
{
    fn dispatch<M: Memory>(
        &self,
        id: U14,
        machine: &mut Machine<M>,
    ) -> Result<Option<SyscallFlow>, MachineError> {
        if let Some(result) = self.dispatch_extra(id, machine)? {
            return Ok(Some(result));
        }
        self.builtins.dispatch(id, machine)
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

For each custom syscall, define its source name, numeric ID, stack contract,
and runtime behavior together. `SyscallMapping::insert_typed` declares
consumed input and output types; `insert_effect` also supports peeked inputs
and unconstrained values. Give each ID one consistent contract, and avoid
collisions with IDs handled by the selected runtime dispatcher.

## 5. Run, dispatch, and resume

The host owns the run loop. Whenever a syscall suspends execution, invoke the
host handler and pass its result back to the machine with the same ID. Also
handle task-root returns, input waits, halts, pauses, and errors according to
the host's UI or device model:

```rust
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

## 6. Configure execution frames and return-stack storage

`Machine` uses `DefaultReturnFrame` and a 128-entry `ReturnStackArray` unless
you select different types. To change only the capacity, choose another array
size:

```rust,ignore
type SmallMachine<M> = Machine<
    M,
    DefaultReturnFrame,
    ReturnStackArray<DefaultReturnFrame, 64>,
>;

let mut machine = SmallMachine::from_bytecode_calendar_with_return_frame(
    memory,
    MachineOptions,
);
```

The active `machine.frame` and frames saved by `consult` share the same `F`
type. A custom frame can store additional host state that must be cloned on
calls and restored on returns. It implements `Clone`, `Default`, and
`ReturnFrame`, whose getters and setters expose the current and next
instruction positions, call site, compare value, and data pointer with its
type. The frame can store these values directly or compose them into its own
private representation.

The machine's third type parameter is its return-stack storage. Custom storage
implements `ReturnStack<F>`; `ReturnStackArray<F, N>` is the provided fixed
capacity implementation. It tracks its own active length, so `Machine` does
not maintain a separate stack length. A full return stack reports
`MachineError::ReturnStackOverflow`; `MachineError::StackOverflow` refers to
the normal value stack used by `shelve` and `unshelve`.

## 7. Integrate and validate the host

Add the crate to the workspace if it belongs in this repository, document its
build and launch steps, and expose any hardware setup separately from runtime
configuration. Review these integration points before considering the host
complete:

- Calendar loading matches the selected memory size and preserves writable
  memory behavior.
- Every `DispatchRequired(id)` is handled and completed exactly once.
- Unknown custom IDs fall back to the builtin handler; truly unknown IDs
  surface as runtime errors.
- Input waits resume only when input is available, and asynchronous syscalls
  do not resume before their result is ready.
- Errors include useful host diagnostics, and source locations are shown when
  source-map metadata is available.
- Feature selection works for the host's `std` or `no_std` target.

See [text I/O and syscalls](syscalls.md) for builtin syscall behavior and
[host integrations](display.md) for notes on the existing desktop, Pico, and
browser hosts.
