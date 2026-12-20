# Review 0001 — the kernel, first pass

Scope: `kernel.py`, `policy.py`, `watchdog.py`, `journal.py` as first written.
Reviewer: an AI reviewer that had not seen the code being written. It was given
the code and the rules the kernel must keep, asked for defects only, and was
free to run the code. It did not change any file.

Result: 26 findings — 5 high, 13 medium, 8 low. Each is listed with what was
done. "Fixed" means the behaviour changed and a test now holds it.

## High

| # | Finding | Outcome |
|---|---|---|
| 1 | Any actor could raise any signal and so fire any stop rule; an actor that became labelled at run time could still request stops | Fixed. Signals need an `allow.signal` rule. A labelled actor cannot request stops or raise a signal that stops anyone. The pre-run check refuses a policy that lets an actor reading outside data raise such a signal |
| 2 | A weaker stop replaced a stronger one, which then became resumable | Fixed. Stops only escalate; a request that would not stop the target more firmly is refused on the record |
| 3 | A full stop made through the watchdog alone could be undone without a new start and without a record | Fixed. The watchdog counts full stops; a kernel that sees a count it did not start with treats the run as over. The stop is recorded at the next start |
| 4 | Message bodies and board values were passed by reference, so a sender could change a body after it was approved and a reader could write the board | Fixed. Data crosses the kernel as a plain-data copy in both directions; anything that is not plain data is denied on the record |
| 5 | `start()` could be called again and revived killed actors with old queues | Fixed. A run starts once. A new run after a full stop begins with nothing carried over |

## Medium

| # | Finding | Outcome |
|---|---|---|
| 6 | A full stop moved killed and stopped actors to paused | Fixed. Only a running actor moves to its safe state |
| 7 | A journal failure partway through `start()` left a half-started kernel | Fixed. All start records are written first; if one fails nothing has started |
| 8 | A budget stop was applied after the action it should have prevented, and was lost if its record failed | Fixed. An attempt is counted before it is carried out and refused if it trips a budget. A stop whose record fails is applied when the journal returns |
| 9 | Safe-state moves during a journal outage were never recorded, and switched or holding actors had no way back | Fixed. The moves are recorded on recovery; an operator can resume paused, holding and switched actors |
| 10 | Resetting a full stop released the latch before recording it | Fixed. The reset is recorded first; if that fails the stop stays in effect |
| 11 | Delivery, and the labels acquired with it, was not recorded | Fixed. Delivery and board reads record the labels they bring |
| 12 | Removing a board key dropped its label; reading an absent key was unrecorded | Fixed. Labels belong to the area for the run, and every read is recorded and labels the reader, present or not |
| 13 | A budget on a fallback actor satisfied the cycle check but could never fire | Fixed. A stop rule on a fallback is a finding; a cycle needs a budget on a member that can be stopped |
| 14 | `deny_untrusted = false` passed the check; a later, stricter rule was silently shadowed | Fixed. The option is removed: a labelled actor never calls tools. A message rule shadowed by an earlier one with a different `hold` is a finding |
| 15 | Tool results came back outside the kernel, unlabelled | Fixed, then corrected in review 0002. What a tool returns counts as outside data unless its rule says `returns_untrusted = false` |
| 16 | An exception from one actor's kill aborted the full stop | Fixed. One failed kill, or a failing clock, does not spare the rest |
| 17 | `window_s = nan` or `inf` was accepted and failed later | Fixed. Rejected when the policy is parsed |
| 18 | Held and denied attempts were not counted; board patches had no counter; counters grew without bound | Fixed, with one part open. Attempts are counted, including held and denied ones; `board_patches` and `denials` are counters; only counters a rule uses are kept, and they are pruned. **Open:** the cycle check looks at message rules only, not loops through the board |

## Low

| # | Finding | Outcome |
|---|---|---|
| 19 | Flags accepted non-boolean values | Fixed. A flag is `true` or `false` |
| 20 | Unknown budget counters, `@all` where it means nothing, and stray keys beside a signal were accepted | Fixed. Each is rejected or reported |
| 21 | Two actors with one id: the last one won | Fixed. Refused |
| 22 | Several stop and delivery paths did nothing without saying so | Fixed. Refusals carry a reason; a message to a stopped or killed actor is denied; a held message for one is dropped on the record |
| 23 | Some failing calls left no record | Fixed. Unknown callers, non-plain bodies and arguments, and a bad replacement body are denied on the record |
| 24 | `FileJournal` could repeat a sequence number and join a torn line | Fixed. After a failed write it refuses until reopened; a torn last line is closed off and numbered |
| 25 | Ambiguous fields for an investigation | Partly fixed. Actor ids cannot contain a colon, so `operator:`, `request:` and `untrusted:` are unambiguous; each run is numbered; `actor_started` carries the manifest digest. **Stands:** a full stop recorded late appears after later records; it carries its own time |
| 26 | Callers name themselves; nothing in-process stops one caller acting as another | **Stands, by design of this stage.** The separation comes from giving each actor its own channel at the process boundary, which is not built yet. Stated in the kernel's module text and in the README |

## Open after this review

- Loops through the board are not seen by the cycle check.
- No caller identity until the process boundary exists.

The reworked code was reviewed again; see review 0002.
