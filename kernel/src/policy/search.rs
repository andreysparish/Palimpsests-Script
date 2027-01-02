//! Who may search what is kept to be read: the collections of a run's knowledge.
//!
//! A run may have collections of texts beside it, which a program of the
//! run searches (not the kernel, and not an actor). An actor asks the
//! kernel; a rule says which actor may search which collection, what the
//! one who asked comes to carry for having been answered, and how many
//! passages an answer may have:
//!
//! ```toml
//! [[allow.search]]
//! actor = ["analyst"]
//! collection = "laws"
//! labels = ["law"]            # marks, as on a file that comes in; none if left out
//! returns_untrusted = true    # as of a tool; true if left out
//! max_passages = 8            # 1 to 64; 8 if left out
//! ```
//!
//! The first rule that names the actor and the collection decides. A
//! policy with no such rule is the policy it was before there were any:
//! its digest does not change.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::{bad, flag, integer, labels, names, only, tables, text, Finding, Names, Policy};
use crate::error::Error;
use crate::model::{is_file_name, ActorManifest};

/// The most passages a rule can let an answer have, and how many one has that does not say.
pub const MAX_PASSAGES: i64 = 64;
pub const PASSAGES: i64 = 8;
/// The longest a collection's name is.
pub const MAX_COLLECTION: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRule {
    pub actors: Names,
    pub collection: String,
    /// What one who was answered comes to carry besides.
    pub labels: Names,
    /// What is found counts as outside data.
    pub returns_untrusted: bool,
    pub max_passages: i64,
}

/// Whether a text names a collection: 1 to 64 of a-z, 0-9 and `. _ -`,
/// beginning and ending with a letter or a digit, with no two dots
/// together, and not a name some system takes for a device. A collection
/// is a directory beside the run, and its name is in a label: it is one
/// name everywhere, and a directory's name on every system.
pub fn is_collection(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    (1..=MAX_COLLECTION).contains(&name.len())
        && name
            .bytes()
            .all(|b| plain(b) || matches!(b, b'.' | b'_' | b'-'))
        && name.bytes().next().is_some_and(plain)
        && name.bytes().last().is_some_and(plain)
        && !name.contains("..")
        && is_file_name(name)
}

/// Whether a rule's labels are ones the parser would have let it have.
fn labelled(rule: &SearchRule) -> bool {
    rule.labels.len() <= super::MAX_RULE_LABELS
        && rule.labels.iter().all(|label| {
            (1..=super::MAX_LABEL).contains(&label.chars().count())
                && super::is_label_text(label)
                && !label.contains('*')
                && !label.starts_with(crate::model::UNTRUSTED_PREFIX)
        })
}

/// The rules under `allow.search`.
pub(super) fn parse(allow: &Map<String, Value>) -> Result<Vec<SearchRule>, Error> {
    let mut rules = Vec::new();
    for (i, rule) in tables(allow.get("search"), "allow.search")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.search[{i}]");
        only(
            rule,
            &[
                "actor",
                "collection",
                "labels",
                "returns_untrusted",
                "max_passages",
            ],
            &place,
        )?;
        let collection = text(rule, "collection", &place)?;
        if !is_collection(collection) {
            return Err(bad(format!(
                "{place}: `collection` is a name of 1 to {MAX_COLLECTION} of a-z, 0-9 and . _ -, beginning and ending with a letter or a digit"
            )));
        }
        let max_passages = match rule.get("max_passages") {
            None => PASSAGES,
            Some(value) => integer(value)
                .filter(|most| (1..=MAX_PASSAGES).contains(most))
                .ok_or_else(|| {
                    bad(format!(
                        "{place}: `max_passages` is a whole number from 1 to {MAX_PASSAGES}"
                    ))
                })?,
        };
        rules.push(SearchRule {
            actors: names(rule.get("actor"), &place)?,
            collection: collection.to_string(),
            labels: labels(rule, "labels", false, &place)?,
            returns_untrusted: flag(rule, "returns_untrusted", true, &place)?,
            max_passages,
        });
    }
    Ok(rules)
}

/// The rules as the policy's digest has them.
pub(super) fn digested(rules: &[SearchRule]) -> Value {
    let rule = |r: &SearchRule| {
        json!([
            r.actors,
            r.collection,
            r.labels,
            r.returns_untrusted,
            r.max_passages
        ])
    };
    json!(rules.iter().map(rule).collect::<Vec<_>>())
}

/// What is wrong with the rules before a run: an actor nobody is, a rule
/// that is never come to, a rule made without the parser that the parser
/// would not have made.
pub(super) fn check(
    policy: &Policy,
    actors: &BTreeMap<&str, &ActorManifest>,
    found: &mut Vec<Finding>,
) {
    for (i, rule) in policy.searches.iter().enumerate() {
        let place = format!("allow.search[{i}]");
        for id in rule.actors.iter() {
            if !actors.contains_key(id.as_str()) {
                found.push(Finding {
                    code: "unknown-actor",
                    text: format!("{place}: no actor named {id:?}"),
                });
            }
        }
        if !is_collection(&rule.collection)
            || rule.actors.is_empty()
            || !(1..=MAX_PASSAGES).contains(&rule.max_passages)
            || !labelled(rule)
        {
            found.push(Finding {
                code: "bad-rule",
                text: format!(
                    "{place}: its collection, its labels or its passages are not ones a rule can have"
                ),
            });
        }
        let before = policy.searches[..i].iter().position(|first| {
            first.collection == rule.collection && rule.actors.is_subset(&first.actors)
        });
        if let Some(k) = before {
            found.push(Finding {
                code: "shadowed-rule",
                text: format!("{place}: never applies where allow.search[{k}] matches first"),
            });
        }
    }
}

