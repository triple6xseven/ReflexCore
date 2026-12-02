//! Read-only qualification of a retained v2 panel against the engine witness.
use super::status_v2::{Assessment, REPORT_SCHEMA};
use super::{
    adaptive::{self, CandidateV2, PracticeReceipt},
    observation::{self, Attempt, Row},
    qualification::{improvement, Metrics},
    store, *,
};
use std::io::{BufReader, Read};

const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];
const TRIALS: usize = STARTS * 3;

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

    fn validate(self, row: Row, candidate: &CandidateV2) -> Option<(bool, bool)> {
        let index = usize::from(self.options[1] == self.actual);
        if self.actual != row.selected
            || i32::from(self.options[1 - index]) != row.alternative
            || self.travel[index] != row.travel
            || self.travel[1 - index] as i32 != row.alternate_travel
        {
            return None;
        }
        let empirical: [f32; 2] = std::array::from_fn(|i| {
            let key = Key {
                team: row.team,
                goal: row.goal,
                option: self.options[i],
            };
            let penalty = candidate
                .experience
                .iter()
                .find(|e| e.key == key)
                .map_or(0, |e| e.penalty());
            self.travel[i] as f32 + 0.0256 * f32::from(penalty)
        });
        let neural = if self.arm == 2 {
            std::array::from_fn(|i| {
                let x = [
                    self.travel[i].min(4096) as f32 / 4096.0,
                    f32::from(row.team - 1),
                    f32::from(row.goal - 1),
                    0.0,
                    0.0,
                ];
                empirical[i] - 64.0 * candidate.scorer.forward(x).1.clamp(-1.0, 1.0)
            })
        } else {
            empirical
        };
        if empirical
            .into_iter()
            .chain(neural)
            .zip(self.costs)
            .any(|(a, b)| (a - b).abs() > 0.04)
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

#[derive(Default)]
struct Witness {
    arms: BTreeMap<u32, (usize, u32, u32)>,
    decisions: BTreeMap<(u32, u32, u32), Decision>,
    arrivals: BTreeSet<Attempt>,
}

fn arrival(fields: &[&str]) -> bool {
    let v: Vec<f64> = fields.iter().filter_map(|s| s.parse().ok()).collect();
    v.len() == 6
        && v.iter().all(|x| x.is_finite() && x.abs() <= 16_384.0)
        && (0..3).map(|i| (v[i] - v[i + 3]).powi(2)).sum::<f64>() <= 35.01_f64.powi(2)
}

fn scan(reader: impl std::io::BufRead, session: &str, identity: &str) -> Result<Witness> {
    let mut witness = Witness::default();
    observation::for_line(reader, 4096, |line| {
        let Some((_, payload)) = line
            .strip_prefix("L ")
            .and_then(|line| line.split_once(": "))
        else {
            return Ok(());
        };
        let fields: Vec<_> = payload.split_ascii_whitespace().take(17).collect();
        match fields.as_slice() {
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
            ["RC_V2_DECISION", bound, round, life, sequence, decision @ .., candidate] => {
                let key = (round.parse()?, life.parse()?, sequence.parse()?);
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
    Ok(witness)
}

pub(super) fn report(ledger: &Path, evidence: &Path, record: bool) -> Result<()> {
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
    for sample in cohort.eligible {
        let attempt = sample.row.attempt;
        let effect = sample.row.effect(sample.engaged);
        let Some(&(arm, round, life)) = witness.arms.get(&sample.start) else {
            continue;
        };
        let key = (attempt.round, attempt.life, attempt.sequence);
        if (round, life) != (attempt.round, attempt.life)
            || effect.reached != witness.arrivals.contains(&attempt)
            || expected[(sample.start - 1) as usize].as_bytes()[0] + 1 - b'0' != sample.row.goal
        {
            continue;
        }
        let Some(decision) = witness.decisions.get(&key).filter(|d| d.arm == arm) else {
            continue;
        };
        if let Some((empirical, neural)) = decision.validate(sample.row, &candidate) {
            arms[arm].add(effect);
            progress[arm] += u32::from(effect.progress_bp);
            changed_empirical += u32::from(empirical);
            changed_neural += u32::from(neural);
        }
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
    if record {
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
            "arms":arms,"progress_bp_sum":progress,"expected_per_arm":STARTS,"reasons":reasons,
            "experience_vs_baseline":assessment.experience_vs_baseline,
            "neural_vs_experience":assessment.neural_vs_experience,
            "changed_empirical":changed_empirical,"changed_neural":changed_neural,
        "recorded_engine_decisions":witness.decisions.len(),
        "recorded_neural_decisions":witness.decisions.values().filter(|d| d.arm==2).count(),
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
