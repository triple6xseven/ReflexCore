//! Opt-in paired measurement on generated panels. The randomly initialized
//! classifier, training data and all predictions stay in this test process.
use super::{recognize, Geometry, OcrEngine, RoInitialize, Runtime, RO_INIT_MULTITHREADED};
use crate::neural_runtime::dense;
use sha2::{Digest, Sha256};
#[path = "counter_glyph.rs"]
mod glyph;
use glyph::{Box2, Net, Patch, ALPHABET, C, H, N};
use std::io::Read;
use std::time::Instant;

fn panels(part: &str, mut f: impl FnMut(Patch, &str, u8, u8, u8)) {
    assert!(matches!(part, "train" | "development" | "held"));
    let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("ReflexCore/testing/oracle-counter-227")
        .join(format!("{part}.gcv"));
    let file = crate::local_files::open_for_readback(&path).unwrap();
    assert!(file.metadata().unwrap().len() <= 8 << 20);
    let mut bytes = Vec::new();
    file.take(8 << 20).read_to_end(&mut bytes).unwrap();
    assert_eq!(&bytes[..4], b"GCV1");
    let w = u16::from_le_bytes(bytes[4..6].try_into().unwrap()) as usize;
    let h = u16::from_le_bytes(bytes[6..8].try_into().unwrap()) as usize;
    assert_eq!((w, h), if part == "train" { (40, 36) } else { (112, 40) });
    let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    assert_eq!(
        count,
        match part {
            "train" => 4256,
            "development" => 768,
            _ => 960,
        }
    );
    println!("panels={part} sha256={:x}", Sha256::digest(&bytes));
    let mut p = 12;
    for _ in 0..count {
        let n = bytes[p + 4] as usize;
        assert!((1..=4).contains(&n));
        let payload = p + 5 + n;
        let token = std::str::from_utf8(&bytes[p + 5..payload]).unwrap();
        let gray = &bytes[payload..payload + w * h];
        f(
            Patch { w, h, bytes: gray },
            token,
            bytes[p],
            bytes[p + 1],
            bytes[p + 2],
        );
        p = payload + w * h;
    }
    assert_eq!(p, bytes.len());
}
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    fn weight(&mut self, n: usize) -> f32 {
        ((self.next() >> 8) as f32 / 16777216.0 - 0.5) * (12.0 / n as f32).sqrt()
    }
}
const UPDATES: usize = 2200;
const BATCH: usize = 24;

fn weight_digest(net: &Net) -> String {
    let mut bytes = Vec::new();
    for x in net
        .kernel
        .iter()
        .flatten()
        .chain(&net.offset)
        .chain(net.head.iter().flatten())
        .chain(&net.bias)
    {
        assert!(x.is_finite());
        bytes.extend(x.to_le_bytes());
    }
    format!("{:x}", Sha256::digest(&bytes))
}
fn learn() -> Net {
    let start = Instant::now();
    let mut rng = Rng(901231);
    let mut net = Net {
        kernel: std::array::from_fn(|_| std::array::from_fn(|_| rng.weight(N))),
        offset: [0.; H],
        head: std::array::from_fn(|_| std::array::from_fn(|_| rng.weight(H))),
        bias: [0.; C],
    };
    let mut train = Vec::new();
    let mut usable = 0;
    panels("train", |p, s, _, _, _| {
        let ch = s.as_bytes()[0].to_ascii_lowercase();
        let class = ALPHABET.iter().position(|&x| x == ch).unwrap_or(C - 1);
        let before = train.len();
        for cut in [98, 128, 165, 196] {
            if let Some(b) = p.bounds(0, p.w, cut) {
                if b.left > 0 && b.top > 0 && b.right < p.w && b.bottom < p.h {
                    train.push((p.vector(b), class));
                }
            }
        }
        usable += usize::from(train.len() > before);
    });
    let before = weight_digest(&net);
    for _ in 0..UPDATES {
        let batch: [_; BATCH] = std::array::from_fn(|_| train[rng.next() as usize % train.len()]);
        dense::train_batch(
            &mut net.kernel,
            &mut net.offset,
            &mut net.head,
            &mut net.bias,
            &batch,
        );
        assert!(start.elapsed().as_secs() < 120);
    }
    let after = weight_digest(&net);
    assert_ne!(before, after);
    println!("initial={before} result={after}");
    println!("fit originals={usable} variants={} parameters={} updates={UPDATES} batch={BATCH} wall_us={}",train.len(),N*H+H+H*C+C,start.elapsed().as_micros());
    net
}

