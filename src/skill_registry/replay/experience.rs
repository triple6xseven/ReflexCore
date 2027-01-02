//! Compare the side table with already checked decisions. No saved row is
//! deserialized as a training sample or allowed to authorize another action.
use super::{
    decision::{self, Phase, Provenance, State},
    ledger,
};
use crate::Result;
use rusqlite::Connection;
use serde_json::Value;

#[derive(serde::Serialize)]
pub(super) struct Report {
    pub status: &'static str,
    opted_in: bool,
    pub confirmed_examples: usize,
    model_updated: bool,
    #[serde(skip)]
    identity: (String, String),
}

impl Report {
    // Two studies that share either identity cannot be counted as two
    // independent demonstrations. Keep the IDs out of the public summary.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.identity.0 == other.identity.0 || self.identity.1 == other.identity.1
    }
}

pub(super) struct Audit {
    identity: (String, String),
    opted_in: bool,
    rows: Vec<(String, String)>,
    matched: usize,
    conflict: bool,
}

impl Audit {
    pub fn new(db: &Connection) -> Result<Self> {
        let (enabled, identity) = db.query_row(
            "SELECT collect_samples, session, run FROM run_policy",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    (r.get::<_, String>(1)?, r.get::<_, String>(2)?),
                ))
            },
        )?;
        let mut query = db.prepare("SELECT effect,sample_json FROM examples LIMIT 3")?;
        let mut rows = Vec::new();
        let mut conflict =
            !matches!(enabled, 0 | 1) || identity.0.is_empty() || identity.1.is_empty();
        for row in query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            match row {
                Ok(pair) => rows.push(pair),
                Err(_) => conflict = true,
            }
        }
        Ok(Self {
            identity,
            opted_in: enabled == 1,
            rows,
            matched: 0,
            conflict,
        })
    }

    pub fn observe(
        &mut self,
        phase: Phase,
        before: &Value,
        result: &Value,
        effect: &str,
        origin: Option<&Provenance>,
    ) {
        let wanted = self.opted_in && phase.panel().is_some_and(|p| p.is_training());
        self.conflict |= before["scope"]["collect"] != wanted;
        if !wanted {
            self.conflict |= !before["observation"].is_null() || !result["episode"].is_null();
            return;
        }
        if self.rows.iter().any(|(id, body)| {
            id == effect && agrees(phase, before, result, effect, body, origin) == Some(true)
        }) {
            self.matched += 1;
        } else {
            self.conflict = true;
        }
    }

    pub fn report(self, sealed: Option<bool>, changed: usize, unresolved: usize) -> Report {
        let state = if self.conflict || self.rows.len() != self.matched || self.matched > 2 {
            "conflict"
        } else if !self.opted_in {
            "off"
        } else if sealed.is_none() {
            "legacy"
        } else if sealed != Some(true) || unresolved > 0 || self.matched != 2 {
            "incomplete"
        } else if changed != 0 {
            "unconfirmed"
        } else {
            "matched"
        };
        Report {
            identity: self.identity,
            status: state,
            opted_in: self.opted_in,
            confirmed_examples: if state == "matched" { self.matched } else { 0 },
            model_updated: false,
        }
    }
}

// The history reader has already checked the phase, state transition,
// selected option and monotonic clock bounds before calling this comparison.
fn agrees(
    phase: Phase,
    b: &Value,
    r: &Value,
    effect: &str,
    body: &str,
    origin: Option<&Provenance>,
) -> Option<bool> {
    let s = &b["scope"];
    let obs = &b["observation"];
    let episode = &r["episode"];
    let panel = serde_json::to_value(phase.panel()?).ok()?;
    let chosen: u8 = serde_json::from_value(r["selected"].clone()).ok()?;
    let issued = b["issued"].as_u64()?;
    let age = issued.checked_sub(b["before"]["tick"].as_u64()?)?;
    let elapsed = r["after"]["tick"].as_u64()?.checked_sub(issued)?;
    let start: State = serde_json::from_value(b["before"]["state"].clone()).ok()?;
    let end: State = serde_json::from_value(r["after"]["state"].clone()).ok()?;
    let candidates = obs["candidates"].as_array()?;
    if obs["id"] != s["generation"]
        || obs["panel"] != panel
        || episode["observation"] != *obs
        || episode["chosen_id"] != chosen
        || candidates.len() != 2
    {
        return Some(false);
    }
    // The compact decision JSON and the SQLite projection serialize floats
    // differently. Compare the exact input precision used by the learner.
    for (id, c) in [1u8, 2].into_iter().zip(candidates) {
        let v: [f32; 8] = serde_json::from_value(c["features"].clone()).ok()?;
        if c["id"] != id || c["legal"] != true || v != decision::features(age, chosen, id) {
            return Some(false);
        }
    }
    let metrics: [f32; 4] =
        serde_json::from_value(episode["witness"]["Verified"]["metrics"].clone()).ok()?;
    Some(
        metrics == decision::metrics(start, end, elapsed)
            && body
                == ledger::example(
                    phase,
                    r["selection"].as_str()?,
                    effect,
                    s["compatibility"].as_str()?,
                    decision::features(age, chosen, chosen),
                    metrics,
                    origin,
                ),
    )
}
