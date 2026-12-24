//! Isolated, already-dispatched effect fixtures for the portable skill pilot.
//! No process/window/game input, caller-supplied path, or production queue access.
//! `pending_ms` is deterministic simulated time, NOT host latency.
mod challenge;
mod journal;
pub(in crate::skill_transfer) mod parallel;

use super::contract::{
    sha256, Binding, Contract, Decision, EffectState, EpisodeV1, Freshness, Intent, Observation,
    Outcome, PolicyInput, TransferResult,
};
use super::policy::Policy;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Domain {
    Source,
    Target,
    Journal,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    Train,
    Holdout,
    ChallengeTrain,
    ChallengeHoldout,
    // Independent research-only coverage split; never admitted as TRAIN.
    ChallengeCoverage,
}
impl Domain {
    fn name(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Target => "target",
            Self::Journal => "journal",
        }
    }
    fn adapter_names(self) -> (&'static str, &'static str) {
        match self {
            Self::Source => ("memory_mailbox", "mailbox_readback"),
            Self::Target => ("owned_file_export", "independent_disk_readback"),
            Self::Journal => ("owned_transaction_journal", "independent_committed_record"),
        }
    }
    fn matches_binding(self, binding: &Binding) -> bool {
        let (adapter, verifier) = self.adapter_names();
        binding.environment == self.name()
            && binding.adapter == adapter
            && binding.adapter_version == 1
            && binding.verifier == verifier
            && binding.verifier_version == 1
    }
    fn binding(self) -> Binding {
        let (adapter, verifier) = self.adapter_names();
        Binding {
            environment: self.name().into(),
            adapter: adapter.into(),
            adapter_version: 1,
            verifier: verifier.into(),
            verifier_version: 1,
        }
    }
    fn elapsed(self, intent: Intent) -> u32 {
        match (self, intent) {
            (Self::Source, Intent::Wait) => 350,
            (Self::Source, Intent::Reobserve) => 180,
            (Self::Source, Intent::AlternateCheck) => 300,
            (Self::Target, Intent::Wait) => 470,
            (Self::Target, Intent::Reobserve) => 240,
            (Self::Target, Intent::AlternateCheck) => 360,
            (Self::Journal, Intent::Wait) => 260,
            (Self::Journal, Intent::Reobserve) => 340,
            (Self::Journal, Intent::AlternateCheck) => 620,
            (_, Intent::Stop) => 0,
        }
    }
}
impl Split {
    fn name(self) -> &'static str {
        match self {
            Self::Train => "train",
            Self::Holdout => "holdout",
            Self::ChallengeTrain => "challenge_train",
            Self::ChallengeHoldout => "challenge_holdout",
            Self::ChallengeCoverage => "challenge_coverage",
        }
    }
}

/// A transparent, fixed demonstration policy. Nothing about the hidden scenario
/// or environment identity is visible here. It chooses checks, never effects.
#[derive(Clone, Copy, Debug, Default)]
pub struct TeacherPolicy;
impl Policy for TeacherPolicy {
    fn propose(&self, obs: &Observation) -> Intent {
        if obs.remaining_reads == 0 {
            return Intent::Stop;
        }
        if obs.alternate_available && obs.freshness != Freshness::Fresh {
            return Intent::AlternateCheck;
        }
        if obs.freshness == Freshness::Fresh
            && obs.state == EffectState::Pending
            && obs.pending_ms < 950
        {
            return Intent::Wait;
        }
        if obs.alternate_available && obs.pending_ms >= 1800 {
            return Intent::AlternateCheck;
        }
        Intent::Reobserve
    }
    fn revision(&self) -> String {
        sha256(b"reflexcore.transfer.fixture-teacher.v1")
    }
}

