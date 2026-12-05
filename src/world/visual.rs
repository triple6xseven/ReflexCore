//! Read-only ReflexVision geometry refresh for the owned World State fixture.
use super::{
    elapsed_us, observer, task_integrity, Entity, Fact, FlowLock, Freshness, OwnedFixture,
    Presence, Result, Setup, Stream,
};
use serde::Serialize;
use std::{
    io::{self, Read},
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{COLORREF, HANDLE, HWND, RECT},
    Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW},
    System::{
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        Threading::{GetProcessTimes, CREATE_NO_WINDOW},
    },
    UI::WindowsAndMessaging::{
        GetClientRect, SetLayeredWindowAttributes, SetWindowPos, LWA_ALPHA, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOZORDER,
    },
};

use super::FixtureProcess;

const WAIT: Duration = Duration::from_secs(4);
const MAX_AGE_100NS: i64 = 6_500_000;
const GEOMETRY_RESET: u32 = 6;
const SOURCE_LOST: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct Geometry {
    width: u32,
    height: u32,
}

#[derive(Clone, Copy)]
struct Packet {
    status: u32,
    size: Geometry,
    generation: u64,
    sequence: u64,
    captured: i64,
}

fn packet(reader: &mut impl Read) -> io::Result<Packet> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut header = [0; 40];
    reader.read_exact(&mut header)?;
    if &header[..4] != b"RVF1" {
        return Err(bad());
    }
    let status = u32::from_le_bytes(header[4..8].try_into().unwrap());
    let width = u32::from_le_bytes(header[8..12].try_into().unwrap());
    let height = u32::from_le_bytes(header[12..16].try_into().unwrap());
    let generation = u64::from_le_bytes(header[16..24].try_into().unwrap());
    let sequence = u64::from_le_bytes(header[24..32].try_into().unwrap());
    let captured = i64::from_le_bytes(header[32..40].try_into().unwrap());
    if generation == 0 || status > 7 {
        return Err(bad());
    }
    if status == 0 {
        if width == 0
            || width > 1280
            || height == 0
            || height > 2160
            || sequence == 0
            || captured <= 0
        {
            return Err(bad());
        }
        let bytes = u64::from(width) * u64::from(height) * 4;
        if io::copy(&mut reader.take(bytes), &mut io::sink())? != bytes {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    } else if width != 0 || height != 0 || captured != 0 {
        return Err(bad());
    }
    Ok(Packet {
        status,
        size: Geometry { width, height },
        generation,
        sequence,
        captured,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameState {
    Known(Geometry),
    Unknown,
    Missing,
    Stale,
    Invalid,
}

struct Gate {
    source: Entity,
    generation: u64,
    sequence: u64,
    captured: i64,
    retired: bool,
}

impl Gate {
    fn new(source: Entity) -> Self {
        Self {
            source,
            generation: 0,
            sequence: 0,
            captured: 0,
            retired: false,
        }
    }

    fn observe(&mut self, source: &Entity, owned: bool, value: Packet, now: i64) -> FrameState {
        if self.retired || !owned || source != &self.source || value.status == SOURCE_LOST {
            self.retired = true;
            return FrameState::Missing;
        }
        if value.generation < self.generation || value.sequence < self.sequence {
            return FrameState::Invalid;
        }
        if value.status != 0 {
            self.generation = value.generation;
            self.sequence = value.sequence;
            return FrameState::Unknown;
        }
        if value.sequence <= self.sequence
            || value.captured <= self.captured
            || value.captured > now
        {
            return FrameState::Invalid;
        }
        // Advance the watermark only for a valid observation, including one
        // that is already stale on receipt.
        self.generation = value.generation;
        self.sequence = value.sequence;
        self.captured = value.captured;
        if now - value.captured > MAX_AGE_100NS {
            return FrameState::Stale;
        }
        FrameState::Known(value.size)
    }
}

struct Clock(i64);

impl Clock {
    fn start() -> Result<Self> {
        let mut frequency = 0;
        unsafe { QueryPerformanceFrequency(&mut frequency)? };
        if frequency <= 0 {
            return Err("Performance counter unavailable".into());
        }
        Ok(Self(frequency))
    }

    fn now(&self) -> Result<i64> {
        let mut counter = 0;
        unsafe { QueryPerformanceCounter(&mut counter)? };
        Ok((i128::from(counter) * 10_000_000 / i128::from(self.0)).try_into()?)
    }
}

struct Capture {
    packets: Receiver<io::Result<Packet>>,
    _process: FixtureProcess,
}

impl Capture {
    fn start(fixture: &OwnedFixture) -> Result<Self> {
        let executable = std::env::current_exe()?.with_file_name("reflex-vision-capture.exe");
        let _image = crate::local_files::open_for_readback(&executable)?;
        let mut created = Default::default();
        unsafe {
            GetProcessTimes(
                HANDLE(fixture.process.child.as_raw_handle()),
                &mut created,
                &mut Default::default(),
                &mut Default::default(),
                &mut Default::default(),
            )?;
        }
        let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        let mut child = Command::new(executable)
            .args([
                (fixture.hwnd as usize).to_string(),
                fixture.process.child.id().to_string(),
                ticks.to_string(),
                "20".into(),
                "1280".into(),
            ])
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let job = match crate::uia_actions::session::contain(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        let mut process = FixtureProcess { child, _job: job };
        let mut reader = process.child.stdout.take().ok_or("Missing capture pipe")?;
        let (send, packets) = mpsc::sync_channel(2);
        std::thread::Builder::new()
            .name("world-visual-frames".into())
            .spawn(move || loop {
                let sample = packet(&mut reader);
                let terminal = sample.as_ref().map_or(true, |p| p.status == SOURCE_LOST);
                if send.send(sample).is_err() || terminal {
                    break;
                }
            })?;
        Ok(Self {
            packets,
            _process: process,
        })
    }

    fn next(&self, deadline: Instant) -> Result<Packet> {
        loop {
            task_integrity::check_cancel()?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("No fresh frame from the owned capture".into());
            }
            match self
                .packets
                .recv_timeout(remaining.min(Duration::from_millis(100)))
            {
                Ok(value) => return Ok(value?),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("Capture pipe closed".into())
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
            }
        }
    }
}

fn client_geometry(window: HWND) -> Result<Geometry> {
    let mut rect = RECT::default();
    unsafe { GetClientRect(window, &mut rect)? };
    Ok(Geometry {
        width: (rect.right - rect.left).try_into()?,
        height: (rect.bottom - rect.top).try_into()?,
    })
}

fn fresh(
    fixture: &mut OwnedFixture,
    capture: &Capture,
    gate: &mut Gate,
    clock: &Clock,
    prior: Option<(Geometry, i64)>,
    mut fixture_repaint: impl FnMut() -> Result<()>,
) -> Result<(Packet, i64, u8)> {
    let deadline = Instant::now() + WAIT;
    let mut invalid_samples = 0;
    loop {
        let frame = capture.next(deadline)?;
        let (process, window) = fixture.identity();
        let owned = process == Fact::known(Presence::Present) && window == process;
        let now = clock.now()?;
        match gate.observe(&fixture.entity, owned, frame, now) {
            FrameState::Known(geometry)
                if prior
                    .is_none_or(|(size, after)| size != geometry && after <= frame.captured) =>
            {
                return Ok((frame, now - frame.captured, invalid_samples));
            }
            FrameState::Missing => return Err("The owned capture source closed or changed".into()),
            FrameState::Invalid if invalid_samples == 0 => {
                // Refuse the sample and give the owned fixture one opportunity
                // to produce a fresh observation inside the original deadline.
                invalid_samples += 1;
                fixture_repaint()?;
            }
            FrameState::Invalid => {
                return Err("Repeated invalid ordering or timestamp from capture".into());
            }
            FrameState::Unknown if frame.status == GEOMETRY_RESET => fixture_repaint()?,
            _ => {}
        }
    }
}

pub(super) fn run() -> Result<()> {
    task_integrity::check_cancel()?;
    let _lock = FlowLock::acquire()?;
    let foreground = observer::foreground_window();
    let mut fixture = OwnedFixture::prepare(Setup::Empty, super::new_id())?;
    let mut world = Stream::new(fixture.entity.clone(), Freshness::default())?;
    let clock = Clock::start()?;
    let window = HWND(fixture.hwnd);
    // The test window is already bound to this process and remains nonactivating.
    unsafe { SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)? };
    let capture = Capture::start(&fixture)?;
    let mut gate = Gate::new(world.entity.clone());
    let repaint = || {
        // This is the fixture stimulus. The read-only consumer asks World State
        // for independent evidence only after a fresh sample passes its gate.
        unsafe {
            RedrawWindow(
                Some(window),
                None,
                None,
                RDW_ALLCHILDREN | RDW_ERASE | RDW_INVALIDATE | RDW_UPDATENOW,
            )
            .ok()?;
        }
        Ok(())
    };
    let (initial, initial_age, initial_refused) =
        fresh(&mut fixture, &capture, &mut gate, &clock, None, repaint)?;
    let before = client_geometry(window)?;
    if initial.size != before {
        return Err("Initial frame does not match the client-area witness".into());
    }
    let baseline_sequence = fixture.capture(&mut world)?;
    let changed_at = clock.now()?;
    // The test stimulus changes only the fixture. The visual consumer can only
    // request a read of the existing World State stream.
    unsafe {
        SetWindowPos(
            window,
            None,
            0,
            0,
            620,
            285,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
        )?;
    }
    let (changed, changed_age, changed_refused) = fresh(
        &mut fixture,
        &capture,
        &mut gate,
        &clock,
        Some((initial.size, changed_at)),
        repaint,
    )?;
    let requested = Instant::now();
    let refresh_sequence = fixture.capture(&mut world)?;
    let refresh_us = elapsed_us(requested.elapsed());
    let independent = client_geometry(window)?;
    let (process, current_window) = fixture.identity();
    let present = Fact::known(Presence::Present);
    let readback = world.last.as_ref().is_some_and(|frame| {
        frame.facts.owned_process == present
            && frame.facts.owned_window == present
            && frame.facts.output_value == Fact::known(super::ValueFinding::Expected)
    });
    if independent == before
        || independent != changed.size
        || refresh_sequence != baseline_sequence + 1
        || !readback
        || process != present
        || current_window != present
    {
        return Err("World refresh did not match the independent geometry witness".into());
    }
    let preserved = observer::foreground_window() == foreground;
    let report = world.report(fixture.setup, preserved, Instant::now())?;
    drop(fixture);
    // The helper must retire the original window even if an old frame was queued.
    let deadline = Instant::now() + WAIT;
    loop {
        let terminal = capture.next(deadline)?;
        if terminal.status == SOURCE_LOST {
            if gate.observe(&world.entity, false, terminal, clock.now()?) != FrameState::Missing {
                return Err("Closed window still held a visual observation".into());
            }
            break;
        }
    }
    if !preserved {
        return Err("Foreground changed during this capture trial".into());
    }
    println!(
        "{}",
        serde_json::json!({
            "schema": "reflexcore.world.visual_refresh.v1",
            "source": {"entity":world.entity,"perspective":"owned_desktop_fixture","provenance":"windows_graphics_capture","actor_local":false},
            "before": {"size":before,"generation":initial.generation,"sequence":initial.sequence,"capture_to_consumer_us":initial_age/10},
            "after": {"size":changed.size,"generation":changed.generation,"sequence":changed.sequence,"capture_to_consumer_us":changed_age/10},
            "observation_kind":"sampled_window_geometry", "confidence":"independently_corroborated",
        "independent_geometry_match": true, "source_closed": true, "refresh_count":1,
            "refused_samples":initial_refused + changed_refused,
        "refresh_us":refresh_us,"baseline_world_sequence":baseline_sequence,"world_refresh":report
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_gate_rejects_replayed_stale_and_replaced_frames() {
        let entity = Entity {
            id: "fixture".into(),
            generation: "one".into(),
        };
        let size = Geometry {
            width: 504,
            height: 201,
        };
        let mut frame = Packet {
            status: 0,
            size,
            sequence: 1,
            generation: 2,
            captured: 10,
        };
        let mut gate = Gate::new(entity.clone());
        assert_eq!(
            gate.observe(&entity, true, frame, 10),
            FrameState::Known(size)
        );
        assert_eq!(gate.observe(&entity, true, frame, 11), FrameState::Invalid);
        frame.sequence += 1;
        frame.captured = 20;
        assert_eq!(
            gate.observe(&entity, true, frame, 20 + MAX_AGE_100NS + 1),
            FrameState::Stale
        );
        frame.sequence += 1;
        frame.captured = 30;
        frame.generation += 3;
        assert_eq!(gate.observe(&entity, true, frame, 29), FrameState::Invalid);
        frame.generation -= 3;
        frame.captured = 21;
        assert_eq!(
            gate.observe(&entity, true, frame, 21),
            FrameState::Known(size)
        );
        frame.status = GEOMETRY_RESET;
        frame.generation += 1;
        assert_eq!(gate.observe(&entity, true, frame, 21), FrameState::Unknown);
        frame.status = 0;
        frame.generation -= 1;
        frame.sequence += 1;
        frame.captured = 22;
        assert_eq!(gate.observe(&entity, true, frame, 22), FrameState::Invalid);
        let replacement = Entity {
            generation: "two".into(),
            ..entity.clone()
        };
        assert_eq!(
            gate.observe(&replacement, true, frame, 22),
            FrameState::Missing
        );
        assert_eq!(gate.observe(&entity, true, frame, 22), FrameState::Missing);
        let mut unowned = Gate::new(entity.clone());
        assert_eq!(
            unowned.observe(&entity, false, frame, 22),
            FrameState::Missing
        );
    }

    #[test]
    fn visual_frame_reader_refuses_incomplete_or_invalid_geometry() {
        let mut bytes = vec![0; 40];
        bytes[..4].copy_from_slice(b"RVF1");
        bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
        bytes[12..16].copy_from_slice(&2u32.to_le_bytes());
        bytes[16..24].copy_from_slice(&1u64.to_le_bytes());
        bytes[24..32].copy_from_slice(&1u64.to_le_bytes());
        bytes[32..].copy_from_slice(&1i64.to_le_bytes());
        assert!(packet(&mut &bytes[..]).is_err());
        bytes.extend([0; 8]);
        assert!(packet(&mut &bytes[..]).is_ok());
        bytes[8..12].copy_from_slice(&1290u32.to_le_bytes());
        assert!(packet(&mut &bytes[..]).is_err());
    }
}
