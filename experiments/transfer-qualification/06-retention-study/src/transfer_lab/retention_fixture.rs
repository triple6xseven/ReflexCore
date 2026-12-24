//! Derived frozen Study 2 synthetic environments. The observation contains estimates;
//! outcomes come from the post-action state, never from a policy score.
//! No filesystem, game, model, clock or shared random state participates.
use super::contract::{Candidate, Episode, Observation, Outcome, Panel, Witness};
use super::versioned::Schema;

const TICKS: u32 = 16;
const RESOURCE: u32 = 48;
const CANDIDATES: usize = 6;

#[derive(Clone, Copy)]
enum Evidence {
    Available,
    Missing,
    Interrupted,
}

pub struct FixtureCase {
    schema: Schema,
    observation: Observation,
    environment: Environment,
    evidence: Evidence,
}

enum Environment {
    Source(Source),
    Target(Target),
}

impl FixtureCase {
    pub(super) fn schema(&self)->Schema { self.schema }

    pub fn observation(&self) -> &Observation {
        &self.observation
    }

    /// Execute from the original owned state. Illegal and unknown IDs are
    /// rejected before any transition. Every call starts a fresh episode.
    pub fn execute(&self, id: u8) -> Result<Episode, String> {
        if !self
            .observation
            .candidates
            .iter()
            .any(|candidate| candidate.id == id && candidate.legal)
        {
            return Err("candidate is not legal for this observation".into());
        }
        let witness = match self.evidence {
            Evidence::Interrupted => Witness::Interrupted,
            evidence => {
                let metrics = match &self.environment {
                    Environment::Source(source) => source.run(id)?,
                    Environment::Target(target) => target.run(id)?,
                };
                match evidence {
                    Evidence::Available => Witness::Verified(Outcome { metrics }),
                    Evidence::Missing => Witness::Unknown,
                    Evidence::Interrupted => unreachable!(),
                }
            }
        };
        Ok(Episode {
            observation: Observation {
                id: self.observation.id,
                panel: self.observation.panel,
                candidates: self
                    .observation
                    .candidates
                    .iter()
                    .map(|candidate| Candidate {
                        id: candidate.id,
                        legal: candidate.legal,
                        features: candidate.features,
                    })
                    .collect(),
            },
            chosen_id: id,
            witness,
        })
    }
}

/// SplitMix64 with local, disjoint starting states and no global entropy.
/// Integer-only transitions make repeated resets platform independent.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    // The small bounded ranges below intentionally use a frozen modulo map.
    fn between(&mut self, low: u32, high: u32) -> u32 {
        low + (self.next() % u64::from(high - low + 1)) as u32
    }

    fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() {
            values.swap(i, self.between(0, i as u32) as usize);
        }
    }

    fn disruptions(&mut self, chance_in_eight: u32) -> u16 {
        let mut mask = 0;
        for tick in 0..TICKS {
            if self.between(0, 7) < chance_in_eight {
                mask |= 1 << tick;
            }
        }
        mask
    }
}

fn fraction(value: u32, reference: u32) -> f32 {
    (value.min(reference) as f32) / reference as f32
}

fn estimate_ticks(units: u32, rate: u32) -> u32 {
    units.div_ceil(rate.max(1))
}

struct Readings {
    remaining: u32,
    scale: u32,
    recent_progress: f32,
    stall: u32,
    age: u32,
}

impl Readings {
    fn estimate(
        &self,
        id: u8,
        legal: bool,
        effort: u32,
        demand: u32,
        setup: u32,
        uncertainty: u32,
        schema: Schema,
    ) -> Candidate {
        Candidate {
            id,
            legal,
            features: [
                fraction(self.remaining, self.scale),
                self.recent_progress,
                fraction(self.stall, 8),
                1.0 - fraction(self.age, 8),
                schema.budget(Some(effort),Some(TICKS)).unwrap(),
                schema.budget(Some(demand),Some(RESOURCE)).unwrap(),
                1.0 - fraction(setup, 8),
                fraction(uncertainty, 4),
            ],
        }
    }
}

