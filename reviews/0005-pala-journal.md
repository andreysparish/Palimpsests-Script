# Review 0005 — the PALA-1 journal

Scope: `kernel/src/pala.rs` and its tests as first written — a journal that
writes PALA-1 records to a file and reads a file back to check its chain.
Reviewer: an AI reviewer that had not seen the code being written. It was
given the module, the PALA-1 specification and its reference verifier, and
the scope the module claims; it was asked for records the specification
would fault, for ways a record could be reported written and not be, for
panics from file contents, for false claims in the header, and for faults
the tests would not notice. It ran 4000 damaged chains through this reader
and the reference verifier, and 37 deliberate faults through the tests. It
changed no file.

Result: 9 findings — 3 high, 6 medium.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. Two journals could open one file; both were told their records were written, and the file ended as a chain that could never be opened again | Fixed. The file is locked while a journal has it; a second opening is refused |
| 2 | High. Damage in the middle of a file — one flipped bit in a record's magic — was taken for a torn tail, and setting it aside cut off eight whole records that had been acted on | Fixed. A torn tail is only the beginning of the one record that would come next: right magic, version, sequence number and link, with nothing after it that looks like a further record. Anything else is damage; it is reported as such, makes the chain not sound, and is never cut |
| 3 | High. A new file's name was not made durable, and a journal that had vanished was silently begun afresh | Fixed. `create` begins a journal and makes the folder entry durable; `open` continues one and refuses a missing or empty file |
| 4 | Setting a torn tail aside could not be run again after a crash part-way, and cut before the copy was safe | Fixed. An identical copy already there is used, a different one is left alone and a new name taken; the copy and its folder entry are made durable before the journal is cut; all on one locked handle |
| 5 | At the largest sequence number: a panic after a durable write, and a wrap to zero the reference counts as a gap | Fixed. Nothing follows the largest number: the reader reports a gap, the writer refuses. A file whose chain does not start at 0 is refused |
| 6 | `open` read the whole file into memory | Fixed. Files are read through, record by record, holding only the state of the chain |
| 7 | The header made claims the writer did not keep: a boot id could be zero or reused, and a clock that stepped back was rewritten in silence | Fixed. A boot id that is zero or already in the file is refused. When the clock given is not the time written, the record's body says what the clock read |
| 8 | Public functions that silently cut lengths too large for their fields | Fixed. They are no longer public; the writer checks before it writes |
| 9 | 26 of 37 deliberate faults passed the tests: every rule of the reader but two, and the whole fail-closed path | Fixed. One test per rule of the reader, a store that fails on purpose for the writer, the exact bytes of an event. 44 faults in this module are now in `tools/faults.py`, and the tests catch each |

## Checked against the specification

- This reader over the twelve records of the specification's test vectors:
  sound, with the head the vectors give.
- The specification's reference verifier over a file written by this
  journal, across two openings: sound, with the head the journal reports.
- The first two records of the vectors are in the tests as known answers.

These two cross-checks were run by hand; they are not part of CI, since the
specification's files are not in this repository.

## Left open

- The fixes above have not had an independent pass.
- Not tested: what happens when the disk itself refuses a write or a sync
  (the path is exercised only with a store that fails on purpose), and
  anything on a file system that does not keep its promises about sync.
- On Windows the folder entry of a new file is not made durable by this
  code.
