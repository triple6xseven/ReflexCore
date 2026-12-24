#[cfg(not(feature = "count-alloc"))]
use portable_model_abi::ORDERS;
use portable_model_abi::{read_bounded, sha, Panel};
use prepared_portable_scorer::*;
use serde_json::json;
#[cfg(not(feature = "count-alloc"))]
use std::time::Instant;
use std::{hint::black_box, path::Path};

#[cfg(feature = "count-alloc")]
mod tracked {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static COUNT: AtomicU64 = AtomicU64::new(0);
    static BYTES: AtomicU64 = AtomicU64::new(0);
    pub struct Alloc;
    unsafe impl GlobalAlloc for Alloc {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            if ACTIVE.load(Relaxed) {
                COUNT.fetch_add(1, Relaxed);
                BYTES.fetch_add(l.size() as u64, Relaxed);
            }
            unsafe { System.alloc(l) }
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            if ACTIVE.load(Relaxed) {
                COUNT.fetch_add(1, Relaxed);
                BYTES.fetch_add(l.size() as u64, Relaxed);
            }
            unsafe { System.alloc_zeroed(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            if ACTIVE.load(Relaxed) {
                COUNT.fetch_add(1, Relaxed);
                BYTES.fetch_add(n as u64, Relaxed);
            }
            unsafe { System.realloc(p, l, n) }
        }
    }
    pub fn measure(f: impl FnOnce()) -> (u64, u64) {
        COUNT.store(0, Relaxed);
        BYTES.store(0, Relaxed);
        ACTIVE.store(true, Relaxed);
        f();
        ACTIVE.store(false, Relaxed);
        (COUNT.load(Relaxed), BYTES.load(Relaxed))
    }
}
#[cfg(feature = "count-alloc")]
#[global_allocator]
static ALLOC: tracked::Alloc = tracked::Alloc;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: prepared-portable-scorer PANEL_JSON EXPECTED_SHA256");
        std::process::exit(2);
    }
    let bytes = read_bounded(Path::new(&args[0])).expect("bounded panel");
    assert_eq!(sha(&bytes), args[1], "panel digest");
    let panel: Panel = serde_json::from_slice(&bytes).expect("panel schema");
    // Run original public parity path first: strict shape, reference ordering,
    // validation and comparison against Python-generated data.
    let reference =
        portable_model_abi::evaluate(&bytes, &args[1]).expect("baseline panel validation");
    assert!(portable_model_abi::parity_passed(&reference));
    let ch = [
        Channel::Residual(&panel.residual),
        Channel::Scratch(&panel.scratch),
    ];
    let fast = PreparedPanel::new(&panel.base, ch).expect("prepare once");
    let mut python_bit_mismatches = 0;
    for c in &panel.cases {
        let a = before(&panel.base, ch, c).unwrap();
        let b = fast.score_case(c).unwrap();
        assert!(bit_equal(&a, &b), "case {}", c.id);
        for (i, r) in c.reference.iter().enumerate() {
            python_bit_mismatches += (b.base[i].to_bits() != r.base.to_bits()) as usize;
            python_bit_mismatches += (b.channels[i][0].to_bits() != r.residual.to_bits()) as usize;
            python_bit_mismatches += (b.channels[i][1].to_bits() != r.scratch.to_bits()) as usize;
        }
    }
    let n = panel.cases.len();
    let mut report = json!({
        "panel_sha256":args[1],"cases":n,"orders":n*6,"feature_scalars":n*6*22,
        "score_scalars":n*18,"bit_mismatches_before_after":0,"choice_mismatches_before_after":0,
        "python_score_bit_mismatches":python_bit_mismatches,
        "scope":"hot six-order scoring; decoded immutable cases, parameter admission outside timed path; no adapter or I/O"
    });
    let old = |i: usize| {
        black_box(before(black_box(&panel.base), ch, black_box(&panel.cases[i])).unwrap());
    };
    let new = |i: usize| {
        black_box(fast.score_case(black_box(&panel.cases[i])).unwrap());
    };
    #[cfg(feature = "count-alloc")]
    {
        let (a, b) = tracked::measure(|| {
            for i in 0..n {
                old(i)
            }
        });
        let (c, d) = tracked::measure(|| {
            for i in 0..n {
                new(i)
            }
        });
        report["allocation_calls"] =
            json!({"before":a,"after":c,"requested_bytes_before":b,"requested_bytes_after":d});
    }
    #[cfg(not(feature = "count-alloc"))]
    {
        // Warm both; alternate first runner and rotate task order in each pass.
        // Each timed block repeats one independent read-only case eight times
        // to amortize Instant/black_box overhead; this is warm-cache latency.
        const REPS: usize = 8;
        const ROUNDS: usize = 30;
        for _ in 0..3 {
            for i in 0..n {
                old(i);
                new(i)
            }
        }
        let mut before_ns = Vec::with_capacity(n * ROUNDS);
        let mut after_ns = Vec::with_capacity(n * ROUNDS);
        for r in 0..ROUNDS {
            for j in 0..n {
                let i = (j + r * 17) % n;
                let measure = |f: &dyn Fn(usize)| {
                    let t = Instant::now();
                    for _ in 0..REPS {
                        f(i)
                    }
                    t.elapsed().as_nanos() as f64 / REPS as f64
                };
                let (a, b) = if (r + j) % 2 == 0 {
                    (measure(&old), measure(&new))
                } else {
                    let b = measure(&new);
                    (measure(&old), b)
                };
                before_ns.push(a);
                after_ns.push(b);
            }
        }
        let stat = |mut a: Vec<f64>| {
            a.sort_by(f64::total_cmp);
            let n = a.len();
            let q = |x: usize| a[(n * x).div_ceil(100) - 1];
            json!({"samples":n,"p50_ns":q(50),"p95_ns":q(95),"mean_ns":a.iter().sum::<f64>()/n as f64})
        };
        report["latency"] = json!({"before":stat(before_ns),"after":stat(after_ns),"repeats_per_block":REPS,
            "rounds":ROUNDS,"allocation_counting_disabled":true});
        // Characterize old cost without modifying its source; not an additive
        // subtraction or claim about native Windows/application timing.
        let mut f_ns = Vec::new();
        let mut score_ns = Vec::new();
        let rows: Vec<_> = panel
            .cases
            .iter()
            .map(|c| ORDERS.map(|o| portable_model_abi::features(c, o).unwrap()))
            .collect();
        for r in 0..ROUNDS {
            for j in 0..n {
                let i = (j + r * 17) % n;
                let c = &panel.cases[i];
                let xs = &rows[i];
                let t = Instant::now();
                for _ in 0..REPS {
                    black_box(
                        ORDERS.map(|o| portable_model_abi::features(black_box(c), o).unwrap()),
                    );
                }
                f_ns.push(t.elapsed().as_nanos() as f64 / REPS as f64);
                let t = Instant::now();
                for _ in 0..REPS {
                    for x in black_box(xs) {
                        black_box(panel.base.score(x).unwrap());
                        black_box(portable_model_abi::linear(&panel.residual, x).unwrap());
                        black_box(portable_model_abi::linear(&panel.scratch, x).unwrap());
                    }
                }
                score_ns.push(t.elapsed().as_nanos() as f64 / REPS as f64);
            }
        }
        report["baseline_profile"] =
            json!({"six_feature_rows":stat(f_ns),"three_scores_preformed_features":stat(score_ns)});
    }
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
