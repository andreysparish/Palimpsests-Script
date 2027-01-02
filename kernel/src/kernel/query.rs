//! What an actor asks of a source of records outside the run, and what it is answered.
//!
//! A run may be given sources: a database of whoever runs it. Asking one
//! is not the kernel's work and not an actor's: a program of the run does
//! it, and no actor is given the way to the source. An actor asks the
//! kernel, naming a source and either a query a rule of the policy writes
//! (`query`), with what that query takes, or, where a rule lets it, what
//! it asks in its own words (`query_free`). The kernel records who asked
//! what, by the digest of what was asked, and from then on the actor
//! carries what the rule says such an answer is marked with: it may have
//! read the answer by then, whatever is recorded after.
//!
//! Whoever asked the source tells the kernel what came back
//! (`query_answer`): the names of the columns, and rows of what is under
//! them. The kernel holds the answer to what the rule allows, keeps it
//! under its digest, and records how much the actor was shown. So the
//! journal says what a model had before it when it wrote what it wrote.
//! A question that could not be answered is recorded as that
//! (`query_fail`).
//!
//! What the kernel does not judge: what the source's language means, and
//! so whether what was asked only reads. That is the asking program's to
//! hold, and the source's, by the rights of the account it is asked with.

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

use super::{Kernel, Result};
use crate::canon;
use crate::error::Error;
use crate::journal::{self as j, Journal};
use crate::model::UNTRUSTED_PREFIX;
use crate::policy::query::{is_query_name, is_sql, Kind, QueryRule};
use crate::policy::search::is_collection;

/// The most columns an answer has, and the most characters a column's name has.
pub const MAX_COLUMNS: usize = 64;
pub const MAX_COLUMN: usize = 128;
/// The most characters a text has in a row of an answer.
pub const MAX_CELL: usize = 4000;
/// The most bytes an answer has, written as it is kept: one that is larger could not be
/// handed to the one who asked.
pub const MAX_ANSWER_BYTES: usize = 512 * 1024;

/// A question the kernel let through that has not been answered.
pub(super) struct OpenQuery {
    pub(super) actor: usize,
    pub(super) rule: usize,
}

/// Whether a value is what an actor may give for a place of that kind.
fn is_given(value: &Value, kind: Kind) -> bool {
    match kind {
        Kind::Text => value.as_str().is_some_and(canon::is_text),
        Kind::Integer => value.is_i64(),
        Kind::Boolean => value.is_boolean(),
    }
}

/// Whether a value is what stands in a row: nothing, yes or no, a whole number, or a text.
fn is_cell(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(_) => true,
        Value::Number(number) => number.is_i64(),
        Value::String(text) => text.chars().count() <= MAX_CELL,
        _ => false,
    }
}

/// How many rows and columns an answer has, if it is one: the columns' names, and rows
/// of as many things as there are columns, no more rows than `most`, and no more bytes,
/// written as it is kept, than an answer has.
fn shape(answer: &Value, most: i64) -> Option<(usize, usize)> {
    let table = answer.as_object().filter(|table| table.len() == 2)?;
    let columns = table.get("columns")?.as_array()?;
    let rows = table.get("rows")?.as_array()?;
    let named = (1..=MAX_COLUMNS).contains(&columns.len())
        && columns.iter().all(|name| {
            name.as_str()
                .is_some_and(|name| name.chars().count() <= MAX_COLUMN)
        });
    let filled = rows.len() as i64 <= most
        && rows.iter().all(|row| {
            row.as_array()
                .is_some_and(|row| row.len() == columns.len() && row.iter().all(is_cell))
        });
    let small = || canon::canonical(answer).len() <= MAX_ANSWER_BYTES;
    (named && filled && small()).then_some((rows.len(), columns.len()))
}

impl<J: Journal> Kernel<J> {
    /// What an actor comes to carry for being answered under a rule.
    fn query_labels(&self, rule: usize) -> Vec<String> {
        let rule = &self.policy.queries[rule];
        let own = rule
            .returns_untrusted
            .then(|| format!("{UNTRUSTED_PREFIX}query:{}", rule.source));
        let labels: BTreeSet<String> = rule.labels.iter().cloned().chain(own).collect();
        labels.into_iter().collect()
    }

