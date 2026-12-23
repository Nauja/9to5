# ADR 008: Keep memory storage independent of the machine

- **Status:** Accepted
- **Date:** 2026-11-29

## Context

The runtime needs to read labels, types, and calendar words, and to update
writable data. Storing a `Calendar16k` directly in `Machine` would make every
machine instance carry the calendar's large fixed-size image. That cost is a
poor fit for bare-metal targets, where a machine should not need to own a full
calendar-sized value in RAM.

The language also needs to support different memory arrangements. A target may
keep the calendar in SRAM, fetch it through SPI, or divide it into banks. Those
choices belong to the storage implementation and should not dictate the
machine's layout or execution logic.

## Decision

Define a `Memory` trait for the low-level reads and writes required by the
runtime. Make `Machine` generic over that trait, and provide `Calendar16k` as
one implementation. Other hosts can provide implementations backed by SRAM,
SPI storage, or a banked address space without changing `Machine`. The machine
also accepts a return-frame type and return-stack storage type, so hosts can
preserve additional execution state or choose a different stack capacity.

```text
                 Memory API
Machine<M, F, S>  ---------------->  M: Memory
                                          |
                      +-------------------+-------------------+
                      |                   |                   |
                 Calendar16k          SRAM-backed         SPI/banked
```

## Consequences

- The size and representation of the calendar are determined by the memory
  backend, rather than embedded in every `Machine` value.
- Bare-metal targets can use storage appropriate to their available SRAM and
  flash, including fetching data from SPI.
- Bank selection and address translation can be implemented in a backend
  independently of instruction execution.
- Each backend is responsible for enforcing its own address bounds and write
  rules through the `Memory` API.
