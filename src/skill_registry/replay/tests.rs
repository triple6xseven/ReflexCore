use super::{
    decision::*,
    ledger::{Ledger, Task},
};
use rusqlite::Connection;

fn exercise(learn: bool, admit: bool, goal: u8) -> Ledger {
    Ledger::new(
        Connection::open_in_memory().unwrap(),
        "owner".into(),
        "run".into(),
        "kit".into(),
        Task::Qualify {
            goal,
            learn,
            admit,
            controls: true,
        },
    )
    .unwrap()
}

fn initial() -> State {
    State {
        case_on: 0,
        words_on: 0,
        duplicate_on: 0,
        case_changes: 0,
        words_changes: 0,
        duplicate_changes: 0,
        has_duplicate: 0,
        first: 30,
        last: 42,
        count: 80,
        matches: 70,
        searches: None,
        deactivations: None,
    }
}

fn prepare(scope: Scope) -> (Scope, Offer, Read) {
    let (count, matches) = match scope.phase {
        Phase::Retain => (64, 48),
        Phase::Adapt => (88, 77),
        Phase::TargetCheck => (72, 45),
        Phase::ReopenTarget => (96, 72),
        Phase::NativeFind => (8, 7),
        Phase::ReopenSource => (56, 35),
        _ => (80, 70),
    };
    let offer = Offer {
        scope: scope.id().unwrap(),
        revision: scope.revision,
        selected: scope.goal,
        options: [1, 2],
    };
    let mut before = Read {
        scope: offer.scope.clone(),
        environment: "window".into(),
        tick: u64::from(scope.generation - 1) * 20_000 + 10,
        state: State {
            count,
            matches,
            ..initial()
        },
    };
    if scope.phase == Phase::NativeFind {
        before.state.first = -1;
        before.state.last = -1;
        before.state.searches = Some(1);
    }
    (scope, offer, before)
}

fn state_after(choice: &Choice) -> (Reply, Read) {
    let s = &choice.scope;
    let mut state = initial();
    let (count, exact, whole) = match s.phase {
        Phase::Retain => (64, 24, 32),
        Phase::Adapt => (88, 55, 33),
        Phase::TargetCheck => (72, 36, 18),
        Phase::ReopenTarget => (96, 24, 48),
        Phase::NativeFind => {
            state.searches = Some(2);
            state.first = -1;
            state.last = -1;
            (8, 3, 4)
        }
        Phase::ReopenSource => (56, 21, 14),
        _ => (80, 30, 40),
    };
    state.count = count;
    let (active, changes, matches) = if s.goal == 1 {
        (&mut state.case_on, &mut state.case_changes, exact)
    } else {
        (&mut state.words_on, &mut state.words_changes, whole)
    };
    let outcome = match s.phase {
        Phase::Stale => {
            state.has_duplicate = 1;
            "stale"
        }
        Phase::Revert => {
            *changes = 2;
            "conflict"
        }
        _ => {
            *changes = 1;
            *active = 1;
            state.matches = matches;
            match s.phase {
                Phase::Stop => "interrupted",
                Phase::Teach => "learned",
                _ => "verified",
            }
        }
    };
    (
        Reply {
            scope: s.id().unwrap(),
            revision: if s.revision == 0 {
                u64::from(s.generation)
            } else {
                s.revision
            },
            selected: s.goal,
            selection: choice.id().unwrap(),
            outcome: outcome.into(),
        },
        Read {
            scope: s.id().unwrap(),
            environment: "window".into(),
            tick: choice.issued + 11_989,
            state,
        },
    )
}

fn choice(scope: Scope) -> Choice {
    let (scope, offer, before) = prepare(scope);
    let issued = before.tick + 1;
    Choice::reserve(scope, offer, before, issued).unwrap()
}

fn demonstrated(choice: &Choice, selected: u8) -> (Reply, Read) {
    let (mut reply, mut post) = state_after(choice);
    reply.outcome = "learned".into();
    reply.selected = selected;
    if selected == 1 {
        post.state = State {
            case_on: 1,
            case_changes: 1,
            matches: 30,
            ..initial()
        };
    }
    (reply, post)
}

