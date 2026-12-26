use super::*;

fn facts() -> Facts {
    Facts {
        owned_process: Fact::known(Presence::Present),
        owned_window: Fact::known(Presence::Present),
        output_element: Fact::known(Presence::Present),
        output_value: Fact::known(ValueFinding::Expected),
        owned_artifact: Fact::Unavailable {
            reason: Reason::ArtifactMissing,
        },
        independent_disk: Fact::Unavailable {
            reason: Reason::ArtifactMissing,
        },
    }
}

fn entity() -> Entity {
    Entity {
        id: new_id(),
        generation: new_id(),
    }
}

pub(super) fn frame(stream: &Stream, when: Instant, sequence: u64) -> Frame {
    let facts = facts();
    let binding = stream.binding(sequence, sequence);
    let mut reads = SourceReads::instant(when, binding, facts);
    if stream.profile == SourceProfile::Wpf {
        reads.verifier = WPF_PRESENCE_ONLY;
    }
    Frame {
        binding,
        source: stream.profile.compatibility(),
        capture: sequence,
        session: stream.id.clone(),
        entity: stream.entity.clone(),
        sequence,
        capture_start: when,
        reads,
        capture_unix_ms: 10,
        facts,
        capture_us: 1,
    }
}

#[test]
fn freshness_is_per_property_and_only_monotonic() {
    let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
    let start = stream.epoch + Duration::from_millis(1);
    stream.accept(frame(&stream, start, 1), start).unwrap();
    let report = stream
        .report(Setup::Empty, true, start + Duration::from_millis(1300))
        .unwrap();
    assert_eq!(report["facts"]["owned_window"]["availability"], "stale");
    assert_eq!(report["facts"]["output_value"]["availability"], "stale");
    assert_eq!(report["facts"]["output_element"]["value"], "present");
    assert_eq!(
        report["facts"]["owned_artifact"]["reason"],
        "artifact_missing"
    );
    assert!(report["facts"]["owned_window"]["value"].is_null());
    assert!(Stream::new(
        entity(),
        Freshness {
            value_ms: 5001,
            ..Default::default()
        }
    )
    .is_err());
}

#[test]
fn stream_refuses_restarts_generations_gaps_reordering_and_old_captures() {
    let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
    let t = stream.epoch + Duration::from_millis(2);
    stream.accept(frame(&stream, t, 1), t).unwrap();
    let next = t + Duration::from_millis(1);
    assert!(stream.accept(frame(&stream, t, 1), next).is_err());
    assert!(stream.accept(frame(&stream, t, 2), next).is_err());
    assert!(stream.accept(frame(&stream, next, 3), next).is_err());
    assert!(stream
        .accept(frame(&stream, next, 2), next + Duration::from_secs(6))
        .is_err());

    let mut replacement = frame(&stream, next, 2);
    replacement.entity.generation = new_id();
    assert!(stream.accept(replacement, next).is_err());

    let restarted = Stream::new(stream.entity.clone(), Freshness::default()).unwrap();
    assert!(stream.accept(frame(&restarted, next, 2), next).is_err());
    stream.accept(frame(&stream, next, 2), next).unwrap();
}

#[test]
fn provider_failures_never_turn_into_observed_values() {
    for (status, reason) in [
        ("assertion_error", Reason::ProviderFailure),
        ("scan_incomplete", Reason::TraversalBudget),
        ("cancelled", Reason::Cancelled),
        ("not_executed", Reason::ProviderFailure),
    ] {
        assert_eq!(classify_ui(Some(status)).1, Fact::Unknown { reason });
    }
    assert_eq!(
        classify_ui(Some("assertion_failed")).1,
        Fact::known(ValueFinding::Different)
    );
    assert_eq!(
        classify_ui(Some("not_found")).1,
        Fact::Unavailable {
            reason: Reason::ElementMissing
        }
    );
    assert_eq!(
        classify_ui(Some("ambiguous")).1,
        Fact::Ambiguous {
            reason: Reason::MultipleElements
        }
    );
}

