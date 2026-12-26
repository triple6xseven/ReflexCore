//! An independently read, append-only transaction journal. Unlike the
//! original file exporter, the staged value exists before completion and
//! is not a result until a complete scope-bound commit record is found.
//! Only private, freshly owned disposable storage; no user path or data.
use super::*;

const MAGIC: &[u8; 4] = b"RFJ1";
const LEAF: &str = "effect.journal";
const EXPECTED: u8 = 0x31;
const NEGATIVE: u8 = 0x95;
const PREPARE_LEN: usize = 4 + 64 + 1;
const END_LEN: usize = 1 + 64;
const MAX_LEN: usize = PREPARE_LEN + END_LEN;

pub(super) struct JournalFixture {
    scenario: Scenario,
    root: PathBuf,
    owner: Option<File>,
    token: String,
    now: u32,
    audit_gate: u32,
    closed: bool,
}
impl JournalFixture {
    pub(super) fn new(scenario: Scenario, audit_gate: u32) -> TransferResult<Self> {
        let root = create_owned_root("reflex-transfer-journal")?;
        // Scope is a reset-local identity, not an authentication secret or
        // feature exposed to policy/model. It never enters portable digests.
        let token = sha256(root.to_string_lossy().as_bytes());
        let mut fixture = Self {
            scenario,
            root,
            owner: None,
            token,
            now: 0,
            audit_gate,
            closed: false,
        };
        let mut options = OpenOptions::new();
        options.create_new(true).write(true).append(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1);
        }
        let mut file = options
            .open(fixture.root.join(LEAF))
            .map_err(|_| "owned journal reservation refused".to_owned())?;
        let prepared = fixture.prepare_bytes();
        let write = file.write_all(&prepared).and_then(|_| file.sync_all());
        fixture.owner = Some(file);
        write.map_err(|_| "owned journal prepare incomplete".to_owned())?;
        Ok(fixture)
    }
    // Only the producer derives the staged marker from the scenario.
    fn prepare_bytes(&self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(self.token.as_bytes());
        bytes.push(if self.scenario.wrong {
            NEGATIVE
        } else {
            EXPECTED
        });
        bytes
    }
    fn close_once(&mut self, marker: u8) -> TransferResult<()> {
        if self.closed {
            return Err("journal already closed".into());
        }
        let digest = closure_digest(&self.prepare_bytes(), marker);
        let owner = self.owner.as_mut().ok_or("owned journal writer missing")?;
        owner
            .write_all(&[marker])
            .and_then(|_| owner.write_all(digest.as_bytes()))
            .and_then(|_| owner.sync_all())
            .map_err(|_| "owned journal closure incomplete".to_owned())?;
        self.closed = true;
        Ok(())
    }
    fn is_owned(&self, meta: &fs::Metadata) -> bool {
        if !meta.file_type().is_file() {
            return false;
        }
        let Some(owner) = self.owner.as_ref() else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            owner.metadata().is_ok_and(|original| {
                original.dev() == meta.dev() && original.ino() == meta.ino() && meta.nlink() == 1
            })
        }
        #[cfg(not(unix))]
        {
            owner
                .metadata()
                .is_ok_and(|original| original.is_file() && original.len() == meta.len())
        }
    }
    fn verify(&self) -> Reading {
        // Actual independent read handle; never inspect closed, due, wrong,
        // or the producer's return code to decide whether an effect exists.
        let path = self.root.join(LEAF);
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return Reading::Unavailable;
        };
        if !self.is_owned(&meta) || meta.len() > MAX_LEN as u64 {
            return Reading::Unknown;
        }
        let Ok(file) = File::open(path) else {
            return Reading::Unavailable;
        };
        if !file.metadata().is_ok_and(|m| self.is_owned(&m)) {
            return Reading::Unavailable;
        }
        let mut bytes = Vec::new();
        if file
            .take(MAX_LEN as u64 + 1)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return Reading::Unavailable;
        }
        parse_committed_record(&bytes, &self.token)
    }
}
fn closure_digest(prepare: &[u8], marker: u8) -> String {
    let mut bound = prepare.to_vec();
    bound.push(marker);
    sha256(&bound)
}
fn parse_committed_record(bytes: &[u8], token: &str) -> Reading {
    if bytes.len() < PREPARE_LEN
        || bytes.len() > MAX_LEN
        || &bytes[..4] != MAGIC
        || &bytes[4..68] != token.as_bytes()
    {
        return Reading::Unknown;
    }
    let payload = bytes[68];
    if !matches!(payload, EXPECTED | NEGATIVE) {
        return Reading::Unknown;
    }
    if bytes.len() == PREPARE_LEN {
        return Reading::Pending;
    }
    if bytes.len() != MAX_LEN
        || &bytes[PREPARE_LEN + 1..]
            != closure_digest(&bytes[..PREPARE_LEN], bytes[PREPARE_LEN]).as_bytes()
    {
        return Reading::Unknown;
    }
    match bytes[PREPARE_LEN] {
        b'R' => Reading::Pending,
        b'C' if payload == EXPECTED => Reading::Matched,
        b'C' if payload == NEGATIVE => Reading::Mismatched,
        _ => Reading::Unknown,
    }
}
impl Fixture for JournalFixture {
    fn advance(&mut self, to_ms: u32) -> TransferResult<bool> {
        self.now = to_ms;
        if !self.closed {
            match (self.scenario.due, self.scenario.cancel) {
                (Some(due), cancel) if due <= to_ms && cancel.is_none_or(|stop| due < stop) => {
                    self.close_once(b'C')?
                }
                (_, Some(stop)) if stop <= to_ms => self.close_once(b'R')?,
                _ => {}
            }
        }
        Ok(self.scenario.cancel.is_some_and(|stop| stop <= to_ms))
    }
    fn primary(&self, now: u32) -> Reading {
        self.scenario
            .primary
            .obstruction(now)
            .unwrap_or_else(|| self.verify())
    }
    fn alternate(&self) -> Reading {
        if self.now < self.audit_gate {
            Reading::Unavailable
        } else {
            self.verify()
        }
    }
}
impl Drop for JournalFixture {
    fn drop(&mut self) {
        let path = self.root.join(LEAF);
        // Preserve untrusted files/links and never recursively delete. A
        // private root and Windows deny-delete share mode are not a same-
        // user adversarial filesystem sandbox.
        let owned = fs::symlink_metadata(&path).is_ok_and(|meta| self.is_owned(&meta));
        self.owner.take();
        if owned {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plan(wrong: bool, cancel: Option<u32>) -> Scenario {
        Scenario {
            due: Some(100),
            wrong,
            primary: Primary::Healthy,
            alternate: true,
            cancel,
            reads: 4,
        }
    }
    #[test]
    fn staged_row_is_not_effect_and_commit_is_actual_independent_readback() {
        let mut f = JournalFixture::new(plan(false, None), 0).unwrap();
        assert_eq!(f.verify(), Reading::Pending);
        assert_eq!(
            fs::metadata(f.root.join(LEAF)).unwrap().len(),
            PREPARE_LEN as u64
        );
        f.advance(100).unwrap();
        assert_eq!(f.verify(), Reading::Matched);
        f.advance(200).unwrap();
        assert_eq!(
            fs::metadata(f.root.join(LEAF)).unwrap().len(),
            MAX_LEN as u64
        );
        // Actual committed record, not producer flag, determines result.
        f.owner.as_mut().unwrap().write_all(b"!").unwrap();
        assert_eq!(f.verify(), Reading::Unknown);
        let mut negative = JournalFixture::new(plan(true, None), 0).unwrap();
        negative.advance(100).unwrap();
        assert_eq!(negative.verify(), Reading::Mismatched);
    }
    #[test]
    fn rollback_and_cancel_tie_never_verify_a_staged_value() {
        for cancel in [90, 100] {
            let mut f = JournalFixture::new(plan(false, Some(cancel)), 0).unwrap();
            assert!(f.advance(100).unwrap());
            assert_eq!(f.verify(), Reading::Pending);
            assert_eq!(
                fs::metadata(f.root.join(LEAF)).unwrap().len(),
                MAX_LEN as u64
            );
        }
        let mut f = JournalFixture::new(plan(false, Some(110)), 0).unwrap();
        assert!(f.advance(110).unwrap());
        assert_eq!(
            f.verify(),
            Reading::Matched,
            "prior commit exists; cancelled episode does not read it"
        );
    }
    #[test]
    fn foreign_torn_and_temporarily_unavailable_reads_are_not_resolved() {
        let mut f = JournalFixture::new(plan(false, None), 200).unwrap();
        f.advance(100).unwrap();
        assert_eq!(f.alternate(), Reading::Unavailable);
        assert_eq!(f.primary(100), Reading::Matched);
        f.advance(200).unwrap();
        assert_eq!(f.alternate(), Reading::Matched);
        let mut g = JournalFixture::new(plan(false, None), 0).unwrap();
        g.token = f.token.clone();
        assert_eq!(g.verify(), Reading::Unknown, "foreign generation");
        let mut h = JournalFixture::new(plan(false, None), 0).unwrap();
        h.owner.as_mut().unwrap().write_all(b"C").unwrap();
        assert_eq!(h.verify(), Reading::Unknown);
    }
    #[test]
    fn flipping_rollback_marker_without_matching_digest_is_not_commit() {
        let mut f = JournalFixture::new(plan(false, Some(90)), 0).unwrap();
        assert!(f.advance(100).unwrap());
        let mut bytes = fs::read(f.root.join(LEAF)).unwrap();
        assert_eq!(parse_committed_record(&bytes, &f.token), Reading::Pending);
        bytes[PREPARE_LEN] = b'C';
        assert_eq!(parse_committed_record(&bytes, &f.token), Reading::Unknown);
        let root = f.root.clone();
        drop(f);
        assert!(!root.exists(), "owned root removed on ordinary rollback");
    }
}