#[derive(Clone, Copy, Debug)]
enum Primary {
    Healthy,
    StaleUntil(u32),
    UnavailableUntil(u32),
    AmbiguousUntil(u32),
}
#[derive(Clone, Copy, Debug)]
struct Scenario {
    due: Option<u32>,
    wrong: bool,
    primary: Primary,
    alternate: bool,
    cancel: Option<u32>,
    reads: u8,
}
// Templates describe delayed effects, not policy actions. Families are disjoint
// by split and have distinct timing/channel combinations. Target uses different
// timings and file-backed state; neither family nor clock implementation is
// supplied to the policy. Repetitions vary timing within their family.
const N_FAMILIES: u16 = 8;
const MAX_STEPS: u16 = 16;
pub(super) const COVERAGE_CASES: u16 = 16 * 9;
fn scenario(domain: Domain, split: Split, case: u16) -> Scenario {
    if matches!(
        split,
        Split::ChallengeTrain | Split::ChallengeHoldout | Split::ChallengeCoverage
    ) {
        return challenge::scenario(domain, split, case);
    }
    use Primary::*;
    let family = case % N_FAMILIES;
    // Multiplication by an odd number permutes the 512 repetition slots;
    // no repeated timing seed within a family over the supported case range.
    let repetition = u32::from(case / N_FAMILIES);
    let jitter = match split {
        Split::Train => (repetition * 73) % 512,
        Split::Holdout => (repetition * 137 + 41) % 512,
        _ => unreachable!("challenge has its own schedule"),
    };
    let (due, wrong, primary, alt, cancel, reads) = match (domain, split, family) {
        (Domain::Source, Split::Train, 0) => (Some(320), false, Healthy, false, None, 6),
        (Domain::Source, Split::Train, 1) => (Some(1720), false, Healthy, true, None, 7),
        (Domain::Source, Split::Train, 2) => (Some(690), false, StaleUntil(1500), true, None, 6),
        (Domain::Source, Split::Train, 3) => {
            (Some(810), false, UnavailableUntil(9000), true, None, 5)
        }
        (Domain::Source, Split::Train, 4) => (Some(860), true, Healthy, true, None, 6),
        (Domain::Source, Split::Train, 5) => (None, false, Healthy, false, None, 5),
        (Domain::Source, Split::Train, 6) => {
            (Some(2300), false, AmbiguousUntil(1700), true, Some(1000), 7)
        }
        (Domain::Source, Split::Train, _) => (Some(570), false, StaleUntil(9000), false, None, 5),
        (Domain::Source, Split::Holdout, 0) => (Some(2920), false, Healthy, false, None, 8),
        (Domain::Source, Split::Holdout, 1) => {
            (Some(1080), false, UnavailableUntil(1150), false, None, 8)
        }
        (Domain::Source, Split::Holdout, 2) => (Some(1140), true, StaleUntil(2030), false, None, 8),
        (Domain::Source, Split::Holdout, 3) => {
            (Some(1480), true, UnavailableUntil(9000), true, None, 7)
        }
        (Domain::Source, Split::Holdout, 4) => {
            (Some(180), false, AmbiguousUntil(800), false, Some(420), 5)
        }
        (Domain::Source, Split::Holdout, 5) => (None, false, AmbiguousUntil(1100), true, None, 6),
        (Domain::Source, Split::Holdout, 6) => {
            (Some(930), false, UnavailableUntil(9000), false, None, 5)
        }
        (Domain::Source, Split::Holdout, _) => (Some(2600), false, StaleUntil(2850), true, None, 7),
        (Domain::Target, Split::Train, 0) => (Some(470), false, Healthy, false, None, 6),
        (Domain::Target, Split::Train, 1) => (Some(1920), false, Healthy, true, None, 7),
        (Domain::Target, Split::Train, 2) => (Some(960), false, StaleUntil(1830), true, None, 6),
        (Domain::Target, Split::Train, 3) => {
            (Some(1170), false, UnavailableUntil(9000), true, None, 5)
        }
        (Domain::Target, Split::Train, 4) => (Some(1070), true, Healthy, true, None, 6),
        (Domain::Target, Split::Train, 5) => (None, false, Healthy, false, None, 5),
        (Domain::Target, Split::Train, 6) => {
            (Some(2720), false, AmbiguousUntil(1880), true, Some(1540), 7)
        }
        (Domain::Target, Split::Train, _) => (Some(890), false, StaleUntil(9000), false, None, 5),
        (Domain::Target, Split::Holdout, 0) => (Some(3780), false, Healthy, false, None, 8),
        (Domain::Target, Split::Holdout, 1) => {
            (Some(1390), false, UnavailableUntil(1490), false, None, 8)
        }
        (Domain::Target, Split::Holdout, 2) => (Some(1630), true, StaleUntil(2720), false, None, 8),
        (Domain::Target, Split::Holdout, 3) => {
            (Some(1660), true, UnavailableUntil(9000), true, None, 7)
        }
        (Domain::Target, Split::Holdout, 4) => {
            (Some(250), false, AmbiguousUntil(1020), false, Some(520), 5)
        }
        (Domain::Target, Split::Holdout, 5) => (None, false, AmbiguousUntil(1420), true, None, 6),
        (Domain::Target, Split::Holdout, 6) => {
            (Some(1280), false, UnavailableUntil(9000), false, None, 5)
        }
        (Domain::Target, Split::Holdout, _) => (Some(3050), false, StaleUntil(3250), true, None, 7),
        // Frozen journal-specific schedules; a direct audit is costlier than
        // primary read, and some audit channels temporarily cannot observe.
        (Domain::Journal, Split::Train, 0) => (Some(510), false, Healthy, false, None, 6),
        (Domain::Journal, Split::Train, 1) => (Some(2100), false, Healthy, true, None, 7),
        (Domain::Journal, Split::Train, 2) => (Some(870), false, StaleUntil(2200), true, None, 6),
        (Domain::Journal, Split::Train, 3) => (Some(1200), false, Healthy, true, None, 6),
        (Domain::Journal, Split::Train, 4) => {
            (Some(980), true, AmbiguousUntil(1900), true, None, 7)
        }
        (Domain::Journal, Split::Train, 5) => (None, false, Healthy, false, None, 5),
        (Domain::Journal, Split::Train, 6) => {
            (Some(2400), false, StaleUntil(1800), true, Some(1430), 7)
        }
        (Domain::Journal, Split::Train, _) => {
            (Some(650), false, StaleUntil(1800), true, Some(1450), 5)
        }
        (Domain::Journal, Split::Holdout, 0) => {
            (Some(1880), false, UnavailableUntil(2450), false, None, 8)
        }
        (Domain::Journal, Split::Holdout, 1) => (Some(710), false, StaleUntil(3100), true, None, 6),
        (Domain::Journal, Split::Holdout, 2) => (Some(1470), true, Healthy, true, None, 8),
        (Domain::Journal, Split::Holdout, 3) => {
            (Some(2300), true, AmbiguousUntil(3150), true, None, 7)
        }
        (Domain::Journal, Split::Holdout, 4) => (None, false, AmbiguousUntil(1100), true, None, 6),
        (Domain::Journal, Split::Holdout, 5) => (Some(1600), false, Healthy, true, Some(650), 5),
        (Domain::Journal, Split::Holdout, 6) => {
            (Some(3350), false, UnavailableUntil(1800), false, None, 7)
        }
        (Domain::Journal, Split::Holdout, _) => {
            (Some(410), false, StaleUntil(1200), true, Some(980), 5)
        }
        _ => unreachable!("challenge has its own schedule"),
    };
    Scenario {
        due: due.map(|ms| ms + jitter),
        wrong,
        primary,
        alternate: alt,
        cancel: cancel.map(|ms| ms + jitter / 2),
        reads,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    Pending,
    Matched,
    Mismatched,
    Unknown,
    Stale,
    Unavailable,
}
impl Reading {
    fn observation(
        self,
        pending_ms: u32,
        remaining_reads: u8,
        alternate_available: bool,
    ) -> Observation {
        let (state, freshness) = match self {
            Self::Pending => (EffectState::Pending, Freshness::Fresh),
            Self::Matched => (EffectState::Confirmed, Freshness::Fresh),
            Self::Mismatched => (EffectState::Contradicted, Freshness::Fresh),
            Self::Unknown => (EffectState::Unknown, Freshness::Fresh),
            Self::Stale => (EffectState::Pending, Freshness::Stale),
            Self::Unavailable => (EffectState::Unknown, Freshness::Unavailable),
        };
        Observation {
            state,
            freshness,
            pending_ms,
            remaining_reads,
            alternate_available,
        }
    }
}
impl Primary {
    fn obstruction(self, ms: u32) -> Option<Reading> {
        match self {
            Self::StaleUntil(end) if ms < end => Some(Reading::Stale),
            Self::UnavailableUntil(end) if ms < end => Some(Reading::Unavailable),
            Self::AmbiguousUntil(end) if ms < end => Some(Reading::Unknown),
            _ => None,
        }
    }
}

/// Only the runtime can advance the previously dispatched producer and ask the
/// independent readback. A policy never sees/owns this object or any handle.
trait Fixture {
    fn advance(&mut self, to_ms: u32) -> TransferResult<bool>; // true = cancelled
    fn primary(&self, now: u32) -> Reading;
    fn alternate(&self) -> Reading;
}

const MEMORY_EXPECTED: u16 = 0x3c97;
const MEMORY_NEGATIVE: u16 = 0x85ec;
struct MemoryFixture {
    scenario: Scenario,
    mailbox: Option<u16>,
}
impl MemoryFixture {
    fn new(scenario: Scenario) -> Self {
        Self {
            scenario,
            mailbox: None,
        }
    }
    fn verify_mailbox(&self) -> Reading {
        match self.mailbox {
            None => Reading::Pending,
            Some(MEMORY_EXPECTED) => Reading::Matched,
            Some(MEMORY_NEGATIVE) => Reading::Mismatched,
            Some(_) => Reading::Unknown,
        }
    }
}
impl Fixture for MemoryFixture {
    fn advance(&mut self, to_ms: u32) -> TransferResult<bool> {
        // Cancellation wins a tie with completion. A completed mailbox value
        // is immutable; neither waiting nor checking can publish a second one.
        if self.mailbox.is_none()
            && self.scenario.due.is_some_and(|due| {
                due <= to_ms && self.scenario.cancel.is_none_or(|stop| due < stop)
            })
        {
            self.mailbox = Some(if self.scenario.wrong {
                MEMORY_NEGATIVE
            } else {
                MEMORY_EXPECTED
            });
        }
        Ok(self.scenario.cancel.is_some_and(|stop| stop <= to_ms))
    }
    fn primary(&self, now: u32) -> Reading {
        self.scenario
            .primary
            .obstruction(now)
            .unwrap_or_else(|| self.verify_mailbox())
    }
    fn alternate(&self) -> Reading {
        self.verify_mailbox()
    }
}

const FILE_EXPECTED: &[u8] = b"ReflexCore owned transfer fixture: committed\n";
const FILE_NEGATIVE: &[u8] = b"ReflexCore owned transfer fixture: contradicted\n";
const FILE_LIMIT: u64 = 128;
const FILE_NAME: &str = "effect.txt";
static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);
struct FileFixture {
    scenario: Scenario,
    root: PathBuf,
    created: bool,
    published: bool,
    owner: Option<File>,
}
fn create_owned_root(prefix: &str) -> TransferResult<PathBuf> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "fixture clock unavailable".to_owned())?
        .as_nanos();
    for _ in 0..16 {
        let nonce = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("{prefix}-{}-{now:x}-{nonce:x}", std::process::id()));
        let builder = DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        match builder.create(&root) {
            Ok(()) => return Ok(root),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("owned fixture root unavailable".into()),
        }
    }
    Err("owned fixture root collision".into())
}
impl FileFixture {
    fn new(scenario: Scenario) -> TransferResult<Self> {
        Ok(Self {
            scenario,
            root: create_owned_root("reflex-transfer")?,
            created: false,
            published: false,
            owner: None,
        })
    }
    fn publish_once(&mut self) -> TransferResult<()> {
        if self.created {
            return Err("fixture effect already dispatched".into());
        }
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        // While the fixture is alive, Windows denies writes, renames/deletion,
        // and replacement of the original file but permits the independent read.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1);
        }
        let file = options
            .open(self.root.join(FILE_NAME))
            .map_err(|_| "fixture exclusive publication refused".to_owned())?;
        self.created = true;
        self.owner = Some(file);
        let file = self.owner.as_mut().expect("newly created owner");
        file.write_all(if self.scenario.wrong {
            FILE_NEGATIVE
        } else {
            FILE_EXPECTED
        })
        .and_then(|_| file.sync_all())
        .map_err(|_| "fixture publication incomplete".to_owned())?;
        self.published = true;
        Ok(())
    }
    fn is_owned_file(&self, meta: &fs::Metadata) -> bool {
        if !meta.file_type().is_file() {
            return false;
        }
        let Some(owner) = self.owner.as_ref() else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            owner.metadata().is_ok_and(|original| {
                original.dev() == meta.dev() && original.ino() == meta.ino() && meta.nlink() == 1
            })
        }
        #[cfg(not(unix))]
        {
            // In the private, exclusively created root, the live Windows
            // writer's share mode prevents name replacement. This pilot is
            // not a same-user sandbox or attestable production file API.
            owner
                .metadata()
                .is_ok_and(|original| original.is_file() && original.len() == meta.len())
        }
    }
    fn verify_disk(&self) -> Reading {
        // Reopens the actual artifact with a separate read handle. A producer
        // flag, filename, or successful return alone never confirms an effect.
        let path = self.root.join(FILE_NAME);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_file() => metadata,
            Err(error) if !self.published && error.kind() == io::ErrorKind::NotFound => {
                return Reading::Pending
            }
            _ => return Reading::Unavailable,
        };
        if !self.published || metadata.len() > FILE_LIMIT {
            return Reading::Unknown;
        }
        let file = match File::open(path) {
            Ok(file) => file,
            Err(_) => return Reading::Unavailable,
        };
        if !self.is_owned_file(&metadata)
            || !file.metadata().is_ok_and(|meta| self.is_owned_file(&meta))
        {
            return Reading::Unavailable;
        }
        let mut bytes = Vec::new();
        if file.take(FILE_LIMIT + 1).read_to_end(&mut bytes).is_err() {
            return Reading::Unavailable;
        }
        if bytes == FILE_EXPECTED {
            Reading::Matched
        } else if bytes == FILE_NEGATIVE {
            Reading::Mismatched
        } else {
            Reading::Unknown
        }
    }
}
impl Fixture for FileFixture {
    fn advance(&mut self, to_ms: u32) -> TransferResult<bool> {
        // The synthetic exporter owns the pending completion; a read/check
        // never invokes publication directly. Late completion is emitted once
        // as simulated time advances, with no sleep or host performance claim.
        let cancelled = self.scenario.cancel.is_some_and(|at| at <= to_ms);
        if !self.created {
            if let Some(at) = self.scenario.due {
                let before_cancel = self.scenario.cancel.map(|stop| at < stop).unwrap_or(true);
                if at <= to_ms && before_cancel {
                    self.publish_once()?;
                }
            }
        }
        Ok(cancelled)
    }
    fn primary(&self, now: u32) -> Reading {
        if let Some(obstruction) = self.scenario.primary.obstruction(now) {
            return obstruction;
        }
        self.verify_disk()
    }
    fn alternate(&self) -> Reading {
        self.verify_disk()
    }
}
impl Drop for FileFixture {
    fn drop(&mut self) {
        // Only our fixed leaf in our newly created private directory. Never
        // recursively delete a directory or remove an occupied name.
        let path = self.root.join(FILE_NAME);
        let still_owned =
            self.created && fs::symlink_metadata(&path).is_ok_and(|meta| self.is_owned_file(&meta));
        // Release the writer before deletion (notably for Windows share mode).
        self.owner.take();
        if still_owned {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&self.root);
    }
}

