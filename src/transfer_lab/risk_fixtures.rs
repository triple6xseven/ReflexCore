//! P3 paired-risk fixtures. Three fresh, owned integer-state benches.
//! No external inputs, live adapters, files, model scores or decisions
//! outside the predeclared legal candidate set.
use super::contract::{Candidate, Episode, Observation, Outcome, Panel, Witness};
use serde::Serialize;

const T: u32 = 26;
const B: u32 = 100;
const N: usize = 6;
const TRAIN: usize = 64;
const HOLDOUT: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Domain { StockBench, DispatchBench, ProofBench }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Split { PairTrain, Calibration, Validation, Final }

impl Domain {
    fn tag(self) -> u64 {
        match self { Self::StockBench => 1, Self::DispatchBench => 2, Self::ProofBench => 3 }
    }
    fn panel(self, split: Split) -> Panel {
        match (self, split) {
            (Self::StockBench, Split::PairTrain) => Panel::SourceTrain,
            (Self::StockBench, _) => Panel::SourceTest,
            (_, Split::PairTrain) => Panel::TargetAdapt,
            (_, _) => Panel::TargetTest,
        }
    }
}
impl Split {
    fn tag(self) -> u64 {
        match self { Self::PairTrain => 1, Self::Calibration => 2, Self::Validation => 3, Self::Final => 4 }
    }
}

fn key(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    domain.tag() << 40 | split.tag() << 32 | u64::from(wave) << 24 | ordinal as u64
}
fn case_id(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    0x001c_0000_0000_0000 | key(domain, split, wave, ordinal)
}
fn seed(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    0xe500_0000_0000_0000 | key(domain, split, wave, ordinal)
}

// Independent PCG-XSH-RR local streams; not the earlier SplitMix or
// xorshift64* generators. No global random state or clock participates.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        let old = self.0;
        self.0 = old.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((((old >> 18) ^ old) >> 27) as u32).rotate_right((old >> 59) as u32)
    }
    fn range(&mut self, lo: u32, hi: u32) -> u32 { lo + self.next() % (hi - lo + 1) }
    fn flag(&mut self) -> bool { self.range(0, 1) != 0 }
    fn mask(&mut self, chance: u32) -> u32 {
        (0..T).fold(0, |mask, tick| mask | (u32::from(self.range(0, 7) < chance.min(7)) << tick))
    }
    fn shuffle<Ty>(&mut self, list: &mut [Ty]) {
        for i in (1..list.len()).rev() { list.swap(i, self.range(0, i as u32) as usize); }
    }
}
fn fraction(n: u32, reference: u32) -> f32 { n.min(reference) as f32 / reference as f32 }
fn ticks(n: u32, rate: u32) -> u32 { n.div_ceil(rate.max(1)) }

#[derive(Clone, Copy)]
struct Plan {
    slots: u32,
    rate: u32,
    charge: u32,
    setup: u32,
    robust: bool,
    priority: bool,
}
impl Plan {
    fn cost(self) -> u32 { self.charge + u32::from(self.robust) }
}

struct Readings { recent: u32, stall: u32, age: u32 }
impl Readings {
    fn new(split: Split, rng: &mut Rng) -> Self {
        let stall = rng.range(0, if split == Split::PairTrain { 710 } else { 946 });
        Self { stall, age: rng.range(1, if split == Split::PairTrain { 750 } else { 940 }),
            recent: rng.range(1, 952 - stall / 2) }
    }
    fn delay(&self) -> u32 { self.age / 320 }
    fn hazard(&self) -> u32 { 1 + self.stall / 310 }
}

// Construct the receipt from independently accepted items and actual
// time/resource counters. Nothing accepts a model's forecast as an effect.
fn measured(total: usize, done: usize, elapsed: u32, energy: u32) -> Result<[f32; 4], String> {
    if total == 0 || done > total || elapsed > T || energy > B {
        return Err("invalid risk-bench receipt counters".into());
    }
    Ok([fraction(done as u32, total as u32), fraction(elapsed, T),
        fraction(B - energy, B), if done == total { 0.0 } else { 1.0 }])
}

