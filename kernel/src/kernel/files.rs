//! Files: things that come into a run from outside it, and things that
//! leave it.
//!
//! A run may have a directory people put files into and one files are
//! written out to. Neither is an actor's. A file that comes in is a thing
//! nobody in the run has kept: the kernel is told of it by whoever read it
//! in, a rule of the policy says which actor it is for, and it is handed to
//! that actor as a message from `@in` that names the file and is marked as
//! data from outside. An actor that holds a thing may ask for it to be
//! written out under a name, which a rule must allow for that actor, that
//! kind and that size. What is written out is recorded with what its actor
//! was marked with at the time.
//!
//! As with things, the bytes are not this module's business.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use super::{ActorState, Kernel, Result, SystemState};
use crate::canon;
use crate::error::Error;
use crate::journal::{self as j, Journal};
use crate::model::{
    is_digest, is_file_name, is_media_type, is_out_name, is_unseen, Message, MAX_THING_BYTES,
    UNTRUSTED_PREFIX,
};

/// Who a file that came in is from: no actor has this name.
pub const INTAKE: &str = "@in";
/// Where what `@in` holds is kept among what the actors hold.
pub(super) const INTAKE_AT: usize = usize::MAX;
/// The most bytes of a reason the kernel is told and does not judge.
pub const MAX_TOLD: usize = 200;

impl<J: Journal> Kernel<J> {
    /// A file has come in: have the kernel know it and hand it to the actor
    /// the policy says it is for. Gives that actor.
    ///
    /// The digest and the size are what whoever read the file measured;
    /// the kind is what it took the file for. What is asked of the name,
    /// the kind and the size is asked before the digest is looked at, so
    /// whoever reads files in can have a file no rule takes refused, on the
    /// record, without reading it: asked with no digest.
    pub fn arrive(&mut self, name: &str, digest: &str, kind: &str, size: i64) -> Result<String> {
        self.arrived(name, digest, kind, size, None)
    }

    /// A file has come in and was made into something else by the converter
    /// its rule names: have the kernel know what was made, and hand it to
    /// the actor the rule says the file is for. Gives that actor.
    ///
    /// The digest, the kind and the size are those of what was made; `from`
    /// is the file as it came: its digest, what it was taken for, its size.
    /// The rule is the one that takes the file as it came, and it must name
    /// a converter, say that it makes this kind, and allow this much.
    pub fn arrive_made(
        &mut self,
        name: &str,
        digest: &str,
        kind: &str,
        size: i64,
        from: (&str, &str, i64),
    ) -> Result<String> {
        self.arrived(name, digest, kind, size, Some(from))
    }

    /// Put on record that a file that came in was not taken, for a reason
    /// the kernel does not judge: it could not be read, or its converter
    /// did not make of it what it was to. Always gives an error: the
    /// refusal, or why it could not be recorded.
    ///
    /// It is recorded as told (`file_told`), not as the kernel's own
    /// refusal of a file, so that the two cannot be taken for each other.
    /// The file is named as one file is and typed as a file is; the reason
    /// is a line of plain text, at most 200 bytes.
    pub fn refuse_file(&mut self, name: &str, kind: &str, reason: &str) -> Error {
        if let Err(error) = self.serving() {
            return error;
        }
        if ![name, kind, reason].iter().all(|text| canon::is_text(text)) {
            return Error::Script("a file's name and type and a reason are text".into());
        }
        let plain = (1..=MAX_TOLD).contains(&reason.len())
            && !reason.chars().any(|c| c.is_control() || is_unseen(c));
        if !is_file_name(name) || !is_media_type(kind) || !plain {
            return Error::Script(
                "a file not taken is named and typed as a file is, for a reason that is a line of plain text".into(),
            );
        }
        self.deny(
            INTAKE,
            "file_told",
            reason,
            json!({"name": name, "type": kind}),
        )
    }

