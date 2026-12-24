//! Label-blind, bounded selection of eligible changed synthetic proposals.
//! The caller owns eligibility and freezes the proposal pool before any
//! selected synthetic outcome is witnessed. No labels, outcome execution,
//! final-panel information, runtime actions or persistence enter this module.

use super::risk_model::PAIR_INPUTS;
use std::cmp::Ordering;

pub const MAX_POOL: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub id: u64,
    pub features: [f32; PAIR_INPUTS],
    pub probability: f64,
}

fn valid(candidate: &Candidate) -> bool {
    candidate.probability.is_finite()
        && (0.0..=1.0).contains(&candidate.probability)
        && candidate
            .features
            .iter()
            .all(|value| value.is_finite() && (0.0..=1.0).contains(value))
}

// Fixed SplitMix64 permutation of the seeded ID. This has no model or
// feature dependency, provides a uniform seeded rank over IDs, and is
// independent of pool iteration order. ID is the final tie breaker.
fn seeded_rank(seed: u64, id: u64) -> u64 {
    let mut z = (seed ^ id).wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn numeric_cmp(first: f64, second: f64) -> Ordering {
    // All values were validated as finite. Treat negative and positive
    // zero as the same score, then resolve ties with the seeded rank.
    first.partial_cmp(&second).expect("finite acquisition scores")
}

fn normalized_squared_distance(left: &Candidate, right: &Candidate) -> f64 {
    left.features
        .iter()
        .zip(&right.features)
        .map(|(&a, &b)| (f64::from(a) - f64::from(b)).powi(2))
        .sum::<f64>()
        / PAIR_INPUTS as f64
}

fn update_nearest(
    ranked: &[&Candidate],
    used: &[bool],
    nearest: &mut [f64],
    selected: usize,
) {
    for (index, candidate) in ranked.iter().enumerate() {
        if !used[index] {
            let distance = normalized_squared_distance(candidate, ranked[selected]);
            nearest[index] = nearest[index].min(distance);
        }
    }
}

/// Choose exactly `budget` unique IDs from a bounded pool. Uniform returns a
/// seeded ID ranking. Active uses three fixed cohorts in order: highest
/// predicted risk, nearest .5 (monotonic equivalent to binary entropy), then
/// normalized Euclidean farthest-first from all already selected cases.
/// Integer remainders go to risk, then uncertainty. Squared distances
/// preserve Euclidean distance ordering without a square root. Every tie
/// uses the same fixed seeded-ID ranking. Zero budget is an empty selection
/// after validating the entire pool; invalid data never becomes a label.
pub fn select(
    pool: &[Candidate],
    budget: usize,
    seed: u64,
    active: bool,
) -> Result<Vec<u64>, String> {
    if pool.len() > MAX_POOL || budget > pool.len() {
        return Err("invalid acquisition pool or selection budget".into());
    }
    if pool.iter().any(|candidate| !valid(candidate)) {
        return Err("invalid normalized acquisition features or probability".into());
    }
    let mut ranked: Vec<_> = pool.iter().collect();
    ranked.sort_unstable_by_key(|candidate| (seeded_rank(seed, candidate.id), candidate.id));
    if ranked.windows(2).any(|pair| pair[0].id == pair[1].id) {
        return Err("duplicate acquisition case ID".into());
    }
    if !active || budget == 0 {
        return Ok(ranked
            .iter()
            .take(budget)
            .map(|candidate| candidate.id)
            .collect());
    }

    // Quotas differ by at most one, and their sum is exactly budget.
    // The upper pool bound makes these additions safe.
    let risk_count = (budget + 2) / 3;
    let uncertainty_count = (budget + 1) / 3;
    let diversity_count = budget / 3;
    let mut selected = Vec::with_capacity(budget);
    let mut used = vec![false; ranked.len()];

    let mut risk: Vec<_> = (0..ranked.len()).collect();
    risk.sort_unstable_by(|&a, &b| {
        numeric_cmp(ranked[b].probability, ranked[a].probability).then_with(|| a.cmp(&b))
    });
    for index in risk.into_iter().take(risk_count) {
        used[index] = true;
        selected.push(index);
    }

    let mut uncertainty: Vec<_> = (0..ranked.len()).filter(|&index| !used[index]).collect();
    uncertainty.sort_unstable_by(|&a, &b| {
        numeric_cmp(
            (ranked[a].probability - 0.5).abs(),
            (ranked[b].probability - 0.5).abs(),
        )
        .then_with(|| a.cmp(&b))
    });
    for index in uncertainty.into_iter().take(uncertainty_count) {
        used[index] = true;
        selected.push(index);
    }

    if diversity_count > 0 {
        // Cache each remaining candidate's nearest selected distance.
        // Updating only against each new selected case bounds the work to
        // O(pool * budget * feature width), not repeated all-pairs scans.
        let mut nearest = vec![f64::INFINITY; ranked.len()];
        for &index in &selected {
            update_nearest(&ranked, &used, &mut nearest, index);
        }
        for _ in 0..diversity_count {
            let mut farthest = None;
            // The seeded rank is the iteration order, so exact distance
            // ties retain the first (lowest-ranked) remaining candidate.
            for index in 0..ranked.len() {
                if !used[index] && farthest.is_none_or(|prior| nearest[index] > nearest[prior]) {
                    farthest = Some(index);
                }
            }
            let index = farthest.ok_or("acquisition diversity quota cannot be fulfilled")?;
            used[index] = true;
            selected.push(index);
            update_nearest(&ranked, &used, &mut nearest, index);
        }
    }

    if selected.len() != budget {
        return Err("acquisition quotas did not fulfill the exact budget".into());
    }
    Ok(selected.into_iter().map(|index| ranked[index].id).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn point(id: u64, probability: f64, location: f32) -> Candidate {
        let mut features = [0.0; PAIR_INPUTS];
        features[0] = location;
        Candidate {
            id,
            features,
            probability,
        }
    }

    fn fixture() -> Vec<Candidate> {
        vec![
            point(1, 0.99, 0.0),
            point(2, 0.98, 0.1),
            point(3, 0.5, 0.2),
            point(4, 0.49, 0.3),
            point(5, 0.9, 1.0),
            point(6, 0.8, 0.65),
            point(7, 0.75, 0.35),
            point(8, 0.2, 0.0),
        ]
    }

    fn distinct(ids: &[u64]) -> usize {
        ids.iter().copied().collect::<BTreeSet<_>>().len()
    }

    #[test]
    fn uniform_is_seeded_and_independent_of_valid_features_and_probabilities() {
        let pool = fixture();
        let initial = select(&pool, 5, 17, false).unwrap();
        assert_eq!(initial.len(), 5);
        assert_eq!(distinct(&initial), 5);
        assert_eq!(initial, select(&pool, 5, 17, false).unwrap());
        assert_ne!(initial, select(&pool, 5, 18, false).unwrap());

        let mut changed = pool;
        changed.reverse();
        for (index, candidate) in changed.iter_mut().enumerate() {
            candidate.features = [index as f32 / 7.0; PAIR_INPUTS];
            candidate.probability = index as f64 / 7.0;
        }
        assert_eq!(initial, select(&changed, 5, 17, false).unwrap());
    }

    #[test]
    fn active_fixed_cohorts_and_farthest_first_have_expected_ids() {
        let pool = fixture();
        // Risks 1,2; uncertainty 3,4; diversity distances on first axis:
        // id5 is farthest from {0,.1,.2,.3}, then id6 from the set incl. 1.
        assert_eq!(select(&pool, 6, 17, true).unwrap(), [1, 2, 3, 4, 5, 6]);
        for seed in [0, 7, 177] {
            // No score or distance ties affect this particular selection.
            assert_eq!(select(&pool, 6, seed, true).unwrap(), [1, 2, 3, 4, 5, 6]);
        }
        let mut reversed = pool.clone();
        reversed.reverse();
        assert_eq!(
            select(&pool, 6, 17, true).unwrap(),
            select(&reversed, 6, 17, true).unwrap()
        );
    }

    #[test]
    fn quotas_allocate_remainders_to_risk_then_uncertainty() {
        let pool = fixture();
        for (budget, expected) in [
            (1, vec![1]),
            (2, vec![1, 3]),
            (3, vec![1, 3, 5]),
            (4, vec![1, 2, 3, 5]),
            (5, vec![1, 2, 3, 4, 5]),
            (6, vec![1, 2, 3, 4, 5, 6]),
        ] {
            let selected = select(&pool, budget, 17, true).unwrap();
            assert_eq!(selected, expected);
            assert_eq!(distinct(&selected), budget);
        }
    }

    #[test]
    fn diversity_uses_every_normalized_feature_not_only_first_axis() {
        let mut last_axis = point(4, 0.75, 0.1);
        last_axis.features[PAIR_INPUTS - 1] = 1.0;
        let pool = [
            point(1, 0.99, 0.0),
            point(2, 0.5, 0.1),
            point(3, 0.8, 0.8),
            last_axis,
        ];
        // Farthest from risk and uncertainty cases is last-axis variation.
        assert_eq!(select(&pool, 3, 0, true).unwrap(), [1, 2, 4]);
        let distance = normalized_squared_distance(&pool[1], &last_axis);
        assert_eq!(distance, 1.0 / PAIR_INPUTS as f64);
    }

    #[test]
    fn exact_48_selection_matches_independent_full_distance_oracle() {
        let pool: Vec<_> = (0..96u64)
            .map(|id| Candidate {
                id,
                probability: id as f64 / 95.0,
                features: std::array::from_fn(|j| {
                    ((id * (j as u64 + 3) + (j * j) as u64) % 97) as f32 / 96.0
                }),
            })
            .collect();
        let selected = select(&pool, 48, 0x1234, true).unwrap();
        assert_eq!(selected.len(), 48);
        assert_eq!(distinct(&selected), 48);
        assert_eq!(&selected[..16], &(80..96u64).rev().collect::<Vec<_>>());

        // Recompute the nearest-midpoint priority from the remaining set.
        for index in 16..32 {
            let priority = |id: u64| (pool[id as usize].probability - 0.5).abs();
            let nearest = pool
                .iter()
                .filter(|candidate| !selected[..index].contains(&candidate.id))
                .map(|candidate| priority(candidate.id))
                .fold(f64::INFINITY, f64::min);
            assert_eq!(priority(selected[index]), nearest);
        }

        // Independent, uncached normalized Euclidean oracle. At each
        // diversity step recompute distances to every already-picked case.
        let distance = |a: u64, b: u64| {
            (0..PAIR_INPUTS)
                .map(|j| {
                    let delta = f64::from(pool[a as usize].features[j])
                        - f64::from(pool[b as usize].features[j]);
                    delta * delta / PAIR_INPUTS as f64
                })
                .sum::<f64>()
                .sqrt()
        };
        for index in 32..48 {
            let nearest_to_selected = |id: u64| {
                selected[..index]
                    .iter()
                    .map(|&other| distance(id, other))
                    .fold(f64::INFINITY, f64::min)
            };
            let farthest = pool
                .iter()
                .filter(|candidate| !selected[..index].contains(&candidate.id))
                .map(|candidate| nearest_to_selected(candidate.id))
                .fold(0.0, f64::max);
            assert!((nearest_to_selected(selected[index]) - farthest).abs() < 1e-12);
        }
        let mut reordered = pool;
        reordered.rotate_left(45);
        reordered.reverse();
        assert_eq!(select(&reordered, 48, 0x1234, true).unwrap(), selected);
    }

    #[test]
    fn full_ties_use_seed_rank_for_every_cohort_and_any_input_order() {
        let mut pool: Vec<_> = (0..24).map(|id| point(id, 0.5, 0.25)).collect();
        let uniform = select(&pool, 13, 420, false).unwrap();
        assert_eq!(select(&pool, 13, 420, true).unwrap(), uniform);
        pool.rotate_left(11);
        assert_eq!(select(&pool, 13, 420, true).unwrap(), uniform);
        pool.reverse();
        assert_eq!(select(&pool, 13, 420, true).unwrap(), uniform);
        assert_ne!(select(&pool, 13, 421, true).unwrap(), uniform);
    }

    #[test]
    fn equal_entropy_on_opposite_sides_uses_seed_rank() {
        let pool = [
            point(1, 1.0, 0.0),
            point(2, 0.25, 0.1),
            point(3, 0.75, 0.2),
            point(4, 0.0, 0.5),
        ];
        let tied = [pool[1], pool[2]];
        let expected = select(&tied, 1, 7, false).unwrap()[0];
        assert_eq!(select(&pool, 2, 7, true).unwrap(), [1, expected]);
    }

    #[test]
    fn exact_zero_full_and_maximum_budget_boundaries() {
        assert_eq!(select(&[], 0, 0, true).unwrap(), Vec::<u64>::new());
        assert!(select(&[], 1, 0, false).is_err());
        let pool = fixture();
        for active in [false, true] {
            assert!(select(&pool, 0, 0, active).unwrap().is_empty());
            let all = select(&pool, pool.len(), 0, active).unwrap();
            assert_eq!(distinct(&all), pool.len());
            assert!(pool.iter().all(|candidate| all.contains(&candidate.id)));
            assert!(select(&pool, pool.len() + 1, 0, active).is_err());
        }

        let maximum: Vec<_> = (0..MAX_POOL)
            .map(|id| point(id as u64, 0.5, 0.0))
            .collect();
        assert_eq!(select(&maximum, 1, 0, true).unwrap().len(), 1);
        assert!(select(&vec![maximum[0]; MAX_POOL + 1], 0, 0, false).is_err());
    }

    #[test]
    fn invalid_or_duplicate_input_refuses_entire_pool_even_with_zero_budget() {
        let one = point(1, 0.5, 0.0);
        for active in [false, true] {
            assert!(select(&[one, one], 0, 0, active).is_err());
            assert!(select(&[one, point(1, 0.9, 1.0)], 1, 0, active).is_err());
            for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01, 1.01] {
                assert!(select(
                    &[Candidate { probability: value, ..one }],
                    0, 0, active
                ).is_err());
            }
            for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
                for index in 0..PAIR_INPUTS {
                    let mut bad = point(2, 0.5, 0.0);
                    bad.features[index] = value;
                    assert!(select(&[one, bad], 0, 0, active).is_err());
                }
            }
        }
    }
}
