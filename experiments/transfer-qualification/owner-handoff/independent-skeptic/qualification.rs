//! Independent disposable-file negative controls.
//! No product authority, no external paths or live UI; only unique synthetic temp dirs.
//! Exact bytes are compared directly; write success/count and metadata are not evidence.
use std::{
    cell::Cell,
    fs::{self, File, FileTimes},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static UNIQUE: AtomicU64 = AtomicU64::new(0);
const NAMES: [&str; 3] = ["owned-source", "owned-a", "owned-b"];
const SOURCE: &[u8] = b"expected";
const BEFORE_A: &[u8] = b"initialA";
const BEFORE_B: &[u8] = b"initialB";

struct Fixture {
    root: PathBuf,
    seq: Cell<u64>,
}
impl Fixture {
    fn new() -> io::Result<Self> {
        let root = std::env::temp_dir().join(format!(
            "dota-owned-qualification-{}-{}",
            std::process::id(),
            UNIQUE.fetch_add(1, Ordering::Relaxed)
        ));
        // Never reuse a pre-existing directory.
        fs::create_dir(&root)?;
        let fixture = Self {
            root,
            seq: Cell::new(0),
        };
        for (i, bytes) in [SOURCE, BEFORE_A, BEFORE_B].into_iter().enumerate() {
            fs::write(fixture.path(i), bytes)?;
        }
        Ok(fixture)
    }
    fn path(&self, i: usize) -> PathBuf {
        self.root.join(NAMES[i])
    }
    fn read(&self) -> io::Result<Observation> {
        // The verifier reads actual files independently, not executor-returned bytes.
        let bytes = [
            fs::read(self.path(0))?,
            fs::read(self.path(1))?,
            fs::read(self.path(2))?,
        ];
        let seq = self.seq.get() + 1;
        self.seq.set(seq);
        Ok(Observation { seq, bytes })
    }
    fn execute(&self, op: Operation) -> io::Result<Ack> {
        let count = fs::copy(self.path(0), self.path(op.destination()))?;
        Ok(Ack {
            op,
            write_reported: true,
            byte_count: count as usize,
            owner_settled: true,
            interrupted: false,
        })
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
#[derive(Clone, Debug)]
struct Observation {
    seq: u64,
    bytes: [Vec<u8>; 3],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    CopyA,
    CopyB,
}
impl Operation {
    fn destination(self) -> usize {
        match self {
            Self::CopyA => 1,
            Self::CopyB => 2,
        }
    }
}
#[derive(Clone, Copy)]
struct Ack {
    op: Operation,
    write_reported: bool,
    byte_count: usize,
    owner_settled: bool,
    interrupted: bool,
}
impl Ack {
    // False-positive controls deliberately fabricate a success/count acknowledgement.
    fn claimed(op: Operation) -> Self {
        Self {
            op,
            write_reported: true,
            byte_count: SOURCE.len(),
            owner_settled: false,
            interrupted: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Evidence {
    VerifiedProgress,
    VerifiedNoProgress,
    Unknown,
    Interrupted,
    Refused,
}

struct Verification {
    pre: Observation,
    selected: Operation,
    closed: bool,
}
impl Verification {
    fn freeze(pre: Observation, selected: Operation) -> Self {
        Self {
            pre,
            selected,
            closed: false,
        }
    }
    fn preflight(&self, current: &Observation) -> bool {
        !self.closed && current.seq > self.pre.seq && current.bytes == self.pre.bytes
    }
    fn settle(&mut self, dispatch: Ack, readback: io::Result<Observation>) -> Evidence {
        if self.closed || dispatch.op != self.selected {
            return Evidence::Refused;
        }
        // A refusal is terminal for this test-owned attempt. No retries or labels.
        self.closed = true;
        if dispatch.interrupted {
            return Evidence::Interrupted;
        }
        // Controlled fixture assumes owner-settled flag is a trusted internal
        // observation. A bare claim is unknown even if final bytes are unchanged.
        if !dispatch.owner_settled {
            return Evidence::Unknown;
        }
        let Ok(post) = readback else {
            return Evidence::Unknown;
        };
        if post.seq <= self.pre.seq {
            return Evidence::Refused;
        }
        // Successful IPC/OS write and reported byte count never decide a label.
        let _diagnostics_only = (dispatch.write_reported, dispatch.byte_count);
        if post.bytes == self.pre.bytes {
            return Evidence::VerifiedNoProgress;
        }
        let dest = self.selected.destination();
        // Full selected effect plus conservation of all other owned file bytes.
        let mut expected = self.pre.bytes.clone();
        expected[dest] = self.pre.bytes[0].clone();
        if post.bytes == expected {
            return Evidence::VerifiedProgress;
        }
        // Unexpected changes might be wrong selection, corrupted/unverified state,
        // or outside interference. Do not assign causal metrics to the candidate.
        Evidence::Unknown
    }
}
fn overwrite_preserving_mtime(path: &Path, replacement: &[u8]) -> io::Result<()> {
    let before = fs::metadata(path)?;
    assert_eq!(before.len(), replacement.len() as u64);
    let modified = before.modified()?;
    fs::write(path, replacement)?;
    File::open(path)?.set_times(FileTimes::new().set_modified(modified))?;
    let after = fs::metadata(path)?;
    assert_eq!(before.len(), after.len());
    assert_eq!(modified, after.modified()?);
    Ok(())
}

#[test]
fn positive_actual_selected_write_and_other_output_unchanged() {
    for op in [Operation::CopyA, Operation::CopyB] {
        let f = Fixture::new().unwrap();
        let mut gate = Verification::freeze(f.read().unwrap(), op);
        assert!(gate.preflight(&f.read().unwrap()));
        let ack = f.execute(op).unwrap();
        assert_eq!(ack.byte_count, SOURCE.len());
        assert_eq!(gate.settle(ack, f.read()), Evidence::VerifiedProgress);
    }
}
#[test]
fn write_success_and_expected_byte_count_alone_are_not_progress() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let claim = Ack::claimed(Operation::CopyA); // no write happened
    assert!(claim.write_reported);
    assert_eq!(claim.byte_count, SOURCE.len());
    assert_eq!(gate.settle(claim, f.read()), Evidence::Unknown);
}
#[test]
fn checksum_and_content_mismatch_with_same_metadata() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let ack = f.execute(Operation::CopyA).unwrap();
    // Real OS copy success, then same-size replacement, mtime restored.
    overwrite_preserving_mtime(&f.path(1), b"badbytes").unwrap();
    assert_eq!(
        ack.byte_count,
        fs::metadata(f.path(1)).unwrap().len() as usize
    );
    assert_eq!(gate.settle(ack, f.read()), Evidence::Unknown);
}
#[test]
fn same_length_and_mtime_changed_source_fails_preflight() {
    let f = Fixture::new().unwrap();
    let gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    overwrite_preserving_mtime(&f.path(0), b"badbytes").unwrap();
    assert!(!gate.preflight(&f.read().unwrap()));
}
#[test]
fn wrong_claimed_selected_operation_refused() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let ack = f.execute(Operation::CopyB).unwrap();
    assert_eq!(gate.settle(ack, f.read()), Evidence::Refused);
}
#[test]
fn wrong_write_despite_correct_selection_ack_is_unknown() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let mut ack = f.execute(Operation::CopyB).unwrap();
    ack.op = Operation::CopyA; // fault injection: false selected claim on a genuine write
    assert_eq!(gate.settle(ack, f.read()), Evidence::Unknown);
}
#[test]
fn correct_selected_output_plus_unchosen_change_is_unknown() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let ack = f.execute(Operation::CopyA).unwrap();
    overwrite_preserving_mtime(&f.path(2), b"badbytes").unwrap();
    assert_eq!(gate.settle(ack, f.read()), Evidence::Unknown);
}
#[test]
fn source_change_after_correct_write_is_unknown() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let ack = f.execute(Operation::CopyA).unwrap();
    overwrite_preserving_mtime(&f.path(0), b"badbytes").unwrap();
    assert_eq!(gate.settle(ack, f.read()), Evidence::Unknown);
}
#[test]
fn stale_and_equal_post_sequences_cannot_be_substituted() {
    for delta in [0, 1] {
        let f = Fixture::new().unwrap();
        let pre = f.read().unwrap();
        let mut gate = Verification::freeze(pre.clone(), Operation::CopyA);
        let ack = f.execute(Operation::CopyA).unwrap();
        let mut post = f.read().unwrap();
        post.seq = pre.seq - delta;
        assert_eq!(gate.settle(ack, Ok(post)), Evidence::Refused);
    }
}
#[test]
fn same_fresh_observation_or_correct_ack_cannot_reopen_decision() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let ack = f.execute(Operation::CopyA).unwrap();
    let post = f.read().unwrap();
    assert_eq!(
        gate.settle(ack, Ok(post.clone())),
        Evidence::VerifiedProgress
    );
    assert_eq!(gate.settle(ack, Ok(post)), Evidence::Refused);
    assert_eq!(gate.settle(ack, f.read()), Evidence::Refused);
}
#[test]
fn read_failure_is_unknown_not_confirmed_zero_progress() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let ack = f.execute(Operation::CopyA).unwrap();
    fs::remove_file(f.path(2)).unwrap();
    assert_eq!(gate.settle(ack, f.read()), Evidence::Unknown);
}
#[test]
fn interruption_is_not_a_label_even_if_bytes_match_goal() {
    let f = Fixture::new().unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let mut ack = f.execute(Operation::CopyA).unwrap();
    ack.interrupted = true;
    assert_eq!(gate.settle(ack, f.read()), Evidence::Interrupted);
}
#[test]
fn already_satisfied_goal_cannot_be_counted_as_new_progress() {
    let f = Fixture::new().unwrap();
    f.execute(Operation::CopyA).unwrap();
    let mut gate = Verification::freeze(f.read().unwrap(), Operation::CopyA);
    let ack = f.execute(Operation::CopyA).unwrap();
    assert_eq!(gate.settle(ack, f.read()), Evidence::VerifiedNoProgress);
}
