# Changelog

## Unreleased

- Kernel against stub actors: typed messages, shared board, tool-call
  authorisation, stop requests, operator actions over held messages.
- Policy as data, with a pre-run check.
- Full manual stop that latches and does not depend on the journal.
- Labels on data from outside that follow it through messages, the board and
  tool results.
- Stops that only escalate; signals gated by the policy; budgets counted
  before the action they bound.
- `pscript check` and `pscript demo`.
- The kernel in Rust (`kernel/`), with `unsafe` forbidden. The Python kernel
  stays as the reference.
- Scripts of kernel calls as shared vectors: both kernels must give the same
  outcomes, journal and final states. Random scripts are run through both.
- Numbers in data crossing the kernel are 64-bit integers; nesting is bounded;
  the words of a refusal are fixed; the `float` schema type is gone. All so
  that a record and a digest are the same in every language.
- A budget's window is whole milliseconds: `window_ms` replaces `window_s`.
- The first call of an actor that is not running is recorded.
- What a full stop cut short during a journal outage is recorded when the
  next run starts.
- A full stop is never refused over a name that cannot be recorded.
- A journal that writes PALA-1 records (`kernel/src/pala.rs`): one chain per
  file, a `BOOT` record at each opening, the file locked while in use, a
  reader that checks the chain and the bodies and tells a torn tail from
  damage.
- The process boundary (`kernel/src/wire.rs`, `kernel/src/broker.rs`): each
  actor is a process reaching the kernel over its own pipes, and a call is
  the call of whoever's pipe it came in on. Operator actions are not on the
  wire. Processes follow the kernel's stops.
- A request that cannot be read as a call is a denial on the record.
