"""Deliberate faults for `tools/faults.py`: what an actor asks of a source of records outside the run."""

# (file in kernel/src; the right text; the wrong text)
QUERY = [
    # The rule.
    (
        "policy/query",
        "    (1..=MAX_QUERY_NAME).contains(&name.len())",
        "    (1..=MAX_QUERY_NAME + 1).contains(&name.len())",
    ),
    (
        "policy/query",
        "            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')",
        "            .all(|b| b.is_ascii_alphabetic() || b.is_ascii_digit() || b == b'_')",
    ),
    (
        "policy/query",
        "        && name.bytes().next().is_some_and(|b| b.is_ascii_lowercase())",
        "        && name.bytes().next().is_some()",
    ),
    (
        "policy/query",
        "    (1..=MAX_SQL).contains(&sql.chars().count())",
        "    (0..=MAX_SQL).contains(&sql.chars().count())",
    ),
    (
        "policy/query",
        "    (1..=MAX_SQL).contains(&sql.chars().count())",
        "    (1..=MAX_SQL + 1).contains(&sql.chars().count())",
    ),
    ("policy/query", "    (1..=MAX_SQL).contains(&sql.chars().count())", "    (1..=MAX_SQL).contains(&sql.len())"),
    ("policy/query", "        [Kind::Text, Kind::Integer, Kind::Boolean]", "        [Kind::Text, Kind::Integer]"),
    (
        "policy/query",
        "        Some(Value::Object(table)) if table.len() <= MAX_PARAMS => {",
        "        Some(Value::Object(table)) => {",
    ),
    (
        "policy/query",
        "                if !is_query_name(name) {\n                    return Err(wrong());",
        "                if false {\n                    return Err(wrong());",
    ),
    (
        "policy/query",
        "        if !is_collection(source) {\n            return Err(bad(",
        "        if false {\n            return Err(bad(",
    ),
    (
        "policy/query",
        "                .any(|key| rule.contains_key(*key))",
        "                .all(|key| rule.contains_key(*key))",
    ),
    ("policy/query", "            None => ROWS,", "            None => MAX_ROWS,"),
    (
        "policy/query",
        "                .filter(|most| (1..=MAX_ROWS).contains(most))",
        "                .filter(|most| (0..=MAX_ROWS).contains(most))",
    ),
    (
        "policy/query",
        "                .filter(|most| (1..=MAX_ROWS).contains(most))",
        "                .filter(|most| (1..=MAX_ROWS + 1).contains(most))",
    ),
    (
        "policy/query",
        '            returns_untrusted: flag(rule, "returns_untrusted", true, &place)?,',
        '            returns_untrusted: flag(rule, "returns_untrusted", false, &place)?,',
    ),
    # What of a rule is in the policy's digest.
    ("policy/query", "            json!([query.name, query.sql, params])", "            json!([query.name, params])"),
    (
        "policy/query",
        "                .map(|(name, kind)| json!([name, kind.word()]))",
        "                .map(|(name, _)| json!([name]))",
    ),
    (
        "policy/query",
        "            r.returns_untrusted,\n            r.max_rows,\n",
        "            r.returns_untrusted,\n",
    ),
    ("policy/query", "            query,\n            r.labels,\n", "            query,\n"),
    # What is wrong with the rules before a run.
    ("policy/query", "            || !labelled(rule)\n", ""),
    ("policy/query", "            || !rule.query.as_ref().is_none_or(asked)\n", ""),
    ("policy/query", "                && name(first) == name(rule)\n", ""),
    ("policy/query", "                && rule.actors.is_subset(&first.actors)\n", ""),
    # Which rule decides.
    ("policy/query", "            && self.source == source\n", ""),
    (
        "policy/query",
        "            && self.query.as_ref().map(|query| query.name.as_str()) == name\n",
        "",
    ),
    ("policy", '            rules["queries"] = query::digested(&self.queries);', ""),
    ("policy", "    query::check(policy, &actors, &mut found);", ""),
    ("policy", "        .chain(policy.queries.iter().flat_map(|r| r.labels.iter()))\n", ""),
    ("policy", '    "searches",\n    "queries",\n];', '    "searches",\n    "query",\n];'),
    # Asking.
    (
        "kernel/query",
        '        self.spend(i, "queries")?;\n        self.texts(actor, "query", &[("source", source), ("query", name)])?;',
        '        self.texts(actor, "query", &[("source", source), ("query", name)])?;',
    ),
    (
        "kernel/query",
        '        self.spend(i, "queries")?;\n        self.texts(actor, "query", &[("source", source)])?;',
        '        self.texts(actor, "query", &[("source", source)])?;',
    ),
    ("kernel/query", "            takes.len() == params.len()\n                && ", "            "),
    (
        "kernel/query",
        "        Kind::Text => value.as_str().is_some_and(canon::is_text),",
        "        Kind::Text => value.is_string(),",
    ),
    ("kernel/query", "        Kind::Integer => value.is_i64(),", "        Kind::Integer => value.is_number(),"),
    ("kernel/query", "        Kind::Boolean => value.is_boolean(),", "        Kind::Boolean => !value.is_null(),"),
    (
        "kernel/query",
        '        if !is_query_name(name) {\n            return Err(self.deny(actor, "query", "not a query\'s name", json!({})));\n        }\n',
        "",
    ),
    ("kernel/query", "        if !is_sql(sql) {", "        if sql.is_empty() {"),
    (
        "kernel/query",
        '            .then(|| format!("{UNTRUSTED_PREFIX}query:{}", rule.source));',
        '            .then(|| format!("{UNTRUSTED_PREFIX}search:{}", rule.source));',
    ),
    ("kernel/query", "        self.run.taint[i].extend(labels);\n        Ok(ask)", "        Ok(ask)"),
    ("kernel/query", "        self.run.queries.insert(ask, OpenQuery { actor: i, rule });\n", ""),
    (
        "kernel/query",
        "        self.run.next_id += 1;\n        self.run.queries.insert",
        "        self.run.queries.insert",
    ),
    ("kernel/query", "        self.keep(&digest, asked)?;\n", ""),
    # Answering.
    ("kernel/query", "filter(|table| table.len() == 2)?", "filter(|table| table.len() >= 2)?"),
    (
        "kernel/query",
        "    let named = (1..=MAX_COLUMNS).contains(&columns.len())",
        "    let named = (0..=MAX_COLUMNS).contains(&columns.len())",
    ),
    (
        "kernel/query",
        "    let named = (1..=MAX_COLUMNS).contains(&columns.len())",
        "    let named = (1..=MAX_COLUMNS + 1).contains(&columns.len())",
    ),
    (
        "kernel/query",
        "                .is_some_and(|name| name.chars().count() <= MAX_COLUMN)",
        "                .is_some_and(|name| name.chars().count() <= MAX_COLUMN + 1)",
    ),
    ("kernel/query", "    let filled = rows.len() as i64 <= most", "    let filled = rows.len() as i64 <= most + 1"),
    (
        "kernel/query",
        "row.len() == columns.len() && row.iter().all(is_cell)",
        "row.len() <= columns.len() && row.iter().all(is_cell)",
    ),
    ("kernel/query", "row.len() == columns.len() && row.iter().all(is_cell)", "row.len() == columns.len()"),
    ("kernel/query", "        Value::Number(number) => number.is_i64(),", "        Value::Number(_) => true,"),
    (
        "kernel/query",
        "        Value::String(text) => text.chars().count() <= MAX_CELL,",
        "        Value::String(text) => text.len() <= MAX_CELL,",
    ),
    (
        "kernel/query",
        "        Value::String(text) => text.chars().count() <= MAX_CELL,",
        "        Value::String(text) => text.chars().count() <= MAX_CELL + 1,",
    ),
    ("kernel/query", "        self.keep(&digest, answer.clone())?;\n", ""),
    ("kernel/query", "        self.run.queries.remove(&ask);\n        Ok(digest)", "        Ok(digest)"),
    ("kernel/query", "        Self::operator(&[reason])?;\n", ""),
    ("kernel/query", "        self.run.queries.remove(&ask);\n        Ok(())\n    }\n}", "        Ok(())\n    }\n}"),
    ("kernel/query", "        if !self.deliverable(i) {", "        if false {"),
    (
        "kernel/query",
        "            self.run.queries.remove(&ask);\n            // Said apart",
        "            // Said apart",
    ),
    (
        "kernel/query",
        "        self.serving()?;\n        let Some(open) = self.run.queries.get(&ask) else {",
        "        let Some(open) = self.run.queries.get(&ask) else {",
    ),
    # One who carries what a rule names is passed over by it.
    (
        "policy/query",
        "            r.fits(actor, source, name) && kept_back(&r.not_with, labels.clone()).is_empty()",
        "            r.fits(actor, source, name)",
    ),
    ("policy/query", "                && first.not_with.is_subset(&rule.not_with)\n", ""),
    ("policy/query", "            r.max_rows,\n            r.not_with\n", "            r.max_rows\n"),
    (
        "policy/query",
        '            not_with: labels(rule, "not_with", true, &place)?,',
        "            not_with: Names::new(),",
    ),
    (
        "policy/query",
        '            not_with: labels(rule, "not_with", true, &place)?,',
        '            not_with: labels(rule, "not_with", false, &place)?,',
    ),
    ("policy/query", "        rules.peek()?;\n", ""),
    (
        "policy",
        '                .map(|(i, set)| (format!("allow.query[{i}]"), set)),',
        '                .filter(|_| false)\n                .map(|(i, set)| (format!("allow.query[{i}]"), set)),',
    ),
    ("kernel/query", '                about["labels"] = json!(kept);\n', ""),
    # What is asked of a source, and what came back, are looked at after the run like any body.
    ("run/kept", '    ("query_asked", &["digest"]),\n', ""),
    ("run/kept", '    ("query_answered", &["digest"]),\n', ""),
    # Left by the first list.
    (
        "kernel/query",
        '        if !is_collection(source) {\n            return Err(self.deny(actor, "query", "not a source\'s name", json!({})));\n        }\n        if !is_query_name(name) {',
        "        if !is_query_name(name) {",
    ),
    (
        "kernel/query",
        '        if !is_collection(source) {\n            return Err(self.deny(actor, "query", "not a source\'s name", json!({})));\n        }\n        if !is_sql(sql) {',
        "        if !is_sql(sql) {",
    ),
    (
        "kernel/query",
        "        let labels: BTreeSet<String> = rule.labels.iter().cloned().chain(own).collect();",
        "        let labels: BTreeSet<String> = own.into_iter().collect();",
    ),
    (
        "kernel/query",
        "        let most = self.policy.queries[rule].max_rows;",
        "        let most = self.policy.queries[0].max_rows;",
    ),
    ("kernel/query", "        Value::Null | Value::Bool(_) => true,", "        Value::Null => true,"),
    (
        "kernel/query",
        "canon::canonical(answer).len() <= MAX_ANSWER_BYTES;",
        "canon::canonical(answer).len() <= MAX_ANSWER_BYTES + 1;",
    ),
    ("kernel/query", "    (named && filled && small()).then_some", "    (named && filled).then_some"),
]
