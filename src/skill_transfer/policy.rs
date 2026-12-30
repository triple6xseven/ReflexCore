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
pub(super) mod admission;
pub(super) mod contextual;
pub(super) mod history_gate;
pub(super) mod preference;
pub(super) mod probe;
pub(super) mod second_step;

use super::{
    capsule::CapsuleV1,
    contract::{
        canonical_digest, sha256, valid_hash, EffectState, EpisodeV1, Freshness, Intent,
        Observation, Outcome, PolicyInput, TransferResult, MAX_PENDING_MS,
    },
    corpus::{CorpusV1, SealedCorpus},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const BACKEND: &str = "recovery.table";
const BASE_BACKEND_VERSION: u32 = 1;
// Same inference table/contract; v2 identifies the corrected adaptation recipe.
const ADAPTED_BACKEND_VERSION: u32 = 2;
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
    fn propose_history(&self, input: PolicyInput<'_>) -> Intent {
        self.propose(input.observation())
    }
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
    preferences: Vec<preference::Row>,
    contextual: Vec<contextual::Row>,
    history_gate: Option<history_gate::Gates>,
    second_step: Option<second_step::Rules>,
    probe: Option<probe::Rules>,
}

impl TablePolicy {
    fn base_propose(&self, observation: &Observation) -> Intent {
        if observation.validate().is_err() || observation.remaining_reads == 0 {
            return Intent::Stop;
        }
        let Some(counts) = self.counts.get(&context(observation)) else {
            return FixedPolicy.propose(observation);
        };
        let mut permitted = *counts;
        for (index, intent) in INTENTS.into_iter().enumerate() {
            if !observation.permits(intent) {
                permitted[index] = 0;
            }
        }
        learned_intent(permitted).unwrap_or_else(|| FixedPolicy.propose(observation))
    }
    // Pure contextual decision from an already observed prefix summary.
    // Used by the first-stage guard as well as ordinary one-shot inference.
    fn contextual_choice(
        &self,
        observation: &Observation,
        baseline: Intent,
        deviated: bool,
        primary: u8,
    ) -> Intent {
        if deviated {
            return baseline;
        }
        let class = contextual::class(observation);
        self.contextual
            .iter()
            .enumerate()
            .find(|(i, r)| {
                r.class == class
                    && r.remaining_reads
                        .is_none_or(|reads| reads == observation.remaining_reads)
                    && r.baseline == baseline
                    && observation.permits(r.alternative)
                    && !self
                        .history_gate
                        .as_ref()
                        .is_some_and(|g| g.veto_with_key(*i, primary))
            })
            .map_or(baseline, |(_, r)| r.alternative)
    }
    fn one_shot(&self, input: PolicyInput<'_>) -> Intent {
        let observation = input.observation();
        let baseline = self.propose(observation);
        if !self.contextual.is_empty() {
            let class = contextual::class(observation);
            // No possible row means no history scan or repeated gate lookup.
            if !self.contextual.iter().any(|r| {
                r.class == class
                    && r.remaining_reads
                        .is_none_or(|reads| reads == observation.remaining_reads)
                    && r.baseline == baseline
                    && observation.permits(r.alternative)
            }) {
                return baseline;
            }
            let deviated = input
                .prefix()
                .iter()
                .any(|d| d.intent != self.base_propose(&d.observation));
            if deviated {
                return baseline;
            }
            return self.contextual_choice(
                observation,
                baseline,
                false,
                history_gate::primary_key(input),
            );
        }
        self.probe
            .as_ref()
            .map_or(baseline, |rules| rules.choose(input, baseline))
    }
}

impl Policy for TablePolicy {
    fn propose(&self, observation: &Observation) -> Intent {
        let baseline = self.base_propose(observation);
        self.preferences
            .iter()
            .find(|row| {
                row.observation == *observation
                    && row.baseline == baseline
                    && observation.permits(row.alternative)
            })
            .map_or(baseline, |row| row.alternative)
    }
    fn propose_history(&self, input: PolicyInput<'_>) -> Intent {
        let baseline = self.one_shot(input);
        self.second_step
            .as_ref()
            .map_or(baseline, |rules| rules.choose(self, input, baseline))
    }
    fn revision(&self) -> String {
        self.revision.clone()
    }
}

