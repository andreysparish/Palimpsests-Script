"""Deliberate faults for `tools/faults.py`: what an actor asks of the run's knowledge, and what it is answered."""

# (file in kernel/src; the right text; the wrong text)
SEARCH = [
    # The rule.
    (
        "policy/search",
        "    (1..=MAX_COLLECTION).contains(&name.len())",
        "    (1..=MAX_COLLECTION + 1).contains(&name.len())",
    ),
    ("policy/search", "        && name.bytes().next().is_some_and(plain)\n", ""),
    ("policy/search", "        && name.bytes().last().is_some_and(plain)\n", ""),
    ("policy/search", '        && !name.contains("..")\n', ""),
    ("policy/search", "        && is_file_name(name)\n", ""),
    ("policy/search", "            || !labelled(rule)\n", ""),
    (
        "policy/search",
        "|b: u8| b.is_ascii_lowercase() || b.is_ascii_digit()",
        "|b: u8| b.is_ascii_alphabetic() || b.is_ascii_digit()",
    ),
    (
        "policy/search",
        "plain(b) || matches!(b, b'.' | b'_' | b'-')",
        "plain(b) || matches!(b, b'.' | b'_' | b'-' | b'~')",
    ),
    (
        "policy/search",
        "        if !is_collection(collection) {\n            return Err(bad(",
        "        if false {\n            return Err(bad(",
    ),
    ("policy/search", "            None => PASSAGES,", "            None => MAX_PASSAGES,"),
    (
        "policy/search",
        "                .filter(|most| (1..=MAX_PASSAGES).contains(most))",
        "                .filter(|most| (0..=MAX_PASSAGES).contains(most))",
    ),
    (
        "policy/search",
        "                .filter(|most| (1..=MAX_PASSAGES).contains(most))",
        "                .filter(|most| (1..=MAX_PASSAGES + 1).contains(most))",
    ),
    (
        "policy/search",
        '            labels: labels(rule, "labels", false, &place)?,',
        '            labels: labels(rule, "labels", true, &place)?,',
    ),
    (
        "policy/search",
        '            returns_untrusted: flag(rule, "returns_untrusted", true, &place)?,',
        '            returns_untrusted: flag(rule, "returns_untrusted", false, &place)?,',
    ),
    (
        "policy/search",
        '                "returns_untrusted",\n                "max_passages",\n            ],',
        '                "returns_untrusted",\n                "max_passages",\n                "not_with",\n            ],',
    ),
    # The digest has all a rule says.
    (
        "policy/search",
        "            r.labels,\n            r.returns_untrusted,\n            r.max_passages\n",
        "            r.labels,\n            r.returns_untrusted\n",
    ),
    ("policy/search", "            r.labels,\n            r.returns_untrusted,\n", "            r.labels,\n"),
    ("policy/search", "            r.collection,\n            r.labels,\n", "            r.collection,\n"),
    (
        "policy",
        '        if !self.searches.is_empty() {\n            rules["searches"] = search::digested(&self.searches);\n        }\n',
        "",
    ),
    ("policy", "        if !self.searches.is_empty() {", "        if true {"),
    # The check.
    ("policy/search", "            if !actors.contains_key(id.as_str()) {", "            if false {"),
    (
        "policy/search",
        "first.collection == rule.collection && rule.actors.is_subset(&first.actors)",
        "first.collection == rule.collection",
    ),
    (
        "policy/search",
        "first.collection == rule.collection && rule.actors.is_subset(&first.actors)",
        "rule.actors.is_subset(&first.actors)",
    ),
    (
        "policy/search",
        "first.collection == rule.collection && rule.actors.is_subset(&first.actors)",
        "first.collection == rule.collection && first.actors.is_subset(&rule.actors)",
    ),
    ("policy", "        .chain(policy.searches.iter().flat_map(|r| r.labels.iter()))\n", ""),
    ("policy", "    search::check(policy, &actors, &mut found);\n", ""),
    (
        "policy/search",
        "            .position(|r| r.actors.contains(actor) && r.collection == collection)",
        "            .position(|r| r.collection == collection)",
    ),
    (
        "policy/search",
        "            .position(|r| r.actors.contains(actor) && r.collection == collection)",
        "            .position(|r| r.actors.contains(actor))",
    ),
    (
        "policy/search",
        "            .position(|r| r.actors.contains(actor) && r.collection == collection)",
        "            .rposition(|r| r.actors.contains(actor) && r.collection == collection)",
    ),
    ("policy", '    "files_out",\n    "searches",\n];', '    "files_out",\n    "search",\n];'),
    # The question.
    ("kernel/search", '        self.spend(i, "searches")?;\n', ""),
    ("kernel/search", '        self.spend(i, "searches")?;', '        self.spend(i, "tool_calls")?;'),
    (
        "kernel/search",
        '            &[("collection", collection), ("query", query)],',
        '            &[("collection", collection)],',
    ),
    ("kernel/search", "        if !is_collection(collection) {", "        if false {"),
    (
        "kernel/search",
        "        let labels: BTreeSet<String> = rule.labels.iter().cloned().chain(own).collect();",
        "        let labels: BTreeSet<String> = rule.labels.iter().cloned().chain(own.filter(|_| false)).collect();",
    ),
    ("kernel/search", 'format!("{UNTRUSTED_PREFIX}search:{}", rule.collection)', 'format!("{UNTRUSTED_PREFIX}search")'),
    (
        "kernel/search",
        "        let labels: BTreeSet<String> = rule.labels.iter().cloned().chain(own).collect();",
        "        let labels: BTreeSet<String> = own.into_iter().collect();",
    ),
    ("kernel/search", "        self.run.taint[i].extend(labels);\n", ""),
    (
        "kernel/search",
        "        self.run.next_id += 1;\n        self.run.asks.insert(ask, OpenAsk { actor: i, rule });",
        "        self.run.asks.insert(ask, OpenAsk { actor: i, rule });",
    ),
    (
        "kernel/search",
        '        let asked = json!({"query": query});',
        '        let asked = json!({"query": collection});',
    ),
    ("kernel/search", "        self.keep(&digest, asked)?;\n", ""),
    # The answer.
    ("kernel/search", "        if !self.deliverable(i) {", "        if false {"),
    (
        "kernel/search",
        "            self.run.asks.remove(&ask);\n            // Said apart from",
        "            // Said apart from",
    ),
    (
        "kernel/search",
        "            .filter(|found| found.len() as i64 <= most && found.iter().all(is_passage));",
        "            .filter(|found| found.iter().all(is_passage));",
    ),
    (
        "kernel/search",
        "            .filter(|found| found.len() as i64 <= most && found.iter().all(is_passage));",
        "            .filter(|found| (found.len() as i64) < most && found.iter().all(is_passage));",
    ),
    (
        "kernel/search",
        "            .filter(|found| found.len() as i64 <= most && found.iter().all(is_passage));",
        "            .filter(|found| found.len() as i64 <= most);",
    ),
    ("kernel/search", "    passage.len() == 3\n", "    passage.len() >= 3\n"),
    ("kernel/search", "            .is_some_and(is_digest)", "            .is_some()"),
    ("kernel/search", "            .is_some_and(|at| at >= 0)", "            .is_some()"),
    ("kernel/search", "            .is_some_and(|at| at >= 0)", "            .is_some_and(|at| at > 0)"),
    (
        "kernel/search",
        "            .is_some_and(|text| text.chars().count() <= MAX_PASSAGE)",
        "            .is_some_and(|text| text.len() <= MAX_PASSAGE)",
    ),
    (
        "kernel/search",
        "            .is_some_and(|text| text.chars().count() <= MAX_PASSAGE)",
        "            .is_some_and(|text| text.chars().count() < MAX_PASSAGE)",
    ),
    ("kernel/search", "            .is_some_and(|text| text.chars().count() <= MAX_PASSAGE)", "            .is_some()"),
    ("kernel/search", "        self.keep(&digest, passages.clone())?;\n", ""),
    (
        "kernel/search",
        '                "labels": self.search_labels(rule),',
        '                "labels": Vec::<String>::new(),',
    ),
    (
        "kernel/search",
        '                "passages": found.len(),\n                "labels": self.search_labels(rule),\n            }),\n        )?;\n        self.run.asks.remove(&ask);',
        '                "passages": found.len(),\n                "labels": self.search_labels(rule),\n            }),\n        )?;',
    ),
    ("kernel/search", "        let docs: BTreeSet<&str> = found", "        let docs: Vec<&str> = found"),
    ("kernel/search", "        Self::operator(&[reason])?;\n", ""),
    (
        "kernel/search",
        '            json!({"actor": self.actors[i].id, "ask": ask, "reason": reason}),\n        )?;\n        self.run.asks.remove(&ask);\n        Ok(())\n    }\n}',
        '            json!({"actor": self.actors[i].id, "ask": ask, "reason": reason}),\n        )?;\n        Ok(())\n    }\n}',
    ),
    # What a failing journal leaves, and the order things are looked at in.
    (
        "kernel/search",
        "        self.run.next_id += 1;\n        self.run.asks.insert(ask, OpenAsk { actor: i, rule });\n        self.run.taint[i].extend(labels);\n        Ok(ask)",
        "        Ok(ask)",
    ),
    (
        "kernel/search",
        "            return Err(Error::ActorNotRunning(format!(",
        "            return Err(Error::Script(format!(",
    ),
    ("kernel/search", "        Ok(digest)\n", "        Ok(String::new())\n"),
    (
        "kernel/search",
        '            &[("collection", collection), ("query", query)],',
        '            &[("query", query), ("collection", collection)],',
    ),
    (
        "kernel/search",
        "        let (i, _) = self.asked(ask)?;\n        Self::operator(&[reason])?;",
        "        Self::operator(&[reason])?;\n        let (i, _) = self.asked(ask)?;",
    ),
    ("kernel/search", "        labels.into_iter().collect()", "        labels.into_iter().rev().collect()"),
    (
        "kernel/search",
        '        self.spend(i, "searches")?;\n        self.texts(\n            actor,\n            "search",\n            &[("collection", collection), ("query", query)],\n        )?;',
        '        self.texts(\n            actor,\n            "search",\n            &[("collection", collection), ("query", query)],\n        )?;\n        self.spend(i, "searches")?;',
    ),
    (
        "kernel/search",
        "        self.keep(&digest, asked)?;\n        self.record(",
        "        self.run.asks.insert(ask, OpenAsk { actor: i, rule });\n        self.keep(&digest, asked)?;\n        self.record(",
    ),
    (
        "kernel/search",
        "        self.keep(&digest, asked)?;\n        self.record(",
        "        self.run.taint[i].extend(labels.clone());\n        self.keep(&digest, asked)?;\n        self.record(",
    ),
    (
        "kernel/search",
        "        self.keep(&digest, passages.clone())?;\n        self.record(",
        "        self.run.asks.remove(&ask);\n        self.keep(&digest, passages.clone())?;\n        self.record(",
    ),
    (
        "kernel/search",
        "        Self::operator(&[reason])?;\n        self.record(",
        "        Self::operator(&[reason])?;\n        self.run.asks.remove(&ask);\n        self.record(",
    ),
    (
        "kernel/search",
        '            let reason = format!("actor is {}", self.state(i).name());\n            self.record(',
        '            let reason = format!("actor is {}", self.state(i).name());\n            self.run.asks.remove(&ask);\n            self.record(',
    ),
]
