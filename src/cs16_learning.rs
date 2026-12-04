//! Bounded approach experience and scoring for an owned local lobby.
#[path = "cs16_learning/adaptive.rs"]
mod adaptive;
#[path = "cs16_learning/evaluation_v2.rs"]
mod evaluation_v2;
#[path = "cs16_learning/observation.rs"]
mod observation;
#[path = "cs16_learning/qualification.rs"]
mod qualification;
#[path = "cs16_learning/recovery.rs"]
mod recovery;
#[path = "cs16_learning/status_v2.rs"]
mod status_v2;
#[path = "cs16_learning/store.rs"]
mod store;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const STUDY: &str = "cs16-approach-v1";
const HORIZON_MS: u32 = 8_000;
const TRAIN_EPISODES: usize = 24;
const STARTS: usize = 12;
const MAX_ROWS: usize = 50_000;
const FITS: u32 = 4;
const MAX_UPDATES: u32 = 2_000;
const FIT_UPDATES: u32 = 300;
const FEATURES: usize = 5;
const HIDDEN: usize = 8;
const PARAMS: usize = FEATURES * HIDDEN + 2 * HIDDEN + 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Off,
    Observe,
    Learn,
}

impl Mode {
    fn parse(value: &str) -> Result<Self> {
        match value.trim_end_matches(['\r', '\n']) {
            "off" => Ok(Self::Off),
            "observe" => Ok(Self::Observe),
            "learn" => Ok(Self::Learn),
            _ => Err("expected off, observe or learn".into()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Observe => "observe",
            Self::Learn => "learn",
        }
    }
}

fn digest(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hash(bytes: &impl Serialize) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(bytes)?)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Key {
    team: u8,
    goal: u8,
    option: u16,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    option: u16,
    features: [u16; FEATURES],
}

impl Candidate {
    fn inputs(self) -> [f32; FEATURES] {
        self.features.map(|v| f32::from(v) / 10_000.0)
    }

    fn valid(self) -> bool {
        self.option > 0 && self.features.iter().all(|n| *n <= 10_000)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    session: String,
    round: u32,
    life: u32,
    userid: u32,
    sequence: u32,
}

impl Identity {
    fn valid(&self) -> bool {
        digest(&self.session, 32)
            && self.round > 0
            && self.life > 0
            && (1..=65_535).contains(&self.userid)
            && self.sequence > 0
    }

    fn key(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}",
            self.session, self.round, self.life, self.userid, self.sequence
        )
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Effect {
    elapsed_ms: u32,
    progress_bp: u16,
    stall_ms: u32,
    damage: u16,
    reached: bool,
    engaged: bool,
}

impl Effect {
    fn valid(self) -> bool {
        (1..=HORIZON_MS).contains(&self.elapsed_ms)
            && self.progress_bp <= 10_000
            && self.stall_ms <= self.elapsed_ms
            && self.damage <= 200
            && (!self.reached || self.progress_bp >= 8_000)
    }

