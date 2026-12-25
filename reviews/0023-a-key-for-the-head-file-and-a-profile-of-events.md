# Review 0023 — a key for the journal's head file, and a profile of events

Scope: the key a head file's marks are made with (`kernel/src/key.rs`, the
second form of the head file in `kernel/src/head.rs`, the journal's use of
it in `kernel/src/pala.rs`, `journal_key`, `--key` and `--no-key` in
`kernel/src/run.rs` and `pscript-run`, `pscript key` and the key that
`pscript init` makes); the profile of events
(`profile/pscript-events.json`, `kernel/src/profile.rs`, the reading of
events as a journal is read back, `tools/check_profile.py`); the tests and
texts that go with them. Reviewer: an AI reviewer that had not seen the
code being written. Two passes: the second over the fixes of the first,
by a reviewer that had seen neither.

How it was done: journals and head files were written with and without a
key and then changed by hand as someone who can write both files and
cannot read the key could change them: records replaced, added and cut
off, marks emptied, spoilt, moved and taken from other journals; what
`--verify`, the next opening and `--set-aside` then did was looked at.
What a loss of power leaves was built by hand at each step of a write,
for journals of one to five records. Event bodies were written by hand
with names twice, out of order, with space between them and with numbers
written other ways. Wrong versions of the new lines were tried against
the tests.

