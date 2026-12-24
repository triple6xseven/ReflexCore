//! Versioned multi-step receipt boundary. Reuses one-shot Owner and actual
//! independent byte verifier. The old single-step P0 Sample is not a valid
//! sequence training label: intermediate incompleteness is not terminal Stop.
use super::*;
const MAX_STEPS: u8 = 3;
const STEP_SCHEMA: &str = "owned-copy-step-v1";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Ready,
    Pending,
    Complete,
    Unknown,
    Interrupted,
    Exhausted,
}
#[derive(Debug)]
struct StepRecord {
    episode: u64,
    slot: u8,
    panel: Panel,
    decision: u64,
    chosen: u8,
    before: usize,
    after: Option<usize>,
    ticks: Option<u32>,
    writes: Option<u32>,
    eligible_train: bool,
    state: State,
    schema: &'static str,
}
struct RunPlan {
    panels: BTreeMap<u64, Panel>,
    consumed: BTreeSet<u64>,
    footprints: BTreeSet<(u64, u64)>,
}
impl RunPlan {
    fn new(entries: &[(u64, Panel)]) -> Result<Self> {
        let mut panels = BTreeMap::new();
        for &(id, p) in entries {
            if id == 0 || id > (u64::MAX >> 8) || panels.insert(id, p).is_some() {
                return Err("duplicate or out-of-range episode");
            }
        }
        if panels.is_empty() {
            return Err("empty manifest");
        }
        Ok(Self {
            panels,
            consumed: BTreeSet::new(),
            footprints: BTreeSet::new(),
        })
    }
    fn enroll(&mut self, id: u64, w: &Owned) -> Result<EpisodeOwner> {
        let panel = *self
            .panels
            .get(&id)
            .ok_or("episode absent from frozen manifest")?;
        let footprint = w.root_stamp()?;
        if self.consumed.contains(&id) || self.footprints.contains(&footprint) {
            return Err("episode or owned footprint already enrolled");
        }
        // Reserve both identities before acquiring the first observation.
        // Unique case IDs alone cannot partition reuse of one physical fixture.
        self.consumed.insert(id);
        self.footprints.insert(footprint);
        let initial = w.snapshot()?;
        if initial.root_id != footprint {
            return Err("episode footprint changed during enrollment");
        }
        let cases: Vec<_> = (0..MAX_STEPS)
            .map(|i| ((id << 8) | u64::from(i + 1), panel))
            .collect();
        let state = if initial.complete() == TWO {
            State::Complete
        } else {
            State::Ready
        };
        Ok(EpisodeOwner {
            id,
            panel,
            owner: Owner::new(&cases),
            last: initial,
            slot: 0,
            state,
            records: vec![],
        })
    }
}
struct EpisodeOwner {
    id: u64,
    panel: Panel,
    owner: Owner,
    last: Snapshot,
    slot: u8,
    state: State,
    records: Vec<StepRecord>,
}
impl EpisodeOwner {
    fn start(&mut self, w: &Owned, seq: u64, chosen: u8) -> Result<()> {
        if self.state != State::Ready {
            return Err("episode not ready");
        }
        match w.root_stamp() {
            Ok(id) if id != self.last.root_id => return Err("foreign episode root"),
            Err(_) => {
                self.state = State::Unknown;
                return Err("lost episode root");
            }
            _ => (),
        }
        match w.snapshot() {
            Ok(current) if current == self.last => (),
            _ => {
                self.state = State::Unknown;
                return Err("missing or unexpected state between verified decisions");
            }
        }
        if self.slot >= MAX_STEPS || self.last.complete() == TWO {
            return Err("terminal state");
        }
        let next = self.slot + 1;
        let id = (self.id << 8) | u64::from(next);
        self.owner.begin(w, id, id, self.panel, seq, chosen)?;
        self.slot = next;
        self.state = State::Pending;
        // Both independently sampled views must agree, not merely the first.
        if self
            .owner
            .pending
            .as_ref()
            .is_none_or(|bound| bound.before != self.last)
        {
            self.close(false)?;
            return Err("state changed while binding episode step");
        }
        Ok(())
    }
    fn dispatch(&mut self, w: &Owned, seq: u64, mode: Mode) -> Result<()> {
        if self.state != State::Pending {
            return Err("no episode pending action");
        }
        match w.root_stamp() {
            Ok(id) if id != self.last.root_id => return Err("foreign episode root"),
            Err(_) => {
                self.close(false)?;
                return Err("lost episode root before dispatch");
            }
            _ => (),
        }
        // Duplicate dispatch is rejected without erasing a legitimate
        // in-flight attempt. A consumed attempt without a known settlement
        // closes Unknown immediately; there is no retry on restored bytes.
        let result = self.owner.dispatch(w, seq, mode);
        if result.is_err() && self.owner.consumed_dispatch && self.owner.attempt.is_none() {
            self.close(false)?;
        }
        result
    }
    fn settle(&mut self, w: &Owned, post: u64) -> Result<()> {
        if self.state != State::Pending {
            return Err("no pending episode action");
        }
        match w.root_stamp() {
            Ok(id) if id != self.last.root_id => return Err("foreign episode settlement root"),
            Err(_) => {
                self.close(false)?;
                return Err("lost episode root before settlement");
            }
            _ => (),
        }
        let before = self.last.complete();
        let (receipt, snapshot, closed) = self.owner.settle_record(w, post)?;
        let (after, ticks, writes, eligible) = match (receipt.witness, snapshot, closed) {
            (Witness::Verified(outcome), Some(state), Closed::Training(_)) => {
                let completed = state.complete();
                self.last = state;
                self.state = if completed == TWO {
                    State::Complete
                } else if self.slot == MAX_STEPS {
                    State::Exhausted
                } else {
                    State::Ready
                };
                (
                    Some(completed),
                    Some((outcome.metrics[1] * 16.) as u32),
                    Some((outcome.metrics[2] * 48.).round() as u32),
                    true,
                )
            }
            (Witness::Verified(outcome), Some(state), Closed::VerifiedHoldout) => {
                let completed = state.complete();
                self.last = state;
                self.state = if completed == TWO {
                    State::Complete
                } else if self.slot == MAX_STEPS {
                    State::Exhausted
                } else {
                    State::Ready
                };
                (
                    Some(completed),
                    Some((outcome.metrics[1] * 16.) as u32),
                    Some((outcome.metrics[2] * 48.).round() as u32),
                    false,
                )
            }
            (Witness::Unknown, None, Closed::Unknown) => {
                self.state = State::Unknown;
                (None, None, None, false)
            }
            (Witness::Interrupted, None, Closed::Interrupted) => {
                self.state = State::Interrupted;
                (None, None, None, false)
            }
            _ => {
                self.state = State::Unknown;
                return Err("receipt and independent snapshot disagree");
            }
        };
        self.records.push(StepRecord {
            episode: self.id,
            slot: self.slot,
            panel: self.panel,
            decision: receipt.observed_decision.id,
            chosen: receipt.observed_decision.candidate,
            before,
            after,
            ticks,
            writes,
            eligible_train: eligible,
            state: self.state,
            schema: STEP_SCHEMA,
        });
        // This episode-specific horizon cannot contribute P0 Sample labels.
        assert!(self.owner.batch.0.is_empty());
        Ok(())
    }
    fn close(&mut self, interrupted: bool) -> Result<()> {
        if !matches!(self.state, State::Ready | State::Pending) {
            return Err("episode already terminal");
        }
        if self.state == State::Pending {
            let b = self
                .owner
                .pending
                .as_ref()
                .ok_or("lost pending reservation")?;
            let decision = b.decision.id;
            let chosen = b.decision.candidate;
            self.owner.close_unknown(interrupted)?;
            self.records.push(StepRecord {
                episode: self.id,
                slot: self.slot,
                panel: self.panel,
                decision,
                chosen,
                before: self.last.complete(),
                after: None,
                ticks: None,
                writes: None,
                eligible_train: false,
                state: if interrupted {
                    State::Interrupted
                } else {
                    State::Unknown
                },
                schema: STEP_SCHEMA,
            });
        }
        self.state = if interrupted {
            State::Interrupted
        } else {
            State::Unknown
        };
        Ok(())
    }
    fn eligible(&self) -> usize {
        self.records.iter().filter(|r| r.eligible_train).count()
    }
}
fn step(e: &mut EpisodeOwner, w: &Owned, seq: u64, chosen: u8, mode: Mode) {
    e.start(w, seq, chosen).unwrap();
    e.dispatch(w, seq + 1, mode).unwrap();
    e.settle(w, seq + 2).unwrap();
}
#[test]
fn two_actual_effects_are_one_episode_with_distinct_decision_ids() {
    let w = Owned::new([false, false]);
    let mut plan = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = plan.enroll(10, &w).unwrap();
    step(&mut e, &w, 10, 0, Mode::Copy);
    assert_eq!(e.state, State::Ready);
    assert_eq!(e.records[0].before, 0);
    assert_eq!(e.records[0].after, Some(1));
    assert_eq!(e.records[0].state, State::Ready);
    step(&mut e, &w, 20, 1, Mode::Copy);
    assert_eq!(e.state, State::Complete);
    assert_eq!(e.records[1].before, 1);
    assert_eq!(e.records[1].after, Some(2));
    assert_ne!(e.records[0].decision, e.records[1].decision);
    assert_eq!(e.eligible(), 2);
    assert!(e.owner.batch.0.is_empty());
    assert_eq!(w.snapshot().unwrap().complete(), 2);
    assert!(e.start(&w, 30, 0).is_err());
    assert!(plan.enroll(10, &w).is_err());
}
#[test]
fn whole_episode_holdout_preserves_same_panel_and_excludes_all_labels() {
    let w = Owned::new([false, false]);
    let mut plan = RunPlan::new(&[(10, Panel::TargetTest)]).unwrap();
    let mut e = plan.enroll(10, &w).unwrap();
    step(&mut e, &w, 10, 0, Mode::Copy);
    step(&mut e, &w, 20, 1, Mode::Copy);
    assert_eq!(e.state, State::Complete);
    assert!(e
        .records
        .iter()
        .all(|r| r.panel == Panel::TargetTest && !r.eligible_train));
    assert_eq!(e.eligible(), 0);
    assert!(plan.enroll(10, &w).is_err());
    assert!(plan.enroll(11, &w).is_err());
}
#[test]
fn known_no_progress_is_nonterminal_but_budget_remains_bounded() {
    let w = Owned::new([false, false]);
    let mut p = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = p.enroll(10, &w).unwrap();
    step(&mut e, &w, 10, 0, Mode::ObservedFailedAttempt);
    assert_eq!(e.state, State::Ready);
    assert_eq!(e.records[0].before, 0);
    assert_eq!(e.records[0].after, Some(0));
    step(&mut e, &w, 20, 1, Mode::Copy);
    step(&mut e, &w, 30, 0, Mode::ObservedFailedAttempt);
    assert_eq!(e.state, State::Exhausted);
    assert_eq!(e.eligible(), 3);
    assert!(e.start(&w, 40, 0).is_err());
    assert_eq!(w.snapshot().unwrap().complete(), 1);
}
#[test]
fn unknown_selected_effect_terminates_without_additional_label_or_write() {
    let w = Owned::new([false, false]);
    let mut p = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = p.enroll(10, &w).unwrap();
    step(&mut e, &w, 10, 0, Mode::Copy);
    e.start(&w, 20, 1).unwrap();
    e.dispatch(&w, 21, Mode::Copy).unwrap();
    fs::write(w.output(1), b"BAD!").unwrap();
    e.settle(&w, 22).unwrap();
    assert_eq!(e.state, State::Unknown);
    assert_eq!(e.eligible(), 1);
    assert_eq!(e.records[1].after, None);
    assert!(e.start(&w, 30, 1).is_err());
    assert_eq!(fs::read(w.output(1)).unwrap(), b"BAD!");
}
#[test]
fn interruption_consumes_pending_decision_and_stops_before_io() {
    let w = Owned::new([false, false]);
    let initial = w.snapshot().unwrap();
    let mut p = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = p.enroll(10, &w).unwrap();
    e.start(&w, 10, 0).unwrap();
    e.close(true).unwrap();
    assert_eq!(e.state, State::Interrupted);
    assert_eq!(e.eligible(), 0);
    assert_eq!(w.snapshot().unwrap(), initial);
    assert!(e.dispatch(&w, 11, Mode::Copy).is_err());
    assert!(e.start(&w, 20, 1).is_err());
}
#[test]
fn foreign_root_or_between_step_change_never_inherits_prior_receipt() {
    let w = Owned::new([false, false]);
    let foreign = Owned::new([false, true]);
    let mut p = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = p.enroll(10, &w).unwrap();
    step(&mut e, &w, 10, 0, Mode::Copy);
    assert!(e.start(&foreign, 20, 1).is_err());
    assert_eq!(e.state, State::Ready);
    replace_preserving_mtime(&w.output(1), b"ZZZZ");
    assert!(e.start(&w, 20, 1).is_err());
    assert_eq!(e.state, State::Unknown);
    assert_eq!(e.eligible(), 1);
    assert_eq!(fs::read(w.output(1)).unwrap(), b"ZZZZ");
}
#[test]
fn monotonic_step_identity_and_one_shot_admission_survive_no_progress() {
    let w = Owned::new([false, false]);
    let mut p = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = p.enroll(10, &w).unwrap();
    step(&mut e, &w, 10, 0, Mode::ObservedFailedAttempt);
    assert!(e.start(&w, 12, 1).is_err());
    e.start(&w, 13, 1).unwrap();
    e.dispatch(&w, 14, Mode::Copy).unwrap();
    assert!(e.dispatch(&w, 15, Mode::Copy).is_err());
    e.settle(&w, 16).unwrap();
    assert_eq!(e.records.len(), 2);
    assert_eq!(e.slot, 2);
    assert_eq!(e.records[1].chosen, 1);
}
#[test]
fn enrollment_is_unique_and_panel_is_frozen_before_dispatch() {
    let w = Owned::new([false, false]);
    assert!(RunPlan::new(&[(10, Panel::TargetAdapt), (10, Panel::TargetTest)]).is_err());
    let mut p = RunPlan::new(&[(10, Panel::SourceTest)]).unwrap();
    let e = p.enroll(10, &w).unwrap();
    assert_eq!(e.panel, Panel::SourceTest);
    assert!(p.enroll(10, &w).is_err());
    assert!(p.enroll(11, &w).is_err());
}
#[test]
fn step_horizon_is_not_p0_terminal_stopped_label() {
    let w = Owned::new([false, false]);
    let mut p = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = p.enroll(10, &w).unwrap();
    step(&mut e, &w, 10, 0, Mode::Copy);
    let r = &e.records[0];
    assert_eq!(r.schema, STEP_SCHEMA);
    assert_eq!(r.episode, 10);
    assert_eq!(r.slot, 1);
    assert_eq!(r.ticks, Some(1));
    assert_eq!(r.writes, Some(1));
    assert_eq!(r.state, State::Ready);
    assert!(r.eligible_train);
    assert!(e.owner.batch.0.is_empty());
}

