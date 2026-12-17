//! Run the current observer's what-if comparison on a reduced recording.
//! The caller deliberately omits old routes, clocks of actual play, outcomes,
//! window identity and source pixels. The output cannot enter the live owner.
use super::{
    compare,
    strategy::{outlook::Adjustment, Replan},
    Comparison,
};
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

fn valid_masks(rows: &[[u32; 3]; 16]) -> bool {
    let count = |slot: usize| rows.iter().map(|r| r[slot].count_ones()).sum::<u32>();
    rows.iter().flatten().all(|n| *n < 1 << 30) && count(0) > 0 && count(1) <= 80 && count(2) <= 64
}

fn same_perimeter(now: &[[u32; 3]; 16], old: &[[u32; 3]; 16]) -> bool {
    let (mut both, mut any) = (0, 0);
    for (a, b) in now.iter().zip(old) {
        both += (a[0] & b[0]).count_ones();
        any += (a[0] | b[0]).count_ones();
    }
    2 * both >= any
}

impl Scan {
    fn valid(&self, index: usize, prev: Option<&Self>) -> bool {
        self.ms <= 220_000
            && (1..=3).contains(&self.tracked)
            && (self.pitch == 0 || (295..=870).contains(&self.pitch))
            && (index > 0 || self.ms == 0 && self.tracked == 1)
            && prev.is_none_or(|p| self.ms > p.ms && self.tracked <= p.tracked + 1)
            && valid_masks(&self.rows)
    }

    fn follows(&self, prev: &Self) -> bool {
        // Only a geometrical hypothesis survives between frames. Do not bind
        // across a gap, changed scale or a displaced perimeter.
        if self.ms - prev.ms > 1_800 || self.pitch.abs_diff(prev.pitch) > 10 {
            return false;
        }
        same_perimeter(&self.rows, &prev.rows)
    }
}

// The diagram is deliberately coarse. Cell numbers are one-based in
// row order, preserving which group went with each entry. A recording
// has no observed label. Its quantity is always a counterfactual.
#[derive(Serialize)]
pub(super) struct Feedback {
    label: Option<u8>,
    count: u16,
    held: u16,
    groups: [u16; 3],
    cells: [u16; 3],
    bearings: [u8; 3],
    solo: u16,
    compared: u8,
    chosen: [u32; 3],
    incoming: Option<[u32; 3]>,
    single: Option<[u32; 3]>,
    displaced: Option<[u32; 3]>,
}

