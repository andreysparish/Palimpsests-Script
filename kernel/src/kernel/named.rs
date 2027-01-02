//! A model's file that an actor works from, named on the record.
//!
//! The kernel reads no file. Whoever starts the actors tells it which
//! models' files each works from, and it holds what it is told to a shape
//! and records it. What the record then says is what it was told.

use serde_json::json;

use super::{Kernel, Result};
use crate::error::Error;
use crate::journal::{self as j, Journal};
use crate::model::is_digest;

/// How a model's file can have been held to its SHA-256 as a run began.
pub const MODEL_CHECKS: [&str; 2] = ["size-and-date", "sha256"];
/// How long the name of a model's file, and the address it came from, may be.
pub const MODEL_NAME_AT_MOST: usize = 255;
pub const MODEL_FROM_AT_MOST: usize = 1000;

impl<J: Journal> Kernel<J> {
    /// A model's file that an actor works from is named on the record: by its SHA-256, its
    /// name, its length, and how it was held to that SHA-256 as the run began (`checked`:
    /// "sha256" if the file was read whole, "size-and-date" if it was only found to be as long and
    /// as old as the run's description says the file of that SHA-256 is). `from` is the address it was fetched
    /// from, if what fetched it wrote one down.
    ///
    /// This is told to the kernel by whoever starts the actors; no actor can say it. It
    /// changes nothing but the record.
    pub fn name_model(
        &mut self,
        actor: &str,
        name: &str,
        digest: &str,
        size: i64,
        checked: &str,
        from: Option<&str>,
    ) -> Result<()> {
        self.serving()?;
        Self::operator(&[actor, name, digest, checked, from.unwrap_or_default()])?;
        let Some(&i) = self.index.get(actor) else {
            return Err(Error::Script(format!("no actor named {actor:?}")));
        };
        let named = (1..=MODEL_NAME_AT_MOST).contains(&name.chars().count());
        let from_ok =
            from.is_none_or(|from| (1..=MODEL_FROM_AT_MOST).contains(&from.chars().count()));
        if !named || !from_ok || !is_digest(digest) || size < 0 || !MODEL_CHECKS.contains(&checked)
        {
            return Err(Error::Script(
                "a model is named by a name, a SHA-256, a length and how it was checked".into(),
            ));
        }
        let named = json!({
            "actor": self.actors[i].id,
            "checked": checked,
            "digest": digest,
            "from": from,
            "name": name,
            "size": size,
        });
        self.record(j::MODEL_NAMED, named)
    }
}
