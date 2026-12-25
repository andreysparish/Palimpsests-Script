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
    is_digest, is_file_name, is_media_type, is_out_name, Message, MAX_THING_BYTES, UNTRUSTED_PREFIX,
};

/// Who a file that came in is from: no actor has this name.
pub const INTAKE: &str = "@in";
/// Where what `@in` holds is kept among what the actors hold.
pub(super) const INTAKE_AT: usize = usize::MAX;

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
        self.serving()?;
        if ![name, digest, kind].iter().all(|text| canon::is_text(text)) {
            return Err(Error::Script(
                "a file's name, digest and type are text".into(),
            ));
        }
        // What is asked of the file itself comes before what is asked of its
        // bytes: whoever reads files in can ask about one it has not read.
        let about = json!({"name": name, "type": kind});
        if !is_file_name(name) {
            return Err(self.deny(INTAKE, "file", "not named as one file is", about));
        }
        if !is_media_type(kind) {
            return Err(self.deny(INTAKE, "file", "type is not a media type", about));
        }
        if !(0..=MAX_THING_BYTES).contains(&size) {
            return Err(self.deny(INTAKE, "file", "size is not one a thing can have", about));
        }
        let Some(rule) = self.policy.file_in_rule(kind, size) else {
            return Err(self.deny(INTAKE, "file", "no rule allows it", about));
        };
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
        self.record(
            j::THING_ENTERED,
            json!({"digest": digest, "type": kind, "size": size, "name": name, "to": to, "rule": rule, "message": named}),
        )?;
        self.run
            .holds
            .entry(INTAKE_AT)
            .or_default()
            .insert(digest.to_string(), (kind.to_string(), size, true));
        self.run.queues[at].push_back(message);
        Ok(to)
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
