"""Before a run: which actors can come to carry which marks, and what that closes to them.

The kernel marks an actor with what it was handed: a file from outside, a
message from one that was marked, what a board's area holds, a tool's
result, what a search found. Rules of the policy pass over one that
carries a mark they name (`not_with`), hold what it sends or writes out
for an operator, or leave it nothing; a tool is closed to one that holds
outside data. All of that happens as a run goes. This works out from the
policy and the manifests alone what can happen: for each actor the marks
it can come to carry, with one way each comes to it, and for each rule
that names marks, who can come to be passed over by it and what becomes
of what they send then.

It says what can be, not what will be. A mark is counted as one an actor
can carry if there is a way for it to reach the actor that the policy
does not close: by a file coming in, a search, a tool called, a board
read, a message through a rule that lets it through. It does not ask
whether the actor would ever do so, nor whether an operator lets a held
message through: so it can name a mark that never comes, and does not
leave out one that can.

Marks that come together stay together: a file's own marks and
`untrusted:@in`, what a search gives, and with them whatever the one
that hands them on carries from the first by its manifest. A message
carries all its sender carries, so a mark gets through a rule only if
none of those that came with it is named by the rule. What is said of a
rule is said of an actor that carries such marks as came together and
no others the rule names: one that carries more may be passed over
where this says it is let through, and never the other way.

An operator who lets a held message through may take marks off it, where
its rule says which (`vouch`): the one that takes the message then
carries the rest. So through such a rule a mark is counted as coming
with those of its company that cannot be taken off, and no more.

An actor cannot say of its own message that it carries a mark (only a
script of calls can, and no run is one), so no such marks are counted.

Nothing here is asked by the kernel, and nothing here changes what a run
does: it is for whoever writes a policy to read.
"""

from __future__ import annotations

import re
from collections.abc import Iterable
from dataclasses import dataclass, field

from .model import UNTRUSTED_PREFIX, ActorManifest, type_matches
from .policy import FileOutRule, Policy, label_matches

# Where files come from, as the kernel names it.
INTAKE = "@in"
# Marks that came together, and the way they came.
Way = tuple[str, ...]
Together = frozenset[str]


@dataclass
class Carried:
    """What the actors of a policy can come to carry, and what the rules then do."""

    # For each actor, each mark it can come to carry and one way the mark comes to it, step by step.
    marks: dict[str, dict[str, Way]] = field(default_factory=dict)
    # What is closed, held or left open to one that carries marks that came together: each as a line to read.
    closes: list[str] = field(default_factory=list)


def _named(name: str) -> str:
    """A name out of a policy as it is said in a line: as it is, unless it could be taken for more than a name."""
    return name if re.fullmatch(r"[A-Za-z0-9_./:@*-]+", name) else repr(name)


def _passes(not_with: Iterable[str], labels: Iterable[str]) -> bool:
    """Whether a rule lets through one that carries these marks."""
    patterns = list(not_with)
    return not any(label_matches(pattern, label) for pattern in patterns for label in labels)


def _said(labels: Iterable[str]) -> str:
    return ", ".join(repr(label) for label in sorted(labels))


