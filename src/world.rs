//! Process-local read-only observations of the owned discovery fixture.
use super::{start_fixture_profile, FixtureArtifact, FixtureCleanup, FixtureProcess, FlowLock, DISCOVERY_TITLE};
use crate::{local_files, observer, skill_registry, task_integrity, uia_actions, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    fs::OpenOptions,
    io::{self, Write},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SCHEMA: &str = "reflexcore.world.observation.v1";
const EXPECTED: &str = "ReflexCore discovery fixture v1";
const CONTROL: &str = "ReflexCore world negative control v1";
const UNRECOGNIZED: &str = "ReflexCore unrecognized fixture sample v1";
const WORKER_TIMEOUT_MS: u64 = 650;
// The observation adapter uses the existing UIA dispatch supervisor allowance.
const WORKER_EXIT_ALLOWANCE_MS: u64 = 1_500;
const MAX_REPORT_BYTES: usize = 8192;
type Hwnd = *mut c_void;

#[link(name = "user32")]
unsafe extern "system" {
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn SetPropW(hwnd: Hwnd, name: *const u16, value: *mut c_void) -> i32;
    fn GetPropW(hwnd: Hwnd, name: *const u16) -> *mut c_void;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Reason {
    ProcessExited,
    WindowDestroyed,
    OwnershipLost,
    WindowCensusRefused,
    ElementMissing,
    MultipleElements,
    ProviderTimeout,
    ProviderFailure,
    TraversalBudget,
    ArtifactMissing,
    ArtifactUnreadable,
    NoIndependentMatch,
    Cancelled,
    FreshnessExpired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "availability", rename_all = "snake_case")]
enum Fact<T> {
    Known { value: T },
    Unknown { reason: Reason },
    Unavailable { reason: Reason },
    Ambiguous { reason: Reason },
    Stale { reason: Reason },
}

impl<T: Copy> Fact<T> {
    fn known(value: T) -> Self {
        Self::Known { value }
    }

    fn has_confirmed_observation(&self) -> bool {
        matches!(
            self,
            Self::Known { .. }
                | Self::Unavailable {
                    reason: Reason::ProcessExited
                        | Reason::WindowDestroyed
                        | Reason::ElementMissing
                        | Reason::ArtifactMissing
                }
        )
    }

    fn at(self, age: Duration, ttl_ms: u64) -> Self {
        if self.has_confirmed_observation() && age > Duration::from_millis(ttl_ms) {
            Self::Stale {
                reason: Reason::FreshnessExpired,
            }
        } else {
            self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Presence {
    Present,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ValueFinding {
    Expected,
    Different,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum DiskFinding {
    Match,
    NegativeControl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Setup {
    Empty,
    Matching,
    Mismatching,
    Unrecognized,
    Unreadable,
}

#[derive(Clone, Copy, Serialize)]
struct Freshness {
    process_ms: u64,
    window_ms: u64,
    element_ms: u64,
    value_ms: u64,
    artifact_ms: u64,
}

impl Default for Freshness {
    fn default() -> Self {
        Self {
            process_ms: 800,
            window_ms: 800,
            element_ms: 1600,
            value_ms: 1200,
            artifact_ms: 3000,
        }
    }
}

impl Freshness {
    fn bounded(self) -> bool {
        [
            self.process_ms,
            self.window_ms,
            self.element_ms,
            self.value_ms,
            self.artifact_ms,
        ]
        .into_iter()
        .all(|n| (100..=5000).contains(&n))
    }
}

#[derive(Clone, Copy, Serialize)]
struct Facts {
    owned_process: Fact<Presence>,
    owned_window: Fact<Presence>,
    output_element: Fact<Presence>,
    output_value: Fact<ValueFinding>,
    owned_artifact: Fact<Presence>,
    independent_disk: Fact<DiskFinding>,
}

impl Facts {
    fn at(self, age: Duration, limit: Freshness) -> Self {
        Self {
            owned_process: self.owned_process.at(age, limit.process_ms),
            owned_window: self.owned_window.at(age, limit.window_ms),
            output_element: self.output_element.at(age, limit.element_ms),
            output_value: self.output_value.at(age, limit.value_ms),
            owned_artifact: self.owned_artifact.at(age, limit.artifact_ms),
            independent_disk: self.independent_disk.at(age, limit.artifact_ms),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Entity {
    id: String,
    generation: String,
}

#[derive(Clone, Copy)]
struct ReadInterval {
    start: Instant,
    end: Instant,
}

// A process-local binding, not a signature or execution permission. Each
// producer issues it before acquiring independent reads, and consumers
// validate the original receipt rather than relabelling a reused finding.
#[derive(Clone, Copy, PartialEq, Eq)]
struct CaptureBinding([u8; 32]);

impl CaptureBinding {
    fn issue(source: &str, session: &str, entity: &Entity, sequence: u64, capture: u64) -> Self {
        let mut hash = Sha256::new();
        hash.update(b"reflexcore.world.capture_binding.v1");
        for part in [source, session, &entity.id, &entity.generation] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part.as_bytes());
        }
        hash.update(sequence.to_le_bytes());
        hash.update(capture.to_le_bytes());
        Self(hash.finalize().into())
    }
}

#[derive(Clone, Copy)]
struct Reading<T> {
    binding: CaptureBinding,
    interval: ReadInterval,
    finding: Fact<T>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
struct DiskVerifier {
    id: &'static str,
    version: u32,
    adapter: &'static str,
}

const DISK_VERIFIER: DiskVerifier = DiskVerifier {
    id: "bounded_ordinal_disk_readback_v1",
    version: skill_registry::admission::FIXTURE_DISK_VERIFIER_VERSION,
    adapter: "winforms",
};
const WPF_PRESENCE_ONLY: DiskVerifier = DiskVerifier {
    id: "owned_artifact_presence_only",
    version: 1,
    adapter: "wpf",
};
const UI_ADAPTER: &str = "isolated_windows_uia";

#[derive(Clone, Copy)]
struct SourceReads {
    binding: CaptureBinding,
    ui: Option<Reading<ValueFinding>>,
    disk: Reading<DiskFinding>,
    ownership_at: Instant,
    witness_checks_passed: bool,
    verifier: DiskVerifier,
}

impl SourceReads {
    fn bound_to(&self, binding: CaptureBinding) -> bool {
        self.binding == binding
            && self.disk.binding == binding
            && self.ui.is_none_or(|read| read.binding == binding)
    }

    fn complete_by(&self, now: Instant) -> bool {
        self.ownership_at <= now
            && self.disk.interval.start <= now
            && self.disk.interval.end <= now
            && self.ui.is_none_or(|read| read.interval.start <= now && read.interval.end <= now)
    }
}

#[cfg(test)]
impl SourceReads {
    fn instant(at: Instant, binding: CaptureBinding, facts: Facts) -> Self {
        let interval = ReadInterval { start: at, end: at };
        Self {
            binding,
            ui: Some(Reading {
                binding,
                interval,
                finding: facts.output_value,
            }),
            disk: Reading {
                binding,
                interval,
                finding: facts.independent_disk,
            },
            ownership_at: at,
            witness_checks_passed: true,
            verifier: DISK_VERIFIER,
        }
    }
}

struct Frame {
    binding: CaptureBinding,
    source: &'static str,
    capture: u64,
    session: String,
    entity: Entity,
    sequence: u64,
    capture_start: Instant,
    reads: SourceReads,
    capture_unix_ms: u64,
    facts: Facts,
    capture_us: u64,
}

struct Stream {
    profile: SourceProfile,
    id: String,
    entity: Entity,
    epoch: Instant,
    watermark: Instant,
    last: Option<Frame>,
    freshness: Freshness,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceProfile {
    Winforms,
    Wpf,
}

impl SourceProfile {
    fn identity(self) -> (&'static str, &'static str, &'static str, Option<&'static str>) {
        match self {
            Self::Winforms => (
                "owned_discovery_fixture_only",
                "owned_winforms_fixture",
                "owned_nonactivating_winforms_v1",
                Some(DISK_VERIFIER.id),
            ),
            Self::Wpf => (
                "owned_wpf_fixture_only",
                "owned_wpf_fixture",
                "owned_nonactivating_wpf_v1",
                None,
            ),
        }
    }

    fn compatibility(self) -> &'static str {
        static WINFORMS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        static WPF: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let key = match self {
            Self::Winforms => &WINFORMS,
            Self::Wpf => &WPF,
        };
        key.get_or_init(|| {
            let mut hash = Sha256::new();
            let common = [
                SCHEMA.as_bytes(),
                self.identity().2.as_bytes(),
                std::env::consts::ARCH.as_bytes(),
                include_bytes!("world.rs").as_slice(),
                include_bytes!("observer.rs").as_slice(),
                include_bytes!("flow.rs").as_slice(),
                include_bytes!("local_files.rs").as_slice(),
                include_bytes!("task_integrity.rs").as_slice(),
                include_bytes!("skill_registry/admission.rs").as_slice(),
                include_bytes!("uia_actions.rs").as_slice(),
                include_bytes!("uia_actions/session.rs").as_slice(),
                include_bytes!("skill_registry/saved_text.rs").as_slice(),
            ];
            let specific: &[&[u8]] = match self {
                Self::Winforms => &[include_bytes!("../tools/ReflexCore-Fixture.ps1")],
                Self::Wpf => &[
                    include_bytes!("world/visual.rs"),
                    include_bytes!("world/visual/wpf.rs"),
                    include_bytes!("../tools/ReflexCore-WpfVisualFixture.ps1"),
                ],
            };
            for part in common.into_iter().chain(specific.iter().copied()) {
                let part = skill_registry::admission::normalize_lines(part);
                hash.update((part.len() as u64).to_le_bytes());
                hash.update(&part);
            }
            format!("{:x}", hash.finalize())
        })
    }
}

// The tracking/planning input remains the owned WinForms contract.
fn compatibility() -> &'static str {
    SourceProfile::Winforms.compatibility()
}

fn new_id() -> String {
    format!("{:x}", Sha256::digest(task_integrity::run_id()))
}

fn elapsed_us(duration: Duration) -> u64 {
    duration.as_micros().min(u64::MAX as u128) as u64
}

impl Stream {
    fn new(entity: Entity, freshness: Freshness) -> Result<Self> {
        Self::new_profile(entity, freshness, SourceProfile::Winforms)
    }

    fn new_profile(entity: Entity, freshness: Freshness, profile: SourceProfile) -> Result<Self> {
        if !freshness.bounded() {
            return Err("World observation freshness is outside trusted bounds".into());
        }
        let epoch = Instant::now();
        Ok(Self {
            profile,
            id: new_id(),
            entity,
            epoch,
            watermark: epoch,
            last: None,
            freshness,
        })
    }

    fn binding(&self, sequence: u64, capture: u64) -> CaptureBinding {
        CaptureBinding::issue(
            self.profile.compatibility(),
            &self.id,
            &self.entity,
            sequence,
            capture,
        )
    }

    fn accept(&mut self, frame: Frame, now: Instant) -> Result<()> {
        let next = self.last.as_ref().map_or(1, |prior| prior.sequence + 1);
        if now < self.watermark
            || frame.source != self.profile.compatibility()
            || frame.session != self.id
            || frame.entity != self.entity
            || frame.sequence != next
            || frame.capture_start < self.epoch
            || frame.capture_start > now
            || !frame.reads.complete_by(now)
            || (self.profile == SourceProfile::Wpf
                && (frame.reads.verifier != WPF_PRESENCE_ONLY
                    || matches!(frame.facts.independent_disk, Fact::Known { .. })
                    || matches!(frame.reads.disk.finding, Fact::Known { .. })))
            || self.last.as_ref().is_some_and(|prior| {
                frame.capture_start <= prior.capture_start || frame.capture <= prior.capture
            })
            || now.duration_since(frame.capture_start) > Duration::from_secs(5)
            || frame.binding != self.binding(frame.sequence, frame.capture)
            || !frame.reads.bound_to(frame.binding)
        {
            return Err("World observation is foreign, stale or out of order".into());
        }
        self.last = Some(frame);
        self.watermark = now;
        Ok(())
    }

    fn report(
        &mut self,
        setup: Setup,
        foreground_preserved: bool,
        now: Instant,
    ) -> Result<serde_json::Value> {
        if now < self.watermark {
            return Err("World report clock moved backwards".into());
        }
        // A report is an assessment of this stream, not a way to rewind age.
        // Valid monotonic assessment time advances even if publication fails.
        self.watermark = now;
        let frame = self.last.as_ref().ok_or("No fixture observation")?;
        let (scope, source, profile, disk_verifier) = self.profile.identity();
        let reads = &frame.reads;
        let facts = frame.facts;
        let verifier = match self.profile {
            SourceProfile::Winforms => DISK_VERIFIER,
            SourceProfile::Wpf => WPF_PRESENCE_ONLY,
        };
        // Raw publication must not mislabel diagnostic evidence as the
        // profile's verified facts. Index reconciliation still inspects
        // incompatible receipts and gives their explicit refusal reason.
        let ui_known = matches!(facts.output_element, Fact::Known { .. })
            || matches!(facts.output_value, Fact::Known { .. });
        let owner_known = matches!(facts.owned_process, Fact::Known { .. })
            && matches!(facts.owned_window, Fact::Known { .. });
        if frame.source != self.profile.compatibility()
            || frame.session != self.id
            || frame.entity != self.entity
            || frame.binding != self.binding(frame.sequence, frame.capture)
            || !reads.bound_to(frame.binding)
            || reads.verifier != verifier
            || reads.disk.finding != facts.independent_disk
            || reads.ui.is_some_and(|ui| ui.finding != facts.output_value)
            || (self.profile == SourceProfile::Wpf
                && matches!(facts.independent_disk, Fact::Known { .. }))
            || (matches!(facts.owned_window, Fact::Known { .. }) && !owner_known)
            || (reads.witness_checks_passed && (!owner_known || reads.ui.is_none()))
            || (ui_known && (!owner_known || !reads.witness_checks_passed || reads.ui.is_none()))
            || (matches!(facts.output_value, Fact::Known { .. })
                && !matches!(facts.output_element, Fact::Known { .. }))
            || (matches!(facts.independent_disk, Fact::Known { .. })
                && !matches!(facts.owned_artifact, Fact::Known { .. }))
        {
            return Err("World report source or receipt contradicts observed facts".into());
        }
        // Direct diagnostics permit slow/failed reads, but never reversed
        // or out-of-capture chronology. The tighter reconciliation window
        // remains an independent eligibility rule.
        let disk = reads.disk.interval;
        if !reads.complete_by(now)
            || !(frame.capture_start <= disk.start
                && disk.start <= disk.end
                && disk.end <= reads.ownership_at)
            || reads.ui.is_some_and(|ui| {
                let ui = ui.interval;
                !(frame.capture_start <= ui.start && ui.start <= ui.end && ui.end <= disk.start)
            })
        {
            return Err("World report read intervals are outside capture order".into());
        }
        let age = now
            .checked_duration_since(frame.capture_start)
            .ok_or("World assessment time precedes observation")?;
        Ok(serde_json::json!({
            "schema": SCHEMA,
            "observation_id": format!("{}:{}", self.id, frame.sequence),
            "session": self.id,
            "entity": self.entity,
            "scope": scope,
            "source": {"id":source, "adapter":UI_ADAPTER, "version":1,
                       "disk_verifier":disk_verifier},
            "sequence":frame.sequence,
            "capture_unix_ms":frame.capture_unix_ms,
            "capture_us":frame.capture_us,
            "freshness":{"basis":"process_local_monotonic",
                "capture_offset_us":elapsed_us(frame.capture_start.duration_since(self.epoch)),
                "age_ms":age.as_millis(),"limits":self.freshness},
            "compatibility":{"id":frame.source,"profile":profile,"architecture":std::env::consts::ARCH},
            "provenance":{"fixture_setup":setup,"source_commit":option_env!("REFLEXCORE_SOURCE_COMMIT"),"model_calls":0},
            "facts":frame.facts.at(age,self.freshness),
            "foreground_preserved":foreground_preserved,
        }))
    }
}

struct OwnedFixture {
    profile: SourceProfile,
    process: FixtureProcess,
    hwnd: Hwnd,
    hwnd_arg: String,
    title: String,
    witness: Vec<u16>,
    entity: Entity,
    _exclusive_artifact: Option<std::fs::File>,
    artifact: FixtureArtifact,
    artifact_run: String,
    setup: Setup,
}

impl OwnedFixture {
    fn prepare(setup: Setup, entity_id: String) -> Result<Self> {
        Self::prepare_entity(
            setup,
            Entity {
                id: entity_id,
                generation: new_id(),
            },
        )
    }

    fn prepare_entity(setup: Setup, entity: Entity) -> Result<Self> {
        // Use the same source-pinned fixture as native admission.
        let _script = skill_registry::admission::trusted_fixture()?;
        let temp = local_files::Directory::owned_parent(&std::env::temp_dir())?;
        temp.require_ntfs()?;
        let artifact_run = task_integrity::run_id();
        let mut artifact = FixtureArtifact::new_witnessed(&artifact_run, temp)?;
        let fixture_bytes = match setup {
            Setup::Empty => None,
            Setup::Matching | Setup::Unreadable => Some(EXPECTED),
            Setup::Mismatching => Some(CONTROL),
            Setup::Unrecognized => Some(UNRECOGNIZED),
        };
        if let Some(value) = fixture_bytes {
            use std::os::windows::fs::OpenOptionsExt;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .share_mode(1)
                .open(artifact.path())?;
            artifact.record_source(&file)?;
            file.write_all(value.as_bytes())?;
        }
        artifact.finish_setup()?;
        let exclusive_artifact = if setup == Setup::Unreadable {
            use std::os::windows::fs::OpenOptionsExt;
            Some(
                OpenOptions::new()
                    .read(true)
                    .share_mode(0)
                    .open(artifact.path())?,
            )
        } else {
            None
        };
        // The fixture receives no output path. It cannot write the synthetic artifact.
        let (process, hwnd_arg) = start_fixture_profile(None, true, true)?;
        let mut fixture = Self::bind_window(
            process,
            hwnd_arg,
            DISCOVERY_TITLE,
            entity,
            artifact,
            artifact_run,
            setup,
            SourceProfile::Winforms,
        )?;
        fixture._exclusive_artifact = exclusive_artifact;
        Ok(fixture)
    }

    fn bind_window(
        mut process: FixtureProcess,
        hwnd_arg: String,
        title: &str,
        entity: Entity,
        artifact: FixtureArtifact,
        artifact_run: String,
        setup: Setup,
        profile: SourceProfile,
    ) -> Result<Self> {
        let hwnd = usize::from_str_radix(hwnd_arg.trim_start_matches("0x"), 16)? as Hwnd;
        let witness = format!("ReflexCore.World.{}", entity.generation)
            .encode_utf16()
            .chain(Some(0))
            .collect::<Vec<_>>();
        observer::require_owned_window(title, &hwnd_arg, process.child.id())?;
        if process.child.try_wait()?.is_some()
            || unsafe {
                SetPropW(
                    hwnd,
                    witness.as_ptr(),
                    std::ptr::dangling_mut::<u8>().cast(),
                )
            } == 0
        {
            return Err("Cannot establish the owned fixture generation".into());
        }
        let mut result = Self {
            profile,
            process,
            hwnd,
            hwnd_arg,
            title: title.into(),
            witness,
            entity,
            _exclusive_artifact: None,
            artifact,
            artifact_run,
            setup,
        };
        if !matches!(result.identity().1, Fact::Known { .. }) {
            return Err("Owned fixture changed while establishing its generation".into());
        }
        Ok(result)
    }

    fn identity(&mut self) -> (Fact<Presence>, Fact<Presence>) {
        let (process, window) = match self.process.child.try_wait() {
            Ok(Some(_)) => (
                Fact::Unavailable {
                    reason: Reason::ProcessExited,
                },
                Fact::Unavailable {
                    reason: Reason::ProcessExited,
                },
            ),
            Err(_) => (
                Fact::Unknown {
                    reason: Reason::ProviderFailure,
                },
                Fact::Unknown {
                    reason: Reason::ProviderFailure,
                },
            ),
            Ok(None) => (Fact::known(Presence::Present), self.window_identity()),
        };
        (process, window)
    }

    fn window_identity(&self) -> Fact<Presence> {
        if unsafe { IsWindow(self.hwnd) } == 0 {
            return Fact::Unavailable {
                reason: Reason::WindowDestroyed,
            };
        }
        if observer::window_process(self.hwnd) != self.process.child.id()
            || unsafe { GetPropW(self.hwnd, self.witness.as_ptr()) }
                != std::ptr::dangling_mut::<u8>().cast()
        {
            return Fact::Ambiguous {
                reason: Reason::OwnershipLost,
            };
        }
        if observer::require_owned_window(&self.title, &self.hwnd_arg, self.process.child.id())
            .is_err()
        {
            return Fact::Ambiguous {
                reason: Reason::WindowCensusRefused,
            };
        }
        Fact::known(Presence::Present)
    }

    fn capture(&mut self, stream: &mut Stream) -> Result<u64> {
        let frame = self.observe(stream)?;
        let sequence = frame.sequence;
        stream.accept(frame, Instant::now())?;
        Ok(sequence)
    }

    fn observe(&mut self, stream: &Stream) -> Result<Frame> {
        task_integrity::check_cancel()?;
        if self.entity != stream.entity || self.profile != stream.profile {
            return Err("World fixture generation does not belong to this stream".into());
        }
        use std::sync::atomic::{AtomicU64, Ordering};
        static CAPTURES: AtomicU64 = AtomicU64::new(0);
        let capture = CAPTURES
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |prior| {
                prior.checked_add(1)
            })
            .map_err(|_| "Observation capture counter exhausted")?;
        let start = Instant::now();
        let capture_unix_ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
        let sequence = stream.last.as_ref().map_or(1, |prior| prior.sequence + 1);
        let binding = stream.binding(sequence, capture);
        let (_, mut window) = self.identity();
        let mut ui = blocked_ui(window);
        let mut ui_read = None;
        if matches!(window, Fact::Known { .. }) {
            let args = [
                format!("--hwnd={}", self.hwnd_arg),
                "--name=ReflexCore Output".into(),
                "--action=assert-value".into(),
                format!("--value={EXPECTED}"),
                format!("--timeout-ms={WORKER_TIMEOUT_MS}"),
                "--max-nodes=64".into(),
            ];
            let worker_start = Instant::now();
            let reply = uia_actions::dispatch(
                &args,
                &self.artifact_run,
                sequence as usize,
                Some(self.process.child.id()),
                false,
                None,
            );
            ui_read = Some(ReadInterval {
                start: worker_start,
                end: Instant::now(),
            });
            task_integrity::check_cancel()?;
            (_, window) = self.identity();
            ui = if matches!(window, Fact::Known { .. }) {
                match reply {
                    Ok(reply) => classify_ui(reply["status"].as_str()),
                    Err(_)
                        if worker_start.elapsed()
                            >= Duration::from_millis(WORKER_TIMEOUT_MS + WORKER_EXIT_ALLOWANCE_MS) =>
                    {
                        unknown_ui(Reason::ProviderTimeout)
                    }
                    Err(_) => unknown_ui(Reason::ProviderFailure),
                }
            } else {
                blocked_ui(window)
            };
        }
        let disk_start = Instant::now();
        let (owned_artifact, independent_disk) = self.disk()?;
        let disk = ReadInterval {
            start: disk_start,
            end: Instant::now(),
        };
        let (process, after_disk) = self.identity();
        // UIA ran before disk readback. A lost window at the final ownership
        // check invalidates those UI facts, not the independent disk finding.
        let ui = retained_ui(ui, after_disk);
        task_integrity::check_cancel()?;
        let now = Instant::now();
        let witness_checks_passed = ui_read.is_some()
            && matches!(window, Fact::Known { .. })
            && matches!(after_disk, Fact::Known { .. });
        // The last independent ownership check can fail while reading the
        // artifact. Do not publish the earlier UI classification as a fresh
        // fact for a generation that is no longer witnessed.
        let ui = finalize_ui(after_disk, ui);
        Ok(Frame {
            binding,
            source: stream.profile.compatibility(),
            capture,
            session: stream.id.clone(),
            entity: self.entity.clone(),
            sequence,
            capture_start: start,
            reads: SourceReads {
                binding,
                ui: ui_read.map(|interval| Reading {
                    binding,
                    interval,
                    finding: ui.1,
                }),
                disk: Reading {
                    binding,
                    interval: disk,
                    finding: independent_disk,
                },
                ownership_at: now,
                witness_checks_passed,
                verifier: match self.profile {
                    SourceProfile::Winforms => DISK_VERIFIER,
                    SourceProfile::Wpf => WPF_PRESENCE_ONLY,
                },
            },
            capture_unix_ms,
            facts: Facts {
                owned_process: process,
                owned_window: after_disk,
                output_element: ui.0,
                output_value: ui.1,
                owned_artifact,
                independent_disk,
            },
            capture_us: elapsed_us(now.duration_since(start)),
        })
    }

    fn expected_artifact_identity(&self) -> Option<local_files::FileIdentity> {
        match self.artifact.1 {
            FixtureCleanup::Witnessed { source, .. } => source,
            _ => None,
        }
    }

    fn disk(&self) -> Result<(Fact<Presence>, Fact<DiskFinding>)> {
        let path = self.artifact.path();
        let (_directory, path) = local_files::target(&path)?;
        let _pin = match local_files::open_for_readback(&path) {
            Ok(pin) => pin,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok((
                    Fact::Unavailable {
                        reason: Reason::ArtifactMissing,
                    },
                    Fact::Unavailable {
                        reason: Reason::ArtifactMissing,
                    },
                ));
            }
            Err(_) => {
                return Ok((
                    Fact::Unknown {
                        reason: Reason::ArtifactUnreadable,
                    },
                    Fact::Unknown {
                        reason: Reason::ArtifactUnreadable,
                    },
                ));
            }
        };
        if !self.expected_artifact_identity().is_some_and(|expected| {
            local_files::file_identity(&_pin).is_ok_and(|observed| observed == expected)
        }) {
            return Ok((
                Fact::Unknown { reason: Reason::OwnershipLost },
                Fact::Unknown { reason: Reason::OwnershipLost },
            ));
        }
        // A WPF visual fixture has no qualified saved-text verifier.
        if self.profile == SourceProfile::Wpf {
            return Ok((
                Fact::known(Presence::Present),
                Fact::Unknown { reason: Reason::NoIndependentMatch },
            ));
        }
        let binding = skill_registry::saved_text::bind(
            skill_registry::saved_text::ID,
            1,
            skill_registry::saved_text::Adapter::Winforms,
            true,
        )?;
        let compare = |negative| {
            binding
                .qualification_readback(&self.artifact_run, &self.artifact_run, EXPECTED, negative)
                .is_ok_and(|evidence| {
                    evidence.matches_qualification(&self.artifact_run, negative.is_none())
                })
        };
        let disk = if compare(None) {
            Fact::known(DiskFinding::Match)
        } else if compare(Some(CONTROL)) {
            Fact::known(DiskFinding::NegativeControl)
        } else {
            Fact::Unknown {
                reason: Reason::NoIndependentMatch,
            }
        };
        Ok((Fact::known(Presence::Present), disk))
    }
}

fn unknown_ui(reason: Reason) -> (Fact<Presence>, Fact<ValueFinding>) {
    (Fact::Unknown { reason }, Fact::Unknown { reason })
}

fn retained_ui(
    observed: (Fact<Presence>, Fact<ValueFinding>),
    final_owner: Fact<Presence>,
) -> (Fact<Presence>, Fact<ValueFinding>) {
    if matches!(final_owner, Fact::Known { .. }) { observed } else { blocked_ui(final_owner) }
}

fn blocked_ui(window: Fact<Presence>) -> (Fact<Presence>, Fact<ValueFinding>) {
    match window {
        Fact::Ambiguous { reason } => (Fact::Ambiguous { reason }, Fact::Ambiguous { reason }),
        Fact::Unavailable { reason } => {
            (Fact::Unavailable { reason }, Fact::Unavailable { reason })
        }
        Fact::Unknown { reason } => unknown_ui(reason),
        _ => unknown_ui(Reason::ProviderFailure),
    }
}

fn finalize_ui(
    final_window: Fact<Presence>,
    observed: (Fact<Presence>, Fact<ValueFinding>),
) -> (Fact<Presence>, Fact<ValueFinding>) {
    if matches!(final_window, Fact::Known { .. }) {
        observed
    } else {
        blocked_ui(final_window)
    }
}

fn classify_ui(status: Option<&str>) -> (Fact<Presence>, Fact<ValueFinding>) {
    match status {
        Some("assertion_passed") => (
            Fact::known(Presence::Present),
            Fact::known(ValueFinding::Expected),
        ),
        Some("assertion_failed") => (
            Fact::known(Presence::Present),
            Fact::known(ValueFinding::Different),
        ),
        Some("assertion_error") => (
            Fact::known(Presence::Present),
            Fact::Unknown {
                reason: Reason::ProviderFailure,
            },
        ),
        Some("not_found") => (
            Fact::Unavailable {
                reason: Reason::ElementMissing,
            },
            Fact::Unavailable {
                reason: Reason::ElementMissing,
            },
        ),
        Some("ambiguous") => (
            Fact::Ambiguous {
                reason: Reason::MultipleElements,
            },
            Fact::Ambiguous {
                reason: Reason::MultipleElements,
            },
        ),
        Some("cancelled") => unknown_ui(Reason::Cancelled),
        Some("scan_incomplete") => unknown_ui(Reason::TraversalBudget),
        _ => unknown_ui(Reason::ProviderFailure),
    }
}

pub(crate) fn cognitive(args: &[String]) -> Result<()> {
    tracking::reconcile::planning::route(args)
}

pub(crate) fn run(args: &[String]) -> Result<()> {
    let setup =
        match args
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice()
        {
            ["study-routes"] => return route_study::run(),
            ["review-scan"] => return visual::labels::review_scan(),
            ["read-labels"] => return visual::labels::run(false),
            ["read-counters"] => return visual::labels::run(true),
            ["visual-fixture"] => return visual::run(false),
            ["visual-fixture", "wpf"] => return visual::run(true),
            ["visual-fixture", "wpf-status"] => return visual::run_status(),
            ["visual-fixture", "wpf-discrepancy", case] => {
                return visual::discrepancy::run(case)
            }
            ["track"] => return tracking::run(),
            ["plan", rest @ ..] => return tracking::reconcile::planning::run(rest),
            ["reconcile", rest @ ..] => return tracking::reconcile::run(rest),
            ["observe"] | ["observe", "empty"] => Setup::Empty,
            ["observe", "matching"] => Setup::Matching,
            ["observe", "mismatching"] => Setup::Mismatching,
            _ => return Err(
                "Usage: world study-routes | world review-scan | world read-labels | world read-counters | world visual-fixture [wpf|wpf-status|wpf-discrepancy CASE] | world plan | world track | world reconcile | world observe [empty|matching|mismatching]"
                    .into(),
            ),
        };
    task_integrity::check_cancel()?;
    let _lock = FlowLock::acquire()?;
    let foreground = observer::foreground_window();
    let mut fixture = OwnedFixture::prepare(setup, new_id())?;
    let mut stream = Stream::new(fixture.entity.clone(), Freshness::default())?;
    let mut samples = Vec::new();
    for _ in 0..2 {
        fixture.capture(&mut stream)?;
        samples.push(stream.report(
            fixture.setup,
            observer::foreground_window() == foreground,
            Instant::now(),
        )?);
    }
    let json = serde_json::to_string(&samples)?;
    if json.len() > MAX_REPORT_BYTES {
        return Err("World observation report exceeds its byte limit".into());
    }
    println!("{json}");
    Ok(())
}

#[cfg(test)]
#[path = "world/tests.rs"]
mod tests;

#[path = "world/visual.rs"]
mod visual;

#[path = "world/route_study.rs"]
mod route_study;

#[path = "world/tracking.rs"]
mod tracking;
