use super::{observation, store, *};
use rusqlite::params;
use std::fmt::Write;
use std::io::Read;
use std::path::PathBuf;

pub(super) const SCHEMA: &str = "reflexcore.cs16.approach-fit.v2";
const MIN_STARTS: usize = 18;

#[derive(Deserialize)]
pub(super) struct PracticeReceipt {
    pub schema: String,
    pub state: String,
    pub acquisition_only: bool,
    pub planned: u32,
    pub terminal: u32,
    pub spent_s: f64,
    pub stage: PathBuf,
    pub session: String,
    pub protocol_sha256: String,
    pub starts_sha256: String,
    pub withheld_starts_sha256: String,
    pub fixture_module_sha256: String,
    pub parent_controller_sha256: String,
    pub opponent_sha256: String,
    pub candidate: Option<String>,
}

impl PracticeReceipt {
    pub fn read(evidence: &Path, file: &str) -> Result<Self> {
        let report = store::read_text(&evidence.join(file), 8192)?
            .ok_or("missing owned practice receipt")?;
        let receipt: Self = serde_json::from_str(report.trim_start_matches('\u{feff}'))?;
        if receipt.stage.parent() != Some(std::env::temp_dir().as_path())
            || receipt
                .stage
                .file_name()
                .and_then(|n| n.to_str())
                .is_none_or(|n| {
                    !n.strip_prefix("rc-ap-")
                        .is_some_and(|suffix| digest(suffix, 8))
                })
            || receipt.schema != "reflexcore.cs16.practice-collection.v1"
        {
            return Err("invalid owned practice identity".into());
        }
        Ok(receipt)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frozen {
    schema: String,
    map: String,
    routes: String,
    controller: String,
    fixture: String,
    session: String,
    opponent: String,
    protocol: String,
    training_starts: String,
    withheld_starts: String,
    samples: Vec<observation::Sample>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CandidateV2 {
    schema: String,
    dataset: String,
    pub map: String,
    pub routes: String,
    pub controller: String,
    initial_weights: String,
    final_weights: String,
    updates: u32,
    loss_before: f64,
    loss_after: f64,
    pub experience: Vec<Experience>,
    pub scorer: Scorer,
}

pub(super) fn sha_bytes(path: &Path, max: u64) -> Result<String> {
    let file = store::safe_file(path, max)?.ok_or("missing campaign witness")?;
    let mut sha = Sha256::new();
    let copied = std::io::copy(&mut file.take(max + 1), &mut sha)?;
    if copied > max {
        return Err("campaign witness exceeds its bound".into());
    }
    Ok(format!("{:x}", sha.finalize()))
}

pub(super) fn fixed_routes(lobby: &Path) -> Result<String> {
    let hashes: Vec<_> = (0..4)
        .map(|index| sha_bytes(&lobby.join(format!("route{index}.txt")), 64 * 1024))
        .collect::<Result<_>>()?;
    Ok(combined_route_digest(&hashes))
}

pub(super) fn combined_route_digest(hashes: &[String]) -> String {
    format!("{:x}", Sha256::digest(hashes.join(":")))
}

fn freeze(ledger: &Path, evidence: &Path) -> Result<Frozen> {
    let run = PracticeReceipt::read(evidence, "approach-collection.json")?;
    if run.state != "collection_complete"
        || !run.acquisition_only
        || run.planned != 24
        || run.terminal != 24
        || !(0.0..=425.0).contains(&run.spent_s)
        || store::safe_file(&evidence.join("acquisition.owner"), 128)?.is_none()
    {
        return Err("no completed bounded v2 acquisition".into());
    }
    let stage = &run.stage;
    let server = stage.join("s");
    let game = server.join("cstrike");
    let lobby = game.join("addons/reflex-lobby");
    let study = store::root(&lobby.join("learning"))?;
    let data = observation::cohort(&study)?;
    let parent = store::baseline(ledger)?.ok_or("missing installed controller identity")?;
    let (map, _) = store::scope(ledger)?.ok_or("missing installed map identity")?;
    let installed_lobby = ledger.parent().ok_or("missing installed lobby")?;
    if !data.campaign_completed
        || parent != run.parent_controller_sha256.to_ascii_lowercase()
        || data.map != map
        || data.map != sha_bytes(&game.join("maps/de_dust2.bsp"), 64 << 20)?
        || data.routes != fixed_routes(installed_lobby)?
        || data.routes != fixed_routes(&lobby)?
        || data.session != run.session
        || data.behavior != run.fixture_module_sha256
        || data.behavior
            != sha_bytes(
                &game.join("addons/amxmodx/plugins/reflexcore_lobby.amxx"),
                2 << 20,
            )?
        || run.opponent_sha256.to_ascii_lowercase()
            != sha_bytes(&game.join("addons/yapb/bin/yapb.dll"), 8 << 20)?
        || run.starts_sha256.to_ascii_lowercase()
            != sha_bytes(&lobby.join("practice-starts.txt"), 8192)?
        || run.withheld_starts_sha256.to_ascii_lowercase()
            != sha_bytes(&evidence.join("withheld-starts.txt"), 8192)?
        || run.protocol_sha256.to_ascii_lowercase()
            != sha_bytes(&evidence.join("protocol.md"), 32 << 10)?
    {
        return Err(
            "acquisition witnesses do not match the retained campaign and installed baseline"
                .into(),
        );
    }
    let training = store::read_text(&lobby.join("practice-starts.txt"), 8192)?
        .ok_or("missing training starts")?;
    let withheld = store::read_text(&evidence.join("withheld-starts.txt"), 8192)?
        .ok_or("missing withheld starts")?;
    if training.lines().count() != 24
        || withheld.lines().count() != STARTS
        || training
            .lines()
            .chain(withheld.lines())
            .collect::<BTreeSet<_>>()
            .len()
            != 24 + STARTS
    {
        return Err(
            "training and withheld exact start identities overlap or are incomplete".into(),
        );
    }
    if data.eligible.len() < MIN_STARTS {
        return Err(format!(
            "{} eligible distinct starts; need {} before fitting",
            data.eligible.len(),
            MIN_STARTS
        )
        .into());
    }
    let selected: BTreeSet<_> = data
        .eligible
        .iter()
        .map(|sample| (sample.row.goal, sample.row.selected))
        .collect();
    if selected.len() < 2 {
        return Err("selected-action observations need at least two route contexts".into());
    }
    Ok(Frozen {
        schema: SCHEMA.into(),
        map,
        routes: data.routes,
        controller: parent,
        fixture: data.behavior,
        session: data.session,
        opponent: run.opponent_sha256.to_ascii_lowercase(),
        protocol: run.protocol_sha256.to_ascii_lowercase(),
        training_starts: run.starts_sha256.to_ascii_lowercase(),
        withheld_starts: run.withheld_starts_sha256.to_ascii_lowercase(),
        samples: data.eligible,
    })
}

fn inputs(row: observation::Row) -> [f32; FEATURES] {
    [
        row.travel.min(4096) as f32 / 4096.0,
        f32::from(row.team - 1),
        f32::from(row.goal - 1),
        0.0,
        0.0,
    ]
}

fn train(frozen: &Frozen, dataset: String, cancelled: impl Fn() -> bool) -> Result<CandidateV2> {
    let mut scorer = Scorer::seeded();
    for weights in &mut scorer.input {
        weights[3] = 0.0;
        weights[4] = 0.0;
    }
    let initial_weights = hash(&scorer)?;
    let mut experience = BTreeMap::new();
    let loss = |m: &Scorer| -> f64 {
        frozen
            .samples
            .iter()
            .map(|sample| {
                let prediction = m.forward(inputs(sample.row)).1;
                f64::from(prediction - sample.row.effect(sample.engaged).utility()).powi(2)
            })
            .sum::<f64>()
            / frozen.samples.len() as f64
    };
    let loss_before = loss(&scorer);
    for sample in &frozen.samples {
        let row = sample.row;
        let key = Key {
            team: row.team,
            goal: row.goal,
            option: row.selected,
        };
        experience
            .entry(key)
            .or_insert_with(|| Experience::new(key))
            .observe(row.effect(sample.engaged));
    }
    for i in 0..FIT_UPDATES as usize {
        if cancelled() {
            return Err("v2 fit cancelled or over deadline".into());
        }
        let sample = &frozen.samples[i % frozen.samples.len()];
        scorer.step(
            inputs(sample.row),
            sample.row.effect(sample.engaged).utility(),
        );
    }
    let loss_after = loss(&scorer);
    let final_weights = hash(&scorer)?;
    if initial_weights == final_weights || !scorer.valid() {
        return Err("v2 fit did not produce bounded changed weights".into());
    }
    Ok(CandidateV2 {
        schema: SCHEMA.into(),
        dataset,
        map: frozen.map.clone(),
        routes: frozen.routes.clone(),
        controller: frozen.controller.clone(),
        initial_weights,
        final_weights,
        experience: experience.into_values().collect(),
        updates: FIT_UPDATES,
        loss_before,
        loss_after,
        scorer,
    })
}

pub(super) fn inspect_fit(ledger: &Path, evidence: &Path) -> Result<()> {
    let ledger = store::root(ledger)?;
    let frozen = freeze(&ledger, evidence)?;
    let run = PracticeReceipt::read(evidence, "approach-collection.json")?;
    println!(
        "{}",
        serde_json::json!({
            "state":"eligible","samples":frozen.samples.len(),"required":MIN_STARTS,
            "dataset":hash(&frozen)?,"controller":frozen.controller,"collection_wall_s":run.spent_s
        })
    );
    Ok(())
}

pub(super) fn fit(ledger: &Path, evidence: &Path) -> Result<()> {
    let started = Instant::now();
    let deadline = started + Duration::from_secs(55);
    let ledger = store::root(ledger)?;
    let frozen = freeze(&ledger, evidence)?;
    let dataset = hash(&frozen)?;
    // Charge once per owned acquisition even if its raw rows are later edited.
    let campaign = hash(&(SCHEMA, &frozen.session, &frozen.fixture))?;
    let _owner = store::fit_owner(&ledger)?;
    let mut db = store::db(&ledger, true)?.ok_or("could not open cumulative learning ledger")?;
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM fit WHERE data_sha=?1)",
        [&campaign],
        |r| r.get::<_, bool>(0),
    )? {
        return Err("this frozen v2 dataset already received its single fit admission".into());
    }
    store::atomic(
        &evidence.join("frozen-training-v2.json"),
        &serde_json::to_vec(&frozen)?,
    )?;
    let id = store::reserve_fit(&mut db, &frozen.map, &campaign, deadline, true)?;
    let stop = ledger.join("fit.stop");
    let id_text = id.to_string();
    let cancelled = || {
        Instant::now() >= deadline
            || crate::task_integrity::cancelled()
            || evidence.join("stop.signal").exists()
            || store::read_text(&stop, 32).map_or(true, |v| v.as_deref() == Some(id_text.as_str()))
    };
    let outcome = (|| {
        let candidate = train(&frozen, dataset, cancelled)?;
        let identity = hash(&candidate)?;
        let headroom = crate::neural_runtime::local_resource_headroom()?;
        let path = evidence.join("candidate-v2.json");
        let payload = serde_json::to_vec(&candidate)?;
        store::atomic(&path, &payload)?;
        let reopened: CandidateV2 = store::json_file(&path, 32 << 10)?;
        if reopened.final_weights != hash(&reopened.scorer)?
            || sha_bytes(&path, 32 << 10)? != identity
            || frozen.samples.iter().any(|sample| {
                let x = inputs(sample.row);
                (candidate.scorer.forward(x).1 - reopened.scorer.forward(x).1).abs() > 1e-6
            })
        {
            return Err("retained v2 candidate changed on independent readback".into());
        }
        let resources = fit_process_resources();
        if cancelled() {
            return Err("v2 fit cancelled before publication".into());
        }
        db.execute(
            "UPDATE fit SET state='v2_finished',candidate_sha=?2,payload=?3 WHERE id=?1 AND state='running'",
            params![id, identity, String::from_utf8(payload)?],
        )?;
        println!(
            "{}",
            serde_json::json!({
                "schema":SCHEMA,"state":"candidate_saved","candidate":identity,"dataset":candidate.dataset,
                "samples":frozen.samples.len(),"updates":candidate.updates,"loss_before":candidate.loss_before,
                "loss_after":candidate.loss_after,"initial_weights":candidate.initial_weights,"final_weights":candidate.final_weights,
                "elapsed_ms":started.elapsed().as_millis(),"available_ram_bytes":headroom.available,
                "commit_headroom_bytes":headroom.commit,"fit_process_cpu_us":resources.0,
                "fit_process_peak_working_bytes":resources.1,"stored_parameters":PARAMS,
                "trainable_parameters":5*HIDDEN+1,"readback":"matched",
                "qualification":"NOT_RUN","scorer_active":false
            })
        );
        Ok(())
    })();
    if outcome.is_err() {
        db.execute(
            "UPDATE fit SET state=?2 WHERE id=?1 AND state='running'",
            params![id, if cancelled() { "cancelled" } else { "refused" }],
        )?;
    }
    outcome
}

fn fit_process_resources() -> (Option<u64>, Option<usize>) {
    use windows::Win32::{
        Foundation::FILETIME,
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
    };
    let process = unsafe { GetCurrentProcess() };
    let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    let cpu = unsafe { GetProcessTimes(process, &mut created, &mut exit, &mut kernel, &mut user) }
        .ok()
        .map(|_| (ticks(kernel) + ticks(user)) / 10);
    let mut memory = PROCESS_MEMORY_COUNTERS::default();
    let bytes = std::mem::size_of_val(&memory) as u32;
    let peak = unsafe { GetProcessMemoryInfo(process, &mut memory, bytes) }
        .ok()
        .map(|_| memory.PeakWorkingSetSize);
    (cpu, peak)
}

fn pawn_export(candidate: &CandidateV2, identity: &str, session: &str) -> Result<String> {
    let mut code = String::new();
    for (name, value, size) in [
        ("MAP", candidate.map.as_str(), 64),
        ("ROUTES", candidate.routes.as_str(), 64),
        ("CONTROLLER", candidate.controller.as_str(), 64),
        ("CANDIDATE", identity, 64),
        ("SESSION", session, 32),
    ] {
        if !digest(value, size) {
            return Err("invalid policy or evaluation identity".into());
        }
        writeln!(code, "#define V2_{name} \"{value}\"")?;
    }
    writeln!(code, "#define V2_OFFSET ({:.9})", candidate.scorer.offset)?;
    writeln!(
        code,
        "#define V2_EXPERIENCE_COUNT {}",
        candidate.experience.len()
    )?;
    writeln!(code, "new const v2_experience[][4] = {{")?;
    for e in &candidate.experience {
        writeln!(
            code,
            "{{{},{},{},{}}},",
            e.key.team,
            e.key.goal,
            e.key.option,
            e.penalty()
        )?;
    }
    writeln!(code, "}};")?;
    writeln!(code, "new const Float:v2_input[][3] = {{")?;
    for weights in &candidate.scorer.input {
        writeln!(
            code,
            "{{{:.9},{:.9},{:.9}}},",
            weights[0], weights[1], weights[2]
        )?;
    }
    writeln!(code, "}};")?;
    for (name, weights) in [
        ("bias", candidate.scorer.bias),
        ("output", candidate.scorer.output),
    ] {
        let values = weights.map(|weight| format!("{weight:.9}")).join(",");
        writeln!(code, "new const Float:v2_{name}[] = {{{values}}};")?;
    }
    Ok(code)
}

pub(super) fn verified_candidate(
    ledger: &Path,
    evidence: &Path,
    session: &str,
) -> Result<(String, CandidateV2)> {
    let ledger = store::root(ledger)?;
    let frozen = freeze(&ledger, evidence)?;
    if !digest(session, 32) || session == frozen.session {
        return Err("evaluation requires a fresh owned session identity".into());
    }
    let campaign = hash(&(SCHEMA, &frozen.session, &frozen.fixture))?;
    let db = store::db(&ledger, false)?.ok_or("no cumulative learning ledger")?;
    let (identity, payload): (String, String) = db.query_row(
        "SELECT candidate_sha,payload FROM fit WHERE state IN ('finished','v2_finished') AND data_sha=?1",
        [&campaign],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let candidate = store::read_text(&evidence.join("candidate-v2.json"), 32 << 10)?
        .ok_or("missing retained v2 candidate")?;
    let decoded: CandidateV2 = serde_json::from_str(&candidate)?;
    if !digest(&identity, 64)
        || payload != candidate
        || format!("{:x}", Sha256::digest(candidate.as_bytes())) != identity
        || decoded.schema != SCHEMA
        || decoded.dataset != hash(&frozen)?
        || decoded.map != frozen.map
        || decoded.routes != frozen.routes
        || decoded.controller != frozen.controller
        || decoded.updates != FIT_UPDATES
        || !decoded.scorer.valid()
        || decoded.final_weights != hash(&decoded.scorer)?
        || decoded.experience.is_empty()
        || decoded.experience.len() > TRAIN_EPISODES
    {
        return Err("v2 candidate does not match the retained fit and frozen scope".into());
    }
    Ok((identity, decoded))
}

pub(super) fn recover_v1_status(ledger: &Path, evidence: &Path) -> Result<()> {
    let ledger = store::root(ledger)?;
    let frozen = freeze(&ledger, evidence)?;
    let campaign = hash(&(SCHEMA, &frozen.session, &frozen.fixture))?;
    let payload = store::read_text(&evidence.join("candidate-v2.json"), 32 << 10)?
        .ok_or("missing retained v2 candidate")?;
    let identity = format!("{:x}", Sha256::digest(payload.as_bytes()));
    let record: CandidateV2 = serde_json::from_str(&payload)?;
    if record.schema != SCHEMA
        || record.dataset != hash(&frozen)?
        || record.final_weights != hash(&record.scorer)?
    {
        return Err("candidate scope does not match the retained fit".into());
    }
    let _owner = store::fit_owner(&ledger)?;
    let db = store::db(&ledger, true)?.ok_or("no cumulative fit ledger")?;
    let updated = db.execute(
        "UPDATE fit SET state='v2_finished' WHERE state='finished'
            AND data_sha=?1 AND candidate_sha=?2 AND payload=?3",
        params![campaign, identity, payload],
    )?;
    let retained: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM fit WHERE state='v2_finished'
            AND data_sha=?1 AND candidate_sha=?2 AND payload=?3)",
        params![campaign, identity, payload],
        |r| r.get(0),
    )?;
    if !retained {
        return Err("no matching completed v2 fit in the ledger".into());
    }
    println!(
        "{}",
        serde_json::json!({"state":"v1_status_compatible",
        "row_reclassified":updated == 1,"candidate":identity,"active":false})
    );
    Ok(())
}