fn terminal_for_reading(reading: Reading) -> Option<Outcome> {
    match reading {
        Reading::Matched => Some(Outcome::Confirmed),
        Reading::Mismatched => Some(Outcome::Mismatch),
        _ => None,
    }
}

/// Frozen fixture identity is separate from the policy-specific episode ID.
fn journal_gate(split: Split, case: u16) -> u32 {
    if matches!(
        split,
        Split::ChallengeTrain | Split::ChallengeHoldout | Split::ChallengeCoverage
    ) {
        return challenge::journal_gate(split, case);
    }
    let base = match (split, case % N_FAMILIES) {
        (Split::Train, 3) => 2800,
        (Split::Train, 4) => 1400,
        (Split::Train, 6) => 900,
        (Split::Train, 7) => 350,
        (Split::Holdout, 1) => 1700,
        (Split::Holdout, 2) => 2600,
        (Split::Holdout, 4) => 450,
        (Split::Holdout, 7) => 460,
        _ => 0,
    };
    let repetition = u32::from(case / N_FAMILIES);
    let jitter = match split {
        Split::Train => (repetition * 73) % 512,
        Split::Holdout => (repetition * 137 + 41) % 512,
        _ => unreachable!("challenge has its own schedule"),
    };
    if base == 0 {
        0
    } else {
        base + jitter / 3
    }
}

