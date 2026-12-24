//! Qualification of an owned WPF window's rendered and native state.
use super::super::{uia_actions, Hwnd, ValueFinding, EXPECTED, WORKER_TIMEOUT_MS};
use super::{
    client_geometry, elapsed_us, fresh, observer, open, repaint_fixture, require_fixture_stimulus,
    require_replacement_refusal, retire, task_integrity, wpf, Capture, Clock, Fact, FlowLock,
    FrameState, Freshness, Gate, OwnedFixture, Packet, Presence, Readback, Result, StatusMark,
    Stream, MAX_AGE_100NS,
};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT},
};

const WAITING: &str = "ReflexCore visual status waiting";

fn label(status: StatusMark) -> &'static str {
    match status {
        StatusMark::Waiting => "waiting",
        StatusMark::Ready => "ready",
    }
}

fn owned_message(
    fixture: &mut OwnedFixture,
    foreground: Hwnd,
    message: u32,
    argument: usize,
) -> Result<usize> {
    require_fixture_stimulus(fixture, foreground)?;
    let mut result = 0;
    let delivered = unsafe {
        SendMessageTimeoutW(
            HWND(fixture.hwnd),
            message,
            WPARAM(argument),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            500,
            Some(&mut result),
        )
    };
    require_fixture_stimulus(fixture, foreground)?;
    if delivered.0 == 0 || result == 0 {
        return Err("The owned WPF fixture could not witness this request".into());
    }
    Ok(result)
}

fn rendered(fixture: &mut OwnedFixture, foreground: Hwnd) -> Result<StatusMark> {
    match owned_message(fixture, foreground, 0x8155, 0)? {
        1 => Ok(StatusMark::Waiting),
        2 => Ok(StatusMark::Ready),
        _ => Err("Invalid owned WPF render witness".into()),
    }
}

fn verified_mismatch(
    native: StatusMark,
    captured: Option<StatusMark>,
    independently_rendered: StatusMark,
) -> Result<bool> {
    if captured != Some(independently_rendered) {
        return Err("WGC and independent WPF rendering did not agree".into());
    }
    Ok(native != independently_rendered)
}

fn require_stale_refusal(
    fixture: &mut OwnedFixture,
    foreground: Hwnd,
    frame: Packet,
    clock: &Clock,
) -> Result<i64> {
    // Use real elapsed QPC time. An empty gate isolates age from replay ordering.
    while clock.now()? - frame.captured <= MAX_AGE_100NS {
        require_fixture_stimulus(fixture, foreground)?;
        std::thread::sleep(Duration::from_millis(25));
    }
    require_fixture_stimulus(fixture, foreground)?;
    let now = clock.now()?;
    let mut gate = Gate::new(fixture.entity.clone());
    if gate.observe(&fixture.entity, true, frame, now) != FrameState::Stale {
        return Err("The aged rendered-state packet was not refused as stale".into());
    }
    Ok((now - frame.captured) / 10)
}

