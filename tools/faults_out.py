"""Deliberate faults for `tools/faults.py`: a thing written out that waits for an operator."""

# (file in kernel/src; the right text; the wrong text)
OUT = [
    # The rule.
    (
        "policy",
        '        let (types, max_bytes) = kinds(rule, &place)?;\n        let hold = flag(rule, "hold", false, &place)?;\n        files_out.push',
        "        let (types, max_bytes) = kinds(rule, &place)?;\n        let hold = false;\n        files_out.push",
    ),
    (
        "policy",
        '        let (types, max_bytes) = kinds(rule, &place)?;\n        let hold = flag(rule, "hold", false, &place)?;\n        files_out.push',
        '        let (types, max_bytes) = kinds(rule, &place)?;\n        let hold = flag(rule, "hold", true, &place)?;\n        files_out.push',
    ),
    ("policy", "                .filter(|&at| self.files_out[at].hold)\n", ""),
    (
        "policy",
        "                .filter(|&at| self.files_out[at].hold)\n",
        "                .filter(|&at| !self.files_out[at].hold)\n",
    ),
    ("policy", '                rules["files_out_held"] = json!(held);\n', ""),
    (
        "policy",
        '            if !held.is_empty() {\n                rules["files_out_held"]',
        '            if held.is_empty() {\n                rules["files_out_held"]',
    ),
    ("policy", "    search::held_out(policy, &mut found);\n", ""),
    (
        "policy/search",
        "let same = !first.actors.is_disjoint(&later.actors) && meet(&first.types, &later.types);",
        "let same = meet(&first.types, &later.types);",
    ),
    (
        "policy/search",
        "let same = !first.actors.is_disjoint(&later.actors) && meet(&first.types, &later.types);",
        "let same = !first.actors.is_disjoint(&later.actors);",
    ),
    (
        "policy/search",
        "if same && !first.not_with.is_empty() && first.hold && !later.hold {",
        "if same && first.hold && !later.hold {",
    ),
    (
        "policy/search",
        "if same && !first.not_with.is_empty() && first.hold && !later.hold {",
        "if same && !first.not_with.is_empty() && !later.hold {",
    ),
    (
        "policy/search",
        "if same && !first.not_with.is_empty() && first.hold && !later.hold {",
        "if same && !first.not_with.is_empty() && first.hold {",
    ),
    (
        "policy/search",
        "crate::model::type_matches(one, other) || crate::model::type_matches(other, one)",
        "crate::model::type_matches(one, other)",
    ),
    (
        "policy/search",
        "crate::model::type_matches(one, other) || crate::model::type_matches(other, one)",
        "crate::model::type_matches(other, one)",
    ),
    (
        "policy/search",
        "policy.files_out.iter().enumerate().skip(i + 1) {",
        "policy.files_out.iter().enumerate().skip(i + 2) {",
    ),
    (
        "policy/search",
        '"allow.file_out[{k}]: lets out unheld what allow.file_out[{i}] holds',
        '"allow.file_out[{i}]: lets out unheld what allow.file_out[{k}] holds',
    ),
    # The hold.
    (
        "kernel/files",
        "        if self.policy.files_out[rule].hold {\n            let hold",
        "        if false {\n            let hold",
    ),
    (
        "kernel/files",
        "        if self.policy.files_out[rule].hold {\n            let hold",
        "        if !self.policy.files_out[rule].hold {\n            let hold",
    ),
    (
        "kernel/files",
        '            event["hold"] = json!(hold);\n            self.record(j::FILE_OUT_HELD',
        '            event["hold"] = json!(hold + 1);\n            self.record(j::FILE_OUT_HELD',
    ),
    (
        "kernel/files",
        "            self.record(j::FILE_OUT_HELD, event)?;\n",
        "            let _ = self.record(j::FILE_OUT_HELD, event);\n",
    ),
    (
        "kernel/files",
        "            self.record(j::FILE_OUT_HELD, event)?;\n            self.run.next_id += 1;\n",
        "            self.run.next_id += 1;\n            self.record(j::FILE_OUT_HELD, event)?;\n",
    ),
    (
        "kernel/files",
        "            self.record(j::FILE_OUT_HELD, event)?;\n            self.run.next_id += 1;\n",
        "            self.record(j::FILE_OUT_HELD, event)?;\n",
    ),
    (
        "kernel/files",
        "            self.run.leaving.insert(hold, thing);\n            return Ok(Left::Held(hold));",
        "            return Ok(Left::Held(hold));",
    ),
    (
        "kernel/files",
        "            self.run.leaving.insert(hold, thing);\n",
        "            self.write_out(&thing, None, &[])?;\n            self.run.leaving.insert(hold, thing);\n",
    ),
    (
        "kernel/files",
        "            labels: self.run.taint[i].iter().cloned().collect(),\n            rule,",
        "            labels: Vec::new(),\n            rule,",
    ),
    # What would be held is not made ready.
    (
        "kernel/files",
        ".is_some_and(|rule| !self.policy.files_out[rule].hold)",
        ".is_some_and(|rule| self.policy.files_out[rule].hold)",
    ),
    # The answer.
    (
        "kernel/files",
        "        self.serving()?;\n        Self::operator(&[operator])?;\n        let Some(thing) = self.run.leaving",
        "        Self::operator(&[operator])?;\n        let Some(thing) = self.run.leaving",
    ),
    (
        "kernel/files",
        "        self.write_out(&thing, Some((hold, operator)), &[])?;\n        self.run.leaving.remove(&hold);",
        "        self.write_out(&thing, Some((hold, operator)), &[])?;",
    ),
    (
        "kernel/files",
        "        self.write_out(&thing, Some((hold, operator)), &[])?;\n        self.run.leaving.remove(&hold);",
        "        self.run.leaving.remove(&hold);\n        self.write_out(&thing, Some((hold, operator)), &[])?;",
    ),
    (
        "kernel/files",
        "        self.write_out(&thing, Some((hold, operator)), &[])?;\n",
        "        self.write_out(&thing, None, &[])?;\n",
    ),
    (
        "kernel/files",
        '            json!({"hold": hold, "operator": operator, "reason": "operator"}),\n        )?;\n        self.run.leaving.remove(&hold);',
        '            json!({"hold": hold, "operator": operator, "reason": "operator"}),\n        )?;',
    ),
    (
        "kernel/files",
        '            j::FILE_OUT_REJECTED,\n            json!({"hold": hold, "operator": operator, "reason": "operator"}),\n        )?;\n        self.run.leaving.remove(&hold);',
        '            j::FILE_OUT_REJECTED,\n            json!({"hold": hold, "operator": operator, "reason": "operator"}),\n        )\n        .ok();\n        self.run.leaving.remove(&hold);',
    ),
    (
        "kernel/files",
        '            if off.is_empty() {\n                self.record(\n                    j::FILE_OUT_RELEASED,\n                    json!({"hold": hold, "operator": operator}),\n                )?;\n            } else {',
        "            if off.is_empty() {\n            } else {",
    ),
    (
        "kernel/files",
        '                self.record(\n                    j::FILE_OUT_VOUCHED,\n                    json!({"hold": hold, "operator": operator, "labels": off}),\n                )?;\n',
        "",
    ),
    (
        "kernel/files",
        '        event["as"] = json!(written);\n        self.record(j::THING_LEFT, event)?;',
        '        event["as"] = json!(name);\n        self.record(j::THING_LEFT, event)?;',
    ),
    (
        "kernel",
        "        if self.run.leaving.contains_key(&hold) {\n            return self.let_leave(hold, operator);\n        }\n",
        "",
    ),
    (
        "kernel",
        "        if self.run.leaving.contains_key(&hold) {\n            return self.keep_back(hold, operator);\n        }\n",
        "",
    ),
    (
        "kernel",
        "            return self.keep_back(hold, operator);",
        "            return self.let_leave(hold, operator);",
    ),
    (
        "kernel",
        "            return self.let_leave(hold, operator);",
        "            return self.keep_back(hold, operator);",
    ),
    # What waits is kept; an answer is by one who is named; one that cannot be carried out ends no run.
    ("kernel/things", "            || (self.run.leaving.values()).any(|thing| thing.digest == digest)\n", ""),
    (
        "kernel/things",
        "(self.run.leaving.values()).any(|thing| thing.digest == digest)",
        "(self.run.leaving.values()).any(|thing| thing.digest != digest)",
    ),
    (
        "kernel/files",
        "        self.serving()?;\n        Self::operator(&[operator])?;\n        let Some(thing) = self.run.leaving",
        "        self.serving()?;\n        let Some(thing) = self.run.leaving",
    ),
    (
        "kernel/files",
        "        let written = match (self.journal.leave(actor, digest, name), released) {",
        "        let written = match (self.journal.leave(actor, digest, name), None::<(i64, &str)>) {",
    ),
    (
        "kernel/files",
        "                )?;\n                self.run.leaving.remove(&hold);\n                return Err(Error::Script(format!(",
        "                )?;\n                return Err(Error::Script(format!(",
    ),
    (
        "kernel/files",
        '                let reason = "could not be written out";\n                self.record(\n                    j::FILE_OUT_REJECTED,\n                    json!({"hold": hold, "operator": operator, "reason": reason}),\n                )?;\n',
        '                let reason = "could not be written out";\n',
    ),
    (
        "policy/search",
        "if same && first.hold && !later.hold && later.max_bytes > first.max_bytes {",
        "if same && first.hold && !later.hold && later.max_bytes >= first.max_bytes {",
    ),
    (
        "policy/search",
        "if same && first.hold && !later.hold && later.max_bytes > first.max_bytes {",
        "if same && !later.hold && later.max_bytes > first.max_bytes {",
    ),
    (
        "policy/search",
        "if same && first.hold && !later.hold && later.max_bytes > first.max_bytes {",
        "if same && first.hold && later.max_bytes > first.max_bytes {",
    ),
    (
        "policy/search",
        "if same && first.hold && !later.hold && later.max_bytes > first.max_bytes {",
        "if first.hold && !later.hold && later.max_bytes > first.max_bytes {",
    ),
    (
        "policy/search",
        '"allow.file_out[{k}]: lets out unheld, when it is made larger, what allow.file_out[{i}] holds"',
        '"allow.file_out[{i}]: lets out unheld, when it is made larger, what allow.file_out[{k}] holds"',
    ),
    # What the actor is told, and what is shown.
    (
        "wire",
        'crate::kernel::files::Left::Held(hold) => json!({"held": hold}),',
        'crate::kernel::files::Left::Held(hold) => json!({"as": hold}),',
    ),
    (
        "wire",
        'crate::kernel::files::Left::Held(hold) => json!({"held": hold}),',
        'crate::kernel::files::Left::Held(hold) => json!({"held": hold + 1}),',
    ),
    ("held", "            .chain(kernel.leaving().into_iter().map(|(hold, _)| hold))\n", ""),
    (
        "held",
        "        for (hold, thing) in broker.kernel().leaving() {\n            if !self.shown.contains_key(&hold) {",
        "        for (hold, thing) in broker.kernel().leaving() {\n            if self.shown.contains_key(&hold) {",
    ),
    (
        "held",
        "                let at = broker.thing_at(&thing.digest);",
        "                let at: Option<PathBuf> = None;",
    ),
    (
        "held",
        "new.push((hold, shown, thing.digest.clone(), told + &vouchable(&may)));",
        'new.push((hold, shown, String::from("00000000"), told + &vouchable(&may)));',
    ),
    (
        "held",
        "        said(&thing.name),\n        said(&thing.actor),",
        "        said(&thing.actor),\n        said(&thing.name),",
    ),
    (
        "held",
        "        thing.size,\n        said(&thing.labels),",
        "        thing.size + 1,\n        said(&thing.labels),",
    ),
    (
        "held",
        "        said(&thing.labels),\n        may_line(may),\n        said(&thing.digest),",
        "        said(&thing.digest),\n        may_line(may),\n        said(&thing.labels),",
    ),
    (
        "broker",
        "    pub fn thing_at(&self, digest: &str) -> Option<std::path::PathBuf> {\n        self.things.as_ref().map(|things| things.kept_at(digest))",
        '    pub fn thing_at(&self, digest: &str) -> Option<std::path::PathBuf> {\n        self.things.as_ref().map(|things| things.kept_at(digest).join("x"))',
    ),
]
