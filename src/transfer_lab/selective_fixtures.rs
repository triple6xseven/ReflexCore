//! P2 synthetic selective-transfer fixtures. The isolated integer transitions
//! consume local candidate IDs only, never model scores, external state,
//! files, live adapters, or actual agent actions.
use super::contract::{Candidate, Episode, Observation, Outcome, Panel, Witness};
use serde::Serialize;

const HORIZON: u32 = 24;
const ENERGY: u32 = 96;
const OPTIONS: usize = 6;
const TRAIN: usize = 64;
const HOLDOUT: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Domain {
    ResourceWorkshop,
    DispatchQueue,
    VerifiedWorkflow,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Split {
    Train,
    Calibration,
    Validation,
    Final,
}

impl Domain {
    fn tag(self) -> u64 {
        match self {
            Self::ResourceWorkshop => 1,
            Self::DispatchQueue => 2,
            Self::VerifiedWorkflow => 3,
        }
    }

    fn panel(self, split: Split) -> Panel {
        match (self, split) {
            (Self::ResourceWorkshop, Split::Train) => Panel::SourceTrain,
            (Self::ResourceWorkshop, _) => Panel::SourceTest,
            (_, Split::Train) => Panel::TargetAdapt,
            (_, _) => Panel::TargetTest,
        }
    }
}

impl Split {
    fn tag(self) -> u64 {
        match self {
            Self::Train => 1,
            Self::Calibration => 2,
            Self::Validation => 3,
            Self::Final => 4,
        }
    }
}

#[derive(Clone, Copy)]
enum Evidence { Observed, Missing, Interrupted }

enum State {
    Workshop(Workshop),
    Dispatch(Dispatch),
    Workflow(Workflow),
}

pub struct SelectiveCase {
    observation: Observation,
    state: State,
    evidence: Evidence,
}

impl SelectiveCase {
    pub fn observation(&self) -> &Observation {
        &self.observation
    }

    /// Repeat from the original abstract state. Legality is fixed before the
    /// choice; an unavailable witness never supplies a training target.
    pub fn execute(&self, id: u8) -> Result<Episode, String> {
        self.observation.validate()?;
        if !self.observation.candidates.iter().any(|c| c.id == id && c.legal) {
            return Err("candidate is not legal for this selective case".into());
        }
        let witness = match self.evidence {
            Evidence::Interrupted => Witness::Interrupted,
            availability => {
                let metrics = match &self.state {
                    State::Workshop(state) => state.run(id)?,
                    State::Dispatch(state) => state.run(id)?,
                    State::Workflow(state) => state.run(id)?,
                };
                let outcome = Outcome { metrics };
                outcome.validate()?;
                match availability {
                    Evidence::Observed => Witness::Verified(outcome),
                    Evidence::Missing => Witness::Unknown,
                    Evidence::Interrupted => unreachable!(),
                }
            }
        };
        Ok(Episode {
            observation: self.observation.clone(),
            chosen_id: id,
            witness,
        })
    }
}

// Separate from both P0 and P1, including the 0x0010... P1 case IDs.
// P2 numeric IDs stay below 2^53 for exact JSON clients.
fn key(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    domain.tag() << 40 | split.tag() << 32 | u64::from(wave) << 24 | ordinal as u64
}
fn case_id(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    0x0018_0000_0000_0000 | key(domain, split, wave, ordinal)
}
fn seed(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    0xc300_0000_0000_0000 | key(domain, split, wave, ordinal)
}

// Separate xorshift64* generator with a mixed nonzero case seed rather than
// the SplitMix sequence used to draw P0 and P1 transitions.
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        let mut value = seed ^ 0xa076_1d64_78bd_642f;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Self((value ^ (value >> 31)).max(1))
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % u64::from(hi - lo + 1)) as u32
    }
    fn flag(&mut self) -> bool { self.range(0, 1) != 0 }
    fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() {
            values.swap(i, self.range(0, i as u32) as usize);
        }
    }
    fn disruptions(&mut self, chance: u32) -> u32 {
        (0..HORIZON).fold(0, |mask, tick| {
            mask | (u32::from(self.range(0, 7) < chance.min(7)) << tick)
        })
    }
}