    fn arrived(
        &mut self,
        name: &str,
        digest: &str,
        kind: &str,
        size: i64,
        from: Option<(&str, &str, i64)>,
    ) -> Result<String> {
        self.serving()?;
        let texts = [
            name,
            digest,
            kind,
            from.map_or("", |from| from.0),
            from.map_or("", |from| from.1),
        ];
        if !texts.iter().all(|text| canon::is_text(text)) {
            return Err(Error::Script(
                "a file's name, digest and type are text".into(),
            ));
        }
        // What is asked of the file itself comes before what is asked of its
        // bytes: whoever reads files in can ask about one it has not read.
        // The file is the one that came, and a refusal names it as it came:
        // with the type it was taken for, whatever was made of it.
        let (came_as, came_size) = from.map_or((kind, size), |from| (from.1, from.2));
        let about = json!({"name": name, "type": came_as});
        if !is_file_name(name) {
            return Err(self.deny(INTAKE, "file", "not named as one file is", about));
        }
        if !is_media_type(came_as) {
            return Err(self.deny(INTAKE, "file", "type is not a media type", about));
        }
        if !(0..=MAX_THING_BYTES).contains(&came_size) {
            return Err(self.deny(INTAKE, "file", "size is not one a thing can have", about));
        }
        // And of what was made of it, if anything was.
        if from.is_some() && !is_media_type(kind) {
            return Err(self.deny(INTAKE, "file", "made into what is not a media type", about));
        }
        if from.is_some() && !(0..=MAX_THING_BYTES).contains(&size) {
            return Err(self.deny(INTAKE, "file", "made with a size no thing can have", about));
        }
        // The rule is the one that takes the file as it came.
        let Some(rule) = self.policy.file_in_rule(came_as, came_size) else {
            return Err(self.deny(INTAKE, "file", "no rule allows it", about));
        };
        // A file whose rule names a converter comes in as what that makes of it, and no other does.
        let made = self.policy.files_in[rule].made.clone();
        let fault = match (&made, from) {
            (None, None) => None,
            (Some(_), None) => Some("is to be made into something else first, and was not"),
            (None, Some(_)) => Some("is not to be made into anything else"),
            (Some(made), Some(_)) if made.makes != kind => {
                Some("made into another type than its rule says")
            }
            (Some(made), Some(_)) if size > made.max_bytes => {
                Some("made larger than its rule allows")
            }
            (Some(_), Some(from)) if !is_digest(from.0) => {
                Some("made from what is not named by a digest")
            }
            (Some(_), Some(_)) => None,
        };
        if let Some(fault) = fault {
            return Err(self.deny(INTAKE, "file", fault, about));
        }
        if !is_digest(digest) {
            return Err(self.deny(INTAKE, "file", "not named by a digest", about));
        }
        let (to, schema) = {
            let rule = &self.policy.files_in[rule];
            (rule.to.clone(), rule.schema.clone())
        };
        let Some(&at) = self.index.get(&to) else {
            return Err(self.deny(INTAKE, "file", "unknown receiver", about));
        };
        if !self.deliverable(at) {
            let reason = format!("receiver is {}", self.state(at).name());
            return Err(self.deny(INTAKE, "file", &reason, about));
        }
        // To the run a file is of one kind and one size, as a thing is to an actor.
        let known = self
            .run
            .holds
            .get(&INTAKE_AT)
            .and_then(|held| held.get(digest));
        if known.is_some_and(|known| known.0 != kind) {
            return Err(self.deny(INTAKE, "file", "held as another type", about));
        }
        if known.is_some_and(|known| known.1 != size) {
            return Err(self.deny(INTAKE, "file", "held with another size", about));
        }
        let message = Message {
            sender: INTAKE.to_string(),
            to: to.clone(),
            schema,
            body: match json!({"name": name, "file": digest}) {
                Value::Object(body) => body,
                _ => Default::default(),
            },
            // What comes from outside the run is marked as that.
            labels: BTreeSet::from([format!("{UNTRUSTED_PREFIX}{INTAKE}")]),
        };
        let named = message.digest();
        self.keep(&named, Value::Object(message.body.clone()))?;
        let mut entered = json!({"digest": digest, "type": kind, "size": size, "name": name, "to": to, "rule": rule, "message": named});
        if let (Some(made), Some(from)) = (&made, from) {
            entered["by"] = json!(made.by);
            entered["from_digest"] = json!(from.0);
            entered["from_type"] = json!(from.1);
            entered["from_size"] = json!(from.2);
        }
        self.record(j::THING_ENTERED, entered)?;
        self.run
            .holds
            .entry(INTAKE_AT)
            .or_default()
            .insert(digest.to_string(), (kind.to_string(), size, true));
        self.run.queues[at].push_back(message);
        Ok(to)
    }

