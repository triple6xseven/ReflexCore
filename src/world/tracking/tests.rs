use super::*;
use crate::flow::world::{DiskFinding, SourceReads, ValueFinding};

fn persistent_facts() -> Facts {
    Facts {
        owned_process: Fact::known(Presence::Present),
        owned_window: Fact::known(Presence::Present),
        output_element: Fact::known(Presence::Present),
        output_value: Fact::known(ValueFinding::Expected),
        owned_artifact: Fact::known(Presence::Present),
        independent_disk: Fact::known(DiskFinding::Match),
    }
}

fn frame(index: &Index, slot: usize, sequence: u64, now: Instant, facts: Facts) -> Frame {
    let stream = &index.entries[slot].stream;
    let binding = (stream).binding(sequence, sequence);
    Frame {
        binding,
        source: (stream).profile.compatibility(),
        capture: sequence,
        session: index.session.clone(),
        entity: stream.entity.clone(),
        sequence,
        capture_start: now,
        reads: SourceReads::instant(now, binding, facts),
        capture_unix_ms: 10,
        facts,
        capture_us: 1,
    }
}

fn open(index: &mut Index, existing: Option<usize>, now: Instant) -> usize {
    index.open(existing, now, |_| Ok(())).unwrap().0
}

fn disappeared() -> Facts {
    let ended = Fact::Unavailable {
        reason: Reason::WindowDestroyed,
    };
    Facts {
        owned_window: ended,
        output_element: ended,
        output_value: Fact::Unavailable {
            reason: Reason::WindowDestroyed,
        },
        ..persistent_facts()
    }
}

#[test]
fn tracks_change_loss_recovery_expiry_and_terminal_generation() {
    let base = Instant::now();
    let mut index = Index::new(Freshness::default(), base).unwrap();
    let slot = open(&mut index, None, base);
    let original = index.entries[slot].stream.entity.clone();
    let healthy = persistent_facts();
    let t = |ms| base + Duration::from_millis(ms);
    index
        .ingest(frame(&index, slot, 1, t(1), healthy), t(1))
        .unwrap();

    let modified = Facts {
        output_value: Fact::known(ValueFinding::Different),
        ..healthy
    };
    index
        .ingest(frame(&index, slot, 2, t(20), modified), t(20))
        .unwrap();
    assert_eq!(index.changes.back().unwrap().changed, 1 << 3);
    assert_eq!(index.entries[slot].stream.entity, original);

    let impaired = Facts {
        output_value: Fact::Unknown {
            reason: Reason::ProviderTimeout,
        },
        ..modified
    };
    index
        .ingest(frame(&index, slot, 3, t(100), impaired), t(100))
        .unwrap();
    let current = index.query(slot, t(110)).unwrap();
    assert_eq!(current.state, State::TemporarilyUnobserved);
    assert_eq!(current.facts.unwrap().output_value, impaired.output_value);
    assert!(index.open(Some(slot), t(110), |_| Ok(())).is_err());
    let expired = Fact::Stale {
        reason: Reason::FreshnessExpired,
    };
    assert_eq!(
        index
            .query(slot, t(1300))
            .unwrap()
            .facts
            .unwrap()
            .output_value,
        expired
    );
    assert_eq!(
        index
            .query(slot, t(1300))
            .unwrap()
            .facts
            .unwrap()
            .independent_disk,
        healthy.independent_disk
    );
    assert!(index.query(slot, t(100)).is_err());
    index
        .ingest(frame(&index, slot, 4, t(1400), impaired), t(1400))
        .unwrap();
    assert_eq!(
        index
            .query(slot, t(1400))
            .unwrap()
            .facts
            .unwrap()
            .output_value,
        expired
    );
    let fresh = Facts {
        independent_disk: Fact::known(DiskFinding::NegativeControl),
        ..modified
    };
    index
        .ingest(frame(&index, slot, 5, t(1500), fresh), t(1500))
        .unwrap();
    let current = index.query(slot, t(1500)).unwrap();
    assert_eq!(current.state, State::Present);
    assert_eq!(current.facts.unwrap().output_value, modified.output_value);
    assert_eq!(
        current.facts.unwrap().independent_disk,
        fresh.independent_disk
    );

    index
        .ingest(frame(&index, slot, 6, t(1600), disappeared()), t(1600))
        .unwrap();
    let delayed = frame(&index, slot, 7, t(1601), healthy);
    assert_eq!(
        index.query(slot, t(1600)).unwrap().state,
        State::Disappeared
    );
    assert_eq!(open(&mut index, Some(slot), t(1602)), slot);
    assert!(index.ingest(delayed, t(1603)).is_err());
    let replacement = index.query(slot, t(1604)).unwrap();
    assert_eq!(replacement.entity.id, original.id);
    assert_ne!(replacement.entity.generation, original.generation);
    assert!(replacement.facts.is_none());
    assert_eq!(replacement.generation, 2);
    let kinds: Vec<_> = index.changes().map(|event| event.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Appeared,
            Kind::PropertiesChanged,
            Kind::ObservationLost,
            Kind::PropertiesChanged,
            Kind::ObservationRecovered,
            Kind::Disappeared,
            Kind::Replaced
        ]
    );
}

