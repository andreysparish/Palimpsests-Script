# Review 0013 — the journal's head file

Scope: `kernel/src/head.rs` and its use in `kernel/src/pala.rs`,
`kernel/src/run.rs` and `kernel/src/bin/pscript-run.rs`: the journal's head
kept in a file of its own, and the id of each opening. Reviewer: an AI
reviewer that had not seen the code being written. It built the crate and
the programs, made the states a crash leaves at each step by hand and ran
the openings against them, changed the code to see which tests would
notice, and changed no file of the repository.

Result: 13 findings — 2 high, 3 medium, the rest low.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. Two losses of power in a row left a journal that was refused for good: an opening that found the journal one record ahead wrote its own record without first bringing the head file up, so the head file fell two behind | Fixed. An opening brings the head file up to the journal before it writes anything |
| 2 | High. A write to the head file that failed after reaching the file left the head file ahead of the journal, once the record was taken back: the look of a journal with its tail cut off | Fixed. The record is taken back only when the head file is seen to hold the mark before and the place the write went to has been emptied; otherwise it stays, one record ahead, which every opening takes |
| 3 | `--set-aside` and `--verify` went by the journal alone when no head file lay beside it, so a head file kept elsewhere was passed over and a record written whole could be cut | Fixed. Both are refused when the head file is not there; the journal is gone by alone only with `--no-head`, and then what cannot be told is said. A run refused for a torn tail names the whole command |
| 4 | A crash while the head file was being made left a file that was neither taken nor replaced | Fixed. It is written whole under another name and then given its own |
| 5 | A mark spoilt in the head file made the reader go by the one before, silently: with the last record cut as well, the two agreed. Within what the head file never claimed against a writer of both files, but two faults of storage alone could do it | Bounded. The reader says when the other place is spoilt. A journal that ends where the older mark says is then not continued, not passed and not cut: it may have lost its last record. With the journal one record ahead it is what a loss of power leaves, and the opening makes the head file whole. Closing it needs a key or a witness: left open |
| 6 | The two places lay in one block of the disk, so a write to one could spoil both | Fixed. They are 4096 bytes apart |
| 7 | Something at the head file's path that is not a file could make `--verify` wait for ever | Fixed. Only a plain file is opened; a link is not followed |
| 8 | `--verify` of a journal in use could say it was not what its head file says | Fixed. A head file that changed while the journal was read is said to be in use |
| 9 | `--verify` said "is what it says" of a journal one record ahead | Fixed. It says which of the two it is |
| 10 | A head file for no records is taken beside any journal of one record | Stands, and is said: it is what an interrupted making leaves |
| 11 | The head file was not locked: two journals could be given one | Fixed. It is held like the journal |
| 12 | The id of an opening drew four times on what is one draw, and its description claimed more than the standard library promises | Fixed. One draw, described as what it is |
| 13 | Sentences in the descriptions that were false or claimed too much | Corrected with the above |

Changes to the code that no test noticed were reported in twelve places.
Tests were added for nine of them. Still not under test: what goes into
the id of an opening; a head file for no records told from one that only
says it holds none; and the writes to disk, which only show after a loss of
power.

## Left open

- Someone who can write both files can make them agree, and both put back
  together to an earlier state agree too. Nothing is signed or witnessed.
- A refused making of a journal with a head file can leave an empty journal
  file where there was none.
- Not run: Windows and macOS, beyond the tests in CI.
- These fixes have had no independent pass.
