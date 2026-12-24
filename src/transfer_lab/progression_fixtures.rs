//! Frozen P1 progression cases. Only owned, abstract integer states and
//! bounded transitions participate: no live environment, input, or model.
use super::contract::{Candidate, Episode, Observation, Outcome, Panel, Witness};
use serde::Serialize;

const TICKS: u32 = 20;
const BUDGET: u32 = 72;
const CANDIDATES: usize = 6;
const TRAIN_CASES: usize = 64;
const HOLDOUT_CASES: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Domain {
    ResourceBoard,
    QueueLab,
    AgentWorkflow,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Split {
    Train,
    Validation,
    Final,
}

impl Domain {
    fn tag(self) -> u64 {
        match self {
            Self::ResourceBoard => 1,
            Self::QueueLab => 2,
            Self::AgentWorkflow => 3,
        }
    }

    fn panel(self, split: Split) -> Panel {
        match (self, split) {
            (Self::ResourceBoard, Split::Train) => Panel::SourceTrain,
            (Self::ResourceBoard, _) => Panel::SourceTest,
            (_, Split::Train) => Panel::TargetAdapt,
            (_, _) => Panel::TargetTest,
        }
    }
}

impl Split {
    fn tag(self) -> u64 {
        match self {
            Self::Train => 1,
            Self::Validation => 2,
            Self::Final => 3,
        }
    }
}

#[derive(Clone, Copy)]
enum Evidence {
    Available,
    Missing,
    Interrupted,
}

enum Environment {
    Board(Board),
    Queue(Queue),
    Workflow(Workflow),
}

pub struct ProgressCase {
    observation: Observation,
    environment: Environment,
    evidence: Evidence,
}

impl ProgressCase {
    pub fn observation(&self) -> &Observation {
        &self.observation
    }

    /// The caller can supply only a legal candidate's local ID, never a
    /// prediction, label, arbitrary operation, or modified state.
    pub fn execute(&self, id: u8) -> Result<Episode, String> {
        self.observation.validate()?;
        if !self.observation.candidates.iter().any(|c| c.id == id && c.legal) {
            return Err("candidate is not legal for this progression case".into());
        }
        let witness = match self.evidence {
            Evidence::Interrupted => Witness::Interrupted,
            evidence => {
                let metrics = match &self.environment {
                    Environment::Board(board) => board.run(id)?,
                    Environment::Queue(queue) => queue.run(id)?,
                    Environment::Workflow(workflow) => workflow.run(id)?,
                };
                let outcome = Outcome { metrics };
                outcome.validate()?;
                match evidence {
                    Evidence::Available => Witness::Verified(outcome),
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

// Private, stateless panel generators. P0 uses small panel IDs and 0xd000.../
// 0x7f00... seed namespaces; P1 never consumes those starting states.
fn key(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    domain.tag() << 40 | split.tag() << 32 | u64::from(wave) << 24 | ordinal as u64
}

fn case_id(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    // Keep published numeric IDs exactly representable even by JSON clients
    // using IEEE-754 doubles; P0 IDs are below this reserved namespace.
    0x0010_0000_0000_0000 | key(domain, split, wave, ordinal)
}

fn case_seed(domain: Domain, split: Split, wave: u8, ordinal: usize) -> u64 {
    0xb100_0000_0000_0000 | key(domain, split, wave, ordinal)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % u64::from(hi - lo + 1)) as u32
    }

    fn flag(&mut self) -> bool {
        self.range(0, 1) == 1
    }

    fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() {
            values.swap(i, self.range(0, i as u32) as usize);
        }
    }

    fn disruptions(&mut self, chance: u32) -> u32 {
        let mut mask = 0;
        for tick in 0..TICKS {
            if self.range(0, 7) < chance.min(7) {
                mask |= 1 << tick;
            }
        }
        mask
    }
}

fn fraction(value: u32, max: u32) -> f32 {
    value.min(max) as f32 / max as f32
}

fn ticks(work: u32, rate: u32) -> u32 {
    work.div_ceil(rate.max(1))
}

struct Readings {
    remaining: u32,
    scale: u32,
    recent: u32,
    stall: u32,
    age: u32,
}

struct Estimate {
    effort: u32,
    demand: u32,
    setup: u32,
    uncertainty: u32,
}

// Supply at least two legal capacity choices and one explicitly forbidden
// over-capacity choice. All plan IDs and presentation order are then shuffled
// independently of this generation index. Legality is not a forecast.
fn capacity_choice(rng: &mut Rng, ordinal: usize, limit: u32) -> u32 {
    match ordinal {
        0 | 1 => rng.range(1, limit),
        5 => limit + 1,
        _ => rng.range(1, limit + 1),
    }
}

fn assemble<P>(
    readings: Readings,
    mut choices: Vec<(P, bool, Estimate)>,
    rng: &mut Rng,
) -> (Vec<P>, Vec<Candidate>) {
    rng.shuffle(&mut choices);
    let mut plans = Vec::with_capacity(CANDIDATES);
    let mut candidates = Vec::with_capacity(CANDIDATES);
    for (id, (plan, legal, estimate)) in choices.into_iter().enumerate() {
        plans.push(plan);
        candidates.push(Candidate {
            id: id as u8,
            legal,
            features: [
                fraction(readings.remaining, readings.scale),
                fraction(readings.recent, 6),
                fraction(readings.stall, 8),
                1.0 - fraction(readings.age, 8),
                fraction(estimate.effort, TICKS),
                fraction(estimate.demand, BUDGET),
                1.0 - fraction(estimate.setup, 8),
                fraction(estimate.uncertainty, 4),
            ],
        });
    }
    rng.shuffle(&mut candidates);
    (plans, candidates)
}

// The receipt boundary reads completed work and actual elapsed/spent
// counters; estimates and candidate features are not accepted as inputs.
fn readback(initial: u32, complete: u32, elapsed: u32, resource: u32) -> Result<[f32; 4], String> {
    if initial == 0 || complete > initial || elapsed > TICKS || resource > BUDGET {
        return Err("invalid synthetic progression readback".into());
    }
    Ok([
        fraction(complete, initial),
        fraction(elapsed, TICKS),
        fraction(BUDGET - resource, BUDGET),
        f32::from(u8::from(complete != initial)),
    ])
}

#[derive(Clone, Copy)]
struct BoardPlan {
    storage: u32,
    supply: u32,
    build: u32,
    charge: u32,
    setup: u32,
    hardy: bool,
    shortest: bool,
}

// Finite material board. Partial material placement expends energy but
// does not complete a cell; collection is limited by storage and dry ticks.
struct Board {
    cells: Vec<u32>,
    stock: u32,
    dry: u32,
    delay: u32,
    plans: Vec<BoardPlan>,
}

impl Board {
    fn run(&self, id: u8) -> Result<[f32; 4], String> {
        let plan = self.plans.get(usize::from(id)).ok_or("unknown board plan")?;
        let mut cells = self.cells.clone();
        let initial_material: u32 = cells.iter().sum();
        let mut collected = 0;
        let mut placed = 0;
        let mut stock = self.stock;
        let mut resource = BUDGET;
        let mut elapsed = 0;
        for tick in 0..TICKS {
            if cells.iter().all(|&left| left == 0) || resource == 0 {
                break;
            }
            elapsed += 1;
            if tick < plan.setup + self.delay {
                resource -= 1;
                continue;
            }
            let offered = if self.dry & (1 << tick) == 0 {
                plan.supply
            } else {
                u32::from(plan.hardy)
            };
            let gathered = offered.min(plan.storage.saturating_sub(stock));
            if gathered > 0 {
                resource -= 1;
                collected += gathered;
                stock += gathered;
            }
            for _ in 0..plan.build.min(stock).min(resource / plan.charge) {
                let selected = if plan.shortest {
                    cells.iter().enumerate().filter(|(_, left)| **left > 0)
                        .min_by_key(|(i, left)| (**left, *i)).map(|(i, _)| i)
                } else {
                    cells.iter().position(|&left| left > 0)
                };
                let Some(i) = selected else { break };
                cells[i] -= 1;
                stock -= 1;
                placed += 1;
                resource -= plan.charge;
            }
        }
        if self.stock + collected != stock + placed
            || cells.iter().sum::<u32>() + placed != initial_material
        {
            return Err("board material conservation failed".into());
        }
        readback(self.cells.len() as u32, cells.iter().filter(|&&v| v == 0).count() as u32,
            elapsed, resource)
    }
}

fn board(split: Split, rng: &mut Rng) -> (Environment, Vec<Candidate>) {
    let count = rng.range(6, if split == Split::Train { 12 } else { 14 });
    let cells: Vec<u32> = (0..count).map(|_| rng.range(1, 4)).collect();
    let demand: u32 = cells.iter().sum();
    let storage = rng.range(3, 10);
    let stock = rng.range(0, storage);
    let stall = rng.range(0, if split == Split::Train { 5 } else { 7 });
    let age = rng.range(0, 6);
    let dry = rng.disruptions(1 + stall / 2);
    let delay = age / 3;
    let readings = Readings {
        remaining: count, scale: 14, recent: rng.range(0, 6 - stall.min(5)), stall, age,
    };
    let choices = (0..CANDIDATES).map(|i| {
        let plan = BoardPlan {
            storage: capacity_choice(rng, i, storage), supply: rng.range(1, 5),
            build: rng.range(1, 5), charge: rng.range(1, 2), setup: rng.range(0, 3),
            hardy: rng.flag(), shortest: rng.flag(),
        };
        let supply_ticks = ticks(demand.saturating_sub(stock), plan.supply.min(plan.storage));
        let build_ticks = ticks(demand, plan.build);
        (plan, plan.storage <= storage, Estimate {
            effort: supply_ticks.max(build_ticks) + plan.setup + delay,
            demand: demand * plan.charge + supply_ticks + plan.setup + delay,
            setup: plan.setup + delay,
            uncertainty: u32::from(!plan.hardy) + rng.range(0, 2),
        })
    }).collect();
    let (plans, candidates) = assemble(readings, choices, rng);
    (Environment::Board(Board { cells, stock, dry, delay, plans }), candidates)
}

#[derive(Clone, Copy)]
struct Job {
    work: u32,
    arrival: u32,
}

#[derive(Clone, Copy)]
struct QueuePlan {
    lanes: u32,
    rate: u32,
    charge: u32,
    setup: u32,
    lease: u32,
    resilient: bool,
    shortest: bool,
}

// Finite service queue. Jobs arrive on specified ticks, a bounded number
// receive service per tick, and a disrupted lease can lose unfinished work.
// Expiration never removes a completed job or fabricates a completion.
struct Queue {
    jobs: Vec<Job>,
    unavailable: u32,
    delay: u32,
    plans: Vec<QueuePlan>,
}

impl Queue {
    fn run(&self, id: u8) -> Result<[f32; 4], String> {
        let plan = self.plans.get(usize::from(id)).ok_or("unknown queue plan")?;
        let mut left: Vec<u32> = self.jobs.iter().map(|j| j.work).collect();
        let mut leases = vec![0u32; left.len()];
        let mut resource = BUDGET;
        let mut elapsed = 0;
        for tick in 0..TICKS {
            if left.iter().all(|&v| v == 0) || resource == 0 {
                break;
            }
            elapsed += 1;
            if tick < plan.setup + self.delay {
                resource -= 1;
                continue;
            }
            let mut active: Vec<usize> = (0..left.len())
                .filter(|&i| left[i] > 0 && self.jobs[i].arrival <= tick).collect();
            if plan.shortest {
                active.sort_by_key(|&i| (left[i], self.jobs[i].arrival, i));
            } else {
                active.sort_by_key(|&i| (self.jobs[i].arrival, i));
            }
            for i in active.into_iter().take(plan.lanes as usize) {
                if resource < plan.charge { break; }
                resource -= plan.charge;
                leases[i] += 1;
                if self.unavailable & (1 << tick) != 0 && !plan.resilient {
                    if leases[i] >= plan.lease {
                        left[i] = self.jobs[i].work;
                        leases[i] = 0;
                    }
                    continue;
                }
                left[i] = left[i].saturating_sub(plan.rate);
            }
            if resource < plan.charge { break; }
        }
        if left.iter().zip(&self.jobs).any(|(&n, job)| n > job.work) {
            return Err("queue work conservation failed".into());
        }
        readback(self.jobs.len() as u32, left.iter().filter(|&&n| n == 0).count() as u32,
            elapsed, resource)
    }
}

fn queue(split: Split, rng: &mut Rng) -> (Environment, Vec<Candidate>) {
    let count = rng.range(7, if split == Split::Train { 13 } else { 16 });
    let jobs: Vec<Job> = (0..count).map(|_| Job {
        work: rng.range(1, 6), arrival: rng.range(0, 4),
    }).collect();
    let work: u32 = jobs.iter().map(|j| j.work).sum();
    let lanes = rng.range(2, 5);
    let stall = rng.range(0, if split == Split::Train { 5 } else { 7 });
    let age = rng.range(0, 7);
    let unavailable = rng.disruptions(1 + stall / 2);
    let delay = age / 3;
    let readings = Readings {
        remaining: count, scale: 16, recent: rng.range(0, 6 - stall.min(5)), stall, age,
    };
    let choices = (0..CANDIDATES).map(|i| {
        let plan = QueuePlan {
            lanes: capacity_choice(rng, i, lanes), rate: rng.range(1, 3), charge: rng.range(1, 3),
            setup: rng.range(0, 3), lease: rng.range(2, 6), resilient: rng.flag(),
            shortest: rng.flag(),
        };
        let effort = ticks(work, plan.rate * plan.lanes) + plan.setup + delay + 2;
        let attempts: u32 = jobs.iter().map(|j| ticks(j.work, plan.rate)).sum();
        (plan, plan.lanes <= lanes, Estimate {
            effort, demand: attempts * plan.charge + plan.setup + delay,
            setup: plan.setup + delay,
            uncertainty: u32::from(!plan.resilient) * 2 + u32::from(plan.lease <= 3),
        })
    }).collect();
    let (plans, candidates) = assemble(readings, choices, rng);
    (Environment::Queue(Queue { jobs, unavailable, delay, plans }), candidates)
}

#[derive(Clone, Copy)]
struct Node {
    prerequisites: u32,
    work: u32,
    verify_delay: u32,
}

#[derive(Clone, Copy)]
struct WorkflowPlan {
    lanes: u32,
    rate: u32,
    charge: u32,
    setup: u32,
    proof_capacity: u32,
    resilient: bool,
    prioritize_fanout: bool,
}

// Abstract DAG, not executable software or real agent actions. Finishing
// node work stages a proof; only an independently completed verification
// tick unlocks successors and contributes to the receipt.
struct Workflow {
    nodes: Vec<Node>,
    proof_unavailable: u32,
    delay: u32,
    plans: Vec<WorkflowPlan>,
}

impl Workflow {
    fn run(&self, id: u8) -> Result<[f32; 4], String> {
        let plan = self.plans.get(usize::from(id)).ok_or("unknown workflow plan")?;
        let mut left: Vec<u32> = self.nodes.iter().map(|n| n.work).collect();
        let mut proof_due = vec![None; left.len()];
        let mut verified = 0u32;
        let all = (1 << self.nodes.len()) - 1;
        let mut resource = BUDGET;
        let mut elapsed = 0;
        for tick in 0..TICKS {
            if verified == all || resource == 0 { break; }
            elapsed += 1;
            if tick < plan.setup + self.delay {
                resource -= 1;
                continue;
            }
            let ready = verified;
            let proofs = if self.proof_unavailable & (1 << tick) == 0 {
                plan.proof_capacity
            } else {
                u32::from(plan.resilient)
            };
            let awaiting: Vec<_> = (0..left.len()).filter(|&i|
                left[i] == 0 && ready & (1 << i) == 0
                    && proof_due[i].is_some_and(|due| due <= tick)).collect();
            for i in awaiting.into_iter().take(proofs as usize) {
                if resource == 0 { break; }
                resource -= 1;
                verified |= 1 << i;
            }
            let mut runnable: Vec<_> = (0..left.len()).filter(|&i|
                left[i] > 0 && self.nodes[i].prerequisites & !ready == 0).collect();
            if plan.prioritize_fanout {
                runnable.sort_by_key(|&i| (
                    std::cmp::Reverse(self.nodes.iter().filter(|node|
                        node.prerequisites & (1 << i) != 0).count()), i));
            } else {
                runnable.sort_by_key(|&i| (left[i], i));
            }
            for i in runnable.into_iter().take(plan.lanes as usize) {
                if resource < plan.charge { break; }
                resource -= plan.charge;
                left[i] = left[i].saturating_sub(plan.rate);
                if left[i] == 0 {
                    proof_due[i] = Some(tick + self.nodes[i].verify_delay + 1);
                }
            }
        }
        if self.nodes.iter().enumerate().any(|(i, node)| verified & (1 << i) != 0
            && (left[i] != 0 || proof_due[i].is_none() || node.prerequisites & !verified != 0)) {
            return Err("workflow verified an incomplete node or prerequisite".into());
        }
        readback(self.nodes.len() as u32, verified.count_ones(), elapsed, resource)
    }
}

fn workflow(split: Split, rng: &mut Rng) -> (Environment, Vec<Candidate>) {
    let count = rng.range(6, if split == Split::Train { 10 } else { 12 });
    let nodes: Vec<Node> = (0..count).map(|i| {
        let mut prerequisites = 0;
        if i > 0 && rng.range(0, 2) != 0 {
            prerequisites |= 1 << rng.range(0, i - 1);
            if i > 1 && rng.flag() { prerequisites |= 1 << rng.range(0, i - 1); }
        }
        Node { prerequisites, work: rng.range(1, 4), verify_delay: rng.range(0, 2) }
    }).collect();
    let work: u32 = nodes.iter().map(|n| n.work).sum();
    let lanes = rng.range(2, 4);
    let stall = rng.range(0, if split == Split::Train { 5 } else { 7 });
    let age = rng.range(0, 7);
    let proof_unavailable = rng.disruptions(1 + stall / 2);
    let delay = age / 3;
    let readings = Readings {
        remaining: count, scale: 12, recent: rng.range(0, 6 - stall.min(5)), stall, age,
    };
    // Topological generation makes depth a visible, pre-action workload
    // estimate. No simulated transition or outcome is used to score plans.
    let mut depths = vec![1u32; nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        for j in 0..i {
            if node.prerequisites & (1 << j) != 0 { depths[i] = depths[i].max(depths[j] + 1); }
        }
    }
    let depth = depths.into_iter().max().unwrap_or(1);
    let choices = (0..CANDIDATES).map(|i| {
        let plan = WorkflowPlan {
            lanes: capacity_choice(rng, i, lanes), rate: rng.range(1, 3), charge: rng.range(1, 2),
            setup: rng.range(0, 3), proof_capacity: rng.range(1, 3), resilient: rng.flag(),
            prioritize_fanout: rng.flag(),
        };
        let service = ticks(work, plan.lanes * plan.rate);
        let proofs = ticks(count, plan.proof_capacity);
        let attempts: u32 = nodes.iter().map(|n| ticks(n.work, plan.rate)).sum();
        (plan, plan.lanes <= lanes, Estimate {
            effort: service.max(proofs).max(depth * 2) + plan.setup + delay,
            demand: attempts * plan.charge + count + plan.setup + delay,
            setup: plan.setup + delay,
            uncertainty: u32::from(!plan.resilient) * 2 + u32::from(plan.proof_capacity == 1),
        })
    }).collect();
    let (plans, candidates) = assemble(readings, choices, rng);
    (Environment::Workflow(Workflow { nodes, proof_unavailable, delay, plans }), candidates)
}

/// Generate exactly one disjoint frozen panel. Validation and final use the
/// same declared shifted ranges, separate seeds and no training authority.
pub fn cases(domain: Domain, split: Split, wave: u8) -> Result<Vec<ProgressCase>, String> {
    let count = match (split, wave) {
        (Split::Train, 0..=2) => TRAIN_CASES,
        (Split::Validation | Split::Final, 0) => HOLDOUT_CASES,
        _ => return Err("invalid progression split or wave".into()),
    };
    (0..count).map(|ordinal| {
        let mut rng = Rng(case_seed(domain, split, wave, ordinal));
        let (environment, candidates) = match domain {
            Domain::ResourceBoard => board(split, &mut rng),
            Domain::QueueLab => queue(split, &mut rng),
            Domain::AgentWorkflow => workflow(split, &mut rng),
        };
        // One common availability status per case, independent of plan and
        // policy. Each panel has both missing and interrupted witnesses.
        let evidence = match (ordinal as u64 + domain.tag() + split.tag() + u64::from(wave)) % 23 {
            5 => Evidence::Missing,
            13 => Evidence::Interrupted,
            _ => Evidence::Available,
        };
        let observation = Observation {
            id: case_id(domain, split, wave, ordinal), panel: domain.panel(split), candidates,
        };
        observation.validate()?;
        Ok(ProgressCase { observation, environment, evidence })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const DOMAINS: [Domain; 3] = [Domain::ResourceBoard, Domain::QueueLab, Domain::AgentWorkflow];
    const PANELS: [(Split, u8, usize); 5] = [
        (Split::Train, 0, TRAIN_CASES),
        (Split::Train, 1, TRAIN_CASES),
        (Split::Train, 2, TRAIN_CASES),
        (Split::Validation, 0, HOLDOUT_CASES),
        (Split::Final, 0, HOLDOUT_CASES),
    ];

    #[test]
    fn splits_waves_domains_and_p0_have_disjoint_identities_and_frozen_seeds() {
        let mut ids = BTreeSet::new();
        // Compare only P0 observation IDs, not any P0 outcome.
        for panel in [Panel::SourceTrain, Panel::SourceTest, Panel::TargetAdapt, Panel::TargetTest] {
            for case in super::super::fixtures::cases(panel) {
                assert!(ids.insert(case.observation().id));
            }
        }
        let p0 = ids.len();
        let mut seeds = BTreeSet::new();
        for domain in DOMAINS {
            for (split, wave, expected) in PANELS {
                let first = cases(domain, split, wave).unwrap();
                let again = cases(domain, split, wave).unwrap();
                assert_eq!(first.len(), expected);
                let mut legal_ids = [false; CANDIDATES];
                let mut forbidden_ids = [false; CANDIDATES];
                for (ordinal, (a, b)) in first.iter().zip(&again).enumerate() {
                    let observation = a.observation();
                    assert!(ids.insert(observation.id));
                    let seed = case_seed(domain, split, wave, ordinal);
                    assert!(seeds.insert(seed));
                    assert_eq!(seed >> 56, 0xb1);
                    assert_eq!(observation.id, case_id(domain, split, wave, ordinal));
                    assert!(observation.id < (1u64 << 53));
                    assert_eq!(observation.panel, domain.panel(split));
                    assert_eq!(observation.panel.is_training(), split == Split::Train);
                    assert_eq!(observation.candidates.len(), CANDIDATES);
                    observation.validate().unwrap();
                    assert_eq!(
                        serde_json::to_vec(observation).unwrap(),
                        serde_json::to_vec(b.observation()).unwrap()
                    );
                    assert!((2..CANDIDATES).contains(
                        &observation.candidates.iter().filter(|c| c.legal).count()));
                    for candidate in &observation.candidates {
                        if candidate.legal { legal_ids[candidate.id as usize] = true; }
                        else { forbidden_ids[candidate.id as usize] = true; }
                    }
                }
                assert!(legal_ids.into_iter().all(|v| v));
                assert!(forbidden_ids.into_iter().all(|v| v));
            }
            for wave in [3, u8::MAX] {
                assert!(cases(domain, Split::Train, wave).is_err());
            }
            for split in [Split::Validation, Split::Final] {
                for wave in [1, 2, u8::MAX] {
                    assert!(cases(domain, split, wave).is_err());
                }
            }
        }
        assert_eq!(ids.len() - p0, 3 * (3 * TRAIN_CASES + 2 * HOLDOUT_CASES));
        assert_eq!(seeds.len(), ids.len() - p0);
    }

    #[test]
    fn outcomes_are_repeatable_legal_and_share_one_case_witness() {
        for domain in DOMAINS {
            for (split, wave, _) in PANELS {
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
                        assert_eq!(first.observation.id, case.observation().id);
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
                            Split::Train if class == 0 => assert!(first.training_sample().unwrap().is_some()),
                            Split::Train => assert!(first.training_sample().unwrap().is_none()),
                            _ => assert!(first.training_sample().is_err()),
                        }
                    }
                }
                assert!(seen.into_iter().all(|v| v));
            }
        }
    }

    // Hand-authored transitions, not chosen/tuned using validation or final
    // cases. These independently witness the distinct completion boundaries.
    #[test]
    fn board_material_is_not_completed_cell_count() {
        let plan = BoardPlan {
            storage: 1, supply: 1, build: 1, charge: 1, setup: 0, hardy: false, shortest: false,
        };
        let board = Board {
            cells: vec![5, 1], stock: 1, dry: u32::MAX, delay: 0,
            plans: vec![plan, BoardPlan { shortest: true, ..plan }],
        };
        let partial = board.run(0).unwrap();
        let completed = board.run(1).unwrap();
        assert_eq!(partial, [0.0, 1.0, fraction(1, BUDGET), 1.0]);
        assert_eq!(completed, [0.5, 1.0, fraction(1, BUDGET), 1.0]);
    }

    #[test]
    fn disrupted_queue_lease_cannot_claim_lost_progress() {
        let plan = QueuePlan {
            lanes: 1, rate: 1, charge: 1, setup: 0, lease: 2, resilient: false, shortest: false,
        };
        let queue = Queue {
            jobs: vec![Job { work: 3, arrival: 0 }], unavailable: 0xaaaa_aaaa, delay: 0,
            plans: vec![plan, QueuePlan { resilient: true, ..plan }],
        };
        assert_eq!(queue.run(0).unwrap(), [0.0, 1.0, fraction(TICKS, BUDGET), 1.0]);
        assert_eq!(queue.run(1).unwrap(), [1.0, fraction(3, TICKS), fraction(3, BUDGET), 0.0]);
    }

    #[test]
    fn workflow_requires_proof_before_releasing_dependency() {
        let plan = WorkflowPlan {
            lanes: 1, rate: 1, charge: 1, setup: 0, proof_capacity: 1,
            resilient: false, prioritize_fanout: false,
        };
        let workflow = Workflow {
            nodes: vec![
                Node { prerequisites: 0, work: 1, verify_delay: 0 },
                Node { prerequisites: 1, work: 1, verify_delay: 0 },
            ],
            proof_unavailable: u32::MAX, delay: 0,
            plans: vec![plan, WorkflowPlan { resilient: true, ..plan }],
        };
        assert_eq!(workflow.run(0).unwrap(), [0.0, 1.0, fraction(1, BUDGET), 1.0]);
        assert_eq!(workflow.run(1).unwrap(), [1.0, fraction(4, TICKS), fraction(4, BUDGET), 0.0]);
    }
}