#[test]
fn operator_choice_is_learned_only_from_the_observed_effect() {
    for selected in [1, 2] {
        let mut ledger = exercise(true, true, 0);
        let pending = choice(ledger.next_scope().unwrap().unwrap());
        assert_eq!(pending.scope.goal, 0);
        assert!(serde_json::to_value(&pending).unwrap()["candidates"]["selected"].is_null());
        let (reply, post) = demonstrated(&pending, selected);
        ledger.reserve(&pending).unwrap();
        let result = pending.settle(reply, post, false).unwrap();
        assert!(result.sample(true).unwrap().is_none());
        ledger.finish(result).unwrap();
        let other = choice(ledger.next_scope().unwrap().unwrap());
        assert_eq!(other.scope.goal, 3 - selected);
        ledger.reserve(&other).unwrap();
        let (reply, post) = state_after(&other);
        ledger
            .finish(other.settle(reply, post, false).unwrap())
            .unwrap();
        let next = ledger.next_scope().unwrap().unwrap();
        assert_eq!((next.goal, next.revision), (selected, 1));
    }
}

#[test]
fn newer_generation_cannot_reuse_a_preceding_read_interval() {
    let mut ledger = exercise(true, true, 1);
    let first = choice(ledger.next_scope().unwrap().unwrap());
    ledger.reserve(&first).unwrap();
    let (reply, post) = state_after(&first);
    let closed = post.tick;
    ledger
        .finish(first.settle(reply, post, false).unwrap())
        .unwrap();

    // The target, current scope and selection all match. Its input was
    // observed before (or at) the independent read of the previous result.
    for tick in [closed - 1, closed] {
        let (scope, offer, mut before) = prepare(ledger.next_scope().unwrap().unwrap());
        before.tick = tick;
        let late = Choice::reserve(scope, offer, before, closed + 2).unwrap();
        assert!(
            ledger.reserve(&late).is_err(),
            "overlapping decision reserved"
        );
    }
    assert_eq!(ledger.report().unwrap()["interrupted_or_pending"], 0);
    let (scope, offer, mut before) = prepare(ledger.next_scope().unwrap().unwrap());
    before.tick = closed + 1;
    ledger
        .reserve(&Choice::reserve(scope, offer, before, closed + 2).unwrap())
        .unwrap();
}

#[test]
fn receipt_write_does_not_restart_the_capture_deadline() {
    let ledger = exercise(false, false, 1);
    let (scope, offer, before) = prepare(ledger.next_scope().unwrap().unwrap());
    let deadline = before.tick + FRESH_US;
    let pending = Choice::reserve(scope, offer, before, deadline - 2).unwrap();
    assert!(!pending.dispatchable_at(deadline - 3));
    assert!(pending.dispatchable_at(deadline - 1));
    assert!(!pending.dispatchable_at(deadline));
}

#[test]
fn source_counts_cannot_substitute_for_a_new_document() {
    let mut ledger = exercise(true, true, 1);
    for _ in 0..3 {
        let pending = choice(ledger.next_scope().unwrap().unwrap());
        ledger.reserve(&pending).unwrap();
        let (reply, post) = state_after(&pending);
        ledger
            .finish(pending.settle(reply, post, false).unwrap())
            .unwrap();
    }
    let (scope, offer, mut read) = prepare(ledger.next_scope().unwrap().unwrap());
    read.state = initial();
    let issued = read.tick + 1;
    assert!(Choice::reserve(scope, offer, read, issued).is_err());
    let pending = choice(ledger.next_scope().unwrap().unwrap());
    let (reply, mut post) = state_after(&pending);
    post.state.matches = 30;
    assert!(pending.settle(reply, post, false).is_err());
    assert_eq!(ledger.report().unwrap()["preview_admitted"], false);
}

