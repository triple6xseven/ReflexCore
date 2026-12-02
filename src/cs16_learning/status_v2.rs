//! Read-only Studio view of the existing fit ledger and its v2 assessment.
//! These fields are descriptive and carry no policy-selection authority.
use super::{digest, store, Result, FIT_UPDATES, STARTS};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub(super) const FIT_SCHEMA: &str = "reflexcore.cs16.approach-fit.v2";
pub(super) const REPORT_SCHEMA: &str = "reflexcore.cs16.approach-qualification.v2";

#[derive(Deserialize, Serialize)]
pub(super) struct Assessment {
    pub schema: String,
    pub candidate: String,
    pub experience_vs_baseline: String,
    pub neural_vs_experience: String,
    pub changed_empirical: u32,
    pub changed_neural: u32,
    pub observed: [usize; 3],
}

impl Assessment {
    fn valid(&self, candidate: &str) -> bool {
        self.schema == REPORT_SCHEMA
            && self.candidate == candidate
            && [
                (self.experience_vs_baseline.as_str(), self.changed_empirical),
                (self.neural_vs_experience.as_str(), self.changed_neural),
            ]
            .into_iter()
            .all(|(value, changed)| match value {
                "INCOMPLETE" => self.observed != [STARTS; 3],
                "FAIL" => self.observed == [STARTS; 3],
                "PASS" => self.observed == [STARTS; 3] && changed > 0,
                _ => false,
            })
            && self.observed.iter().all(|n| *n <= STARTS)
            && self.changed_empirical as usize <= self.observed[1]
            && self.changed_neural as usize <= self.observed[2]
    }
}

#[derive(Deserialize)]
struct Fit {
    schema: String,
    map: String,
    controller: String,
    updates: u32,
    initial_weights: String,
    final_weights: String,
}

#[derive(Serialize)]
pub(super) struct Status {
    candidate: String,
    updates: u32,
    initial_weights: String,
    final_weights: String,
    assessment: Option<Assessment>,
}

pub(super) fn read(
    db: &Connection,
    path: &Path,
    map: &str,
    controller: &str,
) -> Result<Option<Status>> {
    let found: Option<(String, String)> = db
        .query_row(
            "SELECT candidate_sha, payload FROM fit WHERE state='v2_finished'
         AND map_sha=?1 AND json_valid(payload)
         AND json_extract(payload,'$.schema')=?2
         AND json_extract(payload,'$.controller')=?3 ORDER BY id DESC LIMIT 1",
            params![map, FIT_SCHEMA, controller],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((identity, payload)) = found else {
        return Ok(None);
    };
    if payload.len() > 32 << 10
        || !digest(&identity, 64)
        || format!("{:x}", Sha256::digest(payload.as_bytes())) != identity
    {
        return Err("invalid V2 fit payload digest".into());
    }
    let fit: Fit = serde_json::from_str(&payload)?;
    if fit.schema != FIT_SCHEMA
        || fit.map != map
        || fit.controller != controller
        || fit.updates != FIT_UPDATES
        || !digest(&fit.initial_weights, 64)
        || !digest(&fit.final_weights, 64)
        || fit.initial_weights == fit.final_weights
    {
        return Err("invalid V2 fit status".into());
    }
    let assessment = store::read_text(&path.join("latest-v2-assessment.json"), 4096)?
        .and_then(|contents| serde_json::from_str::<Assessment>(&contents).ok())
        .filter(|value| value.valid(&identity));
    Ok(Some(Status {
        candidate: identity,
        updates: fit.updates,
        initial_weights: fit.initial_weights,
        final_weights: fit.final_weights,
        assessment,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_v2_metadata_is_bound_to_candidate_and_baseline() {
        let path =
            std::env::temp_dir().join(format!("rc-v2-status-{}", crate::task_integrity::run_id()));
        std::fs::create_dir(&path).unwrap();
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE fit(id INTEGER PRIMARY KEY, map_sha TEXT, state TEXT, candidate_sha TEXT, payload TEXT);")
            .unwrap();
        let map = "1".repeat(64);
        let controller = "2".repeat(64);
        let payload = serde_json::json!({"schema":FIT_SCHEMA,"map":map,"controller":controller,"updates":FIT_UPDATES,
            "initial_weights":"3".repeat(64),"final_weights":"4".repeat(64)}).to_string();
        let candidate = format!("{:x}", Sha256::digest(payload.as_bytes()));
        db.execute(
            "INSERT INTO fit VALUES(1,?1,'v2_finished',?2,?3)",
            params![map, candidate, payload],
        )
        .unwrap();
        let mut assessment = Assessment {
            schema: REPORT_SCHEMA.into(),
            candidate: candidate.clone(),
            experience_vs_baseline: "INCOMPLETE".into(),
            neural_vs_experience: "INCOMPLETE".into(),
            changed_empirical: 1,
            changed_neural: 0,
            observed: [11, 12, 12],
        };
        let report = path.join("latest-v2-assessment.json");
        std::fs::write(&report, &serde_json::to_vec(&assessment).unwrap()).unwrap();
        assert_eq!(
            read(&db, &path, &map, &controller)
                .unwrap()
                .unwrap()
                .assessment
                .unwrap()
                .changed_empirical,
            1
        );
        assert!(read(&db, &path, &map, &"5".repeat(64)).unwrap().is_none());
        assessment.neural_vs_experience = "PASS".into();
        assert!(!assessment.valid(&candidate));
        assessment.neural_vs_experience = "INCOMPLETE".into();
        assessment.candidate = "5".repeat(64);
        std::fs::write(&report, &serde_json::to_vec(&assessment).unwrap()).unwrap();
        assert!(read(&db, &path, &map, &controller)
            .unwrap()
            .unwrap()
            .assessment
            .is_none());
        std::fs::remove_file(report).unwrap();
        std::fs::remove_dir(path).unwrap();
    }
}