def carried(policy: Policy, manifests: Iterable[ActorManifest]) -> Carried:
    """Work out what each actor can come to carry, and what the policy's rules make of it."""
    manifests = list(manifests)
    actors = sorted({manifest.id for manifest in manifests})
    # What an actor carries from the first and always, whatever anyone does.
    always = {m.id: frozenset({UNTRUSTED_PREFIX + m.id} if m.reads_untrusted else ()) for m in manifests}
    # For each actor and mark: the sets of marks it came together with, the smallest of them only, each
    # with the way it came. A mark gets through whatever a smaller set gets through.
    came: dict[str, dict[str, list[tuple[Together, Way]]]] = {actor: {} for actor in actors}

    # The way a mark first came to an actor: the one that is told. The ways that wait for no operator
    # are followed first, so it is one that waits for an operator only if every way does.
    first: dict[str, dict[str, Way]] = {actor: {} for actor in actors}

    def give(actor: str, label: str, together: Together, way: Way) -> bool:
        if actor not in came:
            return False
        first[actor].setdefault(label, way)
        known = came[actor].setdefault(label, [])
        if any(before <= together for before, _ in known):
            return False
        known[:] = [(before, how) for before, how in known if not together <= before]
        known.append((together, way))
        return True

    for actor in actors:
        for label in always[actor]:
            give(actor, label, always[actor], (f"{actor} reads what is from outside, by its manifest",))
    for i, rule in enumerate(policy.files_in):
        together = frozenset({UNTRUSTED_PREFIX + INTAKE, *rule.labels})
        for label in sorted(together):
            give(rule.to, label, together, (f"a file comes in to {rule.to} (allow.file_in[{i}])",))
    for actor in actors:
        seen: set[str] = set()
        for i, rule in enumerate(policy.searches):
            # The first rule for an actor and a collection is the one that answers.
            if actor in rule.actors and rule.collection not in seen:
                seen.add(rule.collection)
                found = {UNTRUSTED_PREFIX + "search:" + rule.collection} if rule.returns_untrusted else set()
                together = frozenset(found | rule.labels)
                way = (f"{actor} searches {_named(rule.collection)} (allow.search[{i}])",)
                for label in sorted(together):
                    give(actor, label, together, way)
        asked: set[tuple[str, str | None]] = set()
        for i, rule in enumerate(policy.queries):
            # The first rule for an actor, a source and a query that passes no one over answers.
            # A rule that passes some over for what they carry leaves them to the rules after it.
            if actor in rule.actors and (rule.source, rule.query) not in asked:
                if not rule.not_with:
                    asked.add((rule.source, rule.query))
                found = {UNTRUSTED_PREFIX + "query:" + rule.source} if rule.returns_untrusted else set()
                together = frozenset(found | rule.labels)
                way = (f"{actor} asks the source {_named(rule.source)} (allow.query[{i}])",)
                for label in sorted(together):
                    give(actor, label, together, way)
        # A tool is closed to one that holds outside data: one that does from the first calls none
        # (and a policy that gives such a one a tool is found before this is asked).
        if not always[actor]:
            called: set[str] = set()
            for i, rule in enumerate(policy.tools):
                if actor in rule.actors and rule.tool not in called:
                    called.add(rule.tool)
                    if rule.returns_untrusted:
                        label = f"{UNTRUSTED_PREFIX}tool:{rule.tool}"
                        way = (f"{actor} calls the tool {_named(rule.tool)} (allow.tool[{i}])",)
                        give(actor, label, frozenset({label}), way)

    def held_by(actor: str) -> list[tuple[str, Together, Way]]:
        """What an actor can carry, each mark with what goes out with it: what it came with, and what is always there."""
        return [
            (label, together | always[actor], way)
            for label, ways in sorted(came[actor].items())
            for together, way in list(ways)
        ]

    # What is handed on: by a message through a rule that names none of what came together, and by a
    # board. The ways that wait for no operator are followed to their end first, so that the way given
    # for a mark is one that needs an operator only if every way does.
    def hand_on(held: bool) -> bool:
        changed = False
        for i, rule in enumerate(policy.messages):
            if rule.hold != held:
                continue
            waits = ", if an operator lets it through" if held else ""
            for sender in sorted(rule.senders & set(actors)):
                for label, together, way in held_by(sender):
                    if not _passes(rule.not_with, together):
                        continue
                    # What an operator may take off the message need not come with the mark.
                    off = {one for one in together if not _passes(rule.vouch, [one])} - {label}
                    less = waits + (f" and takes off {_said(off)}" if off else "")
                    for receiver in sorted(rule.receivers):
                        step = f"{sender} writes to {receiver} ({_named(rule.schema)}, allow.message[{i}]{less})"
                        changed |= give(receiver, label, together - off, (*way, step))
        for i, rule in enumerate(policy.boards):
            for writer in sorted(rule.writers & set(actors)) if not held else ():
                for label, together, way in held_by(writer):
                    for reader in sorted(rule.readers):
                        area = _named(rule.area)
                        step = f"{writer} writes on the board's {area}, which {reader} reads (allow.board[{i}])"
                        changed |= give(reader, label, together, (*way, step))
        return changed

    while True:
        while hand_on(held=False):
            pass
        if not hand_on(held=True):
            break

    result = Carried(marks={actor: {label: first[actor][label] for label in sorted(came[actor])} for actor in actors})
    # The sets an actor can carry at the least: what came together, with what it always carries.
    sets = {actor: sorted({together for _, together, _ in held_by(actor)}, key=sorted) for actor in actors}
    result.closes = _closes(policy, actors, sets)
    return result


