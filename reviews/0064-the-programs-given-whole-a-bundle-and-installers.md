# 0064. The programs given whole: a bundle, and installers

What was reviewed: the programs put together as a bundle that can be
laid anywhere (`tools/bundle.py`), `pscript` in it
(`kernel/src/bin/pscript-py.rs`), the trial of a bundle moved
(`tools/try_bundle.py`), where the window looks for its programs
(`gui/src-tauri/src/lib.rs` `bundled`, `place_of`), the settings of an
installer, the job that builds installers (`.github/workflows/gui.yml`
`installers`), and the documents. With them, three changes to tests of
the kernel alone: the silence the runs of two test files are stopped
for (five seconds, now twenty), and one test that now waits for a
directory's time to show a change.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. A bundle was made with three of the parts of the package and
tried. `pscript` in it was tried against a package of the same name
planted where it was begun, against `PYTHONPATH`, `PYTHONHOME`,
`PYTHONSTARTUP`, a user's own `usercustomize`, a `pyvenv.cfg` beside
the Python, a link to it (named and along `PATH`) and a false name of
its own; and with arguments holding spaces, quotes and bytes that are
no text. Bundles were broken on purpose and the trial run on them. The
tests of the kernel that were changed were run, one of them thirty
times. Nothing of Windows was run, no installer was built, and the
shell was read, not built. The fixes were seen by their author alone;
on Linux a bundle was then made and tried again, and all the tests of
every part run.

What held: on Linux `pscript` of a bundle ran no Python but the
bundle's and no module but the package's in every one of those trials,
and passed on its arguments and its code as they were. What a person
named under "This system" is not passed over for what came with the
window. The job's actions are held to digests, it is allowed to read
and no more, and nothing from outside reaches its commands. The
changes to the kernel's tests weaken nothing they hold: the tests of
silence set their own, and the wait in the third asks nothing of the
kernel while it waits.

What was wrong, and is changed:

- Three texts said where the window looks as it was before (the page
  under "This system", in both languages; the header of
  `gui/core/src/tools.rs`), `DEFERRED.md` still named an installer as
  not done, and the README said installers are made at each change
  when they are made at those that touch what goes into them.
- The model's library is built from its source in the job, and by
  default for the processor it is built on: on a person's older
  processor it could fail at the first real model, and no trial here
  would show it. Built now for any (`GGML_NATIVE=OFF`), and said.
- On Windows `pscript` of a bundle left its Python running if it was
  ended itself, which is how the window stops a fetch; ended at Ctrl+C
  before its Python had; and gave a code whose low byte is nothing as
  success. The Python is now in a job that ends with `pscript` (what
  the Python begins is not, so a run begun with `--start` goes on),
  Ctrl+C is left to the Python, and the code is given whole. Not run:
  there is no Windows here; CI compiles it.
- The kernel's programs for Windows needed the C runtime installed on
  the machine. They carry it now.
- The trial passed a bundle that still leaned on where it was made,
  and one whose every part beyond the package was broken. It now asks
  the moved Python where it is and where it looks, and holds all of it
  inside the bundle; and loads each part the bundle says it was made
  with. Its askings have an end, and a run that did not go shows what
  the kernel said.
- A bundle held things that name where it was made (scripts `pip`
  made for other packages, where the wheel was taken from, what was
  compiled as it was installed) and `pip` itself. They are taken out,
  the packages compiled again with no place in them, and what the
  bundle carries is written in it (`CARRIED.txt`), with the licence.
- With one of the two programs missing from what the window was
  installed with, the other was taken from somewhere else. Both or
  neither now.
- A change proposed to most of the package did not build installers.
  The whole package is among the paths now; the job has an end; the
  installed `pscript` is asked which it is where it was laid.

What was found and is not changed (`DEFERRED.md`): the versions of the
packages a bundle carries are those of the day; there is no notice of
the licences of all that is carried; the programs a run names are not
begun isolated as `pscript` is (in a confined run the trial found no
way in by it; in one not confined a package planted in the run's
directory was run by the actors); `pscript` begun from a terminal does
not know the bundle's own kernel; every installer has one version; the
Windows installer is made and never installed; no installer is signed;
the `.deb` needs a system as new as the one it is built on. The window
in an installer has been opened by no one.

One thing the third test steps around is real and stays: a wish file
changed again within one tick of the system's clock is not seen as
changed.
