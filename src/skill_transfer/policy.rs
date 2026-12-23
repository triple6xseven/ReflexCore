//! Offline imitation policy for the bounded effect-resolution contract.
//!
//! This is a selector of observation intents, not an executor or an admission
//! mechanism. Only complete, independently resolved, intervention-free
//! episodes contribute examples. Both fresh confirmation and fresh
//! contradiction resolve the pending effect; contradiction is not task
//! success. Their recorded choices are demonstrations,
//! not counterfactual labels or per-action causal rewards. A previous capsule
//! contributes at most eight pseudocounts per cell; this is a bounded, lossy
//! prior, not full replay or a guarantee of retention. Evaluation must measure
//! retention against the frozen parent before a candidate can be considered.
use super::{
    capsule::CapsuleV1,
    contract::{
        sha256, valid_hash, EffectState, EpisodeV1, Freshness, Intent, Observation, Outcome,
        TransferResult,
    },
    corpus::CorpusV1,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const BACKEND: &str = "recovery.table";
const BACKEND_VERSION: u32 = 1;
const TABLE_SCHEMA: &str = "reflexcore.transfer.recovery-table.v1";
const PRIOR_LIMIT: u16 = 8;
const MIN_SUPPORT: u16 = 2;
const MAX_DEMONSTRATIONS: u16 = 256;
// History is capped rather than silently evicted: a discarded identity could
// otherwise allow the same eligible episode to masquerade as fresh support.
const MAX_LINEAGE_EPISODES: usize = 512;
const CONTEXTS: u16 = 4 * 3 * 5 * 4 * 2;
const INTENTS: [Intent; 4] = [
    Intent::Wait,
    Intent::Reobserve,
    Intent::AlternateCheck,
    Intent::Stop,
];

/// A read-only policy. The caller must enforce `Observation::permits`, its
/// own episode budget, and independent verification. `Stop` is also the
/// conservative sentinel for terminal or invalid input (not a dispatch).
pub trait Policy {
    fn propose(&self, observation: &Observation) -> Intent;
    fn revision(&self) -> String;
}

/// Deterministic reference policy. A read may be premature while a fresh
/// pending effect settles. Prefer a permitted alternative after a longer
/// delay, otherwise inspect; never act on an exhausted read budget.
#[derive(Clone, Copy, Debug, Default)]
pub struct FixedPolicy;

impl Policy for FixedPolicy {
    fn propose(&self, observation: &Observation) -> Intent {
        if observation.validate().is_err() || observation.remaining_reads == 0 {
            return Intent::Stop;
        }
        if observation.state == EffectState::Pending
            && observation.freshness == Freshness::Fresh
            && observation.pending_ms < 1_000
            && observation.permits(Intent::Wait)
        {
            return Intent::Wait;
        }
        if observation.pending_ms >= 2_000 && observation.permits(Intent::AlternateCheck) {
            return Intent::AlternateCheck;
        }
        if observation.permits(Intent::Reobserve) {
            return Intent::Reobserve;
        }
        Intent::Stop
    }

    fn revision(&self) -> String {
        sha256(b"reflexcore.transfer.recovery-fixed.v1")
    }
}

// The feature representation is deliberately coarse and fixed by backend v1.
// It excludes environment, family, adapter identity, and all unobserved truth.
// Time bins are [0,250), [250,1000), [1000,3000), [3000,8000), [8000,120000].
// Read bins are 0, 1, 2..3, 4..32. The dimensions are state, freshness, time,
// remaining reads, and alternative availability. The dense key space is 480.
fn context(observation: &Observation) -> u16 {
    let state = match observation.state {
        EffectState::Pending => 0,
        EffectState::Confirmed => 1,
        EffectState::Contradicted => 2,
        EffectState::Unknown => 3,
    };
    let freshness = match observation.freshness {
        Freshness::Fresh => 0,
        Freshness::Stale => 1,
        Freshness::Unavailable => 2,
    };
    let time = match observation.pending_ms {
        0..=249 => 0,
        250..=999 => 1,
        1_000..=2_999 => 2,
        3_000..=7_999 => 3,
        _ => 4,
    };
    let reads = match observation.remaining_reads {
        0 => 0,
        1 => 1,
        2..=3 => 2,
        _ => 3,
    };
    (((state * 3 + freshness) * 5 + time) * 4 + reads) * 2
        + u16::from(observation.alternate_available)
}

fn representative(key: u16) -> Observation {
    // Only called after key < CONTEXTS. Permitted intents depend on the exact
    // categorical dimensions, including zero vs. nonzero remaining reads.
    let alternate_available = key % 2 == 1;
    let key = usize::from(key / 2);
    Observation {
        remaining_reads: [0, 1, 2, 4][key % 4],
        pending_ms: [0, 250, 1_000, 3_000, 8_000][(key / 4) % 5],
        freshness: [Freshness::Fresh, Freshness::Stale, Freshness::Unavailable][(key / 20) % 3],
        state: [
            EffectState::Pending,
            EffectState::Confirmed,
            EffectState::Contradicted,
            EffectState::Unknown,
        ][key / 60],
        alternate_available,
    }
}

fn intent_index(intent: Intent) -> usize {
    match intent {
        Intent::Wait => 0,
        Intent::Reobserve => 1,
        Intent::AlternateCheck => 2,
        Intent::Stop => 3,
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TableArtifact {
    schema: String,
    // Number of newly eligible episodes (not transitions or synthetic draws).
    demonstrations: u16,
    // Sorted hashes of eligible episode IDs across this fitted lineage. The
    // corpus remains local; this is deduplication, not proof of authenticity.
    eligible_ids: Vec<String>,
    rows: Vec<TableRow>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TableRow {
    context: u16,
    counts: [u16; 4],
}

/// Loaded immutable capsule. Lookup is bounded and does not access the
/// training corpus, model service, environment, filesystem, or network.
#[derive(Debug)]
pub struct TablePolicy {
    counts: BTreeMap<u16, [u16; 4]>,
    eligible_ids: BTreeSet<String>,
    revision: String,
}

impl Policy for TablePolicy {
    fn propose(&self, observation: &Observation) -> Intent {
        if observation.validate().is_err() {
            return Intent::Stop;
        }
        let Some(counts) = self.counts.get(&context(observation)) else {
            return FixedPolicy.propose(observation);
        };
        let mut best = None;
        let mut best_count = 0;
        let mut tie = false;
        for (intent, count) in INTENTS.into_iter().zip(*counts) {
            if !observation.permits(intent) || count == 0 {
                continue;
            }
            if count > best_count {
                best_count = count;
                best = Some(intent);
                tie = false;
            } else if count == best_count {
                tie = true;
            }
        }
        if best_count >= MIN_SUPPORT && !tie {
            if let Some(intent) = best {
                return intent;
            }
        }
        FixedPolicy.propose(observation)
    }

    fn revision(&self) -> String {
        self.revision.clone()
    }
}

/// Keep at most eight votes in each parent context. Largest-remainder
/// rescaling preserves a deterministic approximation to the old distribution
/// without giving a large source corpus unbounded weight over new data.
fn prior(counts: [u16; 4]) -> [u16; 4] {
    let total: u32 = counts.iter().map(|&count| u32::from(count)).sum();
    if total <= u32::from(PRIOR_LIMIT) {
        return counts;
    }
    let scaled = counts.map(|count| u32::from(count) * u32::from(PRIOR_LIMIT));
    let mut result = scaled.map(|count| (count / total) as u16);
    let mut order = [0usize, 1, 2, 3];
    order.sort_by_key(|&index| (std::cmp::Reverse(scaled[index] % total), index));
    let remainder = PRIOR_LIMIT - result.iter().sum::<u16>();
    for &index in order.iter().take(usize::from(remainder)) {
        result[index] += 1;
    }
    result
}

/// v1 only fits the two owned fixtures. Matching these descriptive identities
/// is a compatibility check, not proof that external JSON is authentic or
/// authorized. Holdout families never enter the learner, even if unresolved.
fn is_training_fixture(episode: &EpisodeV1) -> bool {
    let binding = &episode.binding;
    if binding.adapter_version != 1 || binding.verifier_version != 1 {
        return false;
    }
    let (adapter, verifier, prefix) = match binding.environment.as_str() {
        "source" => ("memory_mailbox", "mailbox_readback", "source.train."),
        "target" => (
            "owned_file_export",
            "independent_disk_readback",
            "target.train.",
        ),
        _ => return false,
    };
    binding.adapter == adapter
        && binding.verifier == verifier
        && episode
            .family
            .strip_prefix(prefix)
            .is_some_and(|suffix| !suffix.is_empty())
}

/// Fit an inactive candidate with a new dataset digest and optional, exact
/// parent digest. Each distinct (context,intent) pair contributes at most one
/// vote per eligible episode, so repeated observations within one run cannot
/// dominate support. Unknown intermediate findings are part of the recorded
/// demonstration; they do not earn a standalone positive effect label. If
/// no independently resolved, intervention-free demonstration exists, reject
/// the fit. A verified mismatch resolves the observation but is not a success
/// of the original task. Unresolved or interrupted episodes do not teach.
/// Eligible episode identities cannot be reused along a single fitted lineage;
/// if the lineage fills its bounded manifest, begin a new curated experiment
/// instead of silently forgetting old identities.
pub fn fit(parent: Option<&CapsuleV1>, corpus: &CorpusV1) -> TransferResult<CapsuleV1> {
    corpus.validate()?;
    if !corpus.episodes.iter().all(is_training_fixture) {
        return Err("recovery.table v1 requires compatible owned training fixtures".into());
    }
    let (mut counts, mut eligible_ids) = if let Some(parent) = parent {
        let parent = load(parent)?;
        let counts = parent
            .counts
            .into_iter()
            .map(|(key, count)| (key, prior(count)))
            .collect::<BTreeMap<_, _>>();
        (counts, parent.eligible_ids)
    } else {
        (BTreeMap::new(), BTreeSet::new())
    };
    let mut demonstrations = 0u16;
    for episode in &corpus.episodes {
        if !matches!(episode.terminal, Outcome::Confirmed | Outcome::Mismatch)
            || episode.interventions != 0
        {
            continue;
        }
        let selected: BTreeSet<_> = episode
            .decisions
            .iter()
            .map(|decision| {
                (
                    context(&decision.observation),
                    intent_index(decision.intent),
                )
            })
            .collect();
        if selected.is_empty() {
            continue;
        }
        if !eligible_ids.insert(sha256(episode.episode_id.as_bytes())) {
            return Err("eligible episode identity already used in parent lineage".into());
        }
        if eligible_ids.len() > MAX_LINEAGE_EPISODES {
            return Err("policy lineage episode limit exceeded".into());
        }
        demonstrations = demonstrations
            .checked_add(1)
            .ok_or("demonstration count overflow")?;
        if demonstrations > MAX_DEMONSTRATIONS {
            return Err("demonstration limit exceeded".into());
        }
        for (key, index) in selected {
            let count = &mut counts.entry(key).or_insert([0; 4])[index];
            *count = count.checked_add(1).ok_or("policy count overflow")?;
        }
    }
    if demonstrations == 0 {
        return Err("no independently resolved, intervention-free demonstrations".into());
    }
    let artifact = TableArtifact {
        schema: TABLE_SCHEMA.into(),
        demonstrations,
        eligible_ids: eligible_ids.into_iter().collect(),
        rows: counts
            .into_iter()
            .filter(|(_, counts)| counts.iter().any(|&count| count != 0))
            .map(|(context, counts)| TableRow { context, counts })
            .collect(),
    };
    let bytes = serde_json::to_vec(&artifact).map_err(|error| error.to_string())?;
    let parent_sha256 = parent.map(CapsuleV1::digest).transpose()?;
    CapsuleV1::new(
        BACKEND,
        BACKEND_VERSION,
        parent_sha256,
        corpus.digest()?,
        bytes,
    )
}

/// Reject invalid envelopes, wrong backend versions and noncanonical or
/// structurally invalid table artifacts. This loads data only; it grants no
/// authority and does not turn an inactive candidate into a live policy.
pub fn load(capsule: &CapsuleV1) -> TransferResult<TablePolicy> {
    capsule.validate()?;
    if capsule.backend != BACKEND || capsule.backend_version != BACKEND_VERSION {
        return Err("unsupported recovery policy backend".into());
    }
    let artifact: TableArtifact =
        serde_json::from_slice(&capsule.artifact).map_err(|error| error.to_string())?;
    if artifact.schema != TABLE_SCHEMA
        || !(1..=MAX_DEMONSTRATIONS).contains(&artifact.demonstrations)
        || artifact.eligible_ids.len() < usize::from(artifact.demonstrations)
        || artifact.eligible_ids.len() > MAX_LINEAGE_EPISODES
        || (capsule.parent_sha256.is_none()
            && artifact.eligible_ids.len() != usize::from(artifact.demonstrations))
        || (capsule.parent_sha256.is_some()
            && artifact.eligible_ids.len() <= usize::from(artifact.demonstrations))
        || !artifact.eligible_ids.iter().all(|id| valid_hash(id))
        || artifact
            .eligible_ids
            .windows(2)
            .any(|pair| pair[0] >= pair[1])
        || artifact.rows.is_empty()
        || artifact.rows.len() > usize::from(CONTEXTS)
        || serde_json::to_vec(&artifact).map_err(|error| error.to_string())? != capsule.artifact
    {
        return Err("invalid or noncanonical recovery table".into());
    }
    let cap = artifact.demonstrations
        + if capsule.parent_sha256.is_some() {
            PRIOR_LIMIT
        } else {
            0
        };
    let mut counts = BTreeMap::new();
    let mut previous = None;
    for row in artifact.rows {
        if row.context >= CONTEXTS
            || previous.is_some_and(|key| key >= row.context)
            || row.counts.iter().all(|&count| count == 0)
            // Stop cannot be the verifying choice or appear before a verified finding.
            || row.counts[intent_index(Intent::Stop)] != 0
        {
            return Err("invalid recovery table row ordering or key".into());
        }
        previous = Some(row.context);
        let observation = representative(row.context);
        if observation.validate().is_err()
            || INTENTS
                .into_iter()
                .zip(row.counts)
                .any(|(intent, count)| count > cap || (count != 0 && !observation.permits(intent)))
        {
            return Err("invalid recovery table row votes".into());
        }
        counts.insert(row.context, row.counts);
    }
    Ok(TablePolicy {
        counts,
        eligible_ids: artifact.eligible_ids.into_iter().collect(),
        revision: capsule.digest()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_transfer::contract::{Binding, Contract, Decision};

    fn observation() -> Observation {
        Observation {
            state: EffectState::Pending,
            freshness: Freshness::Fresh,
            pending_ms: 600,
            remaining_reads: 4,
            alternate_available: true,
        }
    }

    fn demonstration(id: &str, intent: Intent) -> EpisodeV1 {
        let before = observation();
        let mut next = before.clone();
        next.state = EffectState::Confirmed;
        next.pending_ms += 10;
        if matches!(intent, Intent::Reobserve | Intent::AlternateCheck) {
            next.remaining_reads -= 1;
        }
        EpisodeV1 {
            schema: "reflexcore.transfer.episode.v1".into(),
            episode_id: id.into(),
            family: "source.train.synthetic-family".into(),
            contract: Contract::pending(),
            binding: Binding {
                environment: "source".into(),
                adapter: "memory_mailbox".into(),
                adapter_version: 1,
                verifier: "mailbox_readback".into(),
                verifier_version: 1,
            },
            policy_sha256: sha256(b"demo-policy"),
            decisions: vec![Decision {
                sequence: 1,
                observation: before,
                intent,
                next,
                finding: Outcome::Confirmed,
            }],
            terminal: Outcome::Confirmed,
            interventions: 0,
        }
    }

    fn target_demonstration(id: &str, intent: Intent) -> EpisodeV1 {
        let mut episode = demonstration(id, intent);
        episode.family = "target.train.synthetic-family".into();
        episode.binding.environment = "target".into();
        episode.binding.adapter = "owned_file_export".into();
        episode.binding.verifier = "independent_disk_readback".into();
        episode
    }

    fn corpus(episodes: Vec<EpisodeV1>) -> CorpusV1 {
        CorpusV1 {
            schema: "reflexcore.transfer.corpus.v1".into(),
            episodes,
        }
    }

    #[test]
    fn fit_is_deterministic_and_parent_is_immutable() {
        let source = corpus(vec![
            demonstration("source-1", Intent::AlternateCheck),
            demonstration("source-2", Intent::AlternateCheck),
        ]);
        let parent = fit(None, &source).unwrap();
        let digest = parent.digest().unwrap();
        assert_eq!(fit(None, &source).unwrap().digest().unwrap(), digest);
        let base = load(&parent).unwrap();
        assert_eq!(base.revision(), digest);
        assert_eq!(base.propose(&observation()), Intent::AlternateCheck);
        assert_eq!(FixedPolicy.propose(&observation()), Intent::Wait);
        let target = corpus(
            (0..4)
                .map(|i| target_demonstration(&format!("target-{i}"), Intent::Reobserve))
                .collect(),
        );
        let adapted = fit(Some(&parent), &target).unwrap();
        let scratch = fit(None, &target).unwrap();
        assert_eq!(adapted.parent_sha256, Some(digest.clone()));
        assert_eq!(adapted.corpus_sha256, target.digest().unwrap());
        assert_ne!(adapted.digest().unwrap(), scratch.digest().unwrap());
        assert_eq!(
            adapted.digest().unwrap(),
            fit(Some(&parent), &target).unwrap().digest().unwrap()
        );
        assert_eq!(
            load(&adapted).unwrap().propose(&observation()),
            Intent::Reobserve
        );
        assert_eq!(
            load(&scratch).unwrap().propose(&observation()),
            Intent::Reobserve
        );
        assert_eq!(parent.digest().unwrap(), digest);
        assert_eq!(
            load(&parent).unwrap().propose(&observation()),
            Intent::AlternateCheck
        );
    }

    #[test]
    fn unknown_and_intervened_episodes_do_not_teach() {
        let mut unknown = demonstration("unknown-1", Intent::Reobserve);
        unknown.decisions.clear();
        unknown.terminal = Outcome::Unknown;
        let mut intervened = demonstration("manual-1", Intent::AlternateCheck);
        intervened.interventions = 1;
        assert!(fit(None, &corpus(vec![unknown.clone(), intervened.clone()])).is_err());
        let eligible = demonstration("eligible-1", Intent::AlternateCheck);
        let candidate = fit(None, &corpus(vec![unknown, intervened, eligible])).unwrap();
        // A single demonstration does not overcome the minimum support rule.
        assert_eq!(
            load(&candidate).unwrap().propose(&observation()),
            FixedPolicy.propose(&observation())
        );
    }

    #[test]
    fn verified_mismatch_teaches_resolution_not_original_task_success() {
        let mismatch = |id| {
            let mut episode = demonstration(id, Intent::AlternateCheck);
            episode.decisions[0].next.state = EffectState::Contradicted;
            episode.decisions[0].finding = Outcome::Mismatch;
            episode.terminal = Outcome::Mismatch;
            episode
        };
        let corpus = corpus(vec![mismatch("mismatch-1"), mismatch("mismatch-2")]);
        let candidate = fit(None, &corpus).unwrap();
        assert_eq!(
            load(&candidate).unwrap().propose(&observation()),
            Intent::AlternateCheck
        );
        assert!(corpus
            .episodes
            .iter()
            .all(|episode| episode.terminal != Outcome::Confirmed));
    }

    #[test]
    fn capped_source_prior_preserves_unseen_cells_without_unbounded_growth() {
        let source = corpus(
            (0..40)
                .map(|i| demonstration(&format!("source-{i}"), Intent::AlternateCheck))
                .collect(),
        );
        let parent = fit(None, &source).unwrap();
        let mut target_episode = target_demonstration("target-1", Intent::Reobserve);
        target_episode.decisions[0].observation.pending_ms = 3_000;
        target_episode.decisions[0].next.pending_ms = 3_010;
        let target = corpus(vec![target_episode]);
        let child = fit(Some(&parent), &target).unwrap();
        let loaded = load(&child).unwrap();
        assert_eq!(
            loaded.counts[&context(&observation())],
            [0, 0, PRIOR_LIMIT, 0]
        );
        assert!(fit(Some(&child), &target).is_err());
        let mut fresh = target.episodes[0].clone();
        fresh.episode_id = "target-2".into();
        let successor = fit(Some(&child), &corpus(vec![fresh])).unwrap();
        assert_eq!(
            load(&successor).unwrap().counts[&context(&observation())],
            [0, 0, PRIOR_LIMIT, 0]
        );
        assert_eq!(prior([40, 40, 40, 40]), [2, 2, 2, 2]);
        assert_eq!(prior([99, 1, 0, 0]).iter().sum::<u16>(), PRIOR_LIMIT);
    }

    #[test]
    fn reused_episode_id_rejected_even_if_corpus_or_metadata_changes() {
        let original = demonstration("source-1", Intent::AlternateCheck);
        let parent = fit(None, &corpus(vec![original.clone()])).unwrap();
        let mut altered = original;
        altered.family = "source.train.other-family".into();
        let replacement = corpus(vec![
            altered,
            target_demonstration("target-1", Intent::Reobserve),
        ]);
        assert!(fit(Some(&parent), &replacement).is_err());
    }

    #[test]
    fn rejects_holdout_and_incompatible_training_binding_before_fitting() {
        let source = demonstration("source-1", Intent::Reobserve);
        let mut holdout = demonstration("holdout-1", Intent::Reobserve);
        holdout.family = "source.holdout.synthetic-family".into();
        holdout.decisions.clear();
        holdout.terminal = Outcome::Unknown;
        assert!(fit(None, &corpus(vec![source.clone(), holdout])).is_err());
        let mut other = target_demonstration("target-1", Intent::Reobserve);
        other.binding.verifier_version = 2;
        assert!(fit(None, &corpus(vec![source.clone(), other])).is_err());
        let mut mismatched = target_demonstration("target-2", Intent::Reobserve);
        mismatched.binding.adapter = "memory_mailbox".into();
        assert!(fit(None, &corpus(vec![source.clone(), mismatched])).is_err());
        let mut wrong_family = target_demonstration("target-3", Intent::Reobserve);
        wrong_family.family = "source.train.synthetic-family".into();
        assert!(fit(None, &corpus(vec![source.clone(), wrong_family])).is_err());
        let mut game = demonstration("game-1", Intent::Reobserve);
        game.binding.environment = "game-x".into();
        assert!(fit(None, &corpus(vec![source.clone(), game])).is_err());
        assert!(fit(
            None,
            &corpus(vec![
                source,
                target_demonstration("target-4", Intent::Reobserve)
            ])
        )
        .is_ok());
    }

    #[test]
    fn capped_lineage_rejects_an_additional_episode_instead_of_forgetting_history() {
        let samples = |name| {
            corpus(
                (0..256)
                    .map(|i| demonstration(&format!("{name}-{i}"), Intent::Reobserve))
                    .collect(),
            )
        };
        let parent = fit(None, &samples("src")).unwrap();
        let child = fit(Some(&parent), &samples("new")).unwrap();
        assert_eq!(
            load(&child).unwrap().eligible_ids.len(),
            MAX_LINEAGE_EPISODES
        );
        assert!(fit(
            Some(&child),
            &corpus(vec![demonstration("extra-1", Intent::Reobserve)])
        )
        .is_err());
    }

    #[test]
    fn malformed_incompatible_and_invalid_votes_are_rejected() {
        let source = corpus(vec![demonstration("source-1", Intent::AlternateCheck)]);
        let original = fit(None, &source).unwrap();
        let mut corrupt = original.clone();
        corrupt.artifact[0] ^= 1;
        assert!(load(&corrupt).is_err());
        let bad_backend = CapsuleV1::new(
            "unknown.table",
            1,
            None,
            source.digest().unwrap(),
            original.artifact.clone(),
        )
        .unwrap();
        assert!(load(&bad_backend).is_err());
        let bad_version = CapsuleV1::new(
            BACKEND,
            2,
            None,
            source.digest().unwrap(),
            original.artifact.clone(),
        )
        .unwrap();
        assert!(load(&bad_version).is_err());
        let mut artifact: TableArtifact = serde_json::from_slice(&original.artifact).unwrap();
        artifact.rows[0].counts[0] = 2; // only one eligible episode
        let invalid = CapsuleV1::new(
            BACKEND,
            1,
            None,
            source.digest().unwrap(),
            serde_json::to_vec(&artifact).unwrap(),
        )
        .unwrap();
        assert!(load(&invalid).is_err());
        artifact.rows[0].counts = [0, 0, 1, 0];
        artifact.rows[0].context -= 1; // alternate is unavailable here
        let invalid = CapsuleV1::new(
            BACKEND,
            1,
            None,
            source.digest().unwrap(),
            serde_json::to_vec(&artifact).unwrap(),
        )
        .unwrap();
        assert!(load(&invalid).is_err());
    }

    #[test]
    fn observations_are_round_tripped_and_proposals_stay_permitted() {
        let source = corpus(vec![
            demonstration("source-1", Intent::AlternateCheck),
            demonstration("source-2", Intent::AlternateCheck),
        ]);
        let trained = load(&fit(None, &source).unwrap()).unwrap();
        for key in 0..CONTEXTS {
            let observation = representative(key);
            assert_eq!(context(&observation), key);
            if observation.validate().is_err() || !observation.permits(Intent::Stop) {
                assert_eq!(trained.propose(&observation), Intent::Stop);
                assert_eq!(FixedPolicy.propose(&observation), Intent::Stop);
            } else {
                assert!(observation.permits(trained.propose(&observation)));
                assert!(observation.permits(FixedPolicy.propose(&observation)));
            }
        }
        let mut unsupported = observation();
        unsupported.alternate_available = false;
        assert_eq!(
            trained.propose(&unsupported),
            FixedPolicy.propose(&unsupported)
        );
    }
}