    /// Whether the actor a rule's files are for is there to take one, as
    /// things stand: asked before the long work of having a file made into
    /// something else. It changes and records nothing, and what is then
    /// made is asked about again as it comes in.
    pub fn takes_files(&self, rule: usize) -> bool {
        self.system == SystemState::Running
            && self
                .policy
                .files_in
                .get(rule)
                .and_then(|rule| self.index.get(&rule.to))
                .is_some_and(|&at| self.deliverable(at))
    }

    /// Whether `emit` would get as far as having the file made ready, as
    /// things stand: asked by whoever makes it ready, before the long work
    /// of that, and it changes and records nothing. `emit` asks it all again.
    pub fn may_emit(&self, actor: &str, name: &str, digest: &str) -> bool {
        let held = self
            .index
            .get(actor)
            .filter(|&&i| {
                self.system() == SystemState::Running && self.state(i) == ActorState::Running
            })
            .and_then(|i| self.run.holds.get(i))
            .and_then(|held| held.get(digest))
            .filter(|held| held.2);
        is_out_name(name)
            && held.is_some_and(|held| self.policy.file_out_rule(actor, &held.0, held.1).is_some())
    }

    /// Have a thing an actor holds written out as a file under a name.
    /// Gives the name it was written under.
    pub fn emit(&mut self, actor: &str, name: &str, digest: &str) -> Result<String> {
        let i = self.running(actor)?;
        self.spend(i, "files_out")?;
        self.texts(actor, "file", &[("name", name), ("digest", digest)])?;
        let about = json!({"digest": digest});
        if !is_out_name(name) {
            return Err(self.deny(actor, "file", "not named as a file written out is", about));
        }
        let held = self.run.holds.get(&i).and_then(|held| held.get(digest));
        let Some((kind, size)) = held
            .filter(|held| held.2)
            .map(|held| (held.0.clone(), held.1))
        else {
            return Err(self.deny(actor, "file", "not held by the actor", about));
        };
        let about = json!({"digest": digest, "type": kind});
        let Some(rule) = self.policy.file_out_rule(actor, &kind, size) else {
            // Said apart: no rule for the kind at all, or none that takes one so large.
            let reason = match self.policy.file_out_rule(actor, &kind, 0) {
                Some(_) => "larger than its rule allows",
                None => "no rule allows it",
            };
            return Err(self.deny(actor, "file", reason, about));
        };
        let written = match self.journal.leave(actor, digest, name) {
            Ok(written) => written,
            Err(why) => {
                self.journal_down();
                return Err(Error::JournalUnavailable(format!(
                    "could not write a thing out: {why}"
                )));
            }
        };
        let labels: Vec<&String> = self.run.taint[i].iter().collect();
        self.record(
            j::THING_LEFT,
            json!({"actor": actor, "digest": digest, "name": name, "as": written, "type": kind, "size": size, "labels": labels, "rule": rule}),
        )?;
        // On the record first, to be seen after.
        if let Err(why) = self.journal.left(&written) {
            self.journal_down();
            return Err(Error::JournalUnavailable(format!(
                "could not write a thing out: {why}"
            )));
        }
        Ok(written)
    }
}
