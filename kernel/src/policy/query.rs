//! Who may ask what of a source of records outside the run: a database of
//! whoever runs it.
//!
//! A run may be given sources: places where records are kept, which a
//! program of the run reads (not the kernel, and not an actor). An actor
//! asks the kernel; a rule says which actor may ask which source what,
//! what the one who asked comes to carry for having been answered, and
//! how many rows an answer may have. What may be asked is written in the
//! rule, in the source's own language, with places for what the actor
//! gives, each of a kind:
//!
//! ```toml
//! [[allow.query]]
//! actor = ["analyst"]
//! source = "claims"
//! query = "by_policy"
//! sql = "select no, opened, state from claims where policy = %(policy)s"
//! params = { policy = "text" }   # text, integer or boolean; none if left out
//! labels = ["client"]            # marks, as on a file that comes in
//! not_with = ["untrusted:@in"]   # one who carries such a mark is passed over by this rule
//! returns_untrusted = true       # as of a tool; true if left out
//! max_rows = 50                  # 1 to 1000; 50 if left out
//! ```
//!
//! Or the rule lets the actor write what it asks itself:
//!
//! ```toml
//! [[allow.query]]
//! actor = ["analyst"]
//! source = "claims"
//! free = true
//! ```
//!
//! The first rule that names the actor, the source and the query (or, for
//! one the actor writes, that is `free`), and that does not pass the actor
//! over for what it carries, decides. An actor that carries what is from
//! outside may ask unless a rule says otherwise with `not_with`: what it
//! read can be in what it asks. The kernel does not read
//! the source's language: that nothing is changed by what is asked is the
//! work of the program that asks the source, and of the rights of the
//! account it asks with. A policy with no such rule is the policy it was
//! before there were any: its digest does not change.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::search::is_collection;
use super::{
    bad, flag, integer, kept_back, labels, names, only, tables, text, Finding, Names, Policy,
};
use crate::error::Error;
use crate::model::ActorManifest;

/// The most rows a rule can let an answer have, and how many one has that does not say.
pub const MAX_ROWS: i64 = 1000;
pub const ROWS: i64 = 50;
/// The longest a query's or a parameter's name is, and the most parameters a query takes.
pub const MAX_QUERY_NAME: usize = 64;
pub const MAX_PARAMS: usize = 16;
/// The most characters what is asked of a source has, written in a rule or by an actor.
pub const MAX_SQL: usize = 8000;

/// The kind of a thing an actor gives for a place in a query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Integer,
    Boolean,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Integer => "integer",
            Kind::Boolean => "boolean",
        }
    }

    fn of(word: &str) -> Option<Kind> {
        [Kind::Text, Kind::Integer, Kind::Boolean]
            .into_iter()
            .find(|kind| kind.word() == word)
    }
}

/// A query written in a rule: its name, what is asked, and what the actor gives for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    pub sql: String,
    pub params: BTreeMap<String, Kind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryRule {
    pub actors: Names,
    pub source: String,
    /// `None`: the actor writes what it asks.
    pub query: Option<Named>,
    /// What one who was answered comes to carry besides.
    pub labels: Names,
    /// What is read counts as outside data.
    pub returns_untrusted: bool,
    pub max_rows: i64,
    /// Labels, or the beginnings of labels, that one who asks must not carry: the rule
    /// passes over one who does.
    pub not_with: Names,
}