impl Policy {
    /// The first rule that lets this actor search this collection.
    pub fn search_rule(&self, actor: &str, collection: &str) -> Option<usize> {
        self.searches
            .iter()
            .position(|r| r.actors.contains(actor) && r.collection == collection)
    }
}

/// What is held for an operator unless its actor carries a mark is not written out unheld
/// for one that does: a mark is not a way out of being held. As for messages. Nor is
/// size: what a rule holds is not let out unheld by a later one for being made larger.
pub(super) fn held_out(policy: &Policy, found: &mut Vec<Finding>) {
    let meet = |a: &super::Names, b: &super::Names| {
        a.iter().any(|one| {
            b.iter().any(|other| {
                crate::model::type_matches(one, other) || crate::model::type_matches(other, one)
            })
        })
    };
    for (i, first) in policy.files_out.iter().enumerate() {
        for (k, later) in policy.files_out.iter().enumerate().skip(i + 1) {
            let same = !first.actors.is_disjoint(&later.actors) && meet(&first.types, &later.types);
            if same && !first.not_with.is_empty() && first.hold && !later.hold {
                found.push(Finding {
                    code: "weaker-after",
                    text: format!(
                        "allow.file_out[{k}]: lets out unheld what allow.file_out[{i}] holds, for an actor that carries what that rule names"
                    ),
                });
            }
            if same && first.hold && !later.hold && later.max_bytes > first.max_bytes {
                found.push(Finding {
                    code: "weaker-after",
                    text: format!(
                        "allow.file_out[{k}]: lets out unheld, when it is made larger, what allow.file_out[{i}] holds"
                    ),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(rule: SearchRule) -> Vec<&'static str> {
        let worker =
            crate::model::parse_manifest(&json!({"actor": {"id": "worker", "class": "tool"}}))
                .unwrap();
        let mut policy = super::super::parse_policy(&json!({"version": 1})).unwrap();
        policy.searches = vec![rule];
        super::super::check(&policy, &[worker])
            .into_iter()
            .map(|finding| finding.code)
            .collect()
    }

    #[test]
    fn a_rule_that_lets_out_unheld_what_one_before_it_holds_is_named_with_the_one_it_weakens() {
        let rule = |hold: bool, not_with: &[&str]| crate::policy::FileOutRule {
            actors: Names::from(["worker".to_string()]),
            types: Names::from(["text/plain".to_string()]),
            max_bytes: 9,
            not_with: not_with.iter().map(|label| label.to_string()).collect(),
            hold,
            vouch: Names::new(),
        };
        let mut policy = super::super::parse_policy(&json!({"version": 1})).unwrap();
        // The third lets out unheld what the second holds; the first holds no one back for a mark.
        policy.files_out = vec![
            rule(true, &[]),
            rule(true, &["untrusted:*"]),
            rule(false, &[]),
        ];
        let mut found = Vec::new();
        held_out(&policy, &mut found);
        let texts: Vec<&str> = found.iter().map(|finding| finding.text.as_str()).collect();
        assert_eq!(
            texts,
            ["allow.file_out[2]: lets out unheld what allow.file_out[1] holds, for an actor that carries what that rule names"]
        );
        // Made larger, a thing would go by a later rule that takes larger ones: that is a way out too.
        policy.files_out = vec![rule(true, &[]), rule(true, &[]), rule(false, &[])];
        policy.files_out[2].max_bytes = 10;
        let mut found = Vec::new();
        held_out(&policy, &mut found);
        let texts: Vec<&str> = found.iter().map(|finding| finding.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "allow.file_out[2]: lets out unheld, when it is made larger, what allow.file_out[0] holds",
                "allow.file_out[2]: lets out unheld, when it is made larger, what allow.file_out[1] holds"
            ]
        );
        assert_eq!(found[0].code, "weaker-after");
    }

    #[test]
    fn a_rule_made_without_the_parser_is_held_to_what_the_parser_holds_one_to() {
        let good = SearchRule {
            actors: Names::from(["worker".to_string()]),
            collection: "laws".into(),
            labels: Names::from(["law".to_string()]),
            returns_untrusted: true,
            max_passages: 8,
        };
        assert!(found(good.clone()).is_empty());
        let labels = |labels: &[&str]| SearchRule {
            labels: labels.iter().map(|label| label.to_string()).collect(),
            ..good.clone()
        };
        let many: Vec<String> = (0..33).map(|n| n.to_string()).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        for wrong in [
            SearchRule {
                actors: Names::new(),
                ..good.clone()
            },
            SearchRule {
                max_passages: 0,
                ..good.clone()
            },
            SearchRule {
                max_passages: 65,
                ..good.clone()
            },
            SearchRule {
                collection: "Laws".into(),
                ..good.clone()
            },
            labels(&["untrusted:x"]),
            labels(&["a*"]),
            labels(&[""]),
            labels(&["x".repeat(201).as_str()]),
            labels(&[" a"]),
            labels(&many),
        ] {
            assert_eq!(found(wrong.clone()), ["bad-rule"], "{wrong:?}");
        }
        assert!(found(labels(&["x".repeat(200).as_str()])).is_empty());
    }

    #[test]
    fn a_collection_is_named_as_a_directory_is_on_every_system() {
        for name in ["laws", "a", "a.b_c-1", "x".repeat(64).as_str(), "2026"] {
            assert!(is_collection(name), "{name}");
        }
        for name in [
            "",
            ".a",
            "a.",
            "-a",
            "a-",
            "_a",
            "a_",
            "a..b",
            "A",
            "a/b",
            "a b",
            "nul",
            "con.x",
            "com1",
            "lpt9.txt",
            "aux",
            "x".repeat(65).as_str(),
            "\u{0663}",
            "a\n",
        ] {
            assert!(!is_collection(name), "{name:?}");
        }
    }
}
