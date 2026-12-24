//! Disposable, in-memory admission boundary sketch. No live dispatch or store.
//! All receipt provenance is from an owned synthetic fixture, not user JSON.
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};

type Digest = [u8; 32];
type Result<T> = std::result::Result<T, &'static str>;
fn hash<T: Serialize>(value: T) -> Digest {
    Sha256::digest(serde_json::to_vec(&value).expect("typed value")).into()
}
fn bytes_hash(bytes: &[u8]) -> Digest {
    Sha256::digest(bytes).into()
}
fn hex(d: Digest) -> String {
    format!("{:x}", sha2::digest::generic_array::GenericArray::from(d))
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub struct Binding {
    pub skill: &'static str,
    pub operation: &'static str,
    pub skill_version: u32,
    pub adapter: &'static str,
    pub adapter_version: u32,
    pub environment: &'static str,
    // These are exact ordered, versioned schema and normalization identities,
    // not equal-length arrays with assumed compatible meanings.
    pub features_and_units: &'static str,
    pub effect_contract: &'static str,
    pub verifier: &'static str,
    pub runtime: &'static str,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub enum Panel {
    Train,
    SourceHoldout,
    TargetHoldout,
}
#[derive(Clone, Debug, Serialize)]
pub struct Case {
    pub id: u64,
    pub panel: Panel,
    pub family: u64,
    pub pre_action: Digest,
    pub legal_ids: Vec<u8>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Freeze {
    pub binding: Binding,
    pub study: u64,
    pub baseline: Digest,
    pub cases: Vec<Case>,
}
impl Freeze {
    fn validate(&self) -> Result<()> {
        if self.cases.len() > 64 {
            return Err("freeze bounds");
        }
        let mut ids = BTreeSet::new();
        let mut families = BTreeMap::new();
        let mut observations = BTreeMap::new();
        let mut panels = BTreeSet::new();
        for c in &self.cases {
            if !ids.insert(c.id)
                || c.legal_ids.is_empty()
                || c.legal_ids.len() > 8
                || c.legal_ids.windows(2).any(|p| p[0] >= p[1])
                || families
                    .insert(c.family, c.panel)
                    .is_some_and(|p| p != c.panel)
                || observations
                    .insert(c.pre_action, c.panel)
                    .is_some_and(|p| p != c.panel)
            {
                return Err("invalid or cross-partition freeze");
            }
            panels.insert(c.panel);
        }
        if ![Panel::Train, Panel::SourceHoldout, Panel::TargetHoldout]
            .iter()
            .all(|p| panels.contains(p))
        {
            return Err("missing frozen panel");
        }
        Ok(())
    }
    pub fn id(&self) -> Digest {
        hash(("study-freeze-sketch-v1", self))
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Manifest {
    pub binding: Binding,
    pub artifact_sha256: Digest,
    pub freeze: Digest,
    pub training_receipts: Digest,
}
impl Manifest {
    pub fn id(&self) -> Digest {
        hash(("candidate-manifest-sketch-v1", self))
    }
    fn check_bytes(&self, bytes: &[u8]) -> Result<()> {
        // Demonstration format only: exactly 160 little-endian finite f32 values.
        if bytes.len() != 640
            || bytes_hash(bytes) != self.artifact_sha256
            || bytes
                .chunks_exact(4)
                .any(|c| !f32::from_le_bytes(c.try_into().unwrap()).is_finite())
        {
            return Err("artifact mismatch");
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub enum Arm {
    Baseline,
    Candidate,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub enum Witness {
    Verified { utility: i32, stopped: bool },
    Unknown,
    Interrupted,
}
#[derive(Clone, Debug, Serialize)]
pub struct Receipt {
    pub id: u64,
    pub freeze: Digest,
    pub binding: Binding,
    pub case: u64,
    pub claimed_panel: Panel,
    pub pre_action: Digest,
    pub chosen_id: u8,
    pub arm: Arm,
    pub subject: Digest,
    pub witness: Witness,
}

/// A distinct immutable pre-fit witness report. It grants no optimizer or
/// dispatch authority by itself; here it only binds the candidate manifest.
#[derive(Clone, Debug)]
pub struct TrainingProof {
    freeze: Digest,
    receipts: Digest,
    verified: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct TrainingReceipt {
    pub id: u64,
    pub freeze: Digest,
    pub binding: Binding,
    pub case: u64,
    pub claimed_panel: Panel,
    pub pre_action: Digest,
    pub chosen_id: u8,
    pub witness: Witness,
}
impl TrainingProof {
    pub fn digest(&self) -> Digest {
        self.receipts
    }
    pub fn verified(&self) -> usize {
        self.verified
    }
}
pub fn training_proof(freeze: &Freeze, receipts: &[TrainingReceipt]) -> Result<TrainingProof> {
    freeze.validate()?;
    let expected = freeze
        .cases
        .iter()
        .filter(|c| c.panel == Panel::Train)
        .count();
    if receipts.len() != expected {
        return Err("training receipt cardinality");
    }
    let mut ids = BTreeSet::new();
    let mut cases = BTreeSet::new();
    let mut verified = 0;
    for r in receipts {
        let c = freeze
            .cases
            .iter()
            .find(|c| c.id == r.case)
            .ok_or("foreign training case")?;
        if !ids.insert(r.id)
            || !cases.insert(c.id)
            || r.freeze != freeze.id()
            || r.binding != freeze.binding
            || c.panel != Panel::Train
            || r.claimed_panel != Panel::Train
            || r.pre_action != c.pre_action
            || !c.legal_ids.contains(&r.chosen_id)
        {
            return Err("invalid training join");
        }
        if let Witness::Verified { utility, .. } = r.witness {
            if !(-1000..=1000).contains(&utility) {
                return Err("invalid training outcome");
            }
            verified += 1;
        }
    }
    // Unknown/interrupted receipts remain accounted for in the hash; they
    // are not labels. An all-unknown report cannot produce a candidate.
    if verified == 0 {
        return Err("no verified training effects");
    }
    let mut ordered: Vec<_> = receipts.iter().collect();
    ordered.sort_by_key(|r| r.case);
    Ok(TrainingProof {
        freeze: freeze.id(),
        receipts: hash(("training-proof-sketch-v1", freeze.id(), ordered)),
        verified,
    })
}

// Only qualify() creates this token. In production the witness producer must
// have independent execution authority; this sample intentionally has no IO.
#[derive(Clone, Debug)]
pub struct Qualified {
    manifest: Manifest,
    report: Digest,
}
impl Qualified {
    pub fn id(&self) -> Digest {
        self.manifest.id()
    }
}
pub fn qualify(
    freeze: &Freeze,
    training: &TrainingProof,
    manifest: &Manifest,
    bytes: &[u8],
    receipts: &[Receipt],
) -> Result<Qualified> {
    freeze.validate()?;
    manifest.check_bytes(bytes)?;
    if freeze.binding != manifest.binding
        || freeze.id() != manifest.freeze
        || training.freeze != freeze.id()
        || training.receipts != manifest.training_receipts
        || training.verified == 0
    {
        return Err("candidate/manifest/freeze mismatch");
    }
    let mut ids = BTreeSet::new();
    let mut paired = BTreeMap::new();
    let expected = freeze
        .cases
        .iter()
        .filter(|c| c.panel != Panel::Train)
        .count()
        * 2;
    if receipts.len() != expected {
        return Err("incomplete or excess report");
    }
    for r in receipts {
        let c = freeze
            .cases
            .iter()
            .find(|c| c.id == r.case)
            .ok_or("foreign case")?;
        let subject = match r.arm {
            Arm::Baseline => freeze.baseline,
            Arm::Candidate => manifest.id(),
        };
        if !ids.insert(r.id)
            || r.freeze != freeze.id()
            || r.binding != freeze.binding
            || r.subject != subject
            || c.panel == Panel::Train
            || r.claimed_panel != c.panel
            || r.pre_action != c.pre_action
            || !c.legal_ids.contains(&r.chosen_id)
        {
            return Err("receipt identity mismatch");
        }
        let Witness::Verified { utility, stopped } = r.witness else {
            return Err("nonterminal or unknown effect");
        };
        if !(-1000..=1000).contains(&utility)
            || paired.insert((c.id, r.arm), (utility, stopped)).is_some()
        {
            return Err("invalid or duplicate outcome");
        }
    }
    // A deliberately conservative toy gate, not the existing P0 scoring rule.
    let mut delta = BTreeMap::<Panel, i64>::new();
    let mut stops = BTreeMap::<Panel, (usize, usize)>::new();
    for c in freeze.cases.iter().filter(|c| c.panel != Panel::Train) {
        let a = paired
            .get(&(c.id, Arm::Baseline))
            .ok_or("missing baseline")?;
        let b = paired
            .get(&(c.id, Arm::Candidate))
            .ok_or("missing candidate")?;
        *delta.entry(c.panel).or_default() += i64::from(b.0 - a.0);
        let s = stops.entry(c.panel).or_default();
        s.0 += usize::from(a.1);
        s.1 += usize::from(b.1);
    }
    if delta[&Panel::TargetHoldout] <= 0
        || delta[&Panel::SourceHoldout] < 0
        || stops.values().any(|(a, b)| b > a)
    {
        return Err("qualification failed");
    }
    let mut ordered: Vec<_> = receipts.iter().collect();
    ordered.sort_by_key(|r| (r.case, r.arm));
    Ok(Qualified {
        manifest: manifest.clone(),
        report: hash((
            "qualified-report-sketch-v1",
            freeze.id(),
            manifest.id(),
            ordered,
        )),
    })
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub enum Choice {
    Baseline,
    Candidate(Digest),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum SwitchPurpose {
    Activate,
    Rollback,
}
#[derive(Clone, Debug)]
pub struct Review {
    scope: Binding,
    generation: u64,
    nonce: u64,
    candidate: Digest,
    report: Digest,
}
impl Review {
    fn seal(&self) -> Digest {
        hash((
            "review-sketch-v1",
            &self.scope,
            self.generation,
            self.nonce,
            self.candidate,
            self.report,
        ))
    }
    pub fn confirmation(&self) -> String {
        format!("approve {}", hex(self.seal()))
    }
}
#[derive(Clone, Debug)]
pub struct Switch {
    scope: Binding,
    generation: u64,
    nonce: u64,
    choice: Choice,
    purpose: SwitchPurpose,
}
impl Switch {
    fn seal(&self) -> Digest {
        hash((
            "switch-sketch-v1",
            &self.scope,
            self.generation,
            self.nonce,
            &self.choice,
            self.purpose,
        ))
    }
    pub fn confirmation(&self) -> String {
        format!("select {}", hex(self.seal()))
    }
}
#[derive(Clone, Debug)]
pub struct ScoreLease {
    scope: Binding,
    generation: u64,
    choice: Choice,
}
struct Slot {
    generation: u64,
    active: Choice,
    approved: BTreeMap<Digest, Qualified>,
    revoked: BTreeSet<Digest>,
}
impl Default for Slot {
    fn default() -> Self {
        Self {
            generation: 0,
            active: Choice::Baseline,
            approved: BTreeMap::new(),
            revoked: BTreeSet::new(),
        }
    }
}
#[derive(Default)]
pub struct Registry {
    slots: BTreeMap<Binding, Slot>,
    nonce: u64,
}
impl Registry {
    fn next_nonce(&mut self) -> u64 {
        self.nonce = self.nonce.checked_add(1).expect("nonce wrap");
        self.nonce
    }
    fn generation(&self, b: &Binding) -> u64 {
        self.slots.get(b).map_or(0, |s| s.generation)
    }
    pub fn choice(&self, b: &Binding) -> Choice {
        self.slots
            .get(b)
            .map_or(Choice::Baseline, |s| s.active.clone())
    }
    fn check_candidate(&self, b: &Binding, choice: &Choice, bytes: &[u8]) -> Result<()> {
        match choice {
            Choice::Baseline if bytes.is_empty() => Ok(()),
            Choice::Baseline => Err("baseline has no candidate bytes"),
            Choice::Candidate(id) => {
                let s = self.slots.get(b).ok_or("no adapter approval")?;
                if s.revoked.contains(id) {
                    return Err("candidate revoked");
                }
                let candidate = s.approved.get(id).ok_or("not approved for adapter")?;
                if candidate.manifest.binding != *b || candidate.id() != *id {
                    return Err("foreign candidate");
                }
                candidate.manifest.check_bytes(bytes)
            }
        }
    }
    pub fn propose_review(&mut self, b: &Binding, q: &Qualified, bytes: &[u8]) -> Result<Review> {
        if q.manifest.binding != *b
            || self
                .slots
                .get(b)
                .is_some_and(|s| s.revoked.contains(&q.id()) || s.approved.contains_key(&q.id()))
        {
            return Err("foreign, already approved, or revoked candidate");
        }
        q.manifest.check_bytes(bytes)?;
        Ok(Review {
            scope: b.clone(),
            generation: self.generation(b),
            nonce: self.next_nonce(),
            candidate: q.id(),
            report: q.report,
        })
    }
    pub fn admit(
        &mut self,
        b: &Binding,
        q: &Qualified,
        bytes: &[u8],
        p: &Review,
        answer: &str,
    ) -> Result<()> {
        if p.scope != *b
            || q.manifest.binding != *b
            || p.candidate != q.id()
            || p.report != q.report
            || p.generation != self.generation(b)
            || answer != p.confirmation()
        {
            return Err("stale or foreign approval");
        }
        q.manifest.check_bytes(bytes)?;
        let s = self.slots.entry(b.clone()).or_default();
        if s.revoked.contains(&q.id()) || s.approved.contains_key(&q.id()) {
            return Err("approval replay or revocation");
        }
        s.approved.insert(q.id(), q.clone());
        s.generation += 1;
        Ok(()) // Deliberately does not select a policy.
    }
    pub fn propose_switch(
        &mut self,
        b: &Binding,
        choice: Choice,
        purpose: SwitchPurpose,
        bytes: &[u8],
    ) -> Result<Switch> {
        self.check_candidate(b, &choice, bytes)?;
        Ok(Switch {
            scope: b.clone(),
            generation: self.generation(b),
            nonce: self.next_nonce(),
            choice,
            purpose,
        })
    }
    pub fn switch(&mut self, b: &Binding, p: &Switch, bytes: &[u8], answer: &str) -> Result<()> {
        if p.scope != *b || p.generation != self.generation(b) || answer != p.confirmation() {
            return Err("stale or foreign selection");
        }
        self.check_candidate(b, &p.choice, bytes)?;
        let s = self.slots.entry(b.clone()).or_default();
        s.active = p.choice.clone();
        s.generation += 1;
        Ok(())
    }
    // Owner revocation operation; invalidates all stale reviews/choices/leases
    // for the scope. This is not a request to execute the deterministic baseline.
    pub fn revoke(&mut self, b: &Binding, id: Digest) -> Result<()> {
        let s = self.slots.get_mut(b).ok_or("no adapter approval")?;
        if s.approved.remove(&id).is_none() {
            return Err("not an admitted candidate");
        }
        s.revoked.insert(id);
        if s.active == Choice::Candidate(id) {
            s.active = Choice::Baseline;
        }
        s.generation += 1;
        Ok(())
    }
    pub fn score_lease(&self, b: &Binding, bytes: &[u8]) -> Result<ScoreLease> {
        let choice = self.choice(b);
        self.check_candidate(b, &choice, bytes)?;
        Ok(ScoreLease {
            scope: b.clone(),
            generation: self.generation(b),
            choice,
        })
    }
    // No action/IO: only confirms a snapshot is still eligible. Existing
    // ownership, cancellation, legality and independent verifier remain outside.
    pub fn recheck(&self, b: &Binding, lease: &ScoreLease, bytes: &[u8]) -> Result<()> {
        if lease.scope != *b
            || lease.generation != self.generation(b)
            || lease.choice != self.choice(b)
        {
            return Err("stale policy lease");
        }
        self.check_candidate(b, &lease.choice, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn binding() -> Binding {
        Binding {
            skill: "adaptive.replan",
            operation: "rank-legal",
            skill_version: 1,
            adapter: "owned.fixture.a",
            adapter_version: 1,
            environment: "generated-v1",
            features_and_units: "ordered-remaining-time-normalized.v1",
            effect_contract: "progress-time-stopped.v1",
            verifier: "independent-fixture.v1",
            runtime: "runtime.v1",
        }
    }
    fn fixture(
        b: &Binding,
        value: f32,
    ) -> (Freeze, TrainingProof, Manifest, Vec<u8>, Vec<Receipt>) {
        let bytes: Vec<_> = (0..160).flat_map(|_| value.to_le_bytes()).collect();
        let freeze = Freeze {
            binding: b.clone(),
            study: 7,
            baseline: hash("fixed-baseline-v1"),
            cases: [
                (1, Panel::Train),
                (2, Panel::SourceHoldout),
                (3, Panel::TargetHoldout),
            ]
            .into_iter()
            .map(|(id, panel)| Case {
                id,
                panel,
                family: id,
                pre_action: hash(id),
                legal_ids: vec![0, 7],
            })
            .collect(),
        };
        let proof = training_proof(&freeze, &[training_trial(&freeze)]).unwrap();
        let m = Manifest {
            binding: b.clone(),
            artifact_sha256: bytes_hash(&bytes),
            freeze: freeze.id(),
            training_receipts: proof.digest(),
        };
        let mut receipts = vec![];
        for c in freeze.cases.iter().filter(|c| c.panel != Panel::Train) {
            for arm in [Arm::Baseline, Arm::Candidate] {
                receipts.push(Receipt {
                    id: receipts.len() as u64 + 1,
                    freeze: freeze.id(),
                    binding: b.clone(),
                    case: c.id,
                    claimed_panel: c.panel,
                    pre_action: c.pre_action,
                    chosen_id: 7,
                    arm,
                    subject: if arm == Arm::Baseline {
                        freeze.baseline
                    } else {
                        m.id()
                    },
                    witness: Witness::Verified {
                        utility: if arm == Arm::Candidate { 50 } else { 25 },
                        stopped: false,
                    },
                });
            }
        }
        (freeze, proof, m, bytes, receipts)
    }
    fn training_trial(f: &Freeze) -> TrainingReceipt {
        TrainingReceipt {
            id: 71,
            freeze: f.id(),
            binding: f.binding.clone(),
            case: 1,
            claimed_panel: Panel::Train,
            pre_action: hash(1u64),
            chosen_id: 7,
            witness: Witness::Verified {
                utility: 20,
                stopped: false,
            },
        }
    }
    fn qualified(b: &Binding, value: f32) -> (Qualified, Vec<u8>) {
        let (f, t, m, w, r) = fixture(b, value);
        (qualify(&f, &t, &m, &w, &r).unwrap(), w)
    }
    fn admit(r: &mut Registry, b: &Binding, q: &Qualified, w: &[u8]) -> Review {
        let p = r.propose_review(b, q, w).unwrap();
        r.admit(b, q, w, &p, &p.confirmation()).unwrap();
        p
    }
    fn selected(r: &mut Registry, b: &Binding, id: Digest, w: &[u8]) -> Switch {
        let p = r
            .propose_switch(b, Choice::Candidate(id), SwitchPurpose::Activate, w)
            .unwrap();
        r.switch(b, &p, w, &p.confirmation()).unwrap();
        p
    }
    #[test]
    fn exact_training_membership_and_independent_digest_required() {
        let b = binding();
        let (f, t, m, w, r) = fixture(&b, 0.2);
        let mut bad = training_trial(&f);
        bad.case = 2;
        bad.pre_action = hash(2u64);
        assert!(training_proof(&f, &[bad]).is_err()); // holdout relabeled training
        let mut bad = training_trial(&f);
        bad.chosen_id = 250;
        assert!(training_proof(&f, &[bad]).is_err());
        let mut bad = training_trial(&f);
        bad.witness = Witness::Unknown;
        assert!(training_proof(&f, &[bad]).is_err());
        let mut bad = training_trial(&f);
        bad.witness = Witness::Interrupted;
        assert!(training_proof(&f, &[bad]).is_err());
        let mut changed = m.clone();
        changed.training_receipts = hash("forged");
        assert!(qualify(&f, &t, &changed, &w, &r).is_err());
        let mut changed = f.clone();
        changed.cases[1].family = changed.cases[0].family;
        assert!(training_proof(&changed, &[training_trial(&changed)]).is_err());
        let mut changed = f.clone();
        changed.cases[1].pre_action = changed.cases[0].pre_action;
        assert!(training_proof(&changed, &[training_trial(&changed)]).is_err());
        let mut changed = f.clone();
        changed.study += 1;
        assert!(qualify(&changed, &t, &m, &w, &r).is_err());
        assert_eq!(t.verified(), 1);
    }
    #[test]
    fn exact_frozen_report_required() {
        let b = binding();
        let (f, t, m, w, r) = fixture(&b, 0.2);
        let q = qualify(&f, &t, &m, &w, &r).unwrap();
        let mut reordered = r.clone();
        reordered.reverse();
        assert_eq!(
            q.report,
            qualify(&f, &t, &m, &w, &reordered).unwrap().report
        );
        assert!(qualify(&f, &t, &m, &w, &r[..3]).is_err());
        let mut bad = r.clone();
        bad[1].witness = Witness::Unknown;
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
        bad[1].witness = Witness::Interrupted;
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
        let mut bad = r.clone();
        bad[1] = bad[0].clone();
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
        let mut bad = r.clone();
        bad[0].case = 1;
        bad[0].claimed_panel = Panel::SourceHoldout;
        bad[0].pre_action = hash(1u64);
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
        let mut bad = r.clone();
        bad[0].chosen_id = 99;
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
        let mut bad = r.clone();
        bad[0].subject = m.id();
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
        let mut bad = r.clone();
        bad[3].witness = Witness::Verified {
            utility: 0,
            stopped: false,
        };
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
        let mut bad = r.clone();
        bad[1].witness = Witness::Verified {
            utility: 0,
            stopped: false,
        };
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
        let mut bad = r.clone();
        bad[3].witness = Witness::Verified {
            utility: 100,
            stopped: true,
        };
        assert!(qualify(&f, &t, &m, &w, &bad).is_err());
    }
    #[test]
    fn foreign_bindings_and_mutated_bytes_denied_before_and_after_admission() {
        let b = binding();
        let (q, w) = qualified(&b, 0.2);
        let mut r = Registry::default();
        assert!(r
            .propose_switch(&b, Choice::Candidate(q.id()), SwitchPurpose::Activate, &w)
            .is_err());
        let (f, t, m, _, mut receipts) = fixture(&b, 0.2);
        receipts[3].witness = Witness::Verified {
            utility: 51,
            stopped: false,
        };
        let requalified = qualify(&f, &t, &m, &w, &receipts).unwrap();
        assert_eq!(q.id(), requalified.id());
        assert_ne!(q.report, requalified.report);
        let p = r.propose_review(&b, &q, &w).unwrap();
        assert!(r
            .admit(&b, &requalified, &w, &p, &p.confirmation())
            .is_err());
        for foreign in [
            Binding {
                adapter: "owned.fixture.b",
                ..b.clone()
            },
            Binding {
                features_and_units: "raw-ms-v2",
                ..b.clone()
            },
            Binding {
                verifier: "different-v2",
                ..b.clone()
            },
            Binding {
                environment: "new-v2",
                ..b.clone()
            },
            Binding {
                runtime: "runtime.v2",
                ..b.clone()
            },
        ] {
            assert!(r.propose_review(&foreign, &q, &w).is_err());
        }
        let mut changed = w.clone();
        changed[0] ^= 1;
        assert!(r.propose_review(&b, &q, &changed).is_err());
        let p = admit(&mut r, &b, &q, &w);
        assert_eq!(r.choice(&b), Choice::Baseline);
        assert!(r.admit(&b, &q, &w, &p, &p.confirmation()).is_err());
        assert!(r
            .propose_switch(
                &b,
                Choice::Candidate(q.id()),
                SwitchPurpose::Activate,
                &changed
            )
            .is_err());
        let p = r
            .propose_switch(&b, Choice::Candidate(q.id()), SwitchPurpose::Activate, &w)
            .unwrap();
        assert!(r.switch(&b, &p, &changed, &p.confirmation()).is_err());
        assert!(r.switch(&b, &p, &w, "select forged").is_err());
        r.switch(&b, &p, &w, &p.confirmation()).unwrap();
        assert!(r.switch(&b, &p, &w, &p.confirmation()).is_err());
        let l = r.score_lease(&b, &w).unwrap();
        assert!(r.recheck(&b, &l, &changed).is_err());
        let foreign = Binding {
            adapter: "owned.fixture.b",
            ..b.clone()
        };
        assert!(r
            .propose_switch(
                &foreign,
                Choice::Candidate(q.id()),
                SwitchPurpose::Activate,
                &w
            )
            .is_err());
        assert!(r.recheck(&foreign, &l, &w).is_err());
        assert_eq!(r.choice(&foreign), Choice::Baseline);
    }
    #[test]
    fn exact_approval_and_revocation_invalidate_stale_selection_and_rollback() {
        let b = binding();
        let (a, wa) = qualified(&b, 0.2);
        let (c, wc) = qualified(&b, 0.3);
        let mut r = Registry::default();
        let p = r.propose_review(&b, &a, &wa).unwrap();
        let stale = r.propose_review(&b, &a, &wa).unwrap();
        assert!(r.admit(&b, &a, &wa, &p, "approve forged").is_err());
        r.admit(&b, &a, &wa, &p, &p.confirmation()).unwrap();
        selected(&mut r, &b, a.id(), &wa);
        let l = r.score_lease(&b, &wa).unwrap();
        r.recheck(&b, &l, &wa).unwrap();
        admit(&mut r, &b, &c, &wc);
        selected(&mut r, &b, c.id(), &wc);
        assert!(r.recheck(&b, &l, &wa).is_err());
        let p = r
            .propose_switch(&b, Choice::Candidate(a.id()), SwitchPurpose::Rollback, &wa)
            .unwrap();
        r.switch(&b, &p, &wa, &p.confirmation()).unwrap();
        assert_eq!(r.choice(&b), Choice::Candidate(a.id()));
        let l = r.score_lease(&b, &wa).unwrap();
        let old = r
            .propose_switch(&b, Choice::Candidate(a.id()), SwitchPurpose::Rollback, &wa)
            .unwrap();
        r.revoke(&b, a.id()).unwrap();
        assert_eq!(r.choice(&b), Choice::Baseline);
        assert!(r.recheck(&b, &l, &wa).is_err());
        assert!(r.switch(&b, &old, &wa, &old.confirmation()).is_err());
        assert!(r.admit(&b, &a, &wa, &stale, &stale.confirmation()).is_err());
        assert!(r.propose_review(&b, &a, &wa).is_err());
        assert!(r
            .propose_switch(&b, Choice::Candidate(a.id()), SwitchPurpose::Rollback, &wa)
            .is_err());
        // The alternative remains independently approved; baseline also eligible.
        selected(&mut r, &b, c.id(), &wc);
        let base = r
            .propose_switch(&b, Choice::Baseline, SwitchPurpose::Rollback, &[])
            .unwrap();
        r.switch(&b, &base, &[], &base.confirmation()).unwrap();
        assert_eq!(r.choice(&b), Choice::Baseline);
    }
}
