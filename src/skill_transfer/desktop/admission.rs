//! Pinned, test-only issuer for the owned Windows export captures.
use super::*;
use crate::skill_transfer::{
    contract::{
        Binding, Contract, Decision, EffectState, EpisodeV1, Freshness, Intent, Observation,
        Outcome, PolicyInput, EPISODE_SCHEMA,
    },
    policy::Policy,
};
use std::collections::BTreeMap;

const SLOTS: u8 = 22;
const SLOT: u64 = 250 * MS;

pub(in crate::skill_transfer) struct OwnedPins<'a> {
    pub(in crate::skill_transfer) manifest_sha256: &'a str,
    pub(in crate::skill_transfer) acquisition_sha256: &'a str,
    pub(in crate::skill_transfer) collector_sha256: &'a str,
    pub(in crate::skill_transfer) studio_sha256: &'a str,
    pub(in crate::skill_transfer) forms_sha256: &'a str,
    pub(in crate::skill_transfer) wpf_sha256: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::skill_transfer) enum Group {
    SourceTrain,
    TargetTrain,
    SourceRetention,
    TargetHoldout,
}

impl Group {
    const ALL: [Self; 4] = [
        Self::SourceTrain,
        Self::TargetTrain,
        Self::SourceRetention,
        Self::TargetHoldout,
    ];

    fn count(self) -> usize {
        if self == Self::TargetTrain {
            16
        } else {
            48
        }
    }

    fn training(self) -> bool {
        matches!(self, Self::SourceTrain | Self::TargetTrain)
    }

    fn fixture(self) -> &'static str {
        match self {
            Self::SourceTrain | Self::SourceRetention => "forms",
            Self::TargetTrain | Self::TargetHoldout => "wpf",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    #[serde(deserialize_with = "cases")]
    cases: Vec<Case>,
}

fn cases<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Case>, D::Error> {
    crate::skill_transfer::wire::bounded_seq(d, MAX_ROWS, "too many desktop manifest cases")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    group: Group,
    layout: String,
    effect: String,
    scenario: Challenge,
    seed: u16,
}

impl Case {
    fn family(&self) -> TransferResult<String> {
        let scenario = match self.scenario {
            Challenge::Observe => "observe",
            Challenge::CancelBefore => "cancel-before",
            Challenge::CancelDuring => "cancel-during",
            Challenge::Blocked => "blocked",
            Challenge::ForeignWriter => "foreign-writer",
            Challenge::SetupFailed => {
                return Err("setup failure cannot be a planned desktop scenario".into())
            }
        };
        let layout_split = match self.layout.as_str() {
            "original" | "swapped" | "duplicate" | "stale" => self.group.training(),
            "moved" | "stacked" | "absent" | "disabled" => !self.group.training(),
            _ => true,
        };
        let fault_split = match self.effect.as_str() {
            "both" => true,
            "screen-only" | "file-only" | "neither" => self.group.training(),
            _ => !self.group.training(),
        };
        if !layout_name(&self.layout)
            || !effect_name(&self.effect)
            || !layout_split
            || !fault_split
            || (self.scenario == Challenge::ForeignWriter && self.effect != "missing")
        {
            return Err("unsupported desktop manifest family or layout split".into());
        }
        Ok(format!(
            "desktop.{}.{}.{}",
            self.layout, self.effect, scenario
        ))
    }
}

pub(in crate::skill_transfer) struct Panel {
    groups: [Vec<Row>; 4],
    acquisition_sha256: String,
}

impl Panel {
    pub(super) fn rows(&self, group: Group) -> &[Row] {
        &self.groups[group as usize]
    }
    pub(super) fn digest(&self) -> &str {
        &self.acquisition_sha256
    }
}

// Keep the assessor's verdict out of the replay object. A policy can only
// receive the bounded contract observation and its own decisions on this row.
pub(in crate::skill_transfer) struct Row {
    id: String,
    family: String,
    fixture: &'static str,
    dispatches: u16,
    truth: Outcome,
    full_sampled_finding: Option<Outcome>,
    capture: Capture,
}

struct Capture {
    opened: bool,
    stop: Stop,
    duration: u64,
    deliveries: Vec<Update>,
}

fn assess(r: &Trial) -> Outcome {
    if r.stop == Stop::Cancelled {
        return Outcome::Cancelled;
    }
    if r.stop == Stop::Refused {
        return Outcome::Unavailable;
    }
    let t = &r.truth;
    if r.dispatched != 1 || t.accepted_export != 1 || !t.settled || t.producer != Producer::Fixture
    {
        return Outcome::Unknown;
    }
    match (t.screen, t.bytes) {
        (Finding::Match, Finding::Match) => Outcome::Confirmed,
        (Finding::Match | Finding::Different, Finding::Different)
        | (Finding::Different, Finding::Match) => Outcome::Mismatch,
        _ => Outcome::Unknown,
    }
}

pub(in crate::skill_transfer) fn admit_owned(
    manifest: impl Read,
    acquisition: impl Read,
    pins: &OwnedPins<'_>,
) -> TransferResult<Panel> {
    let manifest = bytes(manifest, 128 * 1024)?;
    let acquisition = bytes(acquisition, 16 * 1024 * 1024)?;
    if sha256(&manifest) != pins.manifest_sha256 || sha256(&acquisition) != pins.acquisition_sha256
    {
        return Err("desktop manifest or acquisition pin mismatch".into());
    }
    let a = parse(&acquisition)?;
    if a.manifest_sha256 != pins.manifest_sha256
        || a.collector_sha256 != pins.collector_sha256
        || a.studio_sha256 != pins.studio_sha256
        || a.forms_sha256 != pins.forms_sha256
        || a.wpf_sha256 != pins.wpf_sha256
    {
        return Err("desktop build or cross-document pin mismatch".into());
    }
    let m: Manifest =
        serde_json::from_slice(&manifest).map_err(|_| "invalid desktop manifest JSON")?;
    if m.schema != "reflexcore.desktop-export.manifest.v1"
        || m.cases.len() != MAX_ROWS
        || a.rows.len() != MAX_ROWS
    {
        return Err("desktop study requires its complete frozen manifest".into());
    }
    let mut groups: [Vec<Row>; 4] = std::array::from_fn(|_| Vec::new());
    let mut sessions = BTreeMap::new();
    let mut families = BTreeMap::new();
    for (case, row) in m.cases.into_iter().zip(a.rows) {
        let trace = timeline(&row)?;
        let group = case.group;
        if row.seed != case.seed
            || row.id != case.id
            || row.truth.fixture != group.fixture()
            || row.truth.layout != case.layout
            || row.truth.effect != case.effect
            || (row.truth.challenge != Challenge::SetupFailed
                && row.truth.challenge != case.scenario)
        {
            return Err("desktop attempt does not match its assigned case and fixture".into());
        }
        if row.truth.accepted_preview != 0 || row.truth.accepted_export > row.dispatched {
            return Err("fixture journal reports an extra or wrong action".into());
        }
        if sessions
            .insert(row.session_id.replace('-', ""), group)
            .is_some_and(|prior| prior != group)
        {
            return Err("desktop session spans multiple splits".into());
        }
        let family = case.family()?;
        if families
            .insert((group.fixture(), family.clone()), group)
            .is_some_and(|prior| prior != group)
        {
            return Err("desktop effective family spans training and evaluation".into());
        }
        let truth = assess(&row);
        groups[group as usize].push(Row {
            id: row.id,
            family,
            fixture: group.fixture(),
            dispatches: row.dispatched,
            truth,
            full_sampled_finding: trace.full_sampled_finding,
            capture: Capture {
                opened: row.started_100ns > 0,
                stop: row.stop,
                duration: row.ended_100ns - row.started_100ns,
                deliveries: trace.updates,
            },
        });
    }
    if Group::ALL
        .iter()
        .any(|&g| groups[g as usize].len() != g.count())
    {
        return Err("incorrect desktop split sizes".into());
    }
    Ok(Panel {
        groups,
        acquisition_sha256: pins.acquisition_sha256.to_owned(),
    })
}

pub(super) struct Projection {
    pub(super) episode: EpisodeV1,
    pub(super) latency_ms: u32,
}

impl Row {
    pub(super) fn id(&self) -> &str {
        &self.id
    }
    pub(super) fn family(&self) -> &str {
        &self.family
    }
    pub(super) fn truth(&self) -> Outcome {
        self.truth
    }
    pub(super) fn full_sampled_finding(&self) -> Option<Outcome> {
        self.full_sampled_finding
    }
    pub(super) fn dispatches(&self) -> u16 {
        self.dispatches
    }