impl Feedback {
    pub(super) fn from_plan(p: &Adjustment, label: Option<u8>) -> Self {
        Self {
            label,
            count: p.count,
            held: p.held,
            groups: p.groups,
            cells: p.cells,
            bearings: p.bearings,
            solo: p.solo,
            compared: p.compared,
            chosen: p.chosen,
            incoming: p.incoming,
            single: p.single,
            displaced: p.displaced,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Counter {
    first: u64,
    ordinal: u8,
    count: u16,
    label: u8,
}

// A stopped field test begins with an already confirmed observation.
// Preserve the captured intervals and sequence numbers. No invented FS1
// warm-up frames, action coordinates or previous choices enter this path.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    seq: u64,
    elapsed_100ns: u64,
    pitch: u16,
    rows: [[u32; 3]; 16],
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Policy {
    Immediate,
    Wait,
    Stack { count: u16, labels: [u8; 6] },
    Adjust { observed: [Counter; 6] },
    // An operator-supplied quantity has no label. It cannot authorize
    // using a mismatched or unavailable observed stack.
    WhatIf { count: u16 },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldTest {
    views: [View; 6],
    policy: Policy,
}

impl FieldTest {
    fn evaluate(&self) -> Result<Vec<Option<Comparison>>> {
        let stack = match &self.policy {
            Policy::WhatIf { count } => {
                if !(2..=999).contains(count) {
                    return Err("Invalid hypothetical count".into());
                }
                Some((*count, None))
            }
            Policy::Stack { count, labels } => {
                if !(2..=999).contains(count) || labels.iter().any(|n| !(1..=48).contains(n)) {
                    return Err("Invalid observed quantity".into());
                }
                Some((*count, Some(*labels)))
            }
            Policy::Adjust { observed } => {
                let first = &observed[0];
                if first.first == 0
                    || first.first >= self.views[0].seq
                    || !(1..=48).contains(&first.ordinal)
                    || !(2..=999).contains(&first.count)
                    || observed.iter().any(|q| {
                        !(1..=48).contains(&q.label)
                            || (q.first, q.ordinal, q.count)
                                != (first.first, first.ordinal, first.count)
                    })
                {
                    return Err("Inconsistent counter identity".into());
                }
                Some((
                    first.count,
                    Some(std::array::from_fn(|i| observed[i].label)),
                ))
            }
            _ => None,
        };
        if self.views[0].elapsed_100ns != 0
            || self
                .views
                .iter()
                .any(|s| s.seq == 0 || !(295..=870).contains(&s.pitch) || !valid_masks(&s.rows))
            || self.views.windows(2).any(|p| {
                let (a, b) = (&p[0], &p[1]);
                b.seq <= a.seq
                    || !matches!(
                        b.elapsed_100ns.checked_sub(a.elapsed_100ns),
                        Some(1..=18_000_000)
                    )
                    || a.pitch.abs_diff(b.pitch) > 10
                    || !same_perimeter(&a.rows, &b.rows)
            })
        {
            return Err("Inconsistent field test".into());
        }
        let mut planner = match self.policy {
            Policy::Wait => Replan::with_confirmation(),
            Policy::Adjust { .. } | Policy::WhatIf { .. } => Replan::with_adjustment(),
            _ => Replan::default(),
        };
        Ok(self
            .views
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let item = stack.and_then(|(count, labels)| labels.map(|ids| (ids[i], count)));
                planner
                    .forecast_stack(s.seq, &s.rows, stack.map(|(n, _)| n))
                    .map(|(e, p)| compare(&e, p, item))
            })
            .collect())
    }
}

// Existing arrays retain the ordinary strategy. Only an explicit replay
// request can select the experimental rule. The digest includes that choice.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Request {
    Immediate(Vec<Scan>),
    Confirm {
        two_view_reserve: Vec<Scan>,
    },
    Stopped {
        field_test: Box<FieldTest>,
    },
    Scenario {
        hypothetical_count: u16,
        recording: Vec<Scan>,
    },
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
    let digest = format!("{:X}", Sha256::digest(&line));
    let (clip, new_plan, count): (_, fn() -> Replan, _) = match serde_json::from_slice(&line)? {
        Request::Stopped { field_test } => {
            return Ok(Reply {
                digest,
                estimates: field_test.evaluate()?,
            });
        }
        Request::Immediate(rows) => (rows, Replan::default, None),
        Request::Confirm { two_view_reserve } => {
            (two_view_reserve, Replan::with_confirmation, None)
        }
        Request::Scenario {
            hypothetical_count,
            recording,
        } => {
            if !(2..=999).contains(&hypothetical_count) {
                return Err("Invalid hypothetical count".into());
            }
            (recording, Replan::with_adjustment, Some(hypothetical_count))
        }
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
            let seq = (i + 1) as u64;
            match count {
                Some(_) => planner.forecast_stack(seq, &s.rows, count),
                None => planner.forecast(seq, &s.rows),
            }
            .map(|(e, p)| compare(&e, p, None))
        } else {
            None
        };
        estimates.push(result);
        previous = Some(s);
    }
    Ok(Reply { digest, estimates })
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
    fn stopped_field_binds_the_quantity_to_each_observed_view() {
        let send = |v: &serde_json::Value| review((v.to_string() + "\n").as_bytes());
        let masks = observations()[2]["rows"].clone();
        let frames: Vec<_> = (0..6)
            .map(|i| {
                json!({
                    "seq": 51 + i * 4, "elapsed_100ns": i * 4_000_000, "pitch": 445, "rows": masks
                })
            })
            .collect();
        let mut req = json!({"field_test":{"views":frames,"policy":"immediate"}});
        let normal = send(&req).unwrap();
        req["field_test"]["policy"] = json!("wait");
        let later = send(&req).unwrap();
        assert_ne!(normal.digest, later.digest);
        req["field_test"]["policy"] = json!({"stack":{"count":2,"labels":[3,4,3,2,1,1]}});
        let actual = send(&req).unwrap();
        assert_ne!(normal.digest, actual.digest);
        for (i, p) in actual.estimates.iter().enumerate() {
            let p = p.as_ref().unwrap();
            let stock = p.capacity.as_ref().unwrap();
            assert_eq!(stock.label, [3, 4, 3, 2, 1, 1][i]);
            assert_eq!((stock.count, stock.held, stock.groups), (2, 1, [1, 0, 0]));
            assert_eq!(p.selected, normal.estimates[i].as_ref().unwrap().selected);
            assert!(normal.estimates[i].as_ref().unwrap().capacity.is_none());
            if i > 0 {
                let arrival = p.frozen.as_ref().unwrap();
                assert_eq!(
                    (arrival.anchor, arrival.previous),
                    (51, 51 + 4 * (i as u64 - 1))
                );
            }
        }
        for (key, value) in [
            ("count", json!(1)),
            ("count", json!(1000)),
            ("labels", json!([1, 1, 1, 0, 1, 1])),
            ("labels", json!([2, 1, 2, 1, 3, 49])),
        ] {
            let mut bad = req.clone();
            bad["field_test"]["policy"]["stack"][key] = value;
            assert!(send(&bad).is_err());
        }
        for (key, value) in [
            ("seq", json!(51)),
            ("elapsed_100ns", json!(18_000_001)),
            ("pitch", json!(456)),
            ("tracked", json!(3)),
            ("outcome", json!(1)),
        ] {
            let mut bad = req.clone();
            bad["field_test"]["views"][1][key] = value;
            assert!(send(&bad).is_err());
        }
        let mut bad = req.clone();
        bad["field_test"]["views"][2]["rows"][1][0] = json!(1 << 30);
        assert!(send(&bad).is_err());
        for i in 0..16 {
            bad["field_test"]["views"][2]["rows"][i][0] = json!(1);
        }
        assert!(send(&bad).is_err());
        req["field_test"]["views"].as_array_mut().unwrap().pop();
        assert!(send(&req).is_err());
    }

