use super::*;

const ALGORITHMS: [[Arm; 3]; 6] = [
    [Arm::A, Arm::B, Arm::C],
    [Arm::A, Arm::C, Arm::B],
    [Arm::B, Arm::A, Arm::C],
    [Arm::B, Arm::C, Arm::A],
    [Arm::C, Arm::A, Arm::B],
    [Arm::C, Arm::B, Arm::A],
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
enum Arm {
    A,
    B,
    C,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    id: u8,
    state_sha: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Freeze {
    schema: String,
    map_sha: String,
    training_sha: String,
    candidate_sha: String,
    opponent_sha: String,
    generator_sha: String,
    baseline_sha: String,
    experience_sha: String,
    combined_sha: String,
    starts: Vec<Start>,
}

impl Freeze {
    fn valid(&self, artifact: &Artifact) -> Result<bool> {
        let hashes = [
            &self.map_sha,
            &self.training_sha,
            &self.candidate_sha,
            &self.opponent_sha,
            &self.generator_sha,
            &self.baseline_sha,
            &self.experience_sha,
            &self.combined_sha,
        ];
        Ok(self.schema == STUDY
            && hashes.into_iter().all(|d| digest(d, 64))
            && self.map_sha == artifact.map_sha
            && self.training_sha == artifact.data_sha
            && self.baseline_sha == artifact.baseline_sha
            && self.candidate_sha == hash(artifact)?
            && self.experience_sha == hash(&(&self.baseline_sha, &artifact.experience))?
            && self.baseline_sha != self.experience_sha
            && self.combined_sha == hash(&(&self.experience_sha, &self.candidate_sha))?
            && self.starts.len() == STARTS
            && self
                .starts
                .iter()
                .enumerate()
                .all(|(i, s)| s.id as usize == i && digest(&s.state_sha, 64))
            && self
                .starts
                .iter()
                .map(|s| &s.state_sha)
                .collect::<BTreeSet<_>>()
                .len()
                == STARTS)
    }

    fn policy(&self, arm: Arm) -> &str {
        match arm {
            Arm::A => &self.baseline_sha,
            Arm::B => &self.experience_sha,
            Arm::C => &self.combined_sha,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResultSet {
    freeze_sha: String,
    campaign_ms: u32,
    trials: Vec<Trial>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trial {
    order: usize,
    start_id: u8,
    start_sha: String,
    arm: Arm,
    phase: Terminal,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
enum Terminal {
    Completed {
        episode: Identity,
        frozen_policy_after: String,
    },
    Interrupted,
}

#[derive(Default, Debug, Serialize)]
pub(super) struct Metrics {
    pub observed: usize,
    reached: usize,
    engaged: usize,
    stall_ms: u32,
    damage: u32,
}

impl Metrics {
    pub(super) fn add(&mut self, effect: Effect) {
        self.observed += 1;
        self.reached += usize::from(effect.reached);
        self.engaged += usize::from(effect.engaged);
        self.stall_ms += effect.stall_ms;
        self.damage += u32::from(effect.damage);
    }
}

pub(super) fn improvement(baseline: &Metrics, proposed: &Metrics) -> bool {
    let reduction = ((STARTS as u32) * 250).max(baseline.stall_ms.div_ceil(10));
    baseline.reached >= STARTS / 2
        && baseline.engaged >= STARTS / 3
        && proposed.reached >= baseline.reached
        && proposed.engaged >= baseline.engaged
        && proposed.damage <= baseline.damage
        && proposed.stall_ms + reduction <= baseline.stall_ms
}

#[derive(Debug, Serialize)]
struct Report {
    schema: &'static str,
    verdict: &'static str,
    experience_verdict: &'static str,
    starts: usize,
    trial_denominator: usize,
    failures: Vec<String>,
    arms: [Metrics; 3],
    paired: Vec<[Option<u32>; 3]>,
    max_horizon_ms: u32,
    promotion: &'static str,
}

fn index(arm: Arm) -> usize {
    match arm {
        Arm::A => 0,
        Arm::B => 1,
        Arm::C => 2,
    }
}

fn compare(
    manifest: &Freeze,
    evidence: &ResultSet,
    artifact: &Artifact,
    training: &[Episode],
    observations: &[Episode],
) -> Result<Report> {
    if !manifest.valid(artifact)? || evidence.freeze_sha != hash(manifest)? {
        return Err("unbound approach comparison".into());
    }
    if training.len() != TRAIN_EPISODES || hash(&training)? != artifact.data_sha {
        return Err("training receipt identity mismatch".into());
    }
    let trained: BTreeSet<_> = training.iter().map(|r| r.id.key()).collect();
    let mut available = BTreeMap::new();
    for (index, row) in observations.iter().enumerate() {
        if row.valid()
            && row.map_sha == manifest.map_sha
            && available.insert(row.id.key(), (index, row)).is_some()
        {
            return Err("duplicate engine outcome".into());
        }
    }
    let last_training = trained
        .iter()
        .filter_map(|key| available.get(key).map(|row| row.0))
        .max();
    let mut ordered_evidence = BTreeMap::new();
    let mut witnessed_ms = training
        .iter()
        .map(|row| row.effect.elapsed_ms)
        .sum::<u32>();
    let mut seen_starts = BTreeSet::new();
    let mut seen_episodes = BTreeSet::new();
    let mut failures = Vec::new();
    let mut arms: [Metrics; 3] = Default::default();
    let mut paired = vec![[None; 3]; STARTS];
    if evidence.campaign_ms == 0 || evidence.campaign_ms > 3_600_000 {
        failures.push("campaign deadline missing or exceeded".into());
    }
    if evidence.trials.len() > STARTS * 3 {
        return Err("comparison exceeded 36 evaluation trials".into());
    }
    for trial in &evidence.trials {
        let ordinal = trial.start_id as usize;
        if ordinal >= STARTS
            || trial.order >= 3
            || trial.start_sha != manifest.starts[ordinal].state_sha
            || ALGORITHMS[ordinal % ALGORITHMS.len()][trial.order] != trial.arm
            || !seen_starts.insert((trial.start_id, trial.arm))
        {
            return Err("foreign, duplicate or unbalanced trial".into());
        }
        let Terminal::Completed {
            episode,
            frozen_policy_after,
        } = &trial.phase
        else {
            failures.push(format!(
                "start {} arm {:?} interrupted",
                trial.start_id, trial.arm
            ));
            continue;
        };
        let key = episode.key();
        let policy = manifest.policy(trial.arm);
        if frozen_policy_after != policy
            || trained.contains(&key)
            || !seen_episodes.insert(key.clone())
        {
            return Err("mutated policy or reused evaluation episode".into());
        }
        let Some((observed_index, row)) = available.get(&key) else {
            failures.push(format!(
                "start {} arm {:?} missing outcome",
                trial.start_id, trial.arm
            ));
            continue;
        };
        if row.behavior != policy {
            return Err("engine behavior-policy identity mismatch".into());
        }
        if last_training.is_some_and(|last| *observed_index <= last) {
            return Err("evaluation receipt precedes training freeze".into());
        }
        ordered_evidence.insert((trial.start_id, trial.order), *observed_index);
        witnessed_ms += row.effect.elapsed_ms;
        arms[index(trial.arm)].add(row.effect);
        paired[ordinal][index(trial.arm)] = Some(row.effect.stall_ms);
    }
    for start in 0..STARTS {
        for arm in [Arm::A, Arm::B, Arm::C] {
            if !seen_starts.contains(&(start as u8, arm)) {
                failures.push(format!("start {start} arm {arm:?} missing"));
            }
        }
    }
    if !ordered_evidence.values().copied().is_sorted() {
        return Err("engine log differs from the frozen arm order".into());
    }
    if evidence.campaign_ms < witnessed_ms {
        failures.push("claimed campaign time is shorter than witnessed trials".into());
    }
    let complete = failures.is_empty() && arms.iter().all(|a| a.observed == STARTS);
    let status = |better| {
        if !complete {
            "INCOMPLETE"
        } else if better {
            "PASS"
        } else {
            "FAIL"
        }
    };
    Ok(Report {
        schema: "reflexcore.cs16.approach-comparison.v1",
        verdict: status(improvement(&arms[1], &arms[2])),
        experience_verdict: status(improvement(&arms[0], &arms[1])),
        starts: STARTS,
        trial_denominator: STARTS * 3,
        failures,
        arms,
        paired,
        max_horizon_ms: HORIZON_MS,
        promotion: "inspection_only",
    })
}

pub(super) fn report(root: &Path, plan: &Path, outcomes: &Path) -> Result<()> {
    let path = store::root(root)?;
    let freeze: Freeze = store::json_file(plan, 16_384)?;
    if !digest(&freeze.candidate_sha, 64) {
        return Err("unknown candidate identity".into());
    }
    let artifacts =
        store::load_artifact(&path, &freeze.candidate_sha)?.ok_or("candidate is unavailable")?;
    let receipts: ResultSet = store::json_file(outcomes, 32_768)?;
    let rows = store::observed_rows(&path, &freeze.map_sha)?;
    let training: Vec<_> = rows
        .iter()
        .filter(|row| row.behavior == freeze.baseline_sha)
        .take(TRAIN_EPISODES)
        .cloned()
        .collect();
    println!(
        "{}",
        serde_json::to_string(&compare(&freeze, &receipts, &artifacts, &training, &rows)?)?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::episodes;
    use super::*;

    fn fixture() -> (Freeze, ResultSet, Artifact, Vec<Episode>, Vec<Episode>) {
        let training = episodes();
        let artifact = fit_rows(&training, || false).unwrap();
        let baseline_sha = "1".repeat(64);
        let experience_sha = hash(&(&baseline_sha, &artifact.experience)).unwrap();
        let candidate_sha = hash(&artifact).unwrap();
        let combined_sha = hash(&(&experience_sha, &candidate_sha)).unwrap();
        let freeze = Freeze {
            schema: STUDY.into(),
            map_sha: "a".repeat(64),
            training_sha: artifact.data_sha.clone(),
            candidate_sha,
            baseline_sha,
            experience_sha,
            combined_sha,
            opponent_sha: "a".repeat(64),
            generator_sha: "b".repeat(64),
            starts: (0..STARTS)
                .map(|id| Start {
                    id: id as u8,
                    state_sha: format!("{:064x}", id + 1),
                })
                .collect(),
        };
        let mut results = ResultSet {
            freeze_sha: hash(&freeze).unwrap(),
            campaign_ms: 600_000,
            trials: Vec::new(),
        };
        let mut observations = Vec::new();
        for start in 0..STARTS {
            for (order, arm) in ALGORITHMS[start % 6].into_iter().enumerate() {
                let mut row = training[start].clone();
                row.id.session = "c".repeat(32);
                row.id.sequence = (start * 3 + order + 1) as u32;
                row.behavior = freeze.policy(arm).into();
                row.effect = Effect {
                    elapsed_ms: 8_000,
                    progress_bp: 10_000,
                    stall_ms: [2_000, 1_450, 900][index(arm)],
                    damage: 24,
                    reached: true,
                    engaged: true,
                };
                results.trials.push(Trial {
                    order,
                    start_id: start as u8,
                    start_sha: freeze.starts[start].state_sha.clone(),
                    arm,
                    phase: Terminal::Completed {
                        episode: row.id.clone(),
                        frozen_policy_after: row.behavior.clone(),
                    },
                });
                observations.push(row);
            }
        }
        (freeze, results, artifact, training, observations)
    }

    #[test]
    fn exact_three_arm_evidence_separates_experience_and_scorer() {
        let (freeze, results, artifact, training, mut observed) = fixture();
        assert_eq!(
            compare(&freeze, &results, &artifact, &training, &observed)
                .unwrap()
                .verdict,
            "PASS"
        );
        for row in &mut observed {
            if row.behavior == freeze.combined_sha {
                row.effect.stall_ms = 1_450;
            }
        }
        let report = compare(&freeze, &results, &artifact, &training, &observed).unwrap();
        assert_eq!(report.verdict, "FAIL");
        assert_eq!(report.experience_verdict, "PASS");
    }

    #[test]
    fn incomplete_disjoint_policy_and_scenario_guardrails() {
        let (freeze, mut results, artifact, training, mut observed) = fixture();
        results.trials[0].phase = Terminal::Interrupted;
        assert_eq!(
            compare(&freeze, &results, &artifact, &training, &observed)
                .unwrap()
                .verdict,
            "INCOMPLETE"
        );
        observed[1].behavior = freeze.baseline_sha.clone();
        assert!(compare(&freeze, &results, &artifact, &training, &observed).is_err());
    }
}