// A unique winner with sufficient support is distinct from fixed fallback.
// The same helper drives inference and the compression invariant.
pub(super) fn learned_intent(counts: [u16; 4]) -> Option<Intent> {
    let best = *counts.iter().max()?;
    if best < MIN_SUPPORT || counts.iter().filter(|&&c| c == best).count() != 1 {
        return None;
    }
    counts.iter().position(|&c| c == best).map(|i| INTENTS[i])
}

fn prior_signature(
    counts: [u16; 4],
    preserve_without_wait: bool,
) -> (Option<Intent>, Option<Intent>) {
    let mut without_wait = counts;
    without_wait[intent_index(Intent::Wait)] = 0;
    (
        learned_intent(counts),
        if preserve_without_wait {
            learned_intent(without_wait)
        } else {
            None
        },
    )
}

/// At most eight parent votes per context. Use the original deterministic
/// largest-remainder approximation when its selection class is unchanged.
/// Otherwise minimize exact quota error under the original decision class
/// and support, including the no-Wait mask at the terminal time boundary.
/// New evidence may still change the preferred intent; rounding alone may not.
pub(super) fn prior(counts: [u16; 4], preserve_without_wait: bool) -> TransferResult<[u16; 4]> {
    let total: u32 = counts.iter().map(|&count| u32::from(count)).sum();
    if total <= u32::from(PRIOR_LIMIT) {
        return Ok(counts);
    }
    let scaled = counts.map(|count| u32::from(count) * u32::from(PRIOR_LIMIT));
    let mut result = scaled.map(|count| (count / total) as u16);
    let mut order = [0usize, 1, 2, 3];
    order.sort_by_key(|&index| (std::cmp::Reverse(scaled[index] % total), index));
    let remainder = PRIOR_LIMIT - result.iter().sum::<u16>();
    for &index in order.iter().take(usize::from(remainder)) {
        result[index] += 1;
    }
    let signature = prior_signature(counts, preserve_without_wait);
    if prior_signature(result, preserve_without_wait) == signature {
        return Ok(result);
    }
    // Only 165 full-budget compositions of four columns. We prefer the
    // maximum feasible bounded budget, then minimal exact L1 error, then
    // lexicographic order. No count can exceed its original support.
    for budget in (1..=PRIOR_LIMIT).rev() {
        let mut best = None;
        for a in 0..=budget {
            for b in 0..=budget - a {
                for c in 0..=budget - a - b {
                    let candidate = [a, b, c, budget - a - b - c];
                    if candidate.iter().zip(counts).any(|(&q, old)| q > old)
                        || prior_signature(candidate, preserve_without_wait) != signature
                    {
                        continue;
                    }
                    let error: u32 = candidate
                        .iter()
                        .zip(counts)
                        .map(|(&q, old)| {
                            (u32::from(q) * total).abs_diff(u32::from(old) * u32::from(budget))
                        })
                        .sum();
                    let key = (error, candidate);
                    if best.is_none_or(|current| key < current) {
                        best = Some(key);
                    }
                }
            }
        }
        if let Some((_, candidate)) = best {
            return Ok(candidate);
        }
    }
    Err("could not preserve bounded parent decision class".into())
}
/// This recovery backend only fits the two owned fixtures. Matching these descriptive identities
/// is a compatibility check, not proof that external JSON is authentic or
/// authorized. Holdout families never enter the learner, even if unresolved.
// Compatibility filter for the inactive synthetic fixture CLI. These caller-
// supplied labels are not attestation of origin; never use this predicate
// to admit an imported causal receipt or live adapter evidence.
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

fn training_pairs(episode: &EpisodeV1) -> BTreeSet<(u16, usize)> {
    if !matches!(episode.terminal, Outcome::Confirmed | Outcome::Mismatch)
        || episode.interventions != 0
    {
        return BTreeSet::new();
    }
    episode
        .decisions
        .iter()
        .map(|decision| {
            (
                context(&decision.observation),
                intent_index(decision.intent),
            )
        })
        .collect()
}

// The common piecewise-constant partition of this recovery table, the fixed
// fallback, and legal intent masks. Extra boundaries at 2000 and MAX_PENDING_MS
// split two time bins. Other exact time and budget values do not affect either
// implementation. Do not use this as a census of an arbitrary Policy backend.
fn behavior_observations() -> Vec<Observation> {
    let mut observations = Vec::new();
    for key in 0..CONTEXTS {
        let base = representative(key);
        observations.push(base.clone());
        for pending_ms in [2_000, MAX_PENDING_MS] {
            let mut probe = base.clone();
            probe.pending_ms = pending_ms;
            if context(&probe) == key && pending_ms != base.pending_ms {
                observations.push(probe);
            }
        }
    }
    observations
}

