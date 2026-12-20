//! What a kernel call can fail with.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// An actor manifest is malformed.
    Manifest(String),
    /// A policy is malformed, or failed the pre-run check.
    Policy(String),
    /// The policy does not allow the action. The denial is already recorded.
    Denied { what: String, reason: String },
    /// The journal could not be written, so the kernel refuses to proceed.
    JournalUnavailable(String),
    /// A full stop is in effect, or ended this run.
    StopLatched(String),
    /// The actor is paused, holding, switched out, stopped or killed.
    ActorNotRunning(String),
    /// The call makes no sense in the kernel's present state.
    Script(String),
}

impl Error {
    /// A short fixed name, the same in every kernel.
    pub fn name(&self) -> &'static str {
        match self {
            Error::Manifest(_) | Error::Script(_) => "error",
            Error::Policy(_) => "policy_error",
            Error::Denied { .. } => "denied",
            Error::JournalUnavailable(_) => "journal_unavailable",
            Error::StopLatched(_) => "latched",
            Error::ActorNotRunning(_) => "not_running",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Denied { what, reason } => write!(f, "{what}: {reason}"),
            Error::Manifest(text)
            | Error::Policy(text)
            | Error::JournalUnavailable(text)
            | Error::StopLatched(text)
            | Error::ActorNotRunning(text)
            | Error::Script(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for Error {}
