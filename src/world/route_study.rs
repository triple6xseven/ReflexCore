//! Blind replay of a historical group decision. The request has no field
//! identifiers, held action or held score. Studio joins earlier settlements.
use crate::Result;
use serde::Deserialize;
use std::io::{self, BufRead, Read};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Study {
    costs: [u32; 3],
    // Newest first, [number of groups, final stars, final damage].
    earlier: Vec<[u8; 3]>,
}

impl Study {
    fn choose(&self) -> Result<String> {
        if self.costs.iter().any(|c| !(1..=100_000).contains(c)) || self.earlier.len() > 15 {
            return Err("Invalid route study limits".into());
        }
        let mut history: [Vec<(u8, u8)>; 3] = Default::default();
        for &[groups, stars, damage] in &self.earlier {
            if !(1..=3).contains(&groups)
                || stars > 3
                || damage > 100
                || (stars == 3) != (damage == 100)
                || (stars == 0 && damage >= 50)
                || (stars > 0 && damage == 0)
                || (stars == 2 && damage < 50)
            {
                return Err("Invalid earlier outcome".into());
            }
            history[usize::from(groups - 1)].push((stars, damage));
        }

        // Stable lowest-cost choice until a second split beats it in each
        // of the latest three comparisons, including a star advantage.
        let key = |i: usize| (self.costs[i], i);
        let base = (0..3).min_by_key(|&i| key(i)).unwrap();
        let dominates = |i: usize, j: usize| {
            let a = &history[i];
            let b = &history[j];
            a.len() >= 3
                && b.len() >= 3
                && (0..3).all(|k| a[k] > b[k])
                && (0..3).any(|k| a[k].0 > b[k].0)
        };
        // Require an unambiguous winner among otherwise viable challengers.
        // Partial histories cannot settle disagreement between two of them.
        let mut choices = (0..3).filter(|&i| dominates(i, base));
        let pick = match (choices.next(), choices.next()) {
            (Some(i), Some(j)) if dominates(i, j) => i,
            (Some(i), Some(j)) if dominates(j, i) => j,
            (Some(i), None) => i,
            _ => base,
        };
        let mut damage: Vec<_> = history[pick].iter().map(|x| i32::from(x.1)).collect();
        damage.sort_unstable();
        let n = damage.len();
        let estimate = if n < 3 {
            -1
        } else {
            (damage[(n - 1) / 2] + damage[n / 2]) / 2
        };
        let [a, b, c] = self.costs;
        Ok(format!("RR1 {a} {b} {c} {} {n} {estimate}", pick + 1))
    }
}

fn review(input: impl Read) -> Result<String> {
    // NativeRequest keeps stdin open for cancellation. Consume just one
    // newline-terminated request, never wait for the owner to send EOF.
    let mut line = Vec::new();
    io::BufReader::new(input.take(1025)).read_until(b'\n', &mut line)?;
    if line.len() > 1024 || line.last() != Some(&b'\n') {
        return Err("Expected one bounded route study".into());
    }
    serde_json::from_slice::<Study>(&line)?.choose()
}

pub(super) fn run() -> Result<()> {
    println!("{}", review(io::stdin().lock())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_first_minimum_and_no_answer_key() {
        let line = b"{\"costs\":[20,17,17],\"earlier\":[]}\n";
        assert_eq!(review(&line[..]).unwrap(), "RR1 20 17 17 2 0 -1");
        assert!(review(&line[..line.len() - 1]).is_err());
        assert!(review(&[b' '; 1025][..]).is_err());
        let revealed = b"{\"costs\":[1,2,3],\"earlier\":[],\"stars\":3}\n";
        assert!(review(&revealed[..]).is_err());
    }

    #[test]
    fn an_outstanding_trial_does_not_displace_three_recent_pairs() {
        let mut study = Study {
            costs: [50, 80, 110],
            earlier: vec![[2, 2, 80], [1, 1, 55], [2, 2, 90], [1, 2, 86], [2, 3, 100]],
        };
        assert_eq!(study.choose().unwrap(), "RR1 50 80 110 1 2 -1");
        study.earlier.push([1, 2, 98]);
        assert_eq!(study.choose().unwrap(), "RR1 50 80 110 2 3 90");
        study.earlier.extend([[2, 1, 21], [1, 3, 100]]);
        assert_eq!(study.choose().unwrap(), "RR1 50 80 110 2 4 85");
        study.earlier.insert(0, [1, 3, 100]);
        assert_eq!(study.choose().unwrap(), "RR1 50 80 110 1 5 98");
    }

    #[test]
    fn disagreement_and_impossible_finals() {
        let mut study = Study {
            costs: [1, 2, 3],
            earlier: [[1, 0, 40], [2, 2, 92], [3, 2, 90]].repeat(3),
        };
        // Both beat one group. Neither improves stars over the other.
        assert_eq!(study.choose().unwrap(), "RR1 1 2 3 1 3 40");
        study.earlier[1] = [2, 3, 100];
        assert_eq!(study.choose().unwrap(), "RR1 1 2 3 2 3 92");
        for bad in [[0, 0, 5], [2, 2, 23], [2, 1, 100], [3, 3, 99], [1, 0, 50]] {
            study.earlier[1] = bad;
            assert!(study.choose().is_err());
        }
        study.earlier = vec![[2, 0, 15]; 16];
        assert!(study.choose().is_err());
        study.earlier.clear();
        study.costs[1] = 0;
        assert!(study.choose().is_err());
    }
}