#[derive(Debug, Serialize)]
pub(super) struct BehaviorComparison {
    pub(super) partition_classes: usize,
    pub(super) nonterminal_classes: usize,
    // Base table rows receiving an eligible vote; other subclasses of a row
    // may change without their exact observation being present in training.
    pub(super) touched_contexts: usize,
    pub(super) changed_classes: usize,
    pub(super) changed_touched_classes: usize,
    pub(super) changed_untouched_classes: usize,
    pub(super) parent_behavior_sha256: String,
    pub(super) candidate_behavior_sha256: String,
}

/// Exact decision-class comparison for these two finite table policies, not
/// observed performance, statistical evidence or a live admission decision.
/// A behavioral fingerprint excludes lineage and capsule metadata.
pub(super) fn compare_behavior(
    parent: &TablePolicy,
    candidate: &TablePolicy,
    corpus: &CorpusV1,
) -> TransferResult<BehaviorComparison> {
    if !parent.preferences.is_empty()
        || !candidate.preferences.is_empty()
        || parent.probe.is_some()
        || candidate.probe.is_some()
        || !parent.contextual.is_empty()
        || !candidate.contextual.is_empty()
        || parent.history_gate.is_some()
        || candidate.history_gate.is_some()
        || parent.second_step.is_some()
        || candidate.second_step.is_some()
    {
        return Err("table partition is not an exact census of a preference overlay".into());
    }
    let touched: BTreeSet<_> = corpus
        .episodes
        .iter()
        .flat_map(training_pairs)
        .map(|(key, _)| key)
        .collect();
    let mut old = Vec::new();
    let mut new = Vec::new();
    let mut nonterminal = 0;
    let mut changed_touched = 0;
    let mut changed_untouched = 0;
    for obs in behavior_observations() {
        let left = parent.propose(&obs);
        let right = candidate.propose(&obs);
        if obs.permits(Intent::Stop) {
            nonterminal += 1;
            if !obs.permits(left) || !obs.permits(right) {
                return Err("unpermitted recovery proposal in decision partition".into());
            }
        } else if left != Intent::Stop || right != Intent::Stop {
            return Err("terminal recovery observation proposed an action".into());
        }
        if left != right {
            if touched.contains(&context(&obs)) {
                changed_touched += 1;
            } else {
                changed_untouched += 1;
            }
        }
        old.push((obs.clone(), left));
        new.push((obs, right));
    }
    Ok(BehaviorComparison {
        partition_classes: old.len(),
        nonterminal_classes: nonterminal,
        touched_contexts: touched.len(),
        changed_classes: changed_touched + changed_untouched,
        changed_touched_classes: changed_touched,
        changed_untouched_classes: changed_untouched,
        parent_behavior_sha256: canonical_digest("reflexcore.transfer.recovery-behavior.v1", &old)?,
        candidate_behavior_sha256: canonical_digest(
            "reflexcore.transfer.recovery-behavior.v1",
            &new,
        )?,
    })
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
    let checked = FitInput::new(corpus)?;
    if !checked.corpus.episodes.iter().all(is_training_fixture) {
        return Err("recovery.table requires compatible owned training fixtures".into());
    }
    fit_checked(parent, checked)
}

// Qualified batches and their immutable prior can only be constructed by
// the isolated two-adapter experiment. The public JSON fitter retains its
// original fixture allowlist. Production has no desktop fitting entry point.
#[cfg(test)]
pub(super) fn fit_desktop(
    parent: Option<&super::desktop::fit::QualifiedPrior>,
    batch: &super::desktop::fit::QualifiedTraining,
) -> TransferResult<CapsuleV1> {
    fit_checked(parent.map(|p| p.capsule()), FitInput::new(batch.corpus())?)
}