    /// The rule that lets this actor, carrying what it carries, ask this. Refused on the
    /// record where there is none: said apart, no rule at all, or rules that what the actor
    /// carries keeps it from.
    fn query_let(
        &mut self,
        i: usize,
        actor: &str,
        source: &str,
        name: Option<&str>,
        mut about: Value,
    ) -> Result<usize> {
        let carried = self.run.taint[i].iter();
        let policy = &self.policy;
        if let Some(rule) = policy.query_rule(actor, source, name, carried.clone()) {
            return Ok(rule);
        }
        let reason = match policy.query_kept_back(actor, source, name, carried) {
            None => "no rule allows it",
            Some(kept) => {
                about["labels"] = json!(kept);
                "what the one who asks carries is let through by no rule"
            }
        };
        Err(self.deny(actor, "query", reason, about))
    }

    /// Record a question that a rule lets through, and give its number.
    fn query_asked(
        &mut self,
        (i, actor): (usize, &str),
        source: &str,
        name: &str,
        rule: usize,
        asked: Value,
    ) -> Result<i64> {
        // Carried from when the question is let through, not from when an
        // answer is recorded: the actor may have the answer before that.
        let labels = self.query_labels(rule);
        let ask = self.run.next_id;
        let digest = canon::digest(&asked);
        self.keep(&digest, asked)?;
        self.record(
            j::QUERY_ASKED,
            json!({
                "actor": actor,
                "ask": ask,
                "source": source,
                "query": name,
                "digest": digest,
                "rule": rule,
                "labels": labels,
            }),
        )?;
        self.run.next_id += 1;
        self.run.queries.insert(ask, OpenQuery { actor: i, rule });
        self.run.taint[i].extend(labels);
        Ok(ask)
    }

    /// Let through an actor's asking of a query that a rule writes, with what the query
    /// takes. Returns its number; asking the source is not the kernel's job.
    pub fn query(
        &mut self,
        actor: &str,
        source: &str,
        name: &str,
        params: &Map<String, Value>,
    ) -> Result<i64> {
        let i = self.running(actor)?;
        self.spend(i, "queries")?;
        self.texts(actor, "query", &[("source", source), ("query", name)])?;
        if !is_collection(source) {
            return Err(self.deny(actor, "query", "not a source's name", json!({})));
        }
        if !is_query_name(name) {
            return Err(self.deny(actor, "query", "not a query's name", json!({})));
        }
        let about = json!({"source": source, "query": name});
        let rule = self.query_let(i, actor, source, Some(name), about)?;
        let takes = self.policy.queries[rule]
            .query
            .as_ref()
            .map(|query| &query.params);
        let given = takes.is_some_and(|takes| {
            takes.len() == params.len()
                && takes.iter().all(|(name, kind)| {
                    params.get(name).is_some_and(|value| is_given(value, *kind))
                })
        });
        if !given {
            return Err(self.deny(
                actor,
                "query",
                "what is given is not what the query takes",
                json!({"source": source, "query": name}),
            ));
        }
        let asked = json!({"query": name, "params": params});
        self.query_asked((i, actor), source, name, rule, asked)
    }

    /// Let through what an actor asks of a source in its own words, where a rule lets it
    /// write that. Returns its number. Recorded with no query's name.
    pub fn query_free(&mut self, actor: &str, source: &str, sql: &str) -> Result<i64> {
        let i = self.running(actor)?;
        self.spend(i, "queries")?;
        self.texts(actor, "query", &[("source", source)])?;
        if !is_collection(source) {
            return Err(self.deny(actor, "query", "not a source's name", json!({})));
        }
        if !is_sql(sql) {
            return Err(self.deny(
                actor,
                "query",
                "what is asked is nothing, or longer than is taken",
                json!({"source": source}),
            ));
        }
        let rule = self.query_let(i, actor, source, None, json!({"source": source}))?;
        self.query_asked((i, actor), source, "", rule, json!({"sql": sql}))
    }

    /// The rule that let an open question through: what is asked of the source by it, and
    /// how much an answer may have.
    pub fn queried(&self, ask: i64) -> Option<&QueryRule> {
        let open = self.run.queries.get(&ask)?;
        Some(&self.policy.queries[open.rule])
    }