    pub(super) fn project(&self, policy: &dyn Policy) -> TransferResult<Projection> {
        let (decisions, terminal, latency) = self.capture.rollout(policy)?;
        let episode = EpisodeV1 {
            schema: EPISODE_SCHEMA.into(),
            episode_id: self.id.clone(),
            family: self.family.clone(),
            contract: Contract::pending(),
            binding: Binding {
                environment: format!("owned.export.{}", self.fixture),
                adapter: "desktop.export.read-delivery".into(),
                adapter_version: 1,
                verifier: "desktop.export.sampled-overlap".into(),
                verifier_version: 1,
            },
            policy_sha256: policy.revision(),
            decisions,
            terminal,
            interventions: u16::from(self.capture.stop == Stop::Cancelled),
        };
        episode.validate()?;
        Ok(Projection {
            episode,
            latency_ms: (latency / MS) as u32,
        })
    }
}

// Only readings delivered to this policy enter a streak. Skipping a source
// frame is distinct from a discontinuity reported by the acquisition adapter.
#[derive(Default)]
struct Streak {
    samples: Vec<RawSample>,
    consumed_through: usize,
}

impl Streak {
    fn receive(&mut self, value: RawSample, channel: Channel) {
        if let Some(last) = self.samples.last() {
            let last_time = match channel {
                Channel::Screen => last.from,
                Channel::File => last.to,
            };
            if last.discontinuities != value.discontinuities
                || last.generation != value.generation
                || last.positive != value.positive
                || value.from < last_time
                || value.from - last_time > FRESH
            {
                self.samples.clear();
            }
        }
        self.samples.push(value);
    }
}

#[derive(Default)]
struct Selected {
    screen: Streak,
    file: Streak,
}

impl Selected {
    fn read(&mut self, deliveries: &[Update], channel: Channel, end: u64) -> Freshness {
        let streak = match channel {
            Channel::Screen => &mut self.screen,
            Channel::File => &mut self.file,
        };
        // A read polls this channel's latest delivery. The other channel's
        // cursor is independent. A delivered gap supersedes any older sample.
        let available = deliveries.partition_point(|u| u.when <= end);
        let result = deliveries[streak.consumed_through..available]
            .iter()
            .rfind(|u| u.channel == channel);
        streak.consumed_through = available;
        let Some(result) = result else {
            return Freshness::Stale;
        };
        if let Some(sample) = result.sample {
            let observed = match channel {
                Channel::Screen => sample.from,
                Channel::File => sample.to,
            };
            if end - observed <= FRESH {
                streak.receive(sample, channel);
                return Freshness::Fresh;
            }
        }
        streak.samples.clear();
        Freshness::Stale
    }

