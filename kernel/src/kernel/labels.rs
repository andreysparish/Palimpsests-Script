//! What an actor carries, and what that keeps it from.
//!
//! An actor carries the labels of everything it was handed: of a file
//! that came in from outside, of a message from one that carried them, of
//! a board's area, of a tool's result. The kernel knows them because it did
//! the handing; they stay with the actor for the run.
//!
//! A rule of the policy that lets messages through, or things out as
//! files, may name labels its sender must not carry (`not_with`). Such a
//! rule is passed over for one that carries them, and the first rule that
//! does let it through decides: one further down may hold the message for
//! an operator, and if there is none the kernel refuses and says which
//! labels kept it back. So what an actor has read decides where it can
//! write, and that is held by the kernel and not by the actor's word.

use serde_json::{json, Value};

use super::{Kernel, Result};
use crate::journal::Journal;
use crate::model::Message;
use crate::policy::kept_back;

impl<J: Journal> Kernel<J> {
    /// The messages that are held for an operator now: each by the number of its hold.
    pub fn waiting(&self) -> Vec<(i64, &Message)> {
        let held = self.run.held.iter();
        held.map(|(hold, held)| (*hold, &held.message)).collect()
    }

    /// The rule that lets this message through from its sender, with what
    /// the sender carries and what it says the message carries besides.
    pub(super) fn message_rule(&mut self, from: usize, message: &Message) -> Result<usize> {
        let (sender, to, schema) = (
            message.sender.as_str(),
            message.to.as_str(),
            message.schema.as_str(),
        );
        let carried = || self.run.taint[from].iter().chain(message.labels.iter());
        if let Some(rule) = self.policy.message_rule_with(sender, to, schema, carried()) {
            return Ok(rule);
        }
        let mut extra = json!({"to": to, "schema": schema});
        // Said apart: no rule at all, or rules that what it carries keeps it from.
        let reason = match self.policy.message_rule(sender, to, schema) {
            None => "no rule allows it",
            Some(_) => {
                let rules = self.policy.messages.iter().filter(|r| {
                    r.senders.contains(sender) && r.receivers.contains(to) && r.schema == schema
                });
                let kept: Vec<String> = rules
                    .flat_map(|r| kept_back(&r.not_with, carried()))
                    .collect();
                extra["labels"] = json!(sorted(kept));
                "what the sender carries is let through by no rule"
            }
        };
        Err(self.deny(sender, "message", reason, extra))
    }

    /// The rule that lets this actor have a thing of this kind and size
    /// written out, with what the actor carries.
    pub(super) fn file_out_rule(
        &mut self,
        i: usize,
        kind: &str,
        size: i64,
        mut about: Value,
    ) -> Result<usize> {
        let actor = self.actors[i].id.clone();
        let carried = || self.run.taint[i].iter();
        if let Some(rule) = self
            .policy
            .file_out_rule_with(&actor, kind, size, carried())
        {
            return Ok(rule);
        }
        // Said apart: no rule for the kind at all, none that takes one so
        // large, or rules that what the actor carries keeps it from.
        let reason = match (
            self.policy.file_out_rule(&actor, kind, size),
            self.policy.file_out_rule(&actor, kind, 0),
        ) {
            (Some(_), _) => {
                let rules = self.policy.files_out.iter().filter(|r| {
                    r.actors.contains(&actor)
                        && size <= r.max_bytes
                        && r.types
                            .iter()
                            .any(|pattern| crate::model::type_matches(pattern, kind))
                });
                let kept: Vec<String> = rules
                    .flat_map(|r| kept_back(&r.not_with, carried()))
                    .collect();
                about["labels"] = json!(sorted(kept));
                "what the actor carries is let out by no rule"
            }
            (None, Some(_)) => "larger than its rule allows",
            (None, None) => "no rule allows it",
        };
        Err(self.deny(&actor, "file", reason, about))
    }
}

fn sorted(mut labels: Vec<String>) -> Vec<String> {
    labels.sort();
    labels.dedup();
    labels
}
