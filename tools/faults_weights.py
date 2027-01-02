"""Deliberate faults for `tools/faults.py`: a run's models' files, held to what is said of them and named.

The kernel names a model only as one is named (a name, a SHA-256, a length from zero up, one of
two ways of checking) and only while it serves; a description says its models whole or is
refused; a file is held to its length and its date, or read whole; and a run checks its models
before its journal is touched and names each of them after its actors are taken in.
"""

# (file in kernel/src; the right text; the wrong text)
WEIGHTS = [
    # The kernel: `name_model`.
    (
        "kernel/named",
        "        self.serving()?;\n        Self::operator(&[actor, name, digest, checked, from.unwrap_or_default()])?;",
        "        Self::operator(&[actor, name, digest, checked, from.unwrap_or_default()])?;",
    ),
    (
        "kernel/named",
        "        let named = (1..=MODEL_NAME_AT_MOST).contains(&name.chars().count());",
        "        let named = (0..=MODEL_NAME_AT_MOST).contains(&name.chars().count());",
    ),
    (
        "kernel/named",
        "        let named = (1..=MODEL_NAME_AT_MOST).contains(&name.chars().count());",
        "        let named = (1..MODEL_NAME_AT_MOST).contains(&name.chars().count());",
    ),
    (
        "kernel/named",
        "        let named = (1..=MODEL_NAME_AT_MOST).contains(&name.chars().count());",
        "        let named = (1..=MODEL_NAME_AT_MOST + 1).contains(&name.chars().count());",
    ),
    (
        "kernel/named",
        "from.is_none_or(|from| (1..=MODEL_FROM_AT_MOST).contains(&from.chars().count()));",
        "from.is_none_or(|from| (0..=MODEL_FROM_AT_MOST).contains(&from.chars().count()));",
    ),
    (
        "kernel/named",
        "from.is_none_or(|from| (1..=MODEL_FROM_AT_MOST).contains(&from.chars().count()));",
        "from.is_none_or(|from| (1..MODEL_FROM_AT_MOST).contains(&from.chars().count()));",
    ),
    (
        "kernel/named",
        "from.is_none_or(|from| (1..=MODEL_FROM_AT_MOST).contains(&from.chars().count()));",
        "from.is_none_or(|from| (1..=MODEL_FROM_AT_MOST + 1).contains(&from.chars().count()));",
    ),
    (
        "kernel/named",
        "        if !named || !from_ok || !is_digest(digest) || size < 0 ||",
        "        if !from_ok || !is_digest(digest) || size < 0 ||",
    ),
    (
        "kernel/named",
        "        if !named || !from_ok || !is_digest(digest) || size < 0 ||",
        "        if !named || !is_digest(digest) || size < 0 ||",
    ),
    (
        "kernel/named",
        "        if !named || !from_ok || !is_digest(digest) || size < 0 ||",
        "        if !named || !from_ok || size < 0 ||",
    ),
    (
        "kernel/named",
        "        if !named || !from_ok || !is_digest(digest) || size < 0 ||",
        "        if !named || !from_ok || !is_digest(digest) ||",
    ),
    ("kernel/named", "size < 0 || !MODEL_CHECKS.contains(&checked)\n", "size < 0\n"),
    (
        "kernel/named",
        '            "from": from,\n            "name": name,',
        '            "from": serde_json::Value::Null,\n            "name": name,',
    ),
    (
        "kernel/named",
        '            "checked": checked,\n            "digest": digest,',
        '            "checked": "sha256",\n            "digest": digest,',
    ),
    ("kernel/named", "        self.record(j::MODEL_NAMED, named)\n", "        Ok(())\n"),
    (
        "kernel/named",
        '            return Err(Error::Script(format!("no actor named {actor:?}")));\n        };\n        let named = (1..=MODEL_NAME_AT_MOST)',
        "            return Ok(());\n        };\n        let named = (1..=MODEL_NAME_AT_MOST)",
    ),
    # What a description says of its models.
    (
        "weights",
        "        .filter(|list| list.len() <= MODELS_AT_MOST)",
        "        .filter(|list| list.len() < MODELS_AT_MOST)",
    ),
    ("weights", "        .filter(|list| list.len() <= MODELS_AT_MOST)\n", ""),
    (
        "weights",
        "        if table.keys().any(|key| !known.contains(&key.as_str())) {\n            return Err(wrong());\n        }\n",
        "",
    ),
    (
        "weights",
        "            .filter(|file| !file.is_empty() && !file.contains('\\0'))",
        "            .filter(|file| !file.contains('\\0'))",
    ),
    (
        "weights",
        "            .filter(|file| !file.is_empty() && !file.contains('\\0'))",
        "            .filter(|file| !file.is_empty())",
    ),
    ("weights", "        let file = if Path::new(file).is_absolute() {", "        let file = if true {"),
    (
        "weights",
        "            .filter(|name| (1..=MODEL_NAME_AT_MOST).contains(&name.chars().count()))",
        "            .filter(|name| (1..MODEL_NAME_AT_MOST).contains(&name.chars().count()))",
    ),
    (
        "weights",
        "            .filter(|name| (1..=MODEL_NAME_AT_MOST).contains(&name.chars().count()))\n",
        "",
    ),
    ("weights", "            .filter(|sha256| is_digest(sha256))\n", ""),
    ("weights", "            None | Some(Value::Null) => None,", "            None => None,"),
    (
        "weights",
        "                if (1..=MODEL_FROM_AT_MOST).contains(&from.chars().count()) =>",
        "                if (0..=MODEL_FROM_AT_MOST).contains(&from.chars().count()) =>",
    ),
    (
        "weights",
        "                if (1..=MODEL_FROM_AT_MOST).contains(&from.chars().count()) =>",
        "                if (1..MODEL_FROM_AT_MOST).contains(&from.chars().count()) =>",
    ),
    (
        "weights",
        "                if (1..=MODEL_FROM_AT_MOST).contains(&from.chars().count()) =>",
        "                if true =>",
    ),
    ("weights", "                Some(from.clone())\n", "                None\n"),
    ("weights", "        .filter(|&count| count <= i64::MAX as u64)\n", ""),
    (
        "weights",
        '            modified_ns: count(table, "modified_ns").ok_or_else(wrong)?,',
        '            modified_ns: count(table, "bytes").ok_or_else(wrong)?,',
    ),
    (
        "weights",
        '            bytes: count(table, "bytes").ok_or_else(wrong)?,',
        '            bytes: count(table, "modified_ns").ok_or_else(wrong)?,',
    ),
    ("weights", "            actor: actor.to_string(),", "            actor: what.to_string(),"),
    # How they are checked is one of two, and the quick one unless said.
    ("weights", "            None => Some(Check::default()),", "            None => None,"),
    ("weights", "            None => Some(Check::default()),", "            None => Some(Check::Sha256),"),
    (
        "weights",
        "            Some(Value::String(said)) if said == MODEL_CHECKS[1] => Some(Check::Sha256),",
        "            Some(Value::String(said)) if said == MODEL_CHECKS[1] => Some(Check::SizeAndDate),",
    ),
    (
        "weights",
        "            Some(Value::String(said)) if said == MODEL_CHECKS[0] => Some(Check::SizeAndDate),",
        "            Some(Value::String(said)) if said == MODEL_CHECKS[0] => Some(Check::Sha256),",
    ),
    (
        "weights",
        "            Some(_) => None,\n        }\n    }\n\n    /// As the record says it.",
        "            Some(_) => Some(Check::default()),\n        }\n    }\n\n    /// As the record says it.",
    ),
    (
        "weights",
        "            Check::SizeAndDate => MODEL_CHECKS[0],",
        "            Check::SizeAndDate => MODEL_CHECKS[1],",
    ),
    ("weights", "            Check::Sha256 => MODEL_CHECKS[1],", "            Check::Sha256 => MODEL_CHECKS[0],"),
    # A file's SHA-256 is of all of it.
    ("weights", "        digest.update(&piece[..read]);", "        digest.update(&piece);"),
    ("weights", "        digest.update(&piece[..read]);\n        alive();", "        digest.update(&piece[..read]);"),
    (
        "weights",
        "        if read == 0 {\n            break;\n        }\n        digest.update",
        "        digest.update(&piece[..read]);\n        if read < AT_ONCE {\n            break;\n        }\n        digest.update",
    ),
    # A file is held to what is said of it.
    ("weights", "        fs::metadata(&model.file).map_err", "        fs::symlink_metadata(&model.file).map_err"),
    ("weights", '    if !about.is_file() {\n        return Err(not("is not a file".into()));\n    }\n', ""),
    ("weights", "    if about.len() != model.bytes {", "    if false {"),
    ("weights", "            if written != Some(u128::from(model.modified_ns)) {", "            if false {"),
    (
        "weights",
        "            if written != Some(u128::from(model.modified_ns)) {",
        "            if written < Some(u128::from(model.modified_ns)) {",
    ),
    (
        "weights",
        "            if written != Some(u128::from(model.modified_ns)) {",
        "            if written > Some(u128::from(model.modified_ns)) {",
    ),
    ("weights", "            if is != model.sha256 {", "            if false {"),
    # In a run: checked before the journal is touched, as the run says to, and named after its actors are taken in.
    (
        "run",
        "        if let Err(why) = crate::weights::check(model, plan.check_models, || {}) {",
        "        if let Err(why) = Ok::<(), String>(()) {",
    ),
    (
        "run",
        "        if let Err(why) = crate::weights::check(model, plan.check_models, || {}) {",
        "        if let Err(why) = crate::weights::check(model, Default::default(), || {}) {",
    ),
    (
        "run",
        "        let named = broker.name_model(\n            &model.actor,",
        "        let named = Ok::<(), crate::Error>(());\n        let _ = (\n            &model.actor,",
    ),
    ("run", "            plan.check_models.name(),\n", '            "size-and-date",\n'),
    ("run", "            model.from.as_deref(),\n", "            None,\n"),
    (
        "run",
        "            &model.sha256,\n            model.bytes as i64,",
        "            &model.sha256,\n            0,",
    ),
    ("run", "        models.extend(crate::weights::read(", "        let _ = (crate::weights::read("),
    (
        "run",
        '    let check_models = crate::weights::Check::read(run.get("check_models")).ok_or(',
        "    let check_models = crate::weights::Check::read(None).ok_or(",
    ),
]
