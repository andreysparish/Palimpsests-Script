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
use crate::error::Error;
use crate::journal as j;
use crate::journal::Journal;
use crate::model::Message;
use crate::policy::{kept_back, label_matches};

impl<J: Journal> Kernel<J> {
    /// The messages that are held for an operator now: each by the number of its hold.
    pub fn waiting(&self) -> Vec<(i64, &Message)> {
        let held = self.run.held.iter();
        held.map(|(hold, held)| (*hold, &held.message)).collect()
    }

    /// The marks an operator may take off what waits under a hold: those it
    /// carries that its rule lets be taken off. None, where nothing is held
    /// under it or its rule names none.
    pub fn may_vouch(&self, hold: i64) -> Vec<String> {
        let thing = self.leaving_under(hold).map(|(labels, rule)| {
            let carried: Vec<String> = labels.to_vec();
            (carried, &self.policy.files_out[rule].vouch)
        });
        let message = self.run.held.get(&hold).map(|held| {
            let carried: Vec<String> = held.message.labels.iter().cloned().collect();
            (carried, &self.policy.messages[held.rule].vouch)
        });
        let Some((carried, may)) = thing.or(message) else {
            return Vec::new();
        };
        let lets = |label: &String| may.iter().any(|pattern| label_matches(pattern, label));
        carried.into_iter().filter(lets).collect()
    }

    /// An operator lets what is held go and vouches for it: these marks are
    /// taken off it. A held message is delivered without them, and the one
    /// that takes it is not marked with them by it; a held thing is written
    /// out and recorded as leaving without them. The sender, or the actor
    /// that asked, carries what it carried.
    ///
    /// Each mark is one the held message or thing carries, and one its rule
    /// lets be taken off (`vouch`); they are named once each, and at least
    /// one is named; and a message that names things is not vouched for. Otherwise nothing is taken off and nothing let go: that
    /// is refused on the record, and what is held stays held.
    pub fn vouch(&mut self, hold: i64, operator: &str, off: &[String]) -> Result<()> {
        self.serving()?;
        let texts: Vec<&str> = off.iter().map(String::as_str).collect();
        Self::operator(&[operator])?;
        Self::operator(&texts)?;
        let mut named: Vec<String> = off.to_vec();
        named.sort();
        named.dedup();
        if named.is_empty() || named.len() != off.len() {
            return Err(Error::Script(
                "vouching names the marks taken off: one or more, each once".into(),
            ));
        }
        let thing = self.leaving_under(hold).map(|(labels, rule)| {
            let carried: Vec<String> = labels.to_vec();
            (carried, self.policy.files_out[rule].vouch.clone())
        });
        let message = self.run.held.get(&hold).map(|held| {
            let carried: Vec<String> = held.message.labels.iter().cloned().collect();
            (carried, self.policy.messages[held.rule].vouch.clone())
        });
        let Some((carried, may)) = thing.clone().or(message) else {
            return Err(Error::Script(format!("no held message {hold}")));
        };
        let wrong: Vec<&String> = named
            .iter()
            .filter(|label| {
                !carried.contains(label) || !may.iter().any(|pattern| label_matches(pattern, label))
            })
            .collect();
        if !wrong.is_empty() {
            let by = format!("operator:{operator}");
            let about = json!({"hold": hold, "labels": wrong});
            let reason = "marks it does not carry, or its rule does not let be taken off";
            return Err(self.deny(&by, "vouch", reason, about));
        }
        if thing.is_some() {
            return self.let_leave_vouched(hold, operator, &named);
        }
        // A message's things go with it under its marks, and what is shown of a held message is
        // its body, not what the things it names hold: what was not read is not vouched for.
        let names = (self.run.held.get(&hold))
            .is_some_and(|held| !self.things_of(&held.message).is_empty());
        if names {
            let by = format!("operator:{operator}");
            let reason = "it names things, and what they hold is not shown to be vouched for";
            return Err(self.deny(&by, "vouch", reason, json!({"hold": hold})));
        }
        let to = self.held_for(hold, operator)?;
        self.record(
            j::MESSAGE_VOUCHED,
            json!({"hold": hold, "operator": operator, "labels": named}),
        )?;
        if let Some(mut held) = self.run.held.remove(&hold) {
            held.message.labels.retain(|label| !named.contains(label));
            self.run.queues[to].push_back(held.message);
        }
        Ok(())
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
