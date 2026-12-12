use super::*;
use std::fs;

fn sample() -> Vec<u8> {
    let mut bytes = vec![];
    {
        let mut writer = png::Encoder::new(&mut bytes, 1, 1).write_header().unwrap();
        writer.write_image_data(&[127]).unwrap();
    }
    bytes
}

// The test executable exits with its publication lease still held. There is
// no production environment switch to interrupt or forge a download.
#[test]
fn crash_child() {
    let Some(root) = std::env::var_os("REFLEXCORE_PNG_CHILD_FIXTURE") else {
        return;
    };
    let root = PathBuf::from(root);
    let journal = Journal::at(&root).unwrap();
    let output = root.join("destination").join("approved.png");
    let (_lease, job) = manual(
        &journal,
        Request {
            url: "http://127.0.0.1:8081/approved.png".into(),
            output: output.clone(),
            width: 1,
            height: 1,
        },
    )
    .unwrap();
    let mut stage = scope::StagedFile::create(root.join("owned.partial")).unwrap();
    let bytes = sample();
    stage.file.write_all(&bytes).unwrap();
    stage.file.sync_all().unwrap();
    let witness = Witness {
        bytes: bytes.len() as u64,
        sha256: format!("{:x}", Sha256::digest(&bytes)),
    };
    let identity = scope::file_identity(&stage.file).unwrap();
    let (_tx, stop) = watch::channel(());
    let file = witness.verify(&stage.path, identity).unwrap();
    check_png(BufReader::new(file), 1, 1, &stop).unwrap();
    seal(&journal, &job.id, identity, &witness).unwrap();
    if std::env::var_os("REFLEXCORE_PNG_BEFORE").is_none() {
        publish(&journal, &job.id, &mut stage, &output, &stop).unwrap();
    }
    std::process::exit(42);
}

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn verify_exact_publication_only_after_owner_loss() {
    for case in [
        "sealed",
        "published",
        "replacement",
        "changed",
        "different-parent",
    ] {
        let root = std::env::temp_dir().join(format!("rc-png-{}", task_integrity::run_id()));
        fs::create_dir(&root).unwrap();
        let _owned = Fixture(root.clone());
        let folder = root.join("destination");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("approved.png");
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "browser_media::queue::tests::crash_child"])
            .env("REFLEXCORE_PNG_CHILD_FIXTURE", &root)
            .env_remove("REFLEXCORE_PNG_BEFORE");
        if case == "sealed" {
            child.env("REFLEXCORE_PNG_BEFORE", "1");
        }
        assert_eq!(child.status().unwrap().code(), Some(42));
        let original = sample();
        match case {
            "replacement" => {
                fs::rename(&path, root.join("original.png")).unwrap();
                fs::write(&path, &original).unwrap();
            }
            "changed" => fs::write(&path, vec![0; original.len()]).unwrap(),
            "different-parent" => {
                fs::rename(&folder, root.join("old")).unwrap();
                fs::create_dir(&folder).unwrap();
                fs::rename(root.join("old/approved.png"), &path).unwrap();
            }
            "sealed" => assert_eq!(fs::read(root.join("owned.partial")).unwrap(), original),
            _ => {}
        }
        let before = fs::read(&path).ok();
        for _ in 0..2 {
            let journal = Journal::at(&root).unwrap();
            journal
                .with(true, |q| {
                    assert_eq!(q.jobs.len(), 1);
                    q.recover();
                    assert_eq!(
                        q.jobs[0].status,
                        if case == "published" {
                            "verified"
                        } else {
                            "unconfirmed"
                        },
                        "{case}"
                    );
                    Ok(())
                })
                .unwrap();
            assert_eq!(fs::read(&path).ok(), before);
        }
        let state = root.join("ReflexCore/MediaHunter/queue.bin");
        let mut blob = fs::read(&state).unwrap();
        blob[0] ^= 0x80;
        fs::write(&state, &blob).unwrap();
        assert!(Journal::at(&root).unwrap().with(true, |_| Ok(())).is_err());
        assert_eq!(fs::read(&state).unwrap(), blob);
    }
}
