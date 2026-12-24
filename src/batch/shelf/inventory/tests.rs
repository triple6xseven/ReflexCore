use super::*;
use serde_json::Value;

#[test]
fn commands_do_not_accept_implicit_permissions() {
    let owner = "ba".repeat(32);
    let list = json!({"action":"list","owner":owner});
    for request in [
        json!({"action":"list","owner":owner,"revision":0}),
        json!({"action":"check","owner":owner,"id":"","item":""}),
        json!({"action":"share","owner":owner,"target":owner,"id":"","item":"","name":"x","revision":0}),
        json!({"action":"import","owner":owner,"run":owner,"revision":0,"id":"","references":["token"]}),
        json!({"action":"add","owner":owner,"revision":0,"id":"","paths":[]}),
        json!({"action":"create","owner":owner,"revision":-1,"name":"x"}),
        json!({"action":"list","owner":"0".repeat(64)}),
    ] {
        if let Ok(cmd) = serde_json::from_slice::<Command>(&serde_json::to_vec(&request).unwrap()) {
            assert!(cmd.scope().is_err());
        }
    }
    let valid: Command = serde_json::from_value(list).unwrap();
    assert_eq!(valid.scope(), Ok((owner.as_str(), None)));
    assert!(
        serde_json::from_str::<Command>(r#"{"action":"list","owner":"x","owner":"y"}"#).is_err()
    );
}

#[test]
fn sharing_can_only_shorten_a_lease() {
    let mut origin = View {
        revision: 3,
        ..Default::default()
    };
    let source = origin.create("Résumé", 100).unwrap();
    source
        .insert(Receipt {
            schema: FILE_SCHEMA.into(),
            directory: (1, [1; 16]),
            output: PathBuf::from(r"C:\Owned\file.webp"),
            stamp: Stamp {
                file: (1, [2; 16]),
                physical: [3; 32],
                created: 10,
                modified: 20,
                bytes: 42,
            },
            sha256: "ad".repeat(32),
            observed: 101,
            expires: 101 + LIFETIME_MS,
        })
        .unwrap();
    let original = &source.items[0].receipt;
    let mut target = View::default();
    target
        .create("Shared", 200)
        .unwrap()
        .insert(original.clone())
        .unwrap();
    assert_eq!(
        target.collections[0].items[0].receipt.expires,
        100 + LIFETIME_MS
    );
    assert!(!target.prune(99 + LIFETIME_MS));
    assert!(target.prune(100 + LIFETIME_MS));
    assert!(target.collections[0].items.is_empty());
    let mut selection = Selection {
        owner: "ca".repeat(32),
        revision: 2,
        id: source.id.clone(),
        item: source.items[0].id.clone(),
    };
    assert!(selection.admit(&mut origin, 101).is_err());
    selection.revision = 3;
    assert!(selection.admit(&mut origin, 100).is_err());
    assert!(selection.admit(&mut origin, 101).is_ok());
    assert!(selection.admit(&mut origin, 99 + LIFETIME_MS).is_ok());
    assert!(selection.admit(&mut origin, 100 + LIFETIME_MS).is_err());
    assert!(origin.collections.is_empty());
}

#[test]
fn outer_envelope_hides_names_and_expires_revision_tombstones() {
    let secret = "ab".repeat(32);
    let mut data = store::Inventory::default();
    let mut view = View::default();
    view.create("Private notes", 10).unwrap();
    data.write(&secret, &mut view, 10, true).unwrap();
    let json = serde_json::to_string(&data).unwrap();
    assert!(!json.contains("Private notes") && !json.contains(&secret));
    assert_eq!(data.read(&secret).unwrap().revision, 1);
    assert!(data.read(&"cd".repeat(32)).unwrap().collections.is_empty());
    view.collections.clear();
    data.write(&secret, &mut view, 12, true).unwrap();
    assert!(!data.prune(11 + LIFETIME_MS));
    assert_eq!(data.read(&secret).unwrap().revision, 2);
    assert!(data.prune(12 + LIFETIME_MS));
    assert_eq!(data.read(&secret).unwrap().revision, 0);
}

// Real NTFS/DPAPI fixture. The nested call is in the same process, but opens
// an independent Windows handle. It can only complete if the global lease
// was relinquished during observation. No production flag or timed race.
#[test]
fn observed_bytes_do_not_hold_the_inventory_lease_and_commits_are_revalidated(
) -> Result<(), Box<dyn std::error::Error>> {
    use std::{fs, path::PathBuf};
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    let root = std::env::temp_dir().join(format!("rc-shelf-observe-{}", task_integrity::run_id()));
    fs::create_dir(&root)?;
    let _owned = Scratch(root.clone());
    let home = root.join("profile");
    let files = root.join("inputs");
    fs::create_dir(&home)?;
    fs::create_dir(&files)?;
    let owner = "32".repeat(32);
    let other = "45".repeat(32);
    let source = files.join("sample.bin");
    fs::write(&source, b"fixture owned input")?;

    let call = |request: Value| -> Checked<Value> {
        let c = serde_json::from_value(request).unwrap();
        let reply = process(c, &home)?;
        Ok(serde_json::from_slice(&reply).unwrap())
    };
    let create = |who: &str, revision, name: &str| {
        call(json!({"action":"create","owner":who,"revision":revision,"name":name}))
    };
    let list = |who: &str| call(json!({"action":"list","owner":who}));
    let created = create(&owner, 0, "Original")?;
    let cid = created["collections"][0]["id"].as_str().unwrap();
    let add = || {
        serde_json::from_value::<Command>(json!({"action":"add","owner":owner,
        "revision":1,"id":cid,"paths":[source]}))
        .unwrap()
    };

    // Reproduce the former observation's held global lease on exactly the
    // same fixture. An independent list cannot complete under this lease.
    let (old_guard, old_data) = store::Journal::open(&home)?;
    assert_eq!(list(&owner), Err("busy"));
    drop(old_data);
    drop(old_guard);
    assert_eq!(list(&owner)?, created);

    // Independent edits made while this owner hashes a file must persist.
    let saved = process_with_checkpoint(add(), &home, || {
        assert!(fs::write(&source, b"cannot overwrite pinned input").is_err());
        assert_eq!(list(&owner).unwrap(), created);
        // More byte-heavy work cannot build an unbounded queue of pinned
        // files, but simple inventory edits continue below.
        assert_eq!(process(add(), &home), Err("busy"));
        assert_eq!(create(&other, 0, "Parallel").unwrap()["revision"], 1);
    })?;
    let saved: Value = serde_json::from_slice(&saved)?;
    assert_eq!(saved["revision"], 2);
    assert_eq!(list(&other)?["collections"][0]["name"], "Parallel");
    assert_eq!(fs::read(&source)?, b"fixture owned input");
    let item = saved["collections"][0]["items"][0]["id"].as_str().unwrap();
    let verify = |action: &str, revision| {
        let mut req =
            json!({"action":action,"owner":owner,"revision":revision,"id":cid,"item":item});
        if action == "share" {
            req["target"] = json!(other);
            req["name"] = json!("Shared");
        }
        serde_json::from_value::<Command>(req).unwrap()
    };

    // Check cannot return its outdated snapshot if this owner's view was
    // edited after content readback. The other owner's list did not contend.
    let check = process_with_checkpoint(verify("check", 2), &home, || {
        assert_eq!(create(&owner, 2, "More").unwrap()["revision"], 3);
    });
    assert_eq!(check, Err("conflict"));
    assert_eq!(list(&owner)?["revision"], 3);

    // Revoke the very item after readback but before committing a share.
    // The pinned file is still present; it must not grant transfer authority.
    let recipient = list(&other)?;
    let share = process_with_checkpoint(verify("share", 3), &home, || {
        let removed =
            call(json!({"action":"remove","owner":owner,"revision":3,"id":cid,"item":item}))
                .unwrap();
        assert_eq!(removed["revision"], 4);
        assert!(removed["collections"][0]["items"]
            .as_array()
            .unwrap()
            .is_empty());
    });
    assert_eq!(share, Err("conflict"));
    assert_eq!(list(&other)?, recipient);
    assert_eq!(fs::read(&source)?, b"fixture owned input");
    Ok(())
}