fn fraction(value: u32, max: u32) -> f32 { value.min(max) as f32 / max as f32 }
fn ticks(work: u32, rate: u32) -> u32 { work.div_ceil(rate.max(1)) }

/// Fine-resolution pre-action telemetry uses genuine synthetic measurement
/// windows (recent productive intervals, stalled intervals, sample age).
/// These are neither identifiers nor hidden labels. Age contributes to
/// setup delay and stalls to the environment's future disruption process.
struct Telemetry {
    remaining: u32,
    scale: u32,
    recent: u32,
    stall: u32,
    age: u32,
}

impl Telemetry {
    fn new(remaining: u32, scale: u32, split: Split, rng: &mut Rng) -> Self {
        let stall = rng.range(0, if split == Split::Train { 735 } else { 991 });
        Self {
            remaining, scale, stall,
            recent: rng.range(1, 983 - stall / 2),
            age: rng.range(1, if split == Split::Train { 795 } else { 996 }),
        }
    }
    fn delay(&self) -> u32 { self.age / 350 }
    fn volatility(&self) -> u32 { 1 + self.stall / 300 }
    fn candidate(&self, id: u8, legal: bool, estimate: Estimate) -> Candidate {
        Candidate {
            id, legal,
            features: [
                fraction(self.remaining, self.scale),
                fraction(self.recent, 983),
                fraction(self.stall, 991),
                1.0 - fraction(self.age, 997),
                fraction(estimate.effort, HORIZON),
                fraction(estimate.demand, ENERGY),
                // Readiness is an estimate of immediately usable capacity
                // after the observed preparation delay.
                1.0 - fraction((estimate.setup + self.delay()) * 100 + self.age / 4, 800),
                // Higher volatility/exposure increases pre-action uncertainty.
                fraction(estimate.exposure + self.stall / 2 + self.age / 5, 1200),
            ],
        }
    }
}

struct Estimate {
    effort: u32,
    demand: u32,
    setup: u32,
    exposure: u32,
}

fn capacity(rng: &mut Rng, ordinal: usize, available: u32) -> u32 {
    if ordinal <= 1 { rng.range(1, available) }
    else if ordinal == OPTIONS - 1 { available + 1 }
    else { rng.range(1, available + 1) }
}

fn assemble<P>(
    observed: &Telemetry, mut choices: Vec<(P, bool, Estimate)>, rng: &mut Rng,
) -> (Vec<P>, Vec<Candidate>) {
    rng.shuffle(&mut choices);
    let mut plans = Vec::with_capacity(OPTIONS);
    let mut candidates = Vec::with_capacity(OPTIONS);
    for (i, (plan, legal, estimate)) in choices.into_iter().enumerate() {
        plans.push(plan);
        candidates.push(observed.candidate(i as u8, legal, estimate));
    }
    rng.shuffle(&mut candidates);
    (plans, candidates)
}

// An independent receipt from actual counters, not from preparation,
// dispatch, a staged record, estimates, or a proposed action.
fn measured(initial: u32, accepted: u32, elapsed: u32, energy: u32) -> Result<[f32; 4], String> {
    if initial == 0 || accepted > initial || elapsed > HORIZON || energy > ENERGY {
        return Err("invalid selective readback".into());
    }
    Ok([
        fraction(accepted, initial), fraction(elapsed, HORIZON),
        fraction(ENERGY - energy, ENERGY), if accepted == initial { 0.0 } else { 1.0 },
    ])
}

