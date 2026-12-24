# How changes are made

This project has one developer. There is no second human reviewer. What stands
in for one is described here.

## Gates every change passes

- `ruff check` and `ruff format --check`
- the Python test suite on Linux and Windows, with a coverage floor of 90 %
- `bandit` over `src`
- `cargo fmt --check`, `cargo clippy` with warnings as errors, and `cargo test`
  on Linux and Windows
- the vectors the reference kernel writes today are the ones the manifest pins
- random scripts through both kernels give the same journals
- a clean-room job: build the wheel, install it into an empty environment, run
  the demo exactly as the README says

A change that fails any of these does not count as done.

## Changing a rule of the kernel

The rule is changed in the Python reference first, with its tests. Then
`python tools/gen_vectors.py` rewrites the vectors and their manifest, and the Rust kernel is
changed until `cargo test` agrees. A new rule gets a script in
`tools/gen_vectors.py` that a kernel without the rule would fail.

## The second look

Some code is too important to rest on one pair of eyes. For the paths listed in
[REVIEW-CRITICAL.txt](REVIEW-CRITICAL.txt) every change gets an independent
review by an AI reviewer that did not see the code being written and is given
only the code and the rules it must keep.

- The reviewer is asked for defects, not for approval.
- Its findings and what was done about each go into `reviews/`, one file per
  review, numbered in order.
- A finding is either fixed, or answered in writing with the reason it stands.
- For these paths nothing is spared: the reviewer builds and runs the
  programs, and is not limited to reading the change.
- What was changed in answer to a review has been seen by its author alone.
  Such fixes get an independent pass of their own, gathered over no more than
  three steps of work; until then they stand in `DEFERRED.md` as owed.

Everything outside those paths goes in on the gates. A change there that
brings something a person starts or reads first, such as a command or an
example, gets a lighter review: the change is read against questions put to
the reviewer, and the record in `reviews/` says that it was the lighter kind.

## Conventions

- The kernel, the watchdog and fallback actors contain no models and parse no
  untrusted formats.
- Every parser of outside data rejects unknown keys.
- A claim about speed or safety is backed by a number in `results/` or it is
  not made.
- Design decisions that are hard to reverse get a short record in `docs/adr/`.
- Commits and pull requests carry the line "Prepared using an AI assistant."

## Outside contributions

Accepted by pull request, under the licence of the project (Apache-2.0, see
[LICENSE](LICENSE)) and the Developer Certificate of Origin, version 1.1
(<https://developercertificate.org>).

- Every commit of a contribution carries a line
  `Signed-off-by: Name <address>`, which `git commit -s` adds. By it the
  author certifies what the certificate says: that the work is theirs to
  give, or given with the right to pass it on, under the project's licence.
- No other agreement is asked for, and no rights are assigned.
- A contribution passes the same gates as any other change, and one that
  touches the paths in [REVIEW-CRITICAL.txt](REVIEW-CRITICAL.txt) gets the
  same independent review.
