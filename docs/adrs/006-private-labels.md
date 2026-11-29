# ADR 006: Mark schedule-private labels with an underscore

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

Schedules share labels across dependency boundaries. Without a visibility convention, callers cannot distinguish a schedule's public interface from its internal labels, creating accidental coupling.
## Decision

Allow a label name to begin with `_` to mark it private to the schedule that defines it. The compiler rejects references to such a label from other schedules. Labels without the underscore remain available for cross-schedule references.

## Consequences

- The label name itself shows whether it is intended for use by other schedules.
- Schedule authors can change private labels without treating them as part of a shared interface.
- The compiler must track label ownership and enforce private-label visibility during compilation.
- Private labels remain available for references within their defining schedule.