// The workshop uses two nonrenewable input inventories, cooling positions,
// and delayed quality checks. A rejected item consumes its original inputs;
// retry only occurs if independent inventory remains.
#[derive(Clone, Copy)]
struct WorkshopPlan {
    batch: u32,
    cool: u32,
    inspect: u32,
    charge: u32,
    setup: u32,
    insulated: bool,
}
struct Item {
    due: u32,
    defective: bool,
}
struct Workshop {
    orders: u32,
    part_a: u32,
    part_b: u32,
    recipe_a: u32,
    recipe_b: u32,
    positions: u32,
    heat: u32,
    delay: u32,
    plans: Vec<WorkshopPlan>,
}
impl Workshop {
    fn run(&self, id: u8) -> Result<[f32; 4], String> {
        let plan = self.plans.get(usize::from(id)).ok_or("unknown workshop plan")?;
        let (mut a, mut b) = (self.part_a, self.part_b);
        let mut outstanding = self.orders;
        let mut accepted: Vec<(Item, u32)> = Vec::new();
        let mut rejected = 0u32;
        let mut staged: Vec<Item> = Vec::new();
        let mut energy = ENERGY;
        let mut elapsed = 0;
        for tick in 0..HORIZON {
            if (outstanding == 0 && staged.is_empty()) || energy == 0 { break; }
            elapsed += 1;
            if tick < plan.setup + self.delay {
                energy -= 1;
                continue;
            }

            // Inspect only items whose cooling deadline has been reached.
            // Independent quality state determines acceptance or rejection.
            let mut inspections = 0;
            let mut i = 0;
            while i < staged.len() && inspections < plan.inspect && energy > 0 {
                if staged[i].due > tick { i += 1; continue; }
                let item = staged.remove(i);
                energy -= 1;
                inspections += 1;
                if item.defective {
                    rejected += 1;
                    outstanding += 1;
                } else {
                    accepted.push((item, tick));
                }
            }

            let build = outstanding.min(plan.batch)
                .min(self.positions.saturating_sub(staged.len() as u32))
                .min(a / self.recipe_a).min(b / self.recipe_b).min(energy / plan.charge);
            a -= build * self.recipe_a;
            b -= build * self.recipe_b;
            energy -= build * plan.charge;
            outstanding -= build;
            for _ in 0..build {
                staged.push(Item {
                    due: tick + plan.cool + 1,
                    defective: !plan.insulated && self.heat & (1 << tick) != 0,
                });
            }
            if staged.is_empty() && (a < self.recipe_a || b < self.recipe_b || energy < plan.charge) {
                break;
            }
        }
        let complete = accepted.len() as u32;
        let assembled = complete + rejected + staged.len() as u32;
        if outstanding + staged.len() as u32 + complete != self.orders
            || self.part_a - a != assembled * self.recipe_a
            || self.part_b - b != assembled * self.recipe_b
            || accepted.iter().any(|(item, tick)| item.defective || item.due > *tick)
        {
            return Err("workshop input/receipt conservation failed".into());
        }
        measured(self.orders, complete, elapsed, energy)
    }
}

fn workshop(split: Split, rng: &mut Rng) -> (State, Vec<Candidate>) {
    let orders = rng.range(8, if split == Split::Train { 15 } else { 18 });
    let recipe_a = rng.range(1, 3);
    let recipe_b = rng.range(1, 3);
    // Initial stock covers a varying number of retries rather than promising
    // infinite recovery when a batch fails an actual quality check.
    let part_a = recipe_a * (orders + rng.range(0, orders / 2));
    let part_b = recipe_b * (orders + rng.range(0, orders / 2));
    let width = rng.range(2, 5);
    let positions = rng.range(width, width + 5);
    let observed = Telemetry::new(orders, 18, split, rng);
    let heat = rng.disruptions(observed.volatility());
    let delay = observed.delay();
    let choices = (0..OPTIONS).map(|i| {
        let insulated = rng.flag();
        let plan = WorkshopPlan {
            batch: capacity(rng, i, width), cool: rng.range(0, 3),
            inspect: rng.range(1, 4), charge: rng.range(1, 2) + u32::from(insulated),
            setup: rng.range(0, 3), insulated,
        };
        let build = ticks(orders, plan.batch.min(positions));
        let inspection = ticks(orders, plan.inspect);
        (plan, plan.batch <= width, Estimate {
            effort: build.max(inspection) + plan.cool + plan.setup + delay + 1,
            demand: orders * (plan.charge + 1) + plan.setup + delay,
            setup: plan.setup,
            exposure: if insulated { 70 } else { 270 + observed.stall / 3 },
        })
    }).collect();
    let (plans, candidates) = assemble(&observed, choices, rng);
    (State::Workshop(Workshop {
        orders, part_a, part_b, recipe_a, recipe_b, positions, heat, delay, plans,
    }), candidates)
}