/// The effective configuration includes domain (adapter/timing semantics), but
/// excludes case ordinal, split label and policy. Equal parameterizations have
/// equal configuration IDs even when they are separately charged starts.
fn fixture_elapsed(domain: Domain, split: Split, case: u16, intent: Intent) -> u32 {
    if matches!(
        split,
        Split::ChallengeTrain | Split::ChallengeHoldout | Split::ChallengeCoverage
    ) {
        challenge::elapsed(domain, split, case, intent)
    } else {
        domain.elapsed(intent)
    }
}
pub(super) fn fixture_config_id(domain: Domain, split: Split, case: u16) -> String {
    let p = scenario(domain, split, case);
    let primary = match p.primary {
        Primary::Healthy => (0, 0),
        Primary::StaleUntil(ms) => (1, ms),
        Primary::UnavailableUntil(ms) => (2, ms),
        Primary::AmbiguousUntil(ms) => (3, ms),
    };
    let time = |value: Option<u32>| value.map_or_else(|| "-".into(), |ms| ms.to_string());
    let mut typed = format!(
        "reflexcore.transfer.fixture-config.v1:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
        domain.name(),
        time(p.due),
        p.wrong,
        primary.0,
        primary.1,
        p.alternate,
        time(p.cancel),
        p.reads,
        MAX_STEPS,
        fixture_elapsed(domain, split, case, Intent::Wait),
        fixture_elapsed(domain, split, case, Intent::Reobserve),
        fixture_elapsed(domain, split, case, Intent::AlternateCheck)
    );
    if domain == Domain::Journal {
        typed.push_str(&format!(
            ":journal-audit-gate.v1:{}",
            journal_gate(split, case)
        ));
    }
    sha256(typed.as_bytes())
}

