//! Single-admission native model calls for interactive Studio clients.
//! The caller can withdraw interest immediately. After POST, provider settlement
//! uses the original deadline, independently of whether a result is still wanted.
use super::{generate, lease, Interrupted, Submission, Wire};
use crate::neural_runtime::campaign::{HostPressure, SharedRequest};
use std::time::Instant;

/// One request line has already been consumed. EOF, stray input or a broken
/// pipe revokes the initiating Studio instance's right to receive a result.
pub(crate) fn owner_watch() -> std::io::Result<impl Fn() -> bool> {
    use std::io::Read;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    let closed = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&closed);
    std::thread::Builder::new().spawn(move || {
        let _ = std::io::stdin().read(&mut [0]);
        signal.store(true, Ordering::Release);
    })?;
    Ok(move || closed.load(Ordering::Acquire))
}

#[derive(Clone, Copy)]
pub(crate) enum Purpose {
    Handoff,
    Inspection,
    ReviewedFields,
}

impl Purpose {
    fn recipe(self) -> &'static str {
        match self {
            Self::Handoff => "owned-handoff",
            Self::Inspection => "folder-inspection",
            Self::ReviewedFields => "focused",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestError {
    MemoryPressure,
    Unavailable,
    Cancelled,
    Timeout,
    SettlementUnknown,
}

impl std::fmt::Display for RequestError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::MemoryPressure => "provider admission deferred under measured host pressure",
            Self::Unavailable => "local model unavailable",
            Self::Cancelled => "local model request stopped",
            Self::Timeout => "local model request timed out",
            Self::SettlementUnknown => "local model completion unconfirmed",
        })
    }
}
impl std::error::Error for RequestError {}

/// Keep the same port lease across a bounded folder replan. One guard cannot
/// dispatch to another endpoint or submit a second request concurrently.
pub(crate) struct Session {
    port: u16,
    _lease: std::fs::File,
}

impl Session {
    pub(crate) fn acquire(port: u16) -> Result<Self, RequestError> {
        Ok(Self {
            port,
            _lease: lease(port).map_err(|_| RequestError::Unavailable)?,
        })
    }

    pub(crate) fn request(
        &mut self,
        purpose: Purpose,
        body: &str,
        deadline: Instant,
        withdrawn: impl Fn() -> bool,
        eligible: impl Fn() -> bool,
        submitted: &mut Submission,
    ) -> Result<Wire, RequestError> {
        if withdrawn() || !eligible() {
            return Err(RequestError::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(RequestError::Timeout);
        }
        if body.len() > 4096 || *submitted != Submission::NotAttempted {
            return Err(RequestError::Unavailable);
        }
        #[derive(serde::Deserialize)]
        struct Target {
            model: String,
        }
        let target: Target = serde_json::from_str(body).map_err(|_| RequestError::Unavailable)?;
        let slot = SharedRequest::begin(purpose.recipe(), &target.model).map_err(|error| {
            if error.is::<HostPressure>() {
                RequestError::MemoryPressure
            } else {
                RequestError::Unavailable
            }
        })?;
        self.exchange(slot, body, deadline, withdrawn, eligible, submitted)
    }

    #[cfg(test)]
    pub(crate) fn fixture_exchange(
        &mut self,
        slot: SharedRequest,
        body: &str,
        deadline: Instant,
        withdrawn: impl Fn() -> bool,
        eligible: impl Fn() -> bool,
        submitted: &mut Submission,
    ) -> Result<Wire, RequestError> {
        self.exchange(slot, body, deadline, withdrawn, eligible, submitted)
    }

    fn exchange(
        &mut self,
        slot: SharedRequest,
        body: &str,
        deadline: Instant,
        withdrawn: impl Fn() -> bool,
        eligible: impl Fn() -> bool,
        submitted: &mut Submission,
    ) -> Result<Wire, RequestError> {
        let wire = generate(
            body,
            self.port,
            deadline,
            |state| state == Submission::NotAttempted && (withdrawn() || !eligible()),
            submitted,
        );
        let settled = submitted.release_proven();
        slot.close(settled)
            .map_err(|_| RequestError::SettlementUnknown)?;
        if !settled {
            return Err(RequestError::SettlementUnknown);
        }
        // Eligibility is evaluated at submission. Ownership is required again
        // to accept the result. Consumers still re-check the live scene.
        if withdrawn() {
            return Err(RequestError::Cancelled);
        }
        let wire = wire.map_err(|error| match error {
            Interrupted::Cancelled => RequestError::Cancelled,
            Interrupted::Timeout => RequestError::Timeout,
        })?;
        // Settlement can wait on durable accounting. Keep the reservation
        // released when proven, but do not deliver a reply beyond the
        // original acceptance deadline.
        if Instant::now() >= deadline {
            return Err(RequestError::Timeout);
        }
        Ok(wire)
    }
}
