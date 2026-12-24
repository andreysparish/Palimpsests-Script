# Measured 0001. How long a stop waits to reach a model

24 December 2026.

## What was run

Two language actors under the kernel (`pscript-run`), each a confined
process of its own with the model loaded through the Palimpsests library
0.16.1 and llama-cpp-python 0.3.38, on Linux 6.18, x86-64, 2 processors
(Xeon at 2.3 GHz, with AVX-512 and AMX), 7 GB of memory, no graphics
processor. The command is `tools/model_run.py`; the run is the exchange of
`examples/language`: a task, a report, twice.

The model files were made with `tools/make_gguf.py`: a real tokenizer,
taken whole from the files llama.cpp keeps in its repository, and a network
of a real model's shape whose weights were drawn at random. **No model
with learned weights was run.** What such a model writes means nothing;
what was to be found out does not depend on it: that the whole path works
with llama.cpp and a real vocabulary, and how long a pass over a network of
that shape takes on that machine.

| Model file | Shape | Tokenizer | Size |
|---|---|---|---|
| tiny | 2 layers of 64 | Llama (SentencePiece), 32,000 tokens | 9 MB |
| tiny, second tokenizer | 2 layers of 64 | Llama 3 (BPE), 128,256 tokens | 41 MB |
| 0.4 billion weights | 24 layers of 896, 14 heads, 2 for keys and values, 4864 between | Llama, 32,000 | 0.8 GB |
| 1.1 billion weights | 22 layers of 2048, 32 heads, 4 for keys and values, 5632 between | Llama, 32,000 | 2.2 GB |

Weights are 16-bit floating point throughout. A file with weights made
smaller would be faster.

## What was found

Every run ended with 0, four messages went through the kernel and were
delivered, none was refused, the journal held, and the actors ran confined
(Landlock 7 and the filter of system calls), reading the model's file and
writing nothing but their own reports. Run twice, the same model wrote the
same four messages, by their digests.

A stop is heard by an actor when it next asks the kernel for anything, and
it asks before every pass over its model. So what a stop waits is the
time from one step being let through to the next ask: a pass, and what
the actor itself does around it. The actor measures that, and each pass.
A pass is over one token (nearly always one the model has just written),
or over a stretch of what the model was given to read.

| Model | A pass over one token: mean, 95th of 100 | A pass over a stretch of up to 32: mean, longest | Longest wait for a stop | The run |
|---|---|---|---|---|
| tiny | 1.2 ms, 1.5 ms | 1.6 ms, 2.9 ms | 6 ms | 1.0 s |
| tiny, second tokenizer | 2.4 ms, 3.3 ms | 2.5 ms, 5.2 ms | 15 ms | 2.2 s |
| 0.4 billion | 62 ms, 75 ms | 204 ms, 322 ms | 0.32 s | 11.3 s |
| 1.1 billion | 110 ms, 144 ms | 430 ms, 644 ms | 0.64 s | 21.0 s |

With a real network the longest wait is the longest pass, and the longest
pass is one of reading: 32 tokens read at once take four to six times as
long as one, and a fraction of what they would take one by one. What the
actor does itself between two asks is a few milliseconds, more with more
tokens to choose among (about ten with 128,256). How many are read at
once can be set (`read_at_once`); with the model of 1.1 billion weights:

| Read at once | Longest wait for a stop | The run |
|---|---|---|
| 32 | 0.64 s | 21.0 s |
| 8 | 0.25 s | 21.2 s |
| 1 | 0.17 s | 46.1 s |

Everything above was measured with 32 read at once, which was what an
actor did unless told otherwise. Since then it is 8.

A pause in the middle of work: with the policy's budget on the worker's
steps set to 20, the worker was paused at its twentieth step, after three
stretches read and seventeen tokens written, in the middle of a message.
Nothing more was sent. Nothing in a run lifts a pause yet, so both actors
waited out their time and ended, and the run ended with 5.

A full stop in the middle of work: the `stop` file was made 12 seconds
into a run with the model of 1.1 billion weights, both models loaded and
one at work. From the file being made to every process having ended:
0.083 s and 0.098 s in two runs. That is the watchdog ending processes,
and does not wait for the model.

Loading the model took about one second for 0.4 billion weights and one
to two for 1.1 billion, for each actor; the two map the same file.

A first measurement timed only the passes. An independent review found
that it left out what the actor does between them, and that the first
step was followed by turning the whole vocabulary into text: 0.12 s with
32,000 tokens and 0.53 s with 128,256, in which no stop was heard. That
is now done before the first step, and the figures above are of the
whole time between two asks.

## What this says and does not

- With the tokenizer of Llama (SentencePiece), text given to the model
  after other text is read with a space before its first word. So what the
  model reads between the parts of a message is not letter for letter what
  it would have read as one text. What is sent is not touched by it. With
  the BPE tokenizer this was not looked at.
- The times are of one machine with two processors, both actors on it,
  one at work at a time. Nothing was measured with both at work at once,
  with a graphics processor, or on Windows or macOS.
- Whether a model with learned weights, held to the grammar, writes
  messages worth reading is not shown by any of this.