/// Whether a text names a query or a parameter: 1 to 64 of a-z, 0-9 and `_`, beginning with a letter.
pub fn is_query_name(name: &str) -> bool {
    (1..=MAX_QUERY_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && name.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
}

/// Whether a text can be what is asked of a source: something, and no longer than is taken.
pub fn is_sql(sql: &str) -> bool {
    (1..=MAX_SQL).contains(&sql.chars().count())
}

/// Whether a rule's labels are ones the parser would have let it have.
fn labelled(rule: &QueryRule) -> bool {
    rule.labels.len() <= super::MAX_RULE_LABELS
        && rule.labels.iter().all(|label| {
            (1..=super::MAX_LABEL).contains(&label.chars().count())
                && super::is_label_text(label)
                && !label.contains('*')
                && !label.starts_with(crate::model::UNTRUSTED_PREFIX)
        })
}

/// Whether a rule's query is one the parser would have let it have.
fn asked(query: &Named) -> bool {
    is_query_name(&query.name)
        && is_sql(&query.sql)
        && query.params.len() <= MAX_PARAMS
        && query.params.keys().all(|name| is_query_name(name))
}

/// The query a rule writes, from its `query`, `sql` and `params`.
fn named(rule: &Map<String, Value>, place: &str) -> Result<Named, Error> {
    let name = text(rule, "query", place)?;
    if !is_query_name(name) {
        return Err(bad(format!(
            "{place}: `query` is a name of 1 to {MAX_QUERY_NAME} of a-z, 0-9 and _, beginning with a letter"
        )));
    }
    let sql = text(rule, "sql", place)?;
    if !is_sql(sql) {
        return Err(bad(format!(
            "{place}: `sql` is a text of 1 to {MAX_SQL} characters"
        )));
    }
    let wrong = || {
        bad(format!(
            "{place}: `params` is a table of up to {MAX_PARAMS} names, each of 1 to {MAX_QUERY_NAME} of a-z, 0-9 and _, beginning with a letter, and each \"text\", \"integer\" or \"boolean\""
        ))
    };
    let mut params = BTreeMap::new();
    match rule.get("params") {
        None => {}
        Some(Value::Object(table)) if table.len() <= MAX_PARAMS => {
            for (name, kind) in table {
                let kind = kind.as_str().and_then(Kind::of).ok_or_else(wrong)?;
                if !is_query_name(name) {
                    return Err(wrong());
                }
                params.insert(name.clone(), kind);
            }
        }
        Some(_) => return Err(wrong()),
    }
    Ok(Named {
        name: name.to_string(),
        sql: sql.to_string(),
        params,
    })
}

/// The rules under `allow.query`.
pub(super) fn parse(allow: &Map<String, Value>) -> Result<Vec<QueryRule>, Error> {
    let mut rules = Vec::new();
    for (i, rule) in tables(allow.get("query"), "allow.query")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.query[{i}]");
        only(
            rule,
            &[
                "actor",
                "source",
                "query",
                "sql",
                "params",
                "free",
                "labels",
                "returns_untrusted",
                "max_rows",
                "not_with",
            ],
            &place,
        )?;
        let source = text(rule, "source", &place)?;
        if !is_collection(source) {
            return Err(bad(format!(
                "{place}: `source` is a name of 1 to {} of a-z, 0-9 and . _ -, beginning and ending with a letter or a digit",
                super::search::MAX_COLLECTION
            )));
        }
        let query = if flag(rule, "free", false, &place)? {
            if ["query", "sql", "params"]
                .iter()
                .any(|key| rule.contains_key(*key))
            {
                return Err(bad(format!(
                    "{place}: a rule that is `free` has no `query`, `sql` or `params`: the actor writes what it asks"
                )));
            }
            None
        } else {
            Some(named(rule, &place)?)
        };
        let max_rows = match rule.get("max_rows") {
            None => ROWS,
            Some(value) => integer(value)
                .filter(|most| (1..=MAX_ROWS).contains(most))
                .ok_or_else(|| {
                    bad(format!(
                        "{place}: `max_rows` is a whole number from 1 to {MAX_ROWS}"
                    ))
                })?,
        };
        rules.push(QueryRule {
            actors: names(rule.get("actor"), &place)?,
            source: source.to_string(),
            query,
            labels: labels(rule, "labels", false, &place)?,
            returns_untrusted: flag(rule, "returns_untrusted", true, &place)?,
            max_rows,
            not_with: labels(rule, "not_with", true, &place)?,
        });
    }
    Ok(rules)
}

