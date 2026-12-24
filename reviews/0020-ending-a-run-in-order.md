# Review 0020 — ending a run in order, what holds the next run off, and beginning a run as the machine starts

Scope: the `end` file and the ending of a run in `kernel/src/run.rs`; the
unit file written by `pscript unit` (`src/palimpsests_script/autostart.py`);
their tests; `docs/INSTALL.md`; the `build` workflow. Reviewer: an AI
reviewer that had not seen the code being written.

What was asked of the change: a run may be begun by the machine as it
starts, and must not come up again by itself after a full stop, after the
journal failed, or after the kernel's program failed.

How it was done: runs with stand-in actors were made and ended in every
way that could be tried — the `end` and `stop` files at chosen moments,
the run's program and the watchdog ended by different signals, together
and apart and a few milliseconds from each other, the journal made to
fail by a limit on a file's size, forty runs begun and ended one after
another — and after each the directory, the processes left and the
journal were looked at. The unit was read against systemd's
documentation and checked with `systemd-analyze verify` on odd inputs.
Nothing was run under systemd itself.

Result: 12 findings — 1 high, 6 medium. **As first written the change did
not do what was asked on every path.**

| # | Finding | Outcome |
|---|---|---|
| 1 | High. Only the watchdog made the `stop` file when the run's program was ended, and under the unit systemd ends the watchdog with it: the program and the watchdog ended together left nothing in the way of the next start. The watchdog needs about 10 ms to make the file; ended sooner, it had not | Fixed by what answers finding 2 |
| 2 | Medium. What held a run off was written only by whatever outlived the failure. The program and the watchdog killed together, or the machine losing power, left nothing | Fixed. A run makes the file `running` before it starts any actor, written through to the disk, and removes it only when it has ended in order. No run begins while it is there, and the unit is not started |
| 3 | Medium. A journal failing while a run was ending in order, with only fallback actors left, was reported as an orderly end | Fixed. The journal's state is looked at before the wish to end and again after the run is closed; a failed journal is what the run ended by |
| 4 | Medium. A journal that cannot be written when a run is to begin is refused with nothing held off, and the unit tries again at every start | Stands: nothing was started. Said in `docs/INSTALL.md`; in `DEFERRED.md` |
| 5 | Medium. `end` and `stop` together ended as "asked to end; it may be begun again", with the `stop` file in place | Fixed. A full stop is what the run ends by; while the `stop` file is there and the kernel has not come to it, the wish to end waits |
| 6 | Medium. A wish to end left from before was removed before the journal was taken: a second start of a run already going removed the first one's wish. One made in the moment a run begins was taken for an old one | Fixed. A second start is refused by the `running` file before anything is touched; the old wish is removed once the run has made its mark; the unit's stop command asks again for as long as the run goes on |
| 7 | Low. `end` as a directory was heeded and not removed, and the next start refused | Fixed. Removed whatever it is; said if it cannot be |
| 8 | Low. The wait for stopped actors' processes could never be reached: a stop ends the process within the same call | Removed, with what it said |
| 9 | Medium. The test took either of two endings for `end` with `stop`, and so passed the fault of finding 5. Seven changes to the new lines that no test noticed | Fixed. The test asks for the full stop, the `stop` file, and the next run refused; a whole run whose journal fails is a test (where a shell can limit a file's size); a killed run is tested to leave its mark. Two lines are still not reached by any test: in `DEFERRED.md` |
| 10 | Low. The unit: no wait for the file systems the run is on; `sleep` looked for on a path the maker of the unit sets; a stop command that waited its whole time when it could not ask; a path of programs with parts not named from the root; user names systemd does not take; a unit of a user's own begins with the session | Fixed, or said in `docs/INSTALL.md` |
| 11 | Low. Statements in the code and documents that the findings above made untrue | Rewritten |
| 12 | Note. A run in which an actor's process failed holds nothing off. An actor that is not confined can make the `end` file, and gains nothing by it that the `stop` file did not give it | Stands. In `DEFERRED.md`; said in `run.rs` |

Checked and found right: the watchdog does not take an orderly end for the
kernel being gone (forty runs, no `stop` file, no process left, the journal
sound); what the unit refuses to write (spaces, quotes, `%`, `$`, `\`,
line ends) cannot lead out of its line; the commands of
`docs/INSTALL.md` work from a clean install; the actions of the `build`
workflow are the versions they are pinned as.

Not checked: anything under systemd itself; Windows and macOS; the
`build` workflow on GitHub.

The fixes of this review have had no independent pass, and they are more
than the change that was reviewed: the `running` file is new with them.
