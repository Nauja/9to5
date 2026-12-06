---
name: 9to5-language
description: Work on the 9to5 language, its grammar and AST, compiler, bytecode runtime, documentation, and language examples. Use for language or toolchain changes; do not use for Pocket-specific console or host work unless the task crosses that boundary.
---

# 9to5 language development

9to5 is a calendar-centered, general-purpose 7-bit CPU language. A schedule is
the source program: days contain seven working-hour instruction slots, labels
name typed values and addresses, and execution follows the calendar's bytecode.
Keep this model in mind when changing syntax, compilation, or runtime behavior.

## Establish the relevant scope

- Read applicable `AGENTS.md` files and inspect the current workspace before
  editing; crate and feature boundaries can change.
- For language work, keep behavior in the language crates independent of
  fantasy-console hardware APIs. Check whether a requested feature belongs in
  the language runtime or in a host such as 9to5 Pocket.
- Follow the existing distinction between source schedules (`.9t5`) and
  compiled calendars (`.9t5c`). Do not treat host-specific package behavior as
  part of the language format without checking the docs and implementation.
- When writing programs or examples, avoid explicit instruction slot times;
  let the schedule assign slots implicitly unless explicit times are required
  for the task, such as demonstrating or testing that syntax.
- Use an absolute date only for the first day containing instructions; use
  undated day labels for subsequent instruction blocks unless the task
  specifically requires explicit dates.
- Prefer records to group related program data when doing so makes the code
  clearer, such as grouping a clock's hour, minute, and digit state together.
  Record field names use lowercase letters, digits, and underscores; use names
  such as `digit_pin` rather than `digitPin`. Keep consecutive record
  declarations together without blank lines or comments between them.
- Omit explicit day and record initializer values when they are the defaults
  for their day types or record fields; rely on the default initialization.

## Trace changes end to end

When changing a language feature, inspect the relevant stages together:

1. Grammar and AST in `crates/ast`.
2. Lowering and package compilation in `crates/sck`.
3. Bytecode, calendar memory, and execution in `crates/lang`.
4. Public examples, documentation, and instruction-set output when behavior
   visible to authors changes.

Do not assume a parser or bytecode variant is the only affected layer. Preserve
the documented typed-label and calendar-memory model, and update examples to
use the current grammar rather than adding compatibility syntax by default.

## Documentation sources

Use the repository's current docs and ADRs as design context. Useful starting
points include:

- `public/9to5_instruction_set.html` — read the relevant entries when working
  with instructions or syscalls; it describes their syntax and behavior.
- `docs/guide/calendar-model.md`
- `docs/guide/source-format.md`
- `docs/guide/instructions.md`
- `docs/guide/data-types.md`
- `docs/guide/memory-model.md`
- `docs/adrs/`

Check the source code when documentation and implementation disagree, then
update the relevant documentation as part of a behavior change.

When adding or changing an instruction or syscall, update the instruction manual
source in `scripts/opcodes.mjs`, including its syntax, behavior, and stack
diagrams as applicable. Regenerate `public/9to5_instruction_set.html` and its
icons by running `npm run instruction-set:html`, and include the generated
changes.

## Build and resource guidance

- Build only the affected crate or feature set where practical.
- Keep Rust build parallelism low and development artifacts small, especially
  for parser or compiler changes:

  ```sh
  CARGO_BUILD_JOBS=1 \
  CARGO_PROFILE_DEV_DEBUG=0 \
  CARGO_PROFILE_DEV_INCREMENTAL=false \
  cargo check --jobs 1 -p <affected-crate>
  ```

- Avoid PNG rendering, packaging, or Pocket/SDL features unless the change
  requires them. If running the CLI, pass `--jobs 1` to avoid a stalled build.
- Report which checks were run and any feature configurations that remain
  unverified.
