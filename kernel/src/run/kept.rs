//! What is asked of a journal after its run: whether what it names is kept and is what it was,
//! whether it is whole and is the journal a head names, and its setting aside and giving out.

use super::*;

/// Where each kind of record names something that is kept: under which of its fields.
const NAMED: &[(&str, &[&str])] = &[
    ("message", &["digest"]),
    ("message_held", &["digest"]),
    ("message_replaced", &["was", "now"]),
    ("delivered", &["digest"]),
    ("board_patch", &["digest"]),
    ("tool_call", &["digest"]),
    ("tool_result", &["digest"]),
    ("search_asked", &["digest"]),
    ("search_answered", &["digest"]),
    ("query_asked", &["digest"]),
    ("query_answered", &["digest"]),
];

/// Read a journal and say, of everything its records name by a digest,
/// whether it is kept in `dir` (beside the journal if none is named) and is
/// what it was. Something that is not there may have been removed, which a
/// journal allows; something that is there and is not what its name says
/// has been changed, and that is what this does not pass.
pub fn kept(journal: &Path, dir: Option<&Path>, mut out: impl Write) -> Ended {
    let dir = dir.map_or_else(|| bodies_beside(journal), Path::to_path_buf);
    // Looked at before it is opened: a pipe that nothing writes to is waited on for ever.
    if fs::metadata(journal).is_ok_and(|found| !found.is_file()) {
        let _ = writeln!(out, "{}: not a file", journal.display());
        return Ended::Refused;
    }
    let bytes = match fs::read(journal) {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = writeln!(out, "{}: {error}", journal.display());
            return Ended::Refused;
        }
    };
    if !fs::metadata(&dir).is_ok_and(|found| found.is_dir()) {
        let _ = writeln!(
            out,
            "{}: not a directory: nothing is kept there",
            dir.display()
        );
        return Ended::Refused;
    }
    let bodies = match Bodies::open(&dir) {
        Ok(bodies) => bodies,
        Err(why) => {
            let _ = writeln!(out, "{why}");
            return Ended::Refused;
        }
    };
    // What a journal that does not hold names is not gone by; nor is one with nothing in it.
    let (report, records) = verify_chain(&bytes);
    if !(report.chain_ok() && report.whole() && report.bad_bodies.is_empty()) || report.count == 0 {
        let _ = writeln!(
            out,
            "{}: the journal does not hold, and what it names is not looked for: see --verify",
            journal.display()
        );
        return Ended::Refused;
    }
    let mut named = std::collections::BTreeSet::new();
    for (kind, event) in records.iter().filter_map(event_of) {
        let fields = NAMED
            .iter()
            .find(|(name, _)| *name == kind)
            .map(|found| found.1);
        for field in fields.into_iter().flatten() {
            if let Some(Value::String(digest)) = event.get(*field) {
                named.insert(digest.clone());
            }
        }
    }
    let (mut whole, mut missing, mut changed) = (0, 0, 0);
    for digest in &named {
        match bodies.look(digest) {
            crate::bodies::Kept::Whole => whole += 1,
            crate::bodies::Kept::Missing => {
                missing += 1;
                let _ = writeln!(out, "not kept: {digest}");
            }
            crate::bodies::Kept::Changed => {
                changed += 1;
                let _ = writeln!(out, "CHANGED: {digest}");
            }
        }
    }
    // What is there and is named by nothing: kept for a record that was never written.
    let unnamed = fs::read_dir(&dir).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| {
                name.strip_suffix(".json")
                    .is_none_or(|digest| !named.contains(digest))
            })
            .count()
    });
    let _ = writeln!(
        out,
        "{}: {} thing(s) named by the journal; {whole} kept and what they were, {missing} not kept, {changed} changed; {unnamed} file(s) there that it does not name",
        dir.display(),
        named.len()
    );
    if changed == 0 {
        Ended::Done
    } else {
        Ended::Refused
    }
}

/// Which head file to read a journal with, as asked on the command line.
#[derive(Debug, Clone, Copy)]
pub enum With<'a> {
    /// The one beside the journal, under its name with `.head` added.
    Beside,
    /// This one.
    Named(&'a Path),
    /// None: the journal alone, which was asked for in so many words.
    Alone,
}

/// Which key to check a head file's marks with, as asked on the command line.
#[derive(Debug, Clone, Copy)]
pub enum Check<'a> {
    /// Nothing was said: marks that say a key made them are then refused.
    Unasked,
    /// The key in this file.
    With(&'a Path),
    /// None, which was asked for in so many words.
    Without,
}

impl Check<'_> {
    fn key(self) -> Result<Option<Key>, String> {
        match self {
            Check::With(file) => Key::read(file).map(Some),
            _ => Ok(None),
        }
    }
}

