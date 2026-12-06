# Language source tests

This directory contains small 9to5 schedules for exercising instruction
semantics. The `instructions` fixtures print a `PASS` line when their checks
succeed and halt at the first failed assertion. The `faults` fixtures
intentionally trigger a compile-time or runtime error. The CLI integration
test discovers every `.9t5` fixture recursively:

```sh
cargo test -p nineto5-cli --test programs
```

Run a normal fixture from the repository root with:

```sh
CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false \
  cargo run --jobs 1 --manifest-path language/Cargo.toml -p nineto5-cli -- \
  run language/tests/instructions/arithmetic.9t5 --max-steps 10000
```

`syscalls.9t5` reads one character from stdin with `brief`, then exercises both
the direct `print` instruction and `dispatch` forms. For example, pipe `hello`
to it. Fixtures are standalone source schedules; they do not depend on the
shared schedules under the repository's `schedules/` directory.

## Coverage

| Fixture | Instruction coverage and cases |
| --- | --- |
| `instructions/data-operations.9t5` | `on`, `book`, `book not`, `book flip`, `free`; small and extended immediates, signed and float values, copying from a label, busy-bit operations. |
| `instructions/arithmetic.9t5` | `overbook`, `underbook`, `recur`, `settle`, `inc`, `dec`, and the `div` syscall; overflow/underflow, address operands, signed minimum, quotient/remainder, and cursor preservation. |
| `instructions/calendar-operations.9t5` | `merge`, `swap`, `shift`; OR/XOR/AND, left/right shifts, rotations, zero shift, and swapping values. |
| `instructions/control-flow.9t5` | `compare`, `handoff`, `consult`, `return`, `halt`; inline and saved comparisons, all relations, booleans, and return from a call. |
| `instructions/stack.9t5` | `shelve`, `unshelve`; bare data, immediates, addresses, typed pointers, destination conversion, and discard. |
| `instructions/records.9t5` | Record fields, nested and indexed paths, pointer dereference, references, and bounds. |
| `instructions/syscalls.9t5` | Direct syscall instructions, immediate and address-based `dispatch`, `brief`, `print`, and `break`. |
| `faults/*.9t5` | Expected runtime failures such as selecting code labels with `on`, stack underflow, and out-of-range record indexing. |

