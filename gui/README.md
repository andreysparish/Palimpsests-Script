# The window

`gui/` is Palimpsests Scriptor's window: a program beside the kernel, for
making a run in a few steps and watching it go.

It does what a person at a terminal could do, and nothing more:

- runs `pscript profiles` and `pscript init` to make a run from a profile;
- runs `pscript-run` and shows what it prints, a line at a time, as
  sentences (the record itself is one click away);
- puts files into the run's `things/in`, lists `things/out`, shows a text
  written out;
- asks a run to end, stops it in full, or lets go on what is paused
  in it, by the three files a run looks for (`end`, `stop`,
  `resume`; the last holds the name `window`, which the run records);
- runs `pscript-run --verify` on the journal a run left;
- where a fetch policy on the computer allows it, runs `pscript fetch`
  to bring a model's file from the network, and follows it.

It does not read or write the journal, does not speak to an actor,
does not lift a full stop, and reaches the network for nothing itself. It opens the runs it made, and no others.

## Parts

| | |
|---|---|
| `core/` | A Rust crate with no window in it: everything above, with tests. `cargo run --example walk` does it all once against the real programs. |
| `src-tauri/` | The window's shell (Tauri 2): opens the window, and does for the page what it asks, with the core. The page names no file to be read, written or run: see below. |
| `src/` | The page (React, TypeScript): a new run in three questions; a run going on; this system. English and Ukrainian; light and dark, as the system is set. |

## Working on it

```
cd gui
npm install       # no lock file is kept: see below
npm test          # the run's state, the catalogs, the colours
npm run dev       # the page in a browser, with a stand-in for the shell
(cd core && cargo test)
```

In a browser the page has no shell: it says so, and plays a recorded run
back, so that every screen can be looked at.

The window itself needs the system's browser engine (on Linux,
`libwebkit2gtk-4.1-dev`) and Tauri's command line:

```
python scripts/icons.py                # the icons are made, not kept
cargo install tauri-cli --version "^2"
cargo tauri dev
```

The window looks for `pscript` and `pscript-run` among the programs it
was installed with, then beside its own program, then along `PATH`; or
choose them under "This system".

Neither lock file of the window (`package-lock.json`, and
`src-tauri/Cargo.lock`) is in the repository: both are larger, or of a
kind, that cannot be put there by the way the repository is written to.
What the page and the shell name is named to the version; what those
depend on in turn is taken as it is on the day of the build.

`cargo tauri build` makes the program a person is given, with the page
inside it. A plain `cargo build` of `src-tauri` makes a developer's
program, which looks for the page at `localhost:1430`; that is what CI
compiles and lints, on Linux and Windows.

## An installer

An installer carries the window and, inside it, the programs it runs: a
bundle (`tools/bundle.py`), which is a directory with a Python of its
own (`python/`: this package and what it can use) and the kernel's
programs (`bin/`). Nothing in a bundle names a place, so it can be laid
down wherever an installer lays it; `pscript` in it finds its Python by
where it is itself. From the root of the repository:

```
(cd kernel && cargo build --release --bins)
python -m pip wheel --no-deps -w dist .
python tools/bundle.py --python /path/to/a/standalone/python \
    --wheel dist/*.whl --programs kernel/target/release \
    --with pdf,image,sound,native,vision,speech --out bundle
python tools/try_bundle.py bundle      # moved, with nothing of this machine's
(cd gui && npx tauri build --config src-tauri/tauri.bundle.conf.json)
```

The Python is one that can be put anywhere (a "standalone" build, such
as `uv python install --install-dir` fetches). CI makes a `.deb` and a
Windows installer this way (`installers` in `.github/workflows/gui.yml`:
at each change to `main`, and at each change proposed that touches the
window, the kernel, the package or these tools) and keeps them with the
run for fourteen days; on Linux it installs the `.deb` and tries what
was laid down. The Windows installer is made and is not installed there.

What a bundle carries is said in it (`CARRIED.txt`: what of the package
was asked for, and every package in its Python by name and version, as
they were on the day it was made). `try_bundle.py` holds that the moved
Python looks nowhere outside the bundle and that each part asked for
loads.

The model's library (llama.cpp) is built in CI for any 64-bit processor
of its kind, not for the one it is built on (`GGML_NATIVE=OFF`), which
makes it slower than one built on the person's own machine. The `.deb`
is built on Ubuntu 24.04 and needs a system as new (glibc 2.39).

They are not signed: Windows will say so when one is begun. The window
in them has been opened by no one yet.

