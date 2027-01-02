//! What a run's policy lets, as the window shows it.
//!
//! A packed run carries its policy whole, and that is the one the kernel
//! holds it to. The program that makes runs reads it as the kernel does and
//! gives it rule by rule (`pscript rules`); this asks it to, for a run the
//! window made, and passes on what it said with every name cut and cleaned.
//! Nothing is decided by it, here or in the page: it is shown.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::control::Places;
use crate::held::plain;
use crate::make::printed;
use crate::{shown, Failed};

/// The most letters of a name that are passed on, the most names of one rule, and the most
/// rules of one kind.
const NAME_AT_MOST: usize = 200;
const NAMES_AT_MOST: usize = 64;
const RULES_AT_MOST: usize = 200;
/// The most letters that are passed on of what a rule asks of a source: as many as a rule
/// can write, so that what is shown is all of it.
const ASKED_AT_MOST: usize = 8000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    #[serde(default)]
    pub from: Vec<String>,
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default)]
    pub schema: String,
    /// It waits for a person before it is delivered.
    #[serde(default)]
    pub hold: bool,
    /// A sender that carries one of these marks has nothing let through by this rule.
    #[serde(default)]
    pub not_with: Vec<String>,
    /// What a person may take off what this rule holds, vouching for it.
    #[serde(default)]
    pub vouch: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    #[serde(default)]
    pub area: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub writers: Vec<String>,
    #[serde(default)]
    pub readers: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileIn {
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub max_bytes: u64,
    /// Not taken as it is: what makes it into something else, and into what.
    #[serde(default)]
    pub by: Option<String>,
    #[serde(default)]
    pub makes: Option<String>,
    /// The most that may be made of it.
    #[serde(default)]
    pub max_made_bytes: Option<u64>,
    #[serde(default)]
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOut {
    #[serde(default)]
    pub actors: Vec<String>,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub max_bytes: u64,
    /// It waits for a person before it is written out.
    #[serde(default)]
    pub hold: bool,
    #[serde(default)]
    pub not_with: Vec<String>,
    #[serde(default)]
    pub vouch: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tool {
    #[serde(default)]
    pub actors: Vec<String>,
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub returns_untrusted: bool,
}

/// Who may ask what of a source of records outside the run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    #[serde(default)]
    pub actors: Vec<String>,
    #[serde(default)]
    pub source: String,
    /// The name of what the rule writes; none where the actor writes what it asks.
    #[serde(default)]
    pub query: Option<String>,
    /// What the rule writes, in the source's own language.
    #[serde(default)]
    pub sql: Option<String>,
    /// What the actor gives for it, each with its kind.
    #[serde(default)]
    pub params: Vec<String>,
    #[serde(default)]
    pub max_rows: u64,
    #[serde(default)]
    pub returns_untrusted: bool,
    #[serde(default)]
    pub labels: Vec<String>,
    /// What one who asks must not carry.
    #[serde(default)]
    pub not_with: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Search {
    #[serde(default)]
    pub actors: Vec<String>,
    #[serde(default)]
    pub collection: String,
    #[serde(default)]
    pub max_passages: u64,
    #[serde(default)]
    pub returns_untrusted: bool,
    /// What one who was answered comes to carry besides.
    #[serde(default)]
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thing {
    #[serde(default)]
    pub actors: Vec<String>,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub max_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signal {
    #[serde(default)]
    pub from: Vec<String>,
    #[serde(default)]
    pub signal: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopRequest {
    #[serde(default)]
    pub from: Vec<String>,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default)]
    pub levels: Vec<String>,
}

/// What the kernel does by itself: to whom, how, and when: a count gone over within a time,
/// or a signal raised.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub budget: Option<String>,
    #[serde(default)]
    pub over: u64,
    #[serde(default)]
    pub window_ms: u64,
    #[serde(default)]
    pub signal: Option<String>,
}

/// A policy, rule by rule, in the order its rules were written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    /// What the kernel names the policy by when the run begins.
    #[serde(default)]
    pub digest: String,
    /// Rules there are that are not among these.
    #[serde(default)]
    pub more: u64,
    /// Names there are, in these rules, that are not among those given with them. While
    /// either is more than none, what is not shown cannot be said not to be let.
    #[serde(default)]
    pub names_more: u64,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub boards: Vec<Board>,
    #[serde(default)]
    pub files_in: Vec<FileIn>,
    #[serde(default)]
    pub files_out: Vec<FileOut>,
    #[serde(default)]
    pub tools: Vec<Tool>,
    #[serde(default)]
    pub searches: Vec<Search>,
    #[serde(default)]
    pub queries: Vec<Query>,
    #[serde(default)]
    pub things: Vec<Thing>,
    #[serde(default)]
    pub signals: Vec<Signal>,
    #[serde(default)]
    pub stop_requests: Vec<StopRequest>,
    #[serde(default)]
    pub stops: Vec<Stop>,
}

fn name(text: &mut String) {
    *text = plain(&shown(text, NAME_AT_MOST));
}

/// Cut a rule's names to what is passed on, and say how many were left out.
fn names(list: &mut Vec<String>) -> u64 {
    let left = list.len().saturating_sub(NAMES_AT_MOST) as u64;
    list.truncate(NAMES_AT_MOST);
    list.iter_mut().for_each(name);
    left
}

fn maybe(text: &mut Option<String>) {
    if let Some(text) = text {
        name(text);
    }
}

/// Cut a kind of rule to what is passed on, and say how many were left out.
fn some<T>(rules: &mut Vec<T>) -> u64 {
    let left = rules.len().saturating_sub(RULES_AT_MOST) as u64;
    rules.truncate(RULES_AT_MOST);
    left
}

/// What pscript printed, as a policy's rules: no more of them than are passed on, each name
/// cut, with nothing in it that moves a cursor or is not seen.
pub fn read(printed: &str) -> Result<Rules, Failed> {
    let mut rules: Rules = serde_json::from_str(printed).map_err(|error| {
        Failed::new(
            "rules",
            format!("what pscript printed is not what a policy lets: {error}"),
        )
    })?;
    if rules.digest.len() != 64 || !rules.digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failed::new(
            "rules",
            "what pscript printed names no policy by its digest",
        ));
    }
    let left = some(&mut rules.messages)
        + some(&mut rules.boards)
        + some(&mut rules.files_in)
        + some(&mut rules.files_out)
        + some(&mut rules.tools)
        + some(&mut rules.searches)
        + some(&mut rules.queries)
        + some(&mut rules.things)
        + some(&mut rules.signals)
        + some(&mut rules.stop_requests)
        + some(&mut rules.stops);
    rules.more = rules.more.saturating_add(left);
    let mut cut = 0u64;
    for rule in &mut rules.messages {
        cut += names(&mut rule.from);
        cut += names(&mut rule.to);
        name(&mut rule.schema);
        cut += names(&mut rule.not_with);
        cut += names(&mut rule.vouch);
    }
    for rule in &mut rules.boards {
        name(&mut rule.area);
        name(&mut rule.mode);
        cut += names(&mut rule.writers);
        cut += names(&mut rule.readers);
    }
    for rule in &mut rules.files_in {
        name(&mut rule.to);
        name(&mut rule.schema);
        cut += names(&mut rule.types);
        maybe(&mut rule.by);
        maybe(&mut rule.makes);
        cut += names(&mut rule.labels);
    }
    for rule in &mut rules.files_out {
        cut += names(&mut rule.actors);
        cut += names(&mut rule.types);
        cut += names(&mut rule.not_with);
        cut += names(&mut rule.vouch);
    }
    for rule in &mut rules.tools {
        cut += names(&mut rule.actors);
        name(&mut rule.tool);
    }
    for rule in &mut rules.searches {
        cut += names(&mut rule.actors);
        name(&mut rule.collection);
        cut += names(&mut rule.labels);
    }
    for rule in &mut rules.queries {
        cut += names(&mut rule.actors);
        name(&mut rule.source);
        maybe(&mut rule.query);
        if let Some(asked) = &mut rule.sql {
            *asked = plain(&shown(asked, ASKED_AT_MOST));
        }
        cut += names(&mut rule.params);
        cut += names(&mut rule.labels);
        cut += names(&mut rule.not_with);
    }
    for rule in &mut rules.things {
        cut += names(&mut rule.actors);
        cut += names(&mut rule.types);
    }
    for rule in &mut rules.signals {
        cut += names(&mut rule.from);
        name(&mut rule.signal);
    }
    for rule in &mut rules.stop_requests {
        cut += names(&mut rule.from);
        cut += names(&mut rule.targets);
        cut += names(&mut rule.levels);
    }
    for rule in &mut rules.stops {
        name(&mut rule.target);
        name(&mut rule.level);
        maybe(&mut rule.budget);
        maybe(&mut rule.signal);
    }
    rules.names_more = rules.names_more.saturating_add(cut);
    Ok(rules)
}