#[test]
fn rejects_invalid_source_session_clock_and_replayed_frames() {
    let base = Instant::now();
    let mut index = Index::new(Freshness::default(), base).unwrap();
    let slot = open(&mut index, None, base);
    let later = base + Duration::from_millis(1);
    let mut foreign = frame(&index, slot, 1, later, persistent_facts());
    foreign.session = new_id();
    assert!(index.ingest(foreign, later).is_err());
    let mut incompatible = frame(&index, slot, 1, later, persistent_facts());
    incompatible.source = "unsupported";
    assert!(index.ingest(incompatible, later).is_err());
    assert!(index
        .ingest(frame(&index, slot, 2, later, persistent_facts()), later)
        .is_err());
    index
        .ingest(frame(&index, slot, 1, later, persistent_facts()), later)
        .unwrap();
    let next = later + Duration::from_millis(1);
    assert!(index
        .ingest(frame(&index, slot, 1, next, persistent_facts()), next)
        .is_err());
    assert!(index
        .ingest(frame(&index, slot, 2, later, persistent_facts()), next)
        .is_err());
    assert_eq!(index.changes.len(), 1);
}

#[test]
fn capacity_and_history_are_deterministic_and_cancelled_setup_is_atomic() {
    let t = Instant::now();
    let mut index = Index::new(Freshness::default(), t).unwrap();
    let failed = index.open(None, t, |_| -> Result<()> {
        Err(task_integrity::Fault::Cancelled.into())
    });
    assert!(failed.is_err());
    assert!(index.entries.is_empty());
    for i in 0..MAX_ENTITIES {
        let slot = open(&mut index, None, t);
        assert_eq!(slot, i);
        index
            .ingest(frame(&index, slot, 1, t, persistent_facts()), t)
            .unwrap();
    }
    let denied = index.open(None, t, |_| -> Result<()> {
        panic!("must refuse before native setup")
    });
    assert!(denied.is_err());
    for seq in 2..=65 {
        let at = t + Duration::from_micros(seq);
        let mut facts = persistent_facts();
        facts.independent_disk = Fact::known(if seq % 2 == 0 {
            DiskFinding::NegativeControl
        } else {
            DiskFinding::Match
        });
        index.ingest(frame(&index, 0, seq, at, facts), at).unwrap();
    }
    assert_eq!(index.entries.len(), MAX_ENTITIES);
    assert!(index
        .entries
        .iter()
        .all(|entry| entry.state == State::Present));
    assert_eq!(index.changes.len(), MAX_CHANGES);
    assert_eq!(index.changes.front().unwrap().sequence, Some(34));
    assert_eq!(index.changes.back().unwrap().sequence, Some(65));
}

#[test]
#[ignore = "requires an unlocked Windows desktop"]
fn live_ambiguity_does_not_retire_generation() {
    let _lock = FlowLock::acquire().unwrap();
    let foreground = observer::foreground_window();
    let mut index = Index::new(Freshness::default(), Instant::now()).unwrap();
    let (slot, mut fixture) = index
        .open(None, Instant::now(), |entity| {
            OwnedFixture::prepare_entity(Setup::Empty, entity)
        })
        .unwrap();
    let foreign = crate::flow::world::tests::same_title_fixture();
    let ambiguous = fixture.observe(&index.entries[slot].stream).unwrap();
    index.ingest(ambiguous, Instant::now()).unwrap();
    let current = index.query(slot, Instant::now()).unwrap();
    assert_eq!(current.state, State::TemporarilyUnobserved);
    assert_eq!(current.latest_blockage, Some(Reason::WindowCensusRefused));
    drop(foreign);
    assert!(matches!(fixture.identity().1, Fact::Known { .. }));
    tear_down(&mut fixture).unwrap();
    let ended = fixture.observe(&index.entries[slot].stream).unwrap();
    index.ingest(ended, Instant::now()).unwrap();
    assert_eq!(
        index.query(slot, Instant::now()).unwrap().state,
        State::Disappeared
    );
    assert_eq!(foreground, observer::foreground_window());
}

