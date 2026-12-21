//! Read-only ReflexVision observations and World State fixture readback.
#[path = "visual/labels.rs"]
pub(super) mod labels;
#[path = "visual/spatial.rs"]
mod spatial;
pub(super) use spatial::{valid_field_label, FieldUnit, MAX_FIELDS};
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
    Foundation::{COLORREF, HANDLE, HWND, LPARAM, RECT, WPARAM},
    Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW},
    System::{
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        Threading::{GetProcessTimes, CREATE_NO_WINDOW},
    },
    UI::WindowsAndMessaging::{
        GetClientRect, SendMessageTimeoutW, SetLayeredWindowAttributes, SetWindowPos, LWA_ALPHA,
        SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
    },
};

use super::FixtureProcess;

const WAIT: Duration = Duration::from_secs(4);
const MAX_AGE_100NS: i64 = 6_500_000;

// RVF1 signal codes match the capture helper and the Studio reader. These
// are process-local observations, never a request to operate on a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Signal {
    Live,
    Heartbeat,
    Minimized,
    SourceLost,
    Unsupported,
    AccessDenied,
    GeometryUnavailable,
    DeviceReset,
}

impl Signal {
    fn decode(code: u32) -> io::Result<Self> {
        Ok(match code {
            0 => Self::Live,
            1 => Self::Heartbeat,
            2 => Self::Minimized,
            3 => Self::SourceLost,
            4 => Self::Unsupported,
            5 => Self::AccessDenied,
            6 => Self::GeometryUnavailable,
            7 => Self::DeviceReset,
            _ => return Err(io::ErrorKind::InvalidData.into()),
        })
    }