    // Utility describes the selected short approach, never the subsequent round.
    fn utility(self) -> f32 {
        (0.50 * f32::from(self.progress_bp) / 10_000.0 + if self.reached { 0.30 } else { 0.0 }
            - 0.45 * self.stall_ms as f32 / HORIZON_MS as f32
            - 0.25 * f32::from(self.damage.min(100)) / 100.0)
            .clamp(-1.0, 1.0)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Episode {
    id: Identity,
    map_sha: String,
    team: u8,
    goal: u8,
    first: Candidate,
    other: Option<Candidate>,
    selected: u16,
    behavior: String,
    effect: Effect,
}

impl Episode {
    fn chosen(&self) -> Option<Candidate> {
        if self.first.option == self.selected {
            Some(self.first)
        } else {
            self.other.filter(|c| c.option == self.selected)
        }
    }

    fn valid(&self) -> bool {
        self.id.valid()
            && digest(&self.map_sha, 64)
            && digest(&self.behavior, 64)
            && matches!(self.team, 1 | 2)
            && (1..=8).contains(&self.goal)
            && self.first.valid()
            && self
                .other
                .is_none_or(|c| c.valid() && c.option != self.first.option)
            && self.chosen().is_some()
            && self.effect.valid()
    }

    fn key(&self) -> Key {
        Key {
            team: self.team,
            goal: self.goal,
            option: self.selected,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Experience {
    key: Key,
    count: u32,
    stalled: f32,
    damage: f32,
    failure: f32,
}

impl Experience {
    fn new(key: Key) -> Self {
        Self {
            key,
            count: 0,
            stalled: 0.0,
            damage: 0.0,
            failure: 0.0,
        }
    }

    fn observe(&mut self, effect: Effect) {
        self.count += 1;
        let alpha = (1.0 / self.count as f32).max(0.06);
        self.stalled += alpha * (effect.stall_ms as f32 / HORIZON_MS as f32 - self.stalled);
        self.damage += alpha * (f32::from(effect.damage.min(100)) / 100.0 - self.damage);
        self.failure += alpha * (if effect.reached { 0.0 } else { 1.0 } - self.failure);
    }

    fn penalty(self) -> u16 {
        let confidence = (self.count as f32 / (self.count as f32 + 4.0)).min(1.0);
        ((0.30 * self.stalled + 0.15 * self.damage + 0.10 * self.failure) * confidence * 10_000.0)
            .clamp(0.0, 4_500.0) as u16
    }
}

fn learn_experience(rows: &[Episode]) -> Vec<Experience> {
    let mut learned = BTreeMap::new();
    for row in rows {
        learned
            .entry(row.key())
            .or_insert_with(|| Experience::new(row.key()))
            .observe(row.effect);
    }
    learned.into_values().collect()
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scorer {
    input: [[f32; FEATURES]; HIDDEN],
    bias: [f32; HIDDEN],
    output: [f32; HIDDEN],
    offset: f32,
}

impl Scorer {
    fn seeded() -> Self {
        let mut state = 0x1265_7aa0_ab01_0041u64;
        let mut weight = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((state >> 40) as f32 / 16_777_216.0 - 0.5) * 0.3
        };
        Self {
            input: std::array::from_fn(|_| std::array::from_fn(|_| weight())),
            bias: [0.0; HIDDEN],
            output: std::array::from_fn(|_| weight()),
            offset: 0.0,
        }
    }

    fn valid(&self) -> bool {
        self.input
            .iter()
            .flatten()
            .chain(&self.bias)
            .chain(&self.output)
            .chain(std::iter::once(&self.offset))
            .all(|w| w.is_finite() && w.abs() <= 4.0)
    }

    fn forward(&self, x: [f32; FEATURES]) -> ([f32; HIDDEN], f32) {
        let hidden = std::array::from_fn(|i| {
            (self.bias[i] + self.input[i].iter().zip(x).map(|(w, a)| w * a).sum::<f32>()).tanh()
        });
        let value = self.offset
            + self
                .output
                .iter()
                .zip(hidden)
                .map(|(w, a)| w * a)
                .sum::<f32>();
        (hidden, value)
    }

    fn step(&mut self, sample: [f32; FEATURES], target: f32) {
        let (hidden, value) = self.forward(sample);
        let derivative = (value - target).clamp(-2.0, 2.0) * 0.03;
        for (i, activation) in hidden.into_iter().enumerate() {
            let gradient = derivative * self.output[i] * (1.0 - activation * activation);
            for (weight, x) in self.input[i].iter_mut().zip(sample) {
                *weight -= gradient * x;
            }
            self.bias[i] -= gradient;
            self.output[i] -= derivative * activation;
        }
        self.offset -= derivative;
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    schema: String,
    map_sha: String,
    data_sha: String,
    baseline_sha: String,
    experience: Vec<Experience>,
    initial_weights_sha: String,
    updates: u32,
    scorer: Scorer,
}

impl Artifact {
    fn valid(&self) -> bool {
        let mut keys = BTreeSet::new();
        self.schema == STUDY
            && digest(&self.map_sha, 64)
            && digest(&self.data_sha, 64)
            && digest(&self.baseline_sha, 64)
            && digest(&self.initial_weights_sha, 64)
            && (1..=FIT_UPDATES).contains(&self.updates)
            && self.scorer.valid()
            && self.experience.len() <= TRAIN_EPISODES
            && self.experience.iter().all(|e| {
                keys.insert(e.key)
                    && matches!(e.key.team, 1 | 2)
                    && (1..=8).contains(&e.key.goal)
                    && e.key.option > 0
                    && (1..=TRAIN_EPISODES as u32).contains(&e.count)
                    && [e.stalled, e.damage, e.failure]
                        .iter()
                        .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
            })
    }
}

fn fit_rows(rows: &[Episode], cancelled: impl Fn() -> bool) -> Result<Artifact> {
    let first = rows
        .first()
        .ok_or("no verified selected approach episodes")?;
    if rows.len() != TRAIN_EPISODES
        || rows
            .iter()
            .any(|r| r.map_sha != first.map_sha || r.behavior != first.behavior || !r.valid())
    {
        return Err("fit requires 24 exact-map eligible episodes".into());
    }
    if rows.iter().map(|r| &r.id).collect::<BTreeSet<_>>().len() != rows.len() {
        return Err("duplicate episode identity".into());
    }
    if rows.iter().map(Episode::key).collect::<BTreeSet<_>>().len() < 2 {
        return Err("fit needs selected outcomes from at least two approach contexts".into());
    }
    let started = Instant::now();
    let mut scorer = Scorer::seeded();
    let initial_weights_sha = hash(&scorer)?;
    let experience = learn_experience(rows);
    for i in 0..FIT_UPDATES as usize {
        if cancelled() || started.elapsed() >= Duration::from_secs(120) {
            return Err("fit cancelled or deadline elapsed".into());
        }
        let row = &rows[i % rows.len()];
        scorer.step(
            row.chosen().ok_or("missing selected action")?.inputs(),
            row.effect.utility(),
        );
    }
    let artifact = Artifact {
        schema: STUDY.into(),
        map_sha: first.map_sha.clone(),
        data_sha: hash(&rows)?,
        baseline_sha: first.behavior.clone(),
        experience,
        initial_weights_sha,
        updates: FIT_UPDATES,
        scorer,
    };
    if !artifact.valid() || hash(&artifact.scorer)? == artifact.initial_weights_sha {
        return Err("fit did not produce bounded changed weights".into());
    }
    Ok(artifact)
}

// The caller filters validity, age, line of movement, and life first.
fn rank<'a>(
    candidates: &'a [Candidate],
    team: u8,
    goal: u8,
    experience: &[Experience],
    scorer: Option<&Scorer>,
) -> Option<(&'a Candidate, f32)> {
    candidates
        .iter()
        .filter(|c| c.valid())
        .map(|candidate| {
            let p = candidate.inputs();
            let empirical = experience
                .iter()
                .find(|e| {
                    e.key
                        == Key {
                            team,
                            goal,
                            option: candidate.option,
                        }
                })
                .map_or(0.0, |e| f32::from(e.penalty()) / 10_000.0);
            let extra = scorer.map_or(0.0, |m| m.forward(p).1.clamp(-1.0, 1.0) * 0.25);
            let cost = p[0] * 0.50 + p[1] * 0.20 + p[2] * 0.20 + p[3] * 0.10 + empirical - extra;
            (candidate, cost)
        })
        .min_by(|(a, x), (b, y)| x.total_cmp(y).then_with(|| a.option.cmp(&b.option)))
}

pub(super) fn run(args: &[String]) -> Result<()> {
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["status", root] => store::status(Path::new(root)),
        ["inspect-v2", root] => observation::inspect(Path::new(root)),
        ["inspect-recovery-development", root] => recovery::inspect(Path::new(root)),
        ["mode", root, mode] => store::set_mode(Path::new(root), Mode::parse(mode)?),
        ["mode", root, mode, session] => {
            store::set_mode_for_session(Path::new(root), Mode::parse(mode)?, Some(session))
        }
        ["fit", root] => store::fit(Path::new(root)),
        ["preflight-v2-fit", ledger, evidence] => {
            adaptive::inspect_fit(Path::new(ledger), Path::new(evidence))
        }
        ["fit-v2", ledger, evidence] => adaptive::fit(Path::new(ledger), Path::new(evidence)),
        ["export-v2-evaluation", ledger, evidence, session] => {
            adaptive::export_for_evaluation(Path::new(ledger), Path::new(evidence), session)
        }
        ["cancel", root] => store::cancel(Path::new(root)),
        ["recover-v1-status", ledger, evidence] => {
            adaptive::recover_v1_status(Path::new(ledger), Path::new(evidence))
        }
        ["compare-v2", ledger, evidence] => {
            evaluation_v2::report(Path::new(ledger), Path::new(evidence), evaluation_v2::Output::Compare)
        }
        ["record-v2-evaluation", ledger, evidence] => {
            evaluation_v2::report(Path::new(ledger), Path::new(evidence), evaluation_v2::Output::Record)
        }
        ["replay-route-advisor", ledger, evidence] => {
            evaluation_v2::report(Path::new(ledger), Path::new(evidence), evaluation_v2::Output::Advisor)
        }
        ["compare", root, frozen, episodes] => {
            qualification::report(Path::new(root), Path::new(frozen), Path::new(episodes))
        }
        _ => Err("Usage: cs16 learning <status|inspect-v2|fit|cancel> <lobby-learning-dir> | mode <dir> <off|observe|learn> [session] | preflight-v2-fit <ledger-dir> <evidence-dir> | fit-v2 <ledger-dir> <evidence-dir> | export-v2-evaluation <ledger-dir> <evidence-dir> <new-session> | recover-v1-status <ledger-dir> <evidence-dir> | replay-route-advisor <ledger-dir> <evidence-dir> | compare-v2 <ledger-dir> <evidence-dir> | record-v2-evaluation <ledger-dir> <evidence-dir> | inspect-recovery-development <private-evidence-dir> | compare <dir> <freeze> <episodes>".into()),
    }
}

#[cfg(test)]
#[path = "cs16_learning/tests.rs"]
mod tests;
