# 0052. A model's file fetched from the network, under a policy of its own

What was reviewed: the change of `docs/adr/0021`: `pscript fetch`
(`src/palimpsests_script/fetch.py`, its command, its tests) and what
the documents say of it. It speaks to the network, and was reviewed as
what is critical is.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The reviewer ran the tests, held about sixty-five odd
addresses against the checks and against what the library would have
asked for, spoke to a host on the same machine with a certificate made
for it, went through a proxy, and fetched one small file from a public
host, pinned and not. The fixes were seen by their author alone, with
a test for each.

What held: no way was found to fetch from a host the policy does not
name, over anything but `https` to port 443, or with no policy. The
library is left no means of following a host's sending-on by itself;
every such answer comes back to the program with where it points. For
every address that passed the checks, the host the library spoke to
was the host that was checked, with a proxy and without. No cookie is
sent back and no sign-in is answered. A link put at the file's name,
before or while the file comes, is not written through. The size the
policy takes is held to the byte. The address a host sends on to is in
no file and no message.

## What was found, and what was done

No finding was a way round the policy. Fourteen were to be mended.

1. **A host could be named by numbers** (`127.0.0.1`, `0x7f.1`) in
   the policy, though the documents said none could. A name whose last
   part is a number is not a host's name, in a policy or an address.
2. **An address that was not in plain letters ended the program with
   a trace**, after passing the check: a letter with a sign, a tab in
   the host's name, a sign that folds to a letter. None reached
   another host. An address is now `https://` and plain letters and
   signs, or is refused before anything else.
3. **Such an address could not be written in the log**, and the
   refusal was lost. What is logged is in plain letters.
4. **The log was first opened after the fetch**: one that could not
   be written lost the line, and hid a refusal behind its own
   failure. It is opened before any host is asked.
5. **"The file could not be written" was said of what was not
   writing**: a follower of the lines that had gone away. Only writing
   is called so; a follower that is gone ends the fetch quietly, with
   nothing left half-written.
6. **The file had its name before the file that says where it came
   from was written**: if that failed, the file stayed, unlogged as
   fetched. Both are whole before either is named, and neither is left
   without the other.
7. **`--show` with an address fetched.** It is refused.
8. **A slip in the policy's name was taken for no policy.** A policy
   that is named is to be there.
9. **Nothing bounded the whole fetch**: a host that sent a byte a
   minute held the program for ever. What comes slower than 8 KiB a
   second over two minutes is given up; what comes is taken as it
   comes, so that this is seen between pieces.
10. The file was given its permissions by its name after it was made.
    It is made as any file of the user's is, and not changed after.
11. **What followed a `?` in the address asked was written down**,
    where a pass can be. It is not.
12. A sign that some readers take for the end of a line could be put
    in the log through a refused address. See 2.
13. The documents said more than was so: no addresses in numbers (now
    so), every refusal logged (those the policy or what came made),
    nothing left of what is refused (now so, but for a fetch that is
    killed), nothing sent but the request (to the host; a proxy named
    with a password is given it), every step held against both lists
    (the first against `hosts` alone).
14. Tests there were none of: the real asking (now against a host on
    the same machine: five kinds of sending-on, each asked once and
    not followed; no cookie sent back; an unknown certificate
    refused); a link at the name; a place where a file cannot have two
    names; a log that cannot be written; whatever ends a fetch on the
    way; odd places to be sent on to; hosts in numbers.

And of the notes: a version written `1.0` is refused; a policy saved
with a mark before its first letter is read; two more names Windows
keeps are refused; what comes must begin as a model's file does, so
that a page asking for a sign-in is not kept as one; the message of a
SHA-256 that does not agree says that which is right is to be found
out; the network is reached for only after everything that can be
refused without it.

After the fixes: 834 tests of the package pass, 45 of them of this.
The file was fetched again from the public host, pinned, with what
followed a `?` left out of what was written; a page was refused as no
model's file; a follower that went away left nothing behind.

## What was not done

- **The site most models are on was not reached** from where this was
  written and reviewed. Which hosts it sends a fetch through was not
  seen; the refusal names the host that is missing from the policy.
- No file larger than a megabyte, no line that drops, and the slow
  host only with a clock the test moves.
- Windows and macOS: how a file is given its name there, the names
  Windows keeps, and the proxy the system names were reasoned, not
  tried.
- Where a file cannot have two names, the file is looked for and then
  moved: one put there between the two would be written over.
- A fetch that is killed leaves its half-written file. One that is
  interrupted writes nothing in the log.
- Two fetches at once into one directory can give two lines of the log
  the same number. The log is read whole at each line added, and is
  opened through a link if one is there: the directory is one that no
  actor is given.
- With `--json`, a mistake in how the program was asked is said in
  plain words and not as a line.
