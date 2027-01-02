"""Put one deliberate fault at a time into the Rust kernel and see that the tests notice.

A test suite that passes says little unless it is known to fail when the code
is wrong. Each entry below is a small wrong change to one file of the crate.
For each, the change is made, `cargo test` is run, and the file is put back.
Every fault must be caught.

    python tools/faults.py                  # all of them; most of an hour
    python tools/faults.py 3 17             # only these
    python tools/faults.py --in pala,head   # only those in these files
    python tools/faults.py --part 2/4       # every fourth, beginning with the second

For each fault the tests nearest to the file are run first, since they are
the ones most likely to notice. Only if they pass is the whole suite run:
a fault counts as not caught only when everything passes.

A fault whose text is no longer found in the file is reported too: the list
has to follow the code.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from faults_again import AGAIN
from faults_embed import EMBED
from faults_files import FILES
from faults_held import HELD
from faults_labels import LABELS
from faults_library import LIBRARY
from faults_limits import LIMITS
from faults_made import MADE
from faults_out import OUT
from faults_query import QUERY
from faults_search import SEARCH
from faults_shelf import SHELF
from faults_things import THINGS
from faults_vouch import VOUCH
from faults_weights import WEIGHTS

KERNEL = Path(__file__).resolve().parent.parent / "kernel"

ROOT = KERNEL.parent
CONFINE = ROOT / "confine"

# (file in kernel/src, or in confine/src if it begins "confine:"; the right text; the wrong text)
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
        "        self.serving()?;\n        Self::operator(&[operator])?;\n        if self.run.leaving.contains_key",
        "        self.serving()?;\n        if self.run.leaving.contains_key",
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
        "StopLevel::Switch if !there => ActorState::Paused,",
        "StopLevel::Switch if !there => ActorState::Switched,",
    ),
    ("policy", "if same && first.hold != later.hold", "if same"),
    ("script", "Id => whole(value).is_some_and(|id| id >= 0),", "Id => whole(value).is_some(),"),
    (
        "script",
        "        Value::Number(number) if !number.is_f64() => number.as_i64(),\n        _ => None,\n    }\n}\n\n/// Refuse a call",
        "        Value::Number(number) => number.as_i64().or(number.as_f64().map(|f| f as i64)),\n        _ => None,\n    }\n}\n\n/// Refuse a call",
    ),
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
        "recorded when it happened is recorded now.\n        while let Some(report) = self.watchdog.pending.first() {",
        "recorded when it happened is recorded now.\n        while let Some(report) = self.watchdog.pending.last() {",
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
    ("policy", "if through_the_board {", "if !through_the_board {"),
    ("policy", 'let writing = budgeted("board_patches");', 'let writing = budgeted("steps");'),
    ("policy", 'let reading = budgeted("board_reads");', 'let reading = budgeted("steps");'),
    ("policy", 'let sending = budgeted("messages");', 'let sending = budgeted("steps");'),
    ("policy", "let on = |id: &&String| all || targets.contains(id.as_str());", "let on = |id: &&String| all;"),
    (
        "policy",
        "stoppable.iter().filter(on).cloned().collect()",
        "manifests.iter().map(|m| &m.id).filter(on).cloned().collect()",
    ),
    (
        "policy",
        "rule.writers.iter().filter(|id| !writing.contains(*id))",
        "rule.writers.iter().filter(|id| !sending.contains(*id))",
    ),
    ("policy", "rule.writers.iter().filter(|id| !writing.contains(*id))", "rule.writers.iter().take(1)"),
    ("policy", "rule.senders.iter().filter(|id| !sending.contains(*id))", "rule.senders.iter()"),
    ("policy", "*reader != writer && !reading.contains(*reader)", "!reading.contains(*reader)"),
    ("policy", "*reader != writer && !reading.contains(*reader)", "*reader != writer"),
    ("policy", "let readers = rule.readers.iter();", "let readers = rule.readers.iter().take(1);"),
    ("policy", "passes.extend(readers.iter().copied());", "passes.extend(readers.iter().take(0).copied());"),
    ("policy", "readers.iter().any(|reader| group.contains(*reader))", "!readers.is_empty()"),
    ("policy", "for group in cycles(&sends) {", "for group in cycles(&sends).into_iter().rev() {"),
    ("policy", "for group in cycles(&both) {", "for group in cycles(&both).into_iter().rev() {"),
    (
        "script",
        "Some(zero) if number.is_f64() && zero == 0.0 && zero.is_sign_negative() => {",
        "Some(zero) if false && zero == 0.0 => {",
    ),
    ("script", "    if depth > MAX_FILE_DEPTH {", "    if depth > MAX_FILE_DEPTH + 1 {"),
    ("script", "pub const MAX_FILE_DEPTH: usize = 100;", "pub const MAX_FILE_DEPTH: usize = 99;"),
    ("pala", "if prev.is_some_and(|prev| prev_hash != prev) {", "if false {"),
    ("pala", "if report.next_seq != Some(seq) {", "if false {"),
    ("pala", "report.next_seq = seq.checked_add(1);", "report.next_seq = Some(seq.wrapping_add(1));"),
    ("pala", "if &fixed[..4] != MAGIC || header_len < FIXED_HEADER_LEN {", "if header_len < FIXED_HEADER_LEN {"),
    ("pala", "if &fixed[..4] != MAGIC || header_len < FIXED_HEADER_LEN {", "if &fixed[..4] != MAGIC {"),
    (
        "pala",
        "                && !next.found\n                && held.len() <= HELD",
        "                && held.len() <= HELD",
    ),
    ("pala", "let torn = (plausible || (loosely && last == 0))", "let torn = (true || (loosely && last == 0))"),
    ("pala", "&& (n < 20 || Some(u64_at(present, 12)) == expected_seq)", ""),
    ("pala", "&& (n < 68 || present[36..68] == head)", ""),
    ("pala", "&& (n < 6 || u16_at(present, 4) == FORMAT_VERSION)", ""),
    ("pala", "if time_trust > 3 {", "if time_trust > 4 {"),
    ("pala", "if time_trust == 0 && wall_clock != 0 {", "if false {"),
    ("pala", "if (body_len == 0) != (digest == [0; 32]) {", "if false {"),
    ("pala", "if key_id != 0 && body_len > 0 && body_len < 28 {", "if false {"),
    ("pala", "if !tlvs_fit(&header) {", "if false {"),
    ("pala", "if record_type != GENESIS {", "if false {"),
    ("pala", "} else if prev_hash != [0; 32] {", "} else if false {"),
    ("pala", "            if record_type == GENESIS {", "            if false {"),
    (
        "pala",
        "if u16_at(&header, 4) != FORMAT_VERSION || !KNOWN_TYPES.contains(&record_type) {",
        "if !KNOWN_TYPES.contains(&record_type) {",
    ),
    (
        "pala",
        "if u16_at(&header, 4) != FORMAT_VERSION || !KNOWN_TYPES.contains(&record_type) {",
        "if u16_at(&header, 4) != FORMAT_VERSION {",
    ),
    (
        "pala",
        "        if bad_body {\n            report.bad_bodies.push(seq);",
        "        if false {\n            report.bad_bodies.push(seq);",
    ),
    ("pala", "            && self.gaps.is_empty()", ""),
    ("pala", "            && self.violations.is_empty()", ""),
    ("pala", "            && self.damaged_at.is_none()\n    }", "\n    }"),
    ("pala", "body_digest: if body.is_empty() {", "body_digest: if false {"),
    ("pala", "            tlvs: tlv(ORIGIN_ROLE, ROLE.as_bytes()),", "            tlvs: Vec::new(),"),
    (
        "pala",
        '            self.broken = true;\n            return Err(format!("cannot write: {error}"));',
        '            return Err(format!("cannot write: {error}"));',
    ),
    ("pala", "        if self.broken {", "        if false {"),
    ("pala", "        self.head = head;\n", ""),
    ("pala", "        self.seq = seq.checked_add(1);", "        self.seq = Some(seq.wrapping_add(1));"),
    ("pala", "        self.last_ns = monotonic_ns;", ""),
    ("pala", ".max(self.last_ns);", ";"),
    ("pala", "        if i128::from(monotonic_ns) != i128::from(ts_ns) {", "        if false {"),
    (
        "pala",
        "journal.chain.write(&mut journal.disk, BOOT, 0, &[])?;",
        "journal.chain.write(&mut journal.disk, GENESIS, 0, &[])?;",
    ),
    ("pala", "    if boot_id == [0; 16] || report.boot_ids.contains(&boot_id) {", "    if boot_id == [0; 16] {"),
    (
        "pala",
        "    if boot_id == [0; 16] || report.boot_ids.contains(&boot_id) {",
        "    if report.boot_ids.contains(&boot_id) {",
    ),
    ("pala", "    if report.first_seq != Some(0) {", "    if false {"),
    (
        "pala",
        "    if let Some(seq) = report.bad_bodies.first() {",
        "    if let Some(seq) = report.bad_bodies.get(usize::MAX) {",
    ),
    ("pala", "    if !report.chain_ok() {", "    if false {"),
    ("pala", "    if head::taken(file) {", "    if true {"),
    (
        "pala",
        '    if let Some(at) = report.damaged_at {\n        return Err(format!(\n            "{}: damaged at byte {at}: what is there',
        '    if let Some(at) = report.damaged_at.filter(|_| false) {\n        return Err(format!(\n            "{}: damaged at byte {at}: what is there',
    ),
    ("pala", 'bad("cannot read", error))? == tail {', 'bad("cannot read", error))? != tail {'),
    ("pala", "    file.set_len(at)", "    file.set_len(at + 1)"),
    ("wire", "    if length > limit {", "    if length > limit * 4000 {"),
    ("wire", ".filter(|_| bytes.len() <= limit);", ";"),
    ("wire", "Ok(0) if have == 0 => return Ok(None),", "Ok(0) => return Ok(None),"),
    ("wire", '"recv" => (&[], &[]),', '"recv" => (&[], &["actor"]),'),
    ("wire", '"send" => (&["to", "schema", "body"], &[]),', '"send" => (&["to", "schema", "body"], &["labels"]),'),
    ("wire", "value.as_i64().filter(|id| *id >= 0)", "value.as_i64()"),
    ("wire", 'r.text_or("key", "value")?', 'r.text_or("key", "other")?'),
    ("wire", 'r.text_or("why", "")?', 'r.text_or("why", "x")?'),
    ("wire", 'r.text_or("detail", "")?', 'r.text_or("detail", "x")?'),
    (
        "wire",
        "Ok(Value::Object(request)) if canon::is_plain_table(&request) => Some(request),",
        "Ok(Value::Object(request)) => Some(request),",
    ),
    ("wire", "sender: actor.to_string(),", 'sender: r.text("to")?.to_string(),'),
    ("broker", "        self.enforce();\n        Step::Answered", "        Step::Answered"),
    ("broker", "Some(ActorState::Stopped | ActorState::Killed) => true,", "Some(ActorState::Stopped) => true,"),
    ("broker", "Some(ActorState::Stopped | ActorState::Killed) => true,", "Some(ActorState::Killed) => true,"),
    ("broker", "_ => ended && !self.kernel.is_protected(&channel.actor),", "_ => ended,"),
    ("broker", "_ => ended && !self.kernel.is_protected(&channel.actor),", "_ => false,"),
    (
        "broker",
        "                self.unlatched = Some((operator.to_string(), via.to_string()));\n            }\n        }\n        self.enforce();",
        "                self.unlatched = Some((operator.to_string(), via.to_string()));\n            }\n        }",
    ),
    (
        "broker",
        "        let done = self.kernel.operator_stop(operator, target, level, why);\n        self.enforce();",
        "        let done = self.kernel.operator_stop(operator, target, level, why);",
    ),
    ("broker", "    fn drop(&mut self) {\n        self.close();", "    fn drop(&mut self) {"),
    ("watch", 'run(program, &["-KILL", "--", &group]),', 'run(program, &["-CONT", "--", &group]),'),
    ("broker", "if !kernel.is_actor(&spawn.actor) {", "if false {"),
    ("broker", ".any(|earlier| earlier.actor == spawn.actor)", ".any(|_| false)"),
    ("broker", "command.args(&spawn.args).env_clear();", "command.args(&spawn.args);"),
    ("broker", "const IN_FLIGHT: usize = 16;", "const IN_FLIGHT: usize = 100_000;"),
    (
        "broker",
        "            .is_some_and(|link| self.followed || link.ended() || link.lost());",
        "            .is_some_and(|link| link.ended() || link.lost());",
    ),
    ("watch", "            _ => end_tree(handle.pid),", "            _ => Signalled::Yes,"),
    ("watch", "        if heard.elapsed() > config.silence {", "        if false {"),
    ("watch", "        if !dog.latched && present(&dog.dir.join(STOP_FILE)) {", "        if false {"),
    (
        "watch",
        '    if present(&dog.dir.join(STOP_FILE)) {\n        dog.say(&json!({"ev": "latched"}));',
        '    if false {\n        dog.say(&json!({"ev": "latched"}));',
    ),
    ("watch", ".filter(|&pid| pid >= 2 && i32::try_from(pid).is_ok())?;", "?;"),
    ("broker", "            None if lost => {", "            None if false => {"),
    ("broker", "        if startable {\n            self.renew().map_err(Error::Script)?;\n        }", ""),
    ("watch", ".is_some_and(|since| since.elapsed() > self.silence);", ".is_some_and(|_| false);"),
    ("watch", '"beat" => self.say(&json!({"ev": "beat"})),', '"beat" => {}'),
    ("broker", "> wire::MAX_REQUEST {", "> usize::MAX {"),
    ("pala", "                && !whole_under_another_length(&held[..arrived], digest);", ";"),
    ("pala", "            if only_zeros_left(reader)? {", "            if false {"),
    ("pala", "if !there.is_file() || there.len() != 0 {", "if false {"),
    ("policy", "!signal.is_empty() && rule.over == 0 && rule.window_ms == 0", "!signal.is_empty()"),
    (
        "kernel",
        '        if self.system == SystemState::Running {\n            return Err(Error::Script(\n                "the journal is in use',
        '        if false {\n            return Err(Error::Script(\n                "the journal is in use',
    ),
    ("script", "if table.insert(key, item).is_some() {", "if false {"),
    (
        "kernel",
        "            (Some(ActorState::Stopped | ActorState::Killed), _) => return Ok(()),",
        "            (Some(ActorState::Killed), _) => return Ok(()),",
    ),
    (
        "kernel",
        "                    if self.open {\n                        self.run.exits.push((i, reason.to_string()));\n                    }\n                    // With the journal out",
        "                    // With the journal out",
    ),
    ("kernel", "        self.late_exits.append(&mut self.run.exits);\n", ""),
    ("broker", "        let _ = self.kernel.actor_exit(&actor, &why);", ""),
    (
        "broker",
        "Ok((index, life, _)) if self.channels[index].life != life => {}",
        "Ok((index, life, _)) if self.channels[index].life != life && false => {}",
    ),
    ("broker", 'Err(_) => Arrival::Closed("unreadable"),', 'Err(_) => Arrival::Closed("closed"),'),
    ("run", "    if stopped() {\n        // Said before", "    if false {\n        // Said before"),
    ("run", "    if !findings.is_empty() {", "    if false {"),
    (
        "run",
        "            SystemState::FullStop => {\n                // Nothing is left running",
        "            SystemState::FullStop if false => {\n                // Nothing is left running",
    ),
    ("kernel", "                self.run.gone.insert(i);\n", ""),
    ("kernel", "                self.watchdog.forget(actor);\n", ""),
    (
        "kernel",
        "            if self.system != SystemState::Ready {\n                self.system = SystemState::FullStop;",
        "            if true {\n                self.system = SystemState::FullStop;",
    ),
    (
        "broker",
        "channel.orphans_ended = end_tree(channel.process.id()) != Signalled::NotTried;",
        "channel.orphans_ended = true;",
    ),
    ("broker", "        if self.closed {\n            return Err", "        if false {\n            return Err"),
    (
        "broker",
        "        if self.unlatched.is_some() {\n            return Err",
        "        if false {\n            return Err",
    ),
    (
        "pala",
        "            if loosely && real < FIXED_HEADER_LEN && only_zeros_left(reader)? {",
        "            if false {",
    ),
    (
        "script",
        "Some(large) if number.is_f64() && large.abs() > LARGEST => {",
        "Some(large) if number.is_f64() && large.abs() > f64::MAX => {",
    ),
    ("pala", "    if at < known {", "    if false {"),
    ("pala", "        self.whole_len = mark.whole_len;\n", ""),
    ("pala", "let ours = !(arrived > items && whole_table(&held[items..arrived]));", "let ours = true;"),
    ("pala", "                    return at + 1 == bytes.len();", "                    return true;"),
    ("watch", ".partition(|handle| spare && handle.stays);", ".partition(|handle| handle.stays);"),
    ("watch", "        self.left = stay;\n", "        drop(stay);\n"),
    ("broker", 'Some(how) => format!("{why}: {how}"),', "Some(_) => why.to_string(),"),
    (
        "broker",
        "taken = taken && wire::write_frame(&mut input, &answer, wire::MAX_ANSWER).is_ok();",
        "if wire::write_frame(&mut input, &answer, wire::MAX_ANSWER).is_err() {\n                    break;\n                }",
    ),
    ("broker", "if !self.followed && self.link.as_mut().is_some_and(Link::has_stopped) {", "if false {"),
    ("run", ".filter(|(_, how)| how.failed())", ".filter(|_| false)"),
    ("run", "            dir: Some(base.to_path_buf()),", "            dir: None,"),
    ("run", "        .filter(|silence| (MIN_SILENCE..=MAX_SILENCE).contains(silence))\n", ""),
    ("run", ".any(|earlier: &ActorManifest| earlier.id == manifest.id)", ".any(|_: &ActorManifest| false)"),
    ("run", ".is_ok_and(|file| file.len() > 0);", ".is_ok();"),
    (
        "run",
        "                    stop_file.display()\n                ));\n                break;\n            }\n            SystemState::JournalDown",
        "                    stop_file.display()\n                ));\n            }\n            SystemState::JournalDown",
    ),
    ("run", "        .filter(|args| args.iter().all(|arg| handable(arg)))\n", ""),
    ("head", ".filter(|mark| place_of(mark.count) == place_of(index as u64))", ".filter(|_| true)"),
    ("head", "if Sha256::digest(&place[..CHECKED])[..] != place[CHECKED..] {", "if false {"),
    ("head", "[Some(one), Some(other)] if one.count > other.count => (0, one),", "[Some(one), Some(_)] => (0, one),"),
    ("head", "        if is_there(&path) {", "        if false {"),
    ("head", ".seek(SeekFrom::Start(place_of(mark.count) as u64))?;", ".seek(SeekFrom::Start(0))?;"),
    ("head", "        Ok(found) if found.is_file() => Ok(()),", "        Ok(_) => Ok(()),"),
    ("head", "if bytes.len() != LEN || bytes[PLACE..SECOND].iter().any(|&byte| byte != 0) {", "if bytes.len() < LEN {"),
    ("head", "        if !taken(&file) {", "        if false {"),
    ("head", "    file.try_lock().is_ok()\n}", "    true\n}"),
    ("pala", "if count != mark.count || head != mark.head {", "if count != mark.count {"),
    ("pala", "if mark.count > 0 && report.first != Some(mark.first) {", "if false {"),
    ("pala", "        1 => Ok(Agreement::OneAhead),", "        1 | 2 => Ok(Agreement::OneAhead),"),
    ("pala", "        0 if held.other_spoilt => Err(", "        0 if false => Err("),
    ("pala", "            store.take_back(self.whole_len, &mark);\n", ""),
    (
        "pala",
        "        if held.mark.count.checked_add(1) == Some(not_noted.count) && head.clear(&held.mark).is_ok()",
        "        if head.clear(&held.mark).is_ok()",
    ),
    ("pala", "        if chain.count == held.mark.count {", "        if true {"),
    (
        "pala",
        "    if let Some(held) = held {\n        let agreed = agrees",
        "    if let Some(held) = held.filter(|_| false) {\n        let agreed = agrees",
    ),
    ("pala", "            if held.mark != Mark::default() || held.other_spoilt {", "            if false {"),
    ("pala", "        if mark == Some(at + header_len as u64 + body_len) {", "        if mark == Some(at) {"),
    (
        "pala",
        "                Some(held)\n            }\n            None => None,\n        };\n        let (report, aside) = settle(",
        "                None\n            }\n            None => None,\n        };\n        let (report, aside) = settle(",
    ),
    (
        "pala",
        "    let chain = continued(&report, [0xff; 16], path)?;\n",
        "    let chain = continued(&report, [0xff; 16], path).unwrap_or_else(|_| unreachable!());\n",
    ),
    (
        "run",
        "    if !head::is_there(head) {\n        return Err(format!(",
        "    if false {\n        return Err(format!(",
    ),
    ("run/kept", "        With::Alone => return Ok(None),", "        With::Alone | With::Beside => return Ok(None),"),
    ("run/kept", "    if head::is_there(&head) {\n        Ok(Some(head))", "    if true {\n        Ok(None)"),
    ("run", "    if head == journal {", "    if false {"),
    ("run/kept", "    if sound && !matches!(agreed, Some(Err(_))) && !refused {", "    if sound && !refused {"),
    (
        "run/kept",
        "            set_aside_torn_tail_with_keyed_head(path, head, key.as_ref())",
        "            set_aside_torn_tail(path)",
    ),
    (
        "run/kept",
        "    let head = head.map_or_else(|| head_beside(path), Path::to_path_buf);",
        "    let head = head_beside(path);",
    ),
    ("confine:linux/sys", "    socket: 41,", "    socket: 42,"),
    ("confine:linux/sys", "    socketpair: 53,", "    socketpair: 54,"),
    ("confine:linux/sys", "step(JUMP_IF_EQUAL, 2, 0, SOCK_STREAM)", "step(JUMP_IF_EQUAL, 1, 0, SOCK_STREAM)"),
    ("confine:linux/sys", "step(JUMP_IF_EQUAL, 1, 0, SOCK_SEQPACKET)", "step(JUMP_IF_EQUAL, 0, 0, SOCK_SEQPACKET)"),
    ("confine:linux/sys", "step(AND, 0, 0, KIND)", "step(AND, 0, 0, u32::MAX)"),
    (
        "confine:linux/sys",
        "step(JUMP_IF_EQUAL, 0, 6, machine.socketpair)",
        "step(JUMP_IF_EQUAL, 6, 6, machine.socketpair)",
    ),
    ("confine:linux/sys", "step(JUMP_IF_EQUAL, 1, 0, machine.audit)", "step(JUMP_IF_EQUAL, 1, 1, machine.audit)"),
    ("confine:linux/sys", "step(JUMP_IF_AT_LEAST, 0, 1, from)", "step(JUMP_IF_AT_LEAST, 1, 1, from)"),
    ("confine:linux/sys", '    ("unshare", 272),', '    ("unshare", 273),'),
    ("confine:linux/sys", '    ("fchmodat", 268),', '    ("fchmodat", 269),'),
    ("confine:linux/sys", '        ("prlimit64", 302, 0, None),', '        ("prlimit64", 303, 0, None),'),
    (
        "confine:linux/sys",
        '        ("setpriority", 141, 1, ONE_PROCESS),',
        '        ("setpriority", 141, 0, ONE_PROCESS),',
    ),
    ("confine:linux/sys", '        ("setpriority", 141, 1, ONE_PROCESS),', '        ("setpriority", 141, 1, None),'),
    ("confine:linux/sys", '("ioprio_set", 251, 1, ONE_PROCESS_IO),', '("ioprio_set", 251, 1, ONE_PROCESS),'),
    ("confine:linux/sys", "step(JUMP_IF_EQUAL, 0, 1, value)", "step(JUMP_IF_EQUAL, 0, 0, value)"),
    ("confine:linux/sys", "if must.is_some() { 2 } else { 0 }", "if must.is_some() { 0 } else { 0 }"),
    ("confine:linux/sys", '        ("sched_setparam", 142, 0, None),\n', ""),
    ("confine:linux/sys", '    ("shmat", 30),', '    ("shmat_", 30),'),
    ("confine:linux/sys", '    ("mq_unlink", 241),', '    ("mq_unlink_", 241),'),
    ("confine:linux/sys", '    ("setsid", 112),', '    ("setsid_", 112),'),
    ("broker", "if signal != 9 || by_itself =>", "if signal != 9 =>"),
    (
        "run",
        "        if !crate::watch::present(&end_file) {\n            continue;\n        }",
        "        if true {\n            continue;\n        }",
    ),
    (
        "run",
        'let stopped = broker.operator_stop("end-file", ALL, StopLevel::Stop, why);',
        "let stopped: Result<(), String> = Ok(());",
    ),
    ("run", "    if crate::watch::present(&running) {\n", "    if false {\n"),
    (
        "run",
        "    if let Err(error) = mark(&plan.watch.dir, &running) {",
        "    if let Err(error) = fs::create_dir_all(&plan.watch.dir) {",
    ),
    ("run", "        Ended::JournalDown => false,", "        Ended::JournalDown => true,"),
    ("run", "        Ended::FullStop => stopped(),", "        Ended::FullStop => false,"),
    ("run", "    let _ = fs::remove_file(&end_file).or_else(|_| fs::remove_dir(&end_file));", ""),
    ("run", "fs::remove_file(&end_file).or_else(|_| fs::remove_dir(&end_file)) {", "fs::remove_file(&end_file) {"),
    (
        "run",
        "        } else if let Err(error) = fs::remove_file(&running) {",
        "        } else if let Err(error) = fs::metadata(&running).map(|_| ()) {",
    ),
    ("run", "    Asked = 6,", "    Asked = 7,"),
    ("kernel", "if !rules.iter().any(|rule| rule.1) {", "if !rules.iter().all(|rule| rule.1) {"),
    ("kernel", "if !rules.iter().any(|rule| rule.1) {", "if false {"),
    ("kernel", "let countable = !self.actors[i].cls.protected();", "let countable = true;"),
    (
        "kernel",
        "rules.iter().filter(|rule| rule.1).map(|rule| rule.2).max();",
        "rules.iter().map(|rule| rule.2).max();",
    ),
    ("kernel", "            Err(error) if self.system == SystemState::Ready => Some(error),\n", ""),
    ("head", "        let _ = std::fs::remove_file(&being_made);\n        let written", "        let written"),
    ("run/kept", "if alone && head::is_there(&beside) {", "if !alone && head::is_there(&beside) {"),
    ("confine:linux/sys", "pub const REFUSE: u32 = 0x0005_0000 | 1;", "pub const REFUSE: u32 = 0x7fff_0000;"),
    ("confine:linux/sys", "step(RETURN, 0, 0, NOT_THERE)", "step(RETURN, 0, 0, ALLOW)"),
    ("confine:linux/sys", "step(JUMP_IF_EQUAL, 1, 0, 0)", "step(JUMP_IF_EQUAL, 1, 1, 0)"),
    ("confine:linux/sys", "pub const NEW_WORLDS: u32 = 0x7e02_0000;", "pub const NEW_WORLDS: u32 = 0x7e00_0000;"),
    ("confine:linux/sys", "step(JUMP_IF_EQUAL, 0, 3 + more, 0)", "step(JUMP_IF_EQUAL, 0, 0, 0)"),
    ("confine:linux/sys", "step(LOAD, 0, 0, argument(which) + 4)", "step(LOAD, 0, 0, argument(which))"),
    ("confine:linux/sys", "    16 + 8 * which", "    16 + 4 * which"),
    (
        "confine:linux",
        "const READING: u64 = EXECUTE | READ_FILE | READ_DIR;",
        "const READING: u64 = EXECUTE | READ_FILE | READ_DIR | WRITE_FILE;",
    ),
    (
        "confine:linux",
        "allow(ruleset.as_raw_fd(), path, WRITING, version, true)?;",
        "allow(ruleset.as_raw_fd(), path, READING, version, true)?;",
    ),
    (
        "confine:linux",
        "allow(ruleset.as_raw_fd(), path, READING, version, true)?;",
        "allow(ruleset.as_raw_fd(), path, READING, version, false)?;",
    ),
    ("confine:linux", "    if !is_dir {\n        rights &= OF_A_FILE;\n    }", ""),
    (
        "confine:linux",
        "        files: landlock >= OLDEST && sys::machine_here().is_some(),",
        "        files: landlock >= 99 && sys::machine_here().is_some(),",
    ),
    (
        "confine:linux",
        '    sys::seccomp().map_err(|error| format!("the socket filter cannot be put on: {error}"))',
        "    Ok(())",
    ),
    ("confine:linux", "        if opened != path {", "        if false {"),
    (
        "broker",
        '                    command.arg("--read").arg(path);',
        '                    command.arg("--write").arg(path);',
    ),
    (
        "broker",
        "        if launcher.is_none() && (spawn.confine.is_some() || !spawn.limits.is_none()) {",
        "        if launcher.is_none() && (spawn.confine.is_none() || !spawn.limits.is_none()) {",
    ),
    ("run", '        None => cfg!(any(target_os = "linux", target_os = "macos", windows)),', "        None => false,"),
    ("run", '        Some(Some("none")) => false,', '        Some(Some("none")) => true,'),
    (
        "run",
        "            confine: confined.then_some(spec),",
        "            confine: confined.then_some(pscript_confine::Spec::default()),",
    ),
    ("run", "            if own.starts_with(&path)\n", "            if own == path\n"),
    ("run", "|| (within && path.starts_with(&own))", ""),
    ("run", "                || same_file(&own, &path)\n", ""),
    (
        "run",
        "            .find(|program| to_write && program.starts_with(&path))",
        "            .find(|program| to_write && *program == path)",
    ),
    (
        "run",
        "                    path.canonicalize()\n",
        "                    (if path.exists() { Ok(path.clone()) } else { Err(()) })\n",
    ),
    ("bin/pscript-launch", "                spec.reads.push(real.clone());", ""),
    ("bin/pscript-launch", "            return ExitCode::from(124);\n", ""),
    (
        "bin/pscript-launch",
        '            Some("--write") => &mut spec.writes,',
        '            Some("--write") => &mut spec.reads,',
    ),
    ("confine:macos", '        "(deny default)".into(),', '        "(allow default)".into(),'),
    ("confine:macos", "        if letter == '\"' || letter == '\\\\' {", "        if letter == '\\\\' {"),
    ("confine:macos", "        if letter == '\"' || letter == '\\\\' {", "        if letter == '\"' {"),
    (
        "confine:macos",
        'let kind = if is_dir { "subpath" } else { "literal" };',
        'let kind = if is_dir { "literal" } else { "subpath" };',
    ),
    ("confine:macos", "text.starts_with('/') && !text.chars().any(char::is_control)", "text.starts_with('/')"),
    (
        "confine:macos",
        "text.starts_with('/') && !text.chars().any(char::is_control)",
        "!text.chars().any(char::is_control)",
    ),
    (
        "confine:macos",
        '            "(allow file-read* file-map-executable process-exec {})",\n            named(path, *is_dir)?',
        '            "(allow file-read* file-write* file-map-executable process-exec {})",\n            named(path, *is_dir)?',
    ),
    (
        "confine:windows",
        "line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));",
        "line.extend(std::iter::repeat_n(BACKSLASH, backslashes));",
    ),
    (
        "confine:windows",
        "line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));",
        "line.extend(std::iter::repeat_n(BACKSLASH, 1));",
    ),
    (
        "confine:windows",
        "        line.extend(std::iter::repeat_n(BACKSLASH, backslashes));\n        line.push(QUOTE);",
        "        line.push(QUOTE);",
    ),
    ("confine:windows", "                backslashes = 0;\n", ""),
    ("confine:windows", "        if part.contains(&0) {", "        if part.is_empty() {"),
    ("confine:windows", "        take(starts_in);\n", ""),
    ("confine:windows", "        take(spec.apart.as_bytes());\n", ""),
    ("confine:windows", "        take(&(starts_in.len() as u64).to_le_bytes());\n", ""),
    (
        "confine:windows",
        'extension.eq_ignore_ascii_case("bat") || extension.eq_ignore_ascii_case("cmd")',
        'extension.eq_ignore_ascii_case("bat")',
    ),
    ("confine:windows", "                take(&(bytes.len() as u64).to_le_bytes());\n", ""),
    (
        "confine:macos",
        '        "(deny file-read* file-map-executable process-exec {})",',
        '        "(allow file-read* file-map-executable process-exec {})",',
    ),
    ("kernel", '        self.spend(i, "steps")', "        let _ = i;\n        Ok(())"),
    ("policy", '    "steps",\n', '    "stepped",\n'),
    ("wire", '        "step" => (&[], &[]),', '        "step" => (&[], &["tokens"]),'),
    (
        "wire",
        '        "step" => kernel.step(actor).map(done),',
        '        "step" => kernel.recv(actor).map(|_| Value::Null),',
    ),
    ("kernel", "if self.actors[i].cls != ActorClass::Fallback {", "if self.actors[i].cls == ActorClass::Fallback {"),
    (
        "kernel",
        "                !manifest.cls.protected()\n                    && !matches!(state,",
        "                !matches!(state,",
    ),
    (
        "kernel",
        "&& !matches!(state, None | Some(ActorState::Stopped | ActorState::Killed))",
        "&& !matches!(state, None | Some(ActorState::Stopped))",
    ),
    (
        "kernel",
        "&& !matches!(state, None | Some(ActorState::Stopped | ActorState::Killed))",
        "&& !matches!(state, None | Some(ActorState::Killed))",
    ),
    (
        "kernel",
        "                    if matches!(later, Error::JournalUnavailable(_)) {\n                        self.fallback_ended(i);\n                    }\n",
        "",
    ),
    ("kernel", "        self.fallback_ended(i);\n        recorded\n", "        recorded\n"),
    (
        "broker",
        "        if !latched && self.kernel.latched() {",
        "        if false && !latched && self.kernel.latched() {",
    ),
    ("broker", "        if self.kernel.is_protected(&self.channels[index].actor) {", "        if false {"),
    ("kernel", "        self.keep(&digest, Value::Object(stamped.body.clone()))?;\n", ""),
    ("kernel", "        self.keep(&now, Value::Object(body.clone()))?;\n", ""),
    ("kernel", "        self.keep(&digest, Value::Object(patch.clone()))?;\n", ""),
    ("kernel", "        self.keep(&digest, Value::Object(args.clone()))?;\n", ""),
    ("kernel", "        self.keep(&digest, result.clone())?;\n", ""),
    (
        "kernel",
        '                self.journal_down();\n                Err(Error::JournalUnavailable(format!(\n                    "could not keep',
        '                Err(Error::JournalUnavailable(format!(\n                    "could not keep',
    ),
    ("journal", "        if self.fail_keep {\n            self.broken = true;\n        }\n", ""),
    (
        "kernel",
        "                self.system = SystemState::Ready;\n                self.open = false;",
        "                self.open = false;",
    ),
    ("kernel", "            SystemState::FullStop if self.open => {", "            SystemState::FullStop => {"),
    ("kernel", "        self.open = true;\n", ""),
    (
        "kernel",
        "                    .map_err(failed)?;\n                self.open = false;",
        "                    .map_err(failed)?;",
    ),
    (
        "kernel",
        "                    self.journal\n                        .append(now, j::FULL_STOP, report)\n                        .map_err(failed)?;\n",
        "",
    ),
    ("kernel", "        Self::operator(&[how])?;\n", ""),
    ("bodies", "        if canon::digest(body) != digest {", "        if false {"),
    ("bodies", "        if self.look(digest) == Kept::Whole {", "        if self.look(digest) != Kept::Missing {"),
    ("bodies", "Ok(bytes) if canon::digest_of(&bytes) == digest => Kept::Whole,", "Ok(_) => Kept::Whole,"),
    (
        "bodies",
        "            let _ = fs::remove_file(&making);\n            return Err(failed(error));",
        "            return Err(failed(error));",
    ),
    ("run", "            Some(bodies) => bodies.keep(digest, body),", "            Some(_) => Ok(()),"),
    (
        "run",
        "None | Some(Value::Bool(true)) => Some(bodies_beside(&journal)),",
        "None | Some(Value::Bool(true)) => None,",
    ),
    (
        "run",
        "        Some(Value::Bool(false)) => None,",
        "        Some(Value::Bool(false)) => Some(bodies_beside(&journal)),",
    ),
    ("run", '        Ended::FullStop => Some("full-stop"),', "        Ended::FullStop => None,"),
    ("run", '        Ended::Done => Some("done"),', "        Ended::Done => None,"),
    ("run/kept", "    if changed == 0 {\n        Ended::Done", "    if true {\n        Ended::Done"),
    (
        "run/kept",
        "            crate::bodies::Kept::Missing => {\n                missing += 1;",
        "            crate::bodies::Kept::Missing => {\n                changed += 1;",
    ),
    ("bodies", "        if self.look(digest) == Kept::Whole {", "        if false {"),
    ("run", '        Ended::Asked => Some("asked"),', "        Ended::Asked => None,"),
    ("run", '        Ended::ActorFailed => Some("actor-failed"),', "        Ended::ActorFailed => None,"),
    ("run", '            kept.push((bodies, "what the journal names is kept", true));', ""),
    ("run", "        if dir.starts_with(&watched) || watched.starts_with(&dir) {", "        if false {"),
    (
        "run/kept",
        "    if !(report.chain_ok() && report.whole() && report.bad_bodies.is_empty()) || report.count == 0 {",
        "    if report.count == 0 {",
    ),
    ("run/kept", '    ("tool_call", &["digest"]),', '    ("tool_call", &[]),'),
    ("run/kept", '    ("tool_result", &["digest"]),', '    ("tool_result", &[]),'),
    ("run/kept", '    ("board_patch", &["digest"]),', '    ("board_patch", &[]),'),
    (
        "kernel",
        "            && self.system != SystemState::Ready\n        {\n            self.system = SystemState::FullStop;\n        }\n        // Who was still there",
        "            && false\n        {\n            self.system = SystemState::FullStop;\n        }\n        // Who was still there",
    ),
    ("kernel", "                    && (!stopped || manifest.cls.protected())\n", ""),
    (
        "kernel",
        "        // The run the stop ended is over, whether or not its end was said.\n        self.open = false;\n",
        "",
    ),
    (
        "kernel",
        "                    if self.open {\n                        self.run.exits.push((i, reason.to_string()));\n                    }\n",
        "                    self.run.exits.push((i, reason.to_string()));\n",
    ),
    (
        "kernel",
        "        self.keep(&digest, Value::Object(args.clone()))?;",
        "        self.keep(&digest, Value::Null)?;",
    ),
    ("key", "inner.update(block.map(|byte| byte ^ 0x36));", "inner.update(block.map(|byte| byte ^ 0x35));"),
    ("key", "outer.update(block.map(|byte| byte ^ 0x5c));", "outer.update(block.map(|byte| byte ^ 0x5d));"),
    ("key", "    if key.len() > BLOCK {", "    if key.len() >= BLOCK {"),
    ("key", "            if mode & 0o077 != 0 {", "            if mode & 0o007 != 0 {"),
    ("key", "            if mode & 0o077 != 0 {", "            if mode & 0o044 != 0 {"),
    ("key", "        if !found.is_file() {", "        if false {"),
    ("key", "        if secret.iter().all(|&byte| byte == secret[0]) {", "        if false {"),
    ("key", "        if digits.len() != 2 * LEN {", "        if digits.len() < 2 * LEN {"),
    ("key", ".fold(0_u8, |differ, (a, b)| differ | (a ^ b)),", ".fold(0_u8, |differ, (a, b)| differ & (a ^ b)),"),
    ("key", "    one.len() == other.len()\n        && ", "    "),
    ("key", "            .or_else(|| text.strip_suffix('\\n'))\n", ""),
    ("key", "        same(&self.mac(bytes), mac)", "        same(&self.mac(&bytes[..bytes.len() - 1]), mac)"),
    ("head", "if place[88..SEALED] == [0; 8] && place[SEALED..CHECKED] != [0; 32] {", "if false {"),
    ("head", "    if with_key != 0 && with_key != ids.len() {", "    if false {"),
    ("head", "        (None, true) if to_write => Err(", "        (None, true) if false => Err("),
    ("head", "(None, true) if ids.iter().any(|id| *id != ids[0]) => {", "(None, true) if false => {"),
    ("head", "                if place[88..SEALED] != key.id() {", "                if false {"),
    ("head", "                if !key.made(&place[..SEALED], &place[SEALED..CHECKED]) {", "                if false {"),
    (
        "head",
        "            for index in (0..2).filter(|&index| whole[index]) {",
        "            for index in (0..1).filter(|&index| whole[index]) {",
    ),
    (
        "head",
        "            for index in (0..2).filter(|&index| whole[index]) {",
        "            for index in (1..2).filter(|&index| whole[index]) {",
    ),
    ("head", "            let made = key.mac(&place[..SEALED]);", "            let made = key.mac(&place[..88]);"),
    ("head", "newest(&bytes, self.key.as_ref(), true)", "newest(&bytes, self.key.as_ref(), false)"),
    ("head", "self.file.write_all(&mark.encode(self.key.as_ref()))?;", "self.file.write_all(&mark.encode(None))?;"),
    (
        "head",
        "bytes[at..at + PLACE].copy_from_slice(&mark.encode(key));",
        "bytes[at..at + PLACE].copy_from_slice(&mark.encode(None));",
    ),
    ("head", "    newest(&bytes, key, false).map_err(", "    newest(&bytes, None, false).map_err("),
    ("pala", "    if held.keyed == Keyed::Unchecked {", "    if false {"),
    (
        "pala",
        "            .map(|(head, key)| HeadFile::open(head, key))",
        "            .map(|(head, _)| HeadFile::open(head, None))",
    ),
    ("pala", "    HeadFile::create(head, &mark, key)?;", "    HeadFile::create(head, &mark, None)?;"),
    ("pala", "                    events.off += 1;", "                    events.off += 0;"),
    (
        "pala",
        "                Look::Unnamed => events.unnamed += 1,",
        "                Look::Unnamed => events.follow += 1,",
    ),
    ("pala", '            event["profile"] = json!(profile);', '            event["profile"] = json!("");'),
    (
        "pala",
        "        } else if record_type == EVENT && u16_at(&header, 4) == FORMAT_VERSION {",
        "        } else if false {",
    ),
    (
        "run/kept",
        "    let refused = unmarked || (unchecked && !matches!(check, Check::Without));",
        "    let refused = unmarked;",
    ),
    (
        "run/kept",
        "    let sound = sound && events.off == 0 && events.unnamed == 0;",
        "    let sound = sound && events.unnamed == 0;",
    ),
    (
        "run/kept",
        "    let sound = sound && events.off == 0 && events.unnamed == 0;",
        "    let sound = sound && events.off == 0;",
    ),
    (
        "run/kept",
        "    let unmarked = keyed != Some(Keyed::No) && agreed == Some(Ok(Agreement::OneAhead));",
        "    let unmarked = false;",
    ),
    ("pala", "        if agreed == Agreement::OneAhead && held.keyed != Keyed::No {", "        if false {"),
    ("pala", "    if held.other_spoilt {\n        let read = file", "    if false {\n        let read = file"),
    ("pala", "        if agrees(&read, &held) == Ok(Agreement::OneAhead) {", "        if true {"),
    ("pala", "    let Some(at) = unmarked.or(report.torn_at) else {", "    let Some(at) = report.torn_at else {"),
    ("profile", "    if !as_written {", "    if false {"),
    ("profile", '        "count" => value.is_u64(),', '        "count" => value.is_i64() || value.is_u64(),'),
    ("run", '            kept.push((key, "the journal\'s key", false));', ""),
    (
        "run",
        "        .is_some_and(|key| really(key).starts_with(really(&watch.dir)))",
        "        .is_some_and(|_| false)",
    ),
    ("run", "        Ok(journal) => journal.under_profile(),", "        Ok(journal) => journal,"),
    (
        "run/kept",
        "            Check::With(file) => Key::read(file).map(Some),",
        "            Check::With(_) => Ok(None),",
    ),
    (
        "run",
        "    PalaJournal::open_with_keyed_head(path, head, key, boot_id()).map_err(|why| {",
        "    PalaJournal::open_with_keyed_head(path, head, None, boot_id()).map_err(|why| {",
    ),
    (
        "run",
        "        return PalaJournal::create_with_keyed_head(path, head, key, boot_id());",
        "        return PalaJournal::create_with_keyed_head(path, head, None, boot_id());",
    ),
    (
        "run",
        "        .is_some_and(|key| *key == journal || *key == head)",
        "        .is_some_and(|key| *key == journal)",
    ),
    ("run", "        .is_some_and(|key| *key == journal || *key == head)", "        .is_some_and(|key| *key == head)"),
    ("run", "            .is_some_and(|key| really(key).starts_with(&dir))", "            .is_some_and(|_| false)"),
    ("profile", '        "int" => value.is_i64() || value.is_u64(),', '        "int" => value.is_number(),'),
    ("profile", "            digest.len() == 64", "            digest.len() <= 64"),
    ("profile", "            digest.len() == 64", "            digest.len() >= 64"),
    (
        "profile",
        ".all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))",
        ".all(|byte| byte.is_ascii_hexdigit())",
    ),
    ("profile", "        return or_null;", "        return true;"),
    ("profile", '        Some(field) => Err(format!("{kind}: {field:?} is not there")),', "        Some(_) => Ok(()),"),
    (
        "profile",
        "let Some(kind_of) = must.get(field).or_else(|| may.get(field)) else {",
        "let Some(kind_of) = must.get(field) else {",
    ),
    (
        "profile",
        '    if !as_written {\n        return Look::Not("the body is not written as a run writes one".into());\n    }\n    // By the whole name',
        "    // By the whole name",
    ),
    ("profile", "        if !is(profile, value, kind_of) {", "        if false {"),
    (
        "profile",
        "            match follows_in(profile, kind, fields) {",
        "            match follows(kind, fields) {",
    ),
    ("profile", ".find(|(name, _)| name == named)", ".find(|(name, _)| named.starts_with(name.as_str()))"),
    (
        "profile",
        '\n    let may = event["may"].as_object().unwrap_or(&empty);',
        '\n    let may = self::profile()["events"][kind]["may"].as_object().unwrap_or(&empty);',
    ),
    ("profile", '                    if profile["fixed"] == Value::Bool(false) {', "                    if false {"),
    (
        "profile",
        '        "texts" => value.as_array().is_some_and(|list| list.iter().all(text)),',
        '        "texts" => value.is_array(),',
    ),
    (
        "profile",
        "                .is_some_and(|set| value.is_string() && set.contains(value)),",
        "                .is_some_and(|_| value.is_string()),",
    ),
    ("profile", '    if body.get("clock_ns").is_some_and(|clock| !clock.is_i64()) {', "    if false {"),
    ("head", "        voided_after(places[other], &mark)", "        true"),
    ("head", " && keyed == Keyed::No", ""),
    ("head", "            Some(key) => void(after, key).ok_or_else(none)?,", "            Some(_) => [0; PLACE],"),
    ("head", "        && place[24..56] == after.head\n", ""),
    ("head", "        && place[56..88] == after.first\n", ""),
    ("head", "            .is_some_and(|count| place[8..16] == count.to_le_bytes())", "            .is_some()"),
    ("head", "        older.count.checked_add(1) == Some(mark.count)\n", "        true\n"),
    ("head", "            && older.whole_len <= mark.whole_len\n", ""),
    ("head", "            && (older.count == 0 || older.first == mark.first)\n", ""),
    ("head", "    if keyed != Keyed::No && mark.count == 0 {", "    if false {"),
    ("head", "        if key.is_some() && mark.count == 0 {", "        if false {"),
    ("head", "        other_spoilt: !before && !emptied,", "        other_spoilt: !before || !emptied,"),
    ("run/kept", "    if fs::metadata(journal).is_ok_and(|found| !found.is_file()) {", "    if false {"),
    (
        "broker",
        "        self.by_itself = self.by_itself || self.exited();",
        "        self.by_itself = self.by_itself || false;",
    ),
    ("run", "            .any(|part| matches!(part, std::path::Component::ParentDir))", "            .any(|_| false)"),
    ("run/kept", " || report.count == 0 {", " {"),
    # Things: who may have one kept, who holds one, and where the bytes are.
    *THINGS,
    *FILES,
    *MADE,
    *LIBRARY,
    *LIMITS,
    *LABELS,
    *HELD,
    *SEARCH,
    *SHELF,
    *OUT,
    *VOUCH,
    *EMBED,
    *AGAIN,
    *WEIGHTS,
    *QUERY,
]


# The tests nearest to each file: run first, because they are the most likely to notice.
NEAREST = {
    "pala": ["--lib", "--test", "pala", "--test", "head", "--test", "keyed", "--test", "profiled"],
    "head": ["--lib", "--test", "head", "--test", "keyed"],
    "key": ["--lib", "--test", "keyed"],
    "profile": ["--lib", "--test", "profiled", "--test", "vectors"],
    "wire": ["--lib", "--test", "wire", "--test", "things", "--test", "files", "--test", "shelf", "--test", "held"],
    "broker": [
        "--test",
        "broker",
        "--test",
        "fallback",
        "--test",
        "files",
        "--test",
        "shelf",
        "--test",
        "held",
        "--test",
        "embed",
    ],
    "watch": ["--test", "watch"],
    "again": ["--lib", "--test", "resume"],
    "weights": ["--lib", "--test", "weights"],
    "run": [
        "--test",
        "weights",
        "--test",
        "resume",
        "--test",
        "held",
        "--test",
        "shelf",
        "--test",
        "run",
        "--test",
        "kept",
        "--test",
        "keyed",
        "--test",
        "profiled",
        "--test",
        "things",
        "--test",
        "files",
        "--test",
        "embed",
    ],
    "run/kept": ["--lib", "--test", "kept", "--test", "keyed", "--test", "profiled", "--test", "run"],
    "embed": ["--lib", "--test", "embed"],
    "bodies": ["--lib", "--test", "kept"],
    "store": ["--lib", "--test", "things", "--test", "files"],
    "intake": ["--lib", "--test", "files"],
    "telling": ["--test", "telling"],
    "library": ["--lib", "--test", "telling"],
    "bin/pscript-journal-text": ["--test", "telling", "--test", "files"],
    "model": ["--lib", "--test", "api", "--test", "vectors", "--test", "files"],
    "kernel/files": ["--lib", "--test", "api", "--test", "vectors", "--test", "files"],
    "held": ["--lib", "--test", "held"],
    "place": ["--lib", "--test", "held", "--test", "run"],
    "kernel/search": ["--test", "vectors", "--test", "shelf"],
    "shelf": ["--lib", "--test", "shelf", "--test", "embed"],
    "policy/search": ["--lib", "--test", "vectors"],
    "kernel/query": ["--test", "vectors"],
    "policy/query": ["--lib", "--test", "vectors"],
    "kernel/labels": ["--test", "vectors", "--test", "api"],
    "kernel/things": ["--lib", "--test", "api", "--test", "vectors", "--test", "things"],
    "bin/pscript-launch": ["--test", "run", "--test", "limits"],
    "limits": ["--lib", "--test", "limits"],
}
# Everything else is the kernel's own rules.
RULES = ["--lib", "--test", "api", "--test", "vectors"]


def noticed(name: str) -> tuple[bool, str]:
    """Whether the tests fail as the crate stands now, and what they said."""
    output = ""
    if name.startswith("confine:"):
        # The crate's own tests, then what the kernel's tests see of it from inside an actor.
        done = subprocess.run(["cargo", "test"], cwd=CONFINE, capture_output=True, text=True, check=False)
        if done.returncode != 0:
            return True, done.stdout + done.stderr
    held = ["--test", "limits"] if name.startswith("confine:limits") else ["--test", "run"]
    for tests in (held if name.startswith("confine:") else NEAREST.get(name, RULES), []):
        done = subprocess.run(["cargo", "test", *tests], cwd=KERNEL, capture_output=True, text=True, check=False)
        output = done.stdout + done.stderr
        if done.returncode != 0:
            return True, output
    return False, output


def main() -> int:
    args = sys.argv[1:]
    only: set[int] = set()
    files: set[str] = set()
    part = (1, 1)
    while args:
        arg = args.pop(0)
        if arg == "--in" and args:
            files = set(args.pop(0).split(","))
        elif arg == "--part" and args:
            which, _, of = args.pop(0).partition("/")
            part = (int(which), int(of))
        elif arg.isdigit():
            only.add(int(arg))
        else:
            print(__doc__)
            return 2
    if not 1 <= part[0] <= part[1] or files - {name for name, _, _ in FAULTS}:
        print("no such part, or no faults in such a file")
        return 2
    tried = survived = stale = 0
    for number, (name, right, wrong) in enumerate(FAULTS):
        if (only and number not in only) or (files and name not in files) or number % part[1] != part[0] - 1:
            continue
        tried += 1
        path = CONFINE / "src" / f"{name[8:]}.rs" if name.startswith("confine:") else KERNEL / "src" / f"{name}.rs"
        keep = path.read_text(encoding="utf-8")
        if keep.count(right) != 1:
            print(f"{number:2} stale: found {keep.count(right)} times in {name}.rs: {right[:60]!r}")
            stale += 1
            continue
        path.write_text(keep.replace(right, wrong), encoding="utf-8", newline="\n")
        try:
            caught, output = noticed(name)
        finally:
            path.write_text(keep, encoding="utf-8", newline="\n")
        if "could not compile" in output:
            print(f"{number:2} does not compile, so proves nothing: {right[:60]!r}")
            stale += 1
        elif not caught:
            print(f"{number:2} NOT CAUGHT in {name}.rs: {right[:60]!r}")
            survived += 1
    print(f"{tried} faults tried, {survived} not caught, {stale} stale")
    return 1 if survived or stale else 0


if __name__ == "__main__":
    sys.exit(main())