#[test]
fn ui_read_requires_the_final_window_witness_and_cannot_recover_without_a_read() {
    for owner in [
        Fact::Unavailable { reason: Reason::ProcessExited },
        Fact::Unavailable { reason: Reason::WindowDestroyed },
        Fact::Ambiguous { reason: Reason::OwnershipLost },
        Fact::Ambiguous { reason: Reason::WindowCensusRefused },
        Fact::Unknown { reason: Reason::ProviderFailure },
    ] {
        for status in ["assertion_passed", "assertion_failed", "not_found"] {
            let earlier = classify_ui(Some(status));
            assert_eq!(retained_ui(earlier, owner), blocked_ui(owner));
            assert_eq!(retained_ui(earlier, Fact::known(Presence::Present)), earlier);
        }
        assert_eq!(retained_ui(blocked_ui(owner), Fact::known(Presence::Present)), blocked_ui(owner));
    }
}

#[test]
fn report_cannot_backdate_a_completed_capture() {
    let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
    let start = stream.epoch + Duration::from_millis(10);
    let finish = start + Duration::from_millis(3);
    let mut reading = frame(&stream, start, 1);
    reading.reads.ownership_at = finish;
    stream.accept(reading, finish).unwrap();
    assert!(stream.report(Setup::Empty, true, start).is_err());
    assert!(stream.report(Setup::Empty, true, start - Duration::from_millis(1)).is_err());
    assert_eq!(stream.report(Setup::Empty, true, finish).unwrap()["freshness"]["age_ms"], 3);
}

