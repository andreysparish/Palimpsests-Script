# 0045. Finding by meaning

What was reviewed: a search by meaning beside the search by words. A
program of the user's own (an embedder) is started as a converter is
and says where texts lie; what it says is kept beside the collections;
the passages nearest a question are put together with those that have
its words (`kernel/src/embed.rs`, `kernel/src/shelf.rs`, the broker's
`run_once` made a function of its own and the search's aid in
`kernel/src/broker.rs`, the run's description and its places in
`kernel/src/run.rs`, `kernel/src/wire.rs`); and the journal tools moved
out of `kernel/src/run.rs` into `kernel/src/run/kept.rs`. The kernel,
its record and the reference kernel are not changed. It starts a
program and reads what the program wrote, at the edge of what is
confined, and was reviewed as what is critical is.

Who reviewed: an AI reviewer, twice, on copies of the tree, who did
not write it. The first time all of it: the tests, some forty runs
with embedders made to misbehave (a link, a pipe, a directory or a
file too long where the numbers should be; children left behind; ten
thousand files; much printed), confined and not, as root and as
another user. The second time the fixes for what the first found. The
fixes for what the second found were seen by their author alone, with
tests for each.

What held: a confined embedder read only the texts it was given and
wrote only where it was let; what stood where its numbers should be
and was not a file of exactly their length was refused, with nothing
left running and no mark of a run left; a failure as a run begins
left nothing kept and the actors ended; a failure for a question left
no question open on the record; where the answers are kept was not an
actor's to be given, whole or in part; a search with no embedder is
what it was; the move of the journal tools is a move.

What was found, and what was done:

1. Which of two passages as good as each other came first went by the
   order the texts' files were read in: the same texts under other
   names were answered otherwise. *By the document's digest and the
   place in it, as in a search by words. A test.*
2. While a long file of kept numbers was read or written the kernel
   said nothing, and the watchdog made a full stop. *Read and written
   a part at a time, the kernel saying that it is alive between.*
3. What an embedder left in its place of work that could not be
   cleared stayed, and more with each question. *Cleared as a run
   begins; and after three questions one after another that it did
   not answer for, the embedder is not asked again in that run.*
4. The program was started once for each document, which the record
   and the guide said otherwise. *Passages are asked about in lots of
   256, whatever documents they are of.*
5. A run asked to end while the passages were asked about did not
   hear it. *Heard between two lots; it ends as a run asked to end
   does (6, the file removed). Not within a lot, and the actors are
   started before: written down as not done.*
6. The guide's example named a model's file beside `run.toml`, which
   the program is not started beside. *The guide says where it starts
   and names the file whole.*
7. A file was looked at and then opened by its name. *It is the file
   that was looked at that is read (where the system tells), exactly
   so long, with nothing after. An embedder that is not confined can
   still leave a child that changes it: said of a run that is not
   confined.*
8. Another model under the same name had its answers taken for this
   one's. *They are kept under a mark of the program and the words it
   is started with too; a model's file changed with nothing else
   changed is not seen, and the guide says so.*
9. Characters that some readers take for the end of a line stood in
   the file of texts as they are. *Written as escapes.*
10. Found the second time: a run that began cleared the place of work
    of another run that named the same directory. *The directory is
    one run's at a time, by a lock.* The request to end went out as a
    run not started. *As asked.* Clearing many empty directories said
    nothing meanwhile. *It says that the kernel is alive as it goes.*
    The mark of the program went by its name as written. *By where it
    is.*

Left, and written down as not done: an embedder that stays running
between questions; the record saying how a search was made; what a lot
not yet whole was answered kept when it fails; an embedder's `reads`
that an actor may write (said in the guide); the confined test says
nothing on a system that cannot confine; Windows and macOS were not
run here.

By the faults: of the 101 written for this, 9 were not caught; six
changed nothing that can be seen (a check made twice, a file removed
that is gone) and were taken out, and for the others there are tests.
Of 11 more written for the last fixes, 2 were not caught, and there
are now tests for both. No embedder with a model that learned its numbers was run.