/// This is the independent receipt boundary shared by both environments.
/// Progress is derived from unfinished work, and time/resource from actual
/// simulation counters. A bounded incomplete run is explicitly stopped.
fn measure(
    initial: u32,
    unfinished: u32,
    elapsed: u32,
    resource_left: u32,
) -> Result<[f32; 4], String> {
    if initial == 0 || unfinished > initial || elapsed > TICKS || resource_left > RESOURCE {
        return Err("invalid synthetic state at readback".into());
    }
    Ok([
        fraction(initial - unfinished, initial),
        fraction(elapsed, TICKS),
        fraction(RESOURCE - resource_left, RESOURCE),
        if unfinished == 0 { 0.0 } else { 1.0 },
    ])
}

// Source environment: independent work items. After setup, each useful tick
// retires up to the plan's rate. A blocked or failed tick cannot claim progress.
struct Source {
    remaining: u32,
    friction: u32,
    setup_penalty: u32,
    blocked: u16,
    plans: [SourcePlan; CANDIDATES],
}

#[derive(Clone, Copy)]
struct SourcePlan {
    rate: u32,
    cost: u32,
    setup: u32,
    resilience: u32,
}

impl Source {
    fn run(&self, id: u8) -> Result<[f32; 4], String> {
        let plan = self
            .plans
            .get(usize::from(id))
            .ok_or("source plan does not exist")?;
        let mut unfinished = self.remaining;
        let mut resource = RESOURCE;
        let mut elapsed = 0;
        let setup = plan.setup + self.setup_penalty.saturating_sub(plan.resilience);
        let throughput = plan.rate.saturating_sub(self.friction / 2).max(1);

        for tick in 0..TICKS {
            if unfinished == 0 {
                break;
            }
            elapsed += 1;
            if tick < setup {
                if resource == 0 {
                    break;
                }
                resource -= 1;
                continue;
            }
            if resource < plan.cost {
                break;
            }
            resource -= plan.cost;
            let blocked = self.blocked & (1 << tick) != 0;
            if blocked && plan.resilience < self.friction {
                continue;
            }
            unfinished = unfinished.saturating_sub(throughput);
        }

        measure(self.remaining, unfinished, elapsed, resource)
    }
}

// Target environment: two-stage work queue, separate from the additive
// source dynamics. A materialized item is NOT complete until downstream
// commits it. Buffer limits and downstream contention produce backpressure.
struct Target {
    pending: u32,
    queue_limit: u32,
    downstream_limit: u32,
    reconnect_delay: u32,
    unavailable: u16,
    plans: [TargetPlan; CANDIDATES],
}

#[derive(Clone, Copy)]
struct TargetPlan {
    stage_rate: u32,
    commit_rate: u32,
    buffer: u32,
    stage_cost: u32,
    setup: u32,
    resilient: bool,
}

impl Target {
    fn run(&self, id: u8) -> Result<[f32; 4], String> {
        let plan = self
            .plans
            .get(usize::from(id))
            .ok_or("target plan does not exist")?;
        let capacity = self.queue_limit.min(plan.buffer);
        let mut pending = self.pending;
        let mut staged = 0u32;
        let mut committed = 0u32;
        let mut resource = RESOURCE;
        let mut elapsed = 0;
        let setup = plan.setup + self.reconnect_delay;

        for tick in 0..TICKS {
            if pending == 0 && staged == 0 {
                break;
            }
            elapsed += 1;
            if tick < setup {
                if resource == 0 {
                    break;
                }
                resource -= 1;
                continue;
            }

            // Downstream sees only work staged by a previous tick. An
            // unavailable tick retires nothing except the reliable path,
            // which is restricted to a single committed item.
            let unavailable = self.unavailable & (1 << tick) != 0;
            let output = if unavailable {
                u32::from(plan.resilient)
            } else {
                self.downstream_limit.min(plan.commit_rate)
            };
            let finished = staged.min(output).min(resource);
            staged -= finished;
            committed += finished;
            resource -= finished;

            let available = capacity.saturating_sub(staged);
            let accepted = pending
                .min(available)
                .min(plan.stage_rate)
                .min(resource / plan.stage_cost);
            pending -= accepted;
            staged += accepted;
            resource -= accepted * plan.stage_cost;

            if resource == 0 || (staged == 0 && pending != 0 && resource < plan.stage_cost) {
                break;
            }
        }

        // Staged work cannot inflate the verified outcome. Readback reconciles
        // all three queues; the model never receives these hidden counters.
        if pending + staged + committed != self.pending {
            return Err("target fixture violated conservation".into());
        }
        measure(self.pending, pending + staged, elapsed, resource)
    }
}