pub(super) fn same_title_fixture() -> FixtureProcess {
    use std::os::windows::process::CommandExt;
    let mut foreign_child = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Sta",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            "tools/ReflexCore-Fixture.ps1",
        ])
        .creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0)
        .env("REFLEXCORE_FIXTURE_BACKGROUND", "1")
        .env("REFLEXCORE_FIXTURE_DISCOVERY", "1")
        .env_remove("REFLEXCORE_FIXTURE_SAVE_PATH")
        .spawn()
        .unwrap();
    let foreign_job = uia_actions::session::contain(&foreign_child).unwrap_or_else(|error| {
        let _ = foreign_child.kill();
        let _ = foreign_child.wait();
        panic!("{error}");
    });
    let foreign = FixtureProcess {
        child: foreign_child,
        _job: foreign_job,
    };
    let ready = Instant::now();
    while observer::find_window_handle(DISCOVERY_TITLE, Some(foreign.child.id())).is_none() {
        assert!(ready.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    foreign
}

#[test]
#[ignore = "requires a local unlocked Windows desktop"]
fn live_fixture_window_lifetime_and_independent_disk() {
    let _lock = FlowLock::acquire().unwrap();
    let foreground = observer::foreground_window();
    let id = new_id();
    let mut original = OwnedFixture::prepare(Setup::Empty, id.clone()).unwrap();
    let empty = original.disk().unwrap();
    assert_eq!(
        empty.0,
        Fact::Unavailable {
            reason: Reason::ArtifactMissing
        }
    );
    let mut former = Stream::new(original.entity.clone(), Freshness::default()).unwrap();
    assert_eq!(original.capture(&mut former).unwrap(), 1);

    // A real same-title process must make detection ambiguous. Its lifetime
    // belongs to this test and does not depend on the assertion succeeding.
    let foreign = same_title_fixture();
    assert_eq!(
        original.window_identity(),
        Fact::Ambiguous {
            reason: Reason::WindowCensusRefused
        }
    );
    drop(foreign);
    assert_eq!(original.window_identity(), Fact::known(Presence::Present));

    // Removing the witness is equivalent to finding a reused handle with
    // the same numeric value and no generation marker.
    #[link(name = "user32")]
    unsafe extern "system" {
        fn RemovePropW(hwnd: Hwnd, name: *const u16) -> *mut c_void;
    }
    assert!(!unsafe { RemovePropW(original.hwnd, original.witness.as_ptr()) }.is_null());
    assert_eq!(
        original.identity().1,
        Fact::Ambiguous {
            reason: Reason::OwnershipLost
        }
    );
    let captured = original.capture(&mut former).unwrap();
    assert_eq!(captured, 2);
    assert_eq!(
        former.last.as_ref().unwrap().facts.output_value,
        Fact::Ambiguous {
            reason: Reason::OwnershipLost
        }
    );
    original.process.child.kill().unwrap();
    original.process.child.wait().unwrap();
    assert_eq!(
        original.identity().1,
        Fact::Unavailable {
            reason: Reason::ProcessExited
        }
    );
    assert_eq!(
        original.window_identity(),
        Fact::Unavailable {
            reason: Reason::WindowDestroyed
        }
    );
    drop(original);

    let mut next = OwnedFixture::prepare(Setup::Matching, id.clone()).unwrap();
    assert_eq!(next.entity.id, former.entity.id);
    assert_ne!(next.entity.generation, former.entity.generation);
    assert!(next.capture(&mut former).is_err());
    assert_eq!(next.disk().unwrap().1, Fact::known(DiskFinding::Match));
    drop(next);
    let wrong = OwnedFixture::prepare(Setup::Mismatching, id).unwrap();
    assert_eq!(
        wrong.disk().unwrap().1,
        Fact::known(DiskFinding::NegativeControl)
    );
    assert_eq!(foreground, observer::foreground_window());
}

#[test]
fn same_capture_cannot_refresh_a_later_sequence_and_report_rejects_future_time() {
    let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
    let t = stream.epoch + Duration::from_millis(2);
    let mut first = frame(&stream, t, 1);
    first.capture = 50;
    first.binding = stream.binding(1, 50);
    first.reads = SourceReads::instant(t, first.binding, first.facts);
    stream.accept(first, t).unwrap();
    assert!(stream
        .report(Setup::Empty, true, t - Duration::from_millis(1))
        .is_err());

    let next = t + Duration::from_millis(1);
    for capture in [49, 50] {
        let mut f = frame(&stream, next, 2);
        f.capture = capture;
        f.binding = stream.binding(2, capture);
        f.reads = SourceReads::instant(next, f.binding, f.facts);
        assert!(stream.accept(f, next).is_err());
        assert_eq!(stream.last.as_ref().unwrap().sequence, 1);
    }
    // A real global capture counter may have gaps from unrelated streams.
    let mut f = frame(&stream, next, 2);
    f.capture = 52;
    f.binding = stream.binding(2, 52);
    f.reads = SourceReads::instant(next, f.binding, f.facts);
    stream.accept(f, next).unwrap();
}

#[test]
fn final_ownership_loss_never_retains_an_earlier_known_ui_value() {
    let good = classify_ui(Some("assertion_passed"));
    assert_eq!(finalize_ui(Fact::known(Presence::Present), good), good);
    for window in [
        Fact::Unavailable {
            reason: Reason::ProcessExited,
        },
        Fact::Unavailable {
            reason: Reason::WindowDestroyed,
        },
        Fact::Ambiguous {
            reason: Reason::OwnershipLost,
        },
        Fact::Ambiguous {
            reason: Reason::WindowCensusRefused,
        },
        Fact::Unknown {
            reason: Reason::ProviderFailure,
        },
    ] {
        let actual = finalize_ui(window, good);
        assert_eq!(actual, blocked_ui(window));
        assert!(!matches!(actual.0, Fact::Known { .. }));
        assert!(!matches!(actual.1, Fact::Known { .. }));
    }
}

#[test]
fn incomplete_capture_cannot_publish_facts_before_any_read_finishes() {
    let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
    let t = stream.epoch + Duration::from_millis(2);
    let future = t + Duration::from_millis(10);
    for channel in 0..5 {
        let mut f = frame(&stream, t, 1);
        match channel {
            0 => f.reads.ownership_at = future,
            1 => f.reads.ui.as_mut().unwrap().interval.end = future,
            2 => f.reads.disk.interval.end = future,
            3 => f.reads.ui.as_mut().unwrap().interval.start = future,
            _ => f.reads.disk.interval.start = future,
        }
        assert!(stream.accept(f, t).is_err(), "channel {channel}");
        assert!(stream.last.is_none());
    }
    let complete = frame(&stream, future, 1);
    stream.accept(complete, future).unwrap();
    assert_eq!(stream.last.as_ref().unwrap().sequence, 1);
}

#[test]
fn profiles_are_bound_to_actual_sources_and_cannot_relabel_reports() {
    let identity = entity();
    let mut winforms = Stream::new(identity.clone(), Freshness::default()).unwrap();
    let mut wpf = Stream::new_profile(identity, Freshness::default(), SourceProfile::Wpf).unwrap();
    // Same session/entity/time/sequence, but different producer profile.
    wpf.id = winforms.id.clone();
    let t = winforms.epoch.max(wpf.epoch);
    assert_ne!(
        winforms.profile.compatibility(),
        wpf.profile.compatibility()
    );
    assert!(winforms.accept(frame(&wpf, t, 1), t).is_err());
    assert!(wpf.accept(frame(&winforms, t, 1), t).is_err());
    let mut wrong_verifier = frame(&wpf, t, 1);
    wrong_verifier.reads.verifier = DISK_VERIFIER;
    assert!(wpf.accept(wrong_verifier, t).is_err());
    let mut unsupported_disk = frame(&wpf, t, 1);
    unsupported_disk.facts.independent_disk = Fact::known(DiskFinding::Match);
    unsupported_disk.reads.disk.finding = unsupported_disk.facts.independent_disk;
    assert!(wpf.accept(unsupported_disk, t).is_err());
    winforms.accept(frame(&winforms, t, 1), t).unwrap();
    wpf.accept(frame(&wpf, t, 1), t).unwrap();
    let a = winforms.report(Setup::Empty, true, t).unwrap();
    let b = wpf.report(Setup::Empty, true, t).unwrap();
    assert_eq!(a["source"]["id"], "owned_winforms_fixture");
    assert_eq!(b["source"]["id"], "owned_wpf_fixture");
    assert_eq!(a["compatibility"]["id"], winforms.profile.compatibility());
    assert_eq!(b["compatibility"]["id"], wpf.profile.compatibility());
    assert_eq!(a["source"]["disk_verifier"], DISK_VERIFIER.id);
    assert!(b["source"]["disk_verifier"].is_null());
    // Tampered source cannot be published merely by choosing report metadata.
    wpf.last.as_mut().unwrap().source = compatibility();
    assert!(wpf.report(Setup::Empty, true, t).is_err());
}

#[test]
fn independent_read_receipts_bind_session_generation_and_capture_even_with_same_numbers() {
    let identity = entity();
    let original = Stream::new(identity.clone(), Freshness::default()).unwrap();
    let mut target = Stream::new(identity, Freshness::default()).unwrap();
    let t = original.epoch.max(target.epoch);
    let source = frame(&original, t, 1);
    // Session only differs; every other observable value is identical.
    for channel in 0..4 {
        let mut f = frame(&target, t, 1);
        match channel {
            0 => f.reads.ui = source.reads.ui,
            1 => f.reads.disk = source.reads.disk,
            2 => f.reads = source.reads,
            _ => f.binding = source.binding,
        }
        assert!(target.accept(f, t).is_err(), "channel {channel}");
        assert!(target.last.is_none());
    }
    let fresh = frame(&target, t, 1);
    target.accept(fresh, t).unwrap();
    let next = t + Duration::from_millis(1);
    let mut later = frame(&target, next, 2);
    later.reads.ui = target.last.as_ref().unwrap().reads.ui;
    assert!(target.accept(later, next).is_err());
    assert_eq!(target.last.as_ref().unwrap().sequence, 1);
}

#[test]
fn report_cannot_assess_a_completed_receipt_before_its_final_read() {
    let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
    let t = stream.epoch + Duration::from_millis(1);
    let at = t + Duration::from_millis(10);
    let mut f = frame(&stream, t, 1);
    f.reads.ownership_at = at;
    stream.accept(f, at).unwrap();
    assert!(stream.report(Setup::Empty, true, t).is_err());
    assert!(stream.report(Setup::Empty, true, at).is_ok());
}

#[test]
fn direct_stream_report_cannot_revive_expired_evidence_or_accept_backwards_time() {
    let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
    let t = stream.epoch + Duration::from_millis(1);
    let at = t + Duration::from_millis(20);
    stream.accept(frame(&stream, t, 1), at).unwrap();
    // Acquisition finished earlier, but the result was not yet accepted.
    assert!(stream.report(Setup::Empty, true, t).is_err());
    let fresh = stream.report(Setup::Empty, true, at).unwrap();
    assert_eq!(fresh["facts"]["output_value"]["availability"], "known");
    let late = t + Duration::from_millis(1500);
    let stale = stream.report(Setup::Empty, true, late).unwrap();
    assert_eq!(stale["facts"]["output_value"]["availability"], "stale");
    assert!(stream.report(Setup::Empty, true, at).is_err());
    let early = t + Duration::from_millis(30);
    assert!(stream.accept(frame(&stream, early, 2), early).is_err());
    assert_eq!(stream.last.as_ref().unwrap().sequence, 1);
    let next = late + Duration::from_millis(1);
    stream.accept(frame(&stream, next, 2), next).unwrap();
    assert_eq!(
        stream.report(Setup::Empty, true, next).unwrap()["facts"]["output_value"]["availability"],
        "known"
    );
}

#[test]
fn direct_report_refuses_contradictory_receipt_metadata_before_projection() {
    let mut admitted = Vec::new();
    for case in 0..10 {
        let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
        let t = stream.epoch + Duration::from_millis(10);
        let mut f = frame(&stream, t, 1);
        match case {
            0 => f.reads.verifier.version += 1,
            1 => f.reads.ui.as_mut().unwrap().finding = Fact::known(ValueFinding::Different),
            2 => {
                f.facts.output_element = Fact::Unknown {
                    reason: Reason::ProviderFailure,
                }
            }
            3 => f.reads.ui = None,
            4 => {
                f.facts.independent_disk = Fact::known(DiskFinding::Match);
                f.reads.disk.finding = f.facts.independent_disk;
            }
            5 => f.reads.witness_checks_passed = false,
            6 => f.reads.disk.interval.start = t - Duration::from_millis(1),
            7 => f.reads.disk.finding = Fact::known(DiskFinding::Match),
            8 => {
                let reason = Reason::ProviderFailure;
                f.facts.output_element = Fact::Unknown { reason };
                f.facts.output_value = Fact::Unknown { reason };
                f.reads.ui = None;
            }
            _ => {
                f.facts.owned_process = Fact::Unknown {
                    reason: Reason::ProviderFailure,
                }
            }
        }
        // Keep diagnostic ingestion (reconciliation reports explicit reasons).
        stream.accept(f, t).unwrap();
        if stream.report(Setup::Empty, true, t).is_ok() {
            admitted.push((case, false));
        }
        // Expiration must not erase a raw contradiction.
        if stream
            .report(Setup::Empty, true, t + Duration::from_secs(4))
            .is_ok()
        {
            admitted.push((case, true));
        }
    }
    assert!(
        admitted.is_empty(),
        "contradictory reports admitted: {admitted:?}"
    );
}

#[test]
fn direct_report_keeps_legitimate_failed_and_slow_independent_readbacks() {
    let mut stream = Stream::new(entity(), Freshness::default()).unwrap();
    let t = stream.epoch + Duration::from_millis(1);
    let mut f = frame(&stream, t, 1);
    let reason = Reason::WindowDestroyed;
    f.facts.owned_window = Fact::Unavailable { reason };
    f.facts.output_element = Fact::Unavailable { reason };
    f.facts.output_value = Fact::Unavailable { reason };
    f.reads.ui = None;
    f.reads.witness_checks_passed = false;
    f.facts.owned_artifact = Fact::known(Presence::Present);
    f.facts.independent_disk = Fact::known(DiskFinding::Match);
    f.reads.disk.finding = f.facts.independent_disk;
    let at = t + Duration::from_millis(900);
    f.reads.disk.interval.end = at;
    f.reads.ownership_at = at;
    stream.accept(f, at).unwrap();
    let report = stream.report(Setup::Matching, true, at).unwrap();
    assert_eq!(
        report["facts"]["output_value"]["availability"],
        "unavailable"
    );
    assert_eq!(report["facts"]["independent_disk"]["value"], "match");
}

#[test]
fn report_preserves_provider_failure_and_wpf_presence_only() {
    for profile in [SourceProfile::Winforms, SourceProfile::Wpf] {
        let mut stream = Stream::new_profile(entity(), Freshness::default(), profile).unwrap();
        let t = stream.epoch + Duration::from_millis(1);
        let mut f = frame(&stream, t, 1);
        f.facts.output_value = Fact::Unknown {
            reason: Reason::ProviderFailure,
        };
        f.reads.ui.as_mut().unwrap().finding = f.facts.output_value;
        f.facts.owned_artifact = Fact::known(Presence::Present);
        f.facts.independent_disk = Fact::Unknown {
            reason: Reason::NoIndependentMatch,
        };
        f.reads.disk.finding = f.facts.independent_disk;
        stream.accept(f, t).unwrap();
        let r = stream.report(Setup::Unrecognized, true, t).unwrap();
        assert_eq!(r["facts"]["output_value"]["availability"], "unknown");
        assert_eq!(r["facts"]["output_element"]["availability"], "known");
        assert_eq!(r["facts"]["independent_disk"]["availability"], "unknown");
    }
}
