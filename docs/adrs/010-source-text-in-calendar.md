# ADR 010: Keep schedule source text in package metadata

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

Compiled calendars omit authored text unless it is stored separately. Without it, packages and PNG calendars cannot restore the original schedule files.
## Decision

Keep the complete authored text for each schedule in the package source
metadata by default. This lets `unpack` restore the original schedule files
from a package or PNG that embeds one. The `--no-source` pack option may omit
the text when a smaller artifact is preferred; packages packed without source
text cannot restore those schedule files.

## Consequences

- Packages preserve their original schedule files for unpacking and
  redistribution.
- The same compiled calendar can run directly without reparsing its source.
- Retaining text increases artifact size, while `--no-source` provides an
  explicit size tradeoff.