// Only the sealed owned admission child may call this without the legacy
// raw import allowlist; it already checked actual fixture issuer and split.
// Own the exact freshly fitted capsule together with its validated table.
// Unlike serialized capsules, this pair can only originate in the fitter;
// requalification still executes every stage before reconstructing it.
struct FittedTable {
    capsule: CapsuleV1,
    policy: TablePolicy,
}
fn fit_core(parent: Option<&FittedTable>, corpus: &SealedCorpus) -> TransferResult<FittedTable> {
    let (capsule, validated) = fit_with_parent(
        parent.map(|p| &p.policy),
        FitInput {
            corpus: corpus.corpus(),
            digest: corpus.digest().to_owned(),
        },
    )?;
    let policy = match validated {
        Some(policy) => policy,
        None => load(&capsule)?,
    };
    Ok(FittedTable { capsule, policy })
}

// A digest belongs to the exact immutable input, not a separately supplied
// string or a cache keyed by mutable corpus metadata.
struct FitInput<'a> {
    corpus: &'a CorpusV1,
    digest: String,
}
impl<'a> FitInput<'a> {
    fn new(corpus: &'a CorpusV1) -> TransferResult<Self> {
        Ok(Self {
            corpus,
            digest: corpus.digest()?,
        })
    }
}
fn fit_checked(parent: Option<&CapsuleV1>, checked: FitInput<'_>) -> TransferResult<CapsuleV1> {
    let parent_policy = parent
        .map(|p| {
            if p.backend != BACKEND {
                return Err("imitation fit cannot discard a preference overlay".into());
            }
            load(p)
        })
        .transpose()?;
    fit_with_parent(parent_policy.as_ref(), checked).map(|(capsule, _)| capsule)
}

