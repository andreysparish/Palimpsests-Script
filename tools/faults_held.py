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
    ("held", "        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),\n", ""),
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
        '  \\"digest\\": {},\\n  \\"body\\": {body}\\n}}\\n",',
        '  \\"body\\": {body},\\n  \\"digest\\": {}\\n}}\\n",',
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
        "            .settled(file, ANSWER_AT_MOST, say)?\n            .and_then(|bytes| name_in(&bytes));",
        "            .settled(file, REPLACEMENT_AT_MOST, say)?\n            .and_then(|bytes| name_in(&bytes));",
    ),
    ("held", '                if how == "approve" {', '                if how != "approve" {'),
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
    # Another body put in a held message's place.
    (
        "held",
        'const ANSWERS: [&str; 4] = ["approve", "reject", "replace", "vouch"];',
        'const ANSWERS: [&str; 4] = ["approve", "reject", "replaced", "vouch"];',
    ),
    (
        "held",
        "    let mut said = match said {\n        serde_json::Value::Object(said) if said.len() == 2 => said,",
        "    let mut said = match said {\n        serde_json::Value::Object(said) => said,",
    ),
    (
        "held",
        "    let mut said = match said {\n        serde_json::Value::Object(said) if said.len() == 2 => said,",
        "    let mut said = match said {\n        serde_json::Value::Object(said) if said.len() >= 2 => said,",
    ),
    (
        "held",
        "serde_json::Value::Object(body) if is_operator_name(&name) => Some((name, body)),",
        "serde_json::Value::Object(body) => Some((name, body)),",
    ),
    (
        "held",
        '    let name = said.get("as")?.as_str()?.to_string();\n    match said.remove("body")? {',
        '    let name = said.get("as")?.to_string();\n    match said.remove("body")? {',
    ),
    (
        "held",
        "    let Once(said) = serde_json::from_str(&text_in(bytes)?).ok()?;\n    let mut said",
        "    let Once(said) = serde_json::from_slice(bytes).ok()?;\n    let mut said",
    ),
    (
        "held",
        "        [0xff, 0xfe, ..] => None,\n",
        "        [0xff, 0xfe, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),\n",
    ),
    ("held", "        if !(broker.kernel().waiting().iter()).any(|held| held.0 == hold) {", "        if false {"),
    (
        "held",
        "        if !(broker.kernel().waiting().iter()).any(|held| held.0 == hold) {",
        "        if (broker.kernel().waiting().iter()).any(|held| held.0 == hold) {",
    ),
    (
        "held",
        "self.said_in(file, REPLACEMENT_AT_MOST, replacement_in, wanting, say)?;",
        "self.said_in(file, ANSWER_AT_MOST, replacement_in, wanting, say)?;",
    ),
    (
        "held",
        "        let done = broker.replace(hold, &name, body);\n        Some((name, done))",
        "        let done = broker.approve(hold, &name);\n        Some((name, done))",
    ),
    (
        "held",
        "        let done = broker.replace(hold, &name, body);\n        Some((name, done))",
        "        let done = broker.replace(hold + 1, &name, body);\n        Some((name, done))",
    ),
    (
        "held",
        '            let (name, done, did) = if how == "replace" {',
        '            let (name, done, did) = if how == "replaced" {',
    ),
    ("held", "            Ok(_) if bytes.len() as u64 <= at_most => Some(bytes),", "            Ok(_) => Some(bytes),"),
    (
        "held",
        "fs::File::open(&path).and_then(|from| from.take(at_most + 1).read_to_end(&mut bytes));",
        "fs::File::open(&path).and_then(|from| from.take(at_most).read_to_end(&mut bytes));",
    ),
    # Nothing in it said twice; a stray answer to a thing removed; as much as may be, and no more.
    (
        "held",
        '                    if table.insert(key, item).is_some() {\n                        return Err(Error::custom("a key given twice in one table"));\n                    }',
        "                    table.insert(key, item);",
    ),
    (
        "held",
        "    let Once(said) = serde_json::from_str(&text_in(bytes)?).ok()?;\n    let mut said",
        "    let said: serde_json::Value = serde_json::from_str(&text_in(bytes)?).ok()?;\n    let mut said",
    ),
    (
        "held",
        "                while let Some(Once(item)) = seq.next_element()? {",
        "                while let Some(item) = seq.next_element::<Value>()? {",
    ),
    (
        "held",
        '            self.remove(file, say);\n            return None;\n        }\n        let wanting = "does not say who puts',
        '            return None;\n        }\n        let wanting = "does not say who puts',
    ),
    (
        "held",
        "const REPLACEMENT_AT_MOST: u64 = 2 * (crate::wire::MAX_REQUEST as u64 + 4096);",
        "const REPLACEMENT_AT_MOST: u64 = crate::wire::MAX_REQUEST as u64 + 4096;",
    ),
    (
        "held",
        "const REPLACEMENT_AT_MOST: u64 = 2 * (crate::wire::MAX_REQUEST as u64 + 4096);",
        "const REPLACEMENT_AT_MOST: u64 = u64::MAX - 1;",
    ),
    (
        "held",
        "        if now.is_some() && self.judged.get(file) == now.as_ref() {",
        "        if self.judged.contains_key(file) {",
    ),
]
