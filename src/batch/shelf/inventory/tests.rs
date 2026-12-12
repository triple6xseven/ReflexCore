use super::*;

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
