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
| 6 | What follows when a fallback actor's process ends during a run | Nothing but the record: it is no longer switched to; an actor already switched to it stays switched |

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

- For the PALA-1 journal: where the boot id comes from, an anchor for the
  head, encryption of bodies. The writer itself is there; decision 3 decides
  only what the event bodies are called in a profile.
- For the process boundary: confinement of an actor's process by the
  operating system; seeing that a process has ended, while its pipes are
  held open, on systems other than Linux.
- For a run: what an operator can do while it goes on, beyond stopping
  everything; where the id of each opening of the journal comes from; a
  limit on how long a run may take.
- For the journal: its head kept outside the file, so that a last record
  changed in two places is told from one cut short.
- For the watchdog process: putting the report of a stop made without the
  kernel on the journal of the next run; ending processes without having to
  start one, and ending what left an actor's process group (both come with
  confinement); a start-time check of process ids on systems other than
  Linux; whether the latch was written, on the kernel's record of the stop.
- The total size of the labels on one message is not tied to the largest
  answer.
- Loops through the board in the pre-run cycle check.
- An independent pass over the fixes of reviews 0011 and 0012.

## Not started on purpose

- Funding links and any request for payment.
- Signed release builds.