#[test]
fn missing_between_step_observation_closes_episode_even_if_original_inode_restored() {
    let w = Owned::new([false, false]);
    let mut p = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = p.enroll(10, &w).unwrap();
    step(&mut e, &w, 10, 0, Mode::Copy);
    let selected = w.output(1);
    let saved = w.root.join("saved");
    fs::rename(&selected, &saved).unwrap();
    assert!(e.start(&w, 20, 1).is_err());
    assert_eq!(e.state, State::Unknown);
    fs::rename(&saved, &selected).unwrap();
    assert!(e.start(&w, 21, 1).is_err());
    assert_eq!(e.eligible(), 1);
}
#[test]
fn consumed_stale_dispatch_automatically_closes_no_retry() {
    let w = Owned::new([false, false]);
    let mut p = RunPlan::new(&[(10, Panel::TargetAdapt)]).unwrap();
    let mut e = p.enroll(10, &w).unwrap();
    e.start(&w, 10, 0).unwrap();
    replace_preserving_mtime(&w.output(1), b"ZZZZ");
    assert!(e.dispatch(&w, 11, Mode::Copy).is_err());
    assert_eq!(e.state, State::Unknown);
    replace_preserving_mtime(&w.output(1), b"0000");
    assert!(e.dispatch(&w, 12, Mode::Copy).is_err());
    assert!(e.start(&w, 13, 0).is_err());
    assert_eq!(e.eligible(), 0);
    assert_eq!(fs::read(w.output(0)).unwrap(), b"0000");
}

#[test]
fn one_owned_footprint_cannot_cross_train_holdout_even_under_distinct_ids() {
    let training = Owned::new([false, false]);
    let independent = Owned::new([false, false]);
    let mut p = RunPlan::new(&[
        (10, Panel::TargetAdapt),
        (11, Panel::TargetTest),
        (12, Panel::TargetTest),
    ])
    .unwrap();
    let mut e = p.enroll(10, &training).unwrap();
    assert!(p.enroll(11, &training).is_err());
    step(&mut e, &training, 10, 0, Mode::Copy);
    assert!(p.enroll(12, &training).is_err());
    let held = p.enroll(11, &independent).unwrap();
    assert_eq!(held.panel, Panel::TargetTest);
}
