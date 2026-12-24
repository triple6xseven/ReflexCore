//! Independent RVF1 bytes. Compare with tasks/vision/Packets.cs.
use super::*;

fn source() -> Entity {
    Entity {
        id: "visual".into(),
        generation: "owned".into(),
    }
}

fn wire(code: u32, generation: u64, sequence: u64, width: u32, time: i64) -> Vec<u8> {
    let height = if width == 0 { 0u32 } else { 8u32 };
    let mut bytes = [
        b"RVF1".as_slice(),
        &code.to_le_bytes(),
        &width.to_le_bytes(),
        &height.to_le_bytes(),
        &generation.to_le_bytes(),
        &sequence.to_le_bytes(),
        &time.to_le_bytes(),
    ]
    .concat();
    bytes.resize(40 + (width * height * 4) as usize, 0);
    bytes
}

fn read(bytes: &[u8]) -> Packet {
    let arrival = i64::from_le_bytes(bytes[32..40].try_into().unwrap()).max(1);
    packet(&mut &bytes[..], true, || Ok(arrival)).unwrap()
}

fn started() -> Gate {
    let mut gate = Gate::new(source());
    let first = read(&wire(0, 1, 1, 8, 10));
    assert!(matches!(
        gate.observe(&source(), true, first, 11),
        FrameState::Known(_)
    ));
    gate
}

#[test]
fn doomed_ocr_frames_do_not_grow_the_pixel_buffer_or_shift_the_next_packet() {
    for arrival in [9, 11 + MAX_AGE_100NS] {
        let next = arrival + 2;
        let mut bytes = wire(0, 1, 1, 1280, 10);
        let boundary = bytes.len();
        bytes.extend(wire(0, 2, 2, 8, next));
        let mut input = std::io::Cursor::new(bytes);
        let mut pixels = vec![0x42; 4];
        let capacity = pixels.capacity();
        let first = packet_into(&mut input, false, || Ok(arrival), Some(&mut pixels)).unwrap();
        assert_eq!(input.position() as usize, boundary);
        assert!(pixels.is_empty());
        assert_eq!(pixels.capacity(), capacity);
        let mut gate = Gate::new(source());
        let expected = if arrival < 10 {
            FrameState::Invalid
        } else {
            FrameState::Stale
        };
        assert_eq!(gate.observe(&source(), true, first, arrival + 1), expected);
        let second = packet_into(&mut input, false, || Ok(next), Some(&mut pixels)).unwrap();
        assert_eq!(
            gate.observe(&source(), true, second, next),
            FrameState::Known(second.size)
        );
        assert_eq!(pixels.len(), 8 * 8 * 4);
    }
    let truncated = wire(0, 1, 1, 8, 10);
    assert!(packet_into(
        &mut &truncated[..41],
        false,
        || Ok(9),
        Some(&mut Vec::new())
    )
    .is_err());
}

#[test]
fn signed_wire_range_matches_studio() {
    for (generation, sequence) in [(1 << 63, 1), (1, 1 << 63)] {
        let input = wire(0, generation, sequence, 8, 10);
        assert!(packet(&mut &input[..], false, || Ok(11)).is_err());
    }
}

#[test]
fn geometry_cannot_change_inside_a_generation_even_after_a_heartbeat() {
    let mut gate = started();
    let hold = read(&wire(1, 1, 1, 0, 0));
    assert_eq!(gate.observe(&source(), true, hold, 12), FrameState::Unknown);
    let resized = read(&wire(0, 1, 2, 9, 13));
    assert_eq!(
        gate.observe(&source(), true, resized, 14),
        FrameState::Invalid
    );
    assert!(gate.retired);
}

#[test]
fn status_cannot_invent_a_sequence_or_reset_live_pixels_in_place() {
    for (code, generation, sequence) in [(1, 1, 2), (6, 1, 1), (7, 1, 1), (2, 1, 1)] {
        let signal = read(&wire(code, generation, sequence, 0, 0));
        assert_eq!(
            started().observe(&source(), true, signal, 13),
            FrameState::Invalid,
            "status {code}"
        );
    }
}