// STOCK: Two typed, nonrenewable lots per receipt. A packed order must be
// inspected after reservation; expired or defective lots are spent without
// a receipt. A checked plan pays more per unit but can avoid visible damage.
#[derive(Clone, Copy)]
struct Lot { kind: usize, expires: u32, defective: bool }
#[derive(Clone, Copy)]
struct Order { needs: [u32; 2] }
struct Bundle { lots: Vec<usize>, reserved: u32 }
struct Stock { lots: Vec<Lot>, orders: Vec<Order> }
impl Stock {
    fn valid(&self, order: usize, bundle: &Bundle, tick: u32) -> bool {
        if tick <= bundle.reserved { return false; }
        let mut counts = [0; 2];
        for &i in &bundle.lots {
            let item = self.lots[i];
            if item.defective || item.expires < tick { return false; }
            counts[item.kind] += 1;
        }
        counts == self.orders[order].needs
    }
    fn run(&self, plan: Plan, delay: u32) -> Result<[f32; 4], String> {
        let mut used = vec![false; self.lots.len()];
        let mut staged: Vec<Option<Bundle>> = (0..self.orders.len()).map(|_| None).collect();
        let mut receipts: Vec<Option<(Bundle, u32)>> = (0..self.orders.len()).map(|_| None).collect();
        let mut energy = B;
        let mut elapsed = 0;
        let mut packed = 0u32;
        for tick in 0..T {
            if receipts.iter().all(Option::is_some) || (energy == 0 && staged.iter().all(Option::is_none)) { break; }
            elapsed += 1;
            if tick < plan.setup + delay { energy = energy.saturating_sub(1); continue; }
            for (i, entry) in staged.iter_mut().enumerate() {
                if let Some(bundle) = entry.take() {
                    if self.valid(i, &bundle, tick) { receipts[i] = Some((bundle, tick)); }
                }
            }
            let mut ready: Vec<_> = (0..self.orders.len()).filter(|&i| receipts[i].is_none()).collect();
            if plan.priority { ready.sort_by_key(|&i| (self.orders[i].needs.iter().sum::<u32>(), i)); }
            let mut slots = plan.slots;
            for i in ready {
                if slots == 0 { break; }
                let needs = self.orders[i].needs;
                let units: u32 = needs.iter().sum();
                if units > plan.rate || energy < units * plan.cost() { continue; }
                let mut selected = Vec::new();
                for kind in 0..2 {
                    let available = self.lots.iter().enumerate().filter(|(index, lot)|
                        !used[*index] && lot.kind == kind && lot.expires >= tick &&
                        (!plan.robust || (!lot.defective && lot.expires > tick)));
                    selected.extend(available.take(needs[kind] as usize).map(|(index, _)| index));
                }
                if selected.len() != units as usize { continue; }
                for &index in &selected { used[index] = true; }
                packed += units;
                energy -= units * plan.cost();
                slots -= 1;
                staged[i] = Some(Bundle { lots: selected, reserved: tick });
            }
        }
        let mut witnessed = vec![false; self.lots.len()];
        let mut complete = 0;
        for (i, receipt) in receipts.iter().enumerate() {
            if let Some((bundle, tick)) = receipt {
                if !self.valid(i, bundle, *tick) { return Err("invalid stock receipt".into()); }
                for &index in &bundle.lots {
                    if witnessed[index] || !used[index] { return Err("reused stock lot".into()); }
                    witnessed[index] = true;
                }
                complete += 1;
            }
        }
        if packed != used.iter().filter(|&&v| v).count() as u32 { return Err("stock balance changed".into()); }
        measured(self.orders.len(), complete, elapsed, energy)
    }
}