#[test]
#[ignore = "measures optimized synthetic index work without acquisition or serialization"]
fn benchmark_bounded_index() {
    use std::mem::size_of;
    const UPDATES: u64 = 4096;
    fn reserved(index: &Index) -> usize {
        size_of::<Index>()
            + index.entries.capacity() * size_of::<Entry>()
            + index.changes.capacity() * size_of::<Change>()
            + index.session.capacity()
            + index
                .entries
                .iter()
                .map(|entry| {
                    let stream = &entry.stream;
                    let frame = stream.last.as_ref().unwrap();
                    stream.id.capacity()
                        + stream.entity.id.capacity()
                        + stream.entity.generation.capacity()
                        + frame.session.capacity()
                        + frame.entity.id.capacity()
                        + frame.entity.generation.capacity()
                })
                .sum::<usize>()
    }
    for count in [1, 4, 16] {
        let base = Instant::now();
        let mut index = Index::new(Freshness::default(), base).unwrap();
        for _ in 0..count {
            open(&mut index, None, base);
        }
        let mut seq = [0; MAX_ENTITIES];
        let mut update_ns = Vec::new();
        let mut query_ns = Vec::new();
        for iteration in 0..UPDATES {
            let slot = iteration as usize % count;
            let now = base + Duration::from_micros(iteration);
            seq[slot] += 1;
            let mut facts = persistent_facts();
            if seq[slot] % 2 == 0 {
                facts.independent_disk = Fact::known(DiskFinding::NegativeControl);
            }
            let sample = frame(&index, slot, seq[slot], now, facts);
            let start = Instant::now();
            index.ingest(sample, now).unwrap();
            update_ns.push(start.elapsed().as_nanos());
            let start = Instant::now();
            std::hint::black_box(index.query(slot, now).unwrap());
            query_ns.push(start.elapsed().as_nanos());
        }
        update_ns.sort_unstable();
        query_ns.sort_unstable();
        let sample_bytes = serde_json::to_vec(&index.changes().next().unwrap())
            .unwrap()
            .len();
        let view_bytes = serde_json::to_vec(&(Entities(&index, index.watermark), History(&index)))
            .unwrap()
            .len();
        println!(
            "{}",
            serde_json::json!({
                "entities":count, "samples":UPDATES, "update_p50_ns":update_ns[2048],
                "update_p95_ns":update_ns[3891], "query_p50_ns":query_ns[2048],
                "query_p95_ns":query_ns[3891], "retained_reserved_bytes":reserved(&index),
                "change_bytes":sample_bytes, "entity_history_json_bytes":view_bytes,
            })
        );
    }
}

#[test]
fn independent_disk_blockage_survives_expiry_without_changing_ui_lifecycle() {
    let base = Instant::now();
    let t = |ms| base + Duration::from_millis(ms);
    let mut index = Index::new(
        Freshness {
            artifact_ms: 100,
            ..Freshness::default()
        },
        base,
    )
    .unwrap();
    let slot = open(&mut index, None, base);
    let healthy = persistent_facts();
    index
        .ingest(frame(&index, slot, 1, t(1), healthy), t(1))
        .unwrap();
    let unreadable = Facts {
        owned_artifact: Fact::Unknown {
            reason: Reason::ArtifactUnreadable,
        },
        independent_disk: Fact::Unknown {
            reason: Reason::ArtifactUnreadable,
        },
        ..healthy
    };
    index
        .ingest(frame(&index, slot, 2, t(102), unreadable), t(102))
        .unwrap();
    let current = index.query(slot, t(102)).unwrap();
    assert_eq!(current.state, State::Present);
    assert_eq!(current.latest_blockage, None);
    assert_eq!(
        current.latest_disk_blockage,
        Some(Reason::ArtifactUnreadable)
    );
    assert_eq!(
        current.facts.unwrap().independent_disk,
        Fact::Stale {
            reason: Reason::FreshnessExpired
        }
    );
    let missing = Facts {
        owned_artifact: Fact::Unavailable {
            reason: Reason::ArtifactMissing,
        },
        independent_disk: Fact::Unavailable {
            reason: Reason::ArtifactMissing,
        },
        ..healthy
    };
    index
        .ingest(frame(&index, slot, 3, t(103), missing), t(103))
        .unwrap();
    let current = index.query(slot, t(103)).unwrap();
    assert_eq!(current.latest_disk_blockage, None);
    assert!(serde_json::to_value(current)
        .unwrap()
        .get("latest_disk_blockage")
        .is_none());
}
