# Run and package schedules

The language runner executes source schedules or compiled calendars. The CLI
also provides commands for packaging and inspecting schedules.

## Run a schedule

```sh
9to5 run path/to/schedule.9t5
9to5 run path/to/schedule.9t5c
9to5 run path/to/program.bf
9to5 run path/to/program.ook
```

The language runner accepts source text and compiled `.9t5c` calendars. Use `--max-steps N` to stop after a bounded number of machine steps. Open the terminal calendar interface with:

```sh
9to5 open path/to/schedule.9t5
9to5 open path/to/program.bf
9to5 open path/to/program.ook
```

## Pack and inspect

```sh
9to5-sck pack path/to/schedule.9t5
9to5-sck info path/to/schedule.9t5c
9to5-sck info path/to/program.bf
9to5-sck info path/to/program.ook
```

By default, `pack` chooses the output format from the output extension or writes a `.9t5c` calendar. `--png` writes a calendar image with the compiled calendar embedded; `--png-single-month` limits the rendered image while keeping the embedded calendar complete. `--no-source` omits source text from the compiled calendar, while `--no-source-map` omits per-instruction source metadata. `info` reports entry metadata, total memory use, ROM and RAM use, type and label totals, and schedule details. `--schedules` adds per-schedule labels and optional metadata.

When a source schedule does not specify `memory`, `pack` selects the smallest
fixed profile that fits its ROM and RAM requirements. If an explicitly selected
profile is too small, `pack` prints the concise memory report against that
profile's limits, highlighting every section that exceeds its limit.

The `.9t5c` package contains a compiled ROM image and dedicated RAM, with
optional source-map data after them:

```text
┌──────────────────────────────────────────┐
│ Magic: "9T5C"                            │
├──────────────────────────────────────────┤
│ Version: 1-byte length + UTF-8 text      │
├──────────────────────────────────────────┤
│ Calendar type: one byte                  │
├──────────────────────────────────────────┤
│ ROM image: fixed U14-word image          │
│   metadata, types, labels, and program     │
├──────────────────────────────────────────┤
│ RAM length: 2 bytes + dedicated RAM      │
├──────────────────────────────────────────┤
│ Optional map: 4-byte length + payload    │
└──────────────────────────────────────────┘
```

With `pack --png`, the `.9t5c` package is base64-encoded in a PNG `tEXt`
chunk under the `9to5` keyword. The chunk is placed immediately before `IEND`:

```text
PNG file
┌──────────────────────────────────────────┐
│ PNG signature                            │
├──────────────────────────────────────────┤
│ IHDR chunk: image dimensions and format  │
├──────────────────────────────────────────┤
│ IDAT chunks: compressed calendar pixels  │
├──────────────────────────────────────────┤
│ ... other PNG chunks ...                 │
├──────────────────────────────────────────┤
│ tEXt chunk                               │
│   keyword: "9to5" + NUL                  │
│   text: base64-encoded .9t5c package     │
├──────────────────────────────────────────┤
│ IEND chunk                               │
└──────────────────────────────────────────┘
```

Each PNG chunk also has a length and CRC. The visible calendar is the PNG
image; the embedded package lets `9to5` recover and run the compiled schedule.

`unpack` extracts source files when the package contains them. If source text was omitted during packing, it cannot be restored from the package.

For example, `info` summarizes the Records schedule used in the [memory
model guide](memory-model.md):

```sh
9to5-sck info public/examples/docs/data-types/records.9t5
```

```text
Name: Records
Memory: 128 / 512 B (25.00%)
ROM: 62 / 204 W (30.39%)
Types: 11 / 16 (68.75%)
Labels: 2 / 16 (12.50%)
Program: 12 / 107 W (11.21%)
RAM: 4 / 104 B (3.85%)
Schedules:
└── Records
    ├── Start: 0x0000
    └── Memory: 46 / 124 B (37.10%)
```

## Dependencies

Dependencies are named in the source header's `schedules` list. The compiler
first looks beside the entry schedule for `{name}.9t5`, then in
`$NINETO5_HOME/schedules/{name}.9t5`. If `NINETO5_HOME` is unset, it uses the
configured home directory. Dependencies are loaded recursively. For a
repository checkout, set `NINETO5_HOME` to the repository root, which contains
the `schedules` directory.

When a schedule is packed, its dependency sources are compiled into the same calendar. The resulting package can run without resolving those dependencies again.

## Run or convert Brainfuck and Ook!

With the default `bf` feature, the CLI runs Brainfuck (`.b`, `.bf`) and Ook!
(`.ook`) files directly. You can also convert them to a standalone 9to5 text
schedule when you want to inspect or reuse the generated program:

```sh
9to5 run source.bf
9to5 run source.ook
9to5 convert source.bf --output converted.9t5
9to5 run converted.9t5
```

The converter stores its 256-cell tape as a typed character array and packs up
to seven straight-line instructions into each working day. Loop destinations
begin a new day so their code labels remain valid. See [ADR
012](../adrs/012-brainfuck-schedule-conversion.md).

## Help

For every command and option, run `9to5 --help` or `9to5 <command> --help`.
