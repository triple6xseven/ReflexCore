//! Owned, deterministic P4 evidence-acquisition environments. The only
//! operation is executing a legal local plan against fresh integer state.
//! No model scores, external data, real agents, files or input dispatch.
use super::contract::{Candidate, Episode, Observation, Outcome, Panel, Witness};
use serde::Serialize;

const HORIZON: u32 = 28;
const BUDGET: u32 = 112;
const OPTIONS: usize = 6;
const POOL: usize = 256;
const HOLDOUT: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Domain { AssemblyQueue, ReceiptDesk }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Split { Pool, Holdout }

impl Domain {
    fn tag(self) -> u64 { match self { Self::AssemblyQueue => 1, Self::ReceiptDesk => 2 } }
}
impl Split {
    fn tag(self) -> u64 { match self { Self::Pool => 1, Self::Holdout => 2 } }
    fn panel(self) -> Panel {
        match self { Self::Pool => Panel::TargetAdapt, Self::Holdout => Panel::TargetTest }
    }
}

fn key(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    domain.tag() << 40 | split.tag() << 32 | u64::from(wave) << 24 | ordinal as u64
}
fn case_id(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    // All earlier study prefixes are lower; IDs remain exact JSON integers.
    0x001e_0000_0000_0000 | key(domain, split, wave, ordinal)
}
fn seed(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    0xa900_0000_0000_0000 | key(domain, split, wave, ordinal)
}

// Fresh local xoshiro128** streams, not a continuation of any earlier
// study generator. The seed mixer fixes four nonzero-state words.
struct Rng([u32; 4]);
impl Rng {
    fn new(seed: u64) -> Self {
        fn mix(mut v: u64) -> u64 {
            v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            v ^ (v >> 31)
        }
        let a = mix(seed);
        let b = mix(seed ^ 0x9e37_79b9_7f4a_7c15);
        let mut words = [a as u32, (a >> 32) as u32, b as u32, (b >> 32) as u32];
        if words == [0; 4] { words[0] = 1; }
        Self(words)
    }
    fn next(&mut self) -> u32 {
        let s = &mut self.0;
        let output = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let shift = s[1] << 9;
        s[2] ^= s[0]; s[3] ^= s[1]; s[1] ^= s[2]; s[0] ^= s[3];
        s[2] ^= shift; s[3] = s[3].rotate_left(11);
        output
    }
    fn range(&mut self, lo: u32, hi: u32) -> u32 { lo + self.next() % (hi - lo + 1) }
    fn flag(&mut self) -> bool { self.range(0, 1) == 1 }
    fn mask(&mut self, chance: u32) -> u32 {
        (0..HORIZON).fold(0, |mask, tick| mask | (u32::from(self.range(0, 7) < chance.min(7)) << tick))
    }
    fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() { values.swap(i, self.range(0, i as u32) as usize); }
    }
}
fn fraction(n: u32, max: u32) -> f32 { n.min(max) as f32 / max as f32 }
fn ticks(n: u32, rate: u32) -> u32 { n.div_ceil(rate.max(1)) }

#[derive(Clone, Copy)]
struct Plan { slots: u32, rate: u32, charge: u32, setup: u32, robust: bool, priority: bool }
impl Plan {
    fn cost(self) -> u32 { self.charge + u32::from(self.robust) }
}

struct Readings { recent: u32, stall: u32, age: u32 }
impl Readings {
    fn new(split: Split, rng: &mut Rng) -> Self {
        // Fresh, fine-resolution synthetic measurement windows. No case ID
        // encoded in telemetry; observed stalls/age influence future dynamics.
        let stall = rng.range(0, if split == Split::Pool { 1520 } else { 2068 });
        Self { stall, age: rng.range(1, if split == Split::Pool { 1620 } else { 2052 }),
            recent: rng.range(1, 2080 - stall / 2) }
    }
    fn delay(&self) -> u32 { self.age / 700 }
    fn hazard(&self) -> u32 { 1 + self.stall / 650 }
}

fn measured(total: usize, done: usize, elapsed: u32, energy: u32) -> Result<[f32; 4], String> {
    if total == 0 || done > total || elapsed > HORIZON || energy > BUDGET {
        return Err("invalid acquisition receipt counters".into());
    }
    Ok([fraction(done as u32, total as u32), fraction(elapsed, HORIZON),
        fraction(BUDGET - energy, BUDGET), if done == total { 0.0 } else { 1.0 }])
}

