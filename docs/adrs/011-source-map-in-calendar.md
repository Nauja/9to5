# ADR 011: Keep source locations with compiled packages

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

A runtime fault identifies a bytecode slot, but that location alone does not identify the authored instruction that produced it.
## Decision

Store optional source metadata in the compiled package's source map, keyed by
compiled instruction address. The metadata records the authored instruction
text, line number, and source schedule position, allowing host tools to relate
runtime addresses to source. The source map is separate from the runtime
calendar memory image. The `--no-source-map` pack option may omit it when a
smaller artifact is preferred.

For example, a runtime traceback can show the instruction at each call frame:

```text
Traceback (most recent call last):
  at 2026-11-05 09:00: consult Library.Lookup
  at Library 2026-11-05 09:00: unshelve _Value

Error: stack underflow
```

## Consequences

- Host tools can identify the original source instruction for a runtime
  address when the package includes its source map.
- The runtime calendar can execute without source metadata; source-aware
  diagnostics require the package source map.
- Source metadata adds size to the calendar; `--no-source-map` provides an
  explicit size tradeoff.
