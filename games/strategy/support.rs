//! Stress a missing first contact. The reserve may be redirected once,
//! only after the delayed approach should have reached its first feature.
//! Count completed features at one common horizon, never stars or damage.
use super::{Loss, Model, Plan};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Support {
    pub features: u8,
    /// Worst coverage if the entire reserve is kept back.
    pub held: u8,
    /// Worst coverage after a conditional release, including the option to wait.
    pub protected: u8,
    /// One-based fallback group per stalled approach. Zero means hold.
    pub fallback: [u8; 3],
    pub compared: u8,
    /// Coverage of the original split with its own best recovery.
    pub initial: u8,
    /// Keep initial shares to separate changing the split from using it.
    pub original: [u8; 4],
    pub ordinary: [u32; 2],
    pub(super) extra: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Stall {
    pub lost: usize,
    pub reinforce: Option<usize>,
    pub horizon: u32,
    pub release: u32,
}

type Candidate = (Loss, Plan);

impl Model {
    pub(super) fn support(
        &self,
        plan: &Plan,
        horizon: u32,
        expired: &impl Fn() -> bool,
    ) -> Option<Support> {
        let n = self.n as u8;
        let mut result = Support {
            features: n,
            held: n,
            protected: n,
            fallback: [0; 3],
            compared: 1,
            initial: 0,
            original: [0; 4],
            ordinary: [0; 2],
            extra: false,
        };
        let normal = self.run(plan, false, None, None);
        let slow = self.run(plan, true, None, None);
        for lost in 0..plan.count {
            if expired() {
                return None;
            }
            // The loss is not known at launch. Require a missed first completion
            // even in the delayed scenario. Some approaches never win a feature,
            // so their lack of progress alone cannot justify spending a reserve.
            let late = self.run(plan, true, Some(lost), None);
            let release = [normal.first[lost], slow.first[lost], late.first[lost]]
                .into_iter()
                .map(|t| t.unwrap_or(horizon))
                .max()
                .unwrap()
                .max((plan.count as u32 - 1) * 12);
            let actions = if release < horizon { plan.count } else { 0 };
            let mut best = 0;
            let mut waiting = [0; 2];
            // Keep the same response across both movement assumptions.
            // Picking the best response separately in each world would
            // presume access to hidden information at decision time.
            for action in 0..=actions {
                let fault = Stall {
                    lost,
                    reinforce: action.checked_sub(1),
                    horizon,
                    release,
                };
                let mut scores = [0; 2];
                for (i, score) in scores.iter_mut().enumerate() {
                    if expired() {
                        return None;
                    }
                    *score = self.run(plan, i == 1, None, Some(fault)).covered;
                }
                let covered = scores[0].min(scores[1]);
                if action == 0 {
                    result.held = result.held.min(covered);
                    waiting = scores;
                }
                // Compare exactly the same lost group and travel rule. Do
                // not improve the worst case by making the other one worse.
                if covered > best && scores.iter().zip(waiting).all(|(&a, b)| a >= b) {
                    best = covered;
                    result.fallback[lost] = action as u8;
                }
            }
            result.protected = result.protected.min(best);
        }
        (!expired()).then_some(result)
    }

    pub(super) fn adapt(
        &self,
        start: Candidate,
        reference: Loss,
        candidates: &[Candidate],
        horizon: u32,
        expired: &impl Fn() -> bool,
    ) -> Option<(Candidate, Support, Support)> {
        let mut winner = start;
        let mut impact = self.support(&start.1, horizon, expired)?;
        let baseline = impact;
        let mut compared = 1u8;
        let eligible = |loss: Loss| {
            loss.tail * 100 <= reference.tail * 105
                && loss.normal * 100 <= reference.normal * 105
                && loss.tail * 100 <= start.0.tail * 105
                && loss.normal * 100 <= start.0.normal * 105
        };
        let mut options = candidates
            .iter()
            .copied()
            .filter(|(loss, plan)| {
                (plan.at, plan.shares) != (start.1.at, start.1.shares) && eligible(*loss)
            })
            .collect::<Vec<_>>();
        options.sort_unstable();
        // Compare how much to keep back at the same entries. Shifting ten
        // points must not make a healthy opening unacceptably expensive.
        let mut other = start.1;
        let strongest = (0..other.count).max_by_key(|&i| other.shares[i]).unwrap();
        let next = if other.reserve == 10 { 20 } else { 10 };
        other.shares[strongest] = other.shares[strongest] + other.reserve - next;
        other.reserve = next;
        let extra = !candidates
            .iter()
            .any(|(_, p)| p.shares == other.shares && p.at == other.at);
        if extra {
            let alternative = self.evaluate(&other, expired)?;
            if eligible(alternative) {
                options.insert(0, (alternative, other));
            }
        }
        // Keep the ordinary choice on ties. Compare only near-equivalent
        // travel costs and keep the original deadline for every candidate.
        for candidate in options.into_iter().take(5) {
            let alt = self.support(&candidate.1, horizon, expired)?;
            compared += 1;
            if alt.protected > impact.protected {
                winner = candidate;
                impact = alt;
            }
        }
        impact.compared = compared;
        impact.initial = baseline.protected;
        let [a, b, c] = start.1.shares;
        impact.original = [a, b, c, start.1.reserve];
        impact.ordinary = [start.0.normal, start.0.tail];
        impact.extra = extra;
        // The original plan has its own fallback and coverage. If a
        // challenger waits, retain these without repeating the simulation.
        let unchanged = Support {
            held: baseline.held,
            protected: baseline.protected,
            fallback: baseline.fallback,
            ..impact
        };
        (!expired()).then_some((winner, impact, unchanged))
    }
}
/// What if only N interchangeable items were available? One measured
/// count defines one scenario. Never infer a roster or add unlike stacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity {
    pub count: u16,
    pub held: u16,
    pub groups: [u16; 3],
    pub bearings: [u8; 3],
    pub sites: [u32; 16],
    pub compared: u8,
    pub single: [u32; 2],
    pub selected: [u32; 2],
    pub original: Option<[u32; 2]>,
}