def _closes(policy: Policy, actors: list[str], sets: dict[str, list[Together]]) -> list[str]:
    """What becomes of what an actor sends, writes out or asks once it carries marks that came together."""
    lines: list[str] = []
    # Messages: for each sender, receiver and schema, the rules in their order, as the kernel goes by them.
    triples = sorted(
        {(s, r, rule.schema) for rule in policy.messages if rule.not_with for s in rule.senders for r in rule.receivers}
    )
    for sender, receiver, schema in triples:
        rules = [
            (i, rule)
            for i, rule in enumerate(policy.messages)
            if sender in rule.senders and receiver in rule.receivers and rule.schema == schema
        ]
        for together in sets.get(sender, []):
            through = next(((i, rule) for i, rule in rules if _passes(rule.not_with, together)), None)
            # The rules come to before the one that decides: each of them passes this sender over.
            over = [i for i, _ in rules if through is None or i < through[0]]
            if not over:
                continue
            passed = ", ".join(f"allow.message[{i}]" for i in over)
            what = f"{sender} to {receiver} ({_named(schema)}), once {sender} carries {_said(together)}: "
            what += f"passed over by {passed}"
            if through is None:
                lines.append(f"{what}; no rule is left, and the message is refused")
            elif through[1].hold:
                off = sorted(one for one in together if not _passes(through[1].vouch, [one]))
                may = f", who may take off {_said(off)}" if off else ""
                lines.append(f"{what}; held for an operator by allow.message[{through[0]}]{may}")
            else:
                lines.append(f"{what}; let through by allow.message[{through[0]}]")
    # Files written out: which rule decides goes by the thing's kind and size too, so each rule that
    # passes an actor over is said with the other rules of such kinds that are open to it.
    for i, rule in enumerate(policy.files_out):
        for actor in sorted(rule.actors & set(actors)):
            for together in sets[actor]:
                if _passes(rule.not_with, together):
                    continue
                others = [
                    (k, other)
                    for k, other in enumerate(policy.files_out)
                    if k != i
                    and actor in other.actors
                    and _passes(other.not_with, together)
                    and any(type_matches(a, b) or type_matches(b, a) for a in rule.types for b in other.types)
                ]
                what = f"{actor} writing out {', '.join(_named(kind) for kind in sorted(rule.types))}, "
                what += f"once it carries {_said(together)}: passed over by allow.file_out[{i}]"
                if not others:
                    lines.append(f"{what}; no other rule of such kinds is open to it, and the file is refused")
                else:

                    def held(other: FileOutRule, marks: Together = together) -> str:
                        off = sorted(one for one in marks if not _passes(other.vouch, [one]))
                        may = f", who may take off {_said(off)}" if off else ""
                        return f" (held for an operator{may})" if other.hold else ""

                    ways = ", ".join(f"allow.file_out[{k}]{held(other)}" for k, other in others)
                    lines.append(f"{what}; the other rules of such kinds open to it, by kind and size: {ways}")
    # What is closed to one that holds outside data: tools, asking for a stop, a signal that stops an actor.
    stops = {rule.signal for rule in policy.stops if rule.signal}
    for actor in actors:
        outside = sorted(
            {label for together in sets[actor] for label in together if label.startswith(UNTRUSTED_PREFIX)}
        )
        if not outside:
            continue
        tools = sorted({rule.tool for rule in policy.tools if actor in rule.actors})
        asks = any(actor in rule.requesters for rule in policy.stop_requests)
        signals = sorted({rule.signal for rule in policy.signals if actor in rule.senders and rule.signal in stops})
        closed = [f"calling a tool ({', '.join(_named(tool) for tool in tools)})"] if tools else []
        closed += ["asking for a stop"] if asks else []
        closed += [f"a signal that stops an actor ({', '.join(_named(one) for one in signals)})"] if signals else []
        if closed:
            lines.append(
                f"{actor}, once it carries what is from outside ({_said(outside)}): refused {'; '.join(closed)}"
            )
    return lines


def told(result: Carried) -> list[str]:
    """What was worked out, as lines to read."""
    lines = []
    for actor, labels in result.marks.items():
        if not labels:
            lines.append(f"{actor}: can come to carry no mark")
            continue
        lines.append(f"{actor}: can come to carry {len(labels)} mark(s)")
        for label, way in labels.items():
            lines.append(f"    {label!r}: {'; then '.join(way)}")
    lines.append("")
    if result.closes:
        lines.append(
            "what marks close, hold or leave open, to one that carries those that came together and no others:"
        )
        lines += [f"    {line}" for line in result.closes]
    else:
        lines.append("no mark an actor can come to carry is named by a rule, and nothing is closed by one")
    return lines