#[test]
fn transfer_freezes_before_target_and_retains_source_without_labeling_holdouts() {
    for (learn, admit, goal) in [
        (true, true, 1),
        (true, false, 2),
        (false, true, 2),
        (false, false, 1),
    ] {
        let mut ledger = exercise(learn, admit, goal);
        let mut frozen = None;
        while let Some(scope) = ledger.next_scope().unwrap() {
            if scope.generation > 3 {
                assert!(scope.capsule.is_some());
                if let Some(ref digest) = frozen {
                    assert_eq!(scope.capsule.as_ref(), Some(digest));
                }
                frozen = scope.capsule.clone();
            }
            assert_eq!(ledger.report().unwrap()["preview_admitted"], false);
            let train = matches!(scope.phase, Phase::Source | Phase::Adapt);
            let pending = choice(scope);
            assert_eq!(
                serde_json::to_string(&pending)
                    .unwrap()
                    .contains("\"features\""),
                train && learn
            );
            ledger.reserve(&pending).unwrap();
            assert!(ledger.reserve(&pending).is_err());
            let (reply, read) = state_after(&pending);
            let result = pending.settle(reply, read, false).unwrap();
            assert_eq!(result.sample(true).unwrap().is_some(), train && learn);
            assert_eq!(
                serde_json::to_string(&result)
                    .unwrap()
                    .contains("\"metrics\""),
                train && learn
            );
            assert!(result.sample(false).unwrap().is_none());
            ledger.finish(result).unwrap();
        }
        assert_eq!(ledger.report().unwrap()["complete"], false);
        assert_eq!(ledger.report().unwrap()["preview_admitted"], false);
        ledger.seal(None).unwrap();
        assert!(ledger.seal(None).is_err());
        let report = ledger.report().unwrap();
        assert_eq!(report["complete"], true);
        assert_eq!(report["samples"], if learn { 2 } else { 0 });
        assert_eq!(report["verified"], 4);
        assert_eq!(report["negative_controls"], 6);
        assert_eq!(report["source_retained"], true);
        assert_eq!(report["preview_admitted"], admit);
        assert_eq!(report["dispatch_authority"], false);
    }
}

#[test]
fn no_reservation_for_stale_duplicate_or_swapped_candidates() {
    let ledger = exercise(true, true, 1);
    for failure in 0..8 {
        let (mut scope, mut offer, mut read) = prepare(ledger.next_scope().unwrap().unwrap());
        let mut now = 11;
        match failure {
            0 => scope.run.push('x'),
            1 => scope.generation += 1,
            2 => scope.session.push('x'),
            3 => offer.options = [1, 1],
            4 => offer.selected = 2,
            5 => now += FRESH_US,
            6 => read.state.has_duplicate = 1,
            _ => read.state.case_changes = 1,
        }
        assert!(Choice::reserve(scope, offer, read, now).is_err());
    }
}

#[test]
fn unknown_effect_cannot_be_upgraded_by_a_late_reply_or_reissued() {
    let mut ledger = exercise(true, true, 1);
    let pending = choice(ledger.next_scope().unwrap().unwrap());
    ledger.reserve(&pending).unwrap();
    let (reply, read) = state_after(&pending);
    assert_eq!(ledger.interrupt().unwrap(), 1);
    assert_eq!(ledger.interrupt().unwrap(), 0);
    assert!(ledger
        .finish(pending.settle(reply, read, false).unwrap())
        .is_err());
    assert!(ledger.next_scope().is_err());
    assert_eq!(ledger.report().unwrap()["samples"], 0);
}

