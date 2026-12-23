use super::*;
use std::fs;

#[test]
fn priority_only_persists_for_pending_overrides() {
    let id = task_integrity::run_id();
    let folder: Identity = (1, [0; 16]);
    let legacy = json!({"version":1,"paused":true,"jobs":[{
        "id":id, "folder":folder, "background":true, "cancelled":false,
        "request":{"url":"http://127.0.0.1:8081/approved.png","output":"out.png","width":1,"height":1},
        "status":"queued", "reason":"", "stage":null, "bytes":0, "sha256":""
    }]});
    let mut queue: Queue = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(&queue).unwrap(), legacy);
    let change = |priority| PriorityChange {
        id: id.clone(),
        priority,
    };
    queue.reprioritize(change(Priority::High)).unwrap();
    let saved = serde_json::to_value(&queue).unwrap();
    assert_eq!(saved["jobs"][0]["priority"], "high");
    let mut reopened: Queue = serde_json::from_value(saved).unwrap();
    reopened.reprioritize(change(Priority::Normal)).unwrap();
    assert_eq!(serde_json::to_value(&reopened).unwrap(), legacy);
    for status in ["downloading", "cancelled"] {
        let mut job = queue.jobs[0].clone();
        let mut baseline = reopened.jobs[0].clone();
        job.update(status, "");
        baseline.update(status, "");
        let cleared = serde_json::to_value(job).unwrap();
        assert!(cleared.get("priority").is_none());
        assert_eq!(cleared, serde_json::to_value(baseline).unwrap());
    }
    queue.jobs[0].rule = Some(task_integrity::run_id());
    queue.disable_automatic();
    assert_eq!(queue.jobs[0].status, "cancelled");
    assert!(queue.jobs[0].priority.is_normal());
    assert!(queue.reprioritize(change(Priority::High)).is_err());
}