## What the page can ask for

The page is a web page inside the window, and is treated as one that
could go wrong. What it can ask of the shell is held to this:

- It names no program. Where the two programs are is found by the
  shell, or chosen by the person in the system's own dialog, opened by
  the shell.
- It names no file to put into a run. Files come from a dialog the shell
  opens, or from what the system says was dropped on the window. Words
  written on the page are put into a run as a text file that the shell
  names. No dialog stands between the page and the run for these, so
  they are bounded: 64 KiB each, thirty in a minute.
- It names no model's file that the person did not add. Models are
  added to the shell's catalog (`models.json`) from a dialog the shell
  opens, and what kind each is, is read from the file by the shell
  (`docs/adr/0018`). The page can ask for one to be taken out of the
  catalog, which touches no file.
- Each model's file is then read whole once, away from the page, by the
  program that packs runs (`pscript model-digest`): the shell keeps the
  SHA-256 it finds for as long as the file stays as long and as old as
  it was, the page shows it, and a run made of the model is handed it,
  so that making a run does not read the file again. The page is told
  nothing of this but the catalog, again, when a file is done. Each
  state of the catalog the shell tells has a number, higher than the
  one before, and the page keeps the latest by it: answers and news
  can come out of turn. The catalog is kept in its file whole, written
  beside it and put in its place.
- For a model from the network the page gives an address and a
  SHA-256, and nothing else. The shell hands them to `pscript fetch`
  only as an `https` address in plain letters and 64 digits, with the
  fetch policy it finds beside its own files (`fetch.toml` in the
  directory the system gives the window for its settings; on Linux
  `~/.config/dev.palimpsests.scriptor/`) and its own directory of
  models to fetch into. The shell reads that policy through the
  program and never writes it: whoever keeps the computer does. With
  no such file the page shows no way to fetch.
- Asked to close by its close button while runs go on or a model is
  being fetched, the window does not close without a word: the page
  says what closing costs (the runs are asked to end and waited for;
  the fetch is stopped, and a file that has not come whole is not
  kept) and the person chooses. Asked again within a minute with the
  question not answered, the window closes: a page that does not
  answer cannot hold it open. Told to keep the window open, it asks
  anew the next time.
- Before anything is fetched the shell asks the person, in a box of
  its own and in its own words, whether that file from that host is to
  be fetched, with the SHA-256 it is to have. The page cannot answer
  that box. So a model's file comes into the catalog only as one the
  person added or one the person said to fetch; and the SHA-256 the
  page gave, which the page could have made to fit a file of its own
  choosing on a host the policy allows, is one the person saw.
- What was fetched is added to the catalog as any file is, by what the
  shell finds it to be. One fetch at a time. Stopped, it leaves
  nothing half-written.
- A run is made where the shell suggested or the person chose in a
  dialog, from models of the catalog. Whether it remembers what was
  said before is the person's to say, with a switch that is off until
  turned on; the page can ask for it only for a run of several files,
  of from 1 to 64 exchanges, and `pscript init` refuses it for a
  profile with no actor that can be made to remember. Whether every
  file waits for the person before it is written out is the person's
  to say in the same way; the page can ask for it only for a run of
  several files, since a run of one ends before anyone could answer.
