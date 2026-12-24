use inplace_portable_scorer::*;
use portable_model_abi::{read_bounded, sha, Case, Model, Panel, MODEL_SCHEMA};
use prepared_portable_scorer::{bit_equal, Channel, PreparedPanel};
use serde::Deserialize;
use serde_json::{json, Value};
#[cfg(not(feature = "count-alloc"))]
use std::time::Instant;
use std::{hint::black_box, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ch {
    name: String,
    mode: String,
    weights: [f64; 22],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RefCase {
    id: u64,
    scores: [[f64; 5]; 6],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Multi {
    panel_sha256: String,
    channels: [Ch; 5],
    references: Vec<RefCase>,
}

#[cfg(feature = "count-alloc")]
mod tracked {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    };
    static ON: AtomicBool = AtomicBool::new(false);
    static COUNT: AtomicU64 = AtomicU64::new(0);
    static BYTES: AtomicU64 = AtomicU64::new(0);
    pub struct Alloc;
    unsafe impl GlobalAlloc for Alloc {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            if ON.load(Relaxed) {
                COUNT.fetch_add(1, Relaxed);
                BYTES.fetch_add(l.size() as u64, Relaxed);
            }
            unsafe { System.alloc(l) }
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            if ON.load(Relaxed) {
                COUNT.fetch_add(1, Relaxed);
                BYTES.fetch_add(l.size() as u64, Relaxed);
            }
            unsafe { System.alloc_zeroed(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            if ON.load(Relaxed) {
                COUNT.fetch_add(1, Relaxed);
                BYTES.fetch_add(n as u64, Relaxed);
            }
            unsafe { System.realloc(p, l, n) }
        }
    }
    pub fn measure(f: impl FnOnce()) -> [u64; 2] {
        COUNT.store(0, Relaxed);
        BYTES.store(0, Relaxed);
        ON.store(true, Relaxed);
        f();
        ON.store(false, Relaxed);
        [COUNT.load(Relaxed), BYTES.load(Relaxed)]
    }
}
#[cfg(feature = "count-alloc")]
#[global_allocator]
static ALLOC: tracked::Alloc = tracked::Alloc;

#[cfg(all(target_os = "linux", not(feature = "count-alloc")))]
fn cpu_ns() -> u128 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // Benchmark instrumentation only; no FFI or unsafe in scoring library.
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    assert_eq!(ok, 0);
    (t.tv_sec as u128) * 1_000_000_000 + t.tv_nsec as u128
}
#[cfg(not(feature = "count-alloc"))]
fn stat(mut a: Vec<f64>) -> Value {
    a.sort_by(f64::total_cmp);
    let n = a.len();
    let q = |x: usize| a[(n * x).div_ceil(100) - 1];
    json!({"samples":n,"p50_ns":q(50),"p95_ns":q(95),"mean_ns":a.iter().sum::<f64>()/n as f64})
}

fn bench<const N: usize>(cases: &[Case], base: &Model, ch: [Channel<'_>; N]) -> Value {
    let old = PreparedPanel::new(base, ch).unwrap();
    let new = InplacePanel::new(base, ch).unwrap();
    let n = cases.len();
    let mut res = json!({
        "cases":n,"channels":N,"orders":n*6,"scalar_scores":n*6*(N+1),
        "feature_scalars":n*6*22,"bit_mismatches":0,"picks_mismatches":0
    });
    for c in cases {
        assert!(bit_equal(
            &old.score_case(c).unwrap(),
            &new.score_case(c).unwrap()
        ));
    }
    let before = |i: usize| {
        let v = old.score_case(black_box(&cases[i])).unwrap();
        black_box(v.picks());
        black_box(v);
    };
    let after = |i: usize| {
        let v = new.score_case(black_box(&cases[i])).unwrap();
        black_box(v.picks());
        black_box(v);
    };
    #[cfg(feature = "count-alloc")]
    {
        let a = tracked::measure(|| {
            for i in 0..n {
                before(i)
            }
        });
        let b = tracked::measure(|| {
            for i in 0..n {
                after(i)
            }
        });
        res["allocations"] = json!({"calls_before":a[0],"calls_after":b[0],"requested_bytes_before":a[1],"requested_bytes_after":b[1]});
    }
    #[cfg(not(feature = "count-alloc"))]
    {
        const ROUNDS: usize = 24;
        const REPS: usize = 4;
        for _ in 0..2 {
            for i in 0..n {
                before(i);
                after(i)
            }
        }
        let mut a = Vec::with_capacity(n * ROUNDS);
        let mut b = Vec::with_capacity(n * ROUNDS);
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
                let (x, y) = if (r + j) % 2 == 0 {
                    (measure(&before), measure(&after))
                } else {
                    let y = measure(&after);
                    (measure(&before), y)
                };
                a.push(x);
                b.push(y);
            }
        }
        res["wall"] = json!({"before":stat(a),"after":stat(b),"rounds":ROUNDS,"repeats_per_block":REPS,
            "alloc_counting_disabled":true});
        #[cfg(target_os = "linux")]
        {
            // Thread CPU time excludes scheduler descheduling. Alternate each
            // entire batch; aggregate CPU ns per six-order decision.
            let mut a = Vec::new();
            let mut b = Vec::new();
            for r in 0..8 {
                let measure = |f: &dyn Fn(usize)| {
                    let t = cpu_ns();
                    for i in 0..n * 8 {
                        f((i + r * 17) % n)
                    }
                    (cpu_ns() - t) as f64 / (n * 8) as f64
                };
                let (x, y) = if r % 2 == 0 {
                    (measure(&before), measure(&after))
                } else {
                    let y = measure(&after);
                    (measure(&before), y)
                };
                a.push(x);
                b.push(y);
            }
            res["thread_cpu"] = json!({"before":stat(a),"after":stat(b),"decisions_per_block":n*8});
        }
    }
    res
}
fn rand(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn value(s: &mut u64) -> f64 {
    match rand(s) % 12 {
        0 => 0.,
        1 => -0.,
        2 => 64.,
        3 => -64.,
        4 => 2f64.powi(-50),
        5 => -2f64.powi(-50),
        _ => ((rand(s) % 2048) as f64 - 1024.) / 16.,
    }
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 4 {
        eprintln!("usage: inplace-portable-scorer PANEL SHA MULTI_CHANNELS SHA");
        std::process::exit(2);
    }
    let raw = read_bounded(Path::new(&args[0])).unwrap();
    assert_eq!(sha(&raw), args[1]);
    let panel: Panel = serde_json::from_slice(&raw).unwrap();
    assert!(portable_model_abi::parity_passed(
        &portable_model_abi::evaluate(&raw, &args[1]).unwrap()
    ));
    let mraw = read_bounded(Path::new(&args[2])).unwrap();
    assert_eq!(sha(&mraw), args[3]);
    let multi: Multi = serde_json::from_slice(&mraw).unwrap();
    assert_eq!(multi.panel_sha256, args[1]);
    assert_eq!(multi.references.len(), panel.cases.len());
    let ch2 = [
        Channel::Residual(&panel.residual),
        Channel::Scratch(&panel.scratch),
    ];
    let ch5: [Channel<'_>; 5] = std::array::from_fn(|i| {
        let expected = [
            "prior",
            "warm_current",
            "warm_replay",
            "reset_replay",
            "scratch_replay",
        ][i];
        let r = &multi.channels[i];
        assert_eq!(r.name, expected);
        if i == 4 {
            assert_eq!(r.mode, "scratch");
            Channel::Scratch(&r.weights)
        } else {
            assert_eq!(r.mode, "residual");
            Channel::Residual(&r.weights)
        }
    });
    let candidate = InplacePanel::new(&panel.base, ch5).unwrap();
    let mut mismatches = 0;
    for (c, r) in panel.cases.iter().zip(&multi.references) {
        assert_eq!(r.id, c.id);
        let got = candidate.score_case(c).unwrap();
        mismatches += got
            .channels
            .iter()
            .flatten()
            .zip(r.scores.iter().flatten())
            .filter(|(x, y)| x.to_bits() != y.to_bits())
            .count();
    }
    assert_eq!(mismatches, 0, "actual five-channel Python score bits");
    let a = bench(&panel.cases, &panel.base, ch2);
    let b = bench(&panel.cases, &panel.base, ch5);
    // Stress timing: deterministic weight extremes and fresh mutable inputs
    // using valid admitted graph/observation topology, no effect/outcomes.
    let mut s = 29u64;
    let stress: Vec<_> = panel
        .cases
        .iter()
        .take(256)
        .cloned()
        .map(|mut c| {
            c.weights = std::array::from_fn(|_| (rand(&mut s) as u32).max(1));
            c.cap = (rand(&mut s) % 8 + 1) as u8;
            c.prior = std::array::from_fn(|_| rand(&mut s) % 2 == 0);
            for (_, v) in &mut c.observed {
                *v = rand(&mut s) % 2 == 0
            }
            c
        })
        .collect();
    let m = Model {
        schema: MODEL_SCHEMA.into(),
        input_weights: std::array::from_fn(|_| std::array::from_fn(|_| value(&mut s))),
        hidden_bias: std::array::from_fn(|_| value(&mut s)),
        output_weights: std::array::from_fn(|_| value(&mut s)),
        output_bias: value(&mut s),
    };
    let w: [[f64; 22]; 5] = std::array::from_fn(|_| std::array::from_fn(|_| value(&mut s)));
    let sch = [
        Channel::Residual(&w[0]),
        Channel::Residual(&w[1]),
        Channel::Scratch(&w[2]),
        Channel::Residual(&w[3]),
        Channel::Scratch(&w[4]),
    ];
    let stress = bench(&stress, &m, sch);
    let report = json!({"panel_sha256":args[1],"local_channels_sha256":args[3],"python_multi_scores":panel.cases.len()*6*5,
       "python_multi_bit_mismatches":mismatches,"two_channels":a,"five_channels":b,"five_channel_stress":stress,
       "dot_scratch_bytes_design":{"old":176,"new_13":104,"new_8":64,"new_22":176},
       "scope":"hot validated six-order case with picks; same typed model lifetime; all N candidate channels share base in both arms; no I/O"});
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
