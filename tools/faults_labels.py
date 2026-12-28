"""Deliberate faults for `tools/faults.py`: what an actor carries, and what that keeps it from."""

# (file in kernel/src; the right text; the wrong text)
LABELS = [
    (
        "policy",
        "        Some(begins) => label.starts_with(begins),",
        "        Some(begins) => label.ends_with(begins),",
    ),
    ("policy", "        None => pattern == label,", "        None => label.starts_with(pattern),"),
    (
        "policy",
        "        .filter(|label| not_with.iter().any(|pattern| label_matches(pattern, label)))",
        "        .filter(|label| not_with.iter().all(|pattern| label_matches(pattern, label)))",
    ),
    (
        "policy",
        "                && r.schema == schema\n                && kept_back(&r.not_with, labels.clone()).is_empty()",
        "                && r.schema == schema",
    ),
    (
        "policy",
        "                && r.types.iter().any(|pattern| type_matches(pattern, kind))\n"
        "                && kept_back(&r.not_with, labels.clone()).is_empty()",
        "                && r.types.iter().any(|pattern| type_matches(pattern, kind))",
    ),
    (
        "policy",
        "                .filter(|(_, set)| !set.is_empty())",
        "                .filter(|(_, set)| set.is_empty())",
    ),
    (
        "policy",
        "        if !(messages.is_empty() && files_out.is_empty() && files_in.is_empty()) {",
        "        if !(messages.is_empty() && files_out.is_empty()) {",
    ),
    (
        "policy",
        '"messages_not_with": messages, "files_out_not_with": files_out, "files_in": files_in',
        '"messages_not_with": files_out, "files_out_not_with": messages, "files_in": files_in',
    ),
    ("policy", "            && label.chars().count() <= MAX_LABEL", "            && label.chars().count() < MAX_LABEL"),
    ("policy", "            && !body.contains('*')", ""),
    (
        "policy",
        "            && (patterns || !label.starts_with(crate::model::UNTRUSTED_PREFIX));",
        "            && (patterns || label.starts_with(crate::model::UNTRUSTED_PREFIX));",
    ),
    (
        "policy",
        "        Some(Value::Array(items)) if !items.is_empty() && items.len() <= MAX_RULE_LABELS => {",
        "        Some(Value::Array(items)) if items.len() <= MAX_RULE_LABELS => {",
    ),
    ("policy", "pub const MAX_RULE_LABELS: usize = 32;", "pub const MAX_RULE_LABELS: usize = 33;"),
    (
        "policy",
        '            not_with: labels(rule, "not_with", true, &place)?,\n            vouch: vouched(rule, hold, &place)?,\n        });\n    }\n\n    let mut boards',
        '            not_with: labels(rule, "not_with", false, &place)?,\n            vouch: vouched(rule, hold, &place)?,\n        });\n    }\n\n    let mut boards',
    ),
    (
        "policy",
        '            labels: labels(rule, "labels", false, &place)?,',
        '            labels: labels(rule, "labels", true, &place)?,',
    ),
    (
        "policy",
        "            if same && first.hold != later.hold && first.not_with.is_subset(&later.not_with) {",
        "            if same && first.hold != later.hold {",
    ),
    (
        "policy",
        "            if same && first.hold != later.hold && first.not_with.is_subset(&later.not_with) {",
        "            if same && first.hold != later.hold && first.not_with.is_empty() {",
    ),
    (
        "policy",
        "            if same && !first.not_with.is_empty() && first.hold && !later.hold {",
        "            if same && !first.not_with.is_empty() && first.hold && later.hold {",
    ),
    (
        "policy",
        "            if same && !first.not_with.is_empty() && first.hold && !later.hold {",
        "            if same && first.hold && !later.hold {",
    ),
    ("policy", "    !label.starts_with(' ')\n        && !label.ends_with(' ')", "    !label.starts_with(' ')"),
    ("policy", "    !label.starts_with(' ')\n        && !label.ends_with(' ')", "    !label.ends_with(' ')"),
    (
        "policy",
        ".any(|c| c.is_control() || crate::model::is_unseen(c) || BLANKS.contains(&c))",
        ".any(|c| c.is_control() || crate::model::is_unseen(c))",
    ),
    (
        "policy",
        ".any(|c| c.is_control() || crate::model::is_unseen(c) || BLANKS.contains(&c))",
        ".any(|c| c.is_control() || BLANKS.contains(&c))",
    ),
    (
        "policy",
        ".any(|c| c.is_control() || crate::model::is_unseen(c) || BLANKS.contains(&c))",
        ".any(|c| crate::model::is_unseen(c) || BLANKS.contains(&c))",
    ),
    ("policy", "        pattern.starts_with(own)\n            || begins", "        false\n            || begins"),
    (
        "policy",
        "            || begins.is_some_and(|begins| own.starts_with(begins))",
        "            || begins.is_some_and(|begins| begins.starts_with(own))",
    ),
    (
        "policy",
        "            || given.iter().any(|label| label_matches(pattern, label))\n    };",
        "            || given.iter().any(|label| label_matches(label, pattern))\n    };",
    ),
    ("policy", "            && label.chars().count() <= MAX_LABEL", "            && label.len() <= MAX_LABEL"),
    (
        "policy",
        "        None | Some(Value::Null) => return Ok(Names::new()),\n        Some(Value::Array(items)) if !items.is_empty()",
        "        None => return Ok(Names::new()),\n        Some(Value::Array(items)) if !items.is_empty()",
    ),
    (
        "policy",
        "        Some(Value::Array(items)) if !items.is_empty() && items.len() <= MAX_RULE_LABELS => {",
        "        Some(Value::Array(items)) if !items.is_empty() && items.len() < MAX_RULE_LABELS => {",
    ),
    (
        "policy",
        "        if !(messages.is_empty() && files_out.is_empty() && files_in.is_empty()) {",
        "        if !(messages.is_empty() && files_in.is_empty()) {",
    ),
    (
        "kernel/labels",
        "                    r.senders.contains(sender) && r.receivers.contains(to) && r.schema == schema",
        "                    r.senders.contains(sender) && r.receivers.contains(to)",
    ),
    (
        "kernel/labels",
        "                    r.senders.contains(sender) && r.receivers.contains(to) && r.schema == schema",
        "                    r.senders.contains(sender) && r.schema == schema",
    ),
    (
        "kernel/labels",
        "                    r.senders.contains(sender) && r.receivers.contains(to) && r.schema == schema",
        "                    r.receivers.contains(to) && r.schema == schema",
    ),
    ("kernel/labels", "                        && size <= r.max_bytes\n", ""),
    (
        "kernel/labels",
        "        let carried = || self.run.taint[from].iter().chain(message.labels.iter());",
        "        let carried = || self.run.taint[from].iter();",
    ),
    (
        "kernel/labels",
        "        if let Some(rule) = self.policy.message_rule_with(sender, to, schema, carried()) {",
        "        if let Some(rule) = self.policy.message_rule(sender, to, schema) {",
    ),
    (
        "kernel/labels",
        '            None => "no rule allows it",\n            Some(_) => {',
        '            Some(_) if false => "no rule allows it",\n            _ => {',
    ),
    (
        "kernel/labels",
        '            (None, Some(_)) => "larger than its rule allows",',
        '            (None, Some(_)) => "no rule allows it",',
    ),
    ("kernel/labels", "    labels.dedup();\n    labels\n}", "    labels\n}"),
    (
        "kernel/files",
        '                .chain([format!("{UNTRUSTED_PREFIX}{INTAKE}")])',
        "                .chain([String::new(); 0])",
    ),
    (
        "kernel/files",
        "            labels: self.policy.files_in[rule]\n                .labels",
        "            labels: self.policy.files_in[0]\n                .labels",
    ),
]
