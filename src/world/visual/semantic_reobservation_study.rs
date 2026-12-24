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
    generation: u64,
    sequence: u64,
}
impl DiskReadback {
    fn new(case: Case, sequence: u64) -> Self {
        Self::new_bound(case, 1, sequence)
    }
    fn new_bound(case: Case, generation: u64, sequence: u64) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "ReflexCore-semantic-reobservation-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("exclusive owned study directory");
        let result = Self {
            root,
            generation,
            sequence,
        };
        for i in 0..N {
            if case.unavailable == Some(i) {
                continue;
            }
            fs::write(
                result.path(i),
                format!("{}:{}:{}:{}", generation, sequence, i, case.actual[i]),
            )
            .unwrap();
        }
        result
    }
    fn path(&self, index: usize) -> PathBuf {
        self.root.join(format!("field-{index}.txt"))
    }
    fn read(&self, index: usize) -> Option<u32> {
        self.read_expected(index, self.generation, self.sequence)
    }
    fn read_expected(&self, index: usize, generation: u64, sequence: u64) -> Option<u32> {
        let text = fs::read_to_string(self.path(index)).ok()?;
        let prefix = format!("{}:{}:{}:", generation, sequence, index);
        text.strip_prefix(&prefix)?.parse().ok()
    }
    // A legitimate batch baseline for the same immutable owned fixture.
    // The generation and sequence are present in every file record.
    fn write_batch(&self, case: Case) {
        let mut lines = String::new();
        for i in 0..N {
            if case.unavailable == Some(i) {
                continue;
            }
            use std::fmt::Write as _;
            writeln!(
                &mut lines,
                "{}:{}:{}:{}",
                self.generation, self.sequence, i, case.actual[i]
            )
            .unwrap();
        }
        fs::write(self.root.join("batch.txt"), lines).unwrap();
    }
    fn read_batch(&self, generation: u64, sequence: u64) -> [Option<u32>; N] {
        let mut result = [None; N];
        let Ok(text) = fs::read_to_string(self.root.join("batch.txt")) else {
            return result;
        };
        let prefix = format!("{}:{}:", generation, sequence);
        let mut seen = 0u8;
        for line in text.lines() {
            let Some(payload) = line.strip_prefix(&prefix) else {
                return [None; N];
            };
            let Some((id, value)) = payload.split_once(':') else {
                return [None; N];
            };
            let Ok(i) = id.parse::<usize>() else {
                return [None; N];
            };
            if i >= N || seen & (1u8 << i) != 0 {
                return [None; N];
            }
            seen |= 1u8 << i;
            let Ok(v) = value.parse::<u32>() else {
                return [None; N];
            };
            result[i] = Some(v);
        }
        result
    }
}
impl Drop for DiskReadback {
    fn drop(&mut self) {
        for i in 0..N {
            let _ = fs::remove_file(self.path(i));
        }
        let _ = fs::remove_file(self.root.join("batch.txt"));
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

    // At most budget independent field reads. In reserved mode the
    // oldest attempted field gets a slot before any visible hint.
    fn bounded_targets(&self, pending: u8, budget: usize, reserve: bool) -> u8 {
        let mut mask = 0u8;
        if budget > 0 && reserve {
            let i = (0..N).min_by_key(|i| (self.attempted[*i], *i)).unwrap();
            mask |= 1u8 << i;
        }
        while (mask.count_ones() as usize) < budget {
            let Some(i) = (0..N)
                .filter(|i| pending & (1u8 << i) != 0 && mask & (1u8 << i) == 0)
                .min_by_key(|i| (self.attempted[*i], *i))
            else {
                break;
            };
            mask |= 1u8 << i;
        }
        mask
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

// Mixed-load comparison: independently execute four arms on the same
// immutable frame/provider. Record wall time only for the local readback
// call, not fixture setup, WinRT/UIA, or desktop rendering. The batch arm
// reads a real separate immutable file snapshot with one reopen.
#[derive(Clone, Copy, Default)]
struct LoadTotals {
    rounds: usize,
    reads: usize,
    wall_ns: u128,
    verified_changes: u32,
}

impl LoadTotals {
    fn record(&mut self, elapsed: u128, rounds: usize, result: Verified) {
        self.rounds += rounds;
        self.reads += result.reads;
        self.wall_ns += elapsed;
        self.verified_changes += result.changed.count_ones();
    }
}

fn measured(f: impl FnOnce() -> Verified) -> (Verified, u128) {
    let at = Instant::now();
    let result = f();
    (result, at.elapsed().as_nanos())
}

#[test]
fn mixed_visible_load_cannot_starve_reserved_hidden_coverage() {
    // All six hidden positions, all six onset phases, three independent
    // visible workloads: zero, recurring one, or saturated five. Each
    // oldest-attempt policy has a hard two-field read limit and one
    // reserved field. The targeted-only same-limit comparator gets no
    // hidden oracle or access to the full/batched result.
    const CYCLES: u64 = 18;
    const PIXELS: &[u8] = &[0; 128 * 96 * 4];
    for load in [0, 1, 5] {
        for timeout in [false, true] {
            let mut stats = [[LoadTotals::default(); 4]; 2];
            let mut delay_max = [0u64; 2];
            let mut cases = 0usize;
            for hidden in 0..N {
                for onset in 1..=6u64 {
                    cases += 1;
                    let first = observation(1);
                    let labels = display(BEFORE, Input::Complete);
                    let (delta, tiles) =
                        Layout::compare(None, first, PIXELS, &labels, false, false);
                    let mut prior = Layout::retain(first, delta, labels, false, tiles);
                    let mut visible = BEFORE;
                    let mut targeted = Coverage::new();
                    let mut reserved = Coverage::new();
                    let mut detected = [None, None];
                    for step in 1..=CYCLES {
                        // Only the fixture knows which field is hidden.
                        let visible_indices: Vec<_> = (0..N).filter(|i| *i != hidden).collect();
                        if load == 1 {
                            visible
                                [visible_indices[(step as usize - 1) % visible_indices.len()]] += 1;
                        } else if load == 5 {
                            for i in &visible_indices {
                                visible[*i] += 1;
                            }
                        }
                        let frame = observation(step + 1);
                        let labels = display(visible, Input::Complete);
                        let (delta, tiles) =
                            Layout::compare(Some(&prior), frame, PIXELS, &labels, false, false);
                        let pending = selective_targets(&delta, &labels);
                        assert_eq!(pending.count_ones(), load);
                        assert_eq!(pending & (1 << hidden), 0);
                        // Timeouts are a six-cycle fixture outage, not an
                        // inferred negative read; success later is possible.
                        let unavailable =
                            (timeout && step >= onset && step < onset + 6).then_some(hidden);
                        let mut actual = visible;
                        if step >= onset {
                            actual[hidden] += 1;
                        }
                        let case = Case {
                            name: "mixed",
                            actual,
                            observed: visible,
                            input: Input::Complete,
                            unavailable,
                        };
                        let memory = MemoryReadback::new(case);
                        let disk = DiskReadback::new(case, step + 1);
                        disk.write_batch(case);
                        let targeted_mask = targeted.bounded_targets(pending, 2, false);
                        let reserved_mask = reserved.bounded_targets(pending, 2, true);
                        assert!(targeted_mask.count_ones() <= 2 && reserved_mask.count_ones() <= 2);
                        // Alternate first/last arms across cycles, and
                        // keep all comparison values private to evaluation.
                        let mut memory_results = [None; 4];
                        let mut disk_results = [None; 4];
                        let order = if step % 2 == 0 {
                            [0, 1, 2, 3]
                        } else {
                            [3, 2, 1, 0]
                        };
                        for arm in order {
                            let (m, d) = match arm {
                                0 => (
                                    measured(|| verify(ALL, |i| memory.read(i))),
                                    measured(|| verify(ALL, |i| disk.read(i))),
                                ),
                                1 => (
                                    measured(|| {
                                        let snapshot = memory.0;
                                        verify(ALL, |i| snapshot[i])
                                    }),
                                    measured(|| {
                                        let snapshot = disk.read_batch(1, step + 1);
                                        verify(ALL, |i| snapshot[i])
                                    }),
                                ),
                                2 => (
                                    measured(|| verify(targeted_mask, |i| memory.read(i))),
                                    measured(|| verify(targeted_mask, |i| disk.read(i))),
                                ),
                                _ => (
                                    measured(|| verify(reserved_mask, |i| memory.read(i))),
                                    measured(|| verify(reserved_mask, |i| disk.read(i))),
                                ),
                            };
                            // Full batch counts as one actual acquisition
                            // round trip, while the result still has 6 fields.
                            let rounds = if arm == 1 { 1 } else { m.0.reads };
                            stats[0][arm].record(m.1, rounds, m.0);
                            stats[1][arm].record(d.1, rounds, d.0);
                            assert_eq!(m.0, d.0);
                            memory_results[arm] = Some(m.0);
                            disk_results[arm] = Some(d.0);
                        }
                        let full = memory_results[0].unwrap();
                        let batch = memory_results[1].unwrap();
                        let t = memory_results[2].unwrap();
                        let r = memory_results[3].unwrap();
                        assert_eq!(full, batch);
                        assert_eq!(disk_results, memory_results);
                        assert_eq!(t.changed, full.changed & t.checked);
                        assert_eq!(r.changed, full.changed & r.checked);
                        assert_eq!(t.unknown, full.unknown & targeted_mask);
                        assert_eq!(r.unknown, full.unknown & reserved_mask);
                        assert_eq!(t.changed & (1 << hidden), 0);
                        let last = reserved.verified[hidden];
                        targeted.record(step, t);
                        reserved.record(step, r);
                        if r.unknown & (1 << hidden) != 0 {
                            assert_eq!(reserved.verified[hidden], last);
                        }
                        // A timeout cannot establish the hidden change.
                        if r.changed & (1 << hidden) != 0 {
                            assert!(step >= onset && unavailable.is_none());
                            for first in &mut detected {
                                if first.is_none() {
                                    *first = Some(step);
                                }
                            }
                        }
                        prior = Layout::retain(frame, delta, labels, false, tiles);
                    }
                    for domain in 0..2 {
                        let delay = detected[domain].unwrap() - onset;
                        assert!(delay <= if timeout { 11 } else { 5 });
                        delay_max[domain] = delay_max[domain].max(delay);
                    }
                }
            }
            for domain in 0..2 {
                let [full, batch, target, reserve] = stats[domain];
                assert_eq!(full.reads, cases * CYCLES as usize * N);
                assert_eq!(batch.reads, full.reads);
                assert_eq!(batch.rounds, cases * CYCLES as usize);
                // Fix the observed workload's expected call budget and
                // detection latency; a change in selector behavior must be
                // reviewed rather than silently changing the scorecard.
                let (target_reads, reserved_reads, delay) = match load {
                    0 => (0, 648, 5),
                    1 => (648, 774, 5),
                    5 => (1296, 1296, 3),
                    _ => unreachable!(),
                };
                assert_eq!(target.reads, target_reads);
                assert_eq!(reserve.reads, reserved_reads);
                assert_eq!(delay_max[domain], delay + if timeout { 6 } else { 0 });
                assert!(reserve.reads <= cases * CYCLES as usize * 2);
                println!("mixed provider={} load={} timeout={} cases={} full_reads={} batch_rounds={} target_reads={} reserve_reads={} delay_max={} full_ms={:.3} batch_ms={:.3} target_ms={:.3} reserve_ms={:.3} full_changes={} target_changes={} reserve_changes={}",
                    domain,load,timeout,cases,full.reads,batch.rounds,target.reads,reserve.reads,delay_max[domain],
                    full.wall_ns as f64/1e6,batch.wall_ns as f64/1e6,target.wall_ns as f64/1e6,reserve.wall_ns as f64/1e6,
                    full.verified_changes,target.verified_changes,reserve.verified_changes);
            }
        }
    }
}

#[test]
fn paused_and_rebound_coverage_refuses_old_generation_receipts() {
    let case = Case {
        name: "rebind",
        actual: [11, 20, 30, 40, 50, 60],
        observed: BEFORE,
        input: Input::Complete,
        unavailable: None,
    };
    let old = DiskReadback::new_bound(case, 1, 1);
    old.write_batch(case);
    let mut coverage = Coverage::new();
    let result = verify(ALL, |i| old.read_expected(i, 1, 1));
    coverage.record(1, result);
    assert_eq!(coverage.stale(1, 6), 0);
    // Pause produces no receipt; freshness expires. A new generation
    // begins with no confirmed values, including same sequence number.
    assert_eq!(coverage.stale(7, 6), ALL);
    let mut coverage = Coverage::new();
    let refused = verify(ALL, |i| old.read_expected(i, 2, 1));
    assert_eq!(refused.unknown, ALL);
    assert_eq!(old.read_batch(2, 1), [None; N]);
    coverage.record(1, refused);
    assert_eq!(coverage.stale(1, 6), ALL);
    let fresh = DiskReadback::new_bound(case, 2, 1);
    fresh.write_batch(case);
    let verified = verify(ALL, |i| fresh.read_expected(i, 2, 1));
    coverage.record(2, verified);
    assert_eq!(coverage.stale(2, 6), 0);
}

// Same owned states and workload, now through the candidate reusable
// scheduler. Costs are declared synthetic units (not native UIA timing):
// batch-capable source 1 vs per-field 3, selective source cap 2.
// A full result is never passed to the selector.
#[test]
fn bound_scheduler_preserves_quality_and_distinguishes_adapter_costs() {
    use super::reobservation_budget::{Binding, Budget, Mode, Receipt, Scheduler};
    let mut counts = [[0usize; 3]; 2]; // acquisitions, fields, max delay
    for hidden in 0..N {
        for onset in 1..=6u64 {
            for mode in 0..2 {
                let mut key = [0; 32];
                key[0] = 1 + mode as u8;
                key[1] = hidden as u8;
                key[2] = onset as u8;
                let binding = Binding(key);
                let mut scheduler = Scheduler::new(binding, ALL).unwrap();
                let mut first = None;
                const PIXELS: &[u8] = &[0; 128 * 96 * 4];
                let frame = observation(1);
                let labels = display(BEFORE, Input::Complete);
                let (d, tiles) = Layout::compare(None, frame, PIXELS, &labels, false, false);
                let mut prior = Layout::retain(frame, d, labels, false, tiles);
                for step in 1..=18u64 {
                    let mut visible = BEFORE;
                    for (i, v) in visible.iter_mut().enumerate() {
                        if i != hidden {
                            *v += step as u32;
                        }
                    }
                    let mut actual = visible;
                    if step >= onset {
                        actual[hidden] += 1;
                    }
                    let unavailable = (step >= onset && step < onset + 6).then_some(hidden);
                    let case = Case {
                        name: "bound-scheduler",
                        actual,
                        observed: visible,
                        input: Input::Complete,
                        unavailable,
                    };
                    let disk = DiskReadback::new_bound(case, 7, step);
                    disk.write_batch(case);
                    let budget = if mode == 0 {
                        Budget {
                            fields: 6,
                            cost: 6,
                            addressed_cost: 3,
                            full_batch_cost: Some(1),
                        }
                    } else {
                        Budget {
                            fields: 2,
                            cost: 6,
                            addressed_cost: 3,
                            full_batch_cost: None,
                        }
                    };
                    let now = step * 10;
                    let frame = observation(step + 1);
                    let labels = display(visible, Input::Complete);
                    let (d, tiles) =
                        Layout::compare(Some(&prior), frame, PIXELS, &labels, false, false);
                    let hints = selective_targets(&d, &labels);
                    assert_eq!(hints, ALL & !(1 << hidden));
                    prior = Layout::retain(frame, d, labels, false, tiles);
                    let plan = scheduler.begin(now, step, 5, hints, budget).unwrap();
                    let full = verify(ALL, |i| disk.read_expected(i, 7, step));
                    let checked = match plan.mode() {
                        Mode::Batch => {
                            counts[mode][0] += 1;
                            let snapshot = disk.read_batch(7, step);
                            verify(plan.selected(), |i| snapshot[i])
                        }
                        Mode::Addressed => {
                            counts[mode][0] += plan.selected().count_ones() as usize;
                            verify(plan.selected(), |i| disk.read_expected(i, 7, step))
                        }
                    };
                    counts[mode][1] += checked.reads;
                    assert_eq!(checked.changed, full.changed & checked.checked);
                    assert_eq!(checked.unknown, full.unknown & plan.selected());
                    assert!(scheduler.settle(
                        now + 1,
                        Receipt {
                            plan,
                            observed_at: now,
                            verified: checked.checked,
                            unavailable: checked.unknown
                        }
                    ));
                    assert_eq!(
                        scheduler.stale(now + 1, 100) & checked.unknown,
                        checked.unknown
                    );
                    if checked.changed & (1 << hidden) != 0 {
                        assert!(step >= onset + 6);
                        if first.is_none() {
                            first = Some(step);
                        }
                    }
                }
                let delay = first.unwrap() - onset;
                counts[mode][2] = counts[mode][2].max(delay as usize);
            }
        }
    }
    assert_eq!(counts, [[648, 3888, 6], [1296, 1296, 9]]);
    println!("bound study, batch vs addressed: {:?}", counts);
}