pub(super) fn export_for_evaluation(ledger: &Path, evidence: &Path, session: &str) -> Result<()> {
    let (identity, candidate) = verified_candidate(ledger, evidence, session)?;
    let code = pawn_export(&candidate, &identity, session)?;
    store::atomic(&evidence.join("reflexcore_v2_export.inc"), code.as_bytes())?;
    println!(
        "{}",
        serde_json::json!({"state":"evaluation_export_saved","candidate":identity,"session":session,"active":false})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v2_uses_only_selected_inputs_and_exports_bounded_weights() {
        let session = "1".repeat(32);
        let samples = (1..=24)
            .map(|start| {
                let goal = 1 + start % 2;
                let selected = 30 + start;
                let travel = 120 + 20 * start;
                let row = format!("rc_approach_v2 map routes behavior {session} {start} 1 3 {start} 1 {goal} {selected} 256 {travel} 450 5 7850 6000 300 0 0");
                let row = observation::Row::parse(&row, &["map", "routes", "behavior", &session]).unwrap();
                observation::Sample { start, row, engaged: false }
            })
            .collect();
        let data = Frozen {
            schema: SCHEMA.into(),
            map: "a".repeat(64),
            routes: "b".repeat(64),
            controller: "c".repeat(64),
            fixture: "d".repeat(64),
            session,
            opponent: "e".repeat(64),
            protocol: "f".repeat(64),
            training_starts: "0".repeat(64),
            withheld_starts: "1".repeat(64),
            samples,
        };
        let dataset = hash(&data).unwrap();
        assert!(train(&data, dataset.clone(), || true).is_err());
        let candidate = train(&data, dataset, || false).unwrap();
        assert_ne!(candidate.initial_weights, candidate.final_weights);
        assert!(candidate.loss_after < candidate.loss_before);
        assert_eq!(candidate.updates, FIT_UPDATES);
        assert!(!candidate.experience.iter().any(|e| e.key.option == 256));
        assert!(candidate.scorer.input.iter().all(|w| w[3..] == [0.0, 0.0]));
        let identity = hash(&candidate).unwrap();
        let exported = pawn_export(&candidate, &identity, &"2".repeat(32)).unwrap();
        assert!(exported.contains(&identity));
        assert!(pawn_export(&candidate, &identity, "\"").is_err());
        let row = data.samples[0].row;
        let x = inputs(row);
        let pawn = candidate.scorer.offset
            + candidate
                .scorer
                .input
                .iter()
                .zip(candidate.scorer.bias)
                .zip(candidate.scorer.output)
                .map(|((weights, bias), output)| {
                    let activation = weights[..3]
                        .iter()
                        .zip(x)
                        .fold(bias, |sum, (w, v)| sum + w * v);
                    let exponent = (2.0 * activation).exp();
                    output * (exponent - 1.0) / (exponent + 1.0)
                })
                .sum::<f32>();
        assert!((pawn - candidate.scorer.forward(x).1).abs() < 1e-5);
    }
}
