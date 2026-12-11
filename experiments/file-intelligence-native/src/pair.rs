use crate::store::Snapshot;
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Observation {
    generation: i64,
    observed_utc_ms: Option<i64>,
    coverage: Option<&'static str>,
}

impl Observation {
    fn from(snapshot: &Snapshot) -> Self {
        Self {
            generation: snapshot.generation(),
            observed_utc_ms: snapshot.observed_utc_ms(),
            coverage: snapshot.complete_coverage().map(|complete| {
                if complete {
                    "complete"
                } else {
                    "partial"
                }
            }),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Pair<'a> {
    scope: i64,
    root: &'a str,
    current: Observation,
    previous: Option<Observation>,
    pub(crate) comparison: &'static str,
    reason: Option<&'static str>,
}

pub(crate) fn describe<'a>(current: &'a Snapshot, previous: Option<&Snapshot>) -> Pair<'a> {
    let mut reply = Pair {
        scope: current.scope(),
        root: current.root(),
        current: Observation::from(current),
        previous: None,
        comparison: "no_baseline",
        reason: Some("missing_previous"),
    };
    let Some(previous) = previous else {
        return reply;
    };

    if current.scope() != previous.scope()
        || current.root() != previous.root()
        || current.volume() != previous.volume()
        || current.managed_token() != previous.managed_token()
        || current.root_file_id().is_none()
        || current.root_file_id() != previous.root_file_id()
        || previous.generation().checked_add(1) != Some(current.generation())
    {
        reply.reason = Some("incompatible_observations");
        return reply;
    }
    reply.previous = Some(Observation::from(previous));

    if current.observed_utc_ms().is_none() || previous.observed_utc_ms().is_none() {
        reply.reason = Some("unknown_observation_time");
    } else {
        reply.comparison = if current.complete_coverage() == Some(true)
            && previous.complete_coverage() == Some(true)
        {
            "complete"
        } else {
            "limited_coverage"
        };
        reply.reason = None;
    }
    reply
}