/// What the policy of a run lets: the one the run carries as it was packed.
pub fn described(pscript: &Path, places: &Places) -> Result<Rules, Failed> {
    read(&printed(
        "rules",
        Command::new(pscript)
            .arg("rules")
            .arg(places.directory.join("run.json")),
        Duration::from_secs(30),
    )?)
}

/// Whether a text names a profile as profiles are named: small letters, figures and hyphens,
/// beginning with a letter. Nothing that could be taken for an option, or a path.
pub fn is_profile(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// What is asked of pscript for the policy a run of a profile would carry: as where a run
/// is made of it, for so many files, remembering or not, asking before it writes out or not.
pub fn asked(
    profile: &str,
    files: Option<u32>,
    remember: Option<u32>,
    ask_out: bool,
) -> Result<Vec<String>, Failed> {
    if !is_profile(profile) {
        return Err(Failed::new("rules", "that is not the name of a profile"));
    }
    let mut args = vec!["rules".to_string(), "--profile".into(), profile.into()];
    if let Some(files) = files {
        args.push("--files".into());
        args.push(files.to_string());
    }
    if let Some(remember) = remember {
        args.push("--remember".into());
        args.push(remember.to_string());
    }
    if ask_out {
        args.push("--ask-before-out".into());
    }
    Ok(args)
}

/// What the policy of a run made of a profile would let, before any is made: nothing is
/// made by it. What cannot be asked of the profile is refused by pscript, as where a run is.
pub fn of_profile(
    pscript: &Path,
    profile: &str,
    files: Option<u32>,
    remember: Option<u32>,
    ask_out: bool,
) -> Result<Rules, Failed> {
    read(&printed(
        "rules",
        Command::new(pscript).args(asked(profile, files, remember, ask_out)?),
        Duration::from_secs(30),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_s_rules_are_asked_for_as_a_run_of_it_would_be_made() {
        assert_eq!(
            asked("documents", None, None, false).unwrap(),
            ["rules", "--profile", "documents"]
        );
        assert_eq!(
            asked("documents", Some(200), Some(6), true).unwrap(),
            [
                "rules",
                "--profile",
                "documents",
                "--files",
                "200",
                "--remember",
                "6",
                "--ask-before-out"
            ]
        );
        for name in [
            "",
            "--profile",
            "-x",
            "../documents",
            "Documents",
            "docu ments",
            "9lives",
            "документи",
        ] {
            let refused = asked(name, None, None, false).unwrap_err();
            assert!(refused.why.contains("not the name of a profile"), "{name}");
        }
        assert!(!is_profile(&"a".repeat(65)));
        assert!(is_profile("two-pass2"));
    }

    const DIGEST: &str = "bb1887fe50237936ba56c4d27af1f2d772eb226baaf3ea901c550c2312bf9cac";

    #[test]
    fn what_a_rule_asks_of_a_source_is_passed_on_whole_and_cleaned() {
        let long = format!("select 1 {} union select secret", "x".repeat(7000));
        let printed = serde_json::json!({
            "digest": DIGEST,
            "more": 0,
            "queries": [
                {"actors": ["rea\u{1b}[2Jder"], "source": "claims", "query": "by_no", "sql": long,
                 "params": ["no: integer"], "max_rows": 7, "returns_untrusted": true,
                 "labels": ["client"], "not_with": ["untrusted:*"]},
                {"actors": ["reader"], "source": "cla\u{202e}ims", "query": null, "sql": null,
                 "max_rows": 50, "returns_untrusted": false},
                {"actors": ["reader"], "source": "claims", "query": "q", "sql": "select\u{202e} 1\n  from t"},
            ],
        })
        .to_string();
        let rules = read(&printed).unwrap();
        let [named, free, odd] = &rules.queries[..] else {
            panic!("{rules:?}");
        };
        // All of what is asked, to its end: a rule can write no more than is passed on.
        assert_eq!(named.sql.as_deref(), Some(long.as_str()));
        assert!(!named.actors[0].contains('\u{1b}'));
        assert_eq!(named.params, ["no: integer"]);
        assert_eq!(
            (named.not_with.as_slice(), named.max_rows),
            (&["untrusted:*".to_string()][..], 7)
        );
        assert!((free.query.is_none() && free.sql.is_none()) && !free.returns_untrusted);
        assert!(!free.source.contains('\u{202e}'), "{:?}", free.source);
        // What turns the order of letters is shown as what it is; a new line stays one.
        let asked = odd.sql.as_deref().unwrap();
        assert!(
            !asked.contains('\u{202e}') && asked.contains("\n  from t"),
            "{asked:?}"
        );
        assert_eq!((rules.more, rules.names_more), (0, 0));
    }

    #[test]
    fn what_a_policy_lets_is_read_rule_by_rule_with_every_name_cleaned() {
        let printed = serde_json::json!({
            "digest": DIGEST,
            "more": 0,
            "messages": [{"from": ["rea\u{1b}[2Jder"], "to": ["che\u{202e}cker"], "schema": "summary/1",
                          "hold": true, "not_with": ["untrusted:*"]}],
            "boards": [{"area": "said-before", "mode": "latest", "writers": ["reader"], "readers": ["reader"]}],
            "files_in": [{"to": "reader", "schema": "document/1", "types": ["application/pdf"],
                          "max_bytes": 50_000_000u64, "by": "pdf", "makes": "text/markdown",
                          "max_made_bytes": 8000, "labels": ["seen"]}],
            "files_out": [{"actors": ["checker", "reader"], "types": ["text/markdown"], "max_bytes": 100_000,
                           "hold": true, "not_with": []}],
            "stop_requests": [{"from": ["checker"], "targets": ["reader"], "levels": ["pause"]}],
            "stops": [{"target": "@all", "level": "pause", "budget": "messages", "over": 21,
                       "window_ms": 60_000, "signal": null}],
        })
        .to_string();
        let rules = read(&printed).unwrap();
        assert_eq!(rules.digest, DIGEST);
        let message = &rules.messages[0];
        assert!(!message.from[0].contains('\u{1b}'));
        assert_eq!(message.to, ["che\\u{202e}cker"]);
        assert!(message.hold);
        assert_eq!(rules.boards[0].area, "said-before");
        assert_eq!(rules.files_in[0].by.as_deref(), Some("pdf"));
        assert_eq!(rules.files_in[0].max_made_bytes, Some(8000));
        assert_eq!(rules.files_in[0].labels, ["seen"]);
        assert_eq!(rules.names_more, 0);
        assert!(rules.files_out[0].hold);
        assert_eq!(rules.stops[0].over, 21);
        assert_eq!(rules.stops[0].signal, None);
        // Kinds of rule that an earlier pscript does not speak of are none.
        assert!(
            rules.tools.is_empty()
                && rules.searches.is_empty()
                && rules.signals.is_empty()
                && rules.queries.is_empty()
        );
    }

    #[test]
    fn no_more_is_passed_on_than_is_shown_and_what_is_no_policy_is_said_to_be_none() {
        let many: Vec<_> = (0..RULES_AT_MOST + 5)
            .map(|n| serde_json::json!({"from": [format!("a{n}")], "to": ["b"], "schema": "s/1"}))
            .collect();
        let wide: Vec<String> = (0..NAMES_AT_MOST + 9).map(|n| format!("w{n}")).collect();
        let printed = serde_json::json!({
            "digest": DIGEST,
            "more": 2,
            "names_more": 4,
            "messages": many,
            "stop_requests": [{"from": wide, "targets": ["x".repeat(5000)], "levels": ["pause"]}],
        })
        .to_string();
        let rules = read(&printed).unwrap();
        assert_eq!(rules.messages.len(), RULES_AT_MOST);
        assert_eq!(rules.more, 7);
        assert_eq!(rules.stop_requests[0].from.len(), NAMES_AT_MOST);
        // Names that were cut are counted, with those pscript said it cut.
        assert_eq!(rules.names_more, 9 + 4);
        assert!(rules.stop_requests[0].targets[0].chars().count() <= NAME_AT_MOST + 1);
        for odd in [
            "",
            "[]",
            "{}",
            r#"{"digest": "short"}"#,
            r#"{"digest": 3}"#,
            "ok: policy",
        ] {
            assert_eq!(read(odd).unwrap_err().what, "rules", "{odd}");
        }
        let odd = format!(r#"{{"digest": "{DIGEST}", "messages": 3}}"#);
        assert_eq!(read(&odd).unwrap_err().what, "rules");
    }
}