// A bounded abstract dispatch queue. Departure is not delivery; each parcel
// has a ready/deadline interval and arrival must occur before expiry, with
// dock availability checked independently. In-flight slots remain reserved.
#[derive(Clone, Copy)]
struct Parcel {
    ready: u32,
    deadline: u32,
    distance: u32,
    mass: u32,
}
#[derive(Clone, Copy)]
enum ParcelState {
    Waiting,
    InFlight { departed: u32, due: u32 },
    Accepted { departed: u32, arrived: u32 },
    Expired,
}
#[derive(Clone, Copy)]
struct DispatchPlan {
    slots: u32,
    speed: u32,
    charge: u32,
    setup: u32,
    priority: bool,
    alternate_dock: bool,
}
struct Dispatch {
    parcels: Vec<Parcel>,
    dock_closed: u32,
    delay: u32,
    plans: Vec<DispatchPlan>,
}
impl Dispatch {
    fn run(&self, id: u8) -> Result<[f32; 4], String> {
        let plan = self.plans.get(usize::from(id)).ok_or("unknown dispatch plan")?;
        let mut states = vec![ParcelState::Waiting; self.parcels.len()];
        let mut energy = ENERGY;
        let mut elapsed = 0;
        for tick in 0..HORIZON {
            if states.iter().all(|s| matches!(s, ParcelState::Accepted { .. } | ParcelState::Expired)) { break; }
            elapsed += 1;

            for (i, state) in states.iter_mut().enumerate() {
                let parcel = self.parcels[i];
                match *state {
                    ParcelState::Waiting | ParcelState::InFlight { .. } if tick > parcel.deadline => {
                        *state = ParcelState::Expired;
                    }
                    ParcelState::InFlight { departed, due } if due <= tick => {
                        if self.dock_closed & (1 << tick) == 0 || plan.alternate_dock {
                            *state = ParcelState::Accepted { departed, arrived: tick };
                        }
                    }
                    _ => {}
                }
            }
            if tick < plan.setup + self.delay {
                energy = energy.saturating_sub(1);
                continue;
            }
            let occupied = states.iter().filter(|s| matches!(s, ParcelState::InFlight { .. })).count() as u32;
            let mut waiting: Vec<_> = (0..states.len()).filter(|&i|
                matches!(states[i], ParcelState::Waiting) && self.parcels[i].ready <= tick).collect();
            if plan.priority {
                waiting.sort_by_key(|&i| (self.parcels[i].deadline, i));
            } else {
                waiting.sort_by_key(|&i| (self.parcels[i].distance, i));
            }
            let mut slots = plan.slots.saturating_sub(occupied);
            for i in waiting {
                if slots == 0 { break; }
                let parcel = self.parcels[i];
                let charge = plan.charge + parcel.mass;
                if energy < charge { continue; }
                energy -= charge;
                slots -= 1;
                let travel = ticks(parcel.distance, plan.speed);
                states[i] = ParcelState::InFlight { departed: tick, due: tick + travel.max(1) };
            }
        }
        if self.parcels.iter().zip(&states).any(|(parcel, state)| match *state {
            ParcelState::Accepted { departed, arrived } => departed < parcel.ready
                || arrived < departed + ticks(parcel.distance, plan.speed).max(1)
                || arrived > parcel.deadline
                || (!plan.alternate_dock && self.dock_closed & (1 << arrived) != 0),
            _ => false,
        }) {
            return Err("dispatch accepted an invalid delivery window".into());
        }
        let accepted = states.iter().filter(|s| matches!(s, ParcelState::Accepted { .. })).count() as u32;
        measured(self.parcels.len() as u32, accepted, elapsed, energy)
    }
}

