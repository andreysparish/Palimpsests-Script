# 0028. Two versions of the profile of events

What was reviewed: what follows release 0.1.0 in the tree that is worked
on: version 1 of the profile of events kept as it was fixed
(`profile/pscript-events-1.json`), version 2 with the events of things
and files (`profile/pscript-events.json`), and the kernel holding each
event of a journal against the version it names (`kernel/src/profile.rs`).

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change. It ran what it claims unless the row says "read".

Version 1 is the file of the release byte for byte, and an event that
names it is held against it alone: the five events of things and files,
and what version 2 lets a refusal say besides, are refused under the
name of version 1. No name near one the program has chose a profile. A
journal of release 0.1.0 is passed with its events judged; one from
before the release is passed with its events counted and not judged.

| # | Finding | What was done |
|---|---|---|
| 1 | Medium. A build between releases named its events `pscript-events/2`, the name version 2 will have once fixed: its journals could not be told from a release's, and would be wrongly passed or wrongly refused if version 2 changed | Fixed. A profile that is not fixed is named with `-dev` after it, here `pscript-events/2-dev`; a release takes that away. The workflow that builds refuses a tag on a tree whose version or profile says it is between releases |
| 2 | Medium. Nothing held the kernel to taking a profile's name whole: three looser ways of matching passed every test | Fixed. Fourteen names near the known ones are in the test, and a deliberate fault |
| 3 | Medium. Taking what an event may say, or the sets, from version 2 for an event of version 1 passed every test | Fixed for what an event may say, by a test and a deliberate fault. The sets are the same in both versions today |
| 4 | Low. An event that names a profile the program does not have was not looked at at all, not even for being written as a run writes | Changed. How a body is written is asked first, of every body that names a profile. Such an event is still counted and not judged, and does not fail the check: in `DEFERRED.md` |
| 5 | Low. A journal of a release taken up by a later build has events of two versions; the check passes it with one count for both, and nothing said so | The install notes say it. A count for each version is in `DEFERRED.md` |
| 6 | Low. In version 2 a refusal's `digest` is text where other digests are held to be digests | Kept: it is what was asked with, which may be no digest |
| 7 | Notes. The test that version 2 only adds to version 1 does not compare the words that describe a type; the documents named one file where there are two | The second fixed |

The fixes were seen by their author alone.