#[test]
fn recalled_lessons_have_a_fresh_route_and_cannot_reinforce_or_readmit_themselves() {
    for (selected, windows_find) in [(1, false), (2, false), (1, true), (2, true)] {
        let start = |kit: &str| {
            Ledger::new(
                Connection::open_in_memory().unwrap(),
                "new_session".into(),
                "new_run".into(),
                kit.into(),
                Task::Recall {
                    windows_find,
                    rule: super::ledger::Capsule::new(
                        "kit".into(),
                        "demo".into(),
                        "source".into(),
                        selected,
                        27,
                    ),
                },
            )
        };
        assert!(start("different_kit").is_err());
        let mut ledger = start("kit").unwrap();
        for (i, (app, phase)) in super::ledger::recall_route(windows_find)
            .into_iter()
            .enumerate()
        {
            let scope = ledger.next_scope().unwrap().unwrap();
            assert_eq!(
                (scope.app, scope.phase, scope.goal, scope.revision),
                (app, phase, selected, 27)
            );
            assert!(scope.capsule.is_some() && !scope.collect);
            assert_eq!(usize::from(scope.generation), i + 1);
            let pending = choice(scope);
            ledger.reserve(&pending).unwrap();
            let (reply, post) = state_after(&pending);
            if phase == Phase::NativeFind {
                let before = State {
                    count: 8,
                    matches: 7,
                    searches: Some(1),
                    first: -1,
                    last: -1,
                    ..initial()
                };
                assert!(before.initial(phase));
                assert!(!State {
                    searches: None,
                    ..before
                }
                .initial(phase));
                for searches in [None, Some(1), Some(3)] {
                    assert!(!before.confirms(
                        selected,
                        phase,
                        State {
                            searches,
                            ..post.state
                        }
                    ));
                }
                assert!(!before.confirms(
                    selected,
                    phase,
                    State {
                        matches: 7,
                        ..post.state
                    }
                ));
                assert!(!before.confirms(
                    selected,
                    phase,
                    State {
                        case_changes: 2,
                        ..post.state
                    }
                ));
            }
            let settled = pending.settle(reply, post, false).unwrap();
            assert!(settled.sample(true).unwrap().is_none());
            ledger.finish(settled).unwrap();
        }
        assert!(ledger.next_scope().unwrap().is_none());
        assert!(ledger.seal(Some("extra".into())).is_err());
        ledger.seal(None).unwrap();
        let report = ledger.report().unwrap();
        assert_eq!(report["verified"], if windows_find { 4 } else { 3 });
        assert_eq!(
            report["gesture"],
            if windows_find {
                "recall_windows"
            } else {
                "recall"
            }
        );
        assert_eq!(report["samples"], 0);
        assert_eq!(report["preview_admitted"], false);
        assert_eq!(report["archive_recorded"], false);
    }
}

#[test]
fn loss_of_final_read_or_clean_exit_never_publishes_a_preview() {
    for finish_last in [false, true] {
        let mut ledger = exercise(true, true, 1);
        while let Some(scope) = ledger.next_scope().unwrap() {
            let last = scope.phase == Phase::TargetCheck;
            let pending = choice(scope);
            ledger.reserve(&pending).unwrap();
            if last && !finish_last {
                assert!(ledger.seal(None).is_err());
                break;
            }
            let (reply, post) = state_after(&pending);
            ledger
                .finish(pending.settle(reply, post, false).unwrap())
                .unwrap();
        }
        assert_eq!(ledger.interrupt().unwrap(), usize::from(!finish_last));
        assert!(ledger.seal(None).is_err());
        let report = ledger.report().unwrap();
        assert_eq!(report["source_retained"], true);
        assert_eq!(report["samples"], 2);
        assert_eq!(report["complete"], false);
        assert_eq!(report["preview_admitted"], false);
    }
}

