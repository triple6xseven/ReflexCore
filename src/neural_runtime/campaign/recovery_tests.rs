use super::*;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::process::{Command, Stdio};
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

const TEST: &str = "neural_runtime::campaign::recovery_tests::kill_owner_after_reservation";

#[test]
fn kill_owner_after_reservation() {
    let exe = std::env::current_exe().unwrap();
    if let Some(root) = std::env::var_os("REFLEX_TEST_OWNED_CAMPAIGN") {
        if std::env::var_os("REFLEX_TEST_GRANDCHILD").is_some() {
            std::thread::sleep(Duration::from_secs(30));
            return;
        }
        let owner = crate::uia_actions::session::contain_model_supervisor().unwrap();
        let mut ledger = Ledger::open(Path::new(&root)).unwrap();
        ledger
            .reserve(
                Some(&owner),
                "lifecycle",
                &"a".repeat(64),
                &"b".repeat(64),
                Units {
                    seconds: 5,
                    generations: 1,
                    updates: 0,
                    microbatches: 0,
                },
                CEILING,
            )
            .unwrap();
        let mut child = Command::new(exe)
            .args(["--exact", TEST])
            .env("REFLEX_TEST_GRANDCHILD", "1")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        println!("owned-child={}", child.id());
        std::io::stdout().flush().unwrap();
        child.wait().unwrap();
        return;
    }
    let root = std::env::temp_dir().join(crate::task_integrity::run_id());
    let mut parent = Command::new(exe)
        .args(["--exact", TEST, "--nocapture"])
        .env("REFLEX_TEST_OWNED_CAMPAIGN", &root)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let output = BufReader::new(parent.stdout.take().unwrap());
    let pid: u32 = output
        .lines()
        .map_while(|r| r.ok())
        .find_map(|line| line.split("owned-child=").nth(1)?.parse().ok())
        .unwrap();
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.unwrap();
    let _owned = unsafe { OwnedHandle::from_raw_handle(handle.0) };
    let mut ledger = Ledger::open(&root).unwrap();
    assert!(!ledger.recover_owned().unwrap());
    parent.kill().unwrap();
    parent.wait().unwrap();
    assert_eq!(unsafe { WaitForSingleObject(handle, 5000) }, WAIT_OBJECT_0);
    // Closed process handles allow final kernel object reclamation.
    drop(_owned);
    let mut recovered = false;
    for _ in 0..50 {
        if ledger.recover_owned().unwrap() {
            recovered = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(recovered);
    assert!(!ledger.recover_owned().unwrap());
    assert!(ledger.active().unwrap().is_none());
    let charged: u32 = ledger
        .0
        .query_row("SELECT SUM(generations) FROM attempt", [], |r| r.get(0))
        .unwrap();
    assert_eq!(charged, 1);
    drop(ledger);
    std::fs::remove_dir_all(root).unwrap();
}