- What a run holds for a person (a message a rule of its policy
  holds, or a file that waits before it is written out) is listed in
  the run's page and answered there: let through, or not. The shell
  reads none of those files and writes no answer itself: it asks the
  program that makes runs (`pscript held --json`, and `--approve` or
  `--reject`), for a run it made, in the directory that run's
  description names for it, held to be under the run as every other
  place is; and it answers only a run that goes on, or one whose
  `running` file is there. The page names what it answers by the name
  it was listed under, a number and a digest, and anything else is
  refused before a program is run. Every answer is under the name
  `window`, which the journal records: the window does not know who
  sits at it. What a held message says is passed to the page as text,
  cut to sixteen thousand letters, with nothing in it that moves a
  cursor, and with every letter that is not seen and changes how the
  text beside it reads (one that turns the direction of writing, a
  space of no width) written out as what it is; and is shown as text.
  A file of text that waits to be written out is shown too: the
  program reads its bytes where the kernel's record says and gives
  them only if they are those the record names by its digest, which
  is the digest its file is named by; and the shell passes them on
  only if that place is the run's own store. So what is shown is what
  would be written, where the actors are confined and cannot write
  where the records are. A file with anything in it that is not a
  letter, a tab or the end of a line is not shown as whole. Only what is shown whole is
  let through from the window: the shell lists what is held anew
  before it writes that answer, and refuses it for a file that is no
  text or is long, and for a message that was cut. Not letting a thing through is not held
  to that. One listing at a time: asked again before it has answered,
  the shell says so and runs no second program. Putting another body
  in a message's place and vouching for marks are done with `pscript
  held`, not here.
- What a run's policy lets is shown in the run's page, in words: who
  may say what to whom, what comes in and goes out as files, what
  waits for a person, what is kept, and what stops whom. It is the
  policy the run carries as it was packed, which is the one the kernel
  holds it to, and not `policy.toml` beside it; the program that makes
  runs reads it as the kernel does (`pscript rules run.json`) and the
  shell passes on what it said, each name cut and cleaned as what a
  run holds is. It is asked for when the person opens it, for a run
  the window made, one asking at a time. Every part of a rule is
  said but what the fields of a message are; where a policy has more
  rules of a kind than two hundred, or a rule more names than
  sixty-four, the rest are left out and the page says at the top that
  not all is shown. Nothing is decided by it, in the shell or the
  page, and nothing in the window changes a policy. The same is
  shown where a session is made, before it is made: the rules a run
  of the chosen profile would carry, for as many files as the window
  makes runs for, remembering or not and asking before it writes out
  or not as is asked there (`pscript rules --profile`). The page
  names a profile by its name alone, which the shell holds to small
  letters, figures and hyphens; nothing is made and no place on the
  disk is named.
- The window finds the two programs where the person said they are;
  else among the programs it was installed with (`runtime/bin` among
  its own files, a bundle made by `tools/bundle.py`); else beside
  itself; else along `PATH`. What a person named is not passed over
  for what came with the window.
- It names a run by its directory, and the shell opens it only if the
  shell itself made that run (it keeps its own list, `runs.json`, in the
  application's configuration directory), its `run.json` reads as a
  run's description, and every place that names (the journal, its key,
  the watchdog's directory, the things, where files go in and come
  out, and where what is held is shown) is under the directory with every link followed; a link that
  leads nowhere is refused. This is asked anew for everything done with
  a run.
- The dialogs say what is being chosen in the shell's words, not the
  page's.
- What was dropped on the window is kept for fifteen seconds and given
  once.
- A file a run wrote out is named by its name alone; a name that could
  be a path, or a device's name on Windows, is refused.
- It cannot submit a form, or fetch anything from an address that is not
  its own (the content policy in `src-tauri/tauri.conf.json`).

What is not held:

- The page can ask for any of the above as often as it likes: open a
  dialog, begin or end a run the window made, check a journal, ask
  what the fetch policy allows (which runs a program each time, one
  at a time), close the window.
- The page can answer what a run holds as it can end a run: without
  the person. The page asks once more before a thing is let through,
  but no box of the shell's own does, as one does before a file is
  fetched.
- A held thing is answered by its number and the first eight digits
  of its digest, as its file is named: between its being listed and
  its being answered, another thing of that name could stand there
  only if a run began again and held one whose digest begins alike.
- A fetch the person agreed to sends its address to the host as the
  page wrote it. The box shows the host and the file's name, not what
  else the address holds.
- The window as a whole is not kept from being taken to another
  address.
- Between a place being looked at and being opened, another program on
  the same computer could change it; and a `run.json` or the shell's
  `runs.json` rewritten by another program of the same person is
  believed.
- A `running` file left by a run that could not remove it is not told
  from one of a run going on.

## What it was held to

- Every pair of text and ground in `src/styles.css` is at least 4.5 to 1,
  and every edge of something that can be pressed at least 3 to 1, on
  both the light and the dark side (`src/styles.test.ts`).
- Everything that can be pressed is at least 24 pixels high (what
  WCAG 2.2 asks), and buttons 40.
- Nothing that is read is made fainter than its colour says; only a
  button that cannot be pressed is.
- Everything is reached and worked by the keyboard; a question over the
  page takes the keyboard and gives it back; Ctrl+N (Cmd+N) is a new run.
- A state is never told by colour alone: each has its word and its mark.
- The page asks the network for nothing: no fonts, no pictures, no
  addresses (checked on the built page in CI).
- The automatic checks of WCAG 2.2 AA (axe-core) find no failure in
  nine states of the page, light and dark, at 1280 by 820, 640 by 520
  (the window's smallest) and 320 by 640. Those checks leave some pairs
  of colours undecided where one thing lies over another; the pairs are
  measured apart, as above. No reader of the screen was listened to.