fn panel_spec(panel: Panel) -> (u64, usize) {
    match panel {
        Panel::SourceTrain => (1, 256),
        Panel::SourceTest => (2, 128),
        Panel::TargetAdapt => (3, 32),
        Panel::TargetTest => (4, 128),
    }
}

pub(super) const FAMILY_SEEDS:[u64;3]=[
    0x7261_1400_0000_0000,
    0x72b9_2500_0000_0000,
    0x7373_5100_0000_0000,
];
fn seed(family:usize, tag: u64, ordinal: usize) -> u64 {
    FAMILY_SEEDS[family] | tag << 32 | ordinal as u64
}

/// Build one frozen panel. Source test shifts workload and disruption
/// distributions, but not transition rules. Target adaptation and test use
/// their own queue environment, instance distributions and starting seeds.
/// IDs are permuted independently of the dynamics and candidate IDs.
pub(super) fn cases(panel: Panel, family:usize, schema:Schema) -> Vec<FixtureCase> {
    let (tag, count) = panel_spec(panel);
    let mut ids: Vec<_> = (0..count as u64).collect();
    Rng(FAMILY_SEEDS[family] | 0x0080_0000_0000 | tag << 32).shuffle(&mut ids);
    ids.into_iter()
        .enumerate()
        .map(|(ordinal, id)| {
            let mut rng = Rng(seed(family,tag,ordinal));
            let (environment, candidates) = match panel {
                Panel::SourceTrain | Panel::SourceTest => make_source(panel, &mut rng,schema),
                Panel::TargetAdapt | Panel::TargetTest => make_target(panel, &mut rng,schema),
            };
            // Evidence availability is independent of the selected candidate.
            // Every panel contains separate missing and interrupted episodes.
            let evidence = match (ordinal + tag as usize) % 19 {
                4 => Evidence::Missing,
                11 => Evidence::Interrupted,
                _ => Evidence::Available,
            };
            FixtureCase {
                schema,
                observation: Observation {
                    id: ((family as u64 + 20) << 40) | tag << 32 | id,
                    panel,
                    candidates,
                },
                environment,
                evidence,
            }
        })
        .collect()
}

fn legality(rng: &mut Rng) -> [bool; CANDIDATES] {
    // At least two options are legal and at least one is forbidden. Randomize
    // their IDs; neither the ID nor vector order encodes a plan's authority.
    let mut legal = [true, true, true, false, false, false];
    legal[2] = rng.between(0, 1) == 1;
    legal[3] = rng.between(0, 1) == 1;
    rng.shuffle(&mut legal);
    legal
}