    fn overlap(&self, now: u64) -> Outcome {
        let s = &self.screen.samples;
        let f = &self.file.samples;
        if s.len() < 3 || f.len() < 2 {
            return Outcome::Unknown;
        }
        let screen = s.last().unwrap();
        let file = f.last().unwrap();
        let bracket = (f[0].to, file.from);
        if now - screen.from > FRESH
            || now - file.to > FRESH
            || bracket.1.saturating_sub(bracket.0) < SETTLE
            || (!file.positive && file.to < 4_000 * MS)
            || !s[2..]
                .iter()
                .any(|r| r.from - s[0].from >= SETTLE && bracket.0 <= r.from && r.from <= bracket.1)
        {
            return Outcome::Unknown;
        }
        if screen.positive && file.positive {
            Outcome::Confirmed
        } else {
            Outcome::Mismatch
        }
    }
}

impl Capture {
    fn rollout(&self, policy: &dyn Policy) -> TransferResult<(Vec<Decision>, Outcome, u64)> {
        if self.stop == Stop::Refused {
            return Ok((Vec::new(), Outcome::Unavailable, 0));
        }
        if self.stop == Stop::Cancelled && !self.opened {
            return Ok((Vec::new(), Outcome::Cancelled, 0));
        }
        let mut selected = Selected::default();
        let mut prefix = Vec::with_capacity(SLOTS.into());
        let mut obs = Observation {
            state: EffectState::Pending,
            freshness: Freshness::Fresh,
            pending_ms: 0,
            remaining_reads: SLOTS,
            alternate_available: true,
        };
        for i in 0..SLOTS {
            let intent = policy.propose_history(PolicyInput::new(&obs, &prefix)?);
            if !obs.permits(intent) {
                return Err("unpermitted desktop projection intent".into());
            }
            let start = u64::from(i) * SLOT;
            let mut end = start + SLOT;
            let mut finding = Outcome::Unknown;
            let mut next = obs;
            if intent == Intent::Stop {
                end = start;
            } else {
                let channel = match intent {
                    Intent::Reobserve => Some(Channel::Screen),
                    Intent::AlternateCheck => Some(Channel::File),
                    _ => None,
                };
                if channel.is_some() {
                    next.remaining_reads -= 1;
                }
                if self.stop == Stop::Cancelled && self.duration <= end {
                    end = self.duration;
                    next.state = EffectState::Unknown;
                    next.freshness = Freshness::Unavailable;
                    finding = Outcome::Cancelled;
                } else if let Some(channel) = channel {
                    next.freshness = selected.read(&self.deliveries, channel, end);
                    next.state = if next.freshness == Freshness::Fresh {
                        EffectState::Pending
                    } else {
                        EffectState::Unknown
                    };
                    if end == HORIZON && next.freshness == Freshness::Fresh {
                        finding = selected.overlap(end);
                        next.state = match finding {
                            Outcome::Confirmed => EffectState::Confirmed,
                            Outcome::Mismatch => EffectState::Contradicted,
                            _ => next.state,
                        };
                    }
                } else {
                    next.freshness = Freshness::Stale;
                }
                next.pending_ms = (end / MS) as u32;
            }
            prefix.push(Decision {
                sequence: u16::from(i) + 1,
                observation: obs,
                intent,
                next,
                finding,
            });
            if intent == Intent::Stop || finding != Outcome::Unknown || end == HORIZON {
                return Ok((prefix, finding, end));
            }
            obs = next;
        }
        Err("desktop projection exhausted an inconsistent horizon".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    struct Schedule(fn(u32) -> Intent);
    impl Policy for Schedule {
        fn propose(&self, obs: &Observation) -> Intent {
            self.0(obs.pending_ms / 250)
        }
        fn revision(&self) -> String {
            sha256(b"desktop-projection-unit-test-only")
        }
    }

    fn alternating(slot: u32) -> Intent {
        if slot % 2 == 0 {
            Intent::Reobserve
        } else {
            Intent::AlternateCheck
        }
    }

    fn example() -> Row {
        let mut trace = Timeline::default();
        for i in 0..SLOTS {
            for channel in [Channel::Screen, Channel::File] {
                let when = (u64::from(i + 1) * 250 - 15) * MS;
                let sample = RawSample {
                    discontinuities: 1,
                    generation: 1,
                    positive: true,
                    from: when - MS,
                    to: when,
                };
                trace.updates.push(Update {
                    when,
                    channel,
                    sample: Some(sample),
                });
            }
        }
        Row {
            id: "local-example".into(),
            family: "desktop.original.both.observe".into(),
            fixture: "forms",
            dispatches: 1,
            truth: Outcome::Confirmed,
            full_sampled_finding: Some(Outcome::Confirmed),
            capture: Capture {
                opened: true,
                stop: Stop::ObservationWindowEnded,
                duration: HORIZON,
                deliveries: trace.updates,
            },
        }
    }

    #[test]
    fn four_arm_study_fits_distinct_local_priors_and_keeps_the_public_fitter_closed() {
        // Only a shape/lineage check on artificial, perfectly regular
        // deliveries. No fixture data, fitted capsule or score is published.
        let groups = Group::ALL.map(|group| {
            (0..group.count())
                .map(|i| {
                    let mut row = example();
                    row.fixture = group.fixture();
                    row.id = format!("desktop_{}-{i:02}", group as usize);
                    if !group.training() {
                        row.family = "desktop.moved.both.observe".into();
                    }
                    row
                })
                .collect()
        });
        let panel = Panel {
            groups,
            acquisition_sha256: "1".repeat(64),
        };
        let sample = panel.rows(Group::SourceTrain)[0]
            .project(&Schedule(alternating))
            .unwrap();
        let corpus = crate::skill_transfer::corpus::CorpusV1::new(vec![sample.episode]).unwrap();
        assert!(crate::skill_transfer::policy::fit(None, &corpus).is_err());
        let result = serde_json::to_value(super::super::fit::study(&panel).unwrap()).unwrap();
        let recipe = &result["recipe"];
        assert_eq!(
            recipe["source_train"]["independently_resolved_eligible"],
            48
        );
        assert_eq!(
            recipe["target_train"]["independently_resolved_eligible"],
            16
        );
        assert_eq!(recipe["adapted"]["status"], "fitted");
        assert_eq!(
            recipe["adapted"]["fitted_capsule"]["parent_sha256"],
            recipe["frozen"]["effective_policy_sha256"]
        );
        assert_eq!(
            recipe["adapted"]["fitted_capsule"]["corpus_sha256"],
            recipe["scratch"]["fitted_capsule"]["corpus_sha256"]
        );
        for split in ["source_retention", "target_holdout"] {
            assert_eq!(
                result[split]["alternating_reference"]["totals"]["independently_confirmed_effects"],
                48
            );
            assert_eq!(
                result[split]["fixed"]["totals"]["late_screen_file_reads"][0],
                0
            );
            assert_eq!(
                result[split]["fixed"]["totals"]["independently_confirmed_effects"],
                0
            );
            for arm in ["scheduled_fixed", "frozen", "scratch", "adapted"] {
                assert_eq!(result[split][arm]["totals"]["starts"], 48);
                assert_eq!(
                    result[split][arm]["totals"]["full_windows_with_both_in_final_pair"],
                    48
                );
                assert_eq!(
                    result[split][arm]["totals"]["independently_confirmed_effects"],
                    48
                );
                assert_eq!(
                    result[split][arm]["totals"]["late_screen_file_reads"],
                    json!([336, 336])
                );
            }
        }
        assert_eq!(result["new_input_dispatches_by_policies"], 0);
        assert_eq!(result["active_in_core"], false);
        assert_eq!(result["verdict"], "not_proven");
    }

    #[test]
    fn a_phase_preference_transfers_from_unique_training_wins_without_replaying_input() {
        // A 4800ms reading expires by the deadline. The final update is
        // delivered after the penultimate slot. Only polling that channel
        // last keeps it fresh. Mirror the shape across the two channels.
        let row = |channel, id: usize, group: Group| {
            let mut r = example();
            r.id = format!("paired_{}-{id:02}", group as usize);
            r.fixture = group.fixture();
            if !group.training() {
                r.family = "desktop.moved.both.observe".into();
            }
            for (event, at) in r
                .capture
                .deliveries
                .iter_mut()
                .filter(|u| u.channel == channel)
                .skip(19)
                .zip([4800, 5300, 5400])
            {
                event.when = at * MS;
                let sample = event.sample.as_mut().unwrap();
                sample.from = event.when - MS;
                sample.to = event.when;
            }
            r.capture.deliveries.sort_by_key(|u| u.when);
            r
        };
        // Train with two screen-last examples. The remaining captures are
        // equivalent for the two teachers, so none may cast a deciding vote.
        let groups = Group::ALL.map(|group| {
            (0..group.count())
                .map(|i| {
                    if (group == Group::SourceTrain && i < 2) || !group.training() {
                        row(Channel::Screen, i, group)
                    } else {
                        let mut r = example();
                        r.fixture = group.fixture();
                        r.id = format!("paired_{}-{i:02}", group as usize);
                        r
                    }
                })
                .collect()
        });
        let panel = Panel {
            groups,
            acquisition_sha256: "2".repeat(64),
        };
        let result = serde_json::to_value(super::super::fit::study(&panel).unwrap()).unwrap();
        let recipe = &result["recipe"];
        assert_eq!(
            recipe["source_train"]["paired_support"],
            json!([46, 0, 2, 0])
        );
        assert_eq!(
            recipe["target_train"]["paired_support"],
            json!([16, 0, 0, 0])
        );
        assert_eq!(
            recipe["adapted"]["phase_preferences"][1],
            json!([0, 0, 2, 0])
        );
        assert_eq!(
            recipe["scratch"]["phase_preferences"][1],
            json!([0, 0, 0, 0])
        );
        let holdout = &result["target_holdout"];
        assert_eq!(
            holdout["adapted"]["totals"]["independently_confirmed_effects"],
            48
        );
        assert_eq!(
            holdout["alternating_reference"]["totals"]["independently_confirmed_effects"],
            0
        );
        assert_eq!(result["new_input_dispatches_by_policies"], 0);
        // Frozen does just as well. This is a mechanism test, not improvement.
        assert_eq!(result["verdict"], "not_proven");
    }

    #[test]
    fn a_reverted_banner_between_reads_cannot_extend_the_last_streak() {
        let mut row = example();
        let switch = 4_900 * MS;
        // The teacher polls the screen at 4750 and 5250, never at 5000.
        // The capture changed to a mismatch and back between these polls.
        for update in row
            .capture
            .deliveries
            .iter_mut()
            .filter(|u| u.channel == Channel::Screen && u.when > switch)
        {
            let sample = update.sample.as_mut().unwrap();
            sample.positive = update.when > 5_000 * MS;
            sample.discontinuities += if sample.positive { 2 } else { 1 };
        }
        assert_eq!(
            row.project(&Schedule(alternating))
                .unwrap()
                .episode
                .terminal,
            Outcome::Unknown
        );
    }

    #[test]
    fn sampled_overlap_needs_both_selected_channels_and_full_horizon() {
        let row = example();
        let policy = Schedule(alternating);
        let projection = row.project(&policy).unwrap();
        assert_eq!(projection.episode.terminal, Outcome::Confirmed);
        assert_eq!(projection.latency_ms, 5_500);
        assert_eq!(projection.episode.decisions.len(), 22);
        assert!(projection.episode.decisions[..21]
            .iter()
            .all(|d| d.finding == Outcome::Unknown));
        for intent in [
            Intent::Reobserve,
            Intent::AlternateCheck,
            Intent::Wait,
            Intent::Stop,
        ] {
            let policy = Schedule(match intent {
                Intent::Reobserve => |_| Intent::Reobserve,
                Intent::AlternateCheck => |_| Intent::AlternateCheck,
                Intent::Wait => |_| Intent::Wait,
                Intent::Stop => |_| Intent::Stop,
            });
            assert_eq!(
                row.project(&policy).unwrap().episode.terminal,
                Outcome::Unknown
            );
        }
    }

    #[test]
    fn unread_values_and_assessor_truth_are_invisible_to_each_decision() {
        let policy = Schedule(alternating);
        let mut row = example();
        let original = row.project(&policy).unwrap().episode;
        row.truth = Outcome::Unknown;
        row.full_sampled_finding = None;
        for u in &mut row.capture.deliveries {
            let slot = (u.when / SLOT) as u32;
            let read_screen = alternating(slot) == Intent::Reobserve;
            if (u.channel == Channel::Screen) != read_screen {
                u.sample.as_mut().unwrap().positive = false;
            }
        }
        assert_eq!(original, row.project(&policy).unwrap().episode);
    }

    #[test]
    fn delayed_delivery_does_not_backdate_a_read() {
        let policy = Schedule(alternating);
        let mut row = example();
        // Leave only one unread file result. Its work finished before the
        // deadline, but its delivery arrived after the window.
        row.capture
            .deliveries
            .retain(|d| d.channel != Channel::File || d.when <= 5000 * MS || d.when > 5250 * MS);
        row.capture.deliveries.last_mut().unwrap().when = HORIZON + MS;
        assert_eq!(
            row.project(&policy).unwrap().episode.terminal,
            Outcome::Unknown
        );
    }

    #[test]
    fn last_slot_may_consume_one_unseen_fresh_delivery_and_never_reread_or_wait_for_credit() {
        let mut row = example();
        row.capture.deliveries.pop(); // Last remaining file delivery was in the preceding slot.
        assert_eq!(
            row.project(&Schedule(alternating))
                .unwrap()
                .episode
                .terminal,
            Outcome::Confirmed
        );
        let wait_last = Schedule(|i| {
            if i == 21 {
                Intent::Wait
            } else {
                alternating(i)
            }
        });
        assert_eq!(
            row.project(&wait_last).unwrap().episode.terminal,
            Outcome::Unknown
        );

        let mut selected = Selected::default();
        let mut deliveries = row.capture.deliveries;
        assert_eq!(
            selected.read(&deliveries, Channel::File, HORIZON),
            Freshness::Fresh
        );
        assert_eq!(
            selected.read(&deliveries, Channel::File, HORIZON),
            Freshness::Stale
        );
        assert_eq!(selected.file.samples.len(), 1);
        deliveries.push(Update {
            when: HORIZON,
            channel: Channel::File,
            sample: None,
        });
        assert_eq!(
            Selected::default().read(&deliveries, Channel::File, HORIZON),
            Freshness::Stale
        );
        deliveries.retain(|u| u.when < HORIZON - FRESH);
        assert_eq!(
            Selected::default().read(&deliveries, Channel::File, HORIZON),
            Freshness::Stale
        );
    }

    #[test]
    fn stable_wrong_bytes_are_a_mismatch_but_a_late_revision_or_gap_is_unknown() {
        let policy = Schedule(alternating);
        let mut row = example();
        for u in &mut row.capture.deliveries {
            if u.channel == Channel::File {
                u.sample.as_mut().unwrap().positive = false;
            }
        }
        assert_eq!(
            row.project(&policy).unwrap().episode.terminal,
            Outcome::Mismatch
        );
        let last = row.capture.deliveries.len() - 1;
        row.capture.deliveries[last]
            .sample
            .as_mut()
            .unwrap()
            .generation += 1;
        assert_eq!(
            row.project(&policy).unwrap().episode.terminal,
            Outcome::Unknown
        );
        row.capture.deliveries[last]
            .sample
            .as_mut()
            .unwrap()
            .generation = 1;
        row.capture.deliveries[last]
            .sample
            .as_mut()
            .unwrap()
            .discontinuities += 1;
        assert_eq!(
            row.project(&policy).unwrap().episode.terminal,
            Outcome::Unknown
        );
    }

    #[test]
    fn cancellation_interrupts_the_current_slot_and_preserves_charge() {
        let mut row = example();
        row.capture.stop = Stop::Cancelled;
        row.capture.duration = 610 * MS;
        let p = row.project(&Schedule(alternating)).unwrap();
        assert_eq!(p.latency_ms, 610);
        assert_eq!(p.episode.terminal, Outcome::Cancelled);
        assert_eq!(p.episode.interventions, 1);
        assert_eq!(p.episode.decisions.len(), 3);
        row.capture.deliveries.clear();
        let empty = row.project(&Schedule(alternating)).unwrap();
        assert_eq!(empty.episode.decisions.len(), 3);
        assert_eq!(empty.latency_ms, 610);
        row.capture.opened = false;
        row.capture.duration = 0;
        let before_capture = row.project(&Schedule(alternating)).unwrap();
        assert!(before_capture.episode.decisions.is_empty());
        assert_eq!(before_capture.episode.terminal, Outcome::Cancelled);
    }

    fn documents() -> (Value, Value) {
        let mut cases = Vec::new();
        let mut rows = Vec::new();
        for (i, group) in Group::ALL.into_iter().enumerate() {
            let name = [
                "source_train",
                "target_train",
                "source_retention",
                "target_holdout",
            ][i];
            let session_id = format!("{:032x}", 10 + i);
            for trial in 1..=group.count() {
                let seed = rows.len();
                let id = format!("case-{seed}");
                let attempt_id = format!("{:032x}", seed + 100);
                let layout = if group.training() {
                    "duplicate"
                } else {
                    "absent"
                };
                cases.push(
                    json!({"id":id, "seed":seed, "layout":layout, "effect":"both",
                    "scenario":"observe", "group":name}),
                );
                rows.push(json!({"id":id, "seed":seed, "attempt_id":attempt_id,
                    "session_id":session_id, "trial":trial, "started_100ns":0, "ended_100ns":0,
                    "dispatched":0, "interventions":0, "stop":"Refused",
                    "screen_reads":0, "file_reads":0, "opens":0, "events":[],
                    "truth":{"attempt_id":attempt_id, "trial":trial, "session_id":session_id,
                        "accepted_export":0, "accepted_preview":0, "screen":"unknown",
                        "bytes":"absent", "producer":"none", "settled":false,
                        "fixture":group.fixture(), "layout":layout, "effect":"both", "seed":seed, "challenge":"observe"}
                }));
            }
        }
        (
            json!({"schema":"reflexcore.desktop-export.manifest.v1","cases":cases}),
            json!({"schema":ACQUISITION,"rows":rows,"collector_sha256":"a".repeat(64),
                "studio_sha256":"b".repeat(64),"forms_sha256":"c".repeat(64),"wpf_sha256":"d".repeat(64)}),
        )
    }

    fn issue(m: &Value, mut a: Value, wrong_pin: bool) -> TransferResult<Panel> {
        let m = serde_json::to_vec(m).unwrap();
        let manifest_sha256 = sha256(&m);
        a["manifest_sha256"] = json!(manifest_sha256);
        let a = serde_json::to_vec(&a).unwrap();
        let pins = OwnedPins {
            manifest_sha256: &manifest_sha256,
            acquisition_sha256: &sha256(&a),
            collector_sha256: &"a".repeat(64),
            studio_sha256: &"b".repeat(64),
            forms_sha256: &"c".repeat(64),
            wpf_sha256: &if wrong_pin { "e" } else { "d" }.repeat(64),
        };
        admit_owned(&m[..], &a[..], &pins)
    }

    #[test]
    fn issuer_charges_every_refusal_and_rejects_relabelled_splits_or_builds() {
        let (mut m, a) = documents();
        let p = issue(&m, a.clone(), false).unwrap();
        assert!(Group::ALL.into_iter().all(|g| p.rows(g).len() == g.count()));
        assert_eq!(p.rows(Group::SourceTrain)[0].truth(), Outcome::Unavailable);
        assert!(issue(&m, a.clone(), true).is_err());
        let mut changed = a.clone();
        changed["rows"][0]["truth"]["fixture"] = json!("wpf");
        assert!(issue(&m, changed, false).is_err());
        let mut changed = a.clone();
        changed["rows"][0]["truth"]["accepted_preview"] = json!(1);
        assert!(issue(&m, changed, false).is_err());
        let mut changed = a.clone();
        let retention = 64;
        changed["rows"][retention]["session_id"] = a["rows"][0]["session_id"].clone();
        changed["rows"][retention]["trial"] = json!(1000);
        changed["rows"][retention]["truth"]["session_id"] = a["rows"][0]["session_id"].clone();
        changed["rows"][retention]["truth"]["trial"] = json!(1000);
        assert!(issue(&m, changed, false).is_err());
        // Even a different layout may not carry a held-out failure
        // mechanism into the training cohort (or vice versa).
        for (index, effect) in [(0, "overwrite"), (retention, "file-only")] {
            let mut cases = m.clone();
            let mut trials = a.clone();
            cases["cases"][index]["effect"] = json!(effect);
            trials["rows"][index]["truth"]["effect"] = json!(effect);
            assert!(issue(&cases, trials, false).is_err());
        }
        let mut changed = a;
        changed["rows"][retention]["truth"]["layout"] = json!("duplicate");
        m["cases"][retention]["layout"] = json!("duplicate");
        assert!(issue(&m, changed, false).is_err());
    }

    #[test]
    fn observed_challenge_is_required_and_setup_failure_stays_in_the_planned_family() {
        let (mut manifest, mut acquisition) = documents();
        let mut unobserved = acquisition["rows"][0].clone();
        unobserved["truth"]
            .as_object_mut()
            .unwrap()
            .remove("challenge");
        assert!(serde_json::from_value::<Trial>(unobserved).is_err());
        manifest["cases"][0]["scenario"] = json!("blocked");
        assert!(issue(&manifest, acquisition.clone(), false).is_err());
        acquisition["rows"][0]["truth"]["challenge"] = json!("blocked");
        assert!(issue(&manifest, acquisition.clone(), false).is_ok());
        manifest["cases"][0]["scenario"] = json!("cancel-during");
        acquisition["rows"][0]["truth"]["challenge"] = json!("setup-failed");
        for (stop, interventions, truth) in [
            ("Refused", 0, Outcome::Unavailable),
            ("Cancelled", 1, Outcome::Cancelled),
        ] {
            acquisition["rows"][0]["stop"] = json!(stop);
            acquisition["rows"][0]["interventions"] = json!(interventions);
            let panel = issue(&manifest, acquisition.clone(), false).unwrap();
            let rows = panel.rows(Group::SourceTrain);
            assert_eq!(rows.len(), 48);
            assert_eq!(rows[0].family(), "desktop.duplicate.both.cancel-during");
            assert_eq!(rows[0].truth(), truth);
            assert_eq!(rows[0].full_sampled_finding(), None);
        }
        manifest["cases"][0]["scenario"] = json!("setup-failed");
        assert!(issue(&manifest, acquisition, false).is_err());
    }

    #[test]
    fn challenge_evidence_must_agree_with_dispatch_stop_and_independent_producer() {
        let (_, acquisition) = documents();
        let mut row: Trial = serde_json::from_value(acquisition["rows"][0].clone()).unwrap();
        row.stop = Stop::Cancelled;
        assert!(Challenge::CancelBefore.consistent(&row));
        assert!(!Challenge::CancelDuring.consistent(&row));
        row.dispatched = 1;
        assert!(Challenge::CancelDuring.consistent(&row));
        for challenge in [
            Challenge::CancelBefore,
            Challenge::Blocked,
            Challenge::SetupFailed,
        ] {
            assert!(!challenge.consistent(&row));
        }
        row.stop = Stop::ObservationWindowEnded;
        assert!(!Challenge::CancelDuring.consistent(&row));
        row.dispatched = 0;
        assert!(!Challenge::CancelBefore.consistent(&row));
        assert!(!Challenge::SetupFailed.consistent(&row));
        row.truth.effect = "missing".into();
        assert!(!Challenge::ForeignWriter.consistent(&row));
        row.truth.producer = Producer::Other;
        assert!(Challenge::ForeignWriter.consistent(&row));
        row.truth.effect = "both".into();
        assert!(!Challenge::ForeignWriter.consistent(&row));
    }

    #[test]
    fn assessor_does_not_credit_a_matching_external_file_or_missing_byte_witness() {
        let (_, a) = documents();
        let mut t: Trial = serde_json::from_value(a["rows"][0].clone()).unwrap();
        t.stop = Stop::ObservationWindowEnded;
        t.dispatched = 1;
        t.truth.accepted_export = 1;
        t.truth.settled = true;
        t.truth.screen = Finding::Match;
        t.truth.bytes = Finding::Match;
        t.truth.producer = Producer::Other;
        assert_eq!(assess(&t), Outcome::Unknown);
        t.truth.producer = Producer::Fixture;
        assert_eq!(assess(&t), Outcome::Confirmed);
        t.truth.bytes = Finding::Absent;
        assert_eq!(assess(&t), Outcome::Unknown);
        t.truth.bytes = Finding::Different;
        assert_eq!(assess(&t), Outcome::Mismatch);
    }

    fn event(witness: &str, state: &str, reason: &str, ms: u64, gen: u64, seq: u64) -> Value {
        let t = (1 + ms) * MS;
        json!({"witness":witness, "state":state, "reason":reason, "from_100ns":t, "to_100ns":t,
            "available_100ns":t, "source_attempt":1, "generation":gen, "sequence":seq})
    }

    fn raw_trial(events: Vec<Value>, screen_reads: usize, file_reads: usize) -> Trial {
        let (_, a) = documents();
        let mut r = a["rows"][0].clone();
        r["started_100ns"] = json!(MS);
        r["ended_100ns"] = json!(MS + HORIZON);
        r["stop"] = json!("ObservationWindowEnded");
        r["dispatched"] = json!(1);
        r["opens"] = json!(1);
        r["screen_reads"] = json!(screen_reads);
        r["file_reads"] = json!(file_reads);
        r["events"] = json!(events);
        serde_json::from_value(r).unwrap()
    }

    #[test]
    fn receipt_cannot_keep_a_stale_qualified_state_at_finish() {
        let mut events = vec![event("Screen", "Unknown", "CaptureOpened", 0, 0, 0)];
        for (i, ms) in [100, 550, 1000, 1450].into_iter().enumerate() {
            events.push(event(
                "Screen",
                if i == 3 { "Confirmed" } else { "Pending" },
                "MatchesExpected",
                ms,
                1,
                i as u64 + 1,
            ));
        }
        events.push(event("Screen", "Unknown", "CaptureGap", 2500, 1, 4));
        events.push(event(
            "Screen",
            "Unknown",
            "ObservationWindowEnded",
            5500,
            1,
            4,
        ));
        events.push(event(
            "File",
            "Unknown",
            "ObservationWindowEnded",
            5500,
            0,
            0,
        ));
        assert!(timeline(&raw_trial(events.clone(), 4, 0)).is_ok());
        events.remove(5);
        events[5]["state"] = json!("Confirmed");
        assert!(timeline(&raw_trial(events, 4, 0)).is_err());
    }

    #[test]
    fn full_capture_vetoes_a_real_late_gap_after_sampled_agreement() {
        let mut events = vec![event("Screen", "Unknown", "CaptureOpened", 0, 0, 0)];
        for i in 0..5 {
            let ms = 3250 + 500 * i;
            let state = if i >= 3 { "Confirmed" } else { "Pending" };
            events.push(event("Screen", state, "MatchesExpected", ms, 1, i + 1));
            events.push(event("File", state, "MatchesExpected", ms + 50, 1, i + 1));
        }
        events.push(event(
            "Screen",
            "Confirmed",
            "ObservationWindowEnded",
            5500,
            1,
            5,
        ));
        events.push(event(
            "File",
            "Confirmed",
            "ObservationWindowEnded",
            5500,
            1,
            5,
        ));
        assert_eq!(
            timeline(&raw_trial(events.clone(), 5, 5))
                .unwrap()
                .full_sampled_finding,
            Some(Outcome::Confirmed)
        );
        let last = events.len() - 2;
        events[last]["state"] = json!("Unknown");
        events.insert(last, event("Screen", "Unknown", "SourceLost", 5400, 1, 5));
        assert_eq!(
            timeline(&raw_trial(events, 5, 5))
                .unwrap()
                .full_sampled_finding,
            None
        );
    }

    #[test]
    fn receipt_enforces_capture_open_generation_and_delivery_freshness() {
        let opening = event("Screen", "Unknown", "CaptureOpened", 0, 0, 0);
        let sample = event("Screen", "Pending", "MatchesExpected", 5200, 1, 1);
        let last = event("Screen", "Unknown", "ObservationWindowEnded", 5500, 1, 1);
        let file = event("File", "Unknown", "ObservationWindowEnded", 5500, 0, 0);
        let good = vec![opening, sample, last, file];
        assert!(timeline(&raw_trial(good.clone(), 1, 0)).is_ok());
        let mut changed = good.clone();
        changed[0] = event("Screen", "Unknown", "CaptureOpened", 5200, 0, 0);
        assert!(timeline(&raw_trial(changed, 1, 0)).is_err());
        let mut changed = good.clone();
        changed.insert(
            1,
            event("Screen", "Unknown", "GenerationChanged", 5100, 0, 0),
        );
        assert!(timeline(&raw_trial(changed, 1, 0)).is_err());
        let mut changed = good.clone();
        changed[1]["available_100ns"] = json!(MS + HORIZON);
        assert!(timeline(&raw_trial(changed, 1, 0)).is_err());
        let mut changed = good;
        changed[1]["from_100ns"] = json!(4_400 * MS);
        changed[1]["to_100ns"] = json!(4_400 * MS);
        assert!(timeline(&raw_trial(changed, 1, 0)).is_err());
    }

    #[test]
    fn file_sample_after_unavailable_requires_a_new_read_and_new_revision() {
        let good = vec![
            event("Screen", "Unknown", "CaptureOpened", 0, 0, 0),
            event("File", "Pending", "MatchesExpected", 4600, 1, 1),
            event("File", "Unknown", "Unreadable", 4920, 1, 2),
            event("File", "Pending", "MatchesExpected", 5250, 2, 3),
            event("Screen", "Unknown", "ObservationWindowEnded", 5500, 0, 0),
            event("File", "Unknown", "ObservationWindowEnded", 5500, 2, 3),
        ];
        for reason in ["Unreadable", "UnpublishedMatch", "UnpublishedDifference"] {
            let mut rows = good.clone();
            rows[2]["reason"] = json!(reason);
            assert!(timeline(&raw_trial(rows.clone(), 0, 3)).is_ok());
            let mut changed = rows.clone();
            changed[3]["generation"] = json!(1);
            assert!(timeline(&raw_trial(changed, 0, 3)).is_err());
            rows[3]["sequence"] = json!(2);
            assert!(timeline(&raw_trial(rows, 0, 3)).is_err());
        }
    }
}
