//! Things: bytes the kernel knows by their digest, and who holds them.
//!
//! A thing is whatever a file held when it was kept: an image, a page of a
//! document, a second of sound. The kernel never reads one. It knows a thing
//! by its SHA-256, by what its keeper said it is (a media type) and by its
//! size, and it knows which actors hold it.
//!
//! An actor comes to hold a thing by having it kept (`put`), which a rule of
//! the policy must allow for that actor, that kind and that size, or by being
//! handed a message that names it. A message can name only things its sender
//! holds, in fields whose type says a thing goes there; the one it is
//! delivered to then holds them as well. Nothing else gives an actor a
//! thing, and an actor can name no thing it does not hold: a digest it has
//! read somewhere is not a thing it has.
//!
//! What a thing is, is what the one who holds it says: an actor that has a
//! thing kept says its kind, and one that is handed a thing it did not know
//! holds it as the kind its sender held it as. To one actor a thing is of
//! one kind for the whole run, so a message that was sent names what it
//! named when it is delivered. What one actor has kept is nothing another
//! can find out by having the same bytes kept. The kernel does not look
//! whether the bytes are of that kind.
//!
//! The bytes themselves are not this module's business. Whoever calls `put`
//! has them kept first and gives the digest and the size it measured.

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

use super::{ActorState, Kernel, Result, SystemState};
use crate::canon;
use crate::error::Error;
use crate::journal::{self as j, Journal};
use crate::model::{is_digest, is_media_type, type_matches, Message, MAX_THING_BYTES};

impl<J: Journal> Kernel<J> {
    /// Count an actor's asking to have a thing of this kind kept, and give
    /// the most bytes its rule allows. Whoever reads the actor's file asks
    /// this before reading, so that what is not allowed is not read.
    pub fn ask_put(&mut self, actor: &str, kind: &str) -> Result<i64> {
        let i = self.running(actor)?;
        self.spend(i, "things")?;
        self.texts(actor, "thing", &[("type", kind)])?;
        if !is_media_type(kind) {
            return Err(self.deny(actor, "thing", "type is not a media type", json!({})));
        }
        match self.policy.thing_rule(actor, kind) {
            Some(rule) => Ok(self.policy.things[rule].max_bytes),
            None => Err(self.deny(actor, "thing", "no rule allows it", json!({"type": kind}))),
        }
    }

    /// Have the kernel know a thing that was read for an actor that asked,
    /// and the actor hold it. The digest and the size are what was measured.
    pub fn kept(&mut self, actor: &str, digest: &str, kind: &str, size: i64) -> Result<()> {
        let i = self.running(actor)?;
        self.texts(actor, "thing", &[("digest", digest), ("type", kind)])?;
        let about = json!({"digest": digest, "type": kind});
        let Some(rule) = self
            .policy
            .thing_rule(actor, kind)
            .filter(|_| is_media_type(kind))
        else {
            return Err(self.deny(actor, "thing", "no rule allows it", about));
        };
        if !is_digest(digest) {
            return Err(self.deny(actor, "thing", "not named by a digest", about));
        }
        if !(0..=MAX_THING_BYTES).contains(&size) {
            return Err(self.deny(actor, "thing", "size is not one a thing can have", about));
        }
        if size > self.policy.things[rule].max_bytes {
            return Err(self.deny(actor, "thing", "larger than its rule allows", about));
        }
        // To an actor a thing is of one kind and one size for the whole run,
        // held or given up: a message it sent names what it named. What
        // another holds it as is not asked.
        match self.run.holds.get(&i).and_then(|held| held.get(digest)) {
            Some((known, _, _)) if known != kind => {
                return Err(self.deny(actor, "thing", "held as another type", about));
            }
            Some((_, known, _)) if *known != size => {
                return Err(self.deny(actor, "thing", "held with another size", about));
            }
            _ => {}
        }
        self.record(
            j::THING_KEPT,
            json!({"actor": actor, "digest": digest, "type": kind, "size": size, "rule": rule}),
        )?;
        self.run
            .holds
            .entry(i)
            .or_default()
            .insert(digest.to_string(), (kind.to_string(), size, true));
        Ok(())
    }

    /// Both: an actor asks to have a thing kept, and it is.
    pub fn put(&mut self, actor: &str, digest: &str, kind: &str, size: i64) -> Result<()> {
        self.ask_put(actor, kind)?;
        self.kept(actor, digest, kind, size)
    }

    /// Have an actor hold a thing no longer. Those who hold it besides go on
    /// holding it.
    pub fn drop_thing(&mut self, actor: &str, digest: &str) -> Result<()> {
        let i = self.running(actor)?;
        self.texts(actor, "thing", &[("digest", digest)])?;
        if !self.holds(actor, digest) {
            let about = json!({"digest": digest});
            return Err(self.deny(actor, "thing", "not held by the actor", about));
        }
        self.record(j::THING_DROPPED, json!({"actor": actor, "digest": digest}))?;
        // What it held it as is still known: a message it sent before may yet be delivered.
        if let Some(held) = self
            .run
            .holds
            .get_mut(&i)
            .and_then(|held| held.get_mut(digest))
        {
            held.2 = false;
        }
        Ok(())
    }

