"""Put one deliberate fault at a time into the Rust kernel and see that the tests notice.

A test suite that passes says little unless it is known to fail when the code
is wrong. Each entry below is a small wrong change to one file of the crate.
For each, the change is made, `cargo test` is run, and the file is put back.
Every fault must be caught.

    python tools/faults.py            # all of them; a few minutes
    python tools/faults.py 3 17       # only these

A fault whose text is no longer found in the file is reported too: the list
has to follow the code.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

KERNEL = Path(__file__).resolve().parent.parent / "kernel"

# (file in kernel/src, the right text, the wrong text)
FAULTS = [
    ("kernel", "filter(|&&ts| ts >= horizon)", "filter(|&&ts| ts > horizon)"),
    ("kernel", "is_some_and(|&ts| ts < longest)", "is_some_and(|&ts| ts <= longest)"),
    ("kernel", "map(|rule| rule.2).max()", "map(|rule| rule.2).min()"),
    ("canon", "pub const MAX_DEPTH: usize = 64;", "pub const MAX_DEPTH: usize = 65;"),
    ("canon", "pub const MAX_DEPTH: usize = 64;", "pub const MAX_DEPTH: usize = 63;"),
    ("canon", "table.values().all(|item| plain_at(item, 1))", "table.values().all(|item| plain_at(item, 0))"),
    ("canon", "pub const MAX_TEXT: usize = 1024;", "pub const MAX_TEXT: usize = 1025;"),
    ("canon", "text.chars().count() <= MAX_TEXT", "text.len() <= MAX_TEXT"),
    ("model", "    first && chars.all(", "    chars.all("),
    ("policy", "pub const MAX_OVER: i64 = 1_000_000;", "pub const MAX_OVER: i64 = 1_000_001;"),
    (
        "policy",
        "pub const MAX_WINDOW_MS: i64 = 366 * 24 * 3600 * 1000;",
        "pub const MAX_WINDOW_MS: i64 = 366 * 24 * 3600 * 1000 + 1;",
    ),
    ("policy", "(1..=MAX_WINDOW_MS).contains(window)", "(0..=MAX_WINDOW_MS).contains(window)"),
    ("policy", "(1..=MAX_OVER).contains(over)", "(0..=MAX_OVER).contains(over)"),
    ("policy", ".filter(|version| *version >= 0)", ""),
    ("policy", ".filter(|name| !name.is_empty())", ""),
    ("policy", "    value.filter(|v| !v.is_null())", "    value"),
    ("model", "None | Some(Value::Null) => None,", "None => None,"),
    (
        "kernel",
        "ActorState::Holding | ActorState::Switched => 2,",
        "ActorState::Holding => 2,\n            ActorState::Switched => 1,",
    ),
    (
        "kernel",
        "ActorState::Holding | ActorState::Switched => 2,",
        "ActorState::Holding => 1,\n            ActorState::Switched => 2,",
    ),
    ("kernel", "ActorState::Stopped => 3,", "ActorState::Stopped => 2,"),
    (
        "kernel",
        "        self.record(j::BOARD_READ, read)?;\n        self.run.taint[i].extend(labels);",
        "        self.run.taint[i].extend(labels.clone());\n        self.record(j::BOARD_READ, read)?;",
    ),
    (
        "kernel",
        "        self.serving()?;\n        Self::operator(&[operator])?;\n        let Some(held)",
        "        self.serving()?;\n        let Some(held)",
    ),
    (
        "kernel",
        "        self.serving()?;\n        Self::operator(&[operator])?;\n        if !self.run.held.contains_key",
        "        self.serving()?;\n        if !self.run.held.contains_key",
    ),
    ("kernel", "        Self::operator(&[operator, target, why])?;", ""),
    ("kernel", "        Self::operator(&[operator, target])?;", ""),
    (
        "kernel",
        "        Self::operator(&[operator])?;\n        if self.system != SystemState::JournalDown",
        "        if self.system != SystemState::JournalDown",
    ),
    (
        "kernel",
        "        Self::operator(&[operator])?;\n        if !self.watchdog.latched()",
        "        if !self.watchdog.latched()",
    ),
    (
        "kernel",
        "            held.message.body = body;",
        "            held.message.body = body;\n            held.message.labels.clear();",
    ),
    (
        "kernel",
        "        self.record(j::TOOL_CALL, called)?;\n        self.run.next_id += 1;",
        "        self.run.next_id += 1;\n        self.record(j::TOOL_CALL, called)?;",
    ),
    (
        "kernel",
        "            self.record(j::MESSAGE_HELD, Value::Object(event))?;\n            self.run.next_id += 1;",
        "            self.run.next_id += 1;\n            self.record(j::MESSAGE_HELD, Value::Object(event))?;",
    ),
    (
        "kernel",
        "                self.record(j::RESUMED, resumed)?;\n                self.states[i] = Some(ActorState::Running);",
        "                self.states[i] = Some(ActorState::Running);\n                self.record(j::RESUMED, resumed)?;",
    ),
    (
        "kernel",
        "SystemState::Ready | SystemState::FullStop) {",
        "SystemState::Ready | SystemState::FullStop | SystemState::JournalDown) {",
    ),
    (
        "kernel",
        '            )?;\n            self.run.held.remove(&hold);\n            return Err(Error::Script(format!(\n                "held message {hold} dropped',
        '            )?;\n            return Err(Error::Script(format!(\n                "held message {hold} dropped',
    ),
    ("kernel", "        self.late_stops.append(&mut self.run.owed);", ""),
    ("kernel", "        self.late_moves.append(&mut self.run.down_moves);", ""),
    ("kernel", "                self.run.refused.remove(&i);", ""),
    ("kernel", "                self.run.refused.insert(i);", ""),
    ("kernel", "        (self.clock)().max(0)", "        (self.clock)()"),
    (
        "kernel",
        "            if canon::is_text(value) {\n                value\n            } else {\n                NOT_TEXT\n            }",
        "            value",
    ),
    ("kernel", 'json!({"call": (call >= 0).then_some(call)})', 'json!({"call": call})'),
    ("kernel", "self.run.owed.extend_from_slice(&stops[position + 1..]);", ""),
    ("kernel", "            self.run.owed.push(stop.clone()); // applied when the journal is back", ""),
    ("kernel", "        self.run.calls.remove(&call);\n        Ok(())", "        Ok(())"),
    ("kernel", "Some(open) if open.actor == i =>", "Some(open) =>"),
    ("kernel", "                self.run.counters.retain(|(actor, _), _| *actor != i);", ""),
    (
        "kernel",
        "StopLevel::Switch if manifest.fallback.is_none() => ActorState::Paused,",
        "StopLevel::Switch if manifest.fallback.is_none() => ActorState::Switched,",
    ),
    ("policy", "if same && first.hold != later.hold", "if same"),
    ("script", "Id => whole(value).is_some_and(|id| id >= 0),", "Id => whole(value).is_some(),"),
    (
        "script",
        "        Value::Number(number) if !number.is_f64() => number.as_i64(),\n        _ => None,\n    }\n}\n\n/// Refuse a call",
        "        Value::Number(number) => number.as_i64().or(number.as_f64().map(|f| f as i64)),\n        _ => None,\n    }\n}\n\n/// Refuse a call",
    ),
    # --- the first refused call, late records, recovery
    (
        "kernel",
        "                )?;\n                self.run.refused.insert(i);",
        "                );\n                self.run.refused.insert(i);",
    ),
    (
        "kernel",
        "            if !self.run.refused.contains(&i) {",
        "            if !self.run.refused.contains(&i) && self.state(i) != ActorState::Killed {",
    ),
    (
        "kernel",
        "            if !self.run.refused.contains(&i) {",
        "            if !self.run.refused.contains(&i) && self.state(i) != ActorState::Holding {",
    ),
    (
        "kernel",
        "            if !self.run.refused.contains(&i) {",
        "            if !self.run.refused.contains(&i) && self.state(i) != ActorState::Switched {",
    ),
    (
        "kernel",
        "            if !self.run.refused.contains(&i) {",
        "            if !self.run.refused.contains(&i) || self.state(i) == ActorState::Killed {",
    ),
    (
        "kernel",
        "        self.run = Run::new(&self.actors);\n        if let Err",
        "        let refused = std::mem::take(&mut self.run.refused);\n        self.run = Run::new(&self.actors);\n        self.run.refused = refused;\n        if let Err",
    ),
    (
        "kernel",
        "            let was = self.state(i);\n            if was.resumable() {",
        "            let was = self.state(i);\n            self.run.refused.remove(&i);\n            if was.resumable() {",
    ),
    (
        "kernel",
        "            self.record(j::STOP_EFFECT, moved)?;\n            self.late_moves.remove(0);",
        "            self.late_moves.remove(0);\n            self.record(j::STOP_EFFECT, moved)?;",
    ),
    (
        "kernel",
        "            self.record(j::STOP_REFUSED, refused)?;\n            self.late_stops.remove(0);",
        "            self.late_stops.remove(0);\n            self.record(j::STOP_REFUSED, refused)?;",
    ),
    (
        "kernel",
        "            self.record(j::FULL_STOP, report)?;\n            self.watchdog.pending.remove(0);",
        "            self.watchdog.pending.remove(0);\n            self.record(j::FULL_STOP, report)?;",
    ),
    (
        "kernel",
        "while let Some(report) = self.watchdog.pending.first() {",
        "while let Some(report) = self.watchdog.pending.last() {",
    ),
    (
        "kernel",
        "            if applied {\n                continue;\n            }",
        "            if applied || true {\n                continue;\n            }",
    ),
    (
        "kernel",
        "                self.run.owed.extend_from_slice(&owed[position..]);",
        "                self.run.owed.extend_from_slice(&owed[position + 1..]);",
    ),
    ("kernel", "                    self.run.owed.extend_from_slice(&owed[position + 1..]);", ""),
    (
        "kernel",
        "        if self.watchdog.latched() || self.watchdog.generation != self.generation {\n            // A full stop came during the outage.",
        "        if self.watchdog.latched() {\n            // A full stop came during the outage.",
    ),
    (
        "kernel",
        "        if self.watchdog.latched() || self.watchdog.generation != self.generation {\n            // A full stop came during the outage.",
        "        if false {\n            // A full stop came during the outage.",
    ),
    (
        "watchdog",
        "        report.ts_ns = catch_unwind(AssertUnwindSafe(clock)).unwrap_or(-1);\n        self.pending.push(report);",
        "        self.pending.push(report);",
    ),
    ("policy", "    if policy.version < 0 {", "    if false {"),
    ("policy", "        if !sound {", "        if false {"),
    ("policy", "self.window_ms.saturating_mul(1_000_000)", "self.window_ms.wrapping_mul(1_000_000)"),
    (
        "script",
        "Some(zero) if number.is_f64() && zero == 0.0 && zero.is_sign_negative() => {",
        "Some(zero) if false && zero == 0.0 => {",
    ),
    ("script", "    if depth > MAX_FILE_DEPTH {", "    if depth > MAX_FILE_DEPTH + 1 {"),
    ("script", "pub const MAX_FILE_DEPTH: usize = 100;", "pub const MAX_FILE_DEPTH: usize = 99;"),
]


def main() -> int:
    only = set(sys.argv[1:])
    survived = stale = 0
    for number, (name, right, wrong) in enumerate(FAULTS):
        if only and str(number) not in only:
            continue
        path = KERNEL / "src" / f"{name}.rs"
        keep = path.read_text(encoding="utf-8")
        if keep.count(right) != 1:
            print(f"{number:2} stale: found {keep.count(right)} times in {name}.rs: {right[:60]!r}")
            stale += 1
            continue
        path.write_text(keep.replace(right, wrong), encoding="utf-8", newline="\n")
        try:
            done = subprocess.run(["cargo", "test"], cwd=KERNEL, capture_output=True, text=True, check=False)
        finally:
            path.write_text(keep, encoding="utf-8", newline="\n")
        output = done.stdout + done.stderr
        if "could not compile" in output:
            print(f"{number:2} does not compile, so proves nothing: {right[:60]!r}")
            stale += 1
        elif done.returncode == 0:
            print(f"{number:2} NOT CAUGHT in {name}.rs: {right[:60]!r}")
            survived += 1
    tried = len(only) or len(FAULTS)
    print(f"{tried} faults tried, {survived} not caught, {stale} stale")
    return 1 if survived or stale else 0


if __name__ == "__main__":
    sys.exit(main())
