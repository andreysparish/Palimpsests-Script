"""Deliberate faults for `tools/faults.py`: what is held for an operator, shown and answered."""

# (file in kernel/src; the right text; the wrong text)
HELD = [
    ("held", "    (1..=NAME_AT_MOST).contains(&name.len())", "    (0..=NAME_AT_MOST).contains(&name.len())"),
    ("held", "    (1..=NAME_AT_MOST).contains(&name.len())", "    (1..NAME_AT_MOST).contains(&name.len())"),
    ("held", ".all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))", ".all(|c| !c.is_control())"),
    (
        "held",
        ".all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))",
        ".all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))",
    ),
    ("held", '    let name = text.lines().next().unwrap_or("").trim();', "    let name = text.trim();"),
    (
        "held",
        "        [0xff, 0xfe, rest @ ..] if rest.len() % 2 == 0 => {",
        "        [0xfe, 0xff, rest @ ..] if rest.len() % 2 == 0 => {",
    ),
    (
        "held",
        "        [0xff, 0xfe, rest @ ..] if rest.len() % 2 == 0 => {\n            let units",
        "        [0xff, 0xfe, rest @ ..] => {\n            let units",
    ),
    ("held", "        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok()?,\n", ""),
    # Only what is named as this names it is its own.
    (
        "held",
        "            let ours = entry.file_name().to_str().is_some_and(is_ours);",
        "            let ours = false;",
    ),
    (
        "held",
        "            let ours = entry.file_name().to_str().is_some_and(is_ours);",
        "            let ours = entry.file_name().to_str().is_some_and(|name| name.contains('.'));",
    ),
    (
        "held",
        "    (end == SHOWN || end == PARTIAL || ANSWERS.contains(&end))\n",
        "    (end == SHOWN || end == PARTIAL)\n",
    ),
    ("held", "    (end == SHOWN || end == PARTIAL || ANSWERS.contains(&end))\n", "    true\n"),
    ("held", "        && number.bytes().all(|b| b.is_ascii_digit())\n", ""),
    ("held", "        && digest.len() == DIGEST_SHOWN\n", ""),
    (
        "held",
        "            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))",
        "            .all(|b| b.is_ascii_alphanumeric())",
    ),
    # What is shown is plain, and says who before what.
    ("held", "        if (' '..='~').contains(&c) || c == '\\n' {", "        if !c.is_control() || c == '\\n' {"),
    (
        "held",
        "        if (' '..='~').contains(&c) || c == '\\n' {",
        "        if (' '..='\\u{7f}').contains(&c) || c == '\\n' {",
    ),
    ("held", "for unit in c.encode_utf16(&mut units) {", "for unit in [c as u32 as u16] {"),
    (
        "held",
        '\\n  \\"digest\\": {},\\n  \\"body\\": {body}\\n}}\\n",',
        '\\n  \\"body\\": {body},\\n  \\"digest\\": {}\\n}}\\n",',
    ),
    (
        "held",
        "        if !confined {\n            say(",
        "        if false {\n            say(",
    ),
    (
        "held",
        "            if !self.shown.contains_key(&hold) {\n                let digest = message.digest();",
        "            if true {\n                let digest = message.digest();",
    ),
    ("held", "&digest[..DIGEST_SHOWN.min(digest.len())]", "&digest[..1]"),
    (
        "held",
        "            let Some(hold) = self.stems.get(&stem).copied() else {",
        "            let Some(hold) = stem.split('-').next().and_then(|n| n.parse().ok()) else {",
    ),
    # An answer: one way, a file, seen unchanged for a moment, and no longer than a name.
    ("held", "            let [how] = ways.as_slice() else {", "            let [how, ..] = ways.as_slice() else {"),
    ("held", "        if !about.is_file() {", "        if false {"),
    ("held", "        if since.elapsed() < SETTLED {\n            return None;\n        }", ""),
    (
        "held",
        "            Some((len, at, since)) if (*len, *at) == now => *since,",
        "            Some((_, _, since)) => *since,",
    ),
    (
        "held",
        "            Ok(_) if bytes.len() as u64 <= ANSWER_AT_MOST => name_in(&bytes),",
        "            Ok(_) => name_in(&bytes),",
    ),
    ("held", '            let done = if how == "approve" {', '            let done = if how != "approve" {'),
    (
        "held",
        "            // Taken or refused, it is answered: the answer is not come to again.\n            self.remove(&file, say);",
        "",
    ),
    (
        "held",
        "        if self.odd.insert(about.to_string()) {\n            say(text);\n        }",
        "        say(text);",
    ),
    (
        "held",
        '        for stem in &stems {\n            self.remove(&format!("{stem}.{SHOWN}"), say);\n        }\n',
        "",
    ),
    (
        "held",
        "            if let Some(stem) = self.shown.remove(&hold) {\n                self.stems.remove(&stem);\n                self.remove(",
        "            if let Some(stem) = self.shown.get(&hold).cloned() {\n                self.remove(",
    ),
    # A place of its own, and not where every confined process reads.
    ("place", "(other.starts_with(dir) || dir.starts_with(other))", "other.starts_with(dir)"),
    ("place", "(other.starts_with(dir) || dir.starts_with(other))", "dir.starts_with(other)"),
    ("place", "        .find(|root| path.starts_with(root))", "        .find(|root| path == root)"),
    ("run", '    crate::place::own("\\"held\\"", &real)?;\n', ""),
    ("run", '    crate::place::own("\\"things\\"", &real)?;\n', ""),
    ("run", "    if confined {\n        crate::place::apart(&real)?;\n    }\n", ""),
    ("run", '            kept.push((held, "what is held for an operator is shown", true));', ""),
    ("run", "        if let Some(held) = held.as_mut() {\n            held.look(&mut broker, &say);\n        }", ""),
    ("run", "    if let Some(held) = held.take() {\n        held.close(&say);\n    }", ""),
]
