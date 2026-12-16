//! Run the current observer's what-if comparison on a reduced recording.
//! The caller deliberately omits old routes, clocks of actual play, outcomes,
//! window identity and source pixels. The output cannot enter the live owner.
use super::{compare, strategy::Replan, Comparison};
use crate::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, BufRead, Read};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scan {
    ms: u32,
    tracked: u8,
    pitch: u16,
    rows: [[u32; 3]; 16],
}

impl Scan {
    fn valid(&self, index: usize, prev: Option<&Self>) -> bool {
        let count = |slot: usize| {
            self.rows
                .iter()
                .map(|r: &[u32; 3]| r[slot].count_ones())
                .sum::<u32>()
        };
        self.ms <= 220_000
            && (1..=3).contains(&self.tracked)
            && (self.pitch == 0 || (295..=870).contains(&self.pitch))
            && (index > 0 || self.ms == 0 && self.tracked == 1)
            && prev.is_none_or(|p| self.ms > p.ms && self.tracked <= p.tracked + 1)
            && self.rows.iter().flatten().all(|n| *n < 1 << 30)
            && count(0) > 0
            && count(1) <= 80
            && count(2) <= 64
    }

    fn follows(&self, prev: &Self) -> bool {
        // Only a geometrical hypothesis survives between frames. Do not bind
        // across a gap, changed scale or a displaced perimeter.
        if self.ms - prev.ms > 1_800 || self.pitch.abs_diff(prev.pitch) > 10 {
            return false;
        }
        let (mut both, mut any) = (0, 0);
        for (now, old) in self.rows.iter().zip(&prev.rows) {
            both += (now[0] & old[0]).count_ones();
            any += (now[0] | old[0]).count_ones();
        }
        2 * both >= any
    }
}

// Existing arrays retain the ordinary strategy. Only an explicit replay
// request can select the experimental rule. The digest includes that choice.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Request {
    Immediate(Vec<Scan>),
    Confirm { two_view_reserve: Vec<Scan> },
}

#[derive(Serialize)]
struct Reply {
    digest: String,
    estimates: Vec<Option<Comparison>>,
}

fn review(input: impl Read) -> Result<Reply> {
    const LIMIT: u64 = 192 * 1024;
    let mut line = Vec::new();
    io::BufReader::new(input.take(LIMIT + 1)).read_until(b'\n', &mut line)?;
    if line.len() as u64 > LIMIT || line.pop() != Some(b'\n') {
        return Err("Expected one bounded recording".into());
    }
    let (clip, new_plan): (_, fn() -> Replan) = match serde_json::from_slice(&line)? {
        Request::Immediate(rows) => (rows, Replan::default),
        Request::Confirm { two_view_reserve } => (two_view_reserve, Replan::with_confirmation),
    };
    if !(3..=256).contains(&clip.len()) {
        return Err("Invalid recording length".into());
    }
    let mut planner = new_plan();
    let mut estimates = Vec::with_capacity(clip.len());
    let mut previous = None;
    for (i, s) in clip.iter().enumerate() {
        if !s.valid(i, previous) {
            return Err("Invalid recorded observation".into());
        }
        let ready = s.tracked == 3 && s.pitch != 0;
        if !ready || !previous.is_some_and(|p| s.follows(p)) {
            planner = new_plan()
        }
        let result = if ready {
            planner
                .forecast((i + 1) as u64, &s.rows)
                .map(|(e, p)| compare(&e, p, None))
        } else {
            None
        };
        estimates.push(result);
        previous = Some(s);
    }
    Ok(Reply {
        digest: format!("{:X}", Sha256::digest(&line)),
        estimates,
    })
}

