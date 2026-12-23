# Run on the Pico and Pico 2

The RP2040 and RP2350 firmware live in separate board crates:
`nineto5-pico` for Raspberry Pi Pico and `nineto5-pico2` for Pico 2. Build the
Pico for Cortex-M0+ with `thumbv6m-none-eabi`, or Pico 2 for Cortex-M33 with
`thumbv8m.main-none-eabihf`. Each can load a calendar from an SD card or embed
one in the firmware image.

## Build with an embedded program

Install the RP2040 target and set `NINETO5_PICO_EMBEDDED_CALENDAR` to a `.9t5`
source file or `.9t5c` package. Source schedules are compiled during the
firmware build.

```sh
rustup target add thumbv6m-none-eabi
```

```sh
NINETO5_PICO_EMBEDDED_CALENDAR="$(pwd)/public/examples/blink.9t5" \
  cargo build --release --target thumbv6m-none-eabi \
  -p nineto5-pico --features firmware,embedded-calendar --bin 9to5-pico
```

For Pico 2, install its Cortex-M33 target and use its separate crate and
environment variable:

```sh
rustup target add thumbv8m.main-none-eabihf
NINETO5_PICO2_EMBEDDED_CALENDAR="$(pwd)/public/examples/blink.9t5" \
  cargo build --release --target thumbv8m.main-none-eabihf \
  -p nineto5-pico2 --features firmware,embedded-calendar --bin 9to5-pico2
```

The schedule's `memory` header selects the runtime memory profile. Each
profile name gives total ROM-plus-RAM capacity. Base profiles allocate 80% to
ROM and 20% to RAM; larger `ram` profiles split capacity evenly. The `128`
profile is rebalanced to fit the required type table. The build copies the
compiled package into flash;
at startup, the firmware copies its ROM image and RAM into SRAM and runs the
mutable SRAM copy.

## Flash and debug from VS Code

Open the repository root in VS Code and select **Debug 9to5 Pico**. The
provided build task targets RP2040 and embeds `public/examples/blink.9t5`; the
launch configuration uses `probe-rs-debug` to flash and start the program
through an SWD debug probe.
To use another program, change `NINETO5_PICO_EMBEDDED_CALENDAR` in
`.vscode/tasks.json` to its `.9t5` or `.9t5c` path. The task's ELF output is
`target/thumbv6m-none-eabi/debug/9to5-pico`.

## Load a calendar from an SD card

Build without `embedded-calendar` to use the SD startup path:

```sh
cargo build --release --target thumbv6m-none-eabi \
  -p nineto5-pico --features firmware --bin 9to5-pico
```

For Pico 2, use the separate `nineto5-pico2` package:

```sh
cargo build --release --target thumbv8m.main-none-eabihf \
  -p nineto5-pico2 --features firmware --bin 9to5-pico2
```

That firmware expects `CALENDAR.9T5C` at the root of an MBR-partitioned FAT
card. It uses SPI0 with GP16 MISO, GP17 chip select, GP18 SCK, and GP19 MOSI.
The SPI-backed calendar memory adapter is provided by
`nineto5_embedded_host::spi::SdMemory`; the
language crate defines the `Memory` interface it implements.

## Read serial output

The Pico firmware writes text output and machine errors to UART0 at 115200 baud.
UART0 uses GP0 for TX and GP1 for RX. Connect a 3.3 V USB-to-serial adapter
with a shared ground (Pico GP0 to adapter RX; Pico GP1 to adapter TX), then
open the serial port at 115200 baud. This is UART output, not USB serial from
the Pico's USB connector.

## Four-digit UTC clock example

The optional `rtc-clock` feature reads time from a DS3231-compatible RTC module
at address `0x68`. By default it uses the common Pico I2C0 pins GP4 SDA and
GP5 SCL. Enable the `pimoroni` feature to use the Pico Explorer Base's labeled
I2C terminal on GP20 SDA and GP21 SCL. Connect the module's 3.3 V, ground, SDA,
and SCL pins to the selected pins.
If the RTC time is invalid or its oscillator-stop flag is set, the firmware
initializes it to 2000-01-01 `17:00:00` UTC; the clock then advances from that
fixed starting point. The RTC has no timezone conversion, so the `time`
syscall returns its stored clock value directly. Set it to UTC for the example
shown here, or to local time if your program should display local time. Its
battery keeps time across Pico resets. The `time` syscall reports a runtime
error if the RTC cannot be read. Without this feature, it reports a runtime
error on Pico.

The [pico-time.9t5](https://github.com/Nauja/9to5/blob/main/public/examples/pico-time.9t5)
example uses the reusable [TM1637.9t5](https://github.com/Nauja/9to5/blob/main/schedules/TM1637.9t5)
dependency to display `HH:MM` on a TM1637 four-digit module. Its public
`TM1637.DisplayTime` routine consumes the minute value first, then the hour
value from the stack. Connect module DIO to GP4 and CLK to GP3 on the Pico
Explorer Base; the RTC uses its labeled GP20/GP21 I2C terminal with `pimoroni`.
Build it with:

```sh
NINETO5_PICO_EMBEDDED_CALENDAR="$(pwd)/public/examples/pico-time.9t5" \
  NINETO5_HOME="$(pwd)" \
  cargo build --release --target thumbv6m-none-eabi \
  -p nineto5-pico --features firmware,embedded-calendar,rtc-clock,pimoroni --bin 9to5-pico
```

For Pico 2, use `NINETO5_PICO2_EMBEDDED_CALENDAR`, target
`thumbv8m.main-none-eabihf`, package `nineto5-pico2`, binary `9to5-pico2`, and
the same firmware feature list.