    /// The open question of that number, if the one who asked can still be answered.
    fn querying(&mut self, ask: i64) -> Result<(usize, usize)> {
        self.serving()?;
        let Some(open) = self.run.queries.get(&ask) else {
            return Err(Error::Script(format!("no open query {ask}")));
        };
        let (i, rule) = (open.actor, open.rule);
        if !self.deliverable(i) {
            let reason = format!("actor is {}", self.state(i).name());
            self.record(
                j::QUERY_FAILED,
                json!({"actor": self.actors[i].id, "ask": ask, "reason": reason}),
            )?;
            self.run.queries.remove(&ask);
            // Said apart from a question that is not open and from an answer written wrongly:
            // whoever asked the source has nothing more to do about this one.
            return Err(Error::ActorNotRunning(format!(
                "query {ask} dropped: {reason}"
            )));
        }
        Ok((i, rule))
    }

    /// Record what came back for an open question, and give the digest it
    /// was recorded under: what is handed to the one who asked is what has
    /// that digest, and is handed over only once this has said so. The
    /// answer is held to what the rule allows; one that is not as an answer
    /// is written is refused, and the question stays open.
    pub fn query_answer(&mut self, ask: i64, answer: &Value) -> Result<String> {
        let (i, rule) = self.querying(ask)?;
        let most = self.policy.queries[rule].max_rows;
        let Some((rows, columns)) = shape(answer, most) else {
            return Err(Error::Script(format!(
                "an answer is the names of 1 to {MAX_COLUMNS} columns, each of at most {MAX_COLUMN} characters, and at most {most} rows of as many things, each nothing, true or false, a whole number, or a text of at most {MAX_CELL} characters; and no more than {MAX_ANSWER_BYTES} bytes in all"
            )));
        };
        let digest = canon::digest(answer);
        self.keep(&digest, answer.clone())?;
        self.record(
            j::QUERY_ANSWERED,
            json!({
                "actor": self.actors[i].id,
                "ask": ask,
                "digest": digest,
                "rows": rows,
                "columns": columns,
                "labels": self.query_labels(rule),
            }),
        )?;
        self.run.queries.remove(&ask);
        Ok(digest)
    }

    /// Record that an open question could not be answered, and why.
    pub fn query_fail(&mut self, ask: i64, reason: &str) -> Result<()> {
        let (i, _) = self.querying(ask)?;
        Self::operator(&[reason])?;
        self.record(
            j::QUERY_FAILED,
            json!({"actor": self.actors[i].id, "ask": ask, "reason": reason}),
        )?;
        self.run.queries.remove(&ask);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(rows: Vec<Value>) -> Value {
        json!({"columns": ["c"], "rows": rows})
    }

    #[test]
    fn an_answer_is_no_larger_than_can_be_handed_over() {
        let cell = "x".repeat(MAX_CELL);
        assert_eq!(shape(&answer(vec![json!([cell]); 50]), 1000), Some((50, 1)));
        let many = MAX_ANSWER_BYTES / (MAX_CELL + 5) + 1;
        assert_eq!(shape(&answer(vec![json!([cell]); many]), 1000), None);
        // To the byte: what is kept is the canonical text, and its length in UTF-8 counts.
        let rows = vec![json!([cell]); 130];
        let base = canon::canonical(&answer(rows.clone())).len();
        let pad = MAX_ANSWER_BYTES - base - r#",[""]"#.len();
        assert!(0 < pad && pad <= MAX_CELL);
        let with = |last: String| {
            let mut rows = rows.clone();
            rows.push(json!([last]));
            shape(&answer(rows), 1000)
        };
        assert_eq!(with("y".repeat(pad)), Some((131, 1)));
        assert_eq!(with("y".repeat(pad + 1)), None);
        // Letters of more than one byte count as their bytes.
        assert_eq!(with("є".repeat(pad / 2 + 1)), None);
    }

    #[test]
    fn what_stands_in_a_row_is_nothing_yes_or_no_a_whole_number_or_a_text() {
        for cell in [json!(null), json!(true), json!(false), json!(-7), json!("")] {
            assert!(is_cell(&cell), "{cell}");
        }
        for cell in [json!(1.5), json!([1]), json!({"a": 1}), json!(u64::MAX)] {
            assert!(!is_cell(&cell), "{cell}");
        }
    }
}
