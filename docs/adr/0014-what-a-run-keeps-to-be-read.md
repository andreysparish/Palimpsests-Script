# 0014. What a run keeps to be read, and who may search it

Status: accepted, 27 December 2026. The first step: the rule, the
question and the answer in the kernel. The second: the collections on
disk, the search of them by words, and an actor's request. The third:
a command that puts a document into a collection as a text, and a
language actor that asks before it answers. The fourth, 28 December
2026: a search by meaning beside the search by words.

## What was wanted

Models that work on a company's matters need what the company knows:
its documents, its notes, what was decided before. Elsewhere a passage
that was found reaches a model as text among text: where it came from
is not recorded, nor that this model saw it. A few documents put where
a search finds them are then enough to steer an answer, and nothing
says afterwards what the model had before it.

## What was decided

- **Searching is not the kernel's work, and not an actor's.** A run may
  keep collections of texts. A program of the run searches them; no
  actor is given the texts or the index. The two kernels stay one: how
  passages are found and ranked is not in them.
- **An actor asks the kernel.** `search`, with a collection's name and
  what is looked for. A rule of the policy says which actor may search
  which collection:

  ```toml
  [[allow.search]]
  actor = ["analyst"]
  collection = "laws"
  labels = ["law"]            # marks, as on a file that comes in
  returns_untrusted = true    # as of a tool; true if left out
  max_passages = 8            # 1 to 64; 8 if left out
  ```

  The first rule that names the actor and the collection decides. A
  collection's name is 1 to 64 of a-z, 0-9 and `. _ -`, beginning and
  ending with a letter or a digit, with no two dots together, and not a
  name some system takes for a device: it is a directory's name on
  every system and part of a label. A question is a text of at most
  1,024 characters.
- **The question is on the record, and marks the one who asked.**
  `search_asked` names the actor, the collection, the rule, and the
  question by its digest (the question itself is kept beside the
  journal, as a message's body is). From then on the actor carries the
  rule's marks and, unless the rule says the collection is not from
  outside, `untrusted:search:<collection>`. It carries them from the
  question and not from the answer, as with a tool: it may have the
  answer before anything more is recorded. What an actor carries keeps
  it from what the rules of record 0013 say, and one that carries
  `untrusted:` marks calls no tool.
- **The answer is on the record.** Whoever searched tells the kernel
  what was found: passages, each the digest of the document it is from,
  where in the document it begins, and its text (at most 4,000
  characters). The kernel refuses an answer that is not written so or
  has more passages than the rule allows, keeps the answer under its
  digest, records `search_answered` with the documents named, and gives
  that digest back: what is handed to the one who asked is what has
  that digest, and only once the kernel has said so. So a journal says
  which documents, and which passages of them, a model had before it.
  An answer may have no passages; that nothing was found is recorded
  too. A search that could not be made is recorded as `search_failed`;
  so is one whose asker was stopped by the time it was to be answered,
  and whoever searched is told that apart from an answer written
  wrongly. A question that nobody comes to answer, because the run
  ended or was stopped whole, is left as asked.
- **Asking is counted.** `searches` is a counter a budget can name.

## The collections, and the search of them

- **A directory the run names.** `knowledge = "knowledge"` in
  `run.toml`. Each collection the policy has a rule for is a directory
  of that name in it; its texts are files ending in `.txt` or `.md`, in
  UTF-8. A run does not begin without a collection its policy names. No
  actor is given the directory, and a run that would give it to one, or
  that keeps it where every confined process reads, does not begin.
- **Read once, when the run begins.** The texts are cut into passages
  and indexed in memory; nothing is written beside them, and a text
  changed while the run goes on is not read again. An index kept on
  disk was weighed and left: it is one more thing to be wrong or stale,
  and reading the most text a run keeps takes ten to thirty seconds. What is
  held to, so that no document can take the run's memory: a text of at
  most 16 MiB; all the collections of a run at most 64 MiB in at most
  20,000 texts, with at most 2,000,000 different words between them.
- **A passage** is a few paragraphs of one text, about 1,200 characters
  and never more than 1,600. It is named by the digest of its file
  (SHA-256 of the bytes) and the byte it begins at: what a journal says
  was shown can be found again in the file, while the file is as it
  was. Its text is the file's from that byte, with the ends of lines
  made one kind and what is blank at its end left off.
- **By words, not by meaning** (BM25). Words are compared without
  capitals. A word of more than five letters also counts, for less,
  towards words that begin with its first five: that finds a word in
  another of its forms, in English and in Ukrainian alike, and now and
  then a word that only begins the same. A question in other words than
  the text's finds nothing. Search by meaning is a later step, beside
  this one and not in its place. Letters are compared as they are
  written: a letter written as a letter and a mark after it (as some
  systems write them) is not found by the same letter written as one.
  Of two passages as good as each other to the last digit, which comes
  first may differ between systems.
- **A search cannot hold the run up.** Of a question's words the 32
  rarest are looked for, and while a search goes on the run says that
  it is alive, as it does while a long file is read: a question made to
  be slow does not bring a full stop.
- **The actor's request** is `search`, with `collection` and `query`;
  the answer is the passages and the digest they were recorded under.
  The kernel is asked first, the search is made, the kernel records
  what was found, and only then is the actor given it. A search that
  cannot be made is recorded as that, and the actor is told only that
  it failed.

## A document into a collection, and a model that asks

- **`pscript shelf <collection> <document>...`** makes a text of a PDF,
  a Word document or a spreadsheet with the converters a run uses for
  files that come in, and puts it into the collection's directory; a
  text is put there as it is if it is UTF-8, and refused if it is not:
  a text made of what it is not would have no word in it to be found.
  Nothing is written through a link, and a text is there whole or not
  at all. It is the operator's act, by hand and
  before a run: what is in a collection is what an operator put there,
  and the digest it says is the one a journal will name. It is not
  confined, as a converter in a run is; it reads no more than a
  converter does, and acts on nothing the document says.
- **A language actor asks before it answers.** Its description names a
  collection and a field of the messages it takes
  (`"searches": {"collection": "laws", "field": "text"}`). For each
  message it asks once, with that field as the question, and the model
  is given what was found after the message, each passage between two
  lines that name the text it is from and where in it, and every line
  of a passage marked as a passage's. A text of a collection may be
  written by anyone; so a passage cannot say that it has ended, that
  another text says something, or that a message came. What it says in
  its own name the model reads, and that is what the rule's labels are
  for. The model does
  not choose what to ask or whether: what was asked is what was sent to
  the actor, which is on the record. A model that writes its own
  questions is a later step.

## Finding by meaning

A search by words finds the question's words. A question in other
words than the text's, or in another language, finds nothing, and that
is most of what people ask.

- **The run has no model, and fetches none.** A run may name an
  embedder: a program of the user's own that, for each text it is
  given, writes a row of numbers; texts that say alike get rows that
  lie alike. Which model that is, is the user's to say. Nothing is
  linked into the run or the kernel for it.
- **It is started as a converter is**: once for a lot of texts, through
  the launcher, confined to the texts it is given and the one file it
  writes, with no network, held to limits and to a time, and ended with
  everything else by a full stop. Texts go to it in a file and rows
  come back in a file; a file that is not exactly as long as the rows
  asked for, or holds what is no number, is no answer. It is given
  what actors ask, which may be what they were told to ask: it is
  confined for that.
- **What it said is kept, and can be made again.** Beside the
  collections, in a directory of the run's own that no actor is given:
  a file for each document, named by the document's digest, under the
  embedder's name, how many numbers it gives, and a mark of the
  program and the words it is started with. The collections and the
  journal are what is true; these files are made from them. The
  directory is one run's at a time (a lock, as on the things a run
  keeps); what an earlier run's embedder left in its places of work is
  cleared away as a run begins.
