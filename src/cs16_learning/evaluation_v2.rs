//! Read-only qualification of a retained v2 panel against the engine witness.
use super::status_v2::{Assessment, REPORT_SCHEMA};
use super::{
    adaptive::{self, CandidateV2, PracticeReceipt},
    observation::{self, Attempt, Row},
    qualification::{improvement, Metrics},
    store, *,
};
use std::io::{BufReader, Read};
#[path = "route_advisor.rs"]
mod route_advisor;

const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];
const TRIALS: usize = STARTS * 3;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Options {
    nodes: [u16; 2],
    travel: [u32; 2],
    team: u8,
    goal: u8,
}

#[derive(Clone, Copy)]
struct Decision {
    arm: usize,
    options: [u16; 2],
    travel: [u32; 2],
    actual: u16,
    costs: [f32; 4],
}

impl Decision {
    fn parse(fields: &[&str]) -> Option<Self> {
        let [arm, primary, alternative, first, second, actual, b1, b2, c1, c2] = fields else {
            return None;
        };
        let decision = Self {
            arm: arm.parse().ok()?,
            options: [primary.parse().ok()?, alternative.parse().ok()?],
            travel: [first.parse().ok()?, second.parse().ok()?],
            actual: actual.parse().ok()?,
            costs: [
                b1.parse().ok()?,
                b2.parse().ok()?,
                c1.parse().ok()?,
                c2.parse().ok()?,
            ],
        };
        (decision.arm <= 2
            && decision.options[0] != decision.options[1]
            && decision.options.iter().all(|id| (1..=256).contains(id))
            && decision.options.contains(&decision.actual)
            && decision.travel[0] <= decision.travel[1]
            && decision.travel[1] <= 250_000
            && decision.costs.iter().all(|v| v.is_finite()))
        .then_some(decision)
    }

    fn inputs(self, row: Row) -> Options {
        Options {
            nodes: self.options,
            travel: self.travel,
            team: row.team,
            goal: row.goal,
        }
    }

    fn validate(self, row: Row, candidate: &CandidateV2) -> Option<(bool, bool)> {
        let index = usize::from(self.options[1] == self.actual);
        if self.actual != row.selected
            || i32::from(self.options[1 - index]) != row.alternative
            || self.travel[index] != row.travel
            || self.travel[1 - index] as i32 != row.alternate_travel
        {
            return None;
        }
        let context = self.inputs(row);
        let empirical = empirical_costs(context, candidate);
        let neural = if self.arm == 2 {
            neural_costs(context, &candidate.scorer, empirical)
        } else {
            empirical
        };
        if empirical
            .into_iter()
            .chain(neural)
            .zip(self.costs)
            .any(|(a, b)| !a.is_finite() || (a - b).abs() > 0.04)
        {
            return None;
        }
        // Verify the exact tie break on the recorded game-side scores.
        let b = usize::from(self.costs[1] < self.costs[0]);
        let c = usize::from(self.costs[3] < self.costs[2]);
        let expected = [0, b, c][self.arm];
        (index == expected).then_some((self.arm == 1 && b != 0, self.arm == 2 && c != b))
    }
}

fn empirical_costs(options: Options, candidate: &CandidateV2) -> [f32; 2] {
    std::array::from_fn(|i| {
        let key = Key {
            team: options.team,
            goal: options.goal,
            option: options.nodes[i],
        };
        let penalty = candidate
            .experience
            .iter()
            .find(|e| e.key == key)
            .map_or(0, |e| e.penalty());
        options.travel[i] as f32 + 0.0256 * f32::from(penalty)
    })
}

fn neural_costs(options: Options, scorer: &Scorer, empirical: [f32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| {
        let x = [
            options.travel[i].min(4096) as f32 / 4096.0,
            f32::from(options.team - 1),
            f32::from(options.goal - 1),
            0.0,
            0.0,
        ];
        empirical[i] - 64.0 * scorer.forward(x).1.clamp(-1.0, 1.0)
    })
}