/// The head file asked for, which must be there; `None` for the journal alone.
fn head_for(journal: &Path, with: With) -> Result<Option<PathBuf>, String> {
    let head = match with {
        With::Alone => return Ok(None),
        With::Named(named) => named.to_path_buf(),
        With::Beside => head_beside(journal),
    };
    if head::is_there(&head) {
        Ok(Some(head))
    } else {
        Err(format!(
            "{}: the journal's head file {} is not there. Name the head file after the journal, or say --no-head to go by the journal alone: then a tail cut off between records, or another journal in its place, does not show",
            journal.display(),
            head.display()
        ))
    }
}

/// Read a journal file and say whether it holds: 0 if its chain is sound,
/// it ends in a whole record and it is what its head file says, 1 if not.
/// Read alone, the last of these cannot be told, and that is said.
///
/// A head file whose marks say a key made them is checked with that key.
/// Without it the marks are what anyone could have written: that is refused
/// unless it was asked for, and then it is said.
pub fn verify(path: &Path, with: With, check: Check, mut out: impl Write) -> Ended {
    let read = head_for(path, with).and_then(|head| {
        let key = check.key()?;
        match &head {
            Some(file) => verify_file_with_keyed_head(path, file, key.as_ref())
                .map(|(report, agreed, keyed)| (report, Some(agreed), Some(keyed), head)),
            None => verify_file(path).map(|report| (report, None, None, head)),
        }
    });
    let (report, agreed, keyed, head) = match read {
        Ok(read) => read,
        Err(why) => {
            let _ = writeln!(out, "{why}");
            return Ended::Refused;
        }
    };
    let sound = report.chain_ok() && report.whole() && report.bad_bodies.is_empty();
    let _ = writeln!(
        out,
        "{}: {} record(s), {} opening(s), head {}; {}",
        path.display(),
        report.count,
        report.boot_ids.len(),
        report
            .head
            .map_or("none".into(), |head| hex(&head)[..16].to_string()),
        if sound {
            "the chain is sound".to_string()
        } else {
            format!(
                "NOT sound: {} break(s), {} gap(s), {} violation(s), {} wrong bodies, torn at {:?}, damaged at {:?}",
                report.breaks.len(),
                report.gaps.len(),
                report.violations.len(),
                report.bad_bodies.len(),
                report.torn_at,
                report.damaged_at
            )
        }
    );
    // What the events say, held against the profile they name.
    let events = &report.events;
    if events.follow + events.other + events.unnamed + events.off > 0 {
        let mut told = format!(
            "events: {} follow the profile {}",
            events.follow,
            profile::known().join(" or ")
        );
        if events.other > 0 {
            let _ = write!(
                told,
                "; {} name another profile or version, and were not read against it",
                events.other
            );
        }
        if events.unnamed > 0 {
            let _ = write!(
                told,
                "; {} name NO profile: a run did not write them",
                events.unnamed
            );
        }
        let _ = writeln!(out, "{told}");
    }
    if let Some((seq, why)) = &events.first_off {
        let _ = writeln!(
            out,
            "events: {} do NOT follow the profile they name; the first is record {seq}: {why}",
            events.off
        );
    }
    let sound = sound && events.off == 0 && events.unnamed == 0;
    let head = head.as_deref().map(Path::display);
    let _ = match (&head, &agreed) {
        (Some(head), Some(Ok(Agreement::Same))) => {
            writeln!(out, "{head}: the journal is what it says")
        }
        (Some(head), Some(Ok(Agreement::OneAhead))) if keyed != Some(Keyed::No) => writeln!(
            out,
            "{head}: NOT what its key marked: the journal {UNMARKED}. It is set aside as a torn tail is, with the key"
        ),
        (Some(head), Some(Ok(Agreement::OneAhead))) => writeln!(
            out,
            "{head}: the journal holds one record more than it knows: what a loss of power between the two writes leaves. The next opening brings it up"
        ),
        (Some(head), Some(Err(why))) => {
            writeln!(out, "{head}: NOT what it says: the journal {why}")
        }
        _ => writeln!(
            out,
            "read alone: a tail cut off between records, or another journal in its place, would not show"
        ),
    };
    let unchecked = keyed == Some(Keyed::Unchecked);
    let _ = match (&head, keyed) {
        (Some(head), Some(Keyed::Checked)) => writeln!(out, "{head}: its marks are the key's"),
        (Some(head), Some(Keyed::Unchecked)) => writeln!(
            out,
            "{head}: its marks say a key made them, and they were not checked with it: whoever can write the file could have written them.{}",
            if matches!(check, Check::Without) { "" } else { " Name the key with --key, or say --no-key to go by them unchecked" }
        ),
        (Some(head), Some(Keyed::No)) => writeln!(
            out,
            "{head}: its marks were made without a key: whoever can write the journal and it can make them agree"
        ),
        _ => Ok(()),
    };
    // With a key, a record after the newest mark is nobody's.
    let unmarked = keyed != Some(Keyed::No) && agreed == Some(Ok(Agreement::OneAhead));
    let refused = unmarked || (unchecked && !matches!(check, Check::Without));
    if sound && !matches!(agreed, Some(Err(_))) && !refused {
        Ended::Done
    } else {
        Ended::Refused
    }
}