// ASSEMBLY: Two independent component lines share a finite set of reusable
// carts. Components are paired to their original kit, not to whichever
// unrelated component completes first. Joining is a separate verified step.
#[derive(Clone, Copy)]
struct Kit { work: [u32; 2] }
struct Assembly { kits: Vec<Kit>, unavailable: [u32; 2] }

impl Assembly {
    fn run(&self, plan: Plan, delay: u32) -> Result<[f32; 4], String> {
        let initial: u32 = self.kits.iter().flat_map(|kit| kit.work).sum();
        let mut left: Vec<_> = self.kits.iter().map(|kit| kit.work).collect();
        let mut completed: Vec<[Option<u32>; 2]> = vec![[None, None]; left.len()];
        let mut joined = vec![None; left.len()];
        let mut active = vec![false; left.len()];
        let (mut energy, mut elapsed, mut setup_paid, mut processed) = (BUDGET, 0, 0, 0);
        for tick in 0..HORIZON {
            if energy == 0 || joined.iter().all(Option::is_some) { break; }
            elapsed += 1;
            if tick < plan.setup + delay {
                energy -= 1; setup_paid += 1; continue;
            }

            // Only already-complete paired components may release a cart.
            let mut joins = plan.rate;
            for i in 0..active.len() {
                if joins == 0 || energy == 0 { break; }
                if active[i] && completed[i].iter().all(|at| at.is_some_and(|t| t < tick)) {
                    energy -= 1; joins -= 1;
                    joined[i] = Some(tick); active[i] = false;
                }
            }

            let occupied = active.iter().filter(|&&v| v).count() as u32;
            let mut waiting: Vec<_> = (0..active.len()).filter(|&i| !active[i] && joined[i].is_none()).collect();
            if plan.priority { waiting.sort_by_key(|&i| (left[i][0] + left[i][1], i)); }
            for i in waiting.into_iter().take(plan.slots.saturating_sub(occupied) as usize) {
                active[i] = true;
            }
            let mut carts: Vec<_> = (0..active.len()).filter(|&i| active[i]).collect();
            if plan.priority { carts.sort_by_key(|&i| (left[i][0] + left[i][1], i)); }
            for line in 0..2 {
                let mut capacity = if self.unavailable[line] & (1 << tick) == 0 { plan.rate }
                    else { u32::from(plan.robust) };
                for &i in &carts {
                    let done = capacity.min(left[i][line]).min(energy / plan.cost());
                    left[i][line] -= done;
                    capacity -= done; energy -= done * plan.cost(); processed += done;
                    if done > 0 && left[i][line] == 0 { completed[i][line] = Some(tick); }
                }
            }
        }
        let mut done = 0;
        for (i, receipt) in joined.iter().enumerate() {
            if let Some(tick) = *receipt {
                if left[i] != [0, 0] || active[i] || !completed[i].iter().all(|at| at.is_some_and(|t| t < tick)) {
                    return Err("assembly receipt does not identify a complete paired kit".into());
                }
                done += 1;
            }
        }
        if initial != processed + left.iter().flatten().sum::<u32>()
            || BUDGET - energy != setup_paid + processed * plan.cost() + done as u32 {
            return Err("assembly work or energy conservation failed".into());
        }
        measured(self.kits.len(), done, elapsed, energy)
    }
}