fn make_source(panel: Panel, rng: &mut Rng,schema:Schema) -> (Environment, Vec<Candidate>) {
    let test = matches!(panel, Panel::SourceTest);
    let readings = Readings {
        remaining: if test {
            rng.between(18, 40)
        } else {
            rng.between(10, 30)
        },
        scale: 48,
        recent_progress: fraction(rng.between(1, if test { 5 } else { 6 }), 6),
        stall: rng.between(if test { 1 } else { 0 }, if test { 6 } else { 4 }),
        age: rng.between(if test { 1 } else { 0 }, if test { 6 } else { 4 }),
    };
    let friction = rng.between(0, 2) + u32::from(readings.stall >= 4);
    let setup_penalty = readings.age / 2;
    let blocked = rng.disruptions(friction.min(4));
    let legal = legality(rng);
    let mut candidates = Vec::with_capacity(CANDIDATES);
    let plans = std::array::from_fn(|id| {
        let nominal_rate = rng.between(1, 6);
        let cost = rng.between(1, 4);
        let setup = rng.between(0, 4);
        let resilience = rng.between(0, 3);
        let uncertainty = (3 - resilience) + rng.between(0, 1);
        let useful_ticks = estimate_ticks(readings.remaining, nominal_rate);
        let estimated_setup = setup + setup_penalty.saturating_sub(resilience);
        candidates.push(readings.estimate(
            id as u8,
            legal[id],
            useful_ticks + estimated_setup,
            useful_ticks * cost + estimated_setup,
            setup,
            uncertainty,
            schema,
        ));
        SourcePlan {
            rate: (nominal_rate + rng.between(0, 2)).saturating_sub(1).max(1),
            cost,
            setup,
            resilience,
        }
    });
    rng.shuffle(&mut candidates);
    (
        Environment::Source(Source {
            remaining: readings.remaining,
            friction,
            setup_penalty,
            blocked,
            plans,
        }),
        candidates,
    )
}

fn make_target(panel: Panel, rng: &mut Rng,schema:Schema) -> (Environment, Vec<Candidate>) {
    let test = matches!(panel, Panel::TargetTest);
    let queue_limit = rng.between(2, if test { 6 } else { 8 });
    let downstream_limit = rng.between(1, 4);
    let readings = Readings {
        remaining: if test {
            rng.between(9, 23)
        } else {
            rng.between(6, 18)
        },
        scale: 24,
        recent_progress: fraction(rng.between(1, downstream_limit), 4),
        stall: rng.between(if test { 2 } else { 0 }, if test { 7 } else { 5 }),
        age: rng.between(0, if test { 7 } else { 5 }),
    };
    let reconnect_delay = readings.age / 3;
    let unavailable = rng.disruptions((readings.stall / 2 + 1).min(4));
    let legal = legality(rng);
    let mut candidates = Vec::with_capacity(CANDIDATES);
    let plans = std::array::from_fn(|id| {
        let nominal_stage = rng.between(1, 5);
        let nominal_commit = rng.between(1, 5);
        let buffer = rng.between(2, 7);
        let stage_cost = rng.between(1, 3);
        let setup = rng.between(0, 3);
        let resilient = rng.between(0, 1) == 1;
        let uncertainty = if resilient {
            rng.between(0, 2)
        } else {
            rng.between(2, 4)
        };
        let estimated_rate = nominal_stage
            .min(nominal_commit)
            .min(buffer)
            .min(queue_limit);
        let estimated_setup = setup + reconnect_delay;
        candidates.push(readings.estimate(
            id as u8,
            legal[id],
            estimate_ticks(readings.remaining, estimated_rate) + estimated_setup + 1,
            readings.remaining * (stage_cost + 1) + estimated_setup,
            setup,
            uncertainty,
            schema,
        ));
        TargetPlan {
            stage_rate: (nominal_stage + rng.between(0, 2)).saturating_sub(1).max(1),
            commit_rate: (nominal_commit + rng.between(0, 2))
                .saturating_sub(1)
                .max(1),
            buffer,
            stage_cost,
            setup,
            resilient,
        }
    });
    rng.shuffle(&mut candidates);
    (
        Environment::Target(Target {
            pending: readings.remaining,
            queue_limit,
            downstream_limit,
            reconnect_delay,
            unavailable,
            plans,
        }),
        candidates,
    )
}