pub(in super::super) fn run(case: &str) -> Result<()> {
    let (argument, logical, expected_mismatch) = match case {
        "obscured-ready" => (1, StatusMark::Ready, true),
        "present-ready" => (2, StatusMark::Ready, false),
        "present-waiting" => (3, StatusMark::Waiting, false),
        _ => return Err("Expected obscured-ready, present-ready or present-waiting".into()),
    };
    let (expected_ui, expected_world) = match logical {
        StatusMark::Waiting => (WAITING, ValueFinding::Different),
        StatusMark::Ready => (EXPECTED, ValueFinding::Expected),
    };
    task_integrity::check_cancel()?;
    let _lock = FlowLock::acquire()?;
    let foreground = observer::foreground_window();
    let mut fixture = open(true, foreground, None, wpf::Mode::Discrepancy)?;
    let mut world = Stream::new_profile(
        fixture.entity.clone(),
        Freshness::default(),
        fixture.profile,
    )?;
    let clock = Clock::start()?;
    let window = HWND(fixture.hwnd);
    let capture = Capture::start(&fixture, true)?;
    let mut gate = Gate::for_world(&world);
    let repaint = || repaint_fixture(window);
    let (before, before_age, before_refused) =
        fresh(&mut fixture, &capture, &mut gate, &clock, |_| true, repaint)?;
    let initial = fixture.capture(&mut world)?;
    if before.marker != Some(StatusMark::Ready)
        || rendered(&mut fixture, foreground)? != StatusMark::Ready
        || client_geometry(window)? != before.size
        || gate
            .current_at_readback(&fixture.entity, before, clock.now()?)
            .is_none()
        || !world
            .last
            .as_ref()
            .is_some_and(|frame| frame.facts.output_value == Fact::known(ValueFinding::Expected))
    {
        return Err("The Ready baseline lacked independent corroboration".into());
    }

    let stimulus_tick = clock.now()?;
    let stimulus = Instant::now();
    if owned_message(&mut fixture, foreground, 0x8154, argument)? != 1 {
        return Err("The owned WPF stimulus was refused".into());
    }
    let hwnd_arg = fixture.hwnd_arg.clone();
    let run = fixture.artifact_run.clone();
    let pid = fixture.process.child.id();
    let (frame, age, refused, pixel_us, paint, paint_us, native_us, sequence) =
        std::thread::scope(|scope| -> Result<_> {
            let native = scope.spawn(|| -> std::result::Result<u64, &'static str> {
                let args = [
                    format!("--hwnd={hwnd_arg}"),
                    "--name=ReflexCore Output".into(),
                    "--action=assert-value".into(),
                    format!("--value={expected_ui}"),
                    format!("--timeout-ms={WORKER_TIMEOUT_MS}"),
                    "--max-nodes=64".into(),
                ];
                let reply = uia_actions::dispatch(&args, &run, 3, Some(pid), false, None)
                    .map_err(|_| "The native UI Automation read could not complete")?;
                if reply["status"] != "assertion_passed" {
                    return Err("The native UI Automation value was not verified");
                }
                Ok(elapsed_us(stimulus.elapsed()))
            });
            let (frame, age, refused) = fresh(
                &mut fixture,
                &capture,
                &mut gate,
                &clock,
                |frame| frame.size == before.size && frame.captured >= stimulus_tick,
                repaint,
            )?;
            let pixel_us = elapsed_us(stimulus.elapsed());
            let paint = rendered(&mut fixture, foreground)?;
            let paint_us = elapsed_us(stimulus.elapsed());
            let sequence = fixture.capture(&mut world)?;
            let native_us = native
                .join()
                .map_err(|_| "The native witness did not complete")??;
            Ok((
                frame, age, refused, pixel_us, paint, paint_us, native_us, sequence,
            ))
        })?;
    let mismatch = verified_mismatch(logical, frame.marker, paint)?;
    let preserved = observer::foreground_window() == foreground;
    if mismatch != expected_mismatch
        || sequence != initial + 1
        || client_geometry(window)? != before.size
        || !world.last.as_ref().is_some_and(|frame| {
            frame.facts.owned_process == Fact::known(Presence::Present)
                && frame.facts.owned_window == Fact::known(Presence::Present)
                && frame.facts.output_value == Fact::known(expected_world)
        })
        || !preserved
    {
        return Err("The observed result did not match the frozen discrepancy case".into());
    }
    let evidence = gate.report(&world, frame, Readback::RenderedMarker(paint), clock.now()?)?;
    let independently_verified_us = elapsed_us(stimulus.elapsed());
    let report = world.report(fixture.setup, preserved, Instant::now())?;
    let stale_age_us = require_stale_refusal(&mut fixture, foreground, frame, &clock)?;
    let original_title = fixture.title.clone();
    drop(fixture);
    retire(&capture, &mut gate, &clock, &world.entity)?;
    drop(capture);
    require_replacement_refusal(
        foreground,
        &original_title,
        &world.entity,
        &mut gate,
        &clock,
    )?;

    println!(
        "{}",
        serde_json::json!({
            "schema": "reflexcore.world.rendered_discrepancy.v1",
            "case": case,
            "source": {"entity":world.entity,"perspective":"owned_desktop_fixture","provenance":"windows_graphics_capture","actor_local":false},
            "baseline": {"logical":"ready","rendered":"ready","generation":before.generation,"sequence":before.sequence,"capture_to_consumer_us":before_age/10},
            "native_only": {"logical":label(logical),"rendered":null,"verified_from_stimulus_us":native_us},
            "combined": {"logical":label(logical),"rendered":label(paint),"discrepancy":mismatch,
                "generation":frame.generation,"sequence":frame.sequence,"capture_to_consumer_us":age/10,
                "pixel_from_stimulus_us":pixel_us,"independent_render_from_stimulus_us":paint_us,
                "verified_from_stimulus_us":independently_verified_us,"independent_render_witness":"wpf_render_target_bitmap"},
            "unchanged_geometry":frame.size, "refresh_count":1,
            "source_closed":true, "replacement_refused":true, "stale_refused":true, "stale_age_us":stale_age_us,
            "refused_samples":before_refused + refused,"frame_evidence":evidence,"world_refresh":report
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_discrepancy_requires_matching_independent_render_evidence() {
        let ready = StatusMark::Ready;
        let waiting = StatusMark::Waiting;
        assert!(verified_mismatch(ready, Some(waiting), waiting).unwrap());
        assert!(!verified_mismatch(waiting, Some(waiting), waiting).unwrap());
        assert!(!verified_mismatch(ready, Some(ready), ready).unwrap());
        assert!(verified_mismatch(ready, Some(waiting), ready).is_err());
        assert!(verified_mismatch(ready, None, waiting).is_err());
    }
}
