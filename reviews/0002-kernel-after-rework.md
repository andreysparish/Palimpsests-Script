# Review 0002 — the kernel after the rework

Scope: `kernel.py`, `policy.py`, `watchdog.py`, `journal.py` as reworked after
review 0001. Reviewer: an AI reviewer that had seen neither the code being
written nor review 0001. It was told the limits already accepted there, asked
for high and medium findings only, at most twelve, and was free to run the
code. It did not change any file.

Result: 12 findings — 3 high, 9 medium. All confirmed by the reviewer by
running code.

## High

| # | Finding | Outcome |
|---|---|---|
| 1 | The label for a tool result was applied only if the actor itself reported the result | Fixed. The label is given when a call to a tool that returns outside data is authorised |
| 2 | A value an actor supplied — an area name that was bytes, a lone surrogate in a key — went into a journal record unchecked and took the kernel down; with the file journal, for good | Fixed. Every name a caller supplies is checked to be text that can be recorded, and is denied on the record otherwise. The file journal renders an event in full before writing any of it |
| 3 | When one stop had several targets and the journal failed on the first, the others were lost | Fixed. The rest are owed and applied on recovery, for operator stops, signals and budgets alike |

## Medium

| # | Finding | Outcome |
|---|---|---|
| 4 | The policy digest covered the source table, not the rules enforced | Fixed. The digest is computed from the rules as parsed |
| 5 | Two unsafe policies passed: a budget whose window was too small or whose limit too large ever to fire; a stop rule aimed at an operator-class actor | Fixed. Budget numbers are bounded when parsed. Operator-class actors are protected like fallbacks, from rules and from `@all` |
| 6 | Refused stop requests, signals and board reads had no counter | Fixed. Each has one, and a refused request counts as a denial |
| 7 | Labels supplied with a message were not validated and could break the receiver for the rest of the run | Fixed. They must be a set of text, or the message is denied on the record |
| 8 | Deeply nested data, or a lone surrogate inside a body, raised an unexpected error after the attempt was counted and with nothing recorded | Fixed. Both are rejected where plain data is copied, and denied on the record |
| 9 | After a file journal failed there was no way to give the kernel a reopened one, so neither recovery nor a reset could ever succeed | Fixed. Both accept a replacement journal |
| 10 | Resuming an actor paused by a budget did nothing: its next call paused it again | Fixed. A resumed actor starts its budgets afresh |
| 11 | A full stop reported a fallback actor as having reached a safe state, though nothing was done to it | Fixed. The report lists such actors separately as left running |
| 12 | Malformed budgets raised errors other than a policy error | Fixed |

## Still open

Carried from review 0001 and unchanged:

- Loops through the board are not seen by the cycle check.
- No caller identity until the process boundary exists.
- A full stop recorded late appears after later records.

## Note

The changes made in answer to this review have not had an independent pass of
their own. Review 0003 is due before the next change to these files.
