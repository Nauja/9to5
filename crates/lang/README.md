# nineto5-lang

Executable bytecode and fixed-size calendar storage for the [9to5](https://github.com/Nauja/9to5)
calendar language. `Calendar16k` occupies 16,384 U14 words; `Calendar8k`
reduces the arena so the full image occupies 8,192 words.

## Bytecode example

Each schedule day has seven bytecode slots for 09:00–11:00 and 13:00–16:00;
12:00 is a non-working hour. Each day stores seven event bits, one for each
working hour. Runtime day values live in the U14-word arena after program
instructions; only each word's low seven bits are used, and the SCK emits the
range needed by declared data and scheduled events. Multi-cell integers use little-endian base-128 digits: u7/i7 or
u14/i14. `f14` stores binary16 with two low mantissa bits omitted. Each slot stores its bytecode and authored
instruction metadata separately. A busy slot with no instruction uses arena
offset zero; the day's `U7` value records which hours are occupied.

```rust
use nineto5_lang::{BranchCondition, Bytecode, Schedule, U14};

let mut schedule = Schedule::new();
schedule.set_slot(
    20_000,
    0, // 09:00
    Bytecode::Return {
        halt: true,
        cond: BranchCondition::Always,
    },
);
schedule.set_slot(
    20_000,
    1, // 10:00
    Bytecode::Book(42),
);

let day = schedule.get_day(20_000).unwrap();
assert_eq!(day.byte, 0b000_0011);
```

`Book` carries its immediate value as a 24-bit operand. Calendar values use
seven-bit digits across one or more days. Address forms use
separate bytecode variants for label-based offsets, such as `BookLabelXValue`
and `BookLabelXLabel`.

## WASM

The portable language crate does not own a browser screen or host-service
wrapper. Embedding applications provide their own host adapters.

## License

MIT. See the repository [license text](../../LICENSE).
