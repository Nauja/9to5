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

The compiler returns one schedule as a `String`. The generated schedule has a
256-cell `char` tape and a pointer initialized to its center; pointer movement
wraps across the tape. The requested start day anchors the generated
instructions, and the converter skips a weekend start day automatically.

## License

MIT. See the repository [license text](../../LICENSE).