fn fit_with_parent(
    parent_policy: Option<&TablePolicy>,
    checked: FitInput<'_>,
) -> TransferResult<(CapsuleV1, Option<TablePolicy>)> {
    let corpus = checked.corpus;
    let (mut counts, mut eligible_ids) = if let Some(parent) = parent_policy {
        let counts = parent
            .counts
            .iter()
            .map(|(&key, &count)| {
                let mut at_limit = representative(key);
                at_limit.pending_ms = MAX_PENDING_MS;
                let shared_wait_boundary = context(&at_limit) == key;
                prior(count, shared_wait_boundary).map(|q| (key, q))
            })
            .collect::<TransferResult<BTreeMap<_, _>>>()?;
        (counts, parent.eligible_ids.clone())
    } else {
        (BTreeMap::new(), BTreeSet::new())
    };
    let mut demonstrations = 0u16;
    for episode in &corpus.episodes {
        let selected = training_pairs(episode);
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
    let parent_sha256 = parent_policy.map(|p| p.revision.clone());
    let candidate = CapsuleV1::new(
        BACKEND,
        if parent_policy.is_some() {
            ADAPTED_BACKEND_VERSION
        } else {
            BASE_BACKEND_VERSION
        },
        parent_sha256,
        checked.digest,
        bytes,
    )?;
    // Enforce the structural retention claim on every new adaptation, not
    // just in one benchmark. New verified evidence can change touched rows.
    let validated = if let Some(parent) = parent_policy {
        let policy = load(&candidate)?;
        let comparison = compare_behavior(parent, &policy, corpus)?;
        if comparison.changed_untouched_classes != 0 {
            return Err("adaptation changed an observation class without new evidence".into());
        }
        Some(policy)
    } else {
        None
    };
    Ok((candidate, validated))
}

/// Reject invalid envelopes, wrong backend versions and noncanonical or
/// structurally invalid table artifacts. This loads data only; it grants no
/// authority and does not turn an inactive candidate into a live policy.
pub fn load(capsule: &CapsuleV1) -> TransferResult<TablePolicy> {
    if capsule.backend == second_step::BACKEND {
        return second_step::load(capsule);
    }
    if matches!(
        capsule.backend.as_str(),
        history_gate::BACKEND | history_gate::PERMISSION_BACKEND
    ) {
        return history_gate::load(capsule);
    }
    if capsule.backend == contextual::BACKEND {
        return contextual::load(capsule);
    }
    if capsule.backend == probe::BACKEND {
        return probe::load(capsule);
    }
    if capsule.backend == preference::BACKEND {
        return preference::load(capsule);
    }
    let revision = capsule.digest()?;
    if capsule.backend != BACKEND
        || !matches!(
            capsule.backend_version,
            BASE_BACKEND_VERSION | ADAPTED_BACKEND_VERSION
        )
        || (capsule.backend_version == ADAPTED_BACKEND_VERSION && capsule.parent_sha256.is_none())
    {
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
    let lineage = artifact.eligible_ids.len();
    let mut read_support = 0usize;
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
        // Each eligible episode can contribute at most one vote to a
        // context/intent pair; excess above this fit's new demonstrations
        // must come from the single bounded parent prior.
        let prior_excess: u32 = row
            .counts
            .iter()
            .map(|&count| u32::from(count.saturating_sub(artifact.demonstrations)))
            .sum();
        read_support += usize::from(row.counts[intent_index(Intent::Reobserve)])
            + usize::from(row.counts[intent_index(Intent::AlternateCheck)]);
        if prior_excess > u32::from(PRIOR_LIMIT)
            || observation.remaining_reads == 0
            || observation.validate().is_err()
            || INTENTS.into_iter().zip(row.counts).any(|(intent, count)| {
                count > cap
                    || usize::from(count) > lineage
                    || (count != 0 && !observation.permits(intent))
            })
        {
            return Err("invalid recovery table row votes".into());
        }
        counts.insert(row.context, row.counts);
    }
    // Every newly eligible demonstration necessarily ends in an
    // independent read; passive waits cannot supply a verified finding.
    if read_support < usize::from(artifact.demonstrations) {
        return Err("recovery table lacks independent reads for claimed demonstrations".into());
    }
    Ok(TablePolicy {
        counts,
        eligible_ids: artifact.eligible_ids.into_iter().collect(),
        revision,
        preferences: Vec::new(),
        contextual: Vec::new(),
        history_gate: None,
        second_step: None,
        probe: None,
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
        assert_eq!(prior([40, 40, 40, 40], false).unwrap(), [2, 2, 2, 2]);
        assert_eq!(
            prior([99, 1, 0, 0], false).unwrap().iter().sum::<u16>(),
            PRIOR_LIMIT
        );
    }

    #[test]
    fn unrelated_adaptation_does_not_change_parent_choice() {
        let target = || {
            let mut other = target_demonstration("new-context", Intent::Reobserve);
            other.decisions[0].observation.pending_ms = 2500;
            other.decisions[0].next.pending_ms = 2510;
            corpus(vec![other])
        };
        let source = corpus(
            (0..9)
                .map(|i| {
                    demonstration(
                        &format!("old-{i}"),
                        if i < 5 {
                            Intent::Reobserve
                        } else {
                            Intent::AlternateCheck
                        },
                    )
                })
                .collect(),
        );
        let parent = fit(None, &source).unwrap();
        let child = fit(Some(&parent), &target()).unwrap();
        assert_eq!(
            load(&parent).unwrap().propose(&observation()),
            Intent::Reobserve
        );
        assert_eq!(
            load(&child).unwrap().propose(&observation()),
            Intent::Reobserve
        );

        // A legal waiting demonstration must end with an independent read.
        let mut wait = demonstration("wait", Intent::Reobserve);
        let before = observation();
        let mut after = before.clone();
        after.pending_ms += 10;
        after.freshness = Freshness::Stale;
        wait.decisions[0].sequence = 2;
        wait.decisions[0].observation = after.clone();
        wait.decisions[0].next.pending_ms += 10;
        wait.decisions.insert(
            0,
            Decision {
                sequence: 1,
                observation: before,
                intent: Intent::Wait,
                next: after,
                finding: Outcome::Unknown,
            },
        );
        let mut examples: Vec<_> = (0..8)
            .map(|i| {
                demonstration(
                    &format!("tie-{i}"),
                    if i < 4 {
                        Intent::Reobserve
                    } else {
                        Intent::AlternateCheck
                    },
                )
            })
            .collect();
        examples.push(wait);
        let parent = fit(None, &corpus(examples)).unwrap();
        let child = fit(Some(&parent), &target()).unwrap();
        assert_eq!(load(&parent).unwrap().propose(&observation()), Intent::Wait);
        assert_eq!(load(&child).unwrap().propose(&observation()), Intent::Wait);
    }

    #[test]
    fn unrelated_adaptation_preserves_the_terminal_wait_mask() {
        let mut examples = Vec::new();
        for i in 0..16 {
            let intent = if i < 12 {
                Intent::Reobserve
            } else {
                Intent::AlternateCheck
            };
            let mut episode = demonstration(&format!("late-{i}"), intent);
            episode.decisions[0].observation.pending_ms = 8_000;
            episode.decisions[0].next.pending_ms = 8_010;
            if i < 7 {
                let before = episode.decisions[0].observation.clone();
                let mut after = before.clone();
                after.pending_ms += 10;
                after.freshness = Freshness::Stale;
                episode.decisions[0].sequence = 2;
                episode.decisions[0].observation = after.clone();
                episode.decisions[0].next.pending_ms += 10;
                episode.decisions.insert(
                    0,
                    Decision {
                        sequence: 1,
                        observation: before,
                        intent: Intent::Wait,
                        next: after,
                        finding: Outcome::Unknown,
                    },
                );
            }
            examples.push(episode);
        }
        let parent = fit(None, &corpus(examples)).unwrap();
        let other = corpus(vec![target_demonstration(
            "different-late",
            Intent::Reobserve,
        )]);
        let child = fit(Some(&parent), &other).unwrap();
        let parent = load(&parent).unwrap();
        let child = load(&child).unwrap();
        let mut near_limit = observation();
        near_limit.pending_ms = MAX_PENDING_MS - 1;
        assert_eq!(parent.propose(&near_limit), Intent::Wait);
        assert_eq!(child.propose(&near_limit), Intent::Wait);
        near_limit.pending_ms = MAX_PENDING_MS;
        assert_eq!(parent.propose(&near_limit), Intent::Reobserve);
        assert_eq!(child.propose(&near_limit), Intent::Reobserve);
    }

    #[test]
    fn bounded_prior_preserves_both_selection_masks_without_inventing_support() {
        // Original full winner can survive while the no-Wait runner-up is lost.
        for counts in [
            [3, 3, 3, 0],
            [7, 5, 4, 0],
            [5, 4, 3, 0],
            [0, 5, 4, 0],
            [1, 4, 4, 0],
        ] {
            let compressed = prior(counts, true).unwrap();
            assert_eq!(
                prior_signature(counts, true),
                prior_signature(compressed, true)
            );
        }
        // At most eight votes; for larger counts, relevant capacities saturate
        // at eight and three higher ranks fit in 8..10. Check all such triples.
        for a in 0..=10 {
            for b in 0..=10 {
                for c in 0..=10 {
                    let counts = [a, b, c, 0];
                    let q = prior(counts, true).unwrap();
                    assert_eq!(prior_signature(counts, true), prior_signature(q, true));
                    assert!(q.iter().zip(counts).all(|(&x, y)| x <= y));
                    assert_eq!(
                        q.iter().sum::<u16>(),
                        counts.iter().sum::<u16>().min(PRIOR_LIMIT)
                    );
                    assert_eq!(prior(q, true).unwrap(), q);
                }
            }
        }
    }

    #[test]
    fn canonical_capsule_cannot_claim_more_votes_than_its_lineage() {
        let one = corpus(vec![demonstration("one", Intent::Reobserve)]);
        let two = corpus(vec![target_demonstration("two", Intent::Reobserve)]);
        let parent = fit(None, &one).unwrap();
        let child = fit(Some(&parent), &two).unwrap();
        let mut artifact: TableArtifact = serde_json::from_slice(&child.artifact).unwrap();
        artifact.rows[0].counts[1] = 3;
        let impossible = CapsuleV1::new(
            BACKEND,
            child.backend_version,
            child.parent_sha256.clone(),
            child.corpus_sha256.clone(),
            serde_json::to_vec(&artifact).unwrap(),
        )
        .unwrap();
        assert!(load(&impossible).is_err());
    }

    #[test]
    fn canonical_capsules_reject_insufficient_or_excessive_support() {
        let two = corpus(vec![
            demonstration("one", Intent::Reobserve),
            demonstration("two", Intent::Reobserve),
        ]);
        let root = fit(None, &two).unwrap();
        let mut artifact: TableArtifact = serde_json::from_slice(&root.artifact).unwrap();
        artifact.rows[0].counts[1] = 1;
        let insufficient = CapsuleV1::new(
            BACKEND,
            BASE_BACKEND_VERSION,
            None,
            root.corpus_sha256.clone(),
            serde_json::to_vec(&artifact).unwrap(),
        )
        .unwrap();
        assert!(load(&insufficient).is_err());
        let orphan = CapsuleV1::new(
            BACKEND,
            ADAPTED_BACKEND_VERSION,
            None,
            root.corpus_sha256.clone(),
            root.artifact.clone(),
        )
        .unwrap();
        assert!(load(&orphan).is_err());
        let parent = fit(
            None,
            &corpus(
                (0..12)
                    .map(|i| demonstration(&format!("old-{i}"), Intent::AlternateCheck))
                    .collect(),
            ),
        )
        .unwrap();
        let child = fit(
            Some(&parent),
            &corpus(vec![target_demonstration("new", Intent::Reobserve)]),
        )
        .unwrap();
        let mut artifact: TableArtifact = serde_json::from_slice(&child.artifact).unwrap();
        artifact.rows[0].counts = [5, 5, 5, 0];
        let excess = CapsuleV1::new(
            BACKEND,
            child.backend_version,
            child.parent_sha256.clone(),
            child.corpus_sha256.clone(),
            serde_json::to_vec(&artifact).unwrap(),
        )
        .unwrap();
        assert!(load(&excess).is_err());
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
            3,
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
    fn behavioral_identity_is_not_capsule_identity() {
        let source = corpus(vec![
            demonstration("one", Intent::Reobserve),
            demonstration("two", Intent::Reobserve),
        ]);
        let parent = fit(None, &source).unwrap();
        let same = corpus(vec![target_demonstration("same-intent", Intent::Reobserve)]);
        let child = fit(Some(&parent), &same).unwrap();
        assert_ne!(parent.digest().unwrap(), child.digest().unwrap());
        assert_ne!(parent.artifact_sha256, child.artifact_sha256);
        let measured =
            compare_behavior(&load(&parent).unwrap(), &load(&child).unwrap(), &same).unwrap();
        assert_eq!(measured.partition_classes, 672);
        assert_eq!(measured.nonterminal_classes, 560);
        assert_eq!(measured.changed_classes, 0);
        assert_eq!(
            measured.parent_behavior_sha256,
            measured.candidate_behavior_sha256
        );
        let different = corpus(
            (0..4)
                .map(|i| target_demonstration(&format!("different-{i}"), Intent::AlternateCheck))
                .collect(),
        );
        let child = fit(Some(&parent), &different).unwrap();
        let measured =
            compare_behavior(&load(&parent).unwrap(), &load(&child).unwrap(), &different).unwrap();
        assert!(measured.changed_touched_classes > 0);
        assert_eq!(measured.changed_untouched_classes, 0);
        assert_ne!(
            measured.parent_behavior_sha256,
            measured.candidate_behavior_sha256
        );
        // Ignored evidence cannot make an otherwise changed row "touched".
        // Compare the legitimate changed child against unrelated claims.
        let mut ignored = target_demonstration("intervened", Intent::AlternateCheck);
        ignored.interventions = 1;
        let wrong_evidence = corpus(vec![ignored]);
        let measured = compare_behavior(
            &load(&parent).unwrap(),
            &load(&child).unwrap(),
            &wrong_evidence,
        )
        .unwrap();
        assert_eq!(measured.touched_contexts, 0);
        assert!(measured.changed_untouched_classes > 0);
        assert_eq!(measured.changed_touched_classes, 0);
    }

    #[test]
    fn exhausted_read_budget_cannot_have_a_learned_wait_row() {
        let source = corpus(vec![
            demonstration("one", Intent::AlternateCheck),
            demonstration("two", Intent::AlternateCheck),
        ]);
        let root = fit(None, &source).unwrap();
        let mut artifact: TableArtifact = serde_json::from_slice(&root.artifact).unwrap();
        let mut exhausted = observation();
        exhausted.remaining_reads = 0;
        artifact.rows[0].context = context(&exhausted);
        artifact.rows[0].counts = [2, 0, 0, 0];
        let impossible = CapsuleV1::new(
            BACKEND,
            BASE_BACKEND_VERSION,
            None,
            root.corpus_sha256.clone(),
            serde_json::to_vec(&artifact).unwrap(),
        )
        .unwrap();
        assert!(exhausted.permits(Intent::Wait)); // lawful to wait, not to learn a verified decision
        assert_eq!(FixedPolicy.propose(&exhausted), Intent::Stop);
        assert!(load(&impossible).is_err());
        // The same unsupported passive-only row is impossible even with
        // four remaining reads: no eligible episode has a Wait-only final.
        artifact.rows[0].context = context(&observation());
        let passive_only = CapsuleV1::new(
            BACKEND,
            BASE_BACKEND_VERSION,
            None,
            root.corpus_sha256.clone(),
            serde_json::to_vec(&artifact).unwrap(),
        )
        .unwrap();
        assert!(load(&passive_only).is_err());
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
