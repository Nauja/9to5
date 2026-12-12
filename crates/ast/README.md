# nineto5-ast

Instruction / schedule AST types and parser for the
[9to5](https://github.com/Nauja/9to5) calendar language.

## Grammar

Hand-authored reference: [`doc/railroad/grammar.ebnf`](doc/railroad/grammar.ebnf).

## Usage

```rust
use nineto5_ast::{Instruction, SourceScheduleBody};

let ins = "book 9am, 11am".parse::<Instruction>().unwrap();
let body = "Mon 13 Apr 1970:\n  09:00 halt\n  10:00 on Counter\n  11:00 book\nu7 Counter\n"
    .parse::<SourceScheduleBody>()
    .unwrap();
assert_eq!(body.entries[0].slots[0].hour, Some(0));
let _ = ins;
```

The `dump` module writes a `SourceSchedule` back to canonical source. The
formatter parses source and then emits that canonical form:

```rust
use nineto5_ast::{dump::{dump_schedule, format_schedule}, SourceSchedule};

let canonical = format_schedule("name: Demo\n---\nMon 13 Apr 1970 Init:\n  halt\n").unwrap();
let schedule = canonical.parse::<SourceSchedule>().unwrap();
let source = dump_schedule(&schedule).unwrap();
```

Formatting preserves meaning and attached comments, but normalizes whitespace,
header ordering, dates, and numeric spelling.

## License

MIT. See the repository [license text](../../LICENSE).
