# How changes are made

This project has one developer. There is no second human reviewer. What stands
in for one is described here.

## Gates every change passes

- `ruff check` and `ruff format --check`
- the test suite on Linux and Windows, with a coverage floor of 90 %
- `bandit` over `src`
- a clean-room job: build the wheel, install it into an empty environment, run
  the demo exactly as the README says

A change that fails any of these does not count as done.

## The second look

Some code is too important to rest on one pair of eyes. For the paths listed in
[REVIEW-CRITICAL.txt](REVIEW-CRITICAL.txt) every change gets an independent
review by an AI reviewer that did not see the code being written and is given
only the code and the rules it must keep.

- The reviewer is asked for defects, not for approval.
- Its findings and what was done about each go into `reviews/`, one file per
  review, numbered in order.
- A finding is either fixed, or answered in writing with the reason it stands.

Everything outside those paths goes in on the gates alone.

## Conventions

- The kernel, the watchdog and fallback actors contain no models and parse no
  untrusted formats.
- Every parser of outside data rejects unknown keys.
- A claim about speed or safety is backed by a number in `results/` or it is
  not made.
- Design decisions that are hard to reverse get a short record in `docs/adr/`.
- Commits and pull requests carry the line "Prepared using an AI assistant."

## Outside contributions

Not accepted yet. The terms under which they could be are part of the licence
decision, which is still open.