#[derive(Default)]
struct Score {
    // Exact, case only, misplaced, incorrect value, missing, rejected negative, spurious.
    totals: [usize; 7],
    families: [[usize; 7]; 5],
    times: Vec<u128>,
}

impl Score {
    fn record(
        &mut self,
        p: &Patch,
        target: &str,
        family: u8,
        reading: Option<(String, Box2)>,
        started: Instant,
    ) {
        self.times.push(started.elapsed().as_nanos());
        let marked = matches!(
            target,
            "x2" | "x17"
                | "x28"
                | "x55"
                | "x109"
                | "x234"
                | "0%"
                | "8%"
                | "31%"
                | "64%"
                | "92%"
                | "100%"
        );
        let column = match (marked, reading) {
            (false, None) => 5,
            (false, Some(_)) => 6,
            (true, None) => 4,
            (true, Some((value, area))) => {
                if !value.eq_ignore_ascii_case(target) {
                    3
                } else if !p.bounds(0, p.w, 128).is_some_and(|b| {
                    b.left.abs_diff(area.left) <= 2
                        && b.right.abs_diff(area.right) <= 2
                        && b.top.abs_diff(area.top) <= 2
                        && b.bottom.abs_diff(area.bottom) <= 2
                }) {
                    2
                } else {
                    usize::from(value != target)
                }
            }
        };
        self.totals[column] += 1;
        self.families[usize::from(family)][column] += 1;
    }
    fn report(mut self, name: &str) {
        self.times.sort_unstable();
        let n = self.times.len();
        println!("{name} [exact,case,misplaced,wrong,missing,rejected,spurious] {:?} families={:?} p50_ns={} p95_ns={}",self.totals,self.families,self.times[n.div_ceil(2)-1],self.times[(95*n).div_ceil(100)-1]);
    }
}

#[test]
#[ignore = "Requires generated Windows text panels and locally installed OCR"]
fn generated_counter_comparison() {
    let part = std::env::var("REFLEXCORE_COUNTER_SET").unwrap();
    assert!(matches!(part.as_str(), "development" | "held"));
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let _runtime = Runtime;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().unwrap();
    let mut baseline = Score::default();
    let mut candidate = Score::default();
    let net = learn();
    panels(&part, |p, target, family, _, _| {
        let image: Vec<_> = p.bytes.iter().flat_map(|&v| [v, v, v, 255]).collect();
        let size = Geometry {
            width: p.w as u32,
            height: p.h as u32,
        };
        let begin = Instant::now();
        let reading = recognize(&engine, size, &image, true, true).unwrap();
        let found = match reading.labels.as_slice() {
            [] => None,
            [one] => Some((
                one.text.clone(),
                Box2 {
                    left: one.left as usize,
                    right: one.right as usize,
                    top: one.top as usize,
                    bottom: one.bottom as usize,
                },
            )),
            // Multiple answers on a one-token panel are a conflict.
            many => Some((
                String::new(),
                Box2 {
                    left: 0,
                    right: many.len(),
                    top: 0,
                    bottom: 0,
                },
            )),
        };
        baseline.record(&p, target, family, found, begin);
        let begin = Instant::now();
        // The generated BGRA frame has equal channels. Both readers start with the whole frame.
        let gray: Vec<_> = image.chunks_exact(4).map(|px| px[0]).collect();
        let panel = Patch {
            w: p.w,
            h: p.h,
            bytes: &gray,
        };
        let found = panel.candidate(&net).map(|(s, b, _)| (s, b));
        candidate.record(&p, target, family, found, begin);
    });
    let count = if part == "held" { 480 } else { 384 };
    for score in [&baseline, &candidate] {
        assert_eq!(score.totals[..5].iter().sum::<usize>(), count);
        assert_eq!(score.totals[5..].iter().sum::<usize>(), count);
    }
    println!(
        "eligible_on_panels_only={}",
        candidate.totals[0] > baseline.totals[0]
            && candidate.totals[1..4].iter().sum::<usize>() == 0
            && candidate.totals[6] == 0
    );
    baseline.report("compact");
    candidate.report("glyph");
}