    #[test]
    fn adjust_scores_previous_whole_groups_before_selecting_another_route() {
        let run = |clip: &[serde_json::Value], count| {
            let input = json!({"hypothetical_count":count,"recording":clip});
            review((input.to_string() + "\n").as_bytes())
        };
        let mut frames = observations();
        frames.truncate(4);
        let mut east = frames[3].clone();
        east["ms"] = json!(1000);
        east["rows"][7][2] = json!((1 << 4) | (1 << 23));
        for y in 6..10 {
            east["rows"][y][1] = json!(1 << 21);
        }
        frames.push(east.clone());
        let forecast = run(&frames, 2).unwrap();
        let change = forecast.estimates[4]
            .as_ref()
            .unwrap()
            .adjustment
            .as_ref()
            .unwrap();
        assert_eq!(
            (change.groups, change.held, change.cells),
            ([1, 0, 0], 1, [234, 0, 0])
        );
        assert_eq!(change.incoming, change.single);
        assert!(change.chosen[1] < change.incoming.unwrap()[1]);
        assert!(change.displaced.is_none() && change.label.is_none());

        // The shifted site index cannot change the identity of the east
        // entry. The west group we could have kept must still be scored.
        east["ms"] = json!(1250);
        east["rows"][0][2] = json!(1);
        frames.push(east);
        let pair = run(&frames, 2).unwrap();
        let arrival = pair.estimates[5]
            .as_ref()
            .unwrap()
            .adjustment
            .as_ref()
            .unwrap();
        assert_eq!(arrival.incoming, Some(change.chosen));
        assert_eq!(arrival.single, arrival.incoming);
        assert_eq!(arrival.displaced, change.incoming);
        assert!(pair.estimates[5].as_ref().unwrap().capacity.is_none());
        let decision = serde_json::to_string(&forecast.estimates[4]).unwrap();

        // Remove the previous target but keep the displaced alternative.
        // This is a new proposal after an unavailable approach, not a win.
        frames[5]["rows"][7][2] = json!(1 << 4);
        frames[5]["rows"][0][2] = json!(0);
        let missing = run(&frames, 2).unwrap();
        assert_eq!(
            serde_json::to_string(&missing.estimates[4]).unwrap(),
            decision
        );
        let lost = missing.estimates[5]
            .as_ref()
            .unwrap()
            .adjustment
            .as_ref()
            .unwrap();
        assert!(lost.incoming.is_none() && lost.single.is_none());
        assert_eq!(lost.displaced, change.incoming);

        // Independently remove the alternative, then both frozen entries.
        // Neither the new route nor the follow-up can rewrite the earlier pick.
        for east_survives in [true, false] {
            frames[5]["rows"][7][2] = json!(if east_survives { 1 << 23 } else { 1 << 12 });
            let partial = run(&frames, 2).unwrap();
            assert_eq!(
                serde_json::to_string(&partial.estimates[4]).unwrap(),
                decision
            );
            let next = partial.estimates[5]
                .as_ref()
                .unwrap()
                .adjustment
                .as_ref()
                .unwrap();
            assert_eq!(next.incoming, east_survives.then_some(change.chosen));
            assert_eq!(next.single, next.incoming);
            assert!(next.displaced.is_none());
        }
        frames[5]["ms"] = json!(4000);
        let gap = run(&frames, 2).unwrap();
        let new = gap.estimates[5].as_ref().unwrap();
        assert!(new.recheck.is_none() && new.adjustment.as_ref().unwrap().displaced.is_none());
        assert!(run(&frames, 1).is_err() && run(&frames, 1000).is_err());
    }

