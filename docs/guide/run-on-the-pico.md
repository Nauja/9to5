# Run on the Pico

The `nineto5-pico` firmware runs 9to5 programs on RP2040 boards such as the
Raspberry Pi Pico. It can load a calendar from an SD card at startup, or embed
one in the firmware image.

## Build with an embedded program

Install the Rust target for the RP2040's Cortex-M0+ CPU:

```sh
rustup target add thumbv6m-none-eabi
```

Set `NINETO5_PICO_EMBEDDED_CALENDAR` to a `.9t5` source file or `.9t5c`
package, then build the firmware with the `embedded-calendar` feature. A
`.9t5` file is compiled as part of the build.

```sh
NINETO5_PICO_EMBEDDED_CALENDAR=public/examples/blink.9t5 \
  cargo build --release --target thumbv6m-none-eabi \
  -p nineto5-pico --features embedded-calendar --bin 9to5-pico
```

The schedule's `memory` header selects the runtime memory profile. Each
profile name gives total ROM-plus-RAM capacity. Base profiles allocate 80% to
ROM and 20% to RAM; `ram` profiles split capacity evenly. The build copies the compiled package into flash;
at startup, the firmware copies its ROM image and RAM into SRAM and runs the
mutable SRAM copy.

## Flash and debug from VS Code

Open the repository root in VS Code and select **Debug 9to5 Pico**. The
provided build task embeds `public/examples/blink.9t5`; the launch configuration
uses `probe-rs-debug` to flash and start the program through an SWD debug probe.
To use another program, change `NINETO5_PICO_EMBEDDED_CALENDAR` in
`.vscode/tasks.json` to its `.9t5` or `.9t5c` path. The task's ELF output is
`target/thumbv6m-none-eabi/debug/9to5-pico`.

## Load a calendar from an SD card

Build without `embedded-calendar` to use the SD startup path:

```sh
cargo build --release --target thumbv6m-none-eabi \
  -p nineto5-pico --features firmware --bin 9to5-pico
```

That firmware expects `CALENDAR.9T5C` at the root of an MBR-partitioned FAT
card. It uses SPI0 with GP16 MISO, GP17 chip select, GP18 SCK, and GP19 MOSI.

## Read serial output

The Pico firmware writes text output and machine errors to UART0 at 115200 baud.
UART0 uses GP0 for TX and GP1 for RX. Connect a 3.3 V USB-to-serial adapter
with a shared ground (Pico GP0 to adapter RX; Pico GP1 to adapter TX), then
open the serial port at 115200 baud. This is UART output, not USB serial from
the Pico's USB connector.

## Four-digit UTC clock example

[`pico-seven-segment-clock.9t5`](/examples/pico-seven-segment-clock.9t5)
drives a bare, multiplexed, common-cathode four-digit display. It uses GP2–GP8
for segments A–G, each with a current-limiting resistor. GP9–GP12 drive the
four digit commons, left to right, through active-high NPN or logic-level NMOS
low-side switches. Use suitable base or gate resistors and pull-downs, share
ground, and choose the LED supply and resistors so the Pico pins, drivers, and
display remain within their current and voltage ratings. Leave the decimal
points and colon disconnected. This wiring does not apply to TM1637 or MAX7219
modules, which have their own controllers.

The optional `rtc-clock` feature reads time from a DS3231-compatible RTC module
over I2C1 (GP14 SDA, GP15 SCL, address `0x68`). Connect the module's 3.3 V,
ground, SDA, and SCL pins to the Pico. The RTC must be set to UTC; its battery
keeps time across Pico resets. The `time` syscall reports a runtime error if
the RTC cannot be read or its oscillator-stop flag indicates invalid time.
Without this feature, the `time` syscall reports a runtime error on Pico.

From the repository root, build the example with:

```sh
NINETO5_PICO_EMBEDDED_CALENDAR="$(pwd)/public/examples/pico-seven-segment-clock.9t5" \
  cargo build --release --target thumbv6m-none-eabi \
  -p nineto5-pico --features embedded-calendar,rtc-clock --bin 9to5-pico
```