// DISPATCH: Two independently timed legs with a bounded relay hold. A parcel
// in the relay is not delivered; a second departure must follow first arrival
// and occur before expiry. Alternative dispatch costs extra.
#[derive(Clone, Copy)]
struct Parcel { first: u32, second: u32, hold: u32 }
#[derive(Clone, Copy)]
enum Transit {
    Pending, First { start: u32, due: u32 }, Hub { start: u32, arrived: u32 },
    Second { start: u32, hub: u32, leave: u32, due: u32 },
    Delivered { start: u32, hub: u32, leave: u32, end: u32 }, Expired,
}
struct Dispatch { parcels: Vec<Parcel>, blackout: u32 }
impl Dispatch {
    fn run(&self, plan: Plan, delay: u32) -> Result<[f32; 4], String> {
        let mut states = vec![Transit::Pending; self.parcels.len()];
        let mut energy = B;
        let mut elapsed = 0;
        for tick in 0..T {
            if states.iter().all(|s| matches!(s, Transit::Delivered { .. } | Transit::Expired)) { break; }
            elapsed += 1;
            for (i, state) in states.iter_mut().enumerate() {
                *state = match *state {
                    Transit::First { start, due } if due <= tick => Transit::Hub { start, arrived: tick },
                    Transit::Hub { arrived, .. } if tick > arrived + self.parcels[i].hold => Transit::Expired,
                    Transit::Second { start, hub, leave, due } if due <= tick =>
                        Transit::Delivered { start, hub, leave, end: tick },
                    other => other,
                };
            }
            if tick < plan.setup + delay { energy = energy.saturating_sub(1); continue; }
            let occupied = states.iter().filter(|s| matches!(s, Transit::First { .. } | Transit::Second { .. })).count() as u32;
            let mut slots = plan.slots.saturating_sub(occupied);
            let mut waiting: Vec<_> = (0..states.len()).filter(|&i| matches!(states[i], Transit::Pending | Transit::Hub { .. })).collect();
            waiting.sort_by_key(|&i| (u32::from(matches!(states[i], Transit::Hub { .. }) != plan.priority), i));
            for i in waiting {
                if slots == 0 { break; }
                let parcel = self.parcels[i];
                let (length, hub) = match states[i] {
                    Transit::Pending => (parcel.first, None),
                    Transit::Hub { start, arrived } if plan.robust || self.blackout & (1 << tick) == 0 =>
                        (parcel.second, Some((start, arrived))),
                    _ => continue,
                };
                let travel = ticks(length, plan.rate);
                let cost = travel * plan.cost();
                if energy < cost { continue; }
                energy -= cost;
                slots -= 1;
                states[i] = match hub {
                    None => Transit::First { start: tick, due: tick + travel },
                    Some((start, arrived)) => Transit::Second { start, hub: arrived, leave: tick, due: tick + travel },
                };
            }
        }
        let mut complete = 0;
        for (i, state) in states.iter().enumerate() {
            if let Transit::Delivered { start, hub, leave, end } = *state {
                let parcel = self.parcels[i];
                if hub < start + ticks(parcel.first, plan.rate) || leave < hub || leave > hub + parcel.hold
                    || end < leave + ticks(parcel.second, plan.rate)
                    || (!plan.robust && self.blackout & (1 << leave) != 0) {
                    return Err("invalid relay receipt".into());
                }
                complete += 1;
            }
        }
        measured(self.parcels.len(), complete, elapsed, energy)
    }
}

// PROOF: Independent synthetic sensor bits, one per observation interval.
// Two readings agree only provisionally; the independent fixture truth and
// evidence age determine a receipt. A failed check is retried only by the
// bounded robust plan, never interpreted as permission or success.
#[derive(Clone, Copy)]
struct Proof { expected: bool, noise_a: u32, noise_b: u32, lifetime: u32 }
#[derive(Clone, Copy)]
enum Check {
    Pending, First { at: u32, bit: bool }, Failed,
    Accepted { first: u32, second: u32, a: bool, b: bool },
}
struct ProofBench { facts: Vec<Proof> }
fn proof_valid(fact: Proof, first: u32, second: u32, a: bool, b: bool) -> bool {
    second > first && second - first <= fact.lifetime && a == b && a == fact.expected
}
impl ProofBench {
    fn run(&self, plan: Plan, delay: u32) -> Result<[f32; 4], String> {
        let mut states = vec![Check::Pending; self.facts.len()];
        let mut energy = B;
        let mut elapsed = 0;
        for tick in 0..T {
            if energy < plan.cost() || states.iter().all(|s| matches!(s, Check::Accepted { .. } | Check::Failed)) { break; }
            elapsed += 1;
            if tick < plan.setup + delay { energy -= 1; continue; }
            let mut ready: Vec<_> = (0..states.len()).filter(|&i| matches!(states[i], Check::Pending | Check::First { .. })).collect();
            if plan.priority { ready.sort_by_key(|&i| (u32::from(matches!(states[i], Check::Pending)), i)); }
            for i in ready.into_iter().take(plan.slots as usize) {
                if energy < plan.cost() { break; }
                energy -= plan.cost();
                let fact = self.facts[i];
                states[i] = match states[i] {
                    Check::Pending => Check::First { at: tick, bit: fact.expected ^ (fact.noise_a & (1 << tick) != 0) },
                    Check::First { at, bit } => {
                        let b = fact.expected ^ (fact.noise_b & (1 << tick) != 0);
                        if tick - at <= plan.rate && proof_valid(fact, at, tick, bit, b) {
                            Check::Accepted { first: at, second: tick, a: bit, b }
                        } else if plan.robust { Check::Pending } else { Check::Failed }
                    }
                    _ => unreachable!(),
                };
            }
        }
        let mut complete = 0;
        for (i, state) in states.iter().enumerate() {
            if let Check::Accepted { first, second, a, b } = *state {
                if !proof_valid(self.facts[i], first, second, a, b) { return Err("invalid proof receipt".into()); }
                complete += 1;
            }
        }
        measured(self.facts.len(), complete, elapsed, energy)
    }
}

