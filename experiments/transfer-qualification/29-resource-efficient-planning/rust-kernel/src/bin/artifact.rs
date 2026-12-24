use inplace_portable_scorer::artifact::{load, load_before, BUFFER};
use portable_model_abi::Panel;
use prepared_portable_scorer::{bit_equal, Channel, PreparedPanel};
use serde_json::json;
#[cfg(not(feature = "count-alloc"))]
use std::hint::black_box;
use std::path::Path;

#[cfg(feature = "count-alloc")]
mod tracked {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    };
    static ON: AtomicBool = AtomicBool::new(false);
    static LIVE: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    pub struct Alloc;
    fn add(n: usize) {
        let now = LIVE.fetch_add(n, Relaxed) + n;
        if ON.load(Relaxed) {
            PEAK.fetch_max(now, Relaxed);
            COUNT.fetch_add(1, Relaxed);
        }
    }
    unsafe impl GlobalAlloc for Alloc {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            if !p.is_null() {
                add(l.size());
            }
            p
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc_zeroed(l) };
            if !p.is_null() {
                add(l.size());
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            LIVE.fetch_sub(l.size(), Relaxed);
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            let q = unsafe { System.realloc(p, l, n) };
            if !q.is_null() {
                LIVE.fetch_sub(l.size(), Relaxed);
                add(n);
            }
            q
        }
    }
    pub fn measure<T>(f: impl FnOnce() -> T) -> (T, [usize; 3]) {
        let base = LIVE.load(Relaxed);
        PEAK.store(base, Relaxed);
        COUNT.store(0, Relaxed);
        ON.store(true, Relaxed);
        let result = f();
        ON.store(false, Relaxed);
        (
            result,
            [
                PEAK.load(Relaxed).saturating_sub(base),
                LIVE.load(Relaxed).saturating_sub(base),
                COUNT.load(Relaxed),
            ],
        )
    }
}
#[cfg(feature = "count-alloc")]
#[global_allocator]
static ALLOC: tracked::Alloc = tracked::Alloc;
fn check(a: &Panel, b: &Panel) {
    assert_eq!(a.cases.len(), b.cases.len());
    assert_eq!(a.base.schema, b.base.schema);
    let params = |p: &Panel| {
        p.base
            .input_weights
            .iter()
            .flatten()
            .copied()
            .chain(p.base.hidden_bias)
            .chain(p.base.output_weights)
            .chain(std::iter::once(p.base.output_bias))
            .chain(p.residual)
            .chain(p.scratch)
            .map(f64::to_bits)
            .collect::<Vec<_>>()
    };
    assert_eq!(params(a), params(b));

    let sa = PreparedPanel::new(
        &a.base,
        [Channel::Residual(&a.residual), Channel::Scratch(&a.scratch)],
    )
    .unwrap();
    let sb = PreparedPanel::new(
        &b.base,
        [Channel::Residual(&b.residual), Channel::Scratch(&b.scratch)],
    )
    .unwrap();
    for (x, y) in a.cases.iter().zip(&b.cases) {
        assert_eq!(x.id, y.id);
        assert_eq!(x.graph, y.graph);
        assert_eq!(x.weights, y.weights);
        assert_eq!(x.cap, y.cap);
        assert_eq!(x.prior, y.prior);
        assert_eq!(x.observed, y.observed);
        for (x, y) in x.reference.iter().zip(&y.reference) {
            assert_eq!(x.order, y.order);
            assert!(x
                .features
                .iter()
                .zip(y.features)
                .all(|(x, y)| x.to_bits() == y.to_bits()));
            assert_eq!(x.base.to_bits(), y.base.to_bits());
            assert_eq!(x.residual.to_bits(), y.residual.to_bits());
            assert_eq!(x.scratch.to_bits(), y.scratch.to_bits());
        }
        assert!(bit_equal(
            &sa.score_case(x).unwrap(),
            &sb.score_case(y).unwrap()
        ));
    }
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 2, "PANEL SHA");
    let path = Path::new(&args[0]);
    let digest = &args[1];
    let a = load_before(path, digest).unwrap();
    let b = load(path, digest).unwrap();
    check(&a, &b);
    let n = a.cases.len();
    drop(a);
    drop(b);
    let mut report = json!({"sha256":digest,"file_bytes":std::fs::metadata(path).unwrap().len(),"cases":n,"same_typed_fields_and_scores":true,"explicit_stream_buffer_bytes":BUFFER});
    #[cfg(feature = "count-alloc")]
    {
        let (a, x) = tracked::measure(|| load_before(path, digest).unwrap());
        drop(a);
        let (b, y) = tracked::measure(|| load(path, digest).unwrap());
        drop(b);
        report["heap"] = json!({"before_peak_live_delta_bytes":x[0],"after_peak_live_delta_bytes":y[0],"before_retained_typed_bytes":x[1],"after_retained_typed_bytes":y[1],
            "before_alloc_or_realloc_calls":x[2],"after_alloc_or_realloc_calls":y[2],"excludes_kernel_cache_and_stack":true});
    }
    #[cfg(not(feature = "count-alloc"))]
    {
        let mut a = Vec::new();
        let mut b = Vec::new();
        for r in 0..15 {
            let measure = |f: fn(&Path, &str) -> portable_model_abi::Result<Panel>| {
                let t = std::time::Instant::now();
                drop(black_box(f(path, digest).unwrap()));
                t.elapsed().as_nanos() as f64 / 1e6
            };
            let (x, y) = if r % 2 == 0 {
                (measure(load_before), measure(load))
            } else {
                let y = measure(load);
                (measure(load_before), y)
            };
            a.push(x);
            b.push(y);
        }
        let stat = |mut a: Vec<f64>| {
            a.sort_by(f64::total_cmp);
            json!({"p50_ms":a[a.len()/2],"p95_ms":a[(a.len()*95).div_ceil(100)-1],"samples":a.len()})
        };
        report["latency"] =
            json!({"before":stat(a),"after":stat(b),"alloc_counting_disabled":true});
    }
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
