//! The Palimpsests Scriptor kernel: the single point every actor interaction
//! passes through.
//!
//! This crate keeps the same rules as the Python reference kernel in
//! `src/palimpsests_script`. The two are held together by the scripts in
//! the files in `vectors/`: each kernel runs them and must write the
//! same journal.

pub mod again;
pub mod bodies;
pub mod broker;
pub mod canon;
pub mod embed;
pub mod error;
pub mod head;
pub mod held;
pub mod intake;
pub mod journal;
pub mod kernel;
pub mod key;
pub mod library;
pub mod limits;
pub mod model;
pub mod pala;
pub mod place;
pub mod policy;
pub mod profile;
pub mod run;
#[cfg(feature = "harness")]
pub mod script;
pub mod shelf;
pub mod store;
pub mod telling;
pub mod watch;
pub mod watchdog;
pub mod weights;
pub mod wire;

pub use error::Error;
pub use journal::{Event, Journal, MemoryJournal};
pub use kernel::{ActorState, Kernel, SystemState};
pub use model::{parse_manifest, ActorClass, ActorManifest, Message, OnStop, Schema};
pub use policy::{check, parse_policy, Finding, Policy, StopLevel};
pub use watchdog::{FullStopReport, Watchdog};