Result of the first pass: 11 findings — 1 high, 4 medium. Of the second:
9 — 2 medium. Of the third: 4 — 1 high, 1 medium.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. The key made marks, not records, and a record is written before its mark; a journal one record ahead of its newest mark was taken for what a loss of power leaves, whatever that record was. So without the key the last record could be changed for another (with its mark emptied, which read as a place emptied on purpose), a record could be added, and the last record could be cut off; `--verify` with the key passed all three, and the next opening made a mark with the key for what it found | Fixed. With a key, a record after the newest mark is not the journal's: nobody was told that it was written. The journal is not passed and not continued until that record is set aside with the key, as a torn tail is, and the opening that follows a failed write sets it aside too. With a key a place that holds nothing is not one that was emptied: where no mark is to be, the key's holder writes that the place is void |
| 2 | Medium. The mark for no records is the same for every journal of one key, and beside it a journal of one record passed, whatever the record | Fixed for the record: it is one that no mark stands for. The mark itself is still the same for every journal of a key: below |
| 3 | Medium. An event's body that was not one JSON table, or that named no profile, was counted and passed; so was one that named another version | Fixed for the first two: a journal with an event that names no profile is not passed. Events of another version are counted and not judged: this program does not know what they should say |
| 4 | Medium. Read back without `--key`, a journal and head file put in a keyed journal's place that were made without a key pass, with a line that says the marks were made without one | Not changed. That a journal is kept with a key is known from the run's file alone. Said in the texts and in `DEFERRED.md` |
| 5 | Medium. A run that is not confined was begun with a key and nothing said: its actors run as the key's owner and can read it | Fixed. The run says so when it begins. A hard link to the key under a path given to an actor is not looked for: in `DEFERRED.md` |
| 6 | Low. A body with a name twice passed as what the last of them said; another reader could read the first | Fixed. A body is read against the profile only if it is written as a run writes one |
| 7 | Low. The two readings of the profile differed on whole numbers written as `-0` or beyond 64 bits; any whole number passed for a count | Fixed. The second reading takes what fits 64 bits; counts (`run`, `rule`, `hold`, `call`, `version`) are not below zero |
| 8 | Low. `via`, `how`, `cause`, `what` and `reason` are any text | Not changed: some are an operator's own words, and the rest are not closed sets in the kernels |
| 9 | Low. `--key` with `--no-head`, and `--no-key` with `--give-head`, were taken and the key not used | Fixed. Refused as a wrong start (2) |
| 10 | Low. The key's file was looked at under its name and then opened by its name; nothing is asked of its owner, its directory, or, on Windows, of who may read it; the key was not put to disk when made | Fixed in part. What is opened is held against what was looked at; the key is put to disk; the directory `pscript init` makes for it is its owner's alone. The rest is in `DEFERRED.md` |
| 11 | Low. The texts said a journal is kept with a key from its first record or not at all, and a journal begun without a head file can be given one with a key | Fixed in the texts |
| 12 | Second pass, medium. After the fix of 1, a journal of exactly two records could still have its last one cut off with the mark emptied: beside the mark for one record an empty place was taken for one never written, which it is only in a head file given to a journal of one record | Fixed. An empty place is taken for one never written only beside the mark for no records; a head file begun with records there says that its other place is void |
| 13 | Second pass, medium. Someone who can write only the head file can spoil its newest mark. The last record is then one that no mark stands for, the run names the command that sets it aside, and that command said only that a torn tail had been set aside: a whole record, written, marked and acted on, was taken out of the journal by its operator's hand with nothing saying so | Fixed in what is said, not in what can be done. Setting such a record aside says that a whole record went, where it is kept, and, when the place of its mark held something that was no mark, that the record may have been the journal's own. In `DEFERRED.md` |
| 14 | Second pass, low to medium. A place said to be void said only for which mark: one taken from another journal of the same key, for the same count, was taken here, and with it a last record could be cut off | Fixed. A void place carries the hashes of the mark it follows |
| 15 | Second pass, low. With both files removed a run begins a new journal with the key and nothing says there was one before; the mark for no records beside an emptied journal passes | Not changed: it takes a witness outside the machine. Said where the key is described |
| 16 | Second pass, low. The opening that follows a failed write cut the unmarked record before emptying a place the failed mark had spoilt: power lost between the two left a journal that nothing takes up | Fixed. The place is emptied first, by the journal that knows no mark was lost there |
| 17 | Second pass, low. The count after the last there can be was taken as that last | Fixed. Nothing is void after it |
| 18 | Second pass, low. Texts that no longer said what is done with a key | Fixed |
| 19 | Third pass, high. After the fixes of 12 and 14 the last record could still be cut off: any whole mark of the key in the other place was taken for the mark before, whatever its count and its journal. A mark of another journal of the same key, or one of this journal's first two, put where the newest mark was, with the last record cut, passed with the key and was continued. With the record left, it was set aside without the words that say it may have been the journal's own | Fixed. The mark in the other place counts only if it is the mark before the newest: one less in count, no longer, and of the same first record. Anything else there is a spoilt place, with a key and without |
| 20 | Third pass, medium. The key's mark for no records is the same for every journal of that key, and beside the mark for one record it is what a journal of one record has: a journal of two could be cut to one with it | Fixed. With a key a head file is begun once the journal's first record is written, so there is no mark for no records; one found is refused. A loss of power between the first record and the head file leaves a journal that is given a head file by hand |
| 21 | Third pass, low. A write of a mark that failed emptied the place and cut the record even when the head file was two marks behind, which hid a newest mark that had been spoilt | Fixed: only when the head file holds the mark before. Not reached by a test |
| 22 | Third pass, low. The opening that follows a failed write does not empty a spoilt place when a mark reached the file and its write said it had not: the journal is then refused for good | Not changed: two faults at once, nothing lost. In `DEFERRED.md` |

Checked and found sound, first pass: HMAC against RFC 4231 and at the
edge of a block; a key's id; marks refused for another key, a changed bit,
a part moved between places, a mark made with a key beside one made
without, two keys; a keyed journal not continued, made over or set aside
without its key, with the files left as they were; a key parsed only as
64 digits, and nothing of it in what is said; the key, its directory, a
directory it is in and another name for it refused in what an actor is
given. Second pass: what a loss of power leaves at each step of a write,
of the making of a journal and of setting a record aside, for journals of
one to five records, each taken up by the next opening or by `--set-aside`
with no record lost that was said to be written; voids for another count,
in both places, made without the key, in a head file kept without a key;
a journal kept without a key behaving as before throughout.

A third pass, by a reviewer that had seen neither of the first two, went
over the fixes of 12 to 18 and the change that tries a lock for half a
second: 4,505 states of a journal and its head file, made by hand, were
put to the reader, the opening and the setting aside, with and without a
key. It found 19 to 22, and found the rest to hold.

Not done: the fixes of 19 to 21 have been seen by their author alone. What a loss of power really leaves was not
tried, only built by hand. Nothing was run on Windows or macOS.
