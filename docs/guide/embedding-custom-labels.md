# Add custom labels

An embedding host can supply named values before compiling a schedule. Use
`Compiler::register_label` to declare the value and its modifiers, and optionally
`set_label_indexes` to choose a stable runtime index. The schedule can then use
that label without declaring it in source.

## Register labels before loading source

`register_label` takes a bare label name for a global label or a qualified
`ScheduleName.LabelName` for a schedule-local label, a `HeaderValue` initializer,
and a slice of `LabelModifier` values. The initializer determines the type, so
there is no separate type or index argument.

This example supplies two runtime values and a compile-time string to a future
schedule named `MySchedule`:

```rust
use std::collections::HashMap;
use nineto5_lang::CalendarTypeDescriptor as T;
use nineto5_sck::{Compiler, HeaderValue, LabelModifier};

let mut compiler = Compiler::builder()
    .builtin_types(vec![
        T::Label, T::Bool, T::Char, T::U7, T::I7,
        T::U14, T::I14, T::F14, T::Type,
    ])
    .build()?;

// Reserve indexes before any labels are allocated.
compiler.set_label_indexes(HashMap::from([
    ("MySchedule.Input".to_owned(), 0),
    ("MySchedule.Output".to_owned(), 2),
]))?;

compiler.register_label("Input", HeaderValue::U14(1234), &[])?;
compiler.register_label("MySchedule.Output", HeaderValue::U14(0), &[])?;
compiler.register_label(
    "MySchedule.Message",
    HeaderValue::String("hello".to_owned()),
    &[LabelModifier::Const],
)?;

compiler.add_schedule_source(
    r#"name: MySchedule
---
Mon 30 Nov 2026 Start:
  on Output
  book Input
  shelve Message[1]
  unshelve discard
  halt
"#,
)?;
let package = compiler.try_into_package()?;
```

SCK attaches the host declarations when it loads `MySchedule`. `Input` and
`Output` are `u14` values in writable RAM. `Message[1]` becomes the character
`'e'` at compile time. The only other runtime label is `MySchedule.Start`, which
fills index 1 between the two reserved indexes.

Register labels before adding their owning schedule's source. The same API
works before `Compiler::compile`, including labels owned by dependencies that
will be loaded through the packer. It also works in the host setup callback of
`compile_packer_with_setup` or `compile_path_with_setup`. Registering a label
queues a declaration; it does not load or create the owning schedule. Finalizing
fails if that schedule was never compiled.

The builder must receive the host's primitive type descriptors. If you use the
standard host setup, `nineto5_host::compiler::configure_compiler` supplies them;
see [Add custom types](embedding-custom-types.md) for type configuration.

## Infer the type from the initializer

Use the `HeaderValue` variant that describes the intended type, including for
zero values:

| Initializer | Label type |
| --- | --- |
| `HeaderValue::Bool(true)` | `bool` |
| `HeaderValue::Char(b'A')` | `char` |
| `HeaderValue::U7(0)`, `HeaderValue::I7(-1)` | `u7`, `i7` |
| `HeaderValue::U14(0)`, `HeaderValue::I14(-1)` | `u14`, `i14` |
| `HeaderValue::F14(1.5)` | `f14` |
| `HeaderValue::String("hello".into())` | NUL-terminated `char[6]` |
| `HeaderValue::Array { value, len }` | Array of repeated values with the element's type |
| `HeaderValue::ArrayValues(values)` | Array with the elements' common type |
| `HeaderValue::Record { name, fields }` | The named record type |
| `HeaderValue::ArrayRecord { name, len }` | Array of the named record type |
| `HeaderValue::Expression(expression)` | The scalar expression's inferred type |

Array elements must have the same type. Empty arrays cannot infer a type, and
array lengths must be between 1 and 16383. Strings follow source string escaping
and must decode to seven-bit ASCII; their inferred length includes the trailing
NUL. Numeric widths follow the variant, not the magnitude: `U14(0)` remains a
two-cell value.

