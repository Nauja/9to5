# Write your first schedule

This small schedule prints `Hello, 9to5!`. It demonstrates a labeled entry point,
a typed character-array label, and printing a typed value from the stack.

<!-- example: hello.9t5 -->

The embedded source comes from `public/examples/hello.9t5`. Run it from the
repository root with the CLI:

```sh
9to5 run public/examples/hello.9t5
```

## How it runs

`Print` labels the two instructions: `shelve &Message` pushes the typed
character array, and `println` prints it followed by a newline. `Message` stores
the string in its declared `char[]` type. The code and data labels can appear on
different calendar days, while the program runs from the `Print` entry point.

The first calendar block must start with an absolute date. Later label-only headers such as `Update:` continue on the next available day. Execution starts at the entry schedule's `Main` code label when present, otherwise at its first instruction. Labels are capitalized so they remain visually distinct from lowercase instruction names. A label beginning with `_` is private to its schedule.

For the CLI commands, dependency lookup, and package formats, see [running and packaging](running-and-packaging.md).
