use super::{fresh_token, ScanRows};
use crate::{
    changes, local_files,
    scan_walk::Sink,
    source,
    store::{self, Coverage, InputHeader, InputRootBinding, Snapshot},
    windows_scan as windows,
};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

struct Fixture {
    root: local_files::Directory,
    source_id: Option<local_files::FileIdentity>,
}

impl Fixture {
    fn create() -> Self {
        let temp = local_files::Directory::owned_parent(&std::env::temp_dir()).unwrap();
        temp.require_ntfs().unwrap();
        let token = u128::from_le_bytes(fresh_token().unwrap());
        let mut fixture = Self {
            root: temp
                .create_child(&format!("reflex-fidx-reuse-test-{token:032x}"))
                .unwrap(),
            source_id: None,
        };
        fixture.root.finish_child_setup().unwrap();
        let source = local_files::Directory::owned_parent(&fixture.root.path)
            .unwrap()
            .create_child("source")
            .unwrap();
        fixture.source_id =
            Some(local_files::object_identity(source.index_handle().unwrap()).unwrap());
        fixture
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path.join(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let mut cleanup = || -> io::Result<()> {
            let ignore_missing = |result: io::Result<()>| match result {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
            for folder in ["source", "relocated"] {
                let folder = self.path(folder);
                let pin = match windows::open_directory(&folder) {
                    Ok(pin) => pin,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                };
                if Some(local_files::object_identity(&pin)?) != self.source_id {
                    return Err(io::Error::other("Test source directory changed"));
                }
                for name in ["old.txt", "next.txt", "alias.txt"] {
                    ignore_missing(fs::remove_file(folder.join(name)))?;
                }
                drop(pin);
                fs::remove_dir(folder)?;
            }
            for name in ["incoming.txt", "retained.txt", "one.fidx", "two.fidx"] {
                ignore_missing(fs::remove_file(self.path(name)))?;
            }
            self.root.remove_created_child()
        };
        if let Err(error) = cleanup() {
            if std::thread::panicking() {
                eprintln!(
                    "Owned FIDX test fixture retained at {:?}: {error}",
                    self.root.path
                );
            } else {
                panic!(
                    "Owned FIDX test fixture retained at {:?}: {error}",
                    self.root.path
                );
            }
        }
    }
}

fn file_id(path: &Path) -> (u64, [u8; 16]) {
    source::identity(&File::open(path).unwrap()).unwrap()
}

fn observe(directory: &Path, name: &str) -> (windows::Entries, windows::Observation) {
    let mut reader = windows::Entries::new(windows::open_directory(directory).unwrap());
    while let Some(child) = reader.next(directory).unwrap() {
        if let windows::Child::Entry(entry) = child {
            if entry.name == name {
                assert!(
                    entry.identity.is_some(),
                    "Expected an NTFS enumeration identity"
                );
                return (reader, entry);
            }
        }
    }
    panic!("Expected an owned fixture entry named {name}");
}

fn collect_row(
    directory: &Path,
    parent: &File,
    entry: windows::Observation,
    volume: u64,
) -> ScanRows {
    let mut rows = ScanRows {
        link_volume: Some(volume),
        ..Default::default()
    };
    let id = rows
        .directory("", windows::fold(directory.to_str().unwrap()))
        .unwrap();
    rows.entry(id, entry, Some(parent)).unwrap();
    rows
}

fn seal(
    path: &Path,
    directory: &Path,
    parent: &File,
    generation: i64,
    observed: ScanRows,
    previous: Option<&Snapshot>,
) -> Snapshot {
    let (volume, file_id) =
        windows::physical_file_id(local_files::object_identity(parent).unwrap());
    let manifest = InputHeader {
        scope: 1,
        generation,
        root: directory.to_str().unwrap().to_owned(),
        volume: Some(volume),
        root_binding: Some(InputRootBinding {
            file_id,
            coverage: Coverage::Complete,
        }),
        observed_utc_ms: Some(generation),
        managed_token: Some([1; 16]),
        link_witnesses: true,
        directories: observed.directories,
        rows: observed.rows.len(),
    };
    store::write_snapshot(
        path,
        manifest,
        observed.rows.into_iter().map(Ok),
        None,
        previous,
        |_| Ok(()),
    )
    .unwrap();
    Snapshot::open(path, true).unwrap()
}

#[test]
fn borrowed_directory_does_not_attest_a_replaced_file() {
    let fixture = Fixture::create();
    let source = fixture.path("source");
    let old = source.join("old.txt");
    let next = source.join("next.txt");
    let incoming = fixture.path("incoming.txt");
    let retained = fixture.path("retained.txt");
    for path in [&old, &incoming] {
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap()
            .write_all(b"identical fixture contents")
            .unwrap();
    }
    let original = file_id(&old);
    let replacement = file_id(&incoming);
    assert_ne!(original, replacement);

    let (reader, entry) = observe(&source, "old.txt");
    let before = collect_row(&source, reader.handle(), entry, original.0);
    assert!(before.rows[0].11);
    let before = seal(
        &fixture.path("one.fidx"),
        &source,
        reader.handle(),
        1,
        before,
        None,
    );
    drop(reader);

    fs::rename(&old, &next).unwrap();
    let (reader, enumerated) = observe(&source, "next.txt");
    let relocated = fixture.path("relocated");
    assert!(fs::rename(&source, &relocated).is_err());
    assert!(!relocated.exists());

    // Deliberate interposition after reading NTFS's identity and before opening the leaf.
    fs::rename(&next, &retained).unwrap();
    fs::rename(&incoming, &next).unwrap();
    assert_eq!(file_id(&retained), original);
    assert_eq!(file_id(&next), replacement);
    let raced = collect_row(&source, reader.handle(), enumerated, original.0);
    assert_eq!(
        store::parse_file_id(raced.rows[0].10.as_deref().unwrap()).unwrap(),
        original.1
    );
    assert!(
        !raced.rows[0].11,
        "Replacement must not attest the enumerated identity"
    );

    let after = seal(
        &fixture.path("two.fidx"),
        &source,
        reader.handle(),
        2,
        raced,
        Some(&before),
    );
    let page = changes::compare(&after, Some(&before), 0, 8, &AtomicBool::new(false)).unwrap();
    let page = serde_json::to_value(page).unwrap();
    assert_eq!(page["comparison"], "complete");
    assert_eq!(page["summary"]["moved_or_renamed"], 0);
    assert!(page["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| { row["kind"] == "uncertain" && row["reason"] == "single_link_unproved" }));
    drop(reader);

    let (reader, entry) = observe(&source, "next.txt");
    assert!(collect_row(&source, reader.handle(), entry, replacement.0).rows[0].11);
    let alias = source.join("alias.txt");
    fs::hard_link(&next, &alias).unwrap();
    assert_eq!(file_id(&alias), replacement);
    let (alias_reader, entry) = observe(&source, "next.txt");
    assert!(!collect_row(&source, alias_reader.handle(), entry, replacement.0).rows[0].11);
    drop(alias_reader);
    drop(reader);

    fs::rename(&source, &relocated).unwrap();
    fs::rename(&relocated, &source).unwrap();
}