// Protect the same reserve in every alternative. Distribute the remainder
// by largest fractional remainder, with earlier fronts winning ties. A plan
// that needs an empty front is infeasible, even if its continuous loss won.
fn divide(plan: &Plan, available: u16) -> Option<[u16; 3]> {
    if available < plan.count as u16 {
        return None;
    }
    let sum = u32::from(100 - plan.reserve);
    let scaled = plan.shares.map(|s| u32::from(s) * u32::from(available));
    let mut groups = scaled.map(|x| (x / sum) as u16);
    let left = available - groups.iter().sum::<u16>();
    let mut order = [0usize, 1, 2];
    order[..plan.count].sort_unstable_by_key(|&i| (std::cmp::Reverse(scaled[i] % sum), i));
    for &i in &order[..usize::from(left)] {
        groups[i] += 1;
    }
    (!groups[..plan.count].contains(&0)).then_some(groups)
}

impl Model {
    pub(super) fn capacity(
        &self,
        count: u16,
        start: Plan,
        greedy: Plan,
        evaluated: &[Candidate],
        sites: &[super::Site],
        sectors: &[u8],
        expired: &impl Fn() -> bool,
    ) -> Option<Capacity> {
        if !(2..=999).contains(&count) || expired() {
            return None;
        }
        let held = (u32::from(count) * u32::from(start.reserve)).div_ceil(100) as u16;
        let available = count - held;
        let costs = |loss: Loss| [loss.normal, loss.tail];
        let single = [available, 0, 0];
        let first = self.evaluate_with(&greedy, (count, single), expired)?;
        let mut winner = (first, greedy, single);
        let mut tried = vec![(greedy.at, single)];
        let mut original = None;
        // Score the continuous suggestion first, keeping it on exact ties.
        // Test a second group count even when the static ranking chose many.
        for plan in std::iter::once(&start).chain(evaluated.iter().map(|(_, p)| p)) {
            if expired() {
                return None;
            }
            let Some(split) = divide(plan, available) else {
                continue;
            };
            let key = (plan.at, split);
            let loss = if key == tried[0] {
                first
            } else {
                if tried.contains(&key) {
                    continue;
                }
                if tried.len() >= 12 {
                    break;
                }
                let score = self.evaluate_with(plan, (count, split), expired)?;
                tried.push(key);
                score
            };
            let current = plan == &start;
            if current {
                original = Some(costs(loss));
            }
            if loss < winner.0 || (current && loss == winner.0) {
                winner = (loss, *plan, split);
            }
        }
        let mut bearings = [0; 3];
        for (i, &site) in winner.1.at[..winner.1.count].iter().enumerate() {
            bearings[i] = 1 + sectors[site];
        }
        (!expired()).then_some(Capacity {
            count,
            held,
            groups: winner.2,
            bearings,
            sites: super::describe(winner.1, winner.0, sites).sites,
            compared: tried.len() as u8,
            single: costs(first),
            selected: costs(winner.0),
            original,
        })
    }
}

#[cfg(test)]
#[test]
fn reserve_changes_the_choice_only_when_it_can_still_help() {
    // All five features have the same explicitly specified travel and
    // service requirements. Ordinary work is 5 * (10 + ceil(1000/90)).
    use super::super::{rank, Blob, GRID};
    let mut plan = rank(
        &[const {
            Blob {
                at: [235, 200],
                width: 10,
                strength: 160,
            }
        }; 5],
        &[[199, 200, 235, 200, 97, 19]],
        &[0; GRID],
        std::time::Instant::now(),
        std::time::Duration::from_secs(1),
        None,
    )
    .greedy
    .unwrap();
    plan.shares = [90, 0, 0];
    plan.reserve = 10;
    let model = Model {
        n: 5,
        legs: vec![[10, 12]; 30],
        work: vec![10; 5],
    };
    let live = || false;
    let baseline = model.evaluate(&plan, &live).unwrap();
    assert_eq!(baseline.normal, 110);
    let unchanged = (baseline, plan);
    let (pick, impact, kept) = model
        .adapt(unchanged, baseline, &[unchanged], 110, &live)
        .unwrap();
    // With twice the reserve, the first delayed completion is at 37. The
    // replacement can finish one feature at 99, the next would take until 161.
    assert_eq!(
        (pick.1.reserve, impact.initial, impact.protected),
        (20, 0, 1)
    );
    assert_eq!(impact.fallback, [1, 0, 0]);
    assert_eq!(impact.held, 0);
    assert_eq!((kept.protected, kept.fallback), (0, [0; 3]));
    assert_eq!(kept.compared, impact.compared);
    // Exact boundary and one work unit short. A false positive here would
    // consume a reserve despite having no way to change the outcome.
    for (horizon, spent) in [(99, 20), (98, 10), (20, 10)] {
        let (choice, info, _) = model
            .adapt(unchanged, baseline, &[unchanged], horizon, &live)
            .unwrap();
        assert_eq!(choice.1.reserve, spent);
        if spent == 10 {
            assert_eq!(info.fallback, [0; 3]);
        }
    }
    assert!(model
        .adapt(unchanged, baseline, &[unchanged], 110, &|| true)
        .is_none());
}
