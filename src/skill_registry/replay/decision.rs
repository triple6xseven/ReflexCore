//! Mint and consume an in-process choice. The history reader can decode
//! application and phase names, never a choice or a settlement.
use crate::{
    skill_transfer::canonical_digest,
    transfer_lab::{Candidate, Episode, Observation, Outcome, Panel, Witness},
    Result,
};
use serde::{Deserialize, Serialize};

pub(super) const FRESH_US: u64 = 1_500_000;
pub(super) const HORIZON_US: u64 = 30_000_000;

// One monotonic clock per exercise. A new generation cannot turn an older
// read into new evidence, and writing the receipt consumes the same TTL.
pub(super) fn fresh(start: u64, now: u64) -> bool {
    now.checked_sub(start).is_some_and(|age| age < FRESH_US)
}

// Shared by acquisition and read-only audits. Inputs here are limited to
// the offer and its age. The resulting state cannot affect the inputs.
pub(super) fn features(age: u64, goal: u8, id: u8) -> [f32; 8] {
    [
        1.,
        0.,
        0.,
        1. - age as f32 / FRESH_US as f32,
        0.5,
        0.5,
        1.,
        if id == goal { 0. } else { 1. },
    ]
}

pub(super) fn metrics(before: State, after: State, elapsed: u64) -> [f32; 4] {
    [
        f32::from(before.matches - after.matches) / f32::from(before.matches),
        elapsed as f32 / HORIZON_US as f32,
        f32::from(after.case_changes + after.words_changes) / 2.,
        0., // requested filter settled, no pending operation
    ]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) enum Phase {
    Demonstrate,
    Teach,
    Source,
    Adapt,
    Retain,
    TargetCheck,
    ReopenTarget,
    NativeFind,
    ReopenSource,
    Stop,
    Stale,
    Revert,
}
impl Phase {
    pub fn outcome(self) -> &'static str {
        match self {
            Self::Teach | Self::Demonstrate => "learned",
            Self::Stale => "stale",
            Self::Stop => "interrupted",
            Self::Revert => "conflict",
            _ => "verified",
        }
    }

    pub fn teaching(self) -> bool {
        matches!(self, Self::Teach | Self::Demonstrate)
    }

    pub fn panel(self) -> Option<Panel> {
        match self {
            Self::Source => Some(Panel::SourceTrain),
            Self::Adapt => Some(Panel::TargetAdapt),
            Self::Retain => Some(Panel::SourceTest),
            Self::TargetCheck => Some(Panel::TargetTest),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) enum App {
    Forms,
    Wpf,
    WindowsFind,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scope {
    pub session: String,
    pub run: String,
    pub compatibility: String,
    pub generation: u8,
    pub app: App,
    pub phase: Phase,
    pub goal: u8,
    pub revision: u64,
    pub capsule: Option<String>,
    pub collect: bool,
}

impl Scope {
    pub fn id(&self) -> Result<String> {
        Ok(canonical_digest("reflexcore.replay.scope.v1", self)?)
    }
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Offer {
    pub scope: String,
    pub revision: u64,
    pub options: [u8; 2],
    pub selected: u8,
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Reply {
    pub scope: String,
    pub selection: String,
    pub revision: u64,
    pub selected: u8,
    pub outcome: String,
}

// The application counts matches with its own search implementation. The
// UIA actor neither computes these counts nor sends them over the pipe.
#[derive(Deserialize, Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct State {
    pub case_on: u8,
    pub words_on: u8,
    pub duplicate_on: u8,
    pub case_changes: u8,
    pub words_changes: u8,
    pub duplicate_changes: u8,
    pub has_duplicate: u8,
    pub first: i32,
    pub last: i32,
    pub count: u8,
    pub matches: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searches: Option<u8>,
    #[serde(default, skip_serializing)]
    pub deactivations: Option<u32>,
}

impl State {
    // Independent counts for the generated documents. No transcript or
    // filter text needs to cross the actor boundary.
    fn corpus(phase: Phase) -> (u8, u8, u8, u8) {
        match phase {
            Phase::Adapt => (88, 77, 55, 33),
            Phase::Retain => (64, 48, 24, 32),
            Phase::TargetCheck => (72, 45, 36, 18),
            Phase::ReopenTarget => (96, 72, 24, 48),
            Phase::NativeFind => (8, 7, 3, 4),
            Phase::ReopenSource => (56, 35, 21, 14),
            _ => (80, 70, 30, 40),
        }
    }

    pub fn initial(&self, phase: Phase) -> bool {
        let (count, matches, _, _) = Self::corpus(phase);
        self.count == count
            && self.matches == matches
            && self.case_on == 0
            && self.words_on == 0
            && self.case_changes == 0
            && self.words_changes == 0
            && self.duplicate_on == 0
            && self.duplicate_changes == 0
            && self.has_duplicate == 0
            && if phase == Phase::NativeFind {
                // No list in the Windows dialog. The owner must have
                // received one real Find Next request before the choice.
                self.searches == Some(1) && self.first == -1 && self.last == -1
            } else {
                self.searches.is_none()
                    && 0 <= self.first
                    && self.first <= self.last
                    && self.last < i32::from(count)
            }
    }
    pub fn confirms(self, id: u8, phase: Phase, after: State) -> bool {
        let mut expected = self.changed(id, phase);
        // Moving focus between Replay and the fixture is not a search effect.
        expected.deactivations = after.deactivations;
        after == expected
    }

    fn changed(mut self, id: u8, phase: Phase) -> Self {
        if phase == Phase::NativeFind {
            self.searches = Some(2);
        }
        if phase == Phase::Stale {
            self.has_duplicate = 1;
        } else {
            let reverted = phase == Phase::Revert;
            let (_, _, exact, whole) = Self::corpus(phase);
            let (on, changes, matches) = if id == 1 {
                (&mut self.case_on, &mut self.case_changes, exact)
            } else {
                (&mut self.words_on, &mut self.words_changes, whole)
            };
            *changes = if reverted { 2 } else { 1 };
            if !reverted {
                *on = 1;
                self.matches = matches;
            }
        }
        self
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Read {
    pub scope: String,
    pub environment: String,
    pub tick: u64,
    pub state: State,
}

// Labels 1 and 2 repeat across applications. Bind candidates to one
// independent read and its scope before dispatch. The observed teaching
// gesture has no preselected candidate.
#[derive(Debug, Serialize)]
pub(super) struct Candidates {
    observation: String,
    ids: [String; 2],
    selected: Option<String>,
}

impl Read {
    fn id(&self) -> Result<String> {
        Ok(canonical_digest("reflexcore.replay.read.v1", self)?)
    }

    pub fn candidates(&self, selected: u8) -> Result<Candidates> {
        let observation = self.id()?;
        let slot = |id: u8| canonical_digest("reflexcore.replay.option.v1", &(&observation, id));
        let ids = [slot(1)?, slot(2)?];
        let selected = match selected {
            0 => None,
            1 | 2 => Some(ids[usize::from(selected - 1)].clone()),
            _ => return Err("unsupported Replay candidate".into()),
        };
        Ok(Candidates {
            observation,
            ids,
            selected,
        })
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Provenance {
    run: String,
    session: String,
    generation: u8,
    candidates: Candidates,
    witness: String,
}

impl Provenance {
    pub fn bind(scope: &Scope, candidates: Candidates, after: &Read) -> Result<Self> {
        let witness = after.id()?;
        if candidates.observation == witness || after.scope != scope.id()? {
            return Err("missing independent Replay read".into());
        }
        Ok(Self {
            run: scope.run.clone(),
            session: scope.session.clone(),
            generation: scope.generation,
            candidates,
            witness,
        })
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Choice {
    pub scope: Scope,
    offer: Offer,
    before: Read,
    candidates: Candidates,
    observation: Option<Observation>,
    pub issued: u64,
}

impl Choice {
    pub fn reserve(scope: Scope, offer: Offer, before: Read, now: u64) -> Result<Self> {
        // A live demonstration reserves observation only. The operator's
        // choice is unknown until the hook and independent outcome agree.
        let valid_offer = if scope.phase == Phase::Demonstrate {
            scope.generation == 1 && offer.selected == 0
        } else {
            offer.options.contains(&offer.selected)
        };
        if scope.id()? != offer.scope
            || before.scope != offer.scope
            || scope.generation == 0
            || scope.goal != offer.selected
            || offer.options != [1, 2]
            || !valid_offer
            || scope.revision != offer.revision
            || (scope.revision == 0) != scope.phase.teaching()
            || !before.state.initial(scope.phase)
            || !fresh(before.tick, now)
        {
            return Err("unbound or stale replay choice".into());
        }
        // A fresh instance has no earlier progress or stalls. One toggle is
        // one unit of the two-filter effort and mutation budget. The user's
        // demonstrated intent resolves uncertainty, not the eventual result.
        let observation = scope
            .phase
            .panel()
            .filter(|panel| scope.collect && panel.is_training())
            .map(|panel| Observation {
                id: u64::from(scope.generation),
                panel,
                candidates: offer
                    .options
                    .iter()
                    .map(|&id| Candidate {
                        id,
                        legal: true,
                        features: features(now - before.tick, scope.goal, id),
                    })
                    .collect(),
            });
        if let Some(obs) = &observation {
            obs.validate()?;
        }
        let candidates = before.candidates(offer.selected)?;
        Ok(Self {
            scope,
            offer,
            before,
            candidates,
            observation,
            issued: now,
        })
    }

    pub fn id(&self) -> Result<String> {
        Ok(canonical_digest("reflexcore.replay.selection.v1", self)?)
    }

    pub fn observed_at(&self) -> u64 {
        self.before.tick
    }

    pub fn dispatchable_at(&self, now: u64) -> bool {
        now >= self.issued && fresh(self.observed_at(), now)
    }

    // Consume this selection. Nothing read from disk can reconstruct it.
    pub fn settle(self, reply: Reply, after: Read, stopped: bool) -> Result<Settlement> {
        let phase = self.scope.phase;
        let selection = self.id()?;
        let expected = phase.outcome();
        if stopped
            || self.offer.scope != reply.scope
            || after.scope != reply.scope
            || selection != reply.selection
            || !self.offer.options.contains(&reply.selected)
            || (phase != Phase::Demonstrate && reply.selected != self.offer.selected)
            || reply.revision == 0
            || (!phase.teaching() && reply.revision != self.scope.revision)
            || reply.outcome != expected
            || after.environment != self.before.environment
            || after.tick <= self.issued
            || after.tick - self.issued > HORIZON_US
            || !self
                .before
                .state
                .confirms(reply.selected, phase, after.state)
        {
            return Err("replay reply and independent effect did not agree".into());
        }
        let elapsed = after.tick - self.issued;
        let episode = self.observation.map(|observation| Episode {
            observation,
            chosen_id: reply.selected,
            witness: Witness::Verified(Outcome {
                metrics: metrics(self.before.state, after.state, elapsed),
            }),
        });
        let provenance = Provenance::bind(&self.scope, self.candidates, &after)?;
        Ok(Settlement {
            provenance,
            selection,
            selected: reply.selected,
            scope: self.scope,
            revision: reply.revision,
            disposition: reply.outcome,
            after,
            episode,
        })
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Settlement {
    pub provenance: Provenance,
    pub selection: String,
    pub selected: u8,
    pub scope: Scope,
    pub revision: u64,
    pub disposition: String,
    after: Read,
    episode: Option<Episode>,
}

impl Settlement {
    pub fn observed_at(&self) -> u64 {
        self.after.tick
    }

    pub fn effect(&self) -> Result<String> {
        Ok(canonical_digest("reflexcore.replay.effect.v1", self)?)
    }

    pub fn sample(&self, opted_in: bool) -> Result<Option<crate::transfer_lab::Sample>> {
        let Some(episode) = &self.episode else {
            return Ok(None);
        };
        if !opted_in || !episode.observation.panel.is_training() {
            return Ok(None);
        }
        if self.disposition != "verified" || self.provenance.candidates.selected.is_none() {
            return Err("unbound Replay example".into());
        }
        Ok(episode.training_sample()?)
    }
}
