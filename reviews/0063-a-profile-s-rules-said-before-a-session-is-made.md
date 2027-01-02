# 0063. A profile's rules, said before a session is made

What was reviewed: the rules a run of a profile would carry, said
before the run is made. `pscript rules --profile` and
`starter.policy_of` behind it, with the starter's making of a policy
moved into one place that both use (`starter._asked`, `_policy`); the
window's core (`gui/core/src/rules.rs` `is_profile`, `asked`,
`of_profile`); the shell's command; the page, where a session is made
(`gui/src/ui/NewRun.tsx`, `Rules.tsx` `RulesAsked`, `slots.ts`
`askedOf`); tests and documents. Nothing is decided by any of it, and
no kernel is changed.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. All the tests of the three parts were run. The starter as
it was and as it is were put side by side over some four thousand
ways of asking for a run, of every profile: every file written and
every refusal, and which refusal comes first, were the same. What is
said of a profile before a run was the same as what each run then
made carries, for every run that could be made among them. The page
was opened in a browser with replies the reviewer held. The shell was
read, not built. The fixes were seen by their author alone; the page
was then gone through in a browser with the stand-in, and the core's
walk run with the real `pscript`.

What held: making a run is as it was. Only the profile, how many
files, remembering and asking before writing out change a run's
policy, and those are what the page asks the rules for, the same as
it asks a run to be made with. A profile's name cannot be taken for
an option. The rules are asked for once at each opening and once at
each change while open, and a late reply to an earlier asking is
dropped.

## What was found, and what was done

Nothing that had to be mended before the change could stand.

1. **Another program chosen to make sessions with left the old
   program's rules shown**, if they had been left open. They are
   asked for anew when the program is another.
2. **The keyboard was left nowhere after "Read them again"**, since
   the button goes while they are read. It is left at the line that
   opens the rules. On a session's page too.
3. **The words spoke of a session that is not made yet as one that
   is.** The line that opens them, the words at the top, and the two
   beside them have a form for a session to come.
4. **Tests**: the rules said before are held to the rules carried for
   every profile there is and each way it can be asked to be made,
   not six chosen ones; the core's walk asks with the real program
   for a run that asks before it writes out, and remembers if it can.
5. **Small**: the stand-in's rules were put between its maker and the
   words about it.

Not done: nothing tries `RulesAsked` itself, but by a browser (there
is no library in the tree to render a page that changes); when the
rules come, or are being read, is not surely read out by a screen
reader; an asking that is out of date is not ended, and waits its
turn; the rules stand under "Which models?", with the two switches.

## What is left

Not tried: the window itself, on any system; a screen reader.
