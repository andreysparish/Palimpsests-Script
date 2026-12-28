"""Deliberate faults for `tools/faults.py`: an operator vouching for what is held."""

# (file in kernel/src; the right text; the wrong text)
VOUCH = [
    # The rule.
    ("policy", "            vouch: vouched(rule, hold, &place)?,\n        });\n        ensure_labelled", None),
    ("policy", "    if !vouch.is_empty() && !hold {\n", "    if !vouch.is_empty() && hold {\n"),
    ("policy", "    if !vouch.is_empty() && !hold {\n", "    if vouch.is_empty() && !hold {\n"),
    ("policy", "    if !vouch.is_empty() && !hold {\n", "    if false {\n"),
    (
        "policy",
        '    let vouch = labels(rule, "vouch", true, place)?;',
        '    let vouch = labels(rule, "vouch", false, place)?;',
    ),
    (
        "policy",
        '    let vouch = labels(rule, "vouch", true, place)?;',
        '    let vouch = labels(rule, "not_with", true, place)?;',
    ),
    ("policy", '            rules["vouch"] = json!({"messages": messages, "files_out": files_out});\n', ""),
    (
        "policy",
        '            rules["vouch"] = json!({"messages": messages, "files_out": files_out});',
        '            rules["vouch"] = json!({"messages": files_out, "files_out": messages});',
    ),
    (
        "policy",
        '        if !(messages.is_empty() && files_out.is_empty()) {\n            rules["vouch"]',
        '        if !(messages.is_empty() || files_out.is_empty()) {\n            rules["vouch"]',
    ),
    (
        "policy",
        '        if !(messages.is_empty() && files_out.is_empty()) {\n            rules["vouch"]',
        '        if !messages.is_empty() {\n            rules["vouch"]',
    ),
    (
        "policy",
        '        if !(messages.is_empty() && files_out.is_empty()) {\n            rules["vouch"]',
        '        if true {\n            rules["vouch"]',
    ),
    (
        "policy",
        "        let files_out = said(self.files_out.iter().map(|r| &r.vouch).collect());",
        "        let files_out = said(self.files_out.iter().map(|r| &r.not_with).collect());",
    ),
    (
        "policy",
        "        let messages = said(self.messages.iter().map(|r| &r.vouch).collect());",
        "        let messages = said(self.messages.iter().map(|r| &r.not_with).collect());",
    ),
    # What is from outside is not vouched away; a mark nothing is marked with is found.
    (
        "policy",
        "    if let Some(pattern) = vouch.iter().find(outside) {\n",
        "    if let Some(pattern) = vouch.iter().find(outside).filter(|_| false) {\n",
    ),
    (
        "policy",
        "        Some(begins) => own.starts_with(begins) || begins.starts_with(own),",
        "        Some(begins) => begins.starts_with(own),",
    ),
    (
        "policy",
        "        Some(begins) => own.starts_with(begins) || begins.starts_with(own),",
        "        Some(begins) => own.starts_with(begins),",
    ),
    (
        "policy",
        "        None => pattern.starts_with(own),\n    };\n    if let Some(pattern) = vouch",
        "        None => false,\n    };\n    if let Some(pattern) = vouch",
    ),
    (
        "policy",
        "        None => pattern.starts_with(own),\n    };\n    if let Some(pattern) = vouch",
        "        None => pattern.as_str() == own,\n    };\n    if let Some(pattern) = vouch",
    ),
    (
        "policy",
        "            (policy.files_out.iter().map(|r| &r.vouch).enumerate())\n",
        "            (policy.files_out.iter().map(|r| &r.not_with).enumerate())\n",
    ),
    (
        "policy",
        "            (policy.messages.iter().map(|r| &r.vouch).enumerate())\n",
        "            (policy.messages.iter().map(|r| &r.not_with).enumerate())\n",
    ),
    # A message that names things; and what is looked at first.
    ("kernel/labels", "        if names {\n            let by", "        if false {\n            let by"),
    (
        "kernel/labels",
        "            .is_some_and(|held| !self.things_of(&held.message).is_empty());",
        "            .is_some_and(|held| self.things_of(&held.message).is_empty());",
    ),
    (
        "kernel/labels",
        '            return Err(self.deny(&by, "vouch", reason, json!({"hold": hold})));',
        "            return Err(Error::Script(reason.into()));",
    ),
    (
        "kernel/labels",
        "        if !wrong.is_empty() {\n            let by",
        "        if thing.is_none() {\n            self.held_for(hold, operator)?;\n        }\n        if !wrong.is_empty() {\n            let by",
    ),
    # The call.
    ("kernel/labels", "        self.serving()?;\n        let texts: Vec<&str>", "        let texts: Vec<&str>"),
    (
        "kernel/labels",
        "        Self::operator(&[operator])?;\n        Self::operator(&texts)?;\n",
        "        Self::operator(&texts)?;\n",
    ),
    (
        "kernel/labels",
        "        Self::operator(&[operator])?;\n        Self::operator(&texts)?;\n",
        "        Self::operator(&[operator])?;\n",
    ),
    ("kernel/labels", "        named.dedup();\n", ""),
    ("kernel/labels", "        named.sort();\n", ""),
    (
        "kernel/labels",
        "        if named.is_empty() || named.len() != off.len() {",
        "        if named.len() != off.len() {",
    ),
    ("kernel/labels", "        if named.is_empty() || named.len() != off.len() {", "        if named.is_empty() {"),
    (
        "kernel/labels",
        "            (carried, self.policy.files_out[rule].vouch.clone())",
        "            (carried, self.policy.files_out[rule].not_with.clone())",
    ),
    (
        "kernel/labels",
        "            (carried, self.policy.messages[held.rule].vouch.clone())",
        "            (carried, self.policy.messages[held.rule].not_with.clone())",
    ),
    (
        "kernel/labels",
        "                !carried.contains(label) || !may.iter().any(|pattern| label_matches(pattern, label))",
        "                !may.iter().any(|pattern| label_matches(pattern, label))",
    ),
    (
        "kernel/labels",
        "                !carried.contains(label) || !may.iter().any(|pattern| label_matches(pattern, label))",
        "                !carried.contains(label)",
    ),
    (
        "kernel/labels",
        "                !carried.contains(label) || !may.iter().any(|pattern| label_matches(pattern, label))",
        "                !carried.contains(label) && !may.iter().any(|pattern| label_matches(pattern, label))",
    ),
    (
        "kernel/labels",
        "                !carried.contains(label) || !may.iter().any(|pattern| label_matches(pattern, label))",
        "                !carried.contains(label) || !may.iter().all(|pattern| label_matches(pattern, label))",
    ),
    (
        "kernel/labels",
        "        if !wrong.is_empty() {\n            let by",
        "        if wrong.len() > 1 {\n            let by",
    ),
    ("kernel/labels", "        if !wrong.is_empty() {\n            let by", "        if false {\n            let by"),
    (
        "kernel/labels",
        '            return Err(self.deny(&by, "vouch", reason, about));',
        "            return Err(Error::Script(reason.into()));",
    ),
    (
        "kernel/labels",
        '            let about = json!({"hold": hold, "labels": wrong});',
        '            let about = json!({"hold": hold, "labels": named});',
    ),
    (
        "kernel/labels",
        '            let by = format!("operator:{operator}");\n            let about',
        "            let by = operator.to_string();\n            let about",
    ),
    (
        "kernel/labels",
        "        if thing.is_some() {\n            return self.let_leave_vouched(hold, operator, &named);\n        }\n",
        "",
    ),
    (
        "kernel/labels",
        "            return self.let_leave_vouched(hold, operator, &named);",
        "            return self.let_leave(hold, operator);",
    ),
    (
        "kernel/labels",
        "            return self.let_leave_vouched(hold, operator, &named);",
        "            return self.let_leave_vouched(hold, operator, off);",
    ),
    (
        "kernel/labels",
        '            json!({"hold": hold, "operator": operator, "labels": named}),\n        )?;\n        if let Some(mut held)',
        '            json!({"hold": hold, "operator": operator, "labels": off}),\n        )?;\n        if let Some(mut held)',
    ),
    (
        "kernel/labels",
        "        self.record(\n            j::MESSAGE_VOUCHED,",
        "        self.record(\n            j::MESSAGE_RELEASED,",
    ),
    (
        "kernel/labels",
        '            json!({"hold": hold, "operator": operator, "labels": named}),\n        )?;\n        if let Some(mut held)',
        '            json!({"hold": hold, "operator": operator, "labels": named}),\n        )\n        .ok();\n        if let Some(mut held)',
    ),
    ("kernel/labels", "            held.message.labels.retain(|label| !named.contains(label));\n", ""),
    (
        "kernel/labels",
        "            held.message.labels.retain(|label| !named.contains(label));",
        "            held.message.labels.retain(|label| named.contains(label));",
    ),
    (
        "kernel/labels",
        "            held.message.labels.retain(|label| !named.contains(label));",
        "            held.message.labels.clear();",
    ),
    (
        "kernel/labels",
        "            self.run.queues[to].push_back(held.message);\n        }\n        Ok(())\n    }\n\n    /// The rule that lets",
        "            self.run.queues[to].push_front(held.message);\n        }\n        Ok(())\n    }\n\n    /// The rule that lets",
    ),
    # A thing let go with marks taken off.
    ("kernel/files", "        thing.labels.retain(|label| !off.contains(label));\n", ""),
    (
        "kernel/files",
        "        thing.labels.retain(|label| !off.contains(label));",
        "        thing.labels.retain(|label| off.contains(label));",
    ),
    (
        "kernel/files",
        "        self.write_out(&thing, Some((hold, operator)), off)?;\n        self.run.leaving.remove(&hold);",
        "        self.write_out(&thing, Some((hold, operator)), &[])?;\n        self.run.leaving.remove(&hold);",
    ),
    (
        "kernel/files",
        "        self.write_out(&thing, Some((hold, operator)), off)?;\n        self.run.leaving.remove(&hold);",
        "        self.write_out(&thing, Some((hold, operator)), off)?;",
    ),
    (
        "kernel/files",
        "            if off.is_empty() {\n                self.record(\n                    j::FILE_OUT_RELEASED,",
        "            if !off.is_empty() {\n                self.record(\n                    j::FILE_OUT_RELEASED,",
    ),
    (
        "kernel/files",
        "            if off.is_empty() {\n                self.record(\n                    j::FILE_OUT_RELEASED,",
        "            if true {\n                self.record(\n                    j::FILE_OUT_RELEASED,",
    ),
    (
        "kernel/files",
        '                    json!({"hold": hold, "operator": operator, "labels": off}),',
        '                    json!({"hold": hold, "operator": operator, "labels": thing.labels}),',
    ),
    # The script's call.
    (
        "script",
        '        "vouch" => (&[("hold", Id), ("operator", Text), ("labels", Texts)], &[]),',
        '        "vouch" => (&[("hold", Id), ("operator", Text), ("labels", Any)], &[]),',
    ),
    # What the run shows, and the answer it takes.
    (
        "held",
        "    let Once(said) = serde_json::from_str(&text_in(bytes)?).ok()?;\n    let said",
        "    let Once(said) = serde_json::from_slice(bytes).ok()?;\n    let said",
    ),
    (
        "held",
        "    let Once(said) = serde_json::from_str(&text_in(bytes)?).ok()?;\n    let said",
        "    let said: serde_json::Value = serde_json::from_str(&text_in(bytes)?).ok()?;\n    let said",
    ),
    (
        "kernel/labels",
        "        let lets = |label: &String| may.iter().any(|pattern| label_matches(pattern, label));\n        carried.into_iter().filter(lets).collect()",
        "        carried",
    ),
    (
        "kernel/labels",
        "        let Some((carried, may)) = thing.or(message) else {\n            return Vec::new();",
        "        let Some((carried, may)) = message else {\n            return Vec::new();",
    ),
    (
        "kernel/labels",
        "        let Some((carried, may)) = thing.or(message) else {\n            return Vec::new();",
        "        let Some((carried, may)) = thing else {\n            return Vec::new();",
    ),
    (
        "held",
        '    if may.is_empty() {\n        return String::new();\n    }\n    format!("  \\"may_vouch\\"',
        '    format!("  \\"may_vouch\\"',
    ),
    (
        "held",
        '        serde_json::Value::Object(said) if said.len() == 2 => said,\n        _ => return None,\n    };\n    let name = said.get("as")?.as_str()?.to_string();\n    let off',
        '        serde_json::Value::Object(said) => said,\n        _ => return None,\n    };\n    let name = said.get("as")?.as_str()?.to_string();\n    let off',
    ),
    (
        "held",
        "    off.filter(|off| is_operator_name(&name) && !off.is_empty())",
        "    off.filter(|off| is_operator_name(&name))",
    ),
    (
        "held",
        "    off.filter(|off| is_operator_name(&name) && !off.is_empty())",
        "    off.filter(|off| !off.is_empty())",
    ),
    (
        "held",
        "        .map(|label| label.as_str().map(str::to_string))\n        .collect();",
        "        .filter_map(|label| label.as_str().map(str::to_string))\n        .map(Some)\n        .collect();",
    ),
    (
        "held",
        "        let (name, off) = self.said_in(file, VOUCH_AT_MOST, vouched_in, wanting, say)?;",
        "        let (name, off) = self.said_in(file, 8, vouched_in, wanting, say)?;",
    ),
    ("held", "        let done = broker.vouch(hold, &name, &off);", "        let done = broker.approve(hold, &name);"),
    ("held", '            } else if how == "vouch" {', '            } else if how == "vouched" {'),
    (
        "held",
        '        if said.is_none() {\n            let text = format!("held: {file} {wanting}: left as it is");',
        '        if said.is_some() {\n            let text = format!("held: {file} {wanting}: left as it is");',
    ),
    (
        "held",
        "                let may = broker.kernel().may_vouch(hold);\n                let told = told + &vouchable(&may);",
        "                let may: Vec<String> = Vec::new();\n                let told = told + &vouchable(&may);",
    ),
    (
        "held",
        "                let may = broker.kernel().may_vouch(hold);\n                let shown = shown_out",
        "                let may: Vec<String> = Vec::new();\n                let shown = shown_out",
    ),
    (
        "broker",
        "            Some(off) => self.kernel.vouch(hold, operator, off),",
        "            Some(_) => self.kernel.approve(hold, operator),",
    ),
    ("broker", "        self.let_go(hold, operator, Some(off))", "        self.let_go(hold, operator, None)"),
]
VOUCH = [(file, right, wrong) for file, right, wrong in VOUCH if wrong is not None]
