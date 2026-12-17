//! Two plausible movement rules and one delayed group at a time.
//! All work is relative to the same observation. No scores, units, seconds,
//! target identities or input geometry can be inferred from these estimates.
use super::planner::{friction, Choice, Plan};
use super::{dist, site_xy, Blob, Evidence, Point, Site};
use std::time::{Duration, Instant};
#[path = "support.rs"]
mod support;
pub use support::{Adjustment, Capacity, Support};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Timing {
    Live,
    Replay,
    ReplayWithConfirmation,
    ReplayWithGroups,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Projection {
    pub shares: [u8; 4],
    pub nominal: u32,
    pub slow: u32,
    pub sites: [u32; 16],
}

/// In the optional two-view replay, the same slower alternative must
/// improve protection twice to displace a still competitive proposal.
#[derive(Debug)]
pub struct Confirmation {
    pub confirmed: bool,
    pub shares: [u8; 4],
    pub work: [u32; 2],
    pub covered: u8,
    plan: Plan,
}

#[derive(Debug)]
pub struct Outlook {
    pub greedy: Projection,
    pub beam: Projection,
    /// Fastest robust route before retention and recovery.
    pub robust: Projection,
    pub selected: Projection,
    pub support: Option<Support>,
    /// Coarse bearings for the selected groups, clockwise from east (1).
    /// Zero marks an unused group. These are unrelated to the exercise ID.
    pub bearings: [u8; 3],
    pub progress: Option<Progress>,
    /// A separate single-stack comparison, never retained as a live route.
    pub capacity: Option<Capacity>,
    /// A stopped quantity study only. No live owner consumes it.
    pub adjustment: Option<Box<Adjustment>>,
    /// Same-view estimate of the last proposal, before deciding whether to
    /// replace it. None means no previous plan. A zero pair means unscored.
    pub recheck: Option<[u32; 2]>,
    /// Score of the original proposal on the new observation with the
    /// sequence numbers of the original and the immediately preceding plan.
    /// Both predate this observation. Zero work means no binding.
    pub frozen: Option<(u64, u64, [u32; 2])>,
    /// On the observation after a revision only, re-evaluate the exact
    /// alternative we could have kept. This is separate from the opener.
    pub hold: Option<[u32; 2]>,
    /// What if we had taken the costlier proposal immediately?
    pub deferred: Option<[u32; 2]>,
    /// Replay only. Minimum coverage of the incoming plan on this view.
    pub prior_coverage: Option<u8>,
    pub confirmation: Option<Confirmation>,
    // Rebound on the decision frame, on equal footing with its replacement.
    displaced: Option<Plan>,
    pub base_retained: bool,
    pub retained: bool,
    pub reviewed: u16,
    pub capped: bool,
}

/// Carry the first split unchanged as a control, never as a candidate.
/// Drop the control on a gap or a limited search.
#[derive(Default)]
pub(super) struct History {
    latest: Option<Choice>,
    first: Option<(u64, Choice)>,
    displaced: Option<Choice>,
    pending: Option<Choice>,
    groups: Option<Box<support::Carry>>,
    sequence: u64,
}

impl History {
    pub(super) fn precedes(&self, sequence: u64) -> bool {
        self.sequence < sequence
    }

    pub(super) fn record(&mut self, sequence: u64, plan: &Plan, sites: &[Site], outlook: &Outlook) {
        let choice = Choice::new(*plan, sites);
        self.groups = outlook
            .adjustment
            .as_ref()
            .map(|a| Box::new(a.carry.clone()));
        self.displaced = outlook.displaced.map(|p| Choice::new(p, sites));
        self.pending = outlook
            .confirmation
            .as_ref()
            .filter(|c| !outlook.capped && !c.confirmed)
            .map(|c| Choice::new(c.plan, sites));
        if outlook.capped {
            self.first = None;
        } else if self.first.is_none() {
            self.first = Some((sequence, choice.clone()));
        }
        self.latest = Some(choice);
        self.sequence = sequence;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Loss {
    // First protect against stranded groups. Then prefer faster typical
    // clearance and earlier coverage of the visible features.
    tail: u32,
    normal: u32,
    area: u32,
}

/// Number of visible patches serviced by half the ordinary single-group
/// work horizon. All alternatives use the same cutoff, including a late leg.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Progress {
    pub features: u8,
    pub single: u8,
    pub ordinary: u8,
    pub floor: u8,
}

#[derive(Default)]
struct Rollout {
    end: u32,
    area: u32,
    covered: u8,
    first: [Option<u32>; 3],
}

struct Model {
    n: usize,
    // Source rows are all features followed by the admissible entry sites.
    // Columns are features. The two costs describe alternate movement rules.
    legs: Vec<[u16; 2]>,
    work: Vec<u16>,
}

impl Model {
    fn new(
        points: &[Blob],
        sites: &[Site],
        cells: &[u32],
        expired: &impl Fn() -> bool,
    ) -> Option<Self> {
        let n = points.len();
        if !(4..=80).contains(&n) || !(1..=64).contains(&sites.len()) {
            return None;
        }
        let mut legs = Vec::with_capacity(n * (n + sites.len()));
        // A wide visible patch requires more work than a small one in both
        // scenarios. No classification of the patch as a building is assumed.
        let work = points.iter().map(|p| p.width).collect();
        for from in points.iter().map(|p| p.at).chain(sites.iter().map(site_xy)) {
            if expired() {
                return None;
            }
            for b in points {
                let d = dist(from, b.at);
                let extra = friction(from, b.at, cells);
                legs.push([d as u16, (d + d / 5 + extra) as u16]);
            }
        }
        Some(Self { n, legs, work })
    }

    // Each group advances from its last serviced feature. Reserve a destination
    // once, so several groups cannot all receive credit for the same work.
    fn run(
        &self,
        plan: &Plan,
        rough: bool,
        late: Option<usize>,
        fault: Option<support::Stall>,
    ) -> Rollout {
        self.until(plan, rough, late, fault, fault.map_or(0, |f| f.horizon))
    }

    fn until(
        &self,
        plan: &Plan,
        rough: bool,
        late: Option<usize>,
        fault: Option<support::Stall>,
        horizon: u32,
    ) -> Rollout {
        self.roll(
            plan,
            rough,
            late,
            fault,
            horizon,
            (100, plan.shares.map(u16::from)),
        )
    }

    fn roll(
        &self,
        plan: &Plan,
        rough: bool,
        late: Option<usize>,
        fault: Option<support::Stall>,
        horizon: u32,
        allocation: (u16, [u16; 3]),
    ) -> Rollout {
        let mut from = plan.at.map(|x| self.n.saturating_add(x));
        let (scale, mut shares) = allocation;
        let mut result = Rollout::default();
        let mut ready = [0u32, 12, 24];
        let mut remaining = (1u128 << self.n) - 1;
        // A group keeps its next nearest patch until another group claims
        // it. The earliest arrival wins, not simply the first idle group.
        let mut next = [None; 3];
        if let Some(i) = late {
            // Stress test an extra delay equal to that group's first leg.
            ready[i] += self.legs[from[i] * self.n..][..self.n]
                .iter()
                .map(|pair| u32::from(pair[usize::from(rough)]))
                .min()
                .unwrap();
        }
        if let Some(s) = fault {
            let i = s.lost;
            if let Some(front) = s.reinforce {
                // The original group does no work. Its replacement can spend
                // only the held share, after the expected progress deadline.
                ready[i] = s.release;
                from[i] = from[front];
                shares[i] = u16::from(plan.reserve);
            } else {
                shares[i] = 0;
                if plan.count == 1 {
                    return result;
                }
            }
        }
        while remaining != 0 {
            let mut first = (u32::MAX, usize::MAX, usize::MAX);
            for g in 0..plan.count {
                if shares[g] == 0 {
                    continue;
                }
                let (travel, dst) = *next[g].get_or_insert_with(|| {
                    let start = from[g] * self.n;
                    let mut candidates = remaining;
                    let mut best = (u16::MAX, usize::MAX);
                    while candidates != 0 {
                        let i = candidates.trailing_zeros() as usize;
                        candidates &= candidates - 1;
                        best = best.min((self.legs[start + i][usize::from(rough)], i));
                    }
                    best
                });
                first = first.min((ready[g] + u32::from(travel), g, dst));
            }
            let (arrival, g, dst) = first;
            // Subsequent arrivals cannot precede this one. Stop a stalled
            // rollout as soon as the shared work budget has expired.
            if fault.is_some_and(|s| arrival >= s.horizon) {
                break;
            }
            for x in &mut next[..plan.count] {
                if x.is_some_and(|(_, i)| i == dst) {
                    *x = None;
                }
            }
            remaining &= !(1u128 << dst);
            from[g] = dst;
            // Relative service cost, not a prediction of game damage.
            let load = u32::from(self.work[dst]) * u32::from(scale);
            let available = u32::from(shares[g]);
            ready[g] = arrival + load.div_ceil(available);
            result.first[g].get_or_insert(ready[g]);
            result.end = result.end.max(ready[g]);
            result.area += ready[g];
            if ready[g] <= horizon {
                result.covered += 1;
            }
        }
        result
    }

    fn progress(
        &self,
        single: &Plan,
        selected: &Plan,
        horizon: u32,
        expired: &impl Fn() -> bool,
    ) -> Option<Progress> {
        let estimate = |p, rough, delay| {
            (!expired()).then(|| self.until(p, rough, delay, None, horizon).covered)
        };
        let single = estimate(single, false, None)?;
        let ordinary = estimate(selected, false, None)?;
        let mut floor = ordinary;
        for delay in std::iter::once(None).chain((0..selected.count).map(Some)) {
            floor = floor.min(estimate(selected, true, delay)?);
        }
        (!expired()).then_some(Progress {
            features: self.n as u8,
            single,
            ordinary,
            floor,
        })
    }

    fn evaluate(&self, plan: &Plan, expired: &impl Fn() -> bool) -> Option<Loss> {
        self.evaluate_with(plan, (100, plan.shares.map(u16::from)), expired)
    }

    fn evaluate_with(
        &self,
        plan: &Plan,
        allocation: (u16, [u16; 3]),
        expired: &impl Fn() -> bool,
    ) -> Option<Loss> {
        self.evaluate_until(plan, allocation, 0, expired)
            .map(|p| p.0)
    }

    // Coverage is the minimum under the same scenarios used for delayed
    // work. Every route on this observation has the same cutoff.
    fn evaluate_until(
        &self,
        plan: &Plan,
        allocation: (u16, [u16; 3]),
        horizon: u32,
        expired: &impl Fn() -> bool,
    ) -> Option<(Loss, u8)> {
        if expired() {
            return None;
        }
        let baseline = self.roll(plan, false, None, None, horizon, allocation);
        let mut floor = baseline.covered;
        let mut tail = baseline.end;
        for late in std::iter::once(None).chain((0..plan.count).map(Some)) {
            if expired() {
                return None;
            }
            let slow = self.roll(plan, true, late, None, horizon, allocation);
            tail = tail.max(slow.end);
            floor = floor.min(slow.covered);
        }
        (!expired()).then_some((
            Loss {
                tail,
                normal: baseline.end,
                area: baseline.area,
            },
            floor,
        ))
    }
}

fn describe(plan: Plan, loss: Loss, positions: &[Site]) -> Projection {
    let mut sites = [0; 16];
    for &k in &plan.at[..plan.count] {
        let [x, y]: Point = site_xy(&positions[k]);
        sites[usize::from((y - 40) / 25)] |= 1 << ((x - 100) / 25);
    }
    let [a, b, c] = plan.shares;
    Projection {
        shares: [a, b, c, plan.reserve],
        nominal: loss.normal,
        slow: loss.tail,
        sites,
    }
}

impl Evidence {
    // Only the owner of the current view calls this. Keep the two frozen
    // baselines intact. A partial rollout never outranks a completed one.
    pub(super) fn project(
        &self,
        cells: &[u32],
        start: Instant,
        budget: Duration,
        history: &History,
        stock: Option<u16>,
        timing: Timing,
    ) -> Option<(Outlook, Plan)> {
        let greedy = self.routes.greedy?;
        let beam = self.routes.best?;
        let expired = || start.elapsed() >= budget;
        let model = Model::new(&self.points, &self.sites, cells, &expired)?;
        let first = model.evaluate(&greedy, &expired)?;
        let normal = if greedy == beam {
            first
        } else {
            model.evaluate(&beam, &expired)?
        };
        let mut selected = (first, greedy).min((normal, beam));

        let mut capped = self.routes.limited;
        // Reconsider imbalanced fronts as well as the best static split.
        // Never spend the reserve or add a new site during this comparison.
        let mut evaluated = vec![(first, greedy)];
        if greedy != beam {
            evaluated.push((normal, beam));
        }
        let previous = history.latest.as_ref();
        let mut prior = None;
        if let Some(p) = previous.and_then(|x| x.rebind(&self.points, &self.sites)) {
            prior = evaluated
                .iter()
                .copied()
                .find(|(_, e)| e.at == p.at && e.shares == p.shares);
            if prior.is_none() {
                if let Some(loss) = model.evaluate(&p, &expired) {
                    prior = Some((loss, p));
                    evaluated.push((loss, p));
                    if loss < selected.0 {
                        selected = (loss, p);
                    }
                } else {
                    capped = true;
                }
            }
        }
        'plans: for proposal in self
            .routes
            .shortlist
            .iter()
            .chain(&self.routes.alternatives)
            .chain(self.routes.selected.iter())
        {
            let mut split = *proposal;
            // The static planner keeps one split per ordering. Recovery and
            // uneven demand can instead favor a leading group on either side.
            let lead = match split.count {
                2 => [split.shares.iter().sum::<u8>() - 30, 30, 0],
                3 => [split.shares.iter().sum::<u8>() - 45, 25, 20],
                _ => split.shares,
            };
            for k in 0..=split.count * 2 {
                split.shares = proposal.shares;
                if k < split.count * 2 {
                    if k >= split.count {
                        split.shares = lead;
                    }
                    split.shares[..split.count].rotate_left(k % split.count);
                } else {
                    let available = 100 - split.reserve;
                    split.shares[..split.count].fill(available / split.count as u8);
                    split.shares[0] += available % split.count as u8;
                }
                if evaluated
                    .iter()
                    .any(|(_, e)| e.at == split.at && e.shares == split.shares)
                {
                    continue;
                }
                let Some(loss) = model.evaluate(&split, &expired) else {
                    capped = true;
                    break 'plans;
                };
                evaluated.push((loss, split));
                // The old cost belongs to the original split. Use only the
                // measured loss and deterministic site order for new splits.
                if loss < selected.0 {
                    selected = (loss, split);
                }
            }
        }
        // Reject marginal changes only after re-binding and re-scoring the
        // previous split against this frame, including every slowdown.
        let retained = prior.filter(|(loss, _)| {
            loss.tail * 95 <= selected.0.tail * 100 && loss.normal * 95 <= selected.0.normal * 100
        });
        let initial = retained.unwrap_or(selected);
        // Use the ordinary one-group completion as one common horizon.
        // A fast or slow proposal cannot change its own scoring deadline.
        let recovery = model.adapt(initial, selected.0, &evaluated, first.normal, &expired);
        let mut confirmation = None;
        let (choice, support) = match recovery {
            Some((candidate, response, original))
                if timing == Timing::ReplayWithConfirmation
                    && !capped
                    && retained.is_some()
                    && history.first.is_some()
                    && candidate.0.tail > initial.0.tail =>
            {
                // A pending split never seeds the search. Compare it only
                // after this view independently selects a costlier winner.
                let plan = candidate.1;
                let confirmed = history
                    .pending
                    .as_ref()
                    .and_then(|p| p.rebind(&self.points, &self.sites))
                    .is_some_and(|p| p.at == plan.at && p.shares == plan.shares);
                let [a, b, c] = plan.shares;
                confirmation = Some(Confirmation {
                    confirmed,
                    shares: [a, b, c, plan.reserve],
                    work: [candidate.0.normal, candidate.0.tail],
                    covered: response.protected,
                    plan,
                });
                if confirmed {
                    (candidate, Some(response))
                } else {
                    (initial, Some(original))
                }
            }
            Some((plan, response, _)) => (plan, Some(response)),
            None => {
                capped = true;
                (initial, None)
            }
        };
        let sectors = super::planner::sectors(&self.points, &self.sites);
        let mut bearings = [0; 3];
        for (i, &slot) in choice.1.at[..choice.1.count].iter().enumerate() {
            bearings[i] = 1 + sectors[slot];
        }
        // A missed reporting deadline must not invalidate a finished plan.
        let progress = model.progress(&greedy, &choice.1, first.normal / 2, &expired);
        // Keep the full geometric comparison unchanged. The optional finite
        // comparison may only use time left in this same frame budget.
        let adapting = timing == Timing::ReplayWithGroups;
        let earlier = history.groups.as_deref();
        if adapting && (capped || earlier.is_some_and(|c| Some(c.count) != stock)) {
            return None;
        }
        let finite = stock.and_then(|n| {
            model.capacity(
                n,
                earlier.map(|c| c.held),
                choice.1,
                greedy,
                &evaluated,
                &self.sites,
                &sectors,
                &expired,
            )
        });
        let (capacity, adjustment) = if adapting {
            let (proposed, plan) = finite?;
            let result = model.adjust(
                &proposed,
                plan,
                greedy,
                earlier,
                &self.points,
                &self.sites,
                &sectors,
                &expired,
            )?;
            (None, Some(Box::new(result)))
        } else {
            (finite.map(|(capacity, _)| capacity), None)
        };
        // Score the control last. It cannot seed the shortlist, alter the
        // winner or consume the time needed by the actual comparison.
        let revalue = |original: &Choice| {
            if capped || expired() {
                return None;
            }
            let work = match original.rebind(&self.points, &self.sites) {
                None => [0, 0],
                Some(p) => {
                    let loss = evaluated
                        .iter()
                        .find(|(_, e)| e.at == p.at && e.shares == p.shares)
                        .map(|(loss, _)| *loss)
                        .or_else(|| model.evaluate(&p, &expired))?;
                    [loss.normal, loss.tail]
                }
            };
            (!expired()).then_some(work)
        };
        let frozen = history.first.as_ref().and_then(|(seq, original)| {
            revalue(original).map(|work| (*seq, history.sequence, work))
        });
        // A superseded plan is scored only after selection and the frozen
        // comparison. Never feed an extra candidate back into the shortlist.
        let hold = frozen.and_then(|_| history.displaced.as_ref().and_then(revalue));
        let deferred = frozen.and_then(|_| history.pending.as_ref().and_then(revalue));
        // Only a completed replay can compare protection across decisions.
        // Use the incoming route with the CURRENT one-group horizon. A
        // reporting timeout is missing evidence, never zero coverage.
        let prior_coverage = if timing != Timing::Live && frozen.is_some() {
            if retained.is_some() {
                support.map(|s| s.initial)
            } else {
                prior
                    .and_then(|(_, plan)| model.support(&plan, first.normal, &expired))
                    .map(|s| s.protected)
            }
        } else {
            None
        };
        let displaced = prior
            .filter(|(_, old)| {
                !capped
                    && history.first.is_some()
                    && (old.at != choice.1.at || old.shares != choice.1.shares)
            })
            .map(|(_, p)| p);
        Some((
            Outlook {
                frozen,
                hold,
                deferred,
                prior_coverage,
                confirmation,
                displaced,
                bearings,
                progress,
                capacity,
                adjustment,
                greedy: describe(greedy, first, &self.sites),
                beam: describe(beam, normal, &self.sites),
                robust: describe(selected.1, selected.0, &self.sites),
                selected: describe(choice.1, choice.0, &self.sites),
                support,
                recheck: previous
                    .map(|_| prior.map_or([0, 0], |(cost, _)| [cost.normal, cost.tail])),
                base_retained: retained.is_some(),
                retained: retained == Some(choice),
                reviewed: evaluated.len() as u16 + u16::from(support.is_some_and(|s| s.extra)),
                capped,
            },
            choice.1,
        ))
    }
}