/// Set a torn tail of a journal file aside, and say what was done.
pub fn set_aside(path: &Path, with: With, check: Check, mut out: impl Write) -> Ended {
    let alone = matches!(with, With::Alone);
    let beside = head_beside(path);
    if alone && head::is_there(&beside) {
        // Cut without it, the journal would no longer be what its head file says.
        let _ = writeln!(
            out,
            "{}: its head file {} is there, and a tail set aside without it would leave the two apart. Set the tail aside with the head file; or, if the head file is not to be gone by any more, remove it first",
            path.display(),
            beside.display()
        );
        return Ended::Refused;
    }
    if alone {
        let _ = writeln!(
            out,
            "read alone: a tail cut off between records, or another journal in its place, would not show"
        );
    }
    // A whole record that the key never marked is not a torn tail, and is not set aside as if it were.
    let mut whole = None;
    let done = head_for(path, with).and_then(|head| match head {
        Some(head) => {
            let key = check.key()?;
            if let Ok((_, Ok(Agreement::OneAhead), keyed)) =
                verify_file_with_keyed_head(path, &head, key.as_ref())
            {
                let spoilt = head::read(&head, key.as_ref()).is_ok_and(|held| held.other_spoilt);
                whole = (keyed != Keyed::No).then_some(spoilt);
            }
            set_aside_torn_tail_with_keyed_head(path, head, key.as_ref())
        }
        None => set_aside_torn_tail(path),
    });
    match done {
        Ok(None) => {
            let _ = writeln!(
                out,
                "{}: ends in a whole record; nothing to do",
                path.display()
            );
            Ended::Done
        }
        Ok(Some(aside)) if whole.is_some() => {
            let _ = writeln!(
                out,
                "a WHOLE record that the key never marked is now in {}, with anything that lay after it. It was the journal's last, written and not yet marked when power was lost, or it was put there without the key{}. Look at it before removing it",
                aside.display(),
                if whole == Some(true) {
                    ". The place where its mark would be held something that was no mark: a mark cut short as it was written, or one that was spoilt afterwards; if no power was lost, the record may have been the journal's own, marked and acted on"
                } else {
                    ""
                }
            );
            Ended::Done
        }
        Ok(Some(aside)) => {
            let _ = writeln!(out, "the torn tail is now in {}", aside.display());
            Ended::Done
        }
        Err(why) => {
            let _ = writeln!(out, "{why}");
            Ended::Refused
        }
    }
}

/// Give a journal that was begun without a head file one, and say so.
pub fn give(path: &Path, head: Option<&Path>, check: Check, mut out: impl Write) -> Ended {
    let head = head.map_or_else(|| head_beside(path), Path::to_path_buf);
    match check
        .key()
        .and_then(|key| give_keyed_head(path, &head, key.as_ref()))
    {
        Ok(mark) => {
            let _ = writeln!(
                out,
                "{}: holds the head of {} as it stands: {} record(s). Whether anything was cut off before now, it cannot say",
                head.display(),
                path.display(),
                mark.count
            );
            Ended::Done
        }
        Err(why) => {
            let _ = writeln!(out, "{why}");
            Ended::Refused
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NAMED;
    use serde_json::Value;

    /// The events that name by a digest what is not kept beside the journal: a policy, a
    /// manifest, a model's file, a thing.
    const ELSEWHERE: [&str; 9] = [
        "policy_loaded",
        "actor_started",
        "model_named",
        "thing_kept",
        "thing_given",
        "thing_dropped",
        "thing_entered",
        "thing_left",
        "file_out_held",
    ];

    /// An event added to the profile that names something kept, and is not looked at here,
    /// would have what it names changed with nothing said.
    #[test]
    fn every_event_that_names_what_is_kept_beside_the_journal_is_looked_at() {
        let profile: Value =
            serde_json::from_str(include_str!("../../../profile/pscript-events.json")).unwrap();
        let events = profile["events"].as_object().unwrap();
        assert!(events.len() > 30, "the profile looks cut short");
        for (kind, event) in events {
            let mut names: Vec<&str> = ["fields", "may"]
                .iter()
                .filter_map(|part| event.get(*part)?.as_object())
                .flatten()
                .filter(|(_, is)| is.as_str().is_some_and(|is| is.starts_with("digest")))
                .map(|(name, _)| name.as_str())
                .collect();
            names.sort_unstable();
            let looked = NAMED.iter().find(|(name, _)| name == kind).map(|found| {
                let mut fields = found.1.to_vec();
                fields.sort_unstable();
                fields
            });
            if ELSEWHERE.contains(&kind.as_str()) || names.is_empty() {
                assert_eq!(looked, None, "{kind}");
            } else {
                assert_eq!(looked, Some(names), "{kind}");
            }
        }
        for (kind, _) in NAMED {
            assert!(
                events.contains_key(*kind),
                "{kind} is no event of the profile"
            );
        }
    }
}
