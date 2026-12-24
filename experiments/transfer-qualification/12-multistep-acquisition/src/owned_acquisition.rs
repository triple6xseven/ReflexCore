//! Independent byte readback around a bounded owned file effect. This is a
//! local acquisition test, not a production authority or durable memory.
//! No user path, actual game, Windows input, or externally supplied receipt.
use super::*;
use crate::contract::{Candidate, Outcome};
use std::{
    fs,
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
const C: Context = Context {
    run: 71,
    adapter: "owned-linux-copy-fixture",
    feature_schema: 1,
    normalizer: 1,
    verifier: "independent-byte-readback",
    verifier_version: 1,
    session: 13,
    generation: 1,
};
const TWO: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Slot {
    dev: u64,
    ino: u64,
    bytes: Vec<u8>,
}
fn read_slot(p: &Path) -> Result<Slot> {
    let a = fs::symlink_metadata(p).map_err(|_| "missing slot")?;
    if !a.is_file() || a.file_type().is_symlink() || a.len() > 4096 {
        return Err("unexpected slot");
    }
    let bytes = fs::read(p).map_err(|_| "unreadable slot")?;
    let b = fs::symlink_metadata(p).map_err(|_| "lost slot")?;
    if !b.is_file()
        || a.dev() != b.dev()
        || a.ino() != b.ino()
        || a.len() != b.len()
        || a.mtime() != b.mtime()
        || a.mtime_nsec() != b.mtime_nsec()
        || bytes.len() as u64 != a.len()
    {
        return Err("slot changed during read");
    }
    Ok(Slot {
        dev: a.dev(),
        ino: a.ino(),
        bytes,
    })
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    root_id: (u64, u64),
    source: [Slot; TWO],
    output: [Slot; TWO],
}
impl Snapshot {
    fn complete(&self) -> usize {
        (0..TWO)
            .filter(|&i| self.source[i].bytes == self.output[i].bytes)
            .count()
    }
}
struct Owned {
    root: PathBuf,
    identity: (u64, u64),
}
impl Owned {
    fn new(correct: [bool; TWO]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "reflex-acq-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("new disposable directory");
        let meta = fs::symlink_metadata(&root).expect("owned root identity");
        let w = Self {
            root,
            identity: (meta.dev(), meta.ino()),
        };
        for (i, payload) in [b"ABCD", b"WXYZ"].iter().enumerate() {
            fs::write(w.source(i), payload).unwrap();
            fs::write(
                w.output(i),
                if correct[i] {
                    payload.as_slice()
                } else {
                    b"0000"
                },
            )
            .unwrap();
        }
        w
    }
    fn source(&self, i: usize) -> PathBuf {
        assert!(i < TWO);
        self.root.join(format!("src-{i}"))
    }
    fn output(&self, i: usize) -> PathBuf {
        assert!(i < TWO);
        self.root.join(format!("dst-{i}"))
    }
    fn root_stamp(&self) -> Result<(u64, u64)> {
        let meta = fs::symlink_metadata(&self.root).map_err(|_| "lost root")?;
        let id = (meta.dev(), meta.ino());
        if !meta.is_dir() || meta.file_type().is_symlink() || id != self.identity {
            return Err("foreign root");
        }
        Ok(id)
    }
    fn snapshot(&self) -> Result<Snapshot> {
        Ok(Snapshot {
            root_id: self.root_stamp()?,
            source: [read_slot(&self.source(0))?, read_slot(&self.source(1))?],
            output: [read_slot(&self.output(0))?, read_slot(&self.output(1))?],
        })
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        if self.root_stamp().is_ok() {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

/// The immutable pre-decision state belongs to this one token; no policy can
/// supply a post-action label. A production owner must also bind actual file
/// handles, permissions, and foreground scope (not qualified here).
#[derive(Clone)]
struct Bound {
    decision: Decision,
    before: Snapshot,
}
fn bind(w: &Owned, id: u64, case: u64, panel: Panel, seq: u64, candidate: u8) -> Result<Bound> {
    let before = w.snapshot()?;
    if before.complete() == TWO {
        return Err("goal already satisfied");
    }
    let candidates = (0..TWO)
        .map(|i| Candidate {
            id: i as u8,
            legal: true,
            features: [
                (TWO - before.complete()) as f32 / TWO as f32,
                0.,
                0.,
                1.,
                1. / 16.,
                1. / 48.,
                if before.output[i].bytes == before.source[i].bytes {
                    0.
                } else {
                    1.
                },
                0.,
            ],
        })
        .collect();
    let decision = Decision {
        context: C,
        id,
        pre_seq: seq,
        observation: Observation {
            id: case,
            panel,
            candidates,
        },
        candidate,
    };
    decision
        .observation
        .validate()
        .map_err(|_| "invalid observation")?;
    if candidate >= TWO as u8 {
        return Err("illegal candidate");
    }
    Ok(Bound { decision, before })
}
#[derive(Clone)]
struct Attempt {
    bound: Bound,
    operations: u32,
    writes: u32,
    disposition: SettledAttempt,
    dispatch_seq: u64,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum SettledAttempt {
    CopyReturned,
    KnownWriteFailure,
}
#[derive(Clone, Copy)]
enum Mode {
    Copy,
    ObservedFailedAttempt,
}
fn dispatch(w: &Owned, b: &Bound, seq: u64, mode: Mode) -> Result<Attempt> {
    if seq <= b.decision.pre_seq || b.decision.context != C {
        return Err("stale dispatch context");
    }
    if w.snapshot()? != b.before {
        return Err("prestate no longer current");
    }
    let i = usize::from(b.decision.candidate);
    if i >= TWO {
        return Err("illegal candidate");
    }
    let (writes, disposition) = match mode {
        Mode::Copy => {
            // Actual in-place copy on a verified fixture slot. Successful return
            // only counts an operation, never proves the selected effect.
            fs::copy(w.source(i), w.output(i))
                .map_err(|_| "copy failed without verified effect")?;
            (1, SettledAttempt::CopyReturned)
        }
        Mode::ObservedFailedAttempt => {
            // A controlled real write failure on the selected owned slot:
            // the fixture executor intentionally has a read-only handle.
            // This is a settled attempted operation, not a fabricated success/count.
            let mut handle =
                fs::File::open(w.output(i)).map_err(|_| "open failed before attempt")?;
            if handle.write_all(&b.before.source[i].bytes).is_ok() {
                return Err("negative fixture unexpectedly wrote bytes");
            }
            (0, SettledAttempt::KnownWriteFailure)
        }
    };
    Ok(Attempt {
        bound: b.clone(),
        operations: 1,
        writes,
        disposition,
        dispatch_seq: seq,
    })
}
fn terminal(b: &Bound, witness: Witness, post_seq: Option<u64>) -> Receipt {
    Receipt {
        observed_decision: b.decision.clone(),
        post_seq,
        witness,
    }
}
fn same_bound(a: &Bound, b: &Bound) -> bool {
    a.before == b.before
        && a.decision.context == b.decision.context
        && a.decision.id == b.decision.id
        && a.decision.pre_seq == b.decision.pre_seq
        && a.decision.candidate == b.decision.candidate
        && exact_observation(&a.decision.observation, &b.decision.observation)
}
/// Independent verification reads all four files; selected ID, prestate and
/// receipt identity must agree. Changing the other output invalidates the
/// causal witness. A proved no-op is a negative label, unlike Unknown.
fn verify_record(
    w: &Owned,
    b: &Bound,
    a: &Attempt,
    post: u64,
) -> Result<(Receipt, Option<Snapshot>)> {
    if !same_bound(b, &a.bound) || post <= a.dispatch_seq || a.dispatch_seq <= b.decision.pre_seq {
        return Err("attempt does not bind or settle newer");
    }
    if a.operations != 1
        || (a.disposition == SettledAttempt::CopyReturned && a.writes != 1)
        || (a.disposition == SettledAttempt::KnownWriteFailure && a.writes != 0)
    {
        return Err("attempt counters do not agree with settled operation");
    }
    let after = match w.snapshot() {
        Ok(s) => s,
        Err(_) => return Ok((terminal(b, Witness::Unknown, Some(post)), None)),
    };
    let i = usize::from(b.decision.candidate);
    if after.root_id != b.before.root_id
        || after.source != b.before.source
        || (0..TWO).any(|j| {
            after.output[j].dev != b.before.output[j].dev
                || after.output[j].ino != b.before.output[j].ino
        })
        || (0..TWO).any(|j| j != i && after.output[j] != b.before.output[j])
    {
        return Ok((terminal(b, Witness::Unknown, Some(post)), None));
    }
    let selected_correct = after.output[i].bytes == after.source[i].bytes;
    let unchanged = after.output[i] == b.before.output[i];
    if !selected_correct && !unchanged {
        return Ok((terminal(b, Witness::Unknown, Some(post)), None));
    }
    // Do not attribute a new correct output to a known zero-write attempt.
    if a.writes == 0 && !unchanged {
        return Ok((terminal(b, Witness::Unknown, Some(post)), None));
    }
    let old = b.before.complete();
    let now = after.complete();
    if now < old {
        return Ok((terminal(b, Witness::Unknown, Some(post)), None));
    }
    let outcome = Outcome {
        metrics: [
            (now - old) as f32 / (TWO - old) as f32,
            a.operations as f32 / 16.,
            a.writes as f32 / 48.,
            if now < TWO { 1. } else { 0. },
        ],
    };
    outcome.validate().map_err(|_| "invalid outcome")?;
    Ok((
        terminal(b, Witness::Verified(outcome), Some(post)),
        Some(after),
    ))
}
fn verify(w: &Owned, b: &Bound, a: &Attempt, post: u64) -> Result<Receipt> {
    Ok(verify_record(w, b, a, post)?.0)
}

#[derive(Default)]
struct Batch(Vec<Sample>);
impl Batch {
    fn accept(&mut self, gate: &mut Gate, receipt: Receipt) -> Result<()> {
        if let Closed::Training(s) = gate.finish(receipt)? {
            self.0.push(s);
        }
        Ok(())
    }
    fn fit(&self, model: &mut crate::model::Model) -> std::result::Result<(), String> {
        model.fit(&self.0, 64)
    }
}
// The exact owned footprint and the decision gate must have one owner. A
// normalized Observation alone cannot distinguish identical states in two
// different roots. Also consume dispatch before I/O, not after byte changes.
struct Owner {
    gate: Gate,
    pending: Option<Bound>,
    consumed_dispatch: bool,
    attempt: Option<Attempt>,
    batch: Batch,
}
impl Owner {
    fn new(cases: &[(u64, Panel)]) -> Self {
        Self {
            gate: gate(cases),
            pending: None,
            consumed_dispatch: false,
            attempt: None,
            batch: Batch::default(),
        }
    }
    fn begin(
        &mut self,
        w: &Owned,
        id: u64,
        case: u64,
        panel: Panel,
        seq: u64,
        candidate: u8,
    ) -> Result<()> {
        let b = bind(w, id, case, panel, seq, candidate)?;
        self.gate.begin(b.decision.clone())?;
        self.pending = Some(b);
        self.consumed_dispatch = false;
        self.attempt = None;
        Ok(())
    }
    fn dispatch(&mut self, w: &Owned, seq: u64, mode: Mode) -> Result<()> {
        let b = self.pending.as_ref().ok_or("no owner reservation")?;
        if w.root_stamp()? != b.before.root_id {
            return Err("owner footprint mismatch");
        }
        if self.consumed_dispatch {
            return Err("dispatch already consumed");
        }
        if seq <= self.gate.sequence {
            return Err("dispatch event is not newer");
        }
        // The known dispatch event advances the sequence floor even if the
        // result is later Unknown or Interrupted. Do not invent a post read.
        // A failed/stale attempt cannot acquire a second write under this
        // decision. The owner must close it, then acquire a new observation.
        self.gate.sequence = seq;
        self.consumed_dispatch = true;
        self.attempt = Some(dispatch(w, b, seq, mode)?);
        Ok(())
    }
    fn settle_record(
        &mut self,
        w: &Owned,
        post: u64,
    ) -> Result<(Receipt, Option<Snapshot>, Closed)> {
        let b = self.pending.as_ref().ok_or("no owner reservation")?;
        if w.root_stamp()? != b.before.root_id {
            return Err("foreign settlement footprint");
        }
        let a = self.attempt.as_ref().ok_or("no known settled attempt")?;
        let (receipt, snapshot) = verify_record(w, b, a, post)?;
        let closed = self.gate.finish(receipt.clone())?;
        self.pending = None;
        self.attempt = None;
        Ok((receipt, snapshot, closed))
    }
    fn settle(&mut self, w: &Owned, post: u64) -> Result<()> {
        let (_, _, closed) = self.settle_record(w, post)?;
        if let Closed::Training(s) = closed {
            self.batch.0.push(s);
        }
        Ok(())
    }
    fn close_unknown(&mut self, interrupted: bool) -> Result<()> {
        let b = self.pending.as_ref().ok_or("no owner reservation")?;
        self.batch.accept(
            &mut self.gate,
            terminal(
                b,
                if interrupted {
                    Witness::Interrupted
                } else {
                    Witness::Unknown
                },
                None,
            ),
        )?;
        self.pending = None;
        self.attempt = None;
        Ok(())
    }
}
fn gate(cases: &[(u64, Panel)]) -> Gate {
    Gate::new(C, cases).unwrap()
}
fn sample_for(w: &Owned, b: &Bound, mode: Mode) -> Receipt {
    let a = dispatch(w, b, b.decision.pre_seq + 1, mode).unwrap();
    verify(w, b, &a, b.decision.pre_seq + 2).unwrap()
}
fn replace_preserving_mtime(p: &Path, bytes: &[u8]) {
    let m = fs::metadata(p).unwrap().modified().unwrap();
    fs::write(p, bytes).unwrap();
    fs::File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(m)
        .unwrap();
    assert_eq!(fs::metadata(p).unwrap().modified().unwrap(), m);
}

#[test]
fn real_copy_and_complete_outcomes_are_independently_read() {
    for (i, correct) in [[false, false], [false, true]].into_iter().enumerate() {
        let w = Owned::new(correct);
        let case = 10 + i as u64;
        let mut g = gate(&[(case, Panel::TargetAdapt)]);
        let b = bind(&w, 1, case, Panel::TargetAdapt, 10, 0).unwrap();
        g.begin(b.decision.clone()).unwrap();
        let mut batch = Batch::default();
        batch
            .accept(&mut g, sample_for(&w, &b, Mode::Copy))
            .unwrap();
        assert_eq!(w.snapshot().unwrap().output[0].bytes, b"ABCD");
        assert_eq!(batch.0.len(), 1);
        assert_eq!(
            batch.0[0].metrics,
            [
                if i == 0 { 0.5 } else { 1. },
                1. / 16.,
                1. / 48.,
                if i == 0 { 1. } else { 0. }
            ]
        );
    }
}
#[test]
fn verified_no_progress_is_a_real_negative_label() {
    for (correct, mode, chosen) in [
        ([false, false], Mode::ObservedFailedAttempt, 0),
        ([true, false], Mode::Copy, 0),
    ] {
        let w = Owned::new(correct);
        let mut g = gate(&[(10, Panel::TargetAdapt)]);
        let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, chosen).unwrap();
        g.begin(b.decision.clone()).unwrap();
        let mut batch = Batch::default();
        batch.accept(&mut g, sample_for(&w, &b, mode)).unwrap();
        assert_eq!(batch.0.len(), 1);
        assert_eq!(batch.0[0].metrics[0], 0.);
        assert_eq!(batch.0[0].metrics[3], 1.);
    }
}
#[test]
fn stale_bytes_even_with_restored_mtime_refuse_before_write() {
    let w = Owned::new([false, false]);
    let before = w.snapshot().unwrap();
    let mut g = gate(&[(10, Panel::TargetAdapt)]);
    let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    g.begin(b.decision.clone()).unwrap();
    replace_preserving_mtime(&w.output(1), b"5555");
    assert!(dispatch(&w, &b, 11, Mode::Copy).is_err());
    assert_eq!(w.snapshot().unwrap().output[0], before.output[0]);
    let mut batch = Batch::default();
    batch
        .accept(&mut g, terminal(&b, Witness::Unknown, None))
        .unwrap();
    assert!(batch.0.is_empty());
    assert!(g.begin(b.decision.clone()).is_err());
}
#[test]
fn source_replacement_or_symlink_refuses_before_write() {
    for symlink in [false, true] {
        let w = Owned::new([false, false]);
        let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
        let old = w.source(0);
        let saved = w.root.join("saved");
        fs::rename(&old, &saved).unwrap();
        if symlink {
            std::os::unix::fs::symlink(&saved, &old).unwrap();
        } else {
            fs::write(&old, b"ABCD").unwrap();
        }
        assert!(dispatch(&w, &b, 11, Mode::Copy).is_err());
        assert_eq!(fs::read(w.output(0)).unwrap(), b"0000");
    }
}
#[test]
fn success_return_cannot_substitute_for_byte_effect() {
    let w = Owned::new([false, false]);
    let mut g = gate(&[(10, Panel::TargetAdapt)]);
    let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    g.begin(b.decision.clone()).unwrap();
    let a = dispatch(&w, &b, 11, Mode::Copy).unwrap();
    assert_eq!(a.writes, 1);
    replace_preserving_mtime(&w.output(0), b"FAKE");
    let r = verify(&w, &b, &a, 12).unwrap();
    assert!(matches!(r.witness, Witness::Unknown));
    let mut batch = Batch::default();
    batch.accept(&mut g, r).unwrap();
    assert!(batch.0.is_empty());
}
#[test]
fn wrong_or_extra_output_cannot_qualify_the_selected_effect() {
    for wrong_only in [true, false] {
        let w = Owned::new([false, false]);
        let mut g = gate(&[(10, Panel::TargetAdapt)]);
        let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
        g.begin(b.decision.clone()).unwrap();
        let a = dispatch(
            &w,
            &b,
            11,
            if wrong_only {
                Mode::ObservedFailedAttempt
            } else {
                Mode::Copy
            },
        )
        .unwrap();
        fs::copy(w.source(1), w.output(1)).unwrap();
        let r = verify(&w, &b, &a, 12).unwrap();
        assert!(matches!(r.witness, Witness::Unknown));
        let mut batch = Batch::default();
        batch.accept(&mut g, r).unwrap();
        assert!(batch.0.is_empty());
    }
}
#[test]
fn intruding_success_after_known_failed_attempt_is_not_its_effect() {
    let w = Owned::new([false, false]);
    let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    let a = dispatch(&w, &b, 11, Mode::ObservedFailedAttempt).unwrap();
    fs::copy(w.source(0), w.output(0)).unwrap();
    assert!(matches!(
        verify(&w, &b, &a, 12).unwrap().witness,
        Witness::Unknown
    ));
}
#[test]
fn replaced_output_and_changed_source_after_dispatch_are_unknown() {
    for source in [false, true] {
        let w = Owned::new([false, false]);
        let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
        let a = dispatch(&w, &b, 11, Mode::Copy).unwrap();
        if source {
            replace_preserving_mtime(&w.source(0), b"ZZZZ");
        } else {
            let p = w.output(0);
            fs::rename(&p, w.root.join("saved-output")).unwrap();
            fs::write(p, b"ABCD").unwrap();
        }
        assert!(matches!(
            verify(&w, &b, &a, 12).unwrap().witness,
            Witness::Unknown
        ));
    }
}
#[test]
fn foreign_attempt_stale_sequence_and_receipt_replay_refuse() {
    let w = Owned::new([false, false]);
    let other = Owned::new([false, false]);
    let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    let c = bind(&other, 2, 11, Panel::TargetAdapt, 10, 0).unwrap();
    let mut g = gate(&[(10, Panel::TargetAdapt), (11, Panel::TargetAdapt)]);
    g.begin(b.decision.clone()).unwrap();
    let a = dispatch(&w, &b, 11, Mode::Copy).unwrap();
    let foreign = dispatch(&other, &c, 11, Mode::Copy).unwrap();
    assert!(verify(&w, &b, &foreign, 12).is_err());
    assert!(verify(&w, &b, &a, 11).is_err());
    let r = verify(&w, &b, &a, 12).unwrap();
    let mut batch = Batch::default();
    batch.accept(&mut g, r.clone()).unwrap();
    assert!(batch.accept(&mut g, r).is_err());
    assert_eq!(batch.0.len(), 1);
}
#[test]
fn holdout_reads_real_bytes_but_never_enters_training() {
    let w = Owned::new([false, true]);
    let mut g = gate(&[(10, Panel::TargetTest)]);
    let b = bind(&w, 1, 10, Panel::TargetTest, 10, 0).unwrap();
    let mut forged = b.decision.clone();
    forged.observation.panel = Panel::TargetAdapt;
    assert!(g.begin(forged).is_err());
    g.begin(b.decision.clone()).unwrap();
    let r = sample_for(&w, &b, Mode::Copy);
    assert!(matches!(r.witness, Witness::Verified(_)));
    let mut batch = Batch::default();
    batch.accept(&mut g, r).unwrap();
    assert!(batch.0.is_empty());
}
#[test]
fn interruption_consumes_pending_case_without_touching_files() {
    let w = Owned::new([false, false]);
    let mut g = gate(&[(10, Panel::TargetAdapt)]);
    let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    g.begin(b.decision.clone()).unwrap();
    let mut batch = Batch::default();
    batch
        .accept(&mut g, terminal(&b, Witness::Interrupted, None))
        .unwrap();
    assert!(batch.0.is_empty());
    assert_eq!(w.snapshot().unwrap(), b.before);
    assert!(g.begin(b.decision.clone()).is_err());
}
#[test]
fn only_qualified_actual_samples_feed_bounded_fit() {
    let cases: Vec<_> = (0..16)
        .map(|i| {
            (
                100 + i,
                if i == 14 {
                    Panel::TargetTest
                } else {
                    Panel::TargetAdapt
                },
            )
        })
        .collect();
    let mut owner = Owner::new(&cases);
    for (i, &(case, panel)) in cases.iter().enumerate() {
        let w = Owned::new([false, i % 3 == 0]);
        let pre = 1 + i as u64 * 4;
        owner
            .begin(&w, i as u64 + 1, case, panel, pre, (i % 2) as u8)
            .unwrap();
        if i == 15 {
            owner.close_unknown(true).unwrap();
        } else {
            owner
                .dispatch(
                    &w,
                    pre + 1,
                    if i % 4 == 0 {
                        Mode::ObservedFailedAttempt
                    } else {
                        Mode::Copy
                    },
                )
                .unwrap();
            owner.settle(&w, pre + 2).unwrap();
        }
    }
    let batch = owner.batch;
    assert_eq!(batch.0.len(), 14);
    let mut model = crate::model::Model::seeded(71);
    let before = model.weight_bytes();
    batch.fit(&mut model).unwrap();
    assert_ne!(before, model.weight_bytes());
    assert_eq!(model.weight_bytes().len(), 640);
    let mut empty_model = crate::model::Model::seeded(71);
    assert!(Batch::default().fit(&mut empty_model).is_err());
    assert_eq!(before, empty_model.weight_bytes());
    use sha2::{Digest, Sha256};
    println!("15 training attempts, 1 holdout, 1 interrupted among training, 14 independently verified actual samples; 640 bytes fit changed; no activation; initial_sha256={:x} final_sha256={:x}",Sha256::digest(before),Sha256::digest(model.weight_bytes()));
}

#[test]
fn malformed_settled_receipt_is_not_an_outcome() {
    let w = Owned::new([false, false]);
    let b = bind(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    let mut a = dispatch(&w, &b, 11, Mode::ObservedFailedAttempt).unwrap();
    a.writes = 1;
    assert!(verify(&w, &b, &a, 12).is_err());
    a.writes = 0;
    a.operations = 0;
    assert!(verify(&w, &b, &a, 12).is_err());
}

#[test]
fn owner_rejects_same_normalized_decision_in_a_different_root() {
    let original = Owned::new([false, false]);
    let foreign = Owned::new([false, false]);
    let a = bind(&original, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    let b = bind(&foreign, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    assert!(exact_observation(
        &a.decision.observation,
        &b.decision.observation
    ));
    assert_ne!(a.before, b.before);
    let mut owner = Owner::new(&[(10, Panel::TargetAdapt)]);
    owner
        .begin(&original, 1, 10, Panel::TargetAdapt, 10, 0)
        .unwrap();
    assert!(owner.dispatch(&foreign, 11, Mode::Copy).is_err());
    assert_eq!(foreign.snapshot().unwrap(), b.before);
    assert_eq!(original.snapshot().unwrap(), a.before);
    owner.dispatch(&original, 11, Mode::Copy).unwrap();
    assert!(owner.settle(&foreign, 12).is_err());
    assert!(owner.batch.0.is_empty());
    owner.settle(&original, 12).unwrap();
    assert_eq!(owner.batch.0.len(), 1);
}
#[test]
fn owner_consumes_dispatch_even_for_idempotent_bytes_and_after_settlement() {
    let w = Owned::new([true, false]);
    let mut owner = Owner::new(&[(10, Panel::TargetAdapt)]);
    owner.begin(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    owner.dispatch(&w, 11, Mode::Copy).unwrap();
    // Independently observable mtime sentinel: a real replay would overwrite it.
    let sentinel = std::time::UNIX_EPOCH + std::time::Duration::from_secs(100);
    fs::File::options()
        .write(true)
        .open(w.output(0))
        .unwrap()
        .set_modified(sentinel)
        .unwrap();
    assert!(owner.dispatch(&w, 12, Mode::Copy).is_err());
    assert_eq!(
        fs::metadata(w.output(0)).unwrap().modified().unwrap(),
        sentinel
    );
    owner.settle(&w, 13).unwrap();
    assert_eq!(owner.batch.0.len(), 1);
    assert!(owner.dispatch(&w, 14, Mode::Copy).is_err());
    assert!(owner.begin(&w, 1, 10, Panel::TargetAdapt, 15, 0).is_err());
    assert_eq!(
        fs::metadata(w.output(0)).unwrap().modified().unwrap(),
        sentinel
    );
}
#[test]
fn stale_owner_reservation_is_consumed_before_any_io() {
    let w = Owned::new([false, false]);
    let mut owner = Owner::new(&[(10, Panel::TargetAdapt)]);
    owner.begin(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    replace_preserving_mtime(&w.output(1), b"5555");
    assert!(owner.dispatch(&w, 11, Mode::Copy).is_err());
    replace_preserving_mtime(&w.output(1), b"0000");
    assert!(owner.dispatch(&w, 12, Mode::Copy).is_err());
    assert!(owner.settle(&w, 13).is_err());
    assert_eq!(fs::read(w.output(0)).unwrap(), b"0000");
    owner.close_unknown(false).unwrap();
    assert!(owner.batch.0.is_empty());
}

#[test]
fn unknown_close_retains_known_dispatch_sequence_without_fake_post() {
    let w = Owned::new([false, false]);
    let next = Owned::new([false, false]);
    let mut owner = Owner::new(&[(10, Panel::TargetAdapt), (11, Panel::TargetAdapt)]);
    owner.begin(&w, 1, 10, Panel::TargetAdapt, 10, 0).unwrap();
    owner.dispatch(&w, 20, Mode::Copy).unwrap();
    owner.close_unknown(false).unwrap();
    assert!(owner.batch.0.is_empty());
    assert!(owner
        .begin(&next, 2, 11, Panel::TargetAdapt, 11, 0)
        .is_err());
    assert!(owner
        .begin(&next, 2, 11, Panel::TargetAdapt, 20, 0)
        .is_err());
    owner
        .begin(&next, 2, 11, Panel::TargetAdapt, 21, 0)
        .unwrap();
    owner.dispatch(&next, 22, Mode::Copy).unwrap();
    owner.settle(&next, 23).unwrap();
    assert_eq!(owner.batch.0.len(), 1);
}

mod episode;