fn case_id_bound_to_config(domain: Domain, split: Split, case: u16, config: &str) -> String {
    sha256(
        format!(
            "reflexcore.transfer.fixture-case.v1:{}:{}:{case}:{config}",
            domain.name(),
            split.name()
        )
        .as_bytes(),
    )
}
pub(super) fn fixture_case_id(domain: Domain, split: Split, case: u16) -> String {
    case_id_bound_to_config(domain, split, case, &fixture_config_id(domain, split, case))
}
pub(super) fn fixture_ids(domain: Domain, split: Split, case: u16) -> (String, String) {
    let config = fixture_config_id(domain, split, case);
    (
        case_id_bound_to_config(domain, split, case, &config),
        config,
    )
}

fn fixture_episode_id(domain: Domain, split: Split, case: u16, revision: &str) -> String {
    // Preserve the published EpisodeV1 identity exactly.
    sha256(
        format!(
            "reflexcore.transfer.fixture.v1:{}:{}:{case}:{revision}",
            domain.name(),
            split.name()
        )
        .as_bytes(),
    )
}

fn fixture_family(domain: Domain, split: Split, case: u16) -> String {
    format!(
        "{}.{}.{:05}",
        domain.name(),
        split.name(),
        if split == Split::ChallengeCoverage {
            case % 16
        } else {
            case % N_FAMILIES
        }
    )
}