struct Scratch(std::path::PathBuf, Vec<std::path::PathBuf>);
impl Scratch {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("ReplayRead-{}", crate::task_integrity::run_id()));
        std::fs::create_dir(&path).unwrap();
        Self(path, vec![])
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        for path in &self.1 {
            let _ = std::fs::remove_file(path);
        }
        for name in ["experience.sqlite3", "experience.sqlite3-journal"] {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        let _ = std::fs::remove_dir(self.0.join("apps/presets"));
        let _ = std::fs::remove_dir(self.0.join("apps"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

fn recorded_study(demonstration: Option<u8>) -> (Scratch, String, String) {
    recorded_in(Scratch::new(), demonstration, ("session", "run"))
}

fn recorded_in(
    mut root: Scratch,
    demonstration: Option<u8>,
    identity: (&str, &str),
) -> (Scratch, String, String) {
    use super::owner;
    use crate::{local_files::Directory, skill_transfer::canonical_digest};
    use std::{fs, time::Instant};

    let file = root.0.join("experience.sqlite3");
    let apps = root.0.join("apps");
    fs::create_dir(&apps).unwrap();
    let dir = Directory::owned_parent(&apps).unwrap();
    let db = Connection::open(&file).unwrap();
    db.execute(owner::KIT_TABLE, []).unwrap();
    let kit = canonical_digest("reflexcore.replay.compatibility.v1", &"fixture").unwrap();
    db.execute(
        "INSERT INTO compatibility VALUES(?1,?2)",
        [&kit, &String::from("\"fixture\"")],
    )
    .unwrap();
    let mut ledger = Ledger::new(
        db,
        identity.0.into(),
        identity.1.into(),
        kit.clone(),
        Task::Qualify {
            goal: if demonstration.is_some() { 0 } else { 2 },
            learn: true,
            admit: true,
            controls: true,
        },
    )
    .unwrap();
    while let Some(scope) = ledger.next_scope().unwrap() {
        let (scope, offer, mut before) = prepare(scope);
        let path = apps.join(format!("{}.json", offer.scope));
        root.1.push(path.clone());
        fs::write(&path, serde_json::to_vec(&before.state).unwrap()).unwrap();
        before.environment = owner::observe(&dir, &offer.scope, Instant::now())
            .unwrap()
            .environment;
        let pending = Choice::reserve(scope, offer, before.clone(), before.tick + 1).unwrap();
        ledger.reserve(&pending).unwrap();
        let (reply, mut after) = if pending.scope.phase == Phase::Demonstrate {
            demonstrated(&pending, demonstration.unwrap())
        } else {
            state_after(&pending)
        };
        after.environment = before.environment;
        fs::write(&path, serde_json::to_vec(&after.state).unwrap()).unwrap();
        ledger
            .finish(pending.settle(reply, after, false).unwrap())
            .unwrap();
    }
    let store = demonstration.map(|_| {
        fs::create_dir(apps.join("presets")).unwrap();
        let path = apps.join("presets/replay-apps-v1.bin");
        root.1.push(path.clone());
        let buffer = b"test store for hash and identity checks only";
        fs::write(path, buffer).unwrap();
        crate::skill_transfer::sha256(buffer)
    });
    ledger.seal(store).unwrap();
    let id = ledger.report().unwrap()["capsule"]
        .as_str()
        .unwrap()
        .to_owned();
    (root, kit, id)
}

#[test]
fn registry_resolves_an_intent_only_from_retained_operator_lessons() {
    use super::registry::{next_path, Registry};
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;

    let library = Scratch::new();
    let teach = |intent, identity| {
        let path = next_path(&library.0).unwrap();
        fs::create_dir(&path).unwrap();
        recorded_in(Scratch(path, vec![]), intent, identity)
    };
    let (a, kit, case) = teach(Some(1), ("session-a", "run-a"));
    let (b, _, word) = teach(Some(2), ("session-b", "run-b"));
    let (_supplied, _, _) = teach(None, ("session-c", "run-c"));
    let registry = || Registry::read(&library.0, &kit).unwrap();
    let list = registry().catalog().unwrap();
    assert_eq!(list["lessons"].as_array().unwrap().len(), 2);
    assert_eq!(list["withheld"], 1);
    assert_eq!(list["lessons"][0]["confirmed_examples"], 2);
    assert_eq!(list["experience"]["confirmed_examples"], 4);
    assert_eq!(
        list["experience"]["distinct_chosen_inputs_excluding_age"],
        1
    );
    assert!(!list.to_string().contains("session-a"));
    assert_eq!(list["execution_authority"], false);
    assert!(!list.to_string().contains(library.0.to_str().unwrap()));
    assert_eq!(registry().select(1, None).unwrap().0.id().unwrap(), case);
    assert_eq!(registry().select(2, None).unwrap().0.id().unwrap(), word);
    assert!(registry().select(2, Some(&case)).is_err());
    // A teaching exercise may still have one record open. Only that
    // lesson is unavailable. Reading the catalog never completes it.
    let busy = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&a.1[10])
        .unwrap();
    let unavailable = registry().catalog().unwrap();
    assert_eq!(unavailable["withheld"], 2);
    assert_eq!(unavailable["lessons"].as_array().unwrap().len(), 1);
    assert_eq!(unavailable["lessons"][0]["id"], word);
    assert_eq!(unavailable["experience"]["confirmed_examples"], 2);
    drop(busy);
    assert_eq!(registry().select(1, None).unwrap().0.id().unwrap(), case);
    assert!(Registry::read(&library.0, "other")
        .unwrap()
        .select(2, None)
        .is_err());

    // Neither the old nor the new lesson gets extra experience credit on
    // a collision, even across different filters and capsule IDs.
    let (another, _, second) = teach(Some(1), ("session-a", "run-b"));
    let collision = registry().catalog().unwrap();
    assert_eq!(collision["experience"]["confirmed_examples"], 0);
    assert_eq!(
        collision["experience"]["distinct_chosen_inputs_excluding_age"],
        0
    );
    assert!(collision["lessons"]
        .as_array()
        .unwrap()
        .iter()
        .all(|l| l["experience"] == "reused_identity" && l["confirmed_examples"] == 0));
    assert!(registry().select(1, None).is_err());
    assert_eq!(
        registry().catalog().unwrap()["lessons"][0]["requires_selection"],
        true
    );
    assert_eq!(
        registry().select(1, Some(&second)).unwrap().0.id().unwrap(),
        second
    );
    assert!(registry().select(2, None).is_ok());

    fs::remove_file(&a.1[10]).unwrap(); // source retention
    assert!(registry().select(1, Some(&case)).is_err());
    assert_eq!(registry().select(1, None).unwrap().0.id().unwrap(), second);
    fs::write(b.0.join("apps/presets/replay-apps-v1.bin"), b"changed").unwrap();
    assert!(registry().select(2, None).is_err());
    assert_eq!(
        registry().catalog().unwrap()["experience"]["confirmed_examples"],
        2
    );
    Connection::open(another.0.join("experience.sqlite3"))
        .unwrap()
        .execute("DELETE FROM examples", [])
        .unwrap();
    let changed = registry().catalog().unwrap();
    assert_eq!(changed["lessons"][0]["experience"], "conflict");
    assert_eq!(changed["experience"]["confirmed_examples"], 0);
    assert_eq!(registry().select(1, None).unwrap().0.id().unwrap(), second);
}

#[test]
fn choices_skip_ineligible_studies_and_bind_both_filters_to_the_selected_capsules() {
    use super::history;
    let (a, kit, case) = recorded_study(Some(1));
    let (b, _, word) = recorded_study(Some(2));
    let (c, _, _) = recorded_study(None);
    let paths = [&c, &b, &b, &a].map(|s| s.0.to_str().unwrap());
    let choices = history::choices(&paths, &kit).unwrap();
    assert_eq!(choices["lessons"].as_array().unwrap().len(), 2);
    assert_eq!(choices["lessons"][0]["input"], 2);
    assert_eq!(choices["lessons"][0]["id"], word);
    assert_eq!(choices["lessons"][1]["input"], 4);
    assert_eq!(choices["lessons"][1]["id"], case);
    assert!(!choices.to_string().contains(paths[1]));
    assert!(history::for_recall(&b.0, &kit, Some(&word)).is_ok());
    assert!(history::for_recall(&b.0, &kit, Some(&case)).is_err());
    assert!(history::choices(&[paths[1]; 25], &kit).is_err());
    assert_eq!(
        history::choices(&paths, "old").unwrap()["lessons"],
        serde_json::json!([])
    );
    std::fs::write(b.0.join("apps/presets/replay-apps-v1.bin"), b"changed").unwrap();
    assert!(history::for_recall(&b.0, &kit, Some(&word)).is_err());
    let next = history::choices(&paths, &kit).unwrap();
    assert_eq!(next["lessons"].as_array().unwrap().len(), 1);
    assert_eq!(next["lessons"][0]["id"], case);
}

#[test]
fn history_checks_the_capsule_across_a_restart_and_rejects_reused_retention() {
    use super::history;
    use std::fs;
    let (root, _, id) = recorded_study(None);
    let file = root.0.join("experience.sqlite3");
    let result = history::inspect(&root.0).unwrap();
    assert_eq!(result["reviewed_preview"]["id"], id);
    assert_eq!(result["reviewed_preview"]["goal"], "whole_word");
    assert_eq!(result["steps"][3]["receipt_to_readback_us"], 11989);
    assert_eq!(result["experience"]["status"], "matched");
    assert_eq!(result["experience"]["confirmed_examples"], 2);
    assert_eq!(result["verified_bindings"], 4);

    // A changed training projection cannot erase the original UI outcome,
    // and a valid UI outcome cannot make a changed training projection valid.
    let update = |sql: &str| Connection::open(&file).unwrap().execute(sql, []).unwrap();
    let read = |sql: &str| {
        Connection::open(&file)
            .unwrap()
            .query_row(sql, [], |r| r.get::<_, String>(0))
            .unwrap()
    };
    let example =
        read("SELECT sample_json FROM examples JOIN decisions USING(effect) WHERE generation=3");
    let first: serde_json::Value = serde_json::from_str(&example).unwrap();
    let second: serde_json::Value = serde_json::from_str(&read(
        "SELECT sample_json FROM examples JOIN decisions USING(effect) WHERE generation=4",
    ))
    .unwrap();
    let capture = &first["provenance"]["candidates"];
    assert_eq!(first["schema"], "reflexcore.replay.sample.v2");
    assert_eq!(first["provenance"]["generation"], 3);
    assert_eq!(capture["selected"], capture["ids"][1]);
    assert_ne!(capture["ids"][0], capture["ids"][1]);
    assert_ne!(capture["observation"], first["provenance"]["witness"]);
    assert_ne!(
        capture["selected"],
        second["provenance"]["candidates"]["selected"]
    );
    for sql in [
        "UPDATE examples SET sample_json=json_set(sample_json,'$.provenance.session','another')",
        "UPDATE examples SET sample_json=json_set(sample_json,'$.provenance.run','another')",
        "UPDATE examples SET sample_json=json_set(sample_json,'$.provenance.generation',4)",
        "UPDATE examples SET sample_json=json_set(sample_json,'$.provenance.candidates.selected',json_extract(sample_json,'$.provenance.candidates.ids[0]'))",
        "UPDATE examples SET sample_json=json_set(sample_json,'$.provenance.witness',json_extract(sample_json,'$.provenance.candidates.observation'))",
        "UPDATE examples SET sample_json=json_set(sample_json,'$.metrics[0]',0.0)",
        "UPDATE examples SET sample_json=json_set(sample_json,'$.features[7]',1.0)",
        "UPDATE examples SET sample_json=json_set(sample_json,'$.selection','other')",
        "DELETE FROM examples",
    ] {
        let query = format!("{sql} WHERE effect=(SELECT effect FROM decisions WHERE generation=3)");
        assert_eq!(update(&query), 1);
        let corrupt = history::inspect(&root.0).unwrap();
        assert_eq!(corrupt["reviewed_preview"]["id"], id);
        assert_eq!(corrupt["experience"]["status"], "conflict");
        assert_eq!(corrupt["experience"]["confirmed_examples"], 0);
        Connection::open(&file).unwrap().execute(
            "INSERT OR REPLACE INTO examples SELECT effect,?1 FROM decisions WHERE generation=3",[&example]).unwrap();
    }
    update("UPDATE run_policy SET collect_samples=0");
    assert_eq!(
        history::inspect(&root.0).unwrap()["experience"]["status"],
        "conflict"
    );
    update("UPDATE run_policy SET collect_samples=1");
    fs::remove_file(&root.1[10]).unwrap();
    let lost = history::inspect(&root.0).unwrap();
    assert_eq!(lost["completion_recorded"], true);
    assert!(lost["reviewed_preview"].is_null());
    assert_eq!(lost["experience"]["status"], "unconfirmed");
    assert_eq!(lost["experience"]["confirmed_examples"], 0);
    assert!(lost["steps"][10]["receipt_to_readback_us"].is_null());
    Connection::open(&file)
        .unwrap()
        .execute("UPDATE completion SET retention=target", [])
        .unwrap();
    assert!(history::inspect(&root.0).is_err());
}

#[test]
fn stopped_search_distinguishes_notifications_from_results() {
    let before = State {
        first: -1,
        last: -1,
        count: 8,
        matches: 7,
        searches: Some(1),
        ..initial()
    };
    let read = |state| super::history::after_stop(Phase::NativeFind, 1, before, state);
    assert_eq!(read(before), "last_record_unchanged");
    let toggle = State {
        case_changes: 1,
        ..before
    };
    assert_eq!(read(toggle), "toggle_without_search");
    assert_eq!(
        read(State {
            words_changes: 1,
            ..before
        }),
        "other_change"
    );
    let result = State {
        case_on: 1,
        searches: Some(2),
        matches: 3,
        ..toggle
    };
    assert_eq!(read(result), "matching_state");
    assert_eq!(
        read(State {
            searches: Some(3),
            ..result
        }),
        "other_change"
    );
}

#[test]
fn closed_history_keeps_pending_and_aborted_operations_unresolved_without_writing() {
    use super::{history, owner};
    use std::fs;
    for stop in [false, true] {
        let root = Scratch::new();
        let file = root.0.join("experience.sqlite3");
        let db = Connection::open(&file).unwrap();
        db.execute(owner::KIT_TABLE, []).unwrap();
        let mut ledger = Ledger::new(
            db,
            "session".into(),
            "run".into(),
            "kit".into(),
            Task::Qualify {
                goal: 2,
                learn: true,
                admit: true,
                controls: true,
            },
        )
        .unwrap();
        let first = choice(ledger.next_scope().unwrap().unwrap());
        ledger.reserve(&first).unwrap();
        let (reply, post) = state_after(&first);
        ledger
            .finish(first.settle(reply, post, false).unwrap())
            .unwrap();
        let next = choice(ledger.next_scope().unwrap().unwrap());
        ledger.reserve(&next).unwrap();
        let (scope, offer, mut read) = prepare(ledger.next_scope().unwrap().unwrap());
        read.tick = 100;
        let overlap = Choice::reserve(scope, offer, read, 101).unwrap();
        let live = stop.then(|| {
            let apps = root.0.join("apps");
            fs::create_dir(&apps).unwrap();
            let apps = crate::local_files::Directory::owned_parent(&apps).unwrap();
            let note = ledger.interrupt_and_review(&apps).unwrap().unwrap();
            assert!(note.message().contains("Step 2 (Forms) unconfirmed."));
            assert!(ledger.interrupt_and_review(&apps).unwrap().is_none());
            assert!(ledger.next_scope().is_err());
            serde_json::json!(note)
        });
        drop(ledger);
        let before = fs::read(&file).unwrap();
        let report = history::inspect(&root.0).unwrap();
        assert_eq!(report["steps"][0]["witness"], "unavailable");
        assert_eq!(report["steps"][1]["witness"], "unconfirmed");
        assert_eq!(report["steps"][1]["after_interruption"], "unavailable");
        let check = &report["interruption"];
        assert_eq!(check["generation"], 2);
        assert_eq!(check["last_record"], "unavailable");
        assert!(check["last_verified_generation"].is_null());
        if let Some(live) = live {
            assert_eq!(check, &live);
        }
        assert!(report["steps"][0]["after_interruption"].is_null());
        assert_eq!(report["unresolved"], 1);
        assert_eq!(report["completion_recorded"], false);
        assert_eq!(report["experience"]["status"], "incomplete");
        assert_eq!(report["experience"]["confirmed_examples"], 0);
        assert_eq!(report["dispatch_authority"], false);
        assert_eq!(before, fs::read(&file).unwrap());
        let db = Connection::open(&file).unwrap();
        // Even a hash-consistent pending selection from an earlier interval
        // cannot be treated as the beginning of a new step after restart.
        db.execute(
            "UPDATE decisions SET selection=?1,before_json=?2 WHERE generation=2",
            [
                overlap.id().unwrap(),
                serde_json::to_string(&overlap).unwrap(),
            ],
        )
        .unwrap();
        drop(db);
        assert!(history::inspect(&root.0).is_err());
        let db = Connection::open(&file).unwrap();
        db.execute(
            "UPDATE decisions SET selection=?1,before_json=?2 WHERE generation=2",
            [next.id().unwrap(), serde_json::to_string(&next).unwrap()],
        )
        .unwrap();
        db.execute(
            "UPDATE decisions SET effect='different' WHERE generation=1",
            [],
        )
        .unwrap();
        drop(db);
        assert!(history::inspect(&root.0).is_err());
    }
}

#[test]
fn reject_cross_instance_late_or_conflicting_proof_even_with_a_successful_actor() {
    let ledger = exercise(true, true, 1);
    for failure in 0..11 {
        let mut scope = ledger.next_scope().unwrap().unwrap();
        scope.phase = Phase::Source;
        scope.revision = 7;
        let pending = choice(scope);
        let (mut reply, mut post) = state_after(&pending);
        match failure {
            0 => reply.selection.push('x'),
            1 => reply.scope.push('x'),
            2 => post.scope.push('x'),
            3 => post.environment.push('x'),
            4 => post.tick = pending.issued,
            5 => post.tick += HORIZON_US,
            6 => post.state.words_changes = 1,
            7 => post.state.matches = 70,
            8 => reply.revision += 1,
            9 => post.state.case_changes = 3,
            _ => (),
        }
        assert!(pending.settle(reply, post, failure == 10).is_err());
    }
}