#[test]
fn terminal_capture_never_readmits_later_pixels() {
    for code in [3, 4, 5] {
        let mut gate = started();
        let terminal = read(&wire(code, 2, 1, 0, 0));
        let expected = if code == 3 {
            FrameState::Missing
        } else {
            FrameState::Unavailable
        };
        assert_eq!(gate.observe(&source(), true, terminal, 12), expected);
        let next = read(&wire(0, 3, 2, 8, 13));
        assert_eq!(
            gate.observe(&source(), true, next, 14),
            FrameState::Missing,
            "status {code}"
        );
    }
}

#[test]
fn a_new_generation_can_resume_at_a_new_size_after_reset() {
    let mut gate = started();
    for code in [7, 1] {
        let event = read(&wire(code, 2, 1, 0, 0));
        assert_eq!(
            gate.observe(&source(), true, event, 12),
            FrameState::Unknown
        );
    }
    let resized = read(&wire(0, 2, 2, 9, 13));
    assert_eq!(
        gate.observe(&source(), true, resized, 13 + MAX_AGE_100NS),
        FrameState::Known(resized.size)
    );
}

// Model a writer that sent an impossible timestamp and then took three
// clock units to finish supplying the pixels.
#[test]
fn queued_time_cannot_rehabilitate_a_future_header() {
    let mut gate = started();
    let input = wire(0, 1, 2, 8, 15);
    let at_header = 14;
    let after_drain = at_header + 3;
    let future = packet(&mut &input[..], false, || Ok(at_header)).unwrap();
    assert_eq!(
        gate.observe(&source(), true, future, after_drain),
        FrameState::Invalid
    );
    assert!(gate.current_at_readback(&source(), future, 18).is_none());
    let recovered = read(&wire(0, 1, 3, 8, 19));
    assert!(matches!(
        gate.observe(&source(), true, recovered, 20),
        FrameState::Known(_)
    ));
}

#[test]
fn verification_must_finish_on_the_same_observation_within_its_original_deadline() {
    let gate = started();
    let current = read(&wire(0, 1, 1, 8, 10));
    let other = Entity {
        generation: "replaced".into(),
        ..source()
    };
    assert!(gate.current_at_readback(&other, current, 11).is_none());
    assert!(gate.current_at_readback(&source(), current, 10).is_none());
    let mut wrong = current;
    wrong.marker = Some(StatusMark::Ready);
    assert!(gate.current_at_readback(&source(), wrong, 11).is_none());
    let deadline = 10 + MAX_AGE_100NS;
    assert!(gate
        .current_at_readback(&source(), current, deadline)
        .is_some());
    assert!(gate
        .current_at_readback(&source(), current, deadline + 1)
        .is_none());

    let mut gate = started();
    for code in [1, 2] {
        let signal = read(&wire(code, code as u64, 1, 0, 0));
        assert_eq!(
            gate.observe(&source(), true, signal, 13),
            FrameState::Unknown
        );
        assert!(gate.current_at_readback(&source(), current, 14).is_none());
    }
}

#[test]
fn unknown_signals_and_a_missing_header_clock_are_refused() {
    let bad = wire(8, 1, 0, 0, 0);
    assert!(packet(&mut &bad[..], false, || Ok(1)).is_err());
    let live = wire(0, 1, 1, 8, 1);
    let mut pipe = &live[..];
    assert!(packet(&mut pipe, false, || Err(io::Error::other("clock"))).is_err());
    assert_eq!(pipe.len(), 8 * 8 * 4);
}

#[test]
fn each_readback_must_match_its_own_predicate() {
    let mut sample = read(&wire(0, 1, 1, 8, 1));
    assert!(Readback::ClientGeometry(sample.size).agrees(sample));
    assert!(!Readback::ClientGeometry(Geometry {
        width: 9,
        height: 8
    })
    .agrees(sample));
    assert!(!Readback::NativeStatus(StatusMark::Ready).agrees(sample));
    sample.marker = Some(StatusMark::Waiting);
    assert!(!Readback::NativeStatus(StatusMark::Ready).agrees(sample));
    assert!(Readback::RenderedMarker(StatusMark::Waiting).agrees(sample));
}