fn sample(name: &str) -> Vec<u8> {
    let mut bytes = vec![];
    if name.ends_with(".webp") {
        image_webp::WebPEncoder::new(&mut bytes)
            .encode(&[35, 40, 45], 1, 1, image_webp::ColorType::Rgb8)
            .unwrap();
    } else {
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
    let name = if std::env::var_os("REFLEXCORE_WEBP_CHILD").is_some() {
        "approved.webp"
    } else {
        "approved.png"
    };
    let output = root.join("destination").join(name);
    let (_lease, job) = manual(
        &journal,
        Request {
            url: format!("http://127.0.0.1:8081/{name}"),
            output: output.clone(),
            width: 1,
            height: 1,
        },
    )
    .unwrap();
    let mut stage = scope::StagedFile::create(root.join("owned.partial")).unwrap();
    let bytes = sample(name);
    stage.file.write_all(&bytes).unwrap();
    stage.file.sync_all().unwrap();
    let witness = Witness {
        bytes: bytes.len() as u64,
        sha256: format!("{:x}", Sha256::digest(&bytes)),
    };
    let identity = scope::file_identity(&stage.file).unwrap();
    let (_tx, stop) = watch::channel(());
    let file = witness.verify(&stage.path, identity).unwrap();
    job.request.check_image(file, &stop).unwrap();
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
fn cancelled_subject_cache_cannot_publish() {
    check_cancelled_cache(false);
}

#[test]
fn cancelled_subject_cache_cannot_replace() {
    check_cancelled_cache(true);
}

fn check_cancelled_cache(replacing: bool) {
    struct LoseOwner(watch::Sender<()>);
    impl serde::Serialize for LoseOwner {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            // Cancellation arrives after rank's last check, during serialization.
            self.0.send(()).unwrap();
            serializer.serialize_u32(43)
        }
    }

    let root = std::env::temp_dir().join(format!("rc-subjects-{}", task_integrity::run_id()));
    fs::create_dir(&root).unwrap();
    let _owned = Fixture(root.clone());
    let journal = Journal::at(&root).unwrap();
    let folder = root.join("ReflexCore").join("MediaHunter");
    let target = folder.join("subject-cache.bin");
    let (signal, stop) = watch::channel(());
    if replacing {
        journal
            .save_subject_cache(&42u32, false, Some(&stop))
            .unwrap();
    }
    let before = fs::read(&target).ok();
    active(&stop).unwrap();
    let request = LoseOwner(signal);
    let saved = journal.save_subject_cache(&request, replacing, Some(&stop));
    assert_eq!(active(&stop), Err(CANCEL));
    let unchanged = fs::read(&target).ok() == before;
    assert!(
        unchanged,
        "cancelled write was published, replacing={replacing}"
    );
    assert_eq!(saved, Err(CANCEL));
    assert_eq!(
        journal.subject_cache::<u32>().unwrap(),
        replacing.then_some(42)
    );
    assert_eq!(
        fs::read_dir(folder).unwrap().count(),
        usize::from(replacing)
    );
}

#[test]
fn verify_exact_publication_only_after_owner_loss() {
    for case in [
        "sealed",
        "published",
        "published-webp",
        "replacement",
        "changed",
        "different-parent",
    ] {
        let root = std::env::temp_dir().join(format!("rc-png-{}", task_integrity::run_id()));
        fs::create_dir(&root).unwrap();
        let _owned = Fixture(root.clone());
        let folder = root.join("destination");
        fs::create_dir(&folder).unwrap();
        let name = if case == "published-webp" {
            "approved.webp"
        } else {
            "approved.png"
        };
        let path = folder.join(name);
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "browser_media::queue::tests::crash_child"])
            .env("REFLEXCORE_PNG_CHILD_FIXTURE", &root)
            .env_remove("REFLEXCORE_WEBP_CHILD")
            .env_remove("REFLEXCORE_PNG_BEFORE");
        if case == "published-webp" {
            child.env("REFLEXCORE_WEBP_CHILD", "1");
        }
        if case == "sealed" {
            child.env("REFLEXCORE_PNG_BEFORE", "1");
        }
        assert_eq!(child.status().unwrap().code(), Some(42));
        let original = sample(name);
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
                .write(|q| {
                    assert_eq!(q.jobs.len(), 1);
                    q.recover();
                    assert_eq!(
                        q.jobs[0].status,
                        if matches!(case, "published" | "published-webp") {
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
        assert!(Journal::at(&root).unwrap().write(|_| Ok(())).is_err());
        assert_eq!(fs::read(&state).unwrap(), blob);
    }
}

#[test]
fn late_watch_stop_distinguishes_live_completion_from_recovery() {
    // No HTTP, real profile, or Shelf collection. Use the same automatic-stop,
    // seal, publication, readback and retained-selection paths as the worker.
    for (publish_first, restart) in [(true, false), (true, true), (false, true)] {
        let root = std::env::temp_dir().join(format!("rc-late-stop-{}", task_integrity::run_id()));
        fs::create_dir(&root).unwrap();
        let _owned = Fixture(root.clone());
        let target = root.join("destination");
        fs::create_dir(&target).unwrap();
        let name = "approved.png";
        let output = target.join(name);
        let journal = Journal::at(&root).unwrap();
        let mut job = Job::approve(
            Request {
                url: format!("http://127.0.0.1:8081/{name}"),
                output: output.clone(),
                width: 1,
                height: 1,
            },
            true,
        )
        .unwrap();
        job.rule = Some(task_integrity::run_id());
        journal
            .write(|q| {
                q.add(job.clone())?;
                q.job_mut(&job.id)?.update("downloading", "");
                Ok(())
            })
            .unwrap();
        let bytes = sample(name);
        let mut stage = scope::StagedFile::create(target.join("owned.partial")).unwrap();
        stage.file.write_all(&bytes).unwrap();
        stage.file.sync_all().unwrap();
        let identity = scope::file_identity(&stage.file).unwrap();
        let witness = Witness {
            bytes: bytes.len() as u64,
            sha256: format!("{:x}", Sha256::digest(&bytes)),
        };
        let (_tx, stop) = watch::channel(());
        job.request
            .check_image(witness.verify(&stage.path, identity).unwrap(), &stop)
            .unwrap();
        seal(&journal, &job.id, identity, &witness).unwrap();
        if publish_first {
            publish(&journal, &job.id, &mut stage, &output, &stop).unwrap();
        }
        journal
            .write(|q| {
                q.disable_automatic();
                assert!(q.job(&job.id)?.cancelled);
                Ok(())
            })
            .unwrap();
        if !publish_first {
            assert_eq!(
                publish(&journal, &job.id, &mut stage, &output, &stop),
                Err(CANCEL)
            );
        } else if !restart {
            witness.verify(&output, identity).unwrap();
            let mut receipt = witness.reply("verified", "");
            receipt.bytes += 1;
            assert!(finish(&journal, &job.id, Ok(receipt)).is_err());
            journal
                .read(|q| {
                    let stored = q.job(&job.id)?;
                    assert!(stored.cancelled && !stored.verified());
                    Ok(())
                })
                .unwrap();
            let verified = Witness {
                bytes: bytes.len() as u64,
                sha256: format!("{:x}", Sha256::digest(&bytes)),
            };
            finish(&journal, &job.id, Ok(verified.reply("verified", ""))).unwrap();
        }
        drop(stage);
        drop(journal);
        let opened = Journal::at(&root).unwrap();
        if restart {
            opened
                .write(|q| {
                    q.recover();
                    Ok(())
                })
                .unwrap();
        }
        let state = opened.read(|q| q.status(&opened, "")).unwrap();
        let selection = MediaSelection {
            id: job.id,
            name: name.into(),
            bytes: bytes.len() as u64,
            width: 1,
            height: 1,
        };
        if publish_first {
            assert_eq!(fs::read(&output).unwrap(), bytes);
        } else {
            assert!(!output.exists());
        }
        if publish_first && !restart {
            assert_eq!(state["jobs"][0]["status"], "verified");
            assert_eq!(selection.retained(&root).unwrap().file, identity.parts());
        } else {
            assert_eq!(state["jobs"][0]["status"], "unconfirmed");
            assert!(selection.retained(&root).is_err());
        }
    }
}

#[test]
fn full_history_retains_late_stop_evidence_and_refuses_if_every_row_needs_review() {
    // Legacy persisted v1 row: a late Stop after sealing. Use distinct ids
    // and no filesystem access; add() must not rotate it as a confirmed save.
    let folder: Identity = (1, [0; 16]);
    let template: Job = serde_json::from_value(json!({
        "id":task_integrity::run_id(), "folder":folder,"background":true,"cancelled":true,
        "request":{"url":"","output":"kept.png","width":1,"height":1},
        "status":"verified","reason":"","stage":folder,"bytes":42,"sha256":"a".repeat(64)
    }))
    .unwrap();
    let mut q = Queue::default();
    for _ in 0..MAX_JOBS {
        let mut j = template.clone();
        j.id = task_integrity::run_id();
        q.jobs.push(j);
    }
    let keep = q.jobs[0].id.clone();
    let prior = serde_json::to_value(&q).unwrap();
    let mut incoming = template.clone();
    incoming.id = task_integrity::run_id();
    incoming.request.output = "new.png".into();
    incoming.status = "queued".into();
    incoming.cancelled = false;
    assert!(q.add(incoming.clone()).is_err());
    assert_eq!(serde_json::to_value(&q).unwrap(), prior);
    q.jobs[1].cancelled = false;
    let expire = q.jobs[1].id.clone();
    q.add(incoming).unwrap();
    assert_eq!(q.jobs.len(), MAX_JOBS);
    assert_eq!(q.jobs[0].id, keep);
    assert_eq!(q.jobs[0].visible_status(false).0, "unconfirmed");
    assert!(!q.jobs[0].verified());
    assert!(q.job(&expire).is_err());
}