/// The rules as the policy's digest has them.
pub(super) fn digested(rules: &[QueryRule]) -> Value {
    let rule = |r: &QueryRule| {
        let query = r.query.as_ref().map(|query| {
            let params: Vec<Value> = query
                .params
                .iter()
                .map(|(name, kind)| json!([name, kind.word()]))
                .collect();
            json!([query.name, query.sql, params])
        });
        json!([
            r.actors,
            r.source,
            query,
            r.labels,
            r.returns_untrusted,
            r.max_rows,
            r.not_with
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
    for (i, rule) in policy.queries.iter().enumerate() {
        let place = format!("allow.query[{i}]");
        for id in rule.actors.iter() {
            if !actors.contains_key(id.as_str()) {
                found.push(Finding {
                    code: "unknown-actor",
                    text: format!("{place}: no actor named {id:?}"),
                });
            }
        }
        if !is_collection(&rule.source)
            || rule.actors.is_empty()
            || !(1..=MAX_ROWS).contains(&rule.max_rows)
            || !labelled(rule)
            || !rule.query.as_ref().is_none_or(asked)
        {
            found.push(Finding {
                code: "bad-rule",
                text: format!(
                    "{place}: its source, its query, its labels or its rows are not ones a rule can have"
                ),
            });
        }
        let name = |rule: &QueryRule| rule.query.as_ref().map(|query| query.name.clone());
        // One that passes some over, for what they carry, leaves them to the rules after it:
        // unless the one after passes the same over.
        let before = policy.queries[..i].iter().position(|first| {
            first.source == rule.source
                && name(first) == name(rule)
                && rule.actors.is_subset(&first.actors)
                && first.not_with.is_subset(&rule.not_with)
        });
        if let Some(k) = before {
            found.push(Finding {
                code: "shadowed-rule",
                text: format!("{place}: never applies where allow.query[{k}] matches first"),
            });
        }
    }
}

impl Policy {
    /// The first rule that lets this actor, carrying these labels, ask this source this
    /// query; with no name, one that lets the actor write what it asks. A rule that names one
    /// of the labels as not to be carried is passed over.
    pub fn query_rule<'a>(
        &self,
        actor: &str,
        source: &str,
        name: Option<&str>,
        labels: impl Iterator<Item = &'a String> + Clone,
    ) -> Option<usize> {
        self.queries.iter().position(|r| {
            r.fits(actor, source, name) && kept_back(&r.not_with, labels.clone()).is_empty()
        })
    }

    /// What of these labels the rules for this actor, source and query name as not to be
    /// carried; `None` if there is no such rule at all.
    pub fn query_kept_back<'a>(
        &self,
        actor: &str,
        source: &str,
        name: Option<&str>,
        labels: impl Iterator<Item = &'a String> + Clone,
    ) -> Option<Vec<String>> {
        let mut rules = self
            .queries
            .iter()
            .filter(|r| r.fits(actor, source, name))
            .peekable();
        rules.peek()?;
        let kept: std::collections::BTreeSet<String> = rules
            .flat_map(|r| kept_back(&r.not_with, labels.clone()))
            .collect();
        Some(kept.into_iter().collect())
    }
}

impl QueryRule {
    /// Whether this rule is for this actor, source and query, whatever the actor carries.
    fn fits(&self, actor: &str, source: &str, name: Option<&str>) -> bool {
        self.actors.contains(actor)
            && self.source == source
            && self.query.as_ref().map(|query| query.name.as_str()) == name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(rule: QueryRule) -> Vec<&'static str> {
        let worker =
            crate::model::parse_manifest(&json!({"actor": {"id": "worker", "class": "tool"}}))
                .unwrap();
        let mut policy = super::super::parse_policy(&json!({"version": 1})).unwrap();
        policy.queries = vec![rule];
        super::super::check(&policy, &[worker])
            .into_iter()
            .map(|finding| finding.code)
            .collect()
    }

    fn rule() -> QueryRule {
        QueryRule {
            actors: Names::from(["worker".to_string()]),
            source: "claims".into(),
            query: Some(Named {
                name: "by_no".into(),
                sql: "select 1".into(),
                params: BTreeMap::from([("no".to_string(), Kind::Integer)]),
            }),
            labels: Names::from(["client".to_string()]),
            returns_untrusted: true,
            max_rows: ROWS,
            not_with: Names::new(),
        }
    }

    #[test]
    fn a_rule_made_without_the_parser_that_the_parser_would_not_have_made_is_found() {
        assert_eq!(found(rule()), Vec::<&str>::new());
        let free = QueryRule {
            query: None,
            ..rule()
        };
        assert_eq!(found(free), Vec::<&str>::new());
        let with = |change: &dyn Fn(&mut QueryRule)| {
            let mut changed = rule();
            change(&mut changed);
            found(changed)
        };
        let asked = |change: &dyn Fn(&mut Named)| {
            with(&|rule| change(rule.query.as_mut().expect("the rule writes a query")))
        };
        let bad = ["bad-rule"];
        // Its labels.
        assert_eq!(
            with(&|rule| rule.labels = Names::from(["untrusted:x".to_string()])),
            bad
        );
        assert_eq!(
            with(&|rule| rule.labels = Names::from(["client*".to_string()])),
            bad
        );
        assert_eq!(
            with(&|rule| rule.labels = Names::from([String::new()])),
            bad
        );
        // What it asks.
        assert_eq!(asked(&|query| query.name = "By_no".into()), bad);
        assert_eq!(asked(&|query| query.name = "by_No".into()), bad);
        assert_eq!(asked(&|query| query.sql = String::new()), bad);
        assert_eq!(asked(&|query| query.sql = "s".repeat(MAX_SQL + 1)), bad);
        assert_eq!(
            asked(&|query| {
                query.params.insert("No".into(), Kind::Text);
            }),
            bad
        );
        assert_eq!(
            asked(&|query| {
                query.params = (0..=MAX_PARAMS)
                    .map(|n| (format!("p{n}"), Kind::Text))
                    .collect();
            }),
            bad
        );
        // The most that a rule takes is taken.
        assert_eq!(
            asked(&|query| {
                query.sql = "є".repeat(MAX_SQL);
                query.params = (0..MAX_PARAMS)
                    .map(|n| (format!("p{n}"), Kind::Boolean))
                    .collect();
            }),
            Vec::<&str>::new()
        );
        // Its source, its rows, and that it is for someone.
        assert_eq!(with(&|rule| rule.source = "Claims".into()), bad);
        assert_eq!(with(&|rule| rule.max_rows = 0), bad);
        assert_eq!(with(&|rule| rule.max_rows = MAX_ROWS + 1), bad);
        assert_eq!(with(&|rule| rule.actors = Names::new()), bad);
    }

    #[test]
    fn each_kind_is_named_by_its_word_and_no_other() {
        for kind in [Kind::Text, Kind::Integer, Kind::Boolean] {
            assert_eq!(Kind::of(kind.word()), Some(kind));
        }
        assert_eq!(Kind::of("number"), None);
        assert_eq!(Kind::of("Text"), None);
    }
}
