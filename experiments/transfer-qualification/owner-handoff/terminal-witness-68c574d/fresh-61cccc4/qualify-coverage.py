"""Generate host Rust fixture from exact candidate source; no Windows/real profiles."""
import sys
from pathlib import Path
src=Path(sys.argv[1]).read_text()
tests=Path(sys.argv[2]).read_text()
admission=Path(sys.argv[3]).read_text()
def part(s,a,b): return s[s.index(a):s.index(b,s.index(a))]
def function(s,a,b): return part(s,a,b)
prefix='''use serde::{Deserialize,Serialize};
use rusqlite::{Connection,OptionalExtension,params};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
mod extracted {
use super::*;
'''
code=prefix+part(src,'const RETAIN:','impl Environment')+part(src,'#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]\n#[serde(deny_unknown_fields)]\npub(super) struct Identity','impl Identity')+part(src,'#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]','struct Provenance')
code+='struct Store;\nimpl Store {\n'+part(src,'    fn check_schema','    // The caller holds')+'}\n'
code+=part(src,'// Diagnostic only.','pub(super) fn inspect_with_terminal_coverage')
code+='''fn current() -> Identity {
    serde_json::from_value(serde_json::json!({
        "binding_id":"fixture","operation":"save","version":1,"implementation":"a",
        "adapter":"winforms","adapter_version":1,"capability_contract_version":1,
        "capabilities":[],"verifier":"readback","verifier_version":1,"contract_sha256":"b",
        "environment":{"profile":"owned_nonactivating_winforms_v1","windows":[10,0,22631],"architecture":"x86_64","storage":"system_volume_ntfs"}
    })).unwrap()
}
'''
code+=tests[tests.index('#[test]\nfn terminal_coverage_excludes_old_proposal'):]+r'''
#[test]
fn disk_legacy_and_typed_coverage_never_changes_bytes() {
    let dir = std::env::temp_dir().join(format!("coverage-read-{}",std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file=dir.join("owned.sqlite3");
    let db=Connection::open(&file).unwrap();
    db.execute_batch(DDL).unwrap();
    let identity=current();
    let valid="b".repeat(64);
    db.execute("INSERT INTO skill_experience_v1 VALUES (?1,?2,?3,?4,NULL,'failed','verified_mismatch',NULL)",
        params!["0".repeat(56),serde_json::to_string(&identity).unwrap(),valid,"a".repeat(64)]).unwrap();
    let before=std::fs::read(&file).unwrap();
    let reader=Connection::open_with_flags(&file,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(coverage_rows(&reader,&identity,Some(&valid)).unwrap().unwitnessed,1);
    assert_eq!(before,std::fs::read(&file).unwrap());
    drop(reader);
    db.execute_batch(TERMINAL_DDL).unwrap();
    db.execute_batch(TERMINAL_PRUNE).unwrap();
    db.execute("INSERT INTO skill_terminal_v1 VALUES (?1,'F')",["0".repeat(56)]).unwrap();
    let before=std::fs::read(&file).unwrap();
    let reader=Connection::open_with_flags(&file,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(coverage_rows(&reader,&identity,Some(&valid)).unwrap().confirmed_mismatch,1);
    assert_eq!(before,std::fs::read(&file).unwrap());
    drop(reader);
    db.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    let reader=Connection::open_with_flags(&file,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let snapshot=reader.unchecked_transaction().unwrap();
    assert_eq!(coverage_rows_snapshot(&snapshot,&identity,Some(&valid)).unwrap().confirmed_mismatch,1);
    db.execute("DELETE FROM skill_experience_v1",[]).unwrap();
    assert_eq!(coverage_rows_snapshot(&snapshot,&identity,Some(&valid)).unwrap().confirmed_mismatch,1);
    snapshot.commit().unwrap();
    assert_eq!(coverage_rows(&reader,&identity,Some(&valid)).unwrap().confirmed_mismatch,0);
    drop(reader);
    db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
    db.execute("INSERT INTO skill_terminal_v1 VALUES (?1,'T')",["1".repeat(56)]).unwrap();
    assert!(coverage_rows(&db,&identity,Some(&valid)).is_err());
    drop(db);
    std::fs::remove_file(file).unwrap(); std::fs::remove_dir(dir).unwrap();
}
}
'''
code+=part(admission,'fn hex(value:', 'fn current_binding')
Path(sys.argv[4]).write_text(code)
