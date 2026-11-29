# nineto5-cli

Headless execution and a terminal calendar UI for the 9to5 language. This
crate has no graphical host adapter; host-specific syscall names and
implementations belong to integrating hosts.

## Usage

Run a compiled `.9t5c` calendar or a PNG calendar with stdin/stdout:

```sh
cargo run -p nineto5-cli -- run path/to/schedule.9t5c
cargo run -p nineto5-cli -- run path/to/schedule.png
```

Open a schedule in the interactive terminal calendar and run it there:

```sh
cargo run -p nineto5-cli -- open path/to/schedule.9t5c
cargo run -p nineto5-cli -- open path/to/program.bf
cargo run -p nineto5-cli -- open path/to/program.ook
```

Inspect a source or compiled calendar:

```sh
cargo run -p nineto5-cli -- info path/to/schedule.9t5c
cargo run -p nineto5-cli -- info path/to/program.bf
cargo run -p nineto5-cli -- info path/to/program.ook
```

The default CLI also compiles source schedules and exposes the SCK commands.
Disable default features for a slim build that accepts only `.9t5c` and calendar
`.png` inputs:

```sh
cargo run -p nineto5-cli -- run path/to/schedule.9t5
cargo run -p nineto5-cli -- pack path/to/schedule.9t5
cargo run -p nineto5-cli -- unpack path/to/schedule.9t5c
cargo run -p nineto5-cli -- info path/to/schedule.9t5c
cargo run -p nineto5-cli -- format path/to/schedule.9t5
cargo run -p nineto5-cli -- convert path/to/source.bf
```

Source schedules use numeric `dispatch` operands; a host application can
supply its own syscall mapping and syscall service.

## Build

From the repository root:

```sh
cargo check --manifest-path language/Cargo.toml -p nineto5-cli
```

The default `tui` feature enables the interactive `open` command, and the
default `sck` feature enables source compilation and the `pack`, `unpack`,
`info`, `format`, and `convert` commands. Build a slim CLI with
`--no-default-features`; that build omits both feature sets.

## License

MIT. See [`../../LICENSE`](../../LICENSE).
