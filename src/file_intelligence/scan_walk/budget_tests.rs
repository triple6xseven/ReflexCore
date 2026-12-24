use super::*;
use std::fs;
use std::sync::atomic::AtomicU64;
use std::time::{SystemTime, UNIX_EPOCH};

struct Fixture(PathBuf);

impl Fixture {
    fn create() -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = std::env::temp_dir().join(format!(
            "reflex-scan-budget-{}-{nonce}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }

    fn observe(&self, limit: usize) -> Result<(ScanSummary, RecordingSink)> {
        let mut path = self.0.clone();
        let root = windows::open_directory(&path)?;
        let mut sink = RecordingSink::default();
        let summary = run_with_budget(
            &mut path,
            root,
            Path::new("unused-excluded-store"),
            &AtomicBool::new(false),
            &mut sink,
            limit,
        )?;
        Ok((summary, sink))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct RecordingSink {
    directories: Vec<String>,
    names: Vec<String>,
    totals: Vec<(usize, i64, i64)>,
}

impl Sink for RecordingSink {
    type DirectoryId = usize;

    fn directory(&mut self, relative: &str, _: String) -> Result<usize> {
        self.directories.push(relative.to_owned());
        Ok(self.directories.len())
    }

    fn entry(&mut self, _: usize, entry: windows::Observation, _: Option<&File>) -> Result<()> {
        self.names.push(entry.name);
        Ok(())
    }

    fn totals(&mut self, id: usize, totals: &Totals) -> Result<()> {
        self.totals.push((id, totals.files, totals.logical));
        Ok(())
    }
}

fn excluded_fixture_files(path: &Path) -> Result<()> {
    // All four are test-owned dummy entries; no user credentials or contents.
    for name in ["vault", "protect", "credentials", ".git-credentials"] {
        fs::write(path.join(name), b"fixture")?;
    }
    Ok(())
}

#[test]
fn excluded_entries_spend_the_full_scan_budget() -> Result<()> {
    let fixture = Fixture::create()?;
    excluded_fixture_files(&fixture.0)?;
    let (summary, sink) = fixture.observe(2)?;
    assert_eq!(
        (summary.dirs, summary.totals.files, summary.skipped),
        (1, 0, 3)
    );
    assert!(sink.names.is_empty());
    assert_eq!(sink.totals, [(1, 0, 0)]);
    Ok(())
}

#[test]
fn exact_eof_is_complete_but_actual_extra_is_partial() -> Result<()> {
    let fixture = Fixture::create()?;
    fs::write(fixture.0.join("one.txt"), b"x")?;
    fs::write(fixture.0.join("two.txt"), b"x")?;
    let (summary, sink) = fixture.observe(2)?;
    assert_eq!(
        (summary.dirs, summary.totals.files, summary.skipped),
        (1, 2, 0)
    );
    assert_eq!(sink.totals, [(1, 2, 2)]);
    fs::write(fixture.0.join("three.txt"), b"x")?;
    let (summary, sink) = fixture.observe(2)?;
    assert_eq!(
        (summary.dirs, summary.totals.files, summary.skipped),
        (1, 2, 1)
    );
    assert_eq!(sink.totals, [(1, 2, 2)]);
    Ok(())
}

#[test]
fn recursive_scan_shares_one_budget_and_finalizes_totals() -> Result<()> {
    let fixture = Fixture::create()?;
    let child = fixture.0.join("child");
    fs::create_dir(&child)?;
    excluded_fixture_files(&child)?;
    let (summary, sink) = fixture.observe(3)?;
    assert_eq!(
        (summary.dirs, summary.totals.files, summary.skipped),
        (2, 0, 3)
    );
    assert_eq!(sink.directories, ["", "child"]);
    assert_eq!(sink.names, ["child"]);
    assert_eq!(sink.totals, [(2, 0, 0), (1, 0, 0)]);
    Ok(())
}
