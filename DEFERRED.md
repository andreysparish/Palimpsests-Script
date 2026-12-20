# Waiting on the owner

Things that need a decision or an action only the repository owner can take.
Nothing here blocks work on the code.

## Decisions

| # | Question | Default taken meanwhile |
|---|---|---|
| 1 | Licence | None granted; README says so |
| 2 | Terms for outside contributions | Not accepted |
| 3 | Journal events: a profile of their own, or a revision of an existing one | Events are named, not numbered, behind a seam |
| 4 | Whether message bodies are always stored | Only digests are recorded |
| 5 | What the full stop's safe state is for a software-only run | No new outputs or actions |

## Repository settings

| # | Action | Why |
|---|---|---|
| 1 | Protect `main`: require the `ci-complete` check | So a red change cannot land |
| 2 | Allow auto-merge | So a green pull request merges without a manual click |
| 3 | Enable private vulnerability reporting | So `SECURITY.md` can point somewhere |
| 4 | Add a repository description and topics | Discoverability |

Until 1 and 2 are done, changes are committed to `main` directly and CI runs
after the fact.

## Next in the code, no decision needed

- The journal writer for PALA-1 records, in Rust (waits on decision 3 only for
  the numbering of events, not for the writer).
- The process boundary, in Rust: one channel per actor, so a caller's identity
  is given by the channel and not by what it says.
- The watchdog as its own process.
- Loops through the board in the pre-run cycle check.
- An independent pass over the fixes of review 0004, with the next change to
  the kernel.

## Not started on purpose

- Funding links and any request for payment.
- Signed release builds.
