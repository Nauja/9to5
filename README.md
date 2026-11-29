# 9to5

9to5 is an esoteric language and a general-purpose 7-bit CPU where scheduling
is programming. Its memory is a calendar: each day has seven working-hour
slots, each event is an instruction, and labels name addresses. The CPU follows
those events in time order, so control flow and data live in the same calendar.

> [!WARNING]
> **9to5 is under heavy development.** It runs, but major changes and breaking
> changes are expected.

Read the [documentation](https://nauja.github.io/9to5/docs/) for language
guides and reference material.

## A language close to the machine

The instruction set takes inspiration from the 6502. Instructions and control
flow stay explicit, and simple operations remain small. 9to5 also has combined
instructions that make common tasks easier to express, at the cost of a larger
program image. Programmers can see and count the opcodes their programs use.

Labels can declare numeric, array, pointer, and record types. Records have the
layout of C structs: fields occupy consecutive memory, with no classes,
inheritance, or runtime object model. Values pushed with `shelve` carry their
type; `unshelve` can convert between numeric widths while protecting adjacent
memory.

## Small programs, many hosts

The Schedule Compiler Kit (SCK) compiles source into compact calendar images
with bytecode, type information, labels, and data. Programs can run in the
cross-platform CLI, in the browser, or embedded in a host application. The
runtime can also target memory-constrained devices such as the Raspberry Pi
Pico.

## Downloads

Download the latest release for your platform:

| Build | Linux | macOS (Apple Silicon) | Windows |
| --- | --- | --- | --- |
| 9to5 CLI | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-linux-x86_64) | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-macos-aarch64) | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-windows-x86_64.exe) |
| 9to5 CLI (Slim) | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-linux-x86_64-slim) | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-macos-aarch64-slim) | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-windows-x86_64-slim.exe) |
| 9to5-sck | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-sck-linux-x86_64) | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-sck-macos-aarch64) | [Download](https://github.com/Nauja/9to5/releases/latest/download/9to5-sck-windows-x86_64.exe) |

The full CLI includes the terminal UI and SCK commands. The slim CLI omits
both; use it to run `.9t5c` packages and PNG calendars. `9to5-sck` compiles and
packages source schedules without the full CLI.

## Try it

From this directory, check the Rust workspace and run a sample program:

```sh
cargo check --workspace
cargo run -p nineto5-cli -- run public/examples/hello.9t5
```

Open a program in the terminal UI with `cargo run -p nineto5-cli -- open
public/examples/hello.9t5`.

The website includes an editor and player for trying programs in the browser.
Start its development server from the repository root with
`npm run language:website`, or build it from here with
`npm run build --workspace 9to5-website`. The site builds its WebAssembly
modules as part of those commands.

Explore the [examples](public/examples/), [language guide](docs/guide/), and
[instruction set](public/9to5_instruction_set.html).

## License

MIT. See [`LICENSE`](LICENSE).
