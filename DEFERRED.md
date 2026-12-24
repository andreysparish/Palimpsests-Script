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

- For the PALA-1 journal: a head that is signed or witnessed, so that it
  holds against someone who can write both files; encryption of bodies. The
  writer and its head file are there; decision 3 decides only what the
  event bodies are called in a profile.
- For the process boundary: taking off again what a confined run on
  Windows leaves (entries in access lists, the AppContainer's
  registration); on macOS, the system's settings narrowed to what a
  program needs; limits on memory, processor time and the number of processes;
  a process in a namespace of its own, so that other processes are not
  there to be reached at all instead of each way to them being refused;
  how a run was confined, on its journal; seeing that a process has ended,
  while its pipes are held open, on systems other than Linux.
- For a run: what an operator can do while it goes on, beyond stopping
  everything; a limit on how long a run may take.
- For the watchdog process: putting the report of a stop made without the
  kernel on the journal of the next run; ending processes without having to
  start one, and ending what left an actor's process group (both come with
  confinement); a start-time check of process ids on systems other than
  Linux; whether the latch was written, on the kernel's record of the stop.
- The total size of the labels on one message is not tied to the largest
  answer.
- Loops through the board in the pre-run cycle check.
- An independent pass over the fixes of reviews 0011, 0012, 0013 and 0014.

## Not started on purpose

- Funding links and any request for payment.
- Signed release builds.
