# 9to5 Pico 2 (RP2350)

No-std UART and memory support for running 9to5 on the Raspberry Pi Pico 2
(RP2350). Shared syscall dispatch and service traits come from
`nineto5-host`; hardware adapters and the machine run loop come from
`nineto5-embedded-host`.

`EmbeddedReadService<R>` wraps an `embedded-io` UART reader that implements
`Read`. UART output uses `WritePrintService<W>` with the UART writer as its
`fmt::Write` backend.

The `firmware` feature enables the RP2350 firmware binary. It targets the
Cortex-M33 target `thumbv8m.main-none-eabihf` and includes the image definition
required by the RP2350 boot ROM.

The default firmware loads a calendar from an SD card into SRAM at startup.
The `embedded-calendar` feature instead embeds a compiled package in flash and
copies its ROM image and dedicated RAM into SRAM. In both modes, the machine
runs from the mutable SRAM calendar. The SPI calendar backend (`SdMemory`,
`SdBlockDevice`, and `SD_BLOCK_SIZE`) comes from `nineto5-embedded-host`.

To embed a calendar, set `NINETO5_PICO2_EMBEDDED_CALENDAR` to a `.9t5` source
schedule or `.9t5c` package and enable `embedded-calendar`:

```sh
NINETO5_PICO2_EMBEDDED_CALENDAR="$(pwd)/public/examples/hello.9t5" \
  cargo build --release --target thumbv8m.main-none-eabihf \
  -p nineto5-pico2 --features firmware,embedded-calendar --bin 9to5-pico2
```

The schedule's `memory` header selects the runtime memory profile. `vec` is
not supported because the Pico 2 firmware uses fixed-size memory. Base
profiles allocate 80% of total storage to ROM and 20% to RAM; larger `ram`
profiles split memory evenly.

Build without `embedded-calendar` to load `CALENDAR.9T5C` from an SD card:

```sh
cargo build --release --target thumbv8m.main-none-eabihf \
  -p nineto5-pico2 --features firmware --bin 9to5-pico2
```

The firmware initializes UART0 on GPIO0/GPIO1 at 115200 baud and uses SPI0 on
GP16 MISO, GP17 CS, GP18 SCK, and GP19 MOSI for the SD card. The card should
have an MBR partition with a FAT filesystem. The crate provides a 2 MiB flash
linker layout, which is a safe default for Pico 2 boards with 4 MiB flash.

Optional `rtc-clock` and `pimoroni` features enable the DS3231-compatible RTC
path described in the [Pico guide](../../docs/guide/run-on-the-pico.md).

License: MIT.
