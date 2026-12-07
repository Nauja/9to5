# CLI Usage

After downloading the [CLI](downloads.md), run a source schedule directly or
open it in the terminal UI:

```sh
9to5 run public/examples/hello.9t5
9to5 open public/examples/hello.9t5
```

The CLI can also run schedules and compiled calendars directly over HTTP(S):

```sh
9to5 run https://example.com/schedules/hello.9t5
9to5 run https://example.com/builds/hello.9t5c
```

For a remote source schedule, dependencies are fetched from the same URL
directory before the configured schedule home is checked.

Use the standalone [SCK](downloads.md#9to5-sck) to compile a source schedule,
then run and inspect the resulting package:

```sh
9to5-sck pack public/examples/hello.9t5 --output hello.9t5c
9to5 run hello.9t5c
9to5-sck info --full hello.9t5c
```

To create a PNG calendar with the compiled package embedded, add `--png`:

```sh
9to5-sck pack public/examples/hello.9t5 --png --output hello.png
```

The full CLI also provides the SCK commands. See [Run and package
schedules](running-and-packaging.md) for dependencies, package formats, and
more options; use `9to5 --help` or `9to5-sck --help` for command help.
