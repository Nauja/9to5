# `nineto5-host`

Shared host-side syscall IDs, builtin dispatch, and device service interfaces
for the 9to5 runtime. Use this crate when embedding `nineto5-lang` in an
application or on a board that needs the standard print, input, GPIO, time, or
BCD time behavior. The optional `embedded` feature also provides indexed I²C
buses for the standard I²C syscalls.

The language crate deliberately leaves syscall IDs and device behavior to its
host. `nineto5-host` provides the standard `Syscall` enum and
`HostSyscallHandler`; hosts can supply their own services or handle custom
IDs before delegating to the builtin handler. With its `sck` feature, the
crate also provides the matching source mapping and type registrations.

## Features

- `std` (default) enables standard input/output and desktop time services. The
  standard `time` syscall uses the operating system's local timezone.
- `source-map` (default) enables source-aware trace output and the language
  source-map metadata. It can be disabled for smaller embedded builds.
- `embedded` enables adapters for `embedded-io` input, `embedded-hal` digital
  GPIO pins, `embedded-hal` I²C buses, and SPI/SD-card-backed `Memory`
  implementations. It can be used without `std`.
- `sck` enables the shared SCK compiler setup and builtin syscall mapping,
  including parsing support. `parser` is an alias for `sck`.
- `parser`, `png`, `net`, `packer`, and `bf` enable the matching SCK feature
  individually. `net` and `packer` also enable parsing; `bf` enables packing.
  Features that need a host compiler imply `std` and source maps.

Disable default features for a `no_std` target:

```toml
[dependencies]
nineto5-lang = { version = "0.3", default-features = false, features = ["alloc"] }
nineto5-host = { version = "0.3", default-features = false, features = ["embedded"] }
```

For source compilation on a `std` host, enable `sck`:

```toml
nineto5-host = { version = "0.3", features = ["sck"] }
```

Select only the optional SCK integrations you need, for example:

```toml
nineto5-host = { version = "0.3", default-features = false, features = ["parser", "net"] }
```

## Configure builtin services

The handler builder accepts implementations of `PrintService`, `ReadService`,
`GpioService`, and `TimeService`. With `embedded`, it can also take an
`I2cService`. The crate exports standard and null implementations, along with
embedded adapters where enabled.

```rust,ignore
use nineto5_host::syscall::{
    HostSyscallHandlerBuilder, NullGpioService, StdReadService, StdTimeService,
    StdoutWriter, WritePrintServiceBuilder,
};

let print = WritePrintServiceBuilder::default()
    .writer(StdoutWriter)
    .build()?;
let builtins = HostSyscallHandlerBuilder::default()
    .print_service(print)
    .read_service(StdReadService::default())
    .gpio_service(NullGpioService)
    .time_service(StdTimeService)
    .build()?;
```

## Host return frame

`HostReturnFrame` implements the language `ReturnFrame` contract and adds a
selected I²C bus and seven-bit device address. A `consult` saves that selection
with the rest of the execution frame, and `return` restores it. Use this frame
when creating a machine for host syscalls that need persistent I²C selection:

```rust,ignore
let mut machine = Machine::<_, HostReturnFrame>::from_bytecode_calendar_with_return_frame(
    memory,
    MachineOptions,
);
```

The selection starts unset. Hosts can inspect it with `i2c_bus()` and
`i2c_device_address()`, update it with `select_i2c_device(bus, address)`, or
clear it with `clear_i2c_device()`.

## Builtin types and records

With `sck` enabled, the host crate provides the standard compiler setup
in `nineto5_host::compiler`; it uses the standard primitive table assignment in
`nineto5_host::types::BUILTIN_TYPES` and the standard host record definitions
in `BUILTIN_RECORDS`. The builtin `Bcd` record is defined alongside the time
syscall in `syscall::bcd`; the compiler integration registers these host
definitions with SCK. An embedding host can use this configuration as a
starting point, or supply a different type table and record set to its
compiler setup.

```rust,ignore
let options = nineto5_host::compiler::compile_options();
let package = nineto5_sck::compile_path_with_setup(
    "program.9t5",
    &options,
    |compiler| {
        nineto5_host::compiler::configure_compiler(compiler)?;
        Ok(())
    },
)?;
```

For `no_std` builds, provide the services appropriate to the target or use the
null services. See the [host integration guide](https://github.com/Nauja/9to5/blob/main/docs/guide/adding-a-host.md)
for loading calendars, dispatching calls, and resuming the machine.

## Modules

- `syscall::print`, `read`, `gpio`, and `time` define service traits and
  implementations.
- `syscall::bcd` defines the builtin `Bcd` record and its type registry.
- `syscall::handler` exposes the builtin dispatcher and builder.
- `syscall::Syscall` defines the standard builtin syscall IDs.
- `syscall::BUILTIN_SYSCALL_DOCUMENTATION` provides descriptions for tooling.
- `value_format` formats typed values from calendar memory for debuggers and
  other host-side tools.
- `types` lists the standard primitive descriptors and builtin host records.
- `spi` provides `SpiMemory`, `SpiZeroMemory`, and `SdMemory` adapters for
  embedded calendar storage.