pub(crate) fn review_scan() -> Result<()> {
    let reply = review(io::stdin().lock())?;
    println!("{}", serde_json::to_string(&reply)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn observations() -> Vec<serde_json::Value> {
        let mut rows = [[0u32; 3]; 16];
        for row in &mut rows {
            row[0] = (1 << 5) | (1 << 22);
        }
        for row in &mut rows[6..10] {
            row[1] = 1 << 12;
        }
        let shot = |i: u32, rows: [[u32; 3]; 16]| json!({"ms":i*250,"tracked":(i+1).min(3),"pitch":445,"rows":rows});
        let mut clip = vec![shot(0, rows), shot(1, rows)];
        rows[7][2] = 1 << 4;
        clip.extend([shot(2, rows), shot(3, rows)]);
        rows[7][2] = 1 << 23;
        clip.push(shot(4, rows));
        clip.push(shot(15, rows));
        clip
    }

    fn run(steps: &[serde_json::Value]) -> Result<Reply> {
        let line = serde_json::to_string(steps)? + "\n";
        review(line.as_bytes())
    }

    #[test]
    fn a_slower_reserve_must_earn_its_gain_on_two_views() {
        fn delayed(rows: &[serde_json::Value]) -> Result<Reply> {
            let line = json!({"two_view_reserve":rows}).to_string() + "\n";
            review(line.as_bytes())
        }
        let mut frames = observations();
        frames.truncate(4);
        for shot in &mut frames {
            for y in 6..10 {
                shot["rows"][y][1] = json!(0);
            }
            shot["rows"][7][1] = json!((1 << 5) | (1 << 9) | (1 << 13) | (1 << 17));
        }
        // One approach, eight features and 25 cells of travel. At the
        // one-group horizon of 625 + 8 * 28 = 849, a replacement can
        // finish once at 476 + 222 + 125 but never at 472 + 222 + 250.
        let mut larger = frames[3].clone();
        larger["ms"] = json!(1000);
        larger["rows"][7][1] = json!(
            frames[3]["rows"][7][1].as_u64().unwrap()
                | (1 << 21)
                | (1 << 24)
                | (1 << 27)
                | (1 << 29)
        );
        frames.push(larger.clone());
        let immediate = run(&frames).unwrap();
        let early = delayed(&frames).unwrap();
        assert_ne!(immediate.digest, early.digest);
        let base = immediate.estimates[4].as_ref().unwrap();
        assert!(base.confirmation.is_none());
        assert_eq!(base.recovery.as_ref().unwrap().shares[3], 20);
        let p = early.estimates[4].as_ref().unwrap();
        let wait = p.confirmation.as_ref().unwrap();
        assert!(!wait.confirmed && p.retained);
        assert_eq!((wait.covered, wait.work[0], wait.shares[3]), (1, 881, 20));
        let kept = p.recovery.as_ref().unwrap();
        assert_eq!((kept.covered, kept.work[0], kept.shares[3]), (0, 849, 10));
        assert_eq!(kept.fallback, [0; 3]);
        larger["ms"] = json!(1250);
        frames.push(larger.clone());
        let later = delayed(&frames).unwrap();
        let p = later.estimates[5].as_ref().unwrap();
        let pair = p.frozen.as_ref().unwrap();
        assert!(p.confirmation.as_ref().unwrap().confirmed);
        assert_eq!(pair.deferred, Some(wait.work));
        assert!(pair.hold.is_none());
        assert_eq!(pair.prior_coverage, Some(0));
        let ordinary = run(&frames).unwrap();
        let paired = ordinary.estimates[5]
            .as_ref()
            .unwrap()
            .frozen
            .as_ref()
            .unwrap();
        assert_eq!(paired.prior_coverage, Some(1));
        assert_eq!(p.recovery.as_ref().unwrap().work, wait.work);
        // A transient advantage must expire, including during a gap.
        frames[5] = frames[3].clone();
        frames[5]["ms"] = json!(1250);
        larger["ms"] = json!(1500);
        frames.push(larger);
        let transient = delayed(&frames).unwrap();
        assert!(transient.estimates[5]
            .as_ref()
            .unwrap()
            .confirmation
            .is_none());
        assert!(
            !transient.estimates[6]
                .as_ref()
                .unwrap()
                .confirmation
                .as_ref()
                .unwrap()
                .confirmed
        );
        frames[6]["ms"] = json!(3750);
        let reset = delayed(&frames).unwrap();
        let opening = reset.estimates[6].as_ref().unwrap();
        assert!(opening.confirmation.is_none() && opening.recheck.is_none());
        assert_eq!(opening.recovery.as_ref().unwrap().shares[3], 20);
    }

    #[test]
    fn only_a_real_revision_can_be_scored_on_the_following_view() {
        let mut frames = observations();
        // Keep the west entry, add an east entry next to the newly observed
        // patches. Expect a switch, then evaluate it on a separate view.
        frames.truncate(5);
        frames[4]["rows"][7][2] = json!((1 << 4) | (1 << 23));
        for y in 6..10 {
            frames[4]["rows"][y][1] = json!(1 << 21);
        }
        let mut next = frames[4].clone();
        next["ms"] = json!(1250);
        frames.push(next);
        let mut last = frames[5].clone();
        last["ms"] = json!(1500);
        frames.push(last);
        let before = run(&frames[..5]).unwrap();
        let change = before.estimates[4].as_ref().unwrap();
        assert!(!change.retained);
        assert!(change.frozen.as_ref().unwrap().hold.is_none());
        let data = run(&frames).unwrap();
        let scored = data.estimates[5].as_ref().unwrap();
        let pair = scored.frozen.as_ref().unwrap();
        assert_eq!(pair.previous, 5);
        assert_eq!(pair.hold, Some(pair.work));
        assert!(scored.recheck.unwrap()[1] < pair.work[1]);
        assert!(data.estimates[6]
            .as_ref()
            .unwrap()
            .frozen
            .as_ref()
            .unwrap()
            .hold
            .is_none());

        // Losing the alternative is not a win. A gap loses the comparison.
        frames[5]["rows"][7][2] = json!(1 << 23);
        let missing = run(&frames[..6]).unwrap();
        assert_eq!(
            missing.estimates[4].as_ref().unwrap().diagram,
            change.diagram
        );
        assert_eq!(
            missing.estimates[5]
                .as_ref()
                .unwrap()
                .frozen
                .as_ref()
                .unwrap()
                .hold,
            Some([0, 0])
        );
        frames[5]["ms"] = json!(4000);
        assert!(run(&frames[..6]).unwrap().estimates[5]
            .as_ref()
            .unwrap()
            .frozen
            .is_none());
    }

    #[test]
    fn rechecks_only_a_present_approach_on_the_same_recording() {
        let mut frames = observations();
        let data = run(&frames).unwrap().estimates;
        assert!(data[0].is_none() && data[1].is_none());
        let pick = |i: usize| data[i].as_ref().unwrap();
        assert_eq!(pick(2).diagram[7][4], 1 << 4);
        assert!(pick(2).recheck.is_none() && pick(2).frozen.is_none());
        let control = pick(3).frozen.as_ref().unwrap();
        assert_eq!((control.anchor, control.previous), (3, 3));
        assert_eq!(Some(control.work), pick(3).recheck);
        assert!(pick(3).recheck.is_some_and(|cost| cost[0] > 0));
        assert_eq!(pick(4).recheck, Some([0, 0]));
        assert_eq!(pick(4).diagram[7][4], 1 << 23);
        assert_eq!(pick(4).frozen.as_ref().unwrap().work, [0, 0]);
        assert!(pick(5).recheck.is_none() && pick(5).frozen.is_none());
        // The new entry persists. Only the adaptive proposal can bind now.
        let mut moved = frames[4].clone();
        moved["ms"] = json!(1250);
        let mut follow = frames[..5].to_vec();
        follow.push(moved);
        let checked = run(&follow).unwrap();
        let later = checked.estimates[5].as_ref().unwrap();
        let fixed = later.frozen.as_ref().unwrap();
        assert_eq!((fixed.anchor, fixed.previous, fixed.work), (3, 5, [0, 0]));
        assert!(later.recheck.is_some_and(|cost| cost[0] > 0));
        frames[3]["pitch"] = json!(0);
        let b = run(&frames).unwrap().estimates;
        assert!(b[3].is_none() && b[4].as_ref().unwrap().recheck.is_none());
    }

    #[test]
    fn rejects_answer_keys_invalid_order_and_invented_cells() {
        let mut a = observations();
        a[4]["result"] = json!(100);
        assert!(run(&a).is_err());
        let mut a = observations();
        a[4]["rows"][5][1] = json!(1u32 << 30);
        assert!(run(&a).is_err());
        let mut a = observations();
        a[3]["ms"] = a[2]["ms"].clone();
        assert!(run(&a).is_err());
        assert!(review(&[b' '; 192 * 1024 + 1][..]).is_err());
    }
}