/// Validate each episode against its own expected policy and case ordinal
/// before attaching a policy-independent scoring identity. This is only
/// for generated, owned fixture panels, not arbitrary imported episodes.
pub(super) fn matches_fixture_case(
    episode: &EpisodeV1,
    domain: Domain,
    split: Split,
    case: u16,
    revision: &str,
) -> bool {
    episode.episode_id == fixture_episode_id(domain, split, case, revision)
        && episode.policy_sha256 == revision
        && episode.family == fixture_family(domain, split, case)
        && domain.matches_binding(&episode.binding)
        && episode.contract.validate().is_ok()
}

/// Minted exclusively by the actual owned fixture execution below. No
/// Deserialize, Clone, public fields, or conversion from EpisodeV1.
pub(super) struct OwnedReceipt {
    domain: Domain,
    split: Split,
    case: u16,
    revision: String,
    episode: EpisodeV1,
    witness: Option<OwnedWitness>,
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(super) struct OwnedWitness {
    sequence: u16,
    channel: Intent,
    finding: Outcome,
}
impl OwnedReceipt {
    pub(super) fn episode(&self) -> &EpisodeV1 {
        &self.episode
    }
    pub(super) fn verify_train_case(
        &self,
        domain: Domain,
        case: u16,
        revision: &str,
    ) -> TransferResult<Option<OwnedWitness>> {
        self.verify_research_case(domain, Split::Train, case, revision)
    }
    pub(super) fn verify_research_case(
        &self,
        domain: Domain,
        split: Split,
        case: u16,
        revision: &str,
    ) -> TransferResult<Option<OwnedWitness>> {
        if !matches!(split, Split::Train | Split::ChallengeTrain) {
            return Err("cannot validate held-out receipt as training research".into());
        }
        self.episode.validate()?;
        if self.domain != domain
            || self.split != split
            || self.case != case
            || self.revision != revision
            || !matches_fixture_case(&self.episode, domain, split, case, revision)
        {
            return Err("owned training receipt does not match frozen allocation".into());
        }
        let resolved = matches!(
            self.episode.terminal,
            Outcome::Confirmed | Outcome::Mismatch
        );
        match (resolved, self.witness) {
            (true, Some(w))
                if self.episode.decisions.last().is_some_and(|d| {
                    d.sequence == w.sequence
                        && d.intent == w.channel
                        && d.finding == w.finding
                        && w.finding == self.episode.terminal
                        && matches!(w.channel, Intent::Reobserve | Intent::AlternateCheck)
                }) =>
            {
                Ok(Some(w))
            }
            (false, None) => Ok(None),
            _ => Err("owned receipt lacks the actual terminal readback witness".into()),
        }
    }
}

/// A trusted *research* issuer, not an external adapter registration or a
/// general authorization. The admission module pins the allocation and the
/// exact teacher/previously admitted candidate policy before calling it.
pub(super) fn issue_teacher_receipt(domain: Domain, case: u16) -> TransferResult<OwnedReceipt> {
    run_owned_episode(domain, Split::Train, case, &TeacherPolicy)
}
pub(super) fn issue_candidate_receipt(
    domain: Domain,
    case: u16,
    policy: &super::policy::TablePolicy,
) -> TransferResult<OwnedReceipt> {
    run_owned_episode(domain, Split::Train, case, policy)
}

/// Internal owned counterfactual research issuer. The resulting immutable
/// receipt is not an admitted imitation corpus; the fork producer validates
/// its exact policy/branch provenance and actual terminal witness.
pub(super) fn issue_fork_receipt(
    domain: Domain,
    case: u16,
    policy: &dyn Policy,
) -> TransferResult<OwnedReceipt> {
    run_owned_episode(domain, Split::Train, case, policy)
}
pub(super) fn issue_research_fork_receipt(
    domain: Domain,
    split: Split,
    case: u16,
    policy: &dyn Policy,
) -> TransferResult<OwnedReceipt> {
    match split {
        Split::Train => issue_fork_receipt(domain, case, policy),
        Split::ChallengeTrain => run_owned_episode(domain, split, case, policy),
        _ => Err("held-out fork acquisition forbidden".into()),
    }
}

/// One isolated episode, no access to an existing task or artifact. Repeated
/// evaluations of the identical case/policy use the same opaque episode ID;
/// the physical target root is newly allocated every time and never exported.
pub fn run_episode(
    domain: Domain,
    split: Split,
    case: u16,
    policy: &dyn Policy,
) -> TransferResult<EpisodeV1> {
    Ok(run_owned_episode(domain, split, case, policy)?.episode)
}

fn run_owned_episode(
    domain: Domain,
    split: Split,
    case: u16,
    policy: &dyn Policy,
) -> TransferResult<OwnedReceipt> {
    if case > 4095
        || matches!(split, Split::ChallengeTrain | Split::ChallengeHoldout) && case >= 128
        || split == Split::ChallengeCoverage && case >= COVERAGE_CASES
    {
        return Err("fixture case exceeds supported range".into());
    }
    let revision = policy.revision();
    if !super::contract::valid_hash(&revision) {
        return Err("policy revision must be SHA-256".into());
    }
    let plan = scenario(domain, split, case);
    let mut fixture: Box<dyn Fixture> = match domain {
        Domain::Source => Box::new(MemoryFixture::new(plan)),
        Domain::Target => Box::new(FileFixture::new(plan)?),
        Domain::Journal => Box::new(journal::JournalFixture::new(
            plan,
            journal_gate(split, case),
        )?),
    };
    let family = fixture_family(domain, split, case);
    let episode_id = fixture_episode_id(domain, split, case, &revision);
    let mut obs = fixture
        .primary(0)
        .observation(0, plan.reads, plan.alternate);
    let mut decisions = Vec::new();
    let mut terminal = Outcome::Unknown;
    let mut interventions = 0;
    let mut witness = None;
    for sequence in 1..=MAX_STEPS {
        let proposed = policy.propose_history(PolicyInput::new(&obs, &decisions)?);
        let intent = if obs.permits(proposed) {
            proposed
        } else {
            // Fail closed; do not make an invalid policy action look successful.
            // This records a runtime veto, not a human correction.
            interventions += 1;
            Intent::Stop
        };
        let mut next = obs;
        let (finding, end) = if intent == Intent::Stop {
            let result = if obs.freshness == Freshness::Unavailable && interventions == 0 {
                Outcome::Unavailable
            } else {
                Outcome::Unknown
            };
            (result, true)
        } else {
            let now = obs.pending_ms + fixture_elapsed(domain, split, case, intent);
            let reads = obs.remaining_reads
                - u8::from(matches!(intent, Intent::Reobserve | Intent::AlternateCheck));
            if fixture.advance(now)? {
                next = Reading::Unavailable.observation(now, reads, plan.alternate);
                (Outcome::Cancelled, true)
            } else if intent == Intent::Wait {
                // Waiting changes time only. It cannot manufacture fresh evidence.
                next.pending_ms = now;
                next.remaining_reads = reads;
                next.freshness = Freshness::Stale;
                (Outcome::Unknown, false)
            } else {
                let reading = if intent == Intent::Reobserve {
                    fixture.primary(now)
                } else {
                    fixture.alternate()
                };
                next = reading.observation(now, reads, plan.alternate);
                match terminal_for_reading(reading) {
                    Some(result) => {
                        // This value came from the owned mailbox or reopened
                        // file verifier, not from a submitted observation.
                        witness = Some(OwnedWitness {
                            sequence,
                            channel: intent,
                            finding: result,
                        });
                        (result, true)
                    }
                    None => (Outcome::Unknown, false),
                }
            }
        };
        decisions.push(Decision {
            sequence,
            observation: obs,
            intent,
            next,
            finding,
        });
        obs = next;
        if end {
            terminal = finding;
            break;
        }
    }
    let episode = EpisodeV1 {
        schema: "reflexcore.transfer.episode.v1".into(),
        episode_id,
        family,
        contract: Contract::pending(),
        binding: domain.binding(),
        policy_sha256: revision.clone(),
        decisions,
        terminal,
        interventions,
    };
    episode.validate()?;
    Ok(OwnedReceipt {
        domain,
        split,
        case,
        revision,
        episode,
        witness,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known_file(wrong: bool) -> Scenario {
        Scenario {
            due: Some(40),
            wrong,
            primary: Primary::Healthy,
            alternate: true,
            cancel: None,
            reads: 4,
        }
    }
    #[test]
    fn target_reopens_real_bytes_and_never_uses_producer_flag_as_verification() {
        let mut target = FileFixture::new(known_file(false)).unwrap();
        assert_eq!(target.verify_disk(), Reading::Pending);
        target.advance(40).unwrap();
        assert_eq!(
            fs::read(target.root.join(FILE_NAME)).unwrap(),
            FILE_EXPECTED
        );
        assert_eq!(target.verify_disk(), Reading::Matched);
        // A missing artifact after publication must not be a success.
        // On Windows, first model loss of the owner to release the deny-delete handle.
        #[cfg(windows)]
        {
            assert!(fs::remove_file(target.root.join(FILE_NAME)).is_err());
            target.owner.take();
        }
        fs::remove_file(target.root.join(FILE_NAME)).unwrap();
        assert_eq!(target.verify_disk(), Reading::Unavailable);
        target.advance(1000).unwrap();
        assert!(
            !target.root.join(FILE_NAME).exists(),
            "must never replay publication"
        );
    }
    #[cfg(unix)]
    #[test]
    fn target_same_bytes_replacement_is_not_our_verified_effect() {
        let mut target = FileFixture::new(known_file(false)).unwrap();
        target.advance(40).unwrap();
        let leaf = target.root.join(FILE_NAME);
        fs::remove_file(&leaf).unwrap();
        fs::write(&leaf, FILE_EXPECTED).unwrap();
        assert_eq!(target.verify_disk(), Reading::Unavailable);
        let root = target.root.clone();
        drop(target);
        assert_eq!(fs::read(&leaf).unwrap(), FILE_EXPECTED);
        fs::remove_file(leaf).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn target_negative_and_separate_instances() {
        let mut a = FileFixture::new(known_file(true)).unwrap();
        let mut b = FileFixture::new(known_file(false)).unwrap();
        assert_ne!(a.root, b.root);
        a.advance(40).unwrap();
        assert_eq!(a.verify_disk(), Reading::Mismatched);
        assert_eq!(b.verify_disk(), Reading::Pending);
        b.advance(100).unwrap();
        assert_eq!(b.verify_disk(), Reading::Matched);
        assert_eq!(a.verify_disk(), Reading::Mismatched);
    }
    #[test]
    fn target_refuses_occupied_leaf_and_preserves_contents() {
        let mut a = FileFixture::new(known_file(false)).unwrap();
        let occupied = a.root.join(FILE_NAME);
        fs::write(&occupied, b"unowned test leaf").unwrap();
        assert!(a.advance(100).is_err());
        assert_eq!(fs::read(&occupied).unwrap(), b"unowned test leaf");
        let root = a.root.clone();
        drop(a);
        assert_eq!(fs::read(&occupied).unwrap(), b"unowned test leaf");
        fs::remove_file(occupied).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn cancellation_and_late_evidence_do_not_promote_pending() {
        let mut plan = known_file(false);
        plan.cancel = Some(20);
        let mut target = FileFixture::new(plan).unwrap();
        assert!(target.advance(1000).unwrap());
        assert_eq!(target.verify_disk(), Reading::Pending);
        let mut other = FileFixture::new(known_file(false)).unwrap();
        other.advance(39).unwrap();
        assert_eq!(other.alternate(), Reading::Pending);
        other.advance(40).unwrap();
        assert_eq!(other.alternate(), Reading::Matched);
    }
    struct WaitOnly;
    impl Policy for WaitOnly {
        fn propose(&self, _: &Observation) -> Intent {
            Intent::Wait
        }
        fn revision(&self) -> String {
            sha256(b"wait-only")
        }
    }
    struct BadProposal;
    impl Policy for BadProposal {
        fn propose(&self, _: &Observation) -> Intent {
            Intent::AlternateCheck
        }
        fn revision(&self) -> String {
            sha256(b"bad-proposal")
        }
    }
    #[test]
    fn bounded_wait_and_invalid_proposals_do_not_claim_success() {
        for domain in [Domain::Source, Domain::Target] {
            let ep = run_episode(domain, Split::Train, 0, &WaitOnly).unwrap();
            assert_eq!(ep.terminal, Outcome::Unknown);
            assert_eq!(ep.decisions.len(), MAX_STEPS as usize);
            assert_eq!(ep.interventions, 0);
            assert!(ep.decisions.iter().all(|d| d.finding == Outcome::Unknown));
            let bad = run_episode(domain, Split::Train, 0, &BadProposal).unwrap();
            assert_eq!(bad.terminal, Outcome::Unknown);
            assert_eq!(bad.interventions, 1);
            assert_eq!(bad.decisions.len(), 1);
            assert_eq!(bad.decisions[0].intent, Intent::Stop);
        }
    }
    #[test]
    fn all_families_emit_valid_reproducible_episodes_with_nonpositive_outcomes() {
        let mut ids = std::collections::BTreeSet::new();
        let mut outcomes = Vec::new();
        for domain in [Domain::Source, Domain::Target] {
            for split in [Split::Train, Split::Holdout] {
                for case in 0..16 {
                    let ep = run_episode(domain, split, case, &TeacherPolicy).unwrap();
                    assert!(ids.insert(ep.episode_id.clone()));
                    assert_eq!(ep.interventions, 0);
                    outcomes.push(ep.terminal);
                    assert_eq!(
                        ep,
                        run_episode(domain, split, case, &TeacherPolicy).unwrap()
                    );
                }
            }
        }
        // Validate that the study exercises all result classes, without
        // requiring a specific demonstration policy to solve every split.
        for outcome in [
            Outcome::Confirmed,
            Outcome::Mismatch,
            Outcome::Cancelled,
            Outcome::Unknown,
            Outcome::Unavailable,
        ] {
            assert!(
                outcomes.contains(&outcome),
                "missing observed class {outcome:?}"
            );
        }
        assert!(run_episode(Domain::Target, Split::Train, 4096, &TeacherPolicy).is_err());
    }
}