    #[test]
    fn quantity_study_rejects_an_alias_or_changed_count_and_retains_reserve() {
        let send = |v: &serde_json::Value| review((v.to_string() + "\n").as_bytes());
        let mut masks = observations()[2]["rows"].clone();
        masks[7][2] = json!((1 << 4) | (1 << 23));
        let frames: Vec<_> = (0..6)
            .map(|i| json!({"seq":31+i, "elapsed_100ns":i*2_500_000,"pitch":445,"rows":masks}))
            .collect();
        let counters: Vec<_> = (0..6)
            .map(|i| json!({"first":17,"ordinal":4,"label":2+i,"count":27}))
            .collect();
        let request =
            json!({"field_test":{"views":frames,"policy":{"adjust":{"observed":counters}}}});
        let reply = send(&request).unwrap();
        let first = reply.estimates[0]
            .as_ref()
            .unwrap()
            .adjustment
            .as_ref()
            .unwrap();
        for (i, p) in reply.estimates.iter().enumerate() {
            let a = p.as_ref().unwrap().adjustment.as_ref().unwrap();
            assert_eq!(a.label, Some(i as u8 + 2));
            assert_eq!(a.groups.iter().sum::<u16>() + a.held, 27);
            assert_eq!(
                (a.held, a.groups, a.cells),
                (first.held, first.groups, first.cells)
            );
            assert_eq!(a.incoming, (i > 0).then_some(first.chosen));
            assert!(a.displaced.is_none() && a.chosen[2] <= 4);
        }
        for (key, value) in [("count", 26), ("ordinal", 3), ("first", 18), ("label", 49)] {
            let mut bad = request.clone();
            bad["field_test"]["policy"]["adjust"]["observed"][5][key] = json!(value);
            assert!(send(&bad).is_err());
        }

        let mut simulated = request.clone();
        let data = &mut simulated["field_test"];
        data["policy"] = json!({"what_if":{"count":27}});
        let alternative = send(&simulated).unwrap();
        assert_ne!(reply.digest, alternative.digest);
        for (observed, trial) in reply.estimates.iter().zip(alternative.estimates.iter()) {
            let prediction = trial.as_ref().unwrap();
            let a = prediction.adjustment.as_ref().unwrap();
            let b = observed.as_ref().unwrap().adjustment.as_ref().unwrap();
            assert!(a.label.is_none() && prediction.capacity.is_none());
            assert_eq!(
                (a.groups, a.cells, a.incoming),
                (b.groups, b.cells, b.incoming)
            );
        }
        for policy in [
            json!({"what_if":{"count":1}}),
            json!({"what_if":{"count":1000}}),
            json!({"what_if":{"count":2,"observed":counters}}),
            json!({"what_if":{"count":2},"adjust":{"observed":counters}}),
        ] {
            simulated["field_test"]["policy"] = policy;
            assert!(send(&simulated).is_err());
        }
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
