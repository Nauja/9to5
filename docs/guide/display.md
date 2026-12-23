# Host integrations

The language runtime is a portable interpreter, not an operating system or a
graphics framework. A host supplies memory, input and output services, and any
hardware or UI behavior that a program needs. The same compiled calendar can
therefore run in a desktop process, on a Raspberry Pi Pico, or in a browser,
with each host adapting the machine to its environment.

## The host boundary

`Machine` runs against a `Memory` implementation and receives host services.
The memory backend owns the calendar image; the machine reads and writes it
through the `Memory` interface. A host can use one of the fixed-size calendar
types or provide another backend with the same interface. The runtime advances
one instruction at a time or runs until it reaches a waiting, paused, halted,
error, or `DispatchRequired(id)` state. The host owns the `SyscallHandler` and
dispatches the request with `handler.dispatch(id, &mut machine)`, then passes
the ID and result to `machine.complete_pending_syscall(id, result)`. It can leave the
request pending while waiting for a device or other asynchronous operation.
Task-root returns use the same host boundary through
`MachineStatus::TaskRootReturnRequired`.

Built-in syscall behavior, the `Syscall` ID enum, and service traits live in
the `nineto5-host` crate; Pico and WebAssembly reuse that implementation with
platform-specific service adapters. `nineto5-lang` only defines the dispatch
contract. SCK accepts syscall names, IDs, and stack contracts from its host.
The host crate provides a mapping for its shared builtins through
`nineto5_host::compiler::builtin_syscall_mapping()`. A host that adds syscall IDs can wrap
`HostSyscallHandler`: try the host's IDs first, then delegate unrecognized
IDs to the builtin handler. The compile-time mapping and runtime dispatcher
must agree on IDs and stack behavior. The host can provide `GpioService` for
the GPIO instructions and `TimeService` for clock and delay behavior. For a custom
display or other device API, the host defines the syscall numbers and stack
argument layout, then implements those operations in its handler. The graphics
buffer, presentation timing, and input polling belong to that host.

## Desktop PC

The CLI is the desktop host. It loads a compiled calendar package into the
machine, connects text syscalls to standard input and output, and reports
errors with source locations when source-map data is available. The terminal
UI adds an interactive calendar and printer view around the same runtime. It
does not provide a built-in pixel display API; a desktop application that
needs graphics can embed the language runtime and implement its own host
syscalls.

For example, run a source schedule from the repository with:

```sh
cargo run -p nineto5-cli -- run public/examples/hello.9t5
```

The CLI and its terminal UI are useful host references: they show how the
machine is created with an I/O service and how host-facing errors and traces
are presented.

## Raspberry Pi Pico

The `nineto5-pico` and `nineto5-pico2` crates are `no_std` hosts for RP2040 and
RP2350 boards. Each connects machine text I/O to UART0 and implements GPIO
syscalls using the chip's GPIO pins. The firmware initializes the hardware,
loads a calendar, and runs the machine directly.

The firmware can load a `.9t5c` package from an SD card at startup, or embed a
`.9t5` source schedule or `.9t5c` package into flash at build time. The
embedded build selects a fixed runtime calendar profile from the package,
copies its ROM image and dedicated RAM into SRAM at startup, and executes
there. The `4k`, `8k`, `16k`, and `32k` profiles
give the profile name as total storage. Base profiles allocate 80% to ROM,
and larger `ram` profiles split it evenly. The `128` profile is rebalanced to
fit its required type table. See
[Run on the Pico](run-on-the-pico.md) for build, flash, and serial-monitor
instructions.

This arrangement keeps platform details in the host: the language machine
does not know how UART or a physical pin is implemented. A different board
can provide its own I/O and GPIO services while using the same instruction
runtime.

## Web browser

The website compiles and runs schedules in WebAssembly. The SCK WebAssembly
module compiles source into a package and exposes a machine interface to the
JavaScript player. The player supplies input, collects printed output, steps
or paces execution, and maps the running instruction back to its source line.
Its calendar and printer are browser UI, not display syscalls built into the
language.

An application can use the SCK WebAssembly API directly to compile and run
schedules, or reuse the React player for its controls and calendar view. To
embed the hosted player in a page, see [Embed on the web](embed-on-the-web.md).

## Choosing an integration

Use the CLI when a program should run as a desktop command or in the terminal
UI. Use the Pico host when the program should run on RP2040 or RP2350 hardware with
bounded memory and direct GPIO access. Use the WebAssembly runtime when
compilation and execution should happen in a browser. In each case, the
language instructions stay the same; the host determines how input, output,
hardware, and presentation connect to them.
