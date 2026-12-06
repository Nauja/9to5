# ADR 013: Keep syscall dispatch outside the machine

- **Status:** Accepted
- **Date:** 2026-12-03

## Context

System calls need host services such as input/output, GPIO, clocks, and device
access. Keeping a syscall handler inside `Machine` couples the execution state
to the host service object. Dispatch also needs mutable access to the machine,
so storing the handler there creates a Rust ownership conflict: the machine
would need to mutably borrow itself while borrowing its handler to invoke the
call.

That coupling also makes it harder for a host to coordinate work that is not
immediately synchronous. An asynchronous device may need to suspend execution,
wait for an event, and later provide a result before the machine continues.

## Decision

`Machine` does not own or invoke a syscall handler. When execution reaches a
syscall, it stops with `MachineStatus::DispatchRequired(id)`. The host owns the
handler, dispatches `id` with mutable access to the machine, then supplies the
handler result to `complete_pending_syscall`. The host may instead retain the
pending ID while it waits for an asynchronous operation, and complete the
dispatch when that operation finishes.

```text
Machine runs
    │
    ├── ordinary instruction ──> Machine runs
    │
    └── syscall ──> DispatchRequired(id)
                           │
                           ▼
                     host dispatches
                           │
                           ▼
                 complete_pending_syscall(id, result)
                           │
                           ▼
                    Machine resumes
```

## Consequences

- `Machine` remains independent of host services and avoids the self-borrowing
  ownership problem involved in storing a handler and dispatching through it.
- Hosts can choose how to schedule dispatch, including waiting for asynchronous
  device work before completing a syscall.
- Each host must recognize `DispatchRequired`, own and invoke a handler, and
  complete the pending syscall before expecting ordinary execution to continue.
- The host-side run loop is more involved, and every host integration must
  implement this dispatch-and-resume protocol correctly.