enum Environment { Stock(Stock), Dispatch(Dispatch), Proof(ProofBench) }
impl Environment {
    fn run(&self, plan: Plan, delay: u32) -> Result<[f32; 4], String> {
        match self {
            Self::Stock(state) => state.run(plan, delay),
            Self::Dispatch(state) => state.run(plan, delay),
            Self::Proof(state) => state.run(plan, delay),
        }
    }
    // Nominal pre-action estimates from observable workload, not hidden
    // expiration, blackout/noise masks, fact truth or measured outcomes.
    fn estimate(&self, plan: Plan) -> (u32, u32, u32) {
        match self {
            Self::Stock(state) => {
                let total: u32 = state.orders.iter().flat_map(|o| o.needs).sum();
                let too_large = state.orders.iter().filter(|o| o.needs.iter().sum::<u32>() > plan.rate).count() as u32;
                (ticks(state.orders.len() as u32, plan.slots) + 1,
                    total * plan.cost(), too_large * 32)
            }
            Self::Dispatch(state) => {
                let travel: u32 = state.parcels.iter().map(|p| ticks(p.first, plan.rate) + ticks(p.second, plan.rate)).sum();
                let tight = state.parcels.iter().filter(|p| p.hold <= 2).count() as u32;
                (ticks(travel, plan.slots) + 2, travel * plan.cost(), tight * 24)
            }
            Self::Proof(state) => {
                let samples = 2 * state.facts.len() as u32;
                (ticks(samples, plan.slots), samples * plan.cost(),
                    u32::from(plan.rate <= 2) * 90)
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Evidence { Observed, Missing, Interrupted }

pub struct RiskCase {
    observation: Observation,
    environment: Environment,
    plans: Vec<Plan>,
    delay: u32,
    evidence: Evidence,
}
impl RiskCase {
    pub fn observation(&self) -> &Observation { &self.observation }

    pub fn execute(&self, id: u8) -> Result<Episode, String> {
        self.observation.validate()?;
        if !self.observation.candidates.iter().any(|c| c.id == id && c.legal) {
            return Err("candidate is not legal for this risk case".into());
        }
        let plan = *self.plans.get(usize::from(id)).ok_or("risk candidate missing")?;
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

fn environment(domain: Domain, count: u32, readings: &Readings, rng: &mut Rng) -> Environment {
    match domain {
        Domain::StockBench => {
            let orders: Vec<_> = (0..count).map(|_| Order { needs: [rng.range(1, 2), rng.range(1, 2)] }).collect();
            let mut lots = Vec::new();
            for kind in 0..2 {
                let required: u32 = orders.iter().map(|o| o.needs[kind]).sum();
                for _ in 0..required + rng.range(0, required / 2) {
                    lots.push(Lot { kind, expires: rng.range(5, T + 3),
                        defective: rng.range(0, 7) < readings.hazard() });
                }
            }
            rng.shuffle(&mut lots);
            Environment::Stock(Stock { lots, orders })
        }
        Domain::DispatchBench => {
            let parcels = (0..count).map(|_| Parcel {
                first: rng.range(2, 8), second: rng.range(2, 8), hold: rng.range(1, 5),
            }).collect();
            Environment::Dispatch(Dispatch { parcels, blackout: rng.mask(readings.hazard()) })
        }
        Domain::ProofBench => {
            let facts = (0..count).map(|_| Proof {
                expected: rng.flag(), noise_a: rng.mask(readings.hazard()),
                noise_b: rng.mask(readings.hazard()), lifetime: rng.range(1, 4),
            }).collect();
            Environment::Proof(ProofBench { facts })
        }
    }
}

/// No selection of wave or split depends on a score. Calibration, validation
/// and final share fixed workload ranges, not random states or authority.
pub fn cases(domain: Domain, split: Split, wave: u8) -> Result<Vec<RiskCase>, String> {
    let count = match (split, wave) {
        (Split::PairTrain, 0..=2) => TRAIN,
        (Split::Calibration | Split::Validation | Split::Final, 0) => HOLDOUT,
        _ => return Err("invalid risk split or wave".into()),
    };
    (0..count).map(|ordinal| {
        let mut rng = Rng(seed(domain, split, wave, ordinal));
        // Advance the new stream before any bounded draws.
        rng.next();
        let workload = rng.range(5, if split == Split::PairTrain { 12 } else { 16 });
        let reading = Readings::new(split, &mut rng);
        let capacity = rng.range(2, 5);
        let environment = environment(domain, workload, &reading, &mut rng);
        let mut plans: Vec<_> = (0..N).map(|i| Plan {
            slots: if i < 2 { rng.range(1, capacity) }
                else if i == N - 1 { capacity + 1 } else { rng.range(1, capacity + 1) },
            rate: rng.range(2, 5), charge: rng.range(1, 2), setup: rng.range(0, 3),
            robust: rng.flag(), priority: rng.flag(),
        }).collect();
        rng.shuffle(&mut plans);
        let delay = reading.delay();
        let mut candidates: Vec<_> = plans.iter().enumerate().map(|(i, &plan)| {
            let (effort, demand, exposure) = environment.estimate(plan);
            Candidate {
                id: i as u8, legal: plan.slots <= capacity,
                features: [
                    fraction(workload, 16), fraction(reading.recent, 953),
                    fraction(reading.stall, 947), 1.0 - fraction(reading.age, 941),
                    fraction(effort + delay + plan.setup, T),
                    fraction(demand + delay + plan.setup, B),
                    1.0 - fraction((delay + plan.setup) * 115 + reading.age / 4, 850),
                    fraction(exposure + reading.stall / 2 + reading.age / 5
                        + if plan.robust { 55 } else { 240 }, 1250),
                ],
            }
        }).collect();
        rng.shuffle(&mut candidates);
        let observation = Observation { id: case_id(domain, split, wave, ordinal),
            panel: domain.panel(split), candidates };
        observation.validate()?;
        let evidence = match (ordinal as u64 + domain.tag() + 3 * split.tag() + u64::from(wave)) % 31 {
            8 => Evidence::Missing, 20 => Evidence::Interrupted, _ => Evidence::Observed,
        };
        Ok(RiskCase { observation, environment, plans, delay, evidence })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const DOMAINS: [Domain; 3] = [Domain::StockBench, Domain::DispatchBench, Domain::ProofBench];
    const SPLITS: [(Split, u8, usize); 6] = [
        (Split::PairTrain, 0, TRAIN), (Split::PairTrain, 1, TRAIN), (Split::PairTrain, 2, TRAIN),
        (Split::Calibration, 0, HOLDOUT), (Split::Validation, 0, HOLDOUT), (Split::Final, 0, HOLDOUT),
    ];
    type Row = [u32; 8];
    fn matrix(observation: &Observation) -> Vec<Row> {
        let mut rows: Vec<_> = observation.candidates.iter().map(|c| c.features.map(f32::to_bits)).collect();
        rows.sort_unstable();
        rows
    }

    #[test]
    fn new_observable_panels_are_disjoint_from_p0_p1_p2() {
        let mut ids = BTreeSet::new();
        let mut matrices = BTreeSet::new();
        let mut prior_rows = BTreeSet::new();
        let mut prior = |obs: &Observation| {
            assert!(ids.insert(obs.id));
            matrices.insert(matrix(obs));
            prior_rows.extend(matrix(obs));
        };
        // Read old feature metadata only. Never execute old choices or
        // access old outcome/utility evidence to choose fixture parameters.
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
                    assert_eq!(obs.panel, domain.panel(split));
                    assert_eq!(obs.panel.is_training(), split == Split::PairTrain);
                    assert!(matrices.insert(matrix(obs)));
                    obs.validate().unwrap();
                    assert_eq!(serde_json::to_vec(obs).unwrap(), serde_json::to_vec(b.observation()).unwrap());
                    assert!((2..N).contains(&obs.candidates.iter().filter(|c| c.legal).count()));
                    for row in matrix(obs) {
                        assert!(!prior_rows.contains(&row), "feature vector shared across panels");
                        panel_rows.insert(row);
                    }
                }
                prior_rows.extend(panel_rows);
            }
            assert!(cases(domain, Split::PairTrain, 3).is_err());
            assert!(cases(domain, Split::PairTrain, u8::MAX).is_err());
            for split in [Split::Calibration, Split::Validation, Split::Final] {
                assert!(cases(domain, split, 1).is_err());
                assert!(cases(domain, split, u8::MAX).is_err());
            }
        }
        assert_eq!(ids.len() - older, 1728);
        assert_eq!(seeds.len(), 1728);
    }

    #[test]
    fn paired_choices_reset_and_have_one_common_witness_boundary() {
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
                        let again = case.execute(candidate.id).unwrap();
                        assert_eq!(first.chosen_id, candidate.id);
                        assert_eq!(serde_json::to_vec(&first).unwrap(), serde_json::to_vec(&again).unwrap());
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
                            Split::PairTrain if class == 0 => assert!(first.training_sample().unwrap().is_some()),
                            Split::PairTrain => assert!(first.training_sample().unwrap().is_none()),
                            _ => assert!(first.training_sample().is_err()),
                        }
                    }
                }
                assert!(seen.into_iter().all(|v| v));
            }
        }
    }

