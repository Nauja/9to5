# Your first schedule

This walkthrough takes you from the CLI download to a running schedule, then
shows how to use a compiler error to find a mistake.

## 1. Get the full CLI

Download the full [9to5 CLI](downloads.md#9to5-cli) for your operating system.
It includes both the runner and compiler. The slim CLI only runs compiled
packages, so it cannot compile the source in this walkthrough. Open a terminal
in the folder where you saved the executable, or add it to your `PATH` so you
can run it as `9to5`.

## 2. Save a schedule

Create a file named `hello.9t5` and put this source in it:

::source-example{src="hello.9t5"}

This schedule needs no YAML front matter or explicit entry point: execution
starts at its first instruction. `Message` stores the string in a typed
character array; `shelve &Message` pushes that value onto the stack, and
`println` prints it followed by a newline. The dated day header is required
because it is the first day with instructions.

## 3. Run it

From the folder containing `hello.9t5`, run:

```sh
9to5 run hello.9t5
```

Expected output:

```text
Hello, 9to5!
```

If the shell says it cannot find `9to5`, run the downloaded executable by its
path or add its folder to `PATH`. See [CLI Usage](usage.md) for running examples
from URLs, opening the terminal UI, and compiling packages.

## What to explore next

- [Cookbook](cookbook.md) for common tasks such as loops, branches, records,
  and routine calls.
- [Schedule source format](source-format.md) for headers, labels, and data
  declarations.
- [Run and package schedules](running-and-packaging.md) to create a compiled
  `.9t5c` calendar.
