# nineto5-bf

Compile Brainfuck source into [9to5](https://github.com/Nauja/9to5) schedule text.
The crate also converts Ook! command pairs to Brainfuck before compilation.

## Usage

```rust
let start_day = nineto5_core::date::day_from_iso("2026-11-02").unwrap();
let schedule_source = nineto5_bf::compile("+++.", "Hello", start_day)?;
// `schedule_source` is the runnable 9to5 schedule text.

let brainfuck = nineto5_bf::ook_to_brainfuck("Ook. Ook. Ook! Ook.")?;
assert_eq!(brainfuck, "+.");
```

The compiler returns one schedule as a `String`. Its tape uses calendar days
0001-01-01 through 0001-09-13, with a centered label and a wrapping pointer for
all 256 Brainfuck tape cells.

## License

MIT. See the repository [license text](../../LICENSE).
