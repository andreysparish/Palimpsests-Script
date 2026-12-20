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
