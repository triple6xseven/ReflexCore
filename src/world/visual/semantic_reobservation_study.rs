//! Test-only paired acquisition study. Synthetic display reads are separate
//! from owned memory and file readbacks. No live OCR, input, plan, or action.
use super::*;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

const N: usize = 6;
const NAMES: [&str; N] = ["Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta"];
const BEFORE: [u32; N] = [10, 20, 30, 40, 50, 60];
const ALL: u8 = (1 << N) - 1;

#[derive(Clone, Copy)]
enum Input {
    Complete,
    MissingNumber,
    DuplicateCaption,
    Gap,
}

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    actual: [u32; N],
    observed: [u32; N],
    input: Input,
    unavailable: Option<usize>,
}

// Freeze all controls before evaluation, including observational aliases.
const CASES: [Case; 10] = [
    Case {
        name: "steady",
        actual: BEFORE,
        observed: BEFORE,
        input: Input::Complete,
        unavailable: None,
    },
    Case {
        name: "one_change",
        actual: [11, 20, 30, 40, 50, 60],
        observed: [11, 20, 30, 40, 50, 60],
        input: Input::Complete,
        unavailable: None,
    },
    Case {
        name: "six_changes",
        actual: [11, 21, 31, 41, 51, 61],
        observed: [11, 21, 31, 41, 51, 61],
        input: Input::Complete,
        unavailable: None,
    },
    Case {
        name: "ocr_false_change",
        actual: BEFORE,
        observed: [11, 20, 30, 40, 50, 60],
        input: Input::Complete,
        unavailable: None,
    },
    Case {
        name: "hidden_change",
        actual: [10, 21, 30, 40, 50, 60],
        observed: BEFORE,
        input: Input::Complete,
        unavailable: None,
    },
    Case {
        name: "missing_number",
        actual: [11, 20, 30, 40, 50, 60],
        observed: [11, 20, 30, 40, 50, 60],
        input: Input::MissingNumber,
        unavailable: None,
    },
    Case {
        name: "visible_and_hidden",
        actual: [11, 21, 30, 40, 50, 60],
        observed: [11, 20, 30, 40, 50, 60],
        input: Input::Complete,
        unavailable: None,
    },
    Case {
        name: "read_unavailable",
        actual: [11, 20, 30, 40, 50, 60],
        observed: [11, 20, 30, 40, 50, 60],
        input: Input::Complete,
        unavailable: Some(0),
    },
    Case {
        name: "duplicate_caption",
        actual: [11, 20, 30, 40, 50, 60],
        observed: [11, 20, 30, 40, 50, 60],
        input: Input::DuplicateCaption,
        unavailable: None,
    },
    Case {
        name: "capture_gap",
        actual: [11, 20, 30, 40, 50, 60],
        observed: [11, 20, 30, 40, 50, 60],
        input: Input::Gap,
        unavailable: None,
    },
];

fn observation(sequence: u64) -> FrameObservation {
    let captured = sequence as i64 * 5_000_000;
    FrameObservation {
        frame: Packet {
            status: Signal::Live,
            size: Geometry {
                width: 128,
                height: 96,
            },
            generation: 1,
            sequence,
            captured,
            received: captured + 10,
            marker: None,
        },
        observed: captured + 20,
        accepted_at: Instant::now(),
    }
}

fn label(x: u32, y: u32, text: String) -> Label {
    Label {
        left: x,
        top: y,
        right: x + 25,
        bottom: y + 12,
        text,
    }
}

fn display(values: [u32; N], input: Input) -> Vec<Label> {
    let mut labels = Vec::new();
    for (i, name) in NAMES.iter().enumerate() {
        let y = 14 * i as u32;
        labels.push(label(4, y, (*name).into()));
        if i != 0 || !matches!(input, Input::MissingNumber) {
            labels.push(label(34, y, format!("{}%", values[i])));
        }
    }
    if matches!(input, Input::DuplicateCaption) {
        labels.push(label(4, 84, "ALPHA".into()));
    }
    labels
}