    fn terminal(self) -> bool {
        matches!(
            self,
            Self::SourceLost | Self::Unsupported | Self::AccessDenied
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct Geometry {
    width: u32,
    height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Packet {
    status: Signal,
    size: Geometry,
    generation: u64,
    sequence: u64,
    // QPC in 100 ns units. received is sampled locally at the RVF1 header.
    captured: i64,
    received: i64,
    marker: Option<StatusMark>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum StatusMark {
    Waiting,
    Ready,
}

fn drain(reader: &mut impl Read, bytes: u64) -> io::Result<()> {
    if io::copy(&mut reader.take(bytes), &mut io::sink())? != bytes {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

fn read_marker(
    reader: &mut impl Read,
    width: u32,
    height: u32,
    bytes: u64,
) -> io::Result<Option<StatusMark>> {
    // The WPF fixture paints its own solid marker over the middle of the
    // selected client area. RVF1 packs BGRA rows. Retain only a small sample.
    let offset = (u64::from(height / 2) * u64::from(width) + u64::from(width / 2 - 2)) * 4;
    drain(reader, offset)?;
    let mut sample = [0; 20];
    reader.read_exact(&mut sample)?;
    drain(reader, bytes - offset - sample.len() as u64)?;
    let matches = |color: [u8; 3]| {
        sample.chunks_exact(4).all(|pixel| {
            pixel[..3]
                .iter()
                .zip(color)
                .all(|(actual, expected)| actual.abs_diff(expected) <= 10)
        })
    };
    Ok(if matches([180, 130, 70]) {
        Some(StatusMark::Waiting)
    } else if matches([34, 139, 34]) {
        Some(StatusMark::Ready)
    } else {
        None
    })
}

fn packet(
    reader: &mut impl Read,
    sample_status: bool,
    receive_time: impl FnOnce() -> io::Result<i64>,
) -> io::Result<Packet> {
    packet_into(reader, sample_status, receive_time, None)
}

// The optional destination receives the very same bounded RVF1 payload.
// Existing fixture readers still drain or sample without allocating a frame.
fn packet_into(
    reader: &mut impl Read,
    sample_status: bool,
    receive_time: impl FnOnce() -> io::Result<i64>,
    destination: Option<&mut Vec<u8>>,
) -> io::Result<Packet> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut header = [0; 40];
    reader.read_exact(&mut header)?;
    if &header[..4] != b"RVF1" {
        return Err(bad());
    }
    // Sample before draining any pixels. A stalled body or a queued read
    // must not make a timestamp from the future appear valid.
    let received = receive_time()?;
    let status = Signal::decode(u32::from_le_bytes(header[4..8].try_into().unwrap()))?;
    let width = u32::from_le_bytes(header[8..12].try_into().unwrap());
    let height = u32::from_le_bytes(header[12..16].try_into().unwrap());
    let generation = u64::from_le_bytes(header[16..24].try_into().unwrap());
    let sequence = u64::from_le_bytes(header[24..32].try_into().unwrap());
    let captured = i64::from_le_bytes(header[32..40].try_into().unwrap());
    if generation == 0 || generation > i64::MAX as u64 || sequence > i64::MAX as u64 {
        return Err(bad());
    }
    let mut marker = None;
    if status == Signal::Live {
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
        if let Some(pixels) = destination {
            pixels.resize(bytes as usize, 0);
            reader.read_exact(pixels)?;
        } else if sample_status && width >= 8 && height >= 8 {
            marker = read_marker(reader, width, height, bytes)?;
        } else {
            drain(reader, bytes)?;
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
        received,
        marker,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameState {
    Known(Geometry),
    Unknown,
    Missing,
    Unavailable,
    Stale,
    Invalid,
}

// A complete read is not yet a current observation. Only the source-bound
// gate can retain one for the independent readback. Neither a heartbeat nor
// a late result can renew its 650 ms lifetime.
#[derive(Clone, Copy)]
struct FrameObservation {
    frame: Packet,
    observed: i64,
    // Same process-local clock as World State's capture_start.
    accepted_at: Instant,
}

struct Gate {
    source: Entity,
    session: Option<String>,
    generation: u64,
    sequence: u64,
    captured: i64,
    geometry: Option<Geometry>,
    current: Option<FrameObservation>,
    layout: Option<spatial::Layout>,
    retired: bool,
}

impl Gate {
    fn new(source: Entity) -> Self {
        Self {
            source,
            session: None,
            generation: 0,
            sequence: 0,
            captured: 0,
            geometry: None,
            current: None,
            layout: None,
            retired: false,
        }
    }

    fn for_world(world: &Stream) -> Self {
        Self {
            session: Some(world.id.clone()),
            ..Self::new(world.entity.clone())
        }
    }

    fn observe(&mut self, source: &Entity, owned: bool, value: Packet, now: i64) -> FrameState {
        self.current = None;
        if self.retired || !owned || source != &self.source || value.status == Signal::SourceLost {
            self.retired = true;
            return FrameState::Missing;
        }
        let same_generation = value.generation == self.generation;
        if value.status != Signal::Live {
            if value.generation < self.generation
                || value.sequence != self.sequence
                || (same_generation && self.geometry.is_some() && value.status != Signal::Heartbeat)
            {
                self.retired = true;
                return FrameState::Invalid;
            }
            if value.status.terminal() {
                self.retired = true;
                return FrameState::Unavailable;
            }
            if !same_generation {
                self.geometry = None;
            }
            self.generation = value.generation;
            return FrameState::Unknown;
        }
        if same_generation && self.geometry.is_some_and(|size| size != value.size) {
            self.retired = true;
            return FrameState::Invalid;
        }
        if value.generation < self.generation
            || value.sequence <= self.sequence
            || value.captured <= self.captured
            || value.captured > value.received
            || value.received > now
        {
            return FrameState::Invalid;
        }
        // A stale but well-formed frame still advances the stream watermark.
        self.generation = value.generation;
        self.sequence = value.sequence;
        self.captured = value.captured;
        self.geometry = Some(value.size);
        if now - value.captured > MAX_AGE_100NS {
            return FrameState::Stale;
        }
        self.current = Some(FrameObservation {
            frame: value,
            observed: now,
            accepted_at: Instant::now(),
        });
        FrameState::Known(value.size)
    }

    fn current_at_readback(
        &self,
        source: &Entity,
        frame: Packet,
        now: i64,
    ) -> Option<FrameObservation> {
        self.current.filter(|seen| {
            source == &self.source
                && seen.frame == frame
                && now >= seen.observed
                && now - frame.captured <= MAX_AGE_100NS
        })
    }
}

#[path = "visual/evidence.rs"]
mod evidence;
use evidence::Readback;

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

pub(super) fn current_capture(captured: i64) -> bool {
    captured > 0
        && Clock::start().and_then(|clock| clock.now()).is_ok_and(|now| {
            captured <= now && now - captured <= MAX_AGE_100NS
        })
}

struct Capture {
    packets: Receiver<io::Result<Packet>>,
    _process: FixtureProcess,
}

impl Capture {
    fn start(fixture: &OwnedFixture, sample_status: bool) -> Result<Self> {
        let header_clock = Clock::start()?;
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
                let sample = packet(&mut reader, sample_status, || {
                    header_clock
                        .now()
                        .map_err(|_| io::Error::other("Capture clock unavailable"))
                });
                let terminal = sample.as_ref().map_or(true, |p| p.status.terminal());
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
    mut select: impl FnMut(&Packet) -> bool,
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
            FrameState::Known(_) if select(&frame) => {
                return Ok((frame, now - frame.captured, invalid_samples));
            }
            FrameState::Missing => return Err("The owned capture source closed or changed".into()),
            FrameState::Unavailable => {
                return Err(match frame.status {
                    Signal::AccessDenied => "Access denied for the owned capture source",
                    _ => "The owned capture source is unsupported",
                }
                .into())
            }
            FrameState::Invalid if gate.retired => {
                return Err("Inconsistent RVF1 status or geometry".into())
            }
            FrameState::Invalid if invalid_samples == 0 => {
                // Refuse the sample and give the owned fixture one opportunity
                // to produce a fresh observation inside the original deadline.
                invalid_samples += 1;
                fixture_repaint()?;
            }
            FrameState::Invalid => {
                return Err("Repeated invalid ordering or timestamp from capture".into());
            }
            FrameState::Unknown if frame.status == Signal::GeometryUnavailable => {
                fixture_repaint()?
            }
            _ => {}
        }
    }
}

#[path = "visual/wpf.rs"]
mod wpf;

#[path = "visual/discrepancy.rs"]
pub(super) mod discrepancy;

fn open(
    use_wpf: bool,
    foreground: super::Hwnd,
    replacement_title: Option<&str>,
    mode: wpf::Mode,
) -> Result<OwnedFixture> {
    if !use_wpf {
        return OwnedFixture::prepare(Setup::Empty, super::new_id());
    }
    let entity = Entity {
        id: super::new_id(),
        generation: super::new_id(),
    };
    let run = task_integrity::run_id();
    let temp = super::local_files::Directory::owned_parent(&std::env::temp_dir())?;
    temp.require_ntfs()?;
    let mut artifact = super::FixtureArtifact::new_witnessed(&run, temp)?;
    artifact.finish_setup()?;
    let title = format!("ReflexCore Visual {run}");
    let title = replacement_title.unwrap_or(&title);
    let (process, hwnd) = wpf::start(title, foreground, mode)?;
    OwnedFixture::bind_window(process, hwnd, title, entity, artifact, run, Setup::Empty)
}

pub(super) fn run(use_wpf: bool) -> Result<()> {
    task_integrity::check_cancel()?;
    let _lock = FlowLock::acquire()?;
    let foreground = observer::foreground_window();
    let mut fixture = open(use_wpf, foreground, None, wpf::Mode::Geometry)?;
    let mut world = Stream::new(fixture.entity.clone(), Freshness::default())?;
    let clock = Clock::start()?;
    let window = HWND(fixture.hwnd);
    // The test window is already bound to this process and remains nonactivating.
    if !use_wpf {
        unsafe { SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)? };
    }
    let capture = Capture::start(&fixture, false)?;
    let mut gate = Gate::for_world(&world);
    let repaint = || repaint_fixture(window);
    let (initial, initial_age, initial_refused) =
        fresh(&mut fixture, &capture, &mut gate, &clock, |_| true, repaint)?;
    let before = client_geometry(window)?;
    if initial.size != before {
        return Err("Initial frame does not match the client-area witness".into());
    }
    let baseline_sequence = fixture.capture(&mut world)?;
    if gate
        .current_at_readback(&fixture.entity, initial, clock.now()?)
        .is_none()
    {
        return Err("Initial geometry expired during verification".into());
    }
    require_fixture_stimulus(&mut fixture, foreground)?;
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
        |frame| frame.size != initial.size && frame.captured >= changed_at,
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
    let evidence = gate.report(
        &world,
        changed,
        Readback::ClientGeometry(independent),
        clock.now()?,
    )?;
    let report = world.report_owned(fixture.setup, preserved, Instant::now(), use_wpf)?;
    let original_title = fixture.title.clone();
    drop(fixture);
    retire(&capture, &mut gate, &clock, &world.entity)?;
    if !preserved {
        return Err("Foreground changed during this capture trial".into());
    }
    drop(capture);
    let replacement_refused = if use_wpf {
        require_replacement_refusal(
            foreground,
            &original_title,
            &world.entity,
            &mut gate,
            &clock,
        )?;
        true
    } else {
        false
    };
    if observer::foreground_window() != foreground {
        return Err("Foreground changed during replacement verification".into());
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
            "replacement_refused": use_wpf.then_some(replacement_refused),
            "refused_samples":initial_refused + changed_refused,
            "refresh_us":refresh_us,"baseline_world_sequence":baseline_sequence,"frame_evidence":evidence,"world_refresh":report
        })
    );
    Ok(())
}

fn require_replacement_refusal(
    foreground: super::Hwnd,
    original_title: &str,
    original_source: &Entity,
    retired: &mut Gate,
    clock: &Clock,
) -> Result<()> {
    let mut replacement = open(true, foreground, Some(original_title), wpf::Mode::Geometry)?;
    let replacement_window = HWND(replacement.hwnd);
    let capture = Capture::start(&replacement, false)?;
    let mut replacement_gate = Gate::new(replacement.entity.clone());
    let (frame, _, _) = fresh(
        &mut replacement,
        &capture,
        &mut replacement_gate,
        clock,
        |_| true,
        || repaint_fixture(replacement_window),
    )?;
    let mut original = Gate::new(original_source.clone());
    let now = clock.now()?;
    if original.observe(&replacement.entity, true, frame, now) != FrameState::Missing
        || retired.observe(&replacement.entity, true, frame, now) != FrameState::Missing
    {
        return Err("Replacement frame was accepted for the original source".into());
    }
    if observer::foreground_window() != foreground {
        return Err("Foreground changed during replacement verification".into());
    }
    Ok(())
}

fn require_fixture_stimulus(fixture: &mut OwnedFixture, foreground: super::Hwnd) -> Result<()> {
    task_integrity::check_cancel()?;
    if observer::foreground_window() != foreground
        || fixture.identity().1 != Fact::known(Presence::Present)
    {
        return Err("The owned fixture or original foreground changed before the stimulus".into());
    }
    Ok(())
}

fn repaint_fixture(window: HWND) -> Result<()> {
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
}

fn retire(capture: &Capture, gate: &mut Gate, clock: &Clock, entity: &Entity) -> Result<()> {
    // A buffered frame cannot equal a terminal notification from the helper.
    let deadline = Instant::now() + WAIT;
    loop {
        let terminal = capture.next(deadline)?;
        if terminal.status == Signal::SourceLost {
            if gate.observe(entity, false, terminal, clock.now()?) != FrameState::Missing {
                return Err("Closed window still held a visual observation".into());
            }
            return Ok(());
        }
    }
}

pub(super) fn run_status() -> Result<()> {
    task_integrity::check_cancel()?;
    let _lock = FlowLock::acquire()?;
    let foreground = observer::foreground_window();
    let mut fixture = open(true, foreground, None, wpf::Mode::Status)?;
    let mut world = Stream::new(fixture.entity.clone(), Freshness::default())?;
    let clock = Clock::start()?;
    let window = HWND(fixture.hwnd);
    let capture = Capture::start(&fixture, true)?;
    let mut gate = Gate::for_world(&world);
    let repaint = || repaint_fixture(window);
    let (waiting, waiting_age, waiting_refused) = fresh(
        &mut fixture,
        &capture,
        &mut gate,
        &clock,
        |frame| frame.marker == Some(StatusMark::Waiting),
        repaint,
    )?;
    let initial = fixture.capture(&mut world)?;
    if !world.last.as_ref().is_some_and(|frame| {
        frame.facts.output_value == Fact::known(super::ValueFinding::Different)
    }) || client_geometry(window)? != waiting.size
        || gate
            .current_at_readback(&fixture.entity, waiting, clock.now()?)
            .is_none()
    {
        return Err("The waiting status was not independently witnessed".into());
    }
    require_fixture_stimulus(&mut fixture, foreground)?;
    let stimulus_qpc = clock.now()?;
    let stimulus = Instant::now();
    let mut response = 0;
    // The stimulus belongs to the test process. No input or planned action is
    // routed from the observation. The acknowledgement alone proves no paint.
    let delivered = unsafe {
        SendMessageTimeoutW(
            window,
            0x8154,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            500,
            Some(&mut response),
        )
    };
    if delivered.0 == 0 || response != 1 {
        return Err("Owned WPF status stimulus was refused".into());
    }

    let hwnd_arg = fixture.hwnd_arg.clone();
    let run = fixture.artifact_run.clone();
    let pid = fixture.process.child.id();
    let (
        frame,
        age,
        rejected,
        visual_us,
        native_us,
        sequence,
        refresh_us,
        verified_from_stimulus_us,
    ) = std::thread::scope(|scope| -> Result<_> {
        // Compare both observations from the same stimulus without delaying
        // either arm for the other. The native arm has only read permissions.
        let native = scope.spawn(|| {
            let args = [
                format!("--hwnd={hwnd_arg}"),
                "--name=ReflexCore Output".into(),
                "--action=assert-value".into(),
                format!("--value={}", super::EXPECTED),
                format!("--timeout-ms={}", super::WORKER_TIMEOUT_MS),
                "--max-nodes=64".into(),
            ];
            let result = super::uia_actions::dispatch(&args, &run, 3, Some(pid), false, None);
            let found = result.is_ok_and(|reply| reply["status"] == "assertion_passed");
            (found, elapsed_us(stimulus.elapsed()))
        });
        let (frame, age, rejected) = fresh(
            &mut fixture,
            &capture,
            &mut gate,
            &clock,
            |frame| {
                frame.marker == Some(StatusMark::Ready)
                    && frame.size == waiting.size
                    && frame.captured >= stimulus_qpc
            },
            repaint,
        )?;
        let visual_us = elapsed_us(stimulus.elapsed());
        let requested = Instant::now();
        let sequence = fixture.capture(&mut world)?;
        let refresh_us = elapsed_us(requested.elapsed());
        let verified_from_stimulus_us = elapsed_us(stimulus.elapsed());
        let (verified, native_us) = native.join().map_err(|_| "Native status witness failed")?;
        if !verified || fixture.identity().1 != Fact::known(Presence::Present) {
            return Err("Native status readback was not verified for the owned window".into());
        }
        Ok((
            frame,
            age,
            rejected,
            visual_us,
            native_us,
            sequence,
            refresh_us,
            verified_from_stimulus_us,
        ))
    })?;
    let preserved = observer::foreground_window() == foreground;
    if sequence != initial + 1
        || client_geometry(window)? != waiting.size
        || !world.last.as_ref().is_some_and(|frame| {
            frame.facts.owned_process == Fact::known(Presence::Present)
                && frame.facts.owned_window == Fact::known(Presence::Present)
                && frame.facts.output_value == Fact::known(super::ValueFinding::Expected)
        })
        || !preserved
    {
        return Err("Pixel-triggered World State refresh was not independently verified".into());
    }
    let evidence = gate.report(
        &world,
        frame,
        Readback::NativeStatus(StatusMark::Ready),
        clock.now()?,
    )?;
    let report = world.report_owned(fixture.setup, preserved, Instant::now(), true)?;
    drop(fixture);
    retire(&capture, &mut gate, &clock, &world.entity)?;
    println!(
        "{}",
        serde_json::json!({
            "schema":"reflexcore.world.visual_status.v1",
            "source":{"entity":world.entity,"perspective":"owned_desktop_fixture","provenance":"windows_graphics_capture","actor_local":false},
            "observation_kind":"sampled_wpf_status_marker", "before":"waiting", "after":"ready",
            "waiting":{"generation":waiting.generation,"sequence":waiting.sequence,"capture_to_consumer_us":waiting_age/10},
            "ready":{"generation":frame.generation,"sequence":frame.sequence,"capture_to_consumer_us":age/10},
            "unchanged_geometry":frame.size, "source_closed":true, "refresh_count":1,
            "native_verified":true, "native_from_stimulus_us":native_us,
            "pixel_from_stimulus_us":visual_us, "capture_to_consumer_us":age/10,
            "pixel_triggered_refresh_us":refresh_us, "pixel_verified_from_stimulus_us":verified_from_stimulus_us,
            "refused_samples":waiting_refused + rejected, "frame_evidence":evidence,"world_refresh":report
        })
    );
    Ok(())
}

#[cfg(test)]
#[path = "visual/rvf1_tests.rs"]
mod rvf1_tests;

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
            status: Signal::Live,
            size,
            sequence: 1,
            generation: 2,
            captured: 10,
            received: 10,
            marker: None,
        };
        let mut gate = Gate::new(entity.clone());
        assert_eq!(
            gate.observe(&entity, true, frame, 10),
            FrameState::Known(size)
        );
        assert_eq!(gate.observe(&entity, true, frame, 11), FrameState::Invalid);
        frame.sequence += 1;
        frame.captured = 20;
        frame.received = 20;
        assert_eq!(
            gate.observe(&entity, true, frame, 20 + MAX_AGE_100NS + 1),
            FrameState::Stale
        );
        frame.sequence += 1;
        frame.captured = 30;
        frame.received = 29;
        frame.generation += 3;
        assert_eq!(gate.observe(&entity, true, frame, 29), FrameState::Invalid);
        frame.generation -= 3;
        frame.captured = 21;
        frame.received = 21;
        assert_eq!(
            gate.observe(&entity, true, frame, 21),
            FrameState::Known(size)
        );
        let reset = Packet {
            status: Signal::GeometryUnavailable,
            size: Geometry {
                width: 0,
                height: 0,
            },
            generation: frame.generation + 1,
            captured: 0,
            ..frame
        };
        assert_eq!(gate.observe(&entity, true, reset, 21), FrameState::Unknown);
        frame.sequence += 1;
        frame.captured = 22;
        frame.received = 22;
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
    fn wpf_marker_samples_only_the_center_and_requires_complete_frames() {
        let header = [
            b"RVF1".as_slice(),
            &0u32.to_le_bytes(),
            &8u32.to_le_bytes(),
            &8u32.to_le_bytes(),
            &1u64.to_le_bytes(),
            &1u64.to_le_bytes(),
            &1i64.to_le_bytes(),
        ]
        .concat();
        let mut frame = header;
        frame.extend([0u8; 8 * 8 * 4]);
        let center = 40 + (8 * 4 + 2) * 4;
        for pixel in frame[center..center + 20].chunks_exact_mut(4) {
            pixel.copy_from_slice(&[34, 139, 34, 255]);
        }
        assert_eq!(
            packet(&mut &frame[..], true, || Ok(1)).unwrap().marker,
            Some(StatusMark::Ready)
        );
        assert_eq!(
            packet(&mut &frame[..], false, || Ok(1)).unwrap().marker,
            None
        );
        frame[center] = 180;
        assert_eq!(
            packet(&mut &frame[..], true, || Ok(1)).unwrap().marker,
            None
        );
        frame.pop();
        assert!(packet(&mut &frame[..], true, || Ok(1)).is_err());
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
        assert!(packet(&mut &bytes[..], false, || Ok(1)).is_err());
        bytes.extend([0; 8]);
        assert!(packet(&mut &bytes[..], false, || Ok(1)).is_ok());
        bytes[8..12].copy_from_slice(&1290u32.to_le_bytes());
        assert!(packet(&mut &bytes[..], false, || Ok(1)).is_err());
    }
}
