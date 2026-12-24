//! Offline benchmark harness. Text parsing, output and timing buffers are outside
//! the counted scorer. No request transport, model state, or actual effects.
use bounded_marginal::{score, Error, Input};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::io::{self, BufRead};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

struct CountAlloc;
static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for CountAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            REALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(new_size, Ordering::Relaxed);
        }
        System.realloc(ptr, layout, new_size)
    }
}
#[global_allocator]
static ALLOC: CountAlloc = CountAlloc;

fn parse(fields: &mut std::str::SplitAsciiWhitespace<'_>) -> Result<Input, &'static str> {
    let mut parents = [0u8; 8];
    let mut weights = [0u64; 3];
    for p in &mut parents {
        *p = fields.next().ok_or("Malformed")?.parse().map_err(|_| "InvalidGraph")?;
    }
    for w in &mut weights {
        *w = fields.next().ok_or("Malformed")?.parse().map_err(|_| "InvalidWeight")?;
    }
    let cap = fields.next().ok_or("Malformed")?.parse().map_err(|_| "InvalidCap")?;
    let prior = fields.next().ok_or("Malformed")?.parse().map_err(|_| "InvalidObservation")?;
    let observed_mask = fields.next().ok_or("Malformed")?.parse().map_err(|_| "InvalidObservation")?;
    let observed_values = fields.next().ok_or("Malformed")?.parse().map_err(|_| "InvalidObservation")?;
    let impute_only = match fields.next() {
        Some("0") => false,
        Some("1") => true,
        _ => return Err("Malformed"),
    };
    if fields.next().is_some() { return Err("Malformed"); }
    Ok(Input { parents, weights, cap, prior, observed_mask, observed_values, impute_only })
}
fn format_error(e: Error) -> &'static str {
    match e {
        Error::InvalidGraph => "InvalidGraph",
        Error::InvalidWeight => "InvalidWeight",
        Error::InvalidCap => "InvalidCap",
        Error::InvalidObservation => "InvalidObservation",
    }
}

fn main() -> io::Result<()> {
    let repeats: usize = std::env::args().nth(1).map(|p| p.parse().expect("repeat count")).unwrap_or(30);
    assert!((1..=1000).contains(&repeats));
    let mut timing = Vec::<Input>::new();
    let mut valid = 0usize;
    let mut invalid = 0usize;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut f = line.split_ascii_whitespace();
        let Some(id) = f.next() else { continue; };
        let result = parse(&mut f).and_then(|input| {
            COUNTING.store(true, Ordering::Relaxed);
            let result = black_box(score(black_box(&input)));
            COUNTING.store(false, Ordering::Relaxed);
            result.map(|s| (input, s)).map_err(format_error)
        });
        match result {
            Ok((input, s)) => {
                valid += 1;
                print!("S {id}");
                for n in s.numerators { print!(" {n}"); }
                println!(" {} {}", s.denominator, s.best);
                timing.push(input);
            }
            Err(e) => { invalid += 1; println!("E {id} {e}"); }
        }
    }
    assert!(valid > 0);
    let mut times = Vec::with_capacity(timing.len() * repeats);
    for _ in 0..repeats {
        for input in &timing {
            let start = Instant::now();
            let result = black_box(score(black_box(input)));
            let elapsed = start.elapsed().as_nanos();
            assert!(result.is_ok());
            times.push(elapsed);
        }
    }
    times.sort_unstable();
    let n = times.len();
    let p50 = if n % 2 == 0 { (times[n/2-1] + times[n/2]) as f64 / 2.0 } else { times[n/2] as f64 };
    let p95 = times[(n*95).div_ceil(100) - 1];
    println!("B {valid} {invalid} {n} {p50} {p95} {} {} {}",
        ALLOCS.load(Ordering::Relaxed), REALLOCS.load(Ordering::Relaxed), BYTES.load(Ordering::Relaxed));
    Ok(())
}