fn dispatch(split: Split, rng: &mut Rng) -> (State, Vec<Candidate>) {
    let count = rng.range(8, if split == Split::Train { 15 } else { 18 });
    let parcels: Vec<_> = (0..count).map(|_| {
        let ready = rng.range(0, 5);
        Parcel { ready, deadline: ready + rng.range(5, 17), distance: rng.range(2, 9), mass: rng.range(1, 3) }
    }).collect();
    let limit = rng.range(2, 5);
    let observed = Telemetry::new(count, 18, split, rng);
    let dock_closed = rng.disruptions(observed.volatility());
    let delay = observed.delay();
    let choices = (0..OPTIONS).map(|i| {
        let alternate_dock = rng.flag();
        let plan = DispatchPlan {
            slots: capacity(rng, i, limit), speed: rng.range(1, 4),
            charge: rng.range(1, 3) + u32::from(alternate_dock),
            setup: rng.range(0, 3), priority: rng.flag(), alternate_dock,
        };
        let travel: u32 = parcels.iter().map(|p| ticks(p.distance, plan.speed)).sum();
        let demand: u32 = parcels.iter().map(|p| p.mass + plan.charge).sum();
        let tight = parcels.iter().filter(|p| ticks(p.distance, plan.speed) + plan.setup + delay
            > p.deadline - p.ready).count() as u32;
        (plan, plan.slots <= limit, Estimate {
            effort: ticks(travel, plan.slots) + plan.setup + delay + 2,
            demand: demand + plan.setup + delay,
            setup: plan.setup,
            exposure: tight * 23 + if alternate_dock { 65 } else { 210 + observed.stall / 4 },
        })
    }).collect();
    let (plans, candidates) = assemble(&observed, choices, rng);
    (State::Dispatch(Dispatch { parcels, dock_closed, delay, plans }), candidates)
}

// A staged record captures a changing source version, then awaits a separate
// audit. Neither stage nor an expired/replaced evidence packet is success.
#[derive(Clone, Copy)]
struct Record {
    complexity: u32,
    period: u32,
    phase: u32,
    ttl: u32,
}
impl Record {
    fn version(self, tick: u32) -> u32 { (tick + self.phase) / self.period }
}
#[derive(Clone, Copy)]
struct Prepared {
    version: u32,
    tick: u32,
    due: u32,
}
fn current(record: Record, staged: Prepared, tick: u32) -> bool {
    tick >= staged.tick && staged.version == record.version(tick) && tick - staged.tick <= record.ttl
}
#[derive(Clone, Copy)]
struct WorkflowPlan {
    buffer: u32,
    prepare: u32,
    audit: u32,
    audit_delay: u32,
    charge: u32,
    setup: u32,
    refresh: bool,
}
struct Workflow {
    records: Vec<Record>,
    audit_closed: u32,
    delay: u32,
    plans: Vec<WorkflowPlan>,
}
impl Workflow {
    fn run(&self, id: u8) -> Result<[f32; 4], String> {
        let plan = self.plans.get(usize::from(id)).ok_or("unknown workflow plan")?;
        let mut staged: Vec<Option<Prepared>> = vec![None; self.records.len()];
        let mut accepted: Vec<Option<(Prepared, u32)>> = vec![None; self.records.len()];
        let mut energy = ENERGY;
        let mut elapsed = 0;

        for tick in 0..HORIZON {
            if accepted.iter().all(Option::is_some) || energy == 0 { break; }
            elapsed += 1;
            if tick < plan.setup + self.delay {
                energy -= 1;
                continue;
            }
            if self.audit_closed & (1 << tick) == 0 {
                let mut audits = plan.audit;
                for (i, entry) in staged.iter_mut().enumerate() {
                    if audits == 0 || energy == 0 { break; }
                    if let Some(item) = *entry {
                        if item.due > tick { continue; }
                        audits -= 1;
                        energy -= 1;
                        // An audit verifies the exact current version and
                        // lifetime; a mismatch discards the stage, not the job.
                        if current(self.records[i], item, tick) { accepted[i] = Some((item, tick)); }
                        *entry = None;
                    }
                }
            }
            if plan.refresh {
                for (i, entry) in staged.iter_mut().enumerate() {
                    if energy == 0 { break; }
                    if entry.is_some_and(|item| !current(self.records[i], item, tick)) {
                        energy -= 1;
                        *entry = None;
                    }
                }
            }
            let occupied = staged.iter().filter(|s| s.is_some()).count() as u32;
            let mut slots = plan.buffer.saturating_sub(occupied).min(plan.prepare);
            for (i, entry) in staged.iter_mut().enumerate() {
                if slots == 0 { break; }
                if accepted[i].is_some() || entry.is_some() { continue; }
                let record = self.records[i];
                let charge = plan.charge * record.complexity;
                if energy < charge { continue; }
                energy -= charge;
                slots -= 1;
                *entry = Some(Prepared {
                    version: record.version(tick), tick,
                    due: tick + plan.audit_delay + record.complexity,
                });
            }
        }
        if accepted.iter().enumerate().any(|(i, receipt)| match *receipt {
            Some((item, tick)) => staged[i].is_some() || item.due > tick
                || !current(self.records[i], item, tick)
                || self.audit_closed & (1 << tick) != 0,
            None => false,
        }) {
            return Err("workflow stage/receipt conservation failed".into());
        }
        measured(self.records.len() as u32, accepted.iter().filter(|done| done.is_some()).count() as u32,
            elapsed, energy)
    }
}