// DESK: Each abstract receipt moves integer units from a source to a
// destination through one outstanding escrow reservation. Rejected moves
// return their exact units to source; duplicate settlements are impossible.
// Completion requires independent matching observations of both final bins.
#[derive(Clone, Copy)]
struct Order { amount: u32, latency: u32, source_noise: u32, destination_noise: u32 }
#[derive(Clone, Copy)]
struct Receipt { at: u32, source: u32, destination: u32 }
struct Ledger {
    source: u32,
    escrow: u32,
    destination: u32,
    due: Option<u32>,
    verified: Option<Receipt>,
    failed: bool,
}
impl Ledger {
    fn complete(&self, order: Order) -> bool {
        self.source == 0 && self.escrow == 0 && self.destination == order.amount
    }
    fn conserved(&self, order: Order) -> bool {
        self.source + self.escrow + self.destination == order.amount
            && (self.escrow > 0) == self.due.is_some()
    }
}
struct Desk { orders: Vec<Order>, rejection: u32 }
impl Desk {
    fn run(&self, plan: Plan, delay: u32) -> Result<[f32; 4], String> {
        let mut rows: Vec<_> = self.orders.iter().map(|order| Ledger {
            source: order.amount, escrow: 0, destination: 0, due: None, verified: None, failed: false,
        }).collect();
        let (mut energy, mut elapsed, mut reserved, mut checks, mut setup_paid) = (BUDGET, 0, 0, 0, 0);
        for tick in 0..HORIZON {
            if rows.iter().all(|row| row.verified.is_some() || row.failed)
                || (energy == 0 && rows.iter().all(|row| row.escrow == 0)) { break; }
            elapsed += 1;
            // Each reservation settles once; rejection is actual return, not
            // an inferred completion or refund of earlier work.
            for row in &mut rows {
                if row.due.is_some_and(|due| due <= tick) {
                    if self.rejection & (1 << tick) != 0 && !plan.robust {
                        row.source += row.escrow;
                    } else {
                        row.destination += row.escrow;
                    }
                    row.escrow = 0;
                    row.due = None;
                }
            }
            if tick < plan.setup + delay {
                if energy > 0 { energy -= 1; setup_paid += 1; }
                continue;
            }
            let mut audit = plan.slots;
            for (i, row) in rows.iter_mut().enumerate() {
                if audit == 0 || energy == 0 { break; }
                let order = self.orders[i];
                if row.verified.is_some() || row.failed || !row.complete(order) { continue; }
                energy -= 1; checks += 1; audit -= 1;
                // Two independent observed counters. A noise event supplies
                // a stale/mismatching value rather than a fabricated result.
                let observed_source = row.source + u32::from(order.source_noise & (1 << tick) != 0);
                let observed_destination = row.destination.saturating_sub(u32::from(order.destination_noise & (1 << tick) != 0));
                if observed_source == row.source && observed_destination == row.destination {
                    row.verified = Some(Receipt { at: tick, source: observed_source, destination: observed_destination });
                } else if !plan.robust { row.failed = true; }
            }
            let occupied = rows.iter().filter(|row| row.escrow > 0).count() as u32;
            let mut slots = plan.slots.saturating_sub(occupied);
            let mut ready: Vec<_> = (0..rows.len()).filter(|&i| rows[i].source > 0 && rows[i].escrow == 0
                && rows[i].verified.is_none() && !rows[i].failed).collect();
            if plan.priority { ready.sort_by_key(|&i| (rows[i].source, i)); }
            for i in ready {
                if slots == 0 { break; }
                let row = &mut rows[i];
                let amount = row.source.min(plan.rate).min(energy / plan.cost());
                if amount == 0 { continue; }
                energy -= amount * plan.cost(); reserved += amount;
                row.source -= amount;
                row.escrow = amount;
                row.due = Some(tick + self.orders[i].latency);
                slots -= 1;
            }
            if rows.iter().zip(&self.orders).any(|(row, &order)| !row.conserved(order)) {
                return Err("desk escrow conservation failed".into());
            }
        }
        let mut done = 0;
        for (row, &order) in rows.iter().zip(&self.orders) {
            if !row.conserved(order) { return Err("desk final conservation failed".into()); }
            if let Some(receipt) = row.verified {
                if !row.complete(order) || row.failed || receipt.source != row.source
                    || receipt.destination != row.destination
                    || order.source_noise & (1 << receipt.at) != 0
                    || order.destination_noise & (1 << receipt.at) != 0 {
                    return Err("desk receipt disagrees with independent final counters".into());
                }
                done += 1;
            }
        }
        if BUDGET - energy != reserved * plan.cost() + checks + setup_paid {
            return Err("desk energy accounting failed".into());
        }
        measured(self.orders.len(), done, elapsed, energy)
    }
}

enum Environment { Assembly(Assembly), Desk(Desk) }
impl Environment {
    fn run(&self, plan: Plan, delay: u32) -> Result<[f32; 4], String> {
        match self { Self::Assembly(state) => state.run(plan, delay), Self::Desk(state) => state.run(plan, delay) }
    }
    // Nominal forecasts depend only on pre-action work and plan, not actual
    // disruption masks, receipts, output counters or observed outcomes.
    fn estimate(&self, plan: Plan) -> (u32, u32, u32) {
        match self {
            Self::Assembly(state) => {
                let a: u32 = state.kits.iter().map(|kit| kit.work[0]).sum();
                let b: u32 = state.kits.iter().map(|kit| kit.work[1]).sum();
                let unmatched = a.abs_diff(b);
                (ticks(a.max(b), plan.rate).max(ticks(state.kits.len() as u32, plan.slots)) + 1,
                    (a + b) * plan.cost() + state.kits.len() as u32, unmatched * 13)
            }
            Self::Desk(state) => {
                let volume: u32 = state.orders.iter().map(|o| o.amount).sum();
                let latency: u32 = state.orders.iter().map(|o| ticks(o.amount, plan.rate) * o.latency).sum();
                (ticks(latency, plan.slots) + 1, volume * plan.cost() + state.orders.len() as u32,
                    state.orders.iter().filter(|o| o.latency > 2).count() as u32 * 25)
            }
        }
    }
}
#[derive(Clone, Copy)]
enum Evidence { Observed, Missing, Interrupted }