For records, the name can refer to a host-registered record or a record that will
be declared in the owning schedule's source. For example, after registering a
global `Point` record with `u7 x` and `u7 y` fields:

```rust
use nineto5_sck::HeaderRecordField;

compiler.register_label(
    "MySchedule.Origin",
    HeaderValue::Record {
        name: "Point".to_owned(),
        fields: vec![
            HeaderRecordField {
                name: Some("x".to_owned()),
                value: HeaderValue::U7(2),
            },
            HeaderRecordField {
                name: Some("y".to_owned()),
                value: HeaderValue::U7(6),
            },
        ],
    },
    &[LabelModifier::Const],
)?;
```

`register_record("Point", ...)` registers a global record type. Use
`register_record("MySchedule.Point", ...)` to register the type for one
schedule, matching a record declaration in that schedule. As with labels, omit
the schedule name to make a host-registered record global.

This registration also belongs before `add_schedule_source`. Record initializers
use the same field conversion and default rules as source declarations.

## Choose storage and visibility

| Modifiers | Behavior |
| --- | --- |
| `&[]` | Runtime value |
| `&[LabelModifier::Const]` | Compile-time value with no RAM storage or runtime index |

A bare registration name such as `Input` declares a global label, available by
that name across the compiled schedule graph. A qualified name such as
`MySchedule.Output` declares a label private to that schedule. Runtime labels
owned by another schedule can also be referenced with `ScheduleName.LabelName`.

Const references are replaced with their values before instruction lowering:

```9to5
# With the const Message and Origin registrations above:
  shelve Message[1]  # Equivalent to shelve 'e'.
  shelve Origin.x    # Equivalent to shelve 2.
```

An index can itself be a const label. For example, registering
`MySchedule.Index` with `HeaderValue::U14(1)` and `LabelModifier::Const` permits
`shelve Message[Index]`. If `Index` is a runtime value, that instruction fails
with `const array index must be constant`. Out-of-bounds indexes are rejected.
Const arrays and records cannot be shelved directly; select an element or field.
Const initializers cannot depend on runtime data, and cyclic const initializers
are rejected.

## Reserve runtime indexes

By default, SCK assigns indexes automatically. Supply a
`HashMap<String, u14>` through `set_label_indexes` or
`Compiler::builder().label_indexes(mapping)` when the host needs known indexes.
Keys use the exact fully qualified name, whether the label comes from source
or `register_label`.

Configure the mapping before allocating labels. SCK uses reserved indexes for
mapped labels and assigns all others the lowest unreserved indexes. The final
runtime label table must be contiguous starting at 0. For example, reserving
index 2 requires enough other labels to fill indexes 0 and 1.

Duplicate indexes, indexes beyond the selected calendar's capacity, missing
mapped labels, and unfilled gaps cause compilation to fail. Const labels cannot
be assigned runtime indexes. `MySchedule.Input` and `Helpers.Input` are distinct
keys; the reservation applies across the complete compiled schedule graph.

## Update a value from the host

A label index identifies an entry in the label table. Resolve it with
`Memory::get_label` to get its RAM address and type. Encode the value using the
label's declared type:

```rust
use nineto5_lang::{CalendarValue, Machine, MachineOptions, Memory};
use nineto5_lang::types::U14;

let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
let input = machine.get_label(0)?;
U14 { value: 4321 }.encode_value_to(&mut machine, input.day)?;
```

When the example schedule runs, `book Input` reads the updated value. The same
memory API can update a runtime label between execution steps. Use the existing
label's type and layout when encoding; a `u14` occupies two seven-bit cells.
Known indexes work even when source metadata is discarded. Const labels have
no runtime entry to update; change their registration and recompile instead.

## Declaration conflicts

A host and source cannot both declare the same fully qualified label. Duplicate
host registrations and conflicting global names are rejected. Register nested
record types before the host records that use them, and register each label
before loading its owning schedule. See [Add custom types](embedding-custom-types.md)
for record layouts and [Add custom syscalls](adding-syscalls.md) for host calls.