    /// Put on record that what an actor asked to have kept was not a thing
    /// that could be read into the store, and why.
    ///
    /// The one who reads an actor's file calls this when the file is not
    /// there, is not a file, or is larger than it may be. Always gives an
    /// error: the refusal, or why it could not be recorded.
    pub fn refuse_thing(&mut self, actor: &str, reason: &str) -> Error {
        match self.running(actor) {
            Ok(_) if canon::is_text(reason) => self.deny(actor, "thing", reason, json!({})),
            Ok(_) => Error::Script("a reason is text".into()),
            Err(error) => error,
        }
    }

    /// Whether an actor holds a thing.
    pub fn holds(&self, actor: &str, digest: &str) -> bool {
        self.index
            .get(actor)
            .and_then(|i| self.run.holds.get(i))
            .and_then(|held| held.get(digest))
            .is_some_and(|held| held.2)
    }

    /// Whether any actor holds a thing, or it waits for an operator before
    /// it is written out: what waits is kept, though its actor has let go of it.
    pub fn held(&self, digest: &str) -> bool {
        let held = self.run.holds.values();
        held.into_iter()
            .any(|held| held.get(digest).is_some_and(|held| held.2))
            || (self.run.leaving.values()).any(|thing| thing.digest == digest)
    }

    /// The things the next message for an actor names, if the actor is one
    /// that would be handed it now. Whoever puts things where an actor
    /// reads them asks this, and does so before the kernel is asked to
    /// deliver: the kernel then only looks whether they are there.
    pub fn next_things(&self, actor: &str) -> Vec<String> {
        let ready = self.system() == SystemState::Running
            && self.state_of(actor) == Some(ActorState::Running);
        let next = self
            .index
            .get(actor)
            .filter(|_| ready)
            .and_then(|i| self.run.queues[*i].front());
        next.map_or_else(Vec::new, |message| {
            self.things_of(message)
                .into_iter()
                .map(|(digest, _, _)| digest)
                .collect()
        })
    }

    /// Why the things a body names cannot be sent by this actor, in fixed
    /// words; `None` if they can, or it names none.
    pub(super) fn things_fault(
        &self,
        sender: &str,
        schema: &str,
        body: &Map<String, Value>,
    ) -> Option<&'static str> {
        let Some(schema) = self.policy.schemas.get(schema) else {
            return Some("unknown schema");
        };
        let held = self.index.get(sender).and_then(|i| self.run.holds.get(i));
        for (pattern, digest) in schema.things(body) {
            match held.and_then(|held| held.get(digest)) {
                Some((kind, _, true)) if type_matches(pattern, kind) => {}
                Some((_, _, true)) => return Some("names a thing of another type"),
                _ => return Some("names a thing its sender does not hold"),
            }
        }
        None
    }

    /// Have the journal put a thing where the actor can read it. If it
    /// cannot, that is the journal failing: the thing is not handed over,
    /// and nothing is recorded of it.
    pub(super) fn give(&mut self, actor: &str, digest: &str) -> Result<()> {
        match self.journal.give(actor, digest) {
            Ok(()) => Ok(()),
            Err(why) => {
                self.journal_down();
                Err(Error::JournalUnavailable(format!(
                    "could not hand a thing over: {why}"
                )))
            }
        }
    }

    /// The things a message names: each once, as its sender holds or held it,
    /// with the record of handing it over.
    pub(super) fn things_of(&self, message: &Message) -> Vec<(String, (String, i64), Value)> {
        let Some(schema) = self.policy.schemas.get(&message.schema) else {
            return Vec::new();
        };
        // A file that came in is held by nobody in the run until it is delivered.
        let from = match message.sender.as_str() {
            super::files::INTAKE => Some(&super::files::INTAKE_AT),
            sender => self.index.get(sender),
        };
        let held = from.and_then(|i| self.run.holds.get(i));
        let about = message.digest();
        let mut given: Vec<(String, (String, i64), Value)> = Vec::new();
        for (_, digest) in schema.things(&message.body) {
            if given.iter().any(|(known, _, _)| known == digest) {
                continue;
            }
            let Some((kind, size, _)) = held.and_then(|held| held.get(digest)) else {
                continue;
            };
            given.push((
                digest.to_string(),
                (kind.clone(), *size),
                json!({"to": message.to, "from": message.sender, "digest": digest, "type": kind, "size": size, "message": about}),
            ));
        }
        given
    }

    /// Hand a message's things over: each is put where the actor reads it
    /// and recorded. The actor holds them once the message is recorded as
    /// delivered: see `hold_given`.
    pub(super) fn give_all(
        &mut self,
        i: usize,
        labels: &BTreeSet<String>,
        things: &[(String, (String, i64), Value)],
    ) -> Result<()> {
        if things.is_empty() {
            return Ok(());
        }
        // What comes with the bytes comes first: an actor that has the bytes
        // has what they are marked with, whatever becomes of the delivery.
        self.run.taint[i].extend(labels.iter().cloned());
        let actor = self.actors[i].id.clone();
        for (digest, _, given) in things {
            self.give(&actor, digest)?;
            self.record(j::THING_GIVEN, given.clone())?;
        }
        Ok(())
    }

    pub(super) fn hold_given(&mut self, i: usize, things: Vec<(String, (String, i64), Value)>) {
        let held = self.run.holds.entry(i).or_default();
        for (digest, (kind, size), _) in things {
            // One that knows the thing already holds it as what it knew it as.
            held.entry(digest).or_insert((kind, size, true)).2 = true;
        }
    }
}