- **A run does not begin with an embedder that does not answer.** One
  that stops answering while the run goes on does not stop the run:
  that question is searched for by words alone, and the run says so;
  after three questions one after another that it did not answer for
  it is not asked again in that run, since each asking is a program
  started and waited for while no actor is served.
- **The two orders are put together by places, not by scores**
  (reciprocal rank fusion): how alike two rows are and how well words
  match are not numbers of one kind. A passage found by either is
  found; one high in both comes first. Of two as good, the one that
  comes first by its document's digest and its place in it, as in a
  search by words: not by the order the texts were read in.
- **The kernel is as it was.** Who asked, what was asked and which
  passages were shown are recorded as before; how they were found is
  not the kernel's, and the two kernels stay one.

What it does not give: the record does not say whether a search was by
meaning or by words alone (the run says it to whoever runs it); an
embedder that stays running between questions, so each question waits
for a model to start; files of documents that are gone are left in the
index; the index is not held against tampering by whoever can write
where the run keeps it (what is shown is still a passage of the
collection, and is recorded); no embedder is shipped, and none was run
here with a model that learned its numbers; the actors are started
before the passages are asked about, and wait unserved meanwhile; a
run asked to end while they are asked about ends between two lots and
not within one; a model's file changed under the same name and words
is not seen.

## What this does not give

- The kernel does not judge whether the passages are the best ones, or
  are in the documents named: the journal names them so that it can be
  checked against the collection.
- Nothing here keeps what an actor asks from being what it was told to
  ask by what it read. A search reaches nothing outside the run, so a
  question carries nothing out; what it brings back is marked.
- Rules that pass over an asker for what it carries (`not_with` on a
  search) are not there: which collection one who read another may
  search is said by naming actors.
- A model writing into a collection.
- A bound on how many questions of one actor are open at once: none
  reaches the kernel but through the run, which is not there yet.
- The check before a run does not find a rule that several rules before
  it cover between them.

## Why not otherwise

- *Searching in the kernel.* Both kernels would have to rank alike to
  the last digit, and the kernel would grow by an index and a ranking.
  What the kernel must hold is who asked, what was shown and what that
  marks; it holds those.
- *Searching as a tool of the actor.* A tool is run by the actor: the
  actor would have to be given the collection, and could read all of it
  without a word in the journal.
- *A passage as a message from the collection.* A message needs a
  schema, a port and a rule for each pair; an answer to a question is a
  reply to the one who asked and to no other.