pub struct AcquisitionCase {
    observation: Observation,
    environment: Environment,
    plans: Vec<Plan>,
    delay: u32,
    evidence: Evidence,
}
impl AcquisitionCase {
    pub fn observation(&self) -> &Observation { &self.observation }

    pub fn execute(&self, id: u8) -> Result<Episode, String> {
        self.observation.validate()?;
        if !self.observation.candidates.iter().any(|c| c.id == id && c.legal) {
            return Err("candidate is not legal for this acquisition case".into());
        }
        let plan = *self.plans.get(usize::from(id)).ok_or("acquisition candidate missing")?;
        let witness = match self.evidence {
            Evidence::Interrupted => Witness::Interrupted,
            availability => {
                let outcome = Outcome { metrics: self.environment.run(plan, self.delay)? };
                outcome.validate()?;
                match availability {
                    Evidence::Observed => Witness::Verified(outcome),
                    Evidence::Missing => Witness::Unknown,
                    Evidence::Interrupted => unreachable!(),
                }
            }
        };
        Ok(Episode { observation: self.observation.clone(), chosen_id: id, witness })
    }
}

/// Frozen pools by wave and an independently seeded holdout per domain.
/// Only the explicitly declared pool has training-panel authority.
pub fn cases(domain: Domain, split: Split, wave: u8) -> Result<Vec<AcquisitionCase>, String> {
    let count = match (split, wave) {
        (Split::Pool, 0..=2) => POOL,
        (Split::Holdout, 0) => HOLDOUT,
        _ => return Err("invalid acquisition split or wave".into()),
    };
    (0..count).map(|ordinal| {
        let mut rng = Rng::new(seed(domain, split, wave, ordinal));
        let workload = rng.range(6, if split == Split::Pool { 13 } else { 17 });
        let reading = Readings::new(split, &mut rng);
        let capacity = rng.range(2, 5);
        let environment = match domain {
            Domain::AssemblyQueue => Environment::Assembly(Assembly {
                kits: (0..workload).map(|_| Kit { work: [rng.range(1, 5), rng.range(1, 5)] }).collect(),
                unavailable: [rng.mask(reading.hazard()), rng.mask(reading.hazard())],
            }),
            Domain::ReceiptDesk => Environment::Desk(Desk {
                orders: (0..workload).map(|_| Order {
                    amount: rng.range(2, 7), latency: rng.range(1, 3),
                    source_noise: rng.mask(reading.hazard()), destination_noise: rng.mask(reading.hazard()),
                }).collect(), rejection: rng.mask(reading.hazard()),
            }),
        };
        let mut plans: Vec<_> = (0..OPTIONS).map(|i| Plan {
            slots: if i < 2 { rng.range(1, capacity) }
                else if i == OPTIONS - 1 { capacity + 1 } else { rng.range(1, capacity + 1) },
            rate: rng.range(1, 5), charge: rng.range(1, 2), setup: rng.range(0, 3),
            robust: rng.flag(), priority: rng.flag(),
        }).collect();
        rng.shuffle(&mut plans);
        let delay = reading.delay();
        let mut candidates: Vec<_> = plans.iter().enumerate().map(|(i, &plan)| {
            let (effort, demand, exposure) = environment.estimate(plan);
            Candidate {
                id: i as u8, legal: plan.slots <= capacity,
                features: [
                    fraction(workload, 17), fraction(reading.recent, 2081),
                    fraction(reading.stall, 2069), 1.0 - fraction(reading.age, 2053),
                    fraction(effort + delay + plan.setup, HORIZON),
                    fraction(demand + delay + plan.setup, BUDGET),
                    1.0 - fraction((delay + plan.setup) * 120 + reading.age / 8, 900),
                    fraction(exposure + reading.stall / 3 + reading.age / 8
                        + if plan.robust { 70 } else { 265 }, 1400),
                ],
            }
        }).collect();
        rng.shuffle(&mut candidates);
        let observation = Observation { id: case_id(domain, split, wave, ordinal),
            panel: split.panel(), candidates };
        observation.validate()?;
        // Shared case-level availability, independent of which candidate is
        // selected by any acquisition arm.
        let evidence = match (ordinal as u64 + domain.tag() * 5 + split.tag() + u64::from(wave)) % 23 {
            4 => Evidence::Missing, 15 => Evidence::Interrupted, _ => Evidence::Observed,
        };
        Ok(AcquisitionCase { observation, environment, plans, delay, evidence })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const DOMAINS: [Domain; 2] = [Domain::AssemblyQueue, Domain::ReceiptDesk];
    const SPLITS: [(Split, u8, usize); 4] = [
        (Split::Pool, 0, POOL), (Split::Pool, 1, POOL),
        (Split::Pool, 2, POOL), (Split::Holdout, 0, HOLDOUT),
    ];
    type Row = [u32; 8];
    fn matrix(observation: &Observation) -> Vec<Row> {
        let mut rows: Vec<_> = observation.candidates.iter().map(|c| c.features.map(f32::to_bits)).collect();
        rows.sort_unstable();
        rows
    }

    #[test]
    fn acquisition_identity_and_feature_panels_are_new_and_disjoint() {
        let mut ids = BTreeSet::new();
        let mut matrices = BTreeSet::new();
        let mut prior_rows = BTreeSet::new();
        let mut prior = |obs: &Observation| {
            assert!(ids.insert(obs.id));
            matrices.insert(matrix(obs));
            prior_rows.extend(matrix(obs));
        };
        // Old observations only. Do not execute a prior holdout or reuse any
        // earlier scores/effects in generation, sampling or adaptation.
        for panel in [Panel::SourceTrain, Panel::SourceTest, Panel::TargetAdapt, Panel::TargetTest] {
            for case in super::super::fixtures::cases(panel) { prior(case.observation()); }
        }
        use super::super::progression_fixtures as p1;
        for domain in [p1::Domain::ResourceBoard, p1::Domain::QueueLab, p1::Domain::AgentWorkflow] {
            for (split, wave) in [(p1::Split::Train, 0), (p1::Split::Train, 1), (p1::Split::Train, 2),
                (p1::Split::Validation, 0), (p1::Split::Final, 0)] {
                for case in p1::cases(domain, split, wave).unwrap() { prior(case.observation()); }
            }
        }
        use super::super::selective_fixtures as p2;
        for domain in [p2::Domain::ResourceWorkshop, p2::Domain::DispatchQueue, p2::Domain::VerifiedWorkflow] {
            for (split, wave) in [(p2::Split::Train, 0), (p2::Split::Train, 1), (p2::Split::Train, 2),
                (p2::Split::Calibration, 0), (p2::Split::Validation, 0), (p2::Split::Final, 0)] {
                for case in p2::cases(domain, split, wave).unwrap() { prior(case.observation()); }
            }
        }
        use super::super::risk_fixtures as p3;
        for domain in [p3::Domain::StockBench, p3::Domain::DispatchBench, p3::Domain::ProofBench] {
            for (split, wave) in [(p3::Split::PairTrain, 0), (p3::Split::PairTrain, 1), (p3::Split::PairTrain, 2),
                (p3::Split::Calibration, 0), (p3::Split::Validation, 0), (p3::Split::Final, 0)] {
                for case in p3::cases(domain, split, wave).unwrap() { prior(case.observation()); }
            }
        }
        let older = ids.len();
        let mut seeds = BTreeSet::new();
        for domain in DOMAINS {
            for (split, wave, expected) in SPLITS {
                let first = cases(domain, split, wave).unwrap();
                let again = cases(domain, split, wave).unwrap();
                assert_eq!(first.len(), expected);
                let mut panel_rows = BTreeSet::new();
                for (ordinal, (a, b)) in first.iter().zip(&again).enumerate() {
                    let obs = a.observation();
                    assert!(ids.insert(obs.id));
                    assert!(seeds.insert(seed(domain, split, wave, ordinal)));
                    assert!(obs.id < (1u64 << 53));
                    assert_eq!(obs.id, case_id(domain, split, wave, ordinal));
                    assert_eq!(obs.panel.is_training(), split == Split::Pool);
                    assert_eq!(obs.panel, split.panel());
                    assert!(matrices.insert(matrix(obs)));
                    obs.validate().unwrap();
                    assert_eq!(serde_json::to_vec(obs).unwrap(), serde_json::to_vec(b.observation()).unwrap());
                    assert!((2..OPTIONS).contains(&obs.candidates.iter().filter(|c| c.legal).count()));
                    for row in matrix(obs) {
                        assert!(!prior_rows.contains(&row), "feature vector shared across panels");
                        panel_rows.insert(row);
                    }
                }
                prior_rows.extend(panel_rows);
            }
            assert!(cases(domain, Split::Pool, 3).is_err());
            assert!(cases(domain, Split::Pool, u8::MAX).is_err());
            assert!(cases(domain, Split::Holdout, 1).is_err());
            assert!(cases(domain, Split::Holdout, u8::MAX).is_err());
        }
        assert_eq!(ids.len() - older, 2560);
        assert_eq!(seeds.len(), 2560);
    }

    #[test]
    fn every_legal_acquisition_resets_and_holdout_never_trains() {
        for domain in DOMAINS {
            for (split, wave, _) in SPLITS {
                let mut seen = [false; 3];
                for case in cases(domain, split, wave).unwrap() {
                    assert!(case.execute(u8::MAX).is_err());
                    let mut common = None;
                    for candidate in &case.observation().candidates {
                        if !candidate.legal {
                            assert!(case.execute(candidate.id).is_err());
                            continue;
                        }
                        let first = case.execute(candidate.id).unwrap();
                        let repeated = case.execute(candidate.id).unwrap();
                        assert_eq!(first.chosen_id, candidate.id);
                        assert_eq!(serde_json::to_vec(&first).unwrap(), serde_json::to_vec(&repeated).unwrap());
                        let class = match first.witness {
                            Witness::Verified(outcome) => {
                                outcome.validate().unwrap();
                                assert_eq!(outcome.metrics[3] == 0.0, outcome.metrics[0] == 1.0);
                                0
                            }
                            Witness::Unknown => 1,
                            Witness::Interrupted => 2,
                        };
                        seen[class] = true;
                        if let Some(prior) = common { assert_eq!(class, prior); }
                        common = Some(class);
                        match split {
                            Split::Pool if class == 0 => assert!(first.training_sample().unwrap().is_some()),
                            Split::Pool => assert!(first.training_sample().unwrap().is_none()),
                            Split::Holdout => assert!(first.training_sample().is_err()),
                        }
                    }
                }
                assert!(seen.into_iter().all(|v| v));
            }
        }
    }

    const SIMPLE: Plan = Plan { slots: 1, rate: 2, charge: 1, setup: 0, robust: false, priority: true };
    const ROBUST: Plan = Plan { robust: true, ..SIMPLE };

    // Small hand-built counterexamples, independent from sampled panels.
    #[test]
    fn one_processed_component_is_not_a_joined_kit() {
        let assembly = Assembly { kits: vec![Kit { work: [1, 1] }], unavailable: [0, u32::MAX] };
        assert_eq!(assembly.run(SIMPLE, 0).unwrap(), [0.0, 1.0, fraction(1, BUDGET), 1.0]);
        assert_eq!(assembly.run(ROBUST, 0).unwrap(), [1.0, fraction(2, HORIZON), fraction(5, BUDGET), 0.0]);
    }

    #[test]
    fn rejected_reservation_returns_units_without_success() {
        let desk = Desk { orders: vec![Order { amount: 2, latency: 1, source_noise: 0, destination_noise: 0 }],
            rejection: u32::MAX };
        assert_eq!(desk.run(SIMPLE, 0).unwrap(), [0.0, 1.0, fraction(2 * HORIZON, BUDGET), 1.0]);
        assert_eq!(desk.run(ROBUST, 0).unwrap(), [1.0, fraction(2, HORIZON), fraction(5, BUDGET), 0.0]);
    }

    #[test]
    fn moved_units_with_stale_receipt_are_not_verified() {
        let desk = Desk { orders: vec![Order { amount: 2, latency: 1, source_noise: 1 << 1, destination_noise: 0 }],
            rejection: 0 };
        assert_eq!(desk.run(SIMPLE, 0).unwrap(), [0.0, fraction(2, HORIZON), fraction(3, BUDGET), 1.0]);
        assert_eq!(desk.run(ROBUST, 0).unwrap(), [1.0, fraction(3, HORIZON), fraction(6, BUDGET), 0.0]);
    }
}
