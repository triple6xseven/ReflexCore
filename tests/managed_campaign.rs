#![cfg(windows)]
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Barrier;
use std::time::{SystemTime, UNIX_EPOCH};

fn command(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_reflexcore"));
    cmd.arg("neural-campaign").env("LOCALAPPDATA", root);
    cmd
}

fn start(root: &Path, cwd: &Path, client: &str) -> (Child, String) {
    let mut child = command(root)
        .args(["shared-pipe", client, "test:local"])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    (child, line.trim().into())
}

#[test]
fn separate_processes_share_admission_and_preserve_uncertainty() {
    let root = std::env::temp_dir().join(format!(
        "reflex-managed-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let left = root.join("tree-a");
    let right = root.join("tree-b");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::create_dir_all(&right).unwrap();
    let gate = Barrier::new(2);
    let (a, b) = std::thread::scope(|s| {
        let first = s.spawn(|| {
            gate.wait();
            start(&root, &left, "vision")
        });
        gate.wait();
        let other = start(&root, &right, "console");
        (first.join().unwrap(), other)
    });
    let ((mut winner, ready), (mut loser, denied)) =
        if a.1 == "reserved" { (a, b) } else { (b, a) };
    assert_eq!(ready, "reserved");
    assert_eq!(denied, "");
    assert!(!loser.wait().unwrap().success());
    let current = || -> serde_json::Value {
        let out = command(&root).arg("status").output().unwrap();
        assert!(out.status.success());
        serde_json::from_slice(&out.stdout).unwrap()
    };
    assert_eq!(current()["active"][1], "reserved");
    winner.stdin.take().unwrap().write_all(b"1").unwrap();
    assert!(winner.wait().unwrap().success());
    assert!(current()["active"].is_null());
    let (mut redirected, ready) = start(&root, &left, "console");
    assert_eq!(ready, "reserved");
    redirected.stdin.take().unwrap().write_all(b"\xef\xbb\xbf1").unwrap();
    assert!(redirected.wait().unwrap().success());
    assert!(current()["active"].is_null());
    let (mut abandoned, ready) = start(&root, &left, "vision");
    assert_eq!(ready, "reserved");
    drop(abandoned.stdin.take());
    assert!(abandoned.wait().unwrap().success());
    assert_eq!(current()["active"][1], "unknown");
    let (mut retry, line) = start(&root, &right, "console");
    assert!(line.is_empty());
    assert!(!retry.wait().unwrap().success());
    std::fs::remove_dir_all(&root).unwrap();
}
