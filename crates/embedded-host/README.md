# `nineto5-embedded-host`

Embedded device adapters, calendar memory backends, and a machine dispatch
loop for 9to5. The crate is `no_std` and builds on the service traits and
builtin syscall handler from `nineto5-host`.

The crate provides `EmbeddedReadService`, `HalGpioService`, `HalI2cService`,
and `HalSpiService` for `embedded-io` and `embedded-hal` devices. Its
`spi`/`memory` modules contain SPI RAM and SD-card-backed `Memory`
implementations. `Ds3231Clock` provides a shared wall-clock implementation
for DS3231-compatible I²C RTCs.

`run_machine` dispatches syscalls and handles task-root returns until the
machine reaches a waiting, paused, halted, or error status. The board remains
responsible for constructing the machine and services, resuming after input,
and reporting terminal errors:

```rust,ignore
use nineto5_embedded_host::run_machine;
use nineto5_lang::MachineStatus;

machine.start();
loop {
    match run_machine(&mut machine, &handler) {
        MachineStatus::WaitingForInput => machine.resume(),
        MachineStatus::Paused | MachineStatus::Halted => break,
        MachineStatus::Error(error) => {
            report_error(error);
            break;
        }
        MachineStatus::Running => unreachable!(),
        MachineStatus::DispatchRequired(_) | MachineStatus::TaskRootReturnRequired => {
            unreachable!()
        }
    }
}
```

Add both host crates without default features on a `no_std` target:

```toml
[dependencies]
nineto5-host = { version = "0.3", default-features = false }
nineto5-embedded-host = { version = "0.3", default-features = false }
```