#[test]
fn stale_pixels_do_not_release_the_geometry_or_reissue_a_receipt() {
    let mut gate = started();
    let late = read(&wire(0, 1, 2, 8, 12));
    let now = 13 + MAX_AGE_100NS;
    assert_eq!(gate.observe(&source(), true, late, now), FrameState::Stale);
    assert!(gate.current_at_readback(&source(), late, now).is_none());
    let resized = read(&wire(0, 1, 3, 9, now));
    assert_eq!(
        gate.observe(&source(), true, resized, now),
        FrameState::Invalid
    );
}

#[test]
fn receipt_needs_a_later_owned_native_observation_in_the_same_session() {
    use super::super::tests::frame;
    let mut world = Stream::new(source(), Freshness::default()).unwrap();
    let mut gate = Gate::for_world(&world);
    let mut other = Stream::new(source(), Freshness::default()).unwrap();
    let t = world.epoch;
    world.accept(frame(&world, t, 1), t).unwrap();
    let sample = read(&wire(0, 1, 1, 8, 10));
    let geometry = Readback::ClientGeometry(sample.size);
    assert_eq!(
        gate.observe(&source(), true, sample, 11),
        FrameState::Known(sample.size)
    );
    let after = gate.current.unwrap().accepted_at + Duration::from_micros(1);
    gate.current.as_mut().unwrap().accepted_at = after;
    assert!(gate.report(&world, sample, geometry, 12).is_err());
    other.accept(frame(&other, after, 1), after).unwrap();
    assert!(gate.report(&other, sample, geometry, 12).is_err());
    world.accept(frame(&world, after, 2), after).unwrap();
    assert!(gate
        .report(&world, sample, geometry, 11 + MAX_AGE_100NS)
        .is_err());
    let proof = gate.report(&world, sample, geometry, 12).unwrap();
    assert_eq!(proof["session"], world.id);
    assert_eq!(proof["world_sequence"], 2);
    assert_eq!(proof["readback"]["witness"], "client_geometry");
    assert_eq!(proof["stride_bytes"], 32);
    assert_eq!(proof["execution_authority"], false);
    world.last.as_mut().unwrap().facts.owned_window = Fact::Unavailable {
        reason: super::super::Reason::WindowDestroyed,
    };
    assert!(gate.report(&world, sample, geometry, 12).is_err());
}

#[test]
fn native_status_needs_matching_logical_fact_not_just_the_rendered_marker() {
    use super::super::{tests::frame, Reason, SourceProfile, ValueFinding};
    let mut world =
        Stream::new_profile(source(), Freshness::default(), SourceProfile::Wpf).unwrap();
    let mut gate = Gate::for_world(&world);
    let mut sample = read(&wire(0, 1, 1, 8, 10));
    sample.marker = Some(StatusMark::Ready);
    assert_eq!(
        gate.observe(&source(), true, sample, 11),
        FrameState::Known(sample.size)
    );
    let after = gate.current.unwrap().accepted_at + Duration::from_micros(1);
    let mut native = frame(&world, after, 1);
    native.facts.output_value = Fact::known(ValueFinding::Different);
    native.reads.ui.as_mut().unwrap().finding = native.facts.output_value;
    world.accept(native, after).unwrap();
    let logical = Readback::NativeStatus(StatusMark::Ready);
    let rendered = Readback::RenderedMarker(StatusMark::Ready);
    assert!(gate.report(&world, sample, logical, 12).is_err());
    assert!(gate.report(&world, sample, rendered, 12).is_ok());
    let at = after + Duration::from_micros(1);
    let mut unknown = frame(&world, at, 2);
    unknown.facts.output_value = Fact::Unknown {
        reason: Reason::ProviderTimeout,
    };
    unknown.reads.ui.as_mut().unwrap().finding = unknown.facts.output_value;
    world.accept(unknown, at).unwrap();
    assert!(gate.report(&world, sample, logical, 12).is_err());
    let at = at + Duration::from_micros(1);
    world.accept(frame(&world, at, 3), at).unwrap();
    assert!(gate.report(&world, sample, logical, 12).is_ok());
}
