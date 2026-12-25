# 0027. Release 0.1.0

What was reviewed: the change that makes the tree at `033fbc7` release
0.1.0: the version of the packages, the profile of events fixed as
version 1, and the documents that say so, with the note on a run with a
model that has learned weights (`docs/measured/0002`).

Who reviewed: an AI reviewer, on copies of the tree before and after, who
did not write the change. It ran what it claims unless the row says
"read".

Nothing but what is described was found in the change: the profile's
events, fields and sets are the same byte for byte, the kernel's code is
the same but for a comment and one test's expectation, and the pinned
vectors do not change, as they should not: an event in a vector does not
name its profile. A journal written before the release is read with its
events counted and not judged, and ends well; a journal of the release
with one event relabelled is refused.

| # | Finding | What was done |
|---|---|---|
| 1 | Medium (read). The changelog and the install notes spoke of macOS as of Windows, where CI's job for macOS is often not begun and is not a gate | Fixed. Said as it is |
| 2 | Low. A sentence left in the changelog said "version 0 until the first release" | Fixed |
| 3 | Low. The workflow that builds said there had been no release | Fixed |
| 4 | Low. "Keeps the programs as its artifacts" said more than is so: for a time, to whoever is signed in, not signed | Fixed |
| 5 | Low. "Journals written before name version 0" is not so of those written before events named a profile | Fixed |
| 6 | Low. The note on the run said every journal was checked again; the key's marks of two were not, the keys not having been sent | Fixed |
| 7 | Low. The note said being confined cost 1.9 s, all of it in loading; loading took 3.8 s longer and the run 1.9 s | Fixed |
| 8 | Low. The install notes said nothing can be run with Smart App Control on; a program built elsewhere was not tried | Fixed. Said as it was seen |
| 9 | Notes. The profile is fixed with two classes of actor and a null `call` never shown in a vector, and fourteen kinds of event held against it through the vectors alone; a journal with no key whose events are relabelled as version 0 is not judged; the install notes told the reader to build what is being worked on, not the release | The first two in `DEFERRED.md`; the third fixed |

The fixes were seen by their author alone.
