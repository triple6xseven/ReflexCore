//! Tooling only: checks frozen Python binary64 outputs and policy choices.
use advisory::*;
use std::io::{self, BufRead};
fn field(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s, 16).expect("hex binary64"))
}
fn main() {
    let domain = std::env::args().nth(1).expect("adapter");
    let accounting = match domain.as_str() {
        "file" => "study31-file-logical-work-v1",
        "sql" => "study31-sql-logical-work-v1",
        _ => panic!("unrecognized adapter"),
    };
    let p = Profile {
        adapter: domain.as_str(),
        accounting,
        continuation: "owner-qualified-fixture-plan-refresh",
        candidate: "warm-conservative-v1",
    };
    let input = io::stdin();
    let mut lines = input.lock().lines();
    let line = lines.next().unwrap().unwrap();
    let m: Vec<_> = line.split_whitespace().map(field).collect();
    assert_eq!(m.len(), 28);
    let a = Artifact {
        feature_schema: FEATURE_SCHEMA,
        model_schema: MODEL_SCHEMA,
        utility_schema: UTILITY_SCHEMA,
        profile: p,
        completion: m[..13].try_into().unwrap(),
        work: m[13..26].try_into().unwrap(),
        residual: m[26],
        margin: Some(m[27]),
    };
    // Parent verifies the immutable reference file before this process.
    let f = load(Some(&a), &a).unwrap();
    let mut n = 0;
    let mut positive = 0;
    for line in lines {
        let line = line.unwrap();
        let t: Vec<_> = line.split_whitespace().collect();
        assert_eq!(t.len(), 12);
        let x = core::array::from_fn(|i| field(t[i + 1]));
        let d = Decision {
            run: "fixture",
            session: "fixture",
            generation: 1,
            goal: "qualification",
            clock: "logical",
            last_attempt: n,
            cutoff: 100,
        };
        let e = Evidence {
            decision: d,
            feature_schema: FEATURE_SCHEMA,
            profile: p,
            captured: 90,
            available: 100,
            features: Some(x),
        };
        let mut g = Gate {
            decision: d,
            expected: p,
            status: Status::Eligible,
            max_age_ticks: 10,
            continuation_applicable: true,
            offer: ReadOffer {
                permitted: true,
                remaining_reads: 1,
                remaining_units: 1,
                max_units: Some(1),
            },
        };
        // Isolated fixture-only open gate compares numeric heads even in a row
        // marked inadmissible. The decision below is separately tested with
        // actual predecision admissibility, including false. Neither call acts.
        let s = match advise(Some(&f), g, e) {
            Advisory::WouldObserveOnce(v) | Advisory::NoExtraRead(v) => v,
            r => panic!("unexpected {r:?}"),
        };
        assert_eq!(
            s.delta_completion.to_bits(),
            field(t[9]).to_bits(),
            "completion {n}"
        );
        assert_eq!(s.delta_work.to_bits(), field(t[10]).to_bits(), "work {n}");
        g.offer.permitted = match t[0] {
            "0" => false,
            "1" => true,
            _ => panic!("bad admission"),
        };
        let actual = matches!(advise(Some(&f), g, e), Advisory::WouldObserveOnce(_));
        assert_eq!(
            actual,
            match t[11] {
                "0" => false,
                "1" => true,
                _ => panic!("bad frozen selection"),
            },
            "choice {n}"
        );
        positive += u32::from(actual);
        n += 1
    }
    println!("{n} {positive}");
}