#[derive(Default)]
struct Witness {
    arms: BTreeMap<u32, (usize, u32, u32)>,
    decisions: BTreeMap<Attempt, Decision>,
    arrivals: BTreeSet<Attempt>,
}

fn arrival(fields: &[&str]) -> bool {
    if fields.len() != 6 {
        return false;
    }
    let Ok(v) = fields
        .iter()
        .map(|s| s.parse::<f64>())
        .collect::<std::result::Result<Vec<_>, _>>()
    else {
        return false;
    };
    v.iter().all(|x| x.is_finite() && x.abs() <= 16_384.0)
        && (0..3).map(|i| (v[i] - v[i + 3]).powi(2)).sum::<f64>() <= 35.01_f64.powi(2)
}

fn scan(reader: impl std::io::BufRead, session: &str, identity: &str) -> Result<Witness> {
    let mut witness = Witness::default();
    let mut last_start: Option<Attempt> = None;
    let (mut legacy, mut multiple_actors) = (false, false);
    observation::for_line(reader, 4096, |line| {
        let Some((_, payload)) = line
            .strip_prefix("L ")
            .and_then(|line| line.split_once(": "))
        else {
            return Ok(());
        };
        let fields: Vec<_> = payload.split_ascii_whitespace().take(18).collect();
        match fields.as_slice() {
            ["RC_APPROACH_START", bound, fields @ ..] if *bound == session => {
                let start = Attempt::parse(fields).ok_or("invalid decision start")?;
                multiple_actors |= last_start.is_some_and(|prev| prev.userid != start.userid);
                last_start = Some(start);
            }
            ["RC_V2_ARM", bound, trial, arm, round, life, candidate] => {
                let trial = trial.parse::<u32>()?;
                let arm = arm.parse::<usize>()?;
                if *bound != session
                    || *candidate != identity
                    || !(1..=TRIALS as u32).contains(&trial)
                    || trial as usize != witness.arms.len() + 1
                    || arm
                        != ORDERS[((trial - 1) as usize / 3) % ORDERS.len()]
                            [(trial - 1) as usize % 3]
                    || witness
                        .arms
                        .insert(trial, (arm, round.parse()?, life.parse()?))
                        .is_some()
                {
                    return Err("unbound, duplicated or out-of-order held-out arm".into());
                }
            }
            [tag @ ("RC_V2_DECISION" | "RC_V2_ACTOR_DECISION"), bound, fields @ .., candidate] => {
                let (key, decision) = if *tag == "RC_V2_DECISION" {
                    // The original producer recorded one actor and wrote the
                    // decision immediately after its start. Never guess a slot.
                    legacy = true;
                    let [round, life, sequence, values @ ..] = fields else {
                        return Err("invalid legacy decision".into());
                    };
                    let start = last_start.ok_or("legacy decision without a start")?;
                    if (start.round, start.life, start.sequence)
                        != (round.parse()?, life.parse()?, sequence.parse()?)
                    {
                        return Err("legacy decision outside its start".into());
                    }
                    (start, values)
                } else {
                    let (key, values) =
                        fields.split_at_checked(4).ok_or("missing actor identity")?;
                    (
                        Attempt::parse(key).ok_or("invalid decision identity")?,
                        values,
                    )
                };
                if *bound != session
                    || *candidate != identity
                    || witness
                        .decisions
                        .insert(
                            key,
                            Decision::parse(decision).ok_or("invalid decision trace")?,
                        )
                        .is_some()
                    || witness.decisions.len() > 2048
                {
                    return Err("unbound, duplicate or oversized held-out decisions".into());
                }
            }
            ["RC_V2_ARRIVAL", bound, round, life, actor, sequence, coords @ ..] => {
                let attempt = Attempt::parse(&[round, life, actor, sequence])
                    .ok_or("invalid arrival identity")?;
                if *bound != session
                    || !arrival(coords)
                    || !witness.arrivals.insert(attempt)
                    || witness.arrivals.len() > 2048
                {
                    return Err("unbound, duplicate or invalid arrival witness".into());
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    if legacy && multiple_actors {
        return Err("legacy decisions require a single actor".into());
    }
    Ok(witness)
}

#[derive(Clone, Copy, Default)]
enum TrialCoverage {
    #[default]
    MissingFirstEvidence,
    Interrupted(u32),
    MissingDecisionTrace,
    InconsistentIdentityOrArrival,
    ScoreOrChoiceMismatch,
    Paired,
}

#[derive(Default, serde::Serialize)]
struct ArmCoverage {
    missing_first_evidence: u32,
    interrupted_by_replan: u32,
    interrupted_by_goal_change: u32,
    interrupted_by_life_end: u32,
    missing_decision_trace: u32,
    inconsistent_identity_or_arrival: u32,
    score_or_choice_mismatch: u32,
    paired: u32,
}

impl ArmCoverage {
    fn record(&mut self, disposition: TrialCoverage) {
        *match disposition {
            TrialCoverage::MissingFirstEvidence => &mut self.missing_first_evidence,
            TrialCoverage::Interrupted(6) => &mut self.interrupted_by_replan,
            TrialCoverage::Interrupted(7) => &mut self.interrupted_by_goal_change,
            TrialCoverage::Interrupted(8) => &mut self.interrupted_by_life_end,
            TrialCoverage::Interrupted(_) => &mut self.missing_first_evidence,
            TrialCoverage::MissingDecisionTrace => &mut self.missing_decision_trace,
            TrialCoverage::InconsistentIdentityOrArrival => {
                &mut self.inconsistent_identity_or_arrival
            }
            TrialCoverage::ScoreOrChoiceMismatch => &mut self.score_or_choice_mismatch,
            TrialCoverage::Paired => &mut self.paired,
        } += 1;
    }
}

#[derive(PartialEq)]
pub(super) enum Output {
    Compare,
    Record,
    Advisor,
}

pub(super) fn report(ledger: &Path, evidence: &Path, output: Output) -> Result<()> {
    let run = PracticeReceipt::read(evidence, "approach-evaluation.json")?;
    let (identity, candidate) = adaptive::verified_candidate(ledger, evidence, &run.session)?;
    let train = PracticeReceipt::read(evidence, "approach-collection.json")?;
    if run.acquisition_only
        || run.planned as usize != TRIALS
        || !run.state.eq("evaluation_captured")
        || run.terminal as usize != TRIALS
        || !(0.0..=725.0).contains(&run.spent_s)
        || store::safe_file(&evidence.join("evaluation.owner"), 128)?.is_none()
        || run.candidate.as_deref() != Some(identity.as_str())
        || run.withheld_starts_sha256 != train.withheld_starts_sha256
        || run.protocol_sha256 != train.protocol_sha256
        || run.opponent_sha256 != train.opponent_sha256
        || run.parent_controller_sha256.to_ascii_lowercase() != candidate.controller
    {
        return Err("no complete compatible held-out evaluation".into());
    }

    let server = run.stage.join("s");
    let game = server.join("cstrike");
    let lobby = game.join("addons/reflex-lobby");
    let cohort = observation::panel(&lobby.join("learning"))?;
    if !cohort.completed_panel
        || cohort.campaign_completed
        || cohort.session != run.session
        || cohort.map != candidate.map
        || cohort.routes != candidate.routes
        || cohort.routes != adaptive::fixed_routes(&lobby)?
        || cohort.map != adaptive::sha_bytes(&game.join("maps/de_dust2.bsp"), 64 << 20)?
        || cohort.behavior != run.fixture_module_sha256
        || cohort.behavior
            != adaptive::sha_bytes(
                &game.join("addons/amxmodx/plugins/reflexcore_lobby.amxx"),
                2 << 20,
            )?
        || run.opponent_sha256.to_ascii_lowercase()
            != adaptive::sha_bytes(&game.join("addons/yapb/bin/yapb.dll"), 8 << 20)?
    {
        return Err("held-out witnesses do not match the retained fixture".into());
    }

    let held = store::read_text(&evidence.join("withheld-starts.txt"), 8192)?
        .ok_or("missing withheld plan")?;
    let panel_file = lobby.join("practice-starts.txt");
    let scheduled = store::read_text(&panel_file, 8192)?.ok_or("missing scheduled identities")?;
    let expected: Vec<_> = held
        .lines()
        .enumerate()
        .flat_map(|(i, line)| {
            ORDERS[i % ORDERS.len()]
                .into_iter()
                .map(move |arm| format!("{line} {arm}"))
        })
        .collect();
    if expected.len() != TRIALS
        || !expected.iter().map(String::as_str).eq(scheduled.lines())
        || adaptive::sha_bytes(&panel_file, 8192)? != run.starts_sha256.to_ascii_lowercase()
    {
        return Err("the actual schedule differs from the frozen counterbalanced starts".into());
    }

    let log = store::safe_file(&server.join("qconsole.log"), 32 << 20)?
        .ok_or("missing owned engine log")?;
    let witness = scan(
        BufReader::new(log.take((32 << 20) + 1)),
        &run.session,
        &identity,
    )?;
    let mut arms: [Metrics; 3] = Default::default();
    let mut changed_empirical = 0;
    let mut changed_neural = 0;
    let mut reasons = Vec::new();
    let mut progress = [0_u32; 3];
    let mut replays = Vec::new();
    let mut dispositions = [TrialCoverage::default(); TRIALS];
    for (trial, reason) in cohort.first_interruptions {
        dispositions[(trial - 1) as usize] = TrialCoverage::Interrupted(reason);
    }
    for sample in cohort.eligible {
        let attempt = sample.row.attempt;
        let effect = sample.row.effect(sample.engaged);
        let Some(&(arm, round, life)) = witness.arms.get(&sample.start) else {
            continue;
        };
        let slot = (sample.start - 1) as usize;
        if (round, life) != (attempt.round, attempt.life)
            || effect.reached != witness.arrivals.contains(&attempt)
            || expected[slot].as_bytes()[0] + 1 - b'0' != sample.row.goal
        {
            dispositions[slot] = TrialCoverage::InconsistentIdentityOrArrival;
            continue;
        }
        let Some(decision) = witness.decisions.get(&attempt) else {
            dispositions[slot] = TrialCoverage::MissingDecisionTrace;
            continue;
        };
        if decision.arm != arm {
            dispositions[slot] = TrialCoverage::InconsistentIdentityOrArrival;
            continue;
        }
        if let Some((empirical, neural)) = decision.validate(sample.row, &candidate) {
            if output == Output::Advisor && arm == 2 {
                replays.push((sample.row, *decision));
            }
            dispositions[slot] = TrialCoverage::Paired;
            arms[arm].add(effect);
            progress[arm] += u32::from(effect.progress_bp);
            changed_empirical += u32::from(empirical);
            changed_neural += u32::from(neural);
        } else {
            dispositions[slot] = TrialCoverage::ScoreOrChoiceMismatch;
        }
    }
    if output == Output::Advisor {
        return route_advisor::replay(&identity, &run.session, &candidate, &replays);
    }
    let mut coverage: [ArmCoverage; 3] = Default::default();
    for (slot, disposition) in dispositions.into_iter().enumerate() {
        let arm = ORDERS[(slot / 3) % ORDERS.len()][slot % 3];
        coverage[arm].record(disposition);
    }
    let complete = witness.arms.len() == TRIALS && arms.iter().all(|m| m.observed == STARTS);
    if !complete {
        reasons.push("missing or inconsistent executed decisions or outcomes");
    }
    let gate = |base, proposed, changed| {
        if !complete {
            "INCOMPLETE"
        } else if improvement(base, proposed) && changed > 0 {
            "PASS"
        } else {
            "FAIL"
        }
    };
    let assessment = Assessment {
        schema: REPORT_SCHEMA.into(),
        candidate: identity.clone(),
        experience_vs_baseline: gate(&arms[0], &arms[1], changed_empirical).into(),
        neural_vs_experience: gate(&arms[1], &arms[2], changed_neural).into(),
        changed_empirical,
        changed_neural,
        observed: arms.each_ref().map(|m| m.observed),
    };
    if output == Output::Record {
        let path = store::root(ledger)?;
        store::atomic(
            &path.join("latest-v2-assessment.json"),
            &serde_json::to_vec(&assessment)?,
        )?;
    }
    println!(
        "{}",
        serde_json::json!({
            "schema":REPORT_SCHEMA,"candidate":identity,"session":run.session,
            "arms":arms,"coverage_by_scheduled_arm":coverage,
            "progress_bp_sum":progress,"expected_per_arm":STARTS,"reasons":reasons,
            "experience_vs_baseline":assessment.experience_vs_baseline,
            "neural_vs_experience":assessment.neural_vs_experience,
            "changed_empirical":changed_empirical,"changed_neural":changed_neural,
        "recorded_engine_decisions":witness.decisions.len(),
        "recorded_neural_decisions":witness.decisions.values().filter(|d| d.arm==2).count(),
        "raw_neural_score_changes":witness.decisions.values()
            .filter(|d| d.arm==2 && d.costs[..2] != d.costs[2..]).count(),
        "raw_neural_ranking_changes":witness.decisions.values()
            .filter(|d| d.arm==2 && (d.costs[1] < d.costs[0]) != (d.costs[3] < d.costs[2])).count(),
        "activated":false
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn legacy_decisions_cannot_serve_two_actors_with_the_same_sequence() {
        let start = "L x: RC_APPROACH_START session 2 3 19 1\n";
        let choice = "L x: RC_V2_DECISION session 2 3 1 0 2 3 20 30 2 20 30 20 30 candidate\n";
        let second = start.replace(" 19 ", " 20 ");
        let read = |s: &str| scan(Cursor::new(s.as_bytes()), "session", "candidate");
        assert!(read(&format!("{start}{choice}")).is_ok());
        assert!(read(&format!("{start}{second}{choice}")).is_err());
        assert!(read(&format!("{start}{choice}{second}")).is_err());
        assert!(read(choice).is_err());
        assert!(read(&format!("{second}{}", choice.replace("2 3 1 0", "2 4 1 0"))).is_err());

        let typed = |actor| {
            choice.replace(
                "DECISION session 2 3",
                &format!("ACTOR_DECISION session 2 3 {actor}"),
            )
        };
        let both = read(&format!("{start}{second}{}{}", typed(19), typed(20))).unwrap();
        assert_eq!(
            both.decisions.keys().map(|k| k.userid).collect::<Vec<_>>(),
            [19, 20]
        );
        assert!(read(&format!("{start}{}{}", typed(19), typed(19))).is_err());
        assert!(read(&format!("{start}{}", typed(0))).is_err());
    }

    #[test]
    fn arrival_rejects_skipped_coordinates_and_non_finite_values() {
        assert!(arrival(&["1", "2", "3", "1", "2", "4"]));
        assert!(!arrival(&["1", "2", "junk", "3", "1", "2", "4"]));
        assert!(!arrival(&["NaN", "2", "3", "1", "2", "4"]));
        assert!(!arrival(&["1", "2", "3", "1", "2", "40"]));
    }

    #[test]
    fn held_out_order_and_bound_scope_are_enforced() {
        let text =
            "L x: RC_V2_ARM session 1 0 2 3 candidate\nL x: RC_V2_ARM session 2 1 4 5 candidate\n";
        assert_eq!(
            scan(Cursor::new(text), "session", "candidate")
                .unwrap()
                .arms
                .len(),
            2
        );
        for bad in [
            text.replace(" 2 1 ", " 2 2 "),
            text.replace(" 2 1 ", " 1 1 "),
            text.replace("candidate", "foreign"),
        ] {
            assert!(scan(Cursor::new(bad), "session", "candidate").is_err());
        }
        assert!(arrival(&["10", "0", "0", "20", "0", "0"]));
        assert!(!arrival(&["10", "0", "0", "10", "0", "40"]));
        assert!(!arrival(&["nan", "0", "0", "10", "0", "40"]));
    }
}