// Fixture-owned registration only. No raw OCR text is a path, user-provided
// operand or capability. Both hints and confirmed labels must partition
// the registered six regions; otherwise the conservative baseline is used.
fn selective_targets(delta: &Delta, labels: &[Label]) -> u8 {
    if delta.boundary != Boundary::Compared || !delta.input_valid() {
        return ALL;
    }
    let mut covered = 0u8;
    let mut pending = 0u8;
    let find = |words: &[u8]| {
        (words.len() == 1)
            .then(|| usize::from(words[0].saturating_sub(1)))
            .and_then(|i| labels.get(i))
            .and_then(|l| NAMES.iter().position(|name| *name == l.text))
    };
    for (words, unit, needs_readback) in delta
        .fields
        .iter()
        .map(|f| (f.words.as_slice(), f.unit, false))
        .chain(
            delta
                .pending_field_reobservations
                .iter()
                .map(|p| (p.words.as_slice(), p.unit, true)),
        )
    {
        let Some(i) = find(words) else {
            return ALL;
        };
        let bit = 1u8 << i;
        if unit != FieldUnit::Percent || covered & bit != 0 {
            return ALL;
        }
        covered |= bit;
        if needs_readback {
            pending |= bit;
        }
    }
    if covered == ALL {
        pending
    } else {
        ALL
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Verified {
    reads: usize,
    checked: u8,
    changed: u8,
    unknown: u8,
}

fn verify(targets: u8, mut read: impl FnMut(usize) -> Option<u32>) -> Verified {
    let mut result = Verified {
        reads: 0,
        checked: 0,
        changed: 0,
        unknown: 0,
    };
    for (i, old) in BEFORE.iter().enumerate() {
        let bit = 1u8 << i;
        if targets & bit == 0 {
            continue;
        }
        result.reads += 1;
        match read(i) {
            Some(value) => {
                result.checked |= bit;
                if value != *old {
                    result.changed |= bit;
                }
            }
            None => result.unknown |= bit,
        }
    }
    result
}

// Owned independent memory provider: its values are not the OCR strings.
struct MemoryReadback([Option<u32>; N]);
impl MemoryReadback {
    fn new(case: Case) -> Self {
        Self(std::array::from_fn(|i| {
            (case.unavailable != Some(i)).then_some(case.actual[i])
        }))
    }
    fn read(&self, index: usize) -> Option<u32> {
        self.0[index]
    }
}

// Owned independent file provider: fresh per-case record, field identity and
// generation verified on reopen. Files never derive from the OCR labels.
struct DiskReadback {
    root: PathBuf,
    sequence: u64,
}
impl DiskReadback {
    fn new(case: Case, sequence: u64) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "ReflexCore-semantic-reobservation-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("exclusive owned study directory");
        let result = Self { root, sequence };
        for i in 0..N {
            if case.unavailable == Some(i) {
                continue;
            }
            fs::write(
                result.path(i),
                format!("1:{}:{}:{}", sequence, i, case.actual[i]),
            )
            .unwrap();
        }
        result
    }
    fn path(&self, index: usize) -> PathBuf {
        self.root.join(format!("field-{index}.txt"))
    }
    fn read(&self, index: usize) -> Option<u32> {
        let text = fs::read_to_string(self.path(index)).ok()?;
        let prefix = format!("1:{}:{}:", self.sequence, index);
        text.strip_prefix(&prefix)?.parse().ok()
    }
}
impl Drop for DiskReadback {
    fn drop(&mut self) {
        for i in 0..N {
            let _ = fs::remove_file(self.path(i));
        }
        let _ = fs::remove_dir(&self.root);
    }
}

#[test]
fn selective_reobservation_paired_independent_readbacks_expose_hidden_state_limit() {
    const PIXELS: &[u8] = &[0; 128 * 96 * 4];
    let mut totals = [(0usize, 0usize, 0u32, 0u32); 2];
    const EXPECTED_TARGETS: [u8; 10] = [0, 1, ALL, 1, 0, ALL, 1, 1, ALL, ALL];
    for (case, expected_targets) in CASES.into_iter().zip(EXPECTED_TARGETS) {
        let before_frame = observation(1);
        let labels = display(BEFORE, Input::Complete);
        let (delta, tiles) = Layout::compare(None, before_frame, PIXELS, &labels, false, false);
        let before = Layout::retain(before_frame, delta, labels, false, tiles);
        let sequence = if matches!(case.input, Input::Gap) {
            3
        } else {
            2
        };
        let labels = display(case.observed, case.input);
        let delta = Layout::compare(
            Some(&before),
            observation(sequence),
            PIXELS,
            &labels,
            false,
            false,
        )
        .0;
        let targets = selective_targets(&delta, &labels);
        assert_eq!(targets, expected_targets, "{}", case.name);
        let memory = MemoryReadback::new(case);
        let disk = DiskReadback::new(case, sequence);
        let paired = [
            (
                verify(ALL, |i| memory.read(i)),
                verify(targets, |i| memory.read(i)),
            ),
            (
                verify(ALL, |i| disk.read(i)),
                verify(targets, |i| disk.read(i)),
            ),
        ];
        assert_eq!(paired[0], paired[1], "{}", case.name);
        for (domain, (full, selective)) in paired.into_iter().enumerate() {
            // The full independent witness is a comparator, not an OCR
            // label. Selective checked values must agree on every read;
            // unprobed values remain unverified, never implicitly unchanged.
            assert_eq!(
                selective.changed,
                full.changed & selective.checked,
                "{}",
                case.name
            );
            assert_eq!(selective.unknown, full.unknown & targets, "{}", case.name);
            assert_eq!(
                selective.checked | selective.unknown,
                targets,
                "{}",
                case.name
            );
            assert_eq!(selective.changed & !full.changed, 0, "{}", case.name);
            let t = &mut totals[domain];
            t.0 += full.reads;
            t.1 += selective.reads;
            t.2 += full.changed.count_ones();
            t.3 += selective.changed.count_ones();
            println!(
                "{} {} full={:?} selective={:?}",
                domain, case.name, full, selective
            );
        }
    }
    // Hidden changes are real negative controls: the cheaper policy cannot
    // be admitted as a full-world verifier, even when it never falsely
    // confirms an OCR change in these controlled scenarios.
    assert_eq!(totals, [(60, 28, 13, 11); 2]);
    println!("semantic reobservation study: {:?}", totals);
}

// A bounded coverage policy for this study only. Attempts drive fairness;
// only successful independent reads update knowledge. No implicit unchanged
// value is written when a read is skipped or fails.
struct Coverage {
    attempted: [u64; N],
    verified: [u64; N],
}

impl Coverage {
    fn new() -> Self {
        Self {
            attempted: [0; N],
            verified: [0; N],
        }
    }

    fn targets(&self, pending: u8) -> u8 {
        let next = (0..N)
            .filter(|i| pending & (1u8 << i) == 0)
            .min_by_key(|i| (self.attempted[*i], *i));
        next.map_or(pending, |i| pending | (1u8 << i))
    }

    fn record(&mut self, step: u64, result: Verified) {
        for i in 0..N {
            let bit = 1u8 << i;
            if (result.checked | result.unknown) & bit != 0 {
                self.attempted[i] = step;
            }
            if result.checked & bit != 0 {
                self.verified[i] = step;
            }
        }
    }

    fn stale(&self, step: u64, max_steps: u64) -> u8 {
        self.verified
            .iter()
            .enumerate()
            .fold(0, |mask, (i, checked)| {
                if *checked == 0 || step.saturating_sub(*checked) >= max_steps {
                    mask | (1u8 << i)
                } else {
                    mask
                }
            })
    }
}

#[test]
fn one_oldest_probe_per_cycle_recovers_persistent_hidden_change_with_bounded_delay() {
    // All possible six field positions and six onset phases. No hidden
    // target index enters the selector. The OCR display is unchanged in
    // every case; the independent readback is the only changed evidence.
    const CYCLES: u64 = 12;
    const PIXELS: &[u8] = &[0; 128 * 96 * 4];
    let mut max_delay = [0u64; 2];
    let mut total_reads = [0usize; 2];
    let mut full_reads = [0usize; 2];
    let mut scenarios = 0;
    for changed in 0..N {
        for onset in 1..=6u64 {
            scenarios += 1;
            let first = observation(1);
            let labels = display(BEFORE, Input::Complete);
            let (delta, tiles) = Layout::compare(None, first, PIXELS, &labels, false, false);
            let mut prior = Layout::retain(first, delta, labels, false, tiles);
            let mut coverage = [Coverage::new(), Coverage::new()];
            let mut detected = [None, None];
            for step in 1..=CYCLES {
                let frame = observation(step + 1);
                let labels = display(BEFORE, Input::Complete);
                let (delta, tiles) =
                    Layout::compare(Some(&prior), frame, PIXELS, &labels, false, false);
                assert!(delta.pending_field_reobservations.is_empty());
                let pending = selective_targets(&delta, &labels);
                assert_eq!(pending, 0); // no visual change evidence
                let mut actual = BEFORE;
                if step >= onset {
                    actual[changed] += 1;
                }
                let case = Case {
                    name: "persistent_hidden",
                    actual,
                    observed: BEFORE,
                    input: Input::Complete,
                    unavailable: None,
                };
                let memory = MemoryReadback::new(case);
                let disk = DiskReadback::new(case, step + 1);
                // Execute both comparator arms against the same immutable
                // provider state. Their receipts never reach the selector.
                let full_a = verify(ALL, |i| memory.read(i));
                let full_b = verify(ALL, |i| disk.read(i));
                assert_eq!(full_a, full_b);
                assert_eq!(
                    full_a.changed,
                    if step >= onset { 1u8 << changed } else { 0 }
                );
                let a = verify(coverage[0].targets(pending), |i| memory.read(i));
                let b = verify(coverage[1].targets(pending), |i| disk.read(i));
                assert_eq!(a, b);
                for (domain, (full, result)) in [(full_a, a), (full_b, b)].into_iter().enumerate() {
                    full_reads[domain] += full.reads;
                    total_reads[domain] += result.reads;
                    assert_eq!(result.changed, full.changed & result.checked);
                    assert_eq!(result.reads, 1);
                    assert_eq!(result.changed & !(1u8 << changed), 0);
                    coverage[domain].record(step, result);
                    if result.changed != 0 && detected[domain].is_none() {
                        assert!(step >= onset);
                        detected[domain] = Some(step);
                    }
                    // First six successful probes establish coverage; the
                    // six-cycle horizon never silently extends a timestamp.
                    if step >= N as u64 {
                        assert_eq!(coverage[domain].stale(step, N as u64), 0);
                    }
                }
                prior = Layout::retain(frame, delta, labels, false, tiles);
            }
            for domain in 0..2 {
                let delay = detected[domain]
                    .expect("persistent hidden change eventually witnessed")
                    - onset;
                assert!(delay < N as u64);
                max_delay[domain] = max_delay[domain].max(delay);
            }
        }
    }
    assert_eq!(max_delay, [5, 5]);
    assert_eq!(total_reads, [scenarios * CYCLES as usize; 2]);
    assert_eq!(full_reads, [scenarios * CYCLES as usize * N; 2]);
    println!("coverage study: {} cases/domain, reads {:?}, full reads {:?}, maximum detection delay {:?} cycles, no false change",
        scenarios,total_reads,full_reads,max_delay);
}

#[test]
fn failed_probe_does_not_refresh_verification_or_starve_other_fields() {
    let mut coverage = Coverage::new();
    let mut failed = false;
    for step in 1..=12 {
        let target = coverage.targets(0);
        let result = verify(target, |i| {
            if i == 0 && !failed {
                failed = true;
                None
            } else {
                Some(BEFORE[i])
            }
        });
        coverage.record(step, result);
        if step == 1 {
            assert_eq!(result.unknown, 1);
            assert_eq!(coverage.verified[0], 0);
        }
        if step == 6 {
            assert_eq!(coverage.stale(step, N as u64), 1);
            assert_eq!(coverage.attempted, [1, 2, 3, 4, 5, 6]);
        }
        if step == 7 {
            assert_eq!(result.checked, 1);
            assert_eq!(coverage.verified[0], 7);
            assert_eq!(coverage.stale(step, N as u64), 0);
        }
    }
}
