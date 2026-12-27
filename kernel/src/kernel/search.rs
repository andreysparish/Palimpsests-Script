//! What an actor asks of the run's knowledge, and what it is answered.
//!
//! A run may keep collections of texts to be read. Searching them is not
//! the kernel's work and not an actor's: a program of the run does it,
//! and no actor is given the texts. An actor asks the kernel (`search`),
//! naming a collection and what it looks for; a rule of the policy must
//! let that actor search that collection. The kernel records who asked
//! what, by the digest of the question, and from then on the actor
//! carries what the rule says such an answer is marked with: it may have
//! read the answer by then, whatever is recorded after.
//!
//! Whoever searched tells the kernel what was found (`search_answer`):
//! passages, each with the digest of the document it is from, where in
//! that document it begins, and its text. The kernel holds the answer to
//! what the rule allows, keeps it under its digest, and records which
//! documents the actor was shown. So the journal says what a model had
//! before it when it wrote what it wrote. A search that could not be made
//! is recorded as that (`search_fail`).
//!
//! What the kernel does not judge: whether the passages are the best
//! ones, or are in the documents named. That is the searching program's,
//! and the journal names the documents so that it can be checked.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use super::{Kernel, Result};
use crate::canon;
use crate::error::Error;
use crate::journal::{self as j, Journal};
use crate::model::{is_digest, UNTRUSTED_PREFIX};
use crate::policy::search::is_collection;

/// The most characters a passage's text has.
pub const MAX_PASSAGE: usize = 4000;

/// A question the kernel let through that has not been answered.
pub(super) struct OpenAsk {
    pub(super) actor: usize,
    pub(super) rule: usize,
}

/// Whether a value is one passage: the document it is from, where in it, and its text.
fn is_passage(value: &Value) -> bool {
    let Some(passage) = value.as_object() else {
        return false;
    };
    passage.len() == 3
        && passage
            .get("doc")
            .and_then(Value::as_str)
            .is_some_and(is_digest)
        && passage
            .get("at")
            .and_then(Value::as_i64)
            .is_some_and(|at| at >= 0)
        && passage
            .get("text")
            .and_then(Value::as_str)
            .is_some_and(|text| text.chars().count() <= MAX_PASSAGE)
}

impl<J: Journal> Kernel<J> {
    /// What an actor comes to carry for being answered under a rule.
    fn search_labels(&self, rule: usize) -> Vec<String> {
        let rule = &self.policy.searches[rule];
        let own = rule
            .returns_untrusted
            .then(|| format!("{UNTRUSTED_PREFIX}search:{}", rule.collection));
        let labels: BTreeSet<String> = rule.labels.iter().cloned().chain(own).collect();
        labels.into_iter().collect()
    }

    /// Let an actor's question through. Returns its number; searching is not the kernel's job.
    pub fn search(&mut self, actor: &str, collection: &str, query: &str) -> Result<i64> {
        let i = self.running(actor)?;
        self.spend(i, "searches")?;
        self.texts(
            actor,
            "search",
            &[("collection", collection), ("query", query)],
        )?;
        if !is_collection(collection) {
            return Err(self.deny(actor, "search", "not a collection's name", json!({})));
        }
        let Some(rule) = self.policy.search_rule(actor, collection) else {
            return Err(self.deny(
                actor,
                "search",
                "no rule allows it",
                json!({"collection": collection}),
            ));
        };
        // Carried from when the question is let through, not from when an
        // answer is recorded: the actor may have the answer before that.
        let labels = self.search_labels(rule);
        let ask = self.run.next_id;
        let asked = json!({"query": query});
        let digest = canon::digest(&asked);
        self.keep(&digest, asked)?;
        self.record(
            j::SEARCH_ASKED,
            json!({
                "actor": actor,
                "ask": ask,
                "collection": collection,
                "digest": digest,
                "rule": rule,
                "labels": labels,
            }),
        )?;
        self.run.next_id += 1;
        self.run.asks.insert(ask, OpenAsk { actor: i, rule });
        self.run.taint[i].extend(labels);
        Ok(ask)
    }

    /// How many passages an answer to an open question may have, by the rule that let it through.
    pub fn asked_most(&self, ask: i64) -> Option<i64> {
        let open = self.run.asks.get(&ask)?;
        Some(self.policy.searches[open.rule].max_passages)
    }

    /// The open question of that number, if the one who asked can still be answered.
    fn asked(&mut self, ask: i64) -> Result<(usize, usize)> {
        self.serving()?;
        let Some(open) = self.run.asks.get(&ask) else {
            return Err(Error::Script(format!("no open search {ask}")));
        };
        let (i, rule) = (open.actor, open.rule);
        if !self.deliverable(i) {
            let reason = format!("actor is {}", self.state(i).name());
            self.record(
                j::SEARCH_FAILED,
                json!({"actor": self.actors[i].id, "ask": ask, "reason": reason}),
            )?;
            self.run.asks.remove(&ask);
            // Said apart from a question that is not open and from an answer written wrongly:
            // whoever searched has nothing more to do about this one.
            return Err(Error::ActorNotRunning(format!(
                "search {ask} dropped: {reason}"
            )));
        }
        Ok((i, rule))
    }

    /// Record what was found for an open question, and give the digest it
    /// was recorded under: what is handed to the one who asked is what has
    /// that digest, and is handed over only once this has said so. The
    /// answer is held to what the rule allows; one that is not as an answer
    /// is written is refused, and the question stays open.
    pub fn search_answer(&mut self, ask: i64, passages: &Value) -> Result<String> {
        let (i, rule) = self.asked(ask)?;
        let most = self.policy.searches[rule].max_passages;
        let found = passages
            .as_array()
            .filter(|found| found.len() as i64 <= most && found.iter().all(is_passage));
        let Some(found) = found else {
            return Err(Error::Script(format!(
                "an answer is at most {most} passages, each a document's digest, a place in it and a text of at most {MAX_PASSAGE} characters"
            )));
        };
        let docs: BTreeSet<&str> = found
            .iter()
            .filter_map(|passage| passage["doc"].as_str())
            .collect();
        let digest = canon::digest(passages);
        self.keep(&digest, passages.clone())?;
        self.record(
            j::SEARCH_ANSWERED,
            json!({
                "actor": self.actors[i].id,
                "ask": ask,
                "digest": digest,
                "docs": docs,
                "passages": found.len(),
                "labels": self.search_labels(rule),
            }),
        )?;
        self.run.asks.remove(&ask);
        Ok(digest)
    }

    /// Record that an open question could not be answered, and why.
    pub fn search_fail(&mut self, ask: i64, reason: &str) -> Result<()> {
        let (i, _) = self.asked(ask)?;
        Self::operator(&[reason])?;
        self.record(
            j::SEARCH_FAILED,
            json!({"actor": self.actors[i].id, "ask": ask, "reason": reason}),
        )?;
        self.run.asks.remove(&ask);
        Ok(())
    }
}
