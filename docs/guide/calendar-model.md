# The calendar model

In 9to5, a schedule places instructions into working-hour slots across a
five-day week. This guide explains how those slots organize a program.

## Working-hour schedule

The calendar week has five working days, with no work scheduled on Saturday
or Sunday. Each weekday has seven instruction slots: `09:00`, `10:00`, `11:00`, and
`13:00` through `16:00`. Instructions execute in time order, continuing onto
later workdays when a program needs more than seven slots.

::working-hour-calendar

At runtime, instructions execute in order; `handoff` and `consult` can
transfer control to another code label.

This program assigns instructions to explicit hours, including slots before
and after the lunch break:

::source-example{src="docs/calendar-model/timed-slots.9t5"}

This nine-instruction example leaves event times out. The first seven fill
Monday's slots, and the remaining instructions continue on Tuesday:

::source-example{src="docs/calendar-model/implicit-slots.9t5"}

Both examples open in the embedded player on the source. Select **Week** to
inspect the calendar and run the program.

## Program and data positions

The machine keeps these positions independently:

- **Program counter (PC):** the next compiled instruction to execute.
- **Data pointer (DP):** a U14 byte offset into the RAM view used by data instructions.
- **Stack pointer (SP):** the top of the normal data stack, held by the machine
  and bounded by the selected memory backend.

`on <address>` moves DP without changing PC. Branch and call instructions move
PC without changing DP. Linked schedules share one code-word address space and one RAM byte address space.

See [addresses and labels](addresses.md) for addressing syntax and [execution
and control flow](control-flow.md) for PC and call behavior.