fn workflow(split: Split, rng: &mut Rng) -> (State, Vec<Candidate>) {
    let count = rng.range(7, if split == Split::Train { 13 } else { 16 });
    let records: Vec<_> = (0..count).map(|_| {
        let period = rng.range(4, 12);
        Record {
            complexity: rng.range(1, 3), period, phase: rng.range(0, period - 1), ttl: rng.range(3, 9),
        }
    }).collect();
    let limit = rng.range(3, 7);
    let observed = Telemetry::new(count, 16, split, rng);
    let audit_closed = rng.disruptions(observed.volatility());
    let delay = observed.delay();
    let choices = (0..OPTIONS).map(|i| {
        let plan = WorkflowPlan {
            buffer: capacity(rng, i, limit), prepare: rng.range(1, 4),
            audit: rng.range(1, 4), audit_delay: rng.range(0, 3),
            charge: rng.range(1, 2), setup: rng.range(0, 3), refresh: rng.flag(),
        };
        let prep = ticks(count, plan.prepare.min(plan.buffer));
        let audit = ticks(count, plan.audit.min(plan.buffer));
        let demand: u32 = records.iter().map(|r| r.complexity * plan.charge + 1).sum();
        let short = records.iter().filter(|r| r.ttl.min(r.period) <= plan.audit_delay + r.complexity).count() as u32;
        (plan, plan.buffer <= limit, Estimate {
            effort: prep.max(audit) + plan.audit_delay + plan.setup + delay + 3,
            demand: demand + plan.setup + delay,
            setup: plan.setup,
            exposure: short * 28 + if plan.refresh { 70 } else { 200 } + observed.stall / 4,
        })
    }).collect();
    let (plans, candidates) = assemble(&observed, choices, rng);
    (State::Workflow(Workflow { records, audit_closed, delay, plans }), candidates)
}

