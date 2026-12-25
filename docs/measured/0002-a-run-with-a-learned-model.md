# Measured 0002. A run with a model that has learned weights

25 December 2026.

## What was run

The runs of `tools/model_run.py` and of the examples, at commit `033fbc7`,
by hand, by a person who did not write the code, working with an AI
assistant. The journals, what they name, the descriptions of the runs and
the notes were sent back, and every journal was checked again on another
machine with `pscript-run --verify` and `--kept`: what the notes say of
them is what the journals say, except the key's marks of the two runs
kept with a key, the keys not having been sent.

The machine: Intel Core Ultra 9 185H (16 cores), 31.5 GB of memory, no
graphics processor used. Ubuntu 24.04 under WSL2 on Windows 11, kernel
6.6.114, Landlock at version 3, so actors ran confined to files and
sockets; on that kernel signals to other processes are not stopped, and
the run says so.

The model: Qwen2.5-1.5B-Instruct, GGUF, weights at about 4 bits
(`Q4_K_M`), 1,117,320,736 bytes, SHA-256
`6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`, from
the model's own repository. Each actor loads the file for itself.

## What was found

| Run | Ended with | Messages | Time | What it shows |
|---|---|---|---|---|
| Two actors without a model, confined | 0 | 4 sent, 4 delivered | | 15 records; the chain, the events, the head file and the key's marks hold |
| Two actors with the model, not confined | 0 | 4, 4, none refused | 17.7 s | each actor loaded the model in 9.2 s; the longest pass was 0.22 s |
| The same, confined | 0 | 4, 4, none refused | 19.6 s | each loaded the model in 13.0 s; the longest pass was 0.17 s |
| Stopped by the stop file | 3 | 1, 1 | 5.0 s | 0.044 s from the stop file to every process ended; both actors stopped in order, none killed, none left |
| Paused by a budget on steps | 5 | 3, 3, 1 refused | 37.5 s | the worker was paused at its 40th step; its next call was refused; the longest it would have waited to hear the pause was 0.099 s |
| Three actors from a profile, with a key | 0 | | | 17 records; held with the key; refused without it unless told to go by the marks unchecked |

- Confined and not, the model wrote the same four messages, byte for
  byte, by their digests. Confined, the run took 1.9 s longer; loading
  the model took 3.8 s longer in each actor, and the passes were no
  slower.
- What the model wrote was to the point and well formed, and was cut at
  the 24 tokens allowed. One field asks the model how many steps it took:
  it wrote 1 where the actor had taken 66. What a model says of its own
  work is not what the kernel counted.
- A copy of a run with one letter changed in one of the files the journal
  names was told: one changed, and which.

## What was not

- Nothing could be built or run on Windows itself on that machine: Smart
  App Control did not let the compiler start, nor the model's library
  once it was built elsewhere. On Windows the project has been run by CI
  alone.
- Two failures in building llama.cpp on Windows that are not this
  project's are in the install notes: a system language other than
  English, and a user's name in other than Latin letters.
- One model, one machine, four short messages. Nothing here says how a
  longer exchange goes, or one with a use.
