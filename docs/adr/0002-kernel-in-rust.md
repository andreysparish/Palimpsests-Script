# 0002. The kernel is written in Rust; the Python kernel is its reference

Status: accepted. Replaces the "to be revisited" part of 0001.

## Context

0001 put the first kernel in Python to find out whether the design holds. It
held through two independent reviews. The kernel is the trust boundary, and
the next parts to build — the process boundary and the watchdog as its own
process — belong in the language the kernel will stay in. Writing them in
Python first would mean writing them twice.

## Decision

The kernel is written in Rust, in the crate `kernel/` (`pscript-kernel`).

- `unsafe` is forbidden in the crate.
- The crate needs Rust 1.89 or later: the journal file is locked with the
  standard library's file lock.
- Dependencies are kept to what the rules need: `serde`, `serde_json` for
  plain data and its canonical text, `sha2` for digests.
- The Python kernel is kept as the reference. It is not a second product: it
  is the statement of the rules that is quickest to read and to change.
- The two are held together by scripts. A script is plain data: a policy, the
  actors, and a list of calls, each with its time. The files in `vectors/`
  hold scripts with what the reference kernel did; they are made by
  `tools/gen_vectors.py` and pinned by a manifest of their digests; the Rust kernel must give
  the same outcomes, the same journal and the same final states. Random
  scripts are run through both kernels in CI as well.
- A rule is changed in the reference first, the vectors are regenerated, and
  the Rust kernel is brought to agree. A change that makes the two differ does
  not pass CI.

What had to become the same in every language, and now is:

- Numbers in data that crosses the kernel are 64-bit integers. A fraction has
  no single agreed text form, so a digest over one would differ between
  languages. Quantities travel as integers in a stated unit.
- Data nests at most 64 levels deep; a name a caller supplies is at most 1024
  characters.
- The words a refusal is recorded with are fixed.
- A budget's window is given in whole milliseconds. No fraction is left in a
  policy.
- A clock reading is kept within 0 to 2^63 - 1.

## Why Rust and not C

Memory safety without a collector, checked by the compiler rather than by
review; no undefined behaviour to audit for in ordinary code; one toolchain
for Linux and Windows. C remains the likelier choice only for a part that must
run on a small controller, and the core of this crate — the rules, without the
journal sinks — is written so that it can later be built without the standard
library.

## Consequences

- Every rule exists twice until the reference is retired, and a change costs
  two edits. The scripts make a missed edit visible at once.
- Agreement on the scripts is evidence, not proof: a difference no script
  reaches is not seen. The fixed scripts are checked against deliberate
  faults in the Rust kernel, and the random ones widen the reach.
- What the tests need and nothing else may have — the script runner, a way to
  break the journal, a stop from outside the kernel — is behind the crate
  feature `harness`.
- New work — the PALA-1 journal writer, the process boundary, the watchdog
  process — is written in Rust only.
- No claim of a hardened kernel is made yet. That needs the process boundary,
  a tamper-evident journal and a review of the crate's dependencies.
