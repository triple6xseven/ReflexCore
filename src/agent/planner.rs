//! One deterministic shortest-path search for Goal, Flow and the skill registry.
//! Equal costs prefer fewer hops, then state name and skill ID.
use super::{validate, Goal, Result};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

pub(super) fn plan(goal: &Goal) -> Result<Vec<usize>> {
    validate(goal)?;
    let edges: Vec<_> = goal
        .skills
        .iter()
        .map(|s| (s.id.as_str(), s.from.as_str(), s.to.as_str(), s.cost))
        .collect();
    plan_edges(&goal.initial_state, &goal.goal_state, &edges)
}

pub(crate) fn plan_edges(
    initial: &str,
    target: &str,
    skills: &[(&str, &str, &str, u32)],
) -> Result<Vec<usize>> {
    if initial == target {
        return Ok(Vec::new());
    }
    let mut best = HashMap::from([(initial, (0u64, 0usize))]);
    let mut predecessor: HashMap<&str, (&str, usize)> = HashMap::new();
    let mut queue = BinaryHeap::from([Reverse((0u64, 0usize, initial))]);

    let mut indexes: Vec<usize> = (0..skills.len()).collect();
    indexes.sort_by(|&left, &right| skills[left].0.cmp(skills[right].0));

    let mut outgoing: HashMap<&str, Vec<usize>> = HashMap::new();
    for index in indexes {
        outgoing.entry(skills[index].1).or_default().push(index);
    }
    while let Some(Reverse((cost, hops, state))) = queue.pop() {
        if best.get(state) != Some(&(cost, hops)) {
            continue;
        }
        if state == target {
            break;
        }
        let Some(edges) = outgoing.get(state) else {
            continue;
        };
        for &index in edges {
            let (_, _, to, edge_cost) = skills[index];
            let next_cost = cost + u64::from(edge_cost);
            let next_hops = hops + 1;
            let candidate = (next_cost, next_hops);
            if best.get(to).is_none_or(|old| candidate < *old) {
                best.insert(to, candidate);
                predecessor.insert(to, (state, index));
                queue.push(Reverse((next_cost, next_hops, to)));
            }
        }
    }
    if !best.contains_key(target) {
        return Err("No verified skill path reaches the requested goal".into());
    }
    let mut path = Vec::new();
    let mut cursor = target;
    while cursor != initial {
        let (previous, index) = predecessor
            .get(cursor)
            .ok_or("Planner predecessor chain is incomplete")?;
        path.push(*index);
        cursor = previous;
    }
    path.reverse();
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_equal_costs_ignore_declaration_order() {
        let mut edges = [("b", "start", "end", 2), ("a", "start", "end", 2)];
        assert_eq!(plan_edges("start", "end", &edges).unwrap(), [1]);
        edges.reverse();
        assert_eq!(plan_edges("start", "end", &edges).unwrap(), [0]);
    }
}