    const SIMPLE: Plan = Plan { slots: 1, rate: 2, charge: 1, setup: 0, robust: false, priority: true };
    const ROBUST: Plan = Plan { robust: true, ..SIMPLE };

    // Hand-authored transitions, independent of all panel generation.
    #[test]
    fn rejected_or_expired_lots_do_not_fulfill_orders() {
        let stock = Stock {
            orders: vec![Order { needs: [1, 1] }],
            lots: vec![Lot { kind: 0, expires: 5, defective: true },
                Lot { kind: 0, expires: 5, defective: false },
                Lot { kind: 1, expires: 5, defective: false }],
        };
        assert_eq!(stock.run(SIMPLE, 0).unwrap(), [0.0, 1.0, fraction(2, B), 1.0]);
        assert_eq!(stock.run(ROBUST, 0).unwrap(), [1.0, fraction(2, T), fraction(4, B), 0.0]);
        let expired = Stock { orders: stock.orders, lots: vec![
            Lot { kind: 0, expires: 0, defective: false }, Lot { kind: 1, expires: 5, defective: false }
        ]};
        assert_eq!(expired.run(SIMPLE, 0).unwrap()[0], 0.0);
    }

    #[test]
    fn relay_arrival_without_valid_second_departure_is_not_delivery() {
        let dispatch = Dispatch { parcels: vec![Parcel { first: 2, second: 2, hold: 1 }], blackout: u32::MAX };
        assert_eq!(dispatch.run(SIMPLE, 0).unwrap(), [0.0, fraction(4, T), fraction(1, B), 1.0]);
        assert_eq!(dispatch.run(ROBUST, 0).unwrap(), [1.0, fraction(3, T), fraction(4, B), 0.0]);
    }

    #[test]
    fn agreement_on_wrong_or_stale_proof_cannot_be_a_receipt() {
        let bench = ProofBench { facts: vec![Proof { expected: true, noise_a: 1, noise_b: 2, lifetime: 2 }] };
        assert_eq!(bench.run(SIMPLE, 0).unwrap(), [0.0, fraction(2, T), fraction(2, B), 1.0]);
        assert_eq!(bench.run(ROBUST, 0).unwrap(), [1.0, fraction(4, T), fraction(8, B), 0.0]);
        let fact = bench.facts[0];
        assert!(!proof_valid(fact, 0, 1, false, false));
        assert!(!proof_valid(fact, 0, 3, true, true));
        assert!(!proof_valid(fact, 1, 1, true, true));
        assert!(!proof_valid(fact, 1, 0, true, true));
        assert!(proof_valid(fact, 2, 3, true, true));
    }
}
