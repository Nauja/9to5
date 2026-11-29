# nineto5-cli

The `9to5` command-line host. The default build includes the terminal calendar
UI and SCK source/package commands; a no-default-features build is a small
runner for compiled calendar packages.

## Full CLI

From the workspace root, run source schedules, compiled `.9t5c` packages, or
PNG calendars with:

```sh
cargo run -p nineto5-cli -- run path/to/schedule.9t5
cargo run -p nineto5-cli -- run path/to/schedule.9t5c
cargo run -p nineto5-cli -- run path/to/calendar.png
```

The SCK-enabled CLI also runs Brainfuck and Ook! source directly, and can open
programs in the terminal UI or inspect them with `info`:

```sh
cargo run -p nineto5-cli -- open path/to/program.bf
cargo run -p nineto5-cli -- info path/to/program.ook
cargo run -p nineto5-cli -- pack path/to/schedule.9t5
```

Source dependencies are resolved next to the entry schedule first, then under
`$NINETO5_HOME/schedules/`. Set `--home-dir` to choose another fallback
directory.

## Slim runner

Build without the default features to omit clap, the terminal UI, and SCK
commands. This binary accepts a single `.9t5c` or packaged PNG path:

```sh
cargo build --release -p nineto5-cli --bin 9to5 --no-default-features
./target/release/9to5 path/to/calendar.9t5c
```

## Build

From the workspace root:

```sh
cargo check -p nineto5-cli --bin 9to5
```

## License

MIT. See the repository [license text](../../LICENSE).