/// Generate only the requested disjoint panel. Calibration, validation and
/// final share predeclared shifted distributions, use different seeds, and
/// all have the holdout panel authority from P0's contract.
pub fn cases(domain: Domain, split: Split, wave: u8) -> Result<Vec<SelectiveCase>, String> {
    let count = match (split, wave) {
        (Split::Train, 0..=2) => TRAIN,
        (Split::Calibration | Split::Validation | Split::Final, 0) => HOLDOUT,
        _ => return Err("invalid selective split or wave".into()),
    };
    (0..count).map(|ordinal| {
        let mut rng = Rng::new(seed(domain, split, wave, ordinal));
        let (state, candidates) = match domain {
            Domain::ResourceWorkshop => workshop(split, &mut rng),
            Domain::DispatchQueue => dispatch(split, &mut rng),
            Domain::VerifiedWorkflow => workflow(split, &mut rng),
        };
        let observation = Observation {
            id: case_id(domain, split, wave, ordinal), panel: domain.panel(split), candidates,
        };
        observation.validate()?;
        // A common per-case witness status, independent of candidate scores.
        let evidence = match (ordinal as u64 + domain.tag() * 3 + split.tag() * 2 + u64::from(wave)) % 29 {
            7 => Evidence::Missing,
            18 => Evidence::Interrupted,
            _ => Evidence::Observed,
        };
        Ok(SelectiveCase { observation, state, evidence })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const DOMAINS: [Domain; 3] = [Domain::ResourceWorkshop, Domain::DispatchQueue, Domain::VerifiedWorkflow];
    const SPLITS: [(Split, u8, usize); 6] = [
        (Split::Train, 0, TRAIN), (Split::Train, 1, TRAIN), (Split::Train, 2, TRAIN),
        (Split::Calibration, 0, HOLDOUT), (Split::Validation, 0, HOLDOUT), (Split::Final, 0, HOLDOUT),
    ];
    type Feature = [u32; 8];
    // Ignore all IDs, panel labels, and candidate ordering. A complete
    // fingerprint depends only on the observable features and legal mask.
    fn features(observation: &Observation) -> Vec<(Feature, bool)> {
        let mut rows: Vec<_> = observation.candidates.iter()
            .map(|c| (c.features.map(f32::to_bits), c.legal)).collect();
        rows.sort_unstable();
        rows
    }

    #[test]
    fn p2_has_disjoint_identities_and_observable_features() {
        let mut ids = BTreeSet::new();
        let mut observations = BTreeSet::new();
        let mut prior_rows = BTreeSet::new();
        let mut record_prior = |observation: &Observation| {
            assert!(ids.insert(observation.id));
            observations.insert(features(observation));
            prior_rows.extend(observation.candidates.iter().map(|c| c.features.map(f32::to_bits)));
        };
        // Observe only the old inputs, never evaluate any prior action.
        for panel in [Panel::SourceTrain, Panel::SourceTest, Panel::TargetAdapt, Panel::TargetTest] {
            for case in super::super::fixtures::cases(panel) {
                record_prior(case.observation());
            }
        }
        use super::super::progression_fixtures as p1;
        for domain in [p1::Domain::ResourceBoard, p1::Domain::QueueLab, p1::Domain::AgentWorkflow] {
            for (split, wave) in [
                (p1::Split::Train, 0), (p1::Split::Train, 1), (p1::Split::Train, 2),
                (p1::Split::Validation, 0), (p1::Split::Final, 0),
            ] {
                for case in p1::cases(domain, split, wave).unwrap() {
                    record_prior(case.observation());
                }
            }
        }
        let prior = ids.len();
        let mut seeds = BTreeSet::new();
        for domain in DOMAINS {
            for (split, wave, expected) in SPLITS {
                let first = cases(domain, split, wave).unwrap();
                let again = cases(domain, split, wave).unwrap();
                assert_eq!(first.len(), expected);
                let mut panel_rows = BTreeSet::new();
                for (ordinal, (a, b)) in first.iter().zip(&again).enumerate() {
                    let observation = a.observation();
                    assert!(ids.insert(observation.id));
                    assert!(seeds.insert(seed(domain, split, wave, ordinal)));
                    assert!(observation.id < (1u64 << 53));
                    assert!(observations.insert(features(observation)));
                    assert_eq!(observation.id, case_id(domain, split, wave, ordinal));
                    assert_eq!(observation.panel, domain.panel(split));
                    assert_eq!(observation.panel.is_training(), split == Split::Train);
                    observation.validate().unwrap();
                    assert_eq!(serde_json::to_vec(observation).unwrap(), serde_json::to_vec(b.observation()).unwrap());
                    assert!((2..OPTIONS).contains(&observation.candidates.iter().filter(|c| c.legal).count()));
                    for candidate in &observation.candidates {
                        let row = candidate.features.map(f32::to_bits);
                        assert!(!prior_rows.contains(&row), "feature vector shared across panels");
                        panel_rows.insert(row);
                    }
                }
                prior_rows.extend(panel_rows);
            }
            for wave in [3, u8::MAX] {
                assert!(cases(domain, Split::Train, wave).is_err());
            }
            for split in [Split::Calibration, Split::Validation, Split::Final] {
                for wave in [1, 2, u8::MAX] {
                    assert!(cases(domain, split, wave).is_err());
                }
            }
        }
        assert_eq!(ids.len() - prior, 1728);
        assert_eq!(seeds.len(), 1728);
    }

    #[test]
    fn every_case_resets_and_keeps_one_witness_class() {
        for domain in DOMAINS {
            for (split, wave, _) in SPLITS {
                let mut witness_classes = [false; 3];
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
                        witness_classes[class] = true;
                        if let Some(prior) = common { assert_eq!(class, prior); }
                        common = Some(class);
                        match split {
                            Split::Train if class == 0 => assert!(first.training_sample().unwrap().is_some()),
                            Split::Train => assert!(first.training_sample().unwrap().is_none()),
                            _ => assert!(first.training_sample().is_err()),
                        }
                    }
                }
                assert!(witness_classes.into_iter().all(|v| v));
            }
        }
    }

    // Independent hand-authored transitions, not evaluation holdouts.
    #[test]
    fn defective_workshop_batch_spends_inputs_without_success() {
        let plan = WorkshopPlan { batch: 1, cool: 0, inspect: 1, charge: 1, setup: 0, insulated: false };
        let workshop = Workshop {
            orders: 1, part_a: 1, part_b: 1, recipe_a: 1, recipe_b: 1,
            positions: 1, heat: u32::MAX, delay: 0,
            plans: vec![plan, WorkshopPlan { insulated: true, ..plan }],
        };
        let expected = [0.0, fraction(2, HORIZON), fraction(2, ENERGY), 1.0];
        assert_eq!(workshop.run(0).unwrap(), expected);
        assert_eq!(workshop.run(1).unwrap(), [1.0, expected[1], expected[2], 0.0]);
    }

    #[test]
    fn dispatch_must_arrive_inside_actual_delivery_window() {
        let plan = DispatchPlan { slots: 1, speed: 1, charge: 1, setup: 0, priority: true, alternate_dock: false };
        let dispatch = Dispatch {
            parcels: vec![Parcel { ready: 0, deadline: 1, distance: 2, mass: 1 }],
            dock_closed: 0, delay: 0,
            plans: vec![plan, DispatchPlan { speed: 2, ..plan }],
        };
        assert_eq!(dispatch.run(0).unwrap(), [0.0, fraction(3, HORIZON), fraction(2, ENERGY), 1.0]);
        assert_eq!(dispatch.run(1).unwrap(), [1.0, fraction(2, HORIZON), fraction(2, ENERGY), 0.0]);
    }

    #[test]
    fn stale_workflow_evidence_cannot_be_an_accepted_receipt() {
        let plan = WorkflowPlan {
            buffer: 1, prepare: 1, audit: 1, audit_delay: 3, charge: 1, setup: 0, refresh: false,
        };
        let workflow = Workflow {
            records: vec![Record { complexity: 1, period: 3, phase: 1, ttl: 3 }],
            audit_closed: 0, delay: 0,
            plans: vec![plan, WorkflowPlan { audit_delay: 0, ..plan }],
        };
        assert_eq!(workflow.run(0).unwrap(), [0.0, 1.0, fraction(11, ENERGY), 1.0]);
        assert_eq!(workflow.run(1).unwrap(), [1.0, fraction(2, HORIZON), fraction(2, ENERGY), 0.0]);
        let record = workflow.records[0];
        let staged = Prepared { version: record.version(0), tick: 0, due: 4 };
        assert!(current(record, staged, 1));
        assert!(!current(record, staged, 4));
        assert!(!current(record, Prepared { tick: 1, ..staged }, 0));
    }
}
