# 9to5 Pico (RP2040)

No-std UART and memory support for running 9to5 on the Raspberry Pi Pico
(RP2040).
Shared syscall dispatch and service traits come from `nineto5-host`; hardware
adapters and the machine run loop come from `nineto5-embedded-host`.

`EmbeddedReadService<R>` from `nineto5-embedded-host` wraps an `embedded-io`
UART reader that implements `Read`. UART output uses `WritePrintService<W>` with the UART writer as its
`fmt::Write` backend.

The default firmware loads a calendar from an SD card into SRAM at startup. The
`embedded-calendar` feature instead embeds a compiled package in flash and
copies its ROM image and dedicated RAM into matching SRAM storage at startup.
For embedded builds, the calendar profile is selected from the package (`4k`,
`8k`, `16k`, or `32k`). The profile name gives total storage; base profiles
allocate 80% to ROM and 20% to RAM. In both modes, the machine runs from the mutable
SRAM calendar; it does not access the SD card or embedded flash image during
execution.

## Firmware features and targets

The `firmware` feature enables the RP2040 firmware binary. It targets the
Cortex-M0+ target `thumbv6m-none-eabi` and includes the RP2040 second-stage
boot loader.

The firmware initializes UART0 on GPIO0/GPIO1 at 115200 baud. By default it mounts a
FAT SD card on SPI0 (GP16 MISO, GP17 CS, GP18 SCK, GP19 MOSI) and loads
`CALENDAR.9T5C` from the root. The card should have an MBR partition with a FAT
filesystem. The binary reserves a 128 KiB allocator heap for runtime metadata;
it uses the machine's default fixed 128-frame return stack.
The SPI calendar backend (`SdMemory`, `SdBlockDevice`, and `SD_BLOCK_SIZE`)
comes from `nineto5-embedded-host`. The embedded crate also provides HAL-backed
GPIO, I²C, SPI, and input services. `nineto5-lang` supplies the `Memory` trait.

Enable `rtc-clock` to read the clock value from a DS3231-compatible RTC at I2C
address `0x68`, using I2C0 on GP4 (SDA) and GP5 (SCL) by default. Enable
`pimoroni` as well to use the labeled I2C terminal on the Pico Explorer Base
(GP20 SDA, GP21 SCL). The `time` syscall reports an error if the RTC cannot be read.
The RTC has no timezone conversion: the syscall returns the time stored on the
device. An invalid RTC is initialized to 2000-01-01 17:00:00 UTC; set the RTC
to local time if the program should display local time.

To embed a calendar instead, set `NINETO5_PICO_EMBEDDED_CALENDAR` to either a
`.9t5` source schedule or a `.9t5c` package, then enable `embedded-calendar`.
Source schedules are compiled by SCK during the host build. The calendar type
in the source header or package determines the runtime storage size. Select
`128`, `256`, `512`, `1k`, `2k`, `ram256`, `ram512`, `ram1k`, `ram2k`, `4k`,
`8k`, `16k`, `32k`, `ram4k`, `ram8k`, `ram16k`, `ram32k`, or `vec` in the schedule header. The Pico
firmware requires a fixed profile, so `vec` is not supported. Base profiles
allocate 80% of total storage to ROM and 20% to RAM. Larger `ram` profiles
split memory evenly; the `128` profile is rebalanced to fit its required type
table. It has 10 type slots, two label slots, 14 program words, and 10 RAM bytes.
The other fixed profiles support at least one custom type and three labels:

```sh
NINETO5_PICO_EMBEDDED_CALENDAR="$(pwd)/public/examples/hello.9t5" \
  cargo build --release --target thumbv6m-none-eabi \
  -p nineto5-pico --features firmware,embedded-calendar --bin 9to5-pico
```

The build embeds only the selected calendar ROM image and RAM, so package
source-map data is not placed in flash. The feature omits SD-card initialization and fails the
build when the input is missing or malformed.

Build the firmware with:

```sh
cargo build --release --target thumbv6m-none-eabi \
  -p nineto5-pico --features firmware --bin 9to5-pico
```

The crate supplies the Pico's 2 MiB flash linker layout. Flash the resulting
ELF/UF2 with the tool used by your board setup.

License: MIT.
