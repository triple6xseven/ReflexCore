//! Independent reconstruction of the learned one-shot research overlay.
//! No recipe, hash, capsule, report or restored overlay grants fit authority.
use super::*;
use crate::skill_transfer::evaluation::forks::contextual as learner;

const SCHEMA: &str = "reflexcore.transfer.contextual-recipe.v1";
const PROTOCOL: &str = "journal.contextual.full-site.one-deviation.v1";
const TRAIN: usize = (learner::TRAIN_END - learner::TRAIN_START) as usize;
const MAX_TOTAL: usize = MAX_LINEAGE_STARTS + learner::MAX_ACQUISITION_STARTS + TRAIN;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    schema: String,
    protocol: String,
    parent: super::Export,
    parent_lineage_sha256: String,
    implementation_sha256: String,
    cases: Vec<CaseRef>,
    proof: learner::ReplayProof,
    parent_starts: usize,
    total_starts: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::skill_transfer) struct Export {
    recipe: Recipe,
    recipe_sha256: String,
}
fn implementation() -> TransferResult<String> {
    canonical_digest(
        SCHEMA,
        &[
            implementation_sha256()?,
            sha256(include_bytes!("../../../evaluation/forks/contextual.rs")),
            sha256(include_bytes!("../../../evaluation/forks.rs")),
            sha256(include_bytes!("../../contextual.rs")),
            sha256(include_bytes!("contextual.rs")),
        ],
    )
}
fn expected_cases() -> Vec<CaseRef> {
    (learner::TRAIN_START..learner::TRAIN_END)
        .map(|ordinal| CaseRef {
            ordinal,
            case_id: fixture_case_id(Domain::Journal, Split::Train, ordinal),
            configuration_sha256: fixture_config_id(Domain::Journal, Split::Train, ordinal),
        })
        .collect()
}
fn total(parent: usize, branches: usize) -> TransferResult<usize> {
    if !(1..=MAX_LINEAGE_STARTS).contains(&parent)
        || branches > learner::MAX_ACQUISITION_STARTS - TRAIN
    {
        return Err("contextual replay allocation outside hard bound".into());
    }
    Ok(parent + TRAIN + branches + TRAIN)
}
impl Export {
    fn new(recipe: Recipe) -> TransferResult<Self> {
        let recipe_sha256 = canonical_digest(SCHEMA, &recipe)?;
        Ok(Self {
            recipe,
            recipe_sha256,
        })
    }
}
fn preflight(e: &Export, pin: &str, limit: usize) -> TransferResult<()> {
    let r = &e.recipe;
    if r.schema != SCHEMA
        || r.protocol != PROTOCOL
        || !valid_hash(pin)
        || e.recipe_sha256 != pin
        || canonical_digest(SCHEMA, r)? != pin
        || !valid_hash(&r.implementation_sha256)
        || r.cases != expected_cases()
        || !(1..=MAX_TOTAL).contains(&limit)
        || r.total_starts > limit
        || r.total_starts != total(r.parent_starts, r.proof.branch_starts)?
        || r.proof.baseline_starts != TRAIN
        || r.proof.train_replay_starts != TRAIN
        || r.proof.acquisition_decisions > (TRAIN + r.proof.branch_starts) * 16
        || ![
            &r.proof.parent_sha256,
            &r.proof.batch_manifest_sha256,
            &r.proof.evidence_sha256,
            &r.proof.capsule_sha256,
            &r.proof.train_replay_sha256,
            &r.parent_lineage_sha256,
        ]
        .iter()
        .all(|h| valid_hash(h))
    {
        return Err("invalid contextual recipe or explicit replay allocation".into());
    }
    super::preflight(&r.parent, &r.parent.recipe_sha256, r.parent_starts)?;
    let last = r
        .parent
        .recipe
        .stages
        .last()
        .ok_or("missing contextual table parent")?;
    if last.expected_capsule_sha256 != r.proof.parent_sha256
        || last.expected_lineage_sha256 != r.parent_lineage_sha256
        || last.cumulative_charged_starts != r.parent_starts
    {
        return Err(
            "contextual recipe table parent capsule, lineage or allocation mismatch".into(),
        );
    }
    Ok(())
}
fn read(input: impl Read, pin: &str, limit: usize) -> TransferResult<Export> {
    let mut bytes = Vec::new();
    input
        .take((MAX_RECIPE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "could not read contextual recipe".to_owned())?;
    if bytes.len() > MAX_RECIPE_BYTES {
        return Err("contextual recipe exceeds byte limit".into());
    }
    let e: Export = serde_json::from_slice(&bytes)
        .map_err(|_| "invalid contextual recipe format".to_owned())?;
    preflight(&e, pin, limit)?;
    Ok(e)
}
/// Inert research-only capability. Deliberately cannot enter fit_batch or resume_owned.
struct RequalifiedOverlay {
    prepared: learner::Prepared,
    parent_capsule: CapsuleV1,
    physical_starts: usize,
    logical_parent_starts: usize,
    implementation_changed: bool,
}
fn replay(input: impl Read, pin: &str, limit: usize) -> TransferResult<RequalifiedOverlay> {
    let e = read(input, pin, limit)?;
    let r = e.recipe;
    let parent_bytes = serde_json::to_vec(&r.parent).map_err(|e| e.to_string())?;
    let parent = super::replay(
        parent_bytes.as_slice(),
        &r.parent.recipe_sha256,
        r.parent_starts,
    )?;
    if parent.candidate.lineage_sha256 != r.parent_lineage_sha256
        || parent.capsule().digest()? != r.proof.parent_sha256
        || parent.replayed_starts != r.parent_starts
    {
        return Err("contextual parent reconstruction diverged".into());
    }
    let ordinals: Vec<_> = r.cases.iter().map(|c| c.ordinal).collect();
    let batch = parent.collect_research_baseline(Domain::Journal, &ordinals, TRAIN)?;
    if batch.manifest_sha256() != r.proof.batch_manifest_sha256 {
        return Err("contextual reconstructed baseline manifest diverged before forks".into());
    }
    let prepared = learner::prepare_bounded(parent.capsule(), &batch, Some(r.proof.branch_starts))?;
    let actual = prepared.proof()?;
    if actual != r.proof {
        return Err(
            "contextual reconstructed evidence, artifact or TRAIN trajectory diverged".into(),
        );
    }
    let physical_starts = total(parent.replayed_starts, actual.branch_starts)?;
    Ok(RequalifiedOverlay {
        prepared,
        parent_capsule: parent.capsule().clone(),
        physical_starts,
        logical_parent_starts: parent.candidate.cumulative_charged_starts,
        implementation_changed: r.implementation_sha256 != implementation()?,
    })
}
#[derive(Debug, Serialize)]
pub(in crate::skill_transfer) struct Report {
    schema: &'static str,
    scope: &'static str,
    active_in_core: bool,
    auto_approved: bool,
    export: Export,
    restored_capsule_sha256: String,
    physical_replay_starts: usize,
    logical_parent_starts: usize,
    new_logical_support: usize,
    implementation_changed: bool,
    fresh_panel: learner::ReplayPanel,
}
// Freeze this export before any new held-out evaluation. All expectations
// derive from the actual admitted parent + full fresh TRAIN fork study.
pub(in crate::skill_transfer) fn freeze(
    parent: &Requalified,
    prepared: &learner::Prepared,
) -> TransferResult<Export> {
    let proof = prepared.proof()?;
    let parent_starts = parent.candidate.cumulative_charged_starts;
    let total_starts = total(parent_starts, proof.branch_starts)?;
    Export::new(Recipe {
        schema: SCHEMA.into(),
        protocol: PROTOCOL.into(),
        parent: parent.export_snapshot(),
        parent_lineage_sha256: parent.candidate.lineage_sha256.clone(),
        implementation_sha256: implementation()?,
        cases: expected_cases(),
        proof,
        parent_starts,
        total_starts,
    })
}
// All control fitting has completed before this first fresh holdout.
pub(in crate::skill_transfer) fn study(
    export: Export,
    prepared: &learner::Prepared,
) -> TransferResult<Report> {
    if export.recipe.proof != prepared.proof()? {
        return Err("contextual recipe and prepared candidate mismatch".into());
    }
    let total_starts = export.recipe.total_starts;
    let raw = serde_json::to_vec(&export).map_err(|e| e.to_string())?;
    let restored = replay(raw.as_slice(), &export.recipe_sha256, total_starts)?;
    drop(raw);
    // The full independent reconstruction already matched its pinned proof.
    // Do not retain duplicate working corpora during the new panel.
    let RequalifiedOverlay {
        prepared: reconstructed,
        parent_capsule,
        physical_starts,
        logical_parent_starts,
        implementation_changed,
    } = restored;
    let restored_capsule = reconstructed.capsule().clone();
    drop(reconstructed);
    let fresh_panel =
        learner::replay_panel(&parent_capsule, prepared.capsule(), &restored_capsule)?;
    Ok(Report{schema:"reflexcore.transfer.contextual-requalification.v1",scope:"independent owned TRAIN reconstruction; caller-pinned recipe is not historical authenticity; no fit authority or production activation; new holdout never used to learn",active_in_core:false,auto_approved:false,export,restored_capsule_sha256:restored_capsule.digest()?,physical_replay_starts:physical_starts,logical_parent_starts,new_logical_support:0,implementation_changed,fresh_panel})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    // Actual archived v12 recipe emitted by the benchmark before the
    // following test harness changed the implementation fingerprint.
    const ARCHIVE: &[u8] =
        include_bytes!("../../../../../tests/fixtures/skill-transfer-contextual-recipe-v12.json");
    const PIN: &str = "e81732c66469ddc48017488ffd9f7d7ca5469ec914c951b34b1579b40ba550a8";
    const CAPSULE: &str = "178bb76bb2edf24caaee9da18279019dfa83c292871ce0bf31c30f797de268f8";
    const PANEL: &str = "9f29967a6e778e33d6db141868b03d39de27282668e4583d415ae17b1ef05cbd";
    const STARTS: usize = 248;
    fn archive() -> Export {
        read(ARCHIVE, PIN, STARTS).unwrap()
    }
    fn raw(e: &Export) -> Vec<u8> {
        serde_json::to_vec(e).unwrap()
    }
    #[test]
    fn preflight_refuses_incoherent_anchors_allocation_and_schema() {
        let e = archive();
        assert_eq!(e.recipe.parent_starts, 96);
        assert!(read(ARCHIVE, PIN, STARTS - 1).is_err());
        assert!(read(ARCHIVE, &"a".repeat(64), STARTS).is_err());
        assert!(
            super::super::read(ARCHIVE, PIN, STARTS).is_err(),
            "overlay cannot become admitted table recipe"
        );
        for mutate in [
            (|r: &mut Recipe| r.parent_lineage_sha256 = "a".repeat(64)) as fn(&mut Recipe),
            |r| r.proof.parent_sha256 = "a".repeat(64),
            |r| r.proof.branch_starts = usize::MAX,
            |r| r.proof.baseline_starts = 17,
            |r| r.proof.train_replay_starts = 15,
            |r| r.cases.swap(0, 1),
            |r| r.protocol = "unknown".into(),
        ] {
            let mut r = e.recipe.clone();
            mutate(&mut r);
            let forged = Export::new(r).unwrap();
            assert!(read(raw(&forged).as_slice(), &forged.recipe_sha256, MAX_TOTAL).is_err());
        }
        let mut j = serde_json::to_value(&e).unwrap();
        j["recipe"]["raw_capsule"] = serde_json::json!({});
        assert!(read(serde_json::to_vec(&j).unwrap().as_slice(), PIN, STARTS).is_err());
        assert!(read(vec![b' '; MAX_RECIPE_BYTES + 1].as_slice(), PIN, STARTS).is_err());
    }
    #[test]
    fn coherent_underclaim_cannot_truncate_actual_fork_inventory() {
        let mut r = archive().recipe;
        r.proof.branch_starts -= 1;
        r.total_starts -= 1;
        let e = Export::new(r).unwrap();
        // Syntactically coherent, all hashes reanchored. Actual full
        // baseline inventory must still refuse BEFORE first fork reset.
        assert!(read(raw(&e).as_slice(), &e.recipe_sha256, STARTS - 1).is_ok());
        let error = replay(raw(&e).as_slice(), &e.recipe_sha256, STARTS - 1)
            .err()
            .unwrap();
        assert!(
            error.contains("complete contextual fork inventory"),
            "{error}"
        );
    }
    #[test]
    fn coherent_forged_evidence_never_grants_reconstructed_overlay() {
        let mut r = archive().recipe;
        // Both the envelope and expected proof are caller-controlled;
        // a new coherent pin still cannot repair evidence that was never observed.
        r.proof.evidence_sha256 = "a".repeat(64);
        let e = Export::new(r).unwrap();
        assert!(read(raw(&e).as_slice(), &e.recipe_sha256, STARTS).is_ok());
        let error = replay(raw(&e).as_slice(), &e.recipe_sha256, STARTS)
            .err()
            .unwrap();
        assert!(
            error.contains("reconstructed evidence, artifact or TRAIN trajectory diverged"),
            "{error}"
        );
    }
    #[test]
    fn independent_process_rebuilds_archived_trained_overlay() {
        let mut child=Command::new(std::env::current_exe().unwrap())
            .args(["--exact","skill_transfer::policy::admission::recipe::contextual::tests::contextual_replay_child","--nocapture"])
            .env("REFLEXCORE_CONTEXTUAL_RECIPE_PIN",PIN)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(ARCHIVE).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        let result: serde_json::Value = serde_json::from_str(
            text.lines()
                .find_map(|s| s.strip_prefix("CONTEXTUAL_REPLAY_CHILD:"))
                .expect("fresh child proof"),
        )
        .unwrap();
        assert_eq!(result["capsule"], CAPSULE);
        assert_eq!(result["panel"], PANEL);
        assert_eq!(result["physical_replay_starts"], STARTS);
        assert_eq!(result["logical_parent_starts"], 96);
        assert_eq!(result["implementation_changed"], true);
    }
    #[test]
    fn contextual_replay_child() {
        let Ok(pin) = std::env::var("REFLEXCORE_CONTEXTUAL_RECIPE_PIN") else {
            return;
        };
        let restored = replay(std::io::stdin().lock(), &pin, STARTS).unwrap();
        let panel = learner::archived_replay_panel_digest(restored.prepared.capsule()).unwrap();
        // Imported/qualified overlay still cannot be used as table fit parent.
        let batch = collect_teacher(Domain::Source, &[0]).unwrap();
        assert!(fit(Some(restored.prepared.capsule()), batch.raw()).is_err());
        println!(
            "CONTEXTUAL_REPLAY_CHILD:{}",
            serde_json::json!({"capsule":restored.prepared.capsule().digest().unwrap(),"panel":panel,"physical_replay_starts":restored.physical_starts,"logical_parent_starts":restored.logical_parent_starts,"implementation_changed":restored.implementation_changed})
        );
    }
}
