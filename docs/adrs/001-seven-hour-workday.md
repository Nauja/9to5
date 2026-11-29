# ADR 001: Represent each day as seven working hours

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

9to5 uses calendar days as both scheduled events and data memory. Its representation must map working hours to addressable bits while preserving a non-working lunch hour. The instruction set and data model also share a deliberately small seven-bit design constraint.

## Decision

Represent each day as seven addressable working-hour slots: 09:00, 10:00, 11:00, and 13:00 through 16:00. Reserve 12:00 as a non-working hour that cannot contain events. Map the seven slots, in chronological order, to bits 0 through 6 of the day's seven-bit value.

An eight-hour day would map directly to a byte, but leaves no lunch hour in the familiar 09:00–17:00 workday. Seven slots preserve that calendar convention and make the day value itself seven bits.

Keep opcode values in the range `0x00` through `0x7F`, so the instruction set also fits in seven bits.

The seven-bit day value represents event presence in the authored calendar.
Compiled instructions now execute from the bytecode stream described in
[ADR 004](004-execute-bytecode-not-ast.md); source-hour slots are not the
runtime instruction addresses.

Store writable day values in the shared arena after the instruction stream
and program map. Each address occupies one arena word, with its low seven bits
used as the value cell. The SCK allocates the range required by program data
and declared labels; runtime stack storage uses the memory above the
configured stack boundary. Runtime writes do not change compiled instructions.

## Consequences

- The day's value is seven bits rather than a full byte; 12:00 is not addressable and cannot hold an event.
- The maximum opcode is `0x7F`; 9to5 consequently has a seven-bit opcode space and is a 7-bit CPU.
- Each set bit corresponds to a visible event at its working-hour slot, keeping data operations grounded in the calendar.
- Runtime data operations update writable values; compiled instructions stay
  fixed in the separate bytecode stream.
- The seven-hour workday preserves the 9-to-5 framing while making lunch a reserved break in the calendar.
- Arena words use fourteen bits, but day reads and writes preserve the seven-bit calendar value.
