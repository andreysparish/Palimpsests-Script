# 0029. Files made into something else before they come in

What was reviewed: converters (`docs/adr/0009-converters.md`). The rules
in both kernels (`kernel/src/kernel/files.rs`, `kernel/src/policy.rs`,
`src/palimpsests_script/_files.py`, `policy.py`), the vectors and the
fuzzer for them; and the side that runs a converter and reads what it
made (`kernel/src/intake.rs`, `store.rs`, `broker.rs`, `run.rs`), with
the first converter (`kernel/src/telling.rs`,
`kernel/src/bin/pscript-journal-text.rs`).

Who reviewed: two AI reviewers, each on a copy of the tree, neither of
whom wrote the change: one the rules, one the processes and files. Each
ran what it claims unless the row says "read". The second ran converters
and journals of its own making against a confined run on Linux. Nothing
was run on Windows or macOS.

The two kernels did not differ on anything either reviewer or the fuzzer
gave them. A converter confined on Linux read nothing but its file and
wrote nothing but its place; one that ignored being asked to end was
ended in time, with what it had started; a full stop during a conversion
ended it and recorded no false failure.

## The rules

| # | Finding | What was done |
|---|---|---|
| 1 | Medium. No test held the kernel to the bound on the length of the texts the new calls take: with the bound taken out of the Rust kernel every test passed | Fixed. Vectors at the bound and past it for each text, the same in the fuzzer, and deliberate faults |
| 2 | Medium. A refusal of what a converter made named the file with the type it was made into, and said "type is not a media type" of a type that was one; a converter's failure named the same file with the type it came as | Fixed. A refusal names the file as it came. What is asked of what was made has words of its own |
| 3 | Medium. Whether a file was converted went by the order of the rules and by the file's size, which its author chooses: with a rule for `*/*` beside one that has journals converted, a journal small enough came in as it was. The check before a run found nothing | Fixed. A kind of file one rule has made into something else and another takes as it is, is a finding (`unconverted`), in both kernels, with vectors; such a policy does not run |
| 4 | Low. `refuse_file` put any text on the record under the kernel's name, in the kernel's own words if the caller chose them: empty, with line breaks, with characters that are not seen | Fixed. Recorded as told (`file_told`), not as the kernel's refusal of a file (`file`); the file is named and typed as a file is; the reason is a line of plain text of at most 200 bytes |
| 5 | Low. In the reference kernel, what a file was made from given as anything but three things raised an error that was not the kernel's | Fixed, with a test |
| 6 | Low. In the reference kernel, a policy built by hand with a converter that was not three things broke the check, and one with an empty converter had the digest of the rule without one | Fixed, with tests |
| 7 | Low. `pscript pack` took a `wait_ms` the run then refused | Fixed |
| 8 | Low. The fuzzer reached the new calls thinly: a made file came in about once in fifty scripts, and never where a rule with a converter and one without met | Changed: most made files are told as a converter that did its work would; rules are now and then made to meet |
| 9 | Low. Not in any vector: a converter's name at its longest, with `_`, beginning with a digit; `null` for the three keys; nothing made; what was made being the bytes it was made from; made as a kind the run holds as another; the calls before a run and after it | Added |
| 10 | Note. The profile cannot say that the four fields a made file adds stand together or not at all; `from` was an actor's name in other events and a digest here | The field is `from_digest`. The first is in `DEFERRED.md` |
| 11 | Note. In a run the kernel's refusals of another type and of too much cannot happen: the intake tells it the rule's own type and reads no more than the rule allows. Nothing looks into what was made to see that it is the kind it is called | Said in the decision record |

## Running a converter

