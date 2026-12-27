# 0042. Another body put in a held message's place, with a file

What was reviewed: the third answer the directory for what is held
takes (`kernel/src/held.rs`: a file ending in `.replace` that holds an
operator's name and a body), the command that writes it
(`src/palimpsests_script/held.py`, `pscript held --replace` in
`src/palimpsests_script/cli.py`), the tests (`kernel/tests/held.rs`,
`tests/test_held.py`), the deliberate faults, and the documents. The
kernel's own `replace` is as it was.

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change, and ran what is claimed: whole runs with files said twice,
too large, in UTF-16, of numbers and depths at the ends of what is
taken; the command with the same; and 17 changes of single lines
against the tests. The fixes were seen by their author alone, who ran
the faults of the module again.

What held: no way was found for a file to have a body delivered, or a
name recorded, that is not in it; a file half written is not taken (it
is no JSON until it is whole, and is waited for as the other answers
are); a link and what is no file are refused; no more is read than may
be; of three answers exactly one is taken, and more than one is none;
an answer taken or refused is removed and the message can be answered
again; the message keeps the marks it had, the body is looked at as its
sender's would be and kept where bodies are; approving and rejecting
are as they were.

What was found, and what was done:

1. A key said twice was taken, the last of them: a file could be
   delivered with another body, or under another name, than a reader
   who keeps the first would see. *Nothing in the file is said twice,
   at any depth; the command refuses the same in the body it is given.
   Tests in both.*
2. A file larger than was read was said not to say who puts what, and a
   body written as Windows writes text could be half as long as a
   message. *Twice as much is read, and too much is said to be too
   much.*
3. The command wrote files the run never takes (a number no kernel
   holds, deeper than is read), which then stood in the way of every
   other answer. *It writes only what the kernel takes for plain data,
   as deep as the kernel goes, and says what to do with a file the run
   left.*
4. The command counted a body's size as its letters written out, and
   its file's spacing, and so refused bodies a message may have. *The
   body is counted as the kernel writes it; the file may be spaced as
   it likes, up to 4 MiB.*
5. An answer of this kind to a held thing was left, and stood in the
   way of approving or rejecting the thing. *It is removed, and that is
   said.*
6. A file found wanting was read again at every look. *Not until it is
   another.*
7. Words: what is removed when a run ends; a refusal for size is not on
   the record. *Said as it is.*
8. Unheld by a test: the limit on what is read, either way; a link by
   an answer's name; text that is none inside a body. *Tests.*

Left as it is, and listed: what the run says of several answers still
speaks of two; a refusal for size leaves no record in the journal; the
command's unfinished file has a name that can be known (the directory
is the operator's).