| # | Finding | What was done |
|---|---|---|
| 12 | High. The first converter as the install notes had it set up refused every file: the run puts the two files last, the program wanted them first | Fixed. The option stands before the files or after them, and the test of a run starts it as the notes say |
| 13 | High. A converter could have everything stopped: it left 400,000 files in the place it writes, and clearing them took longer than the kernel may be silent | Fixed. The kernel says it is alive as it clears, and clears at most 20,000 files of a place at once; the rest is left and said. As a run begins, before there is a watchdog to be silent to, at most sixteen places that earlier runs left are cleared, each as far |
| 14 | High. What could not be cleared was passed over: one file's converter could spoil every later conversion, and keep the next run from beginning | Fixed. Each conversion has a place made for it, under a name not known beforehand, and none uses another's. What cannot be cleared at the beginning of a run is left |
| 15 | Medium. What a converter is let read was held to nothing: given the run's directory, it read the journal, the key and the store, and the run still said it was confined to its file | Fixed. Held to what an actor may be given; an empty name is refused; the run says what converters are let read. A converter's program is one of the run's, which no actor is given to write |
| 16 | Medium. What a converter printed went into a pipe no one read: past what a pipe holds, the converter waited and was ended as too slow | Fixed: it goes nowhere. No test: in `DEFERRED.md` |
| 17 | Medium. Every waiting file was converted in one go, and the files that end or stop a run were not looked for meanwhile; a conversion was begun for an actor that was gone | Fixed. One conversion at a look; none for an actor that is not there |
| 18 | Medium. The text of a journal could be longer than `--at-most`, by the line that says what was left out, and by far with a long reason in the line on events; set to the rule's own limit, as the notes had it, every journal that needed cutting was refused | Fixed. Never longer than asked, with a test over some six hundred limits |
| 19 | Medium. Characters that are not seen reached the reader as they were: among them the ones a hidden instruction can be written in | Fixed. A list of what is printed as itself, and nothing else is |
| 20 | Medium. One record with enough in it left no room for any record after it | Fixed. A record's line has a longest length, and so do the names taken from the journal into the lines above |
| 21 | Medium where a confined process can leave its group (macOS, Windows; read), a note unconfined. A process a converter left behind wrote what the next file was "made" into | Fixed by the place of its own (14). What is taken as made is a file with one name |
| 22 | Low. After a run cut off during a conversion, the file as it came stayed in the store | Fixed, with a test |
| 23 | Low. A converter that ended by itself was collected before the watchdog was told to forget it | Narrowed: the watchdog is told at once. The order an actor has is in `DEFERRED.md` |
| 24 | Low. The verdict line said "sound" of a journal whose events were not as their profile says, where `--verify` fails; and nothing said that a journal cut off between records reads as sound | Fixed in the text. The program still ends with 0: what it wrote is what says it |
| 25 | Low. Records were not written so that Markdown or HTML in them is not read as such | Fixed. They stand in a fenced block, and the mark that closes one is not printed as itself |
| 26 | Low. A word with NUL in it was taken when a run was planned and failed at every file; a launcher that could not confine read as a converter that failed | Fixed |
| 27 | Note. The journal does not say that a conversion began, or that a full stop cut one off | In `DEFERRED.md`, and in the decision record |
| 28 | Tests. No test with a watchdog of the one-shot process by itself; the confined half of the run test is passed over where nothing can confine; a slow converter was not shown to have been ended; confinement was shown by one write | A test of a long conversion under a short silence, and of a full stop during one, with what the converter started shown gone; a converter that links in place of writing; what was left behind; what converters may read. The rest is in `DEFERRED.md` |

## A second look at the fixes

A third AI reviewer, who did neither the change nor the first review,
went through every row above against the fixes, on a copy, and ran both
kernels' tests, the vectors, the fuzzer and scenarios of its own. It
found every row closed, row 23 narrowed as said, and no input on which
the kernels differ.

| # | Finding | What was done |
|---|---|---|
| 29 | Low. What earlier runs left was cleared as a run begins without the bound that clearing has during a run: a slow beginning, by as much as was left. No watchdog is up then, so no stop comes of it | Fixed: bounded there too |
| 30 | Note. A refusal the intake tells the kernel in words that do not fit what the kernel takes would end the run where it should refuse a file. All of today's fit; no test holds each to it | In `DEFERRED.md` |
| 31 | Notes. The finding `unconverted` also names a rule that lets nothing in; a path given to an actor and to a converter is said to be a converter's; a file named exactly `--at-most` cannot be told to the first converter | Kept |

These last fixes were seen by their author alone.

Deliberate faults for the change: `tools/faults_made.py`. Five that no
test can notice were taken out of it: three that change nothing, and two
that need a size below nothing or a launcher that cannot confine.
