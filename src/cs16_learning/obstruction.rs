//! Read-only verification of the frozen, owned reversible obstruction probe.
use super::{digest, observation, store, Path, Result};
use crate::local_files::{self, Directory};
use crate::recovery_outcome::{classify, Outcome};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read};

const ARMS: [u8; 4] = [0, 1, 1, 0];
const ENDPOINTS: [[f64; 3]; 2] = [[-722.0, -690.0, 164.1], [-722.0, -910.0, 167.45]];
type Point = [f64; 3];
type Actor = [u32; 3];

#[derive(Deserialize)]
struct Receipt {
    schema: String,
    state: String,
    listener_verified: bool,
    planned: usize,
    terminal: usize,
    stage: std::path::PathBuf,
    session: String,
    protocol_sha256: String,
    fixture_module_sha256: String,
    #[serde(default)]
    obstruction_protocol: u8,
    #[serde(default)]
    engine_sha256: String,
    #[serde(default)]
    engine_library_sha256: String,
    #[serde(default)]
    engine_game_sha256: String,
    #[serde(default)]
    map_sha256: String,
}

#[derive(Serialize)]
struct Trial {
    #[serde(skip)]
    actor: Option<Actor>,
    #[serde(skip)]
    block_origin: Option<Point>,
    arm: u8,
    selected_node: Option<u8>,
    progress_units: f64,
    reach_ms: Option<u32>,
    outcome: Outcome,
}

#[derive(Default)]
struct Current {
    actor: Option<Actor>,
    block: Option<Point>,
    motor: Option<(Actor, u8, Point)>,
    last_ms: u32,
    progress: f64,
    arrival: Option<(Actor, u8, u32)>,
}
fn point(fields: &[&str]) -> Result<Point> {
    let [x, y, z] = fields else {
        return Err("invalid recovery point".into());
    };
    let p = [x.parse::<f64>()?, y.parse()?, z.parse()?];
    if p.iter().any(|n| !n.is_finite() || n.abs() > 16384.0) {
        return Err("invalid recovery coordinate".into());
    }
    Ok(p)
}
fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn read(reader: impl BufRead, session: &str) -> Result<Vec<Trial>> {
    let mut trials = Vec::with_capacity(ARMS.len());
    let mut current = Current::default();
    let mut complete = false;
    observation::for_line(reader, 4096, |line| {
        let Some((_, body)) = line.strip_prefix("L ").and_then(|s| s.split_once(": ")) else {
            return Ok(());
        };
        if !body.starts_with("RC_RO_") {
            return Ok(());
        }
        let fields: Vec<_> = body.split_ascii_whitespace().take(12).collect();
        let [kind, bound, trial, rest @ ..] = fields.as_slice() else {
            return Err("malformed obstruction log".into());
        };
        if *bound != session || complete {
            return Err("foreign or late obstruction log".into());
        }
        let number = trial.parse::<usize>()?;
        if *kind == "RC_RO_COMPLETE"
            && number == ARMS.len()
            && trials.len() == ARMS.len()
            && rest.is_empty()
        {
            complete = true;
            return Ok(());
        }
        let arm = *ARMS
            .get(trials.len())
            .ok_or("too many obstruction trials")?;
        if number != trials.len() + 1 {
            return Err("out-of-order obstruction trial".into());
        }
        let [round, life, user, rest @ ..] = rest else {
            return Err("missing actor identity".into());
        };
        let actor = [round.parse::<u32>()?, life.parse()?, user.parse()?];
        match (*kind, rest) {
            ("RC_RO_OPEN", [actual])
                if current.actor.is_none()
                    && !actor.contains(&0)
                    && actual.parse::<u8>()? == arm =>
            {
                current.actor = Some(actor)
            }
            ("RC_RO_BLOCK", [_, _, _])
                if current.actor == Some(actor) && current.block.is_none() =>
            {
                let p = point(rest)?;
                if !(11.99..=38.01).contains(&(p[0] + 832.0)) || (p[1] + 800.0).abs() > 6.01 {
                    return Err("original leg progress witness disagrees".into());
                }
                current.block = Some(p);
            }
            ("RC_RO_MOTOR", [node, at @ ..])
                if current.actor == Some(actor)
                    && current.motor.is_none()
                    && current.block.is_some() =>
            {
                let n = node.parse::<u8>()?;
                let p = point(at)?;
                if !(1..=2).contains(&n) || distance(p, current.block.unwrap()) > 32.0 {
                    return Err("invalid motor dispatch witness".into());
                }
                current.motor = Some((actor, n, p));
            }
            ("RC_RO_POSE", [ms, at @ ..])
                if current.actor == Some(actor) && current.motor.is_some() =>
            {
                let ms = ms.parse::<u32>()?;
                if ms <= current.last_ms || ms > 2400 || current.arrival.is_some() {
                    return Err("unordered obstruction pose".into());
                }
                current.last_ms = ms;
                let (owner, node, start) = current.motor.unwrap();
                let p = point(at)?;
                let target = ENDPOINTS[(node - 1) as usize];
                current.progress = current
                    .progress
                    .max(distance(start, target) - distance(p, target));
                if distance(p, target) <= 26.01
                    && (p[2] - target[2]).abs() <= 24.01
                    && current.progress >= 24.0
                {
                    current.arrival = Some((owner, node, ms));
                }
            }
            ("RC_RO_END", [reason])
                if current.actor == Some(actor) || (current.actor.is_none() && actor == [0; 3]) =>
            {
                let motor = current.motor.map(|(owner, node, _)| (owner, node));
                let observed = match *reason {
                    "0" | "2" => None,
                    "1" => current
                        .arrival
                        .filter(|(_, _, ms)| *ms <= 2200)
                        .map(|(owner, node, _)| ((owner, node), true)),
                    "3" if current.last_ms >= 2200 && current.arrival.is_none() => {
                        motor.map(|key| (key, false))
                    }
                    "3" => None,
                    _ => return Err("unknown obstruction terminal status".into()),
                };
                trials.push(Trial {
                    actor: current.actor,
                    block_origin: current.block,
                    arm,
                    selected_node: motor.map(|(_, node)| node),
                    progress_units: current.progress,
                    reach_ms: current.arrival.map(|(_, _, ms)| ms),
                    outcome: classify(motor, observed, *reason == "2"),
                });
                current = Current::default();
            }
            _ => return Err("malformed, duplicated or substituted obstruction witness".into()),
        }
        Ok(())
    })?;
    if !complete {
        return Err("incomplete obstruction capture".into());
    }
    Ok(trials)
}
fn artifact(path: &Path, max: u64) -> Result<std::fs::File> {
    let file = local_files::open_for_readback(path)?;
    if file.metadata()?.len() > max || !local_files::ordinary_single_link(&file)? {
        return Err("invalid obstruction artifact".into());
    }
    Ok(file)
}

fn check(path: &Path, max: u64, hash: &str) -> Result<()> {
    let mut file = artifact(path, max)?;
    let len = file.metadata()?.len();
    local_files::verify_sha256(
        &mut file,
        len,
        &hash.to_ascii_lowercase(),
        "obstruction artifact digest mismatch",
        || {
            if crate::task_integrity::cancelled() {
                Err("inspection cancelled")
            } else {
                Ok(())
            }
        },
    )?;
    Ok(())
}

fn stage_in(root: &Path, stage: &Path) -> bool {
    stage.parent() == Some(root)
        && stage
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("rc-ap-"))
            .is_some_and(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(super) fn inspect(path: &Path) -> Result<()> {
    let _evidence = Directory::owned_parent(path)?;
    let receipt = artifact(&path.join("recovery-obstruction.json"), 8192)?;
    let r: Receipt = serde_json::from_reader(receipt)?;
    let refused =
        matches!(r.obstruction_protocol, 2 | 3) && r.state == "obstruction_diagnostic_refused";
    if !(refused || r.state == "obstruction_captured" && r.terminal == 4)
        || r.schema != "reflexcore.cs16.practice-collection.v1"
        || !stage_in(&std::env::temp_dir(), &r.stage)
        || !r.listener_verified
        || r.planned != 4
        || !digest(&r.session, 32)
    {
        return Err("no complete owned obstruction capture".into());
    }
    let mut owner = String::new();
    artifact(&path.join("acquisition.owner"), 128)?.read_to_string(&mut owner)?;
    // Older empty reservations can be inspected but cannot qualify a new trial.
    if !owner.is_empty() && owner != r.session {
        return Err("obstruction owner differs from receipt".into());
    }
    check(&path.join("protocol.md"), 32768, &r.protocol_sha256)?;
    let server = r.stage.join("s");
    let game = server.join("cstrike");
    let _scope = Directory::owned_parent(&game.join("addons/reflex-lobby"))?;
    let learning = store::root(&game.join("addons/reflex-lobby/learning"))?;
    let (map, session) = store::scope(&learning)?.ok_or("missing obstruction scope")?;
    if r.session != session
        || store::baseline(&learning)?.as_deref()
            != Some(&r.fixture_module_sha256.to_ascii_lowercase())
    {
        return Err("obstruction scope changed".into());
    }
    check(&game.join("maps/de_dust2.bsp"), 64 << 20, &map)?;
    check(
        &game.join("addons/amxmodx/plugins/reflexcore_lobby.amxx"),
        2 << 20,
        &r.fixture_module_sha256,
    )?;
    let file = artifact(&server.join("qconsole.log"), 4 << 20)?;
    let mut log = Vec::new();
    file.take((4 << 20) + 1).read_to_end(&mut log)?;
    if log.len() > (4 << 20) {
        return Err("obstruction log exceeds its byte limit".into());
    }
    let mut trials = if refused {
        Vec::new()
    } else {
        read(BufReader::new(log.as_slice()), &session)?
    };
    let diagnostic = match r.obstruction_protocol {
        0 => None, // Keep historical captures inspectable.
        2 | 3 => {
            if !r.map_sha256.eq_ignore_ascii_case(&map) {
                return Err("diagnostic map identity differs from owned scope".into());
            }
            check(&server.join("hlds.exe"), 32 << 20, &r.engine_sha256)?;
            check(&server.join("swds.dll"), 32 << 20, &r.engine_library_sha256)?;
            check(&game.join("dlls/mp.dll"), 32 << 20, &r.engine_game_sha256)?;
            Some(read_diagnostic(log.as_slice(), &session, &trials, refused)?)
        }
        _ => return Err("unsupported obstruction protocol".into()),
    };
    if let Some(d) = &diagnostic {
        for (i, t) in trials.iter_mut().enumerate() {
            if !d.trials_witnessed[i] && matches!(t.outcome, Outcome::Verified | Outcome::Disproved)
            {
                t.outcome = Outcome::Unobserved;
            }
        }
    }
    let face = if r.obstruction_protocol == 3 && !refused {
        Some(read_face(log.as_slice(), &session, &trials)?)
    } else {
        None
    };
    let face_verified = r.obstruction_protocol != 3
        || face.as_ref().is_some_and(|rows| {
            rows.iter().all(|trial| trial.pairs > 0) && rows[1].ready && rows[2].ready
        });
    let passed = !refused
        && owner == r.session
        && face_verified
        && diagnostic
            .as_ref()
            .is_some_and(|d| d.admitted && d.trials_witnessed.iter().all(|w| *w))
        && trials
            .iter()
            .all(|t| t.selected_node == Some(2 - t.arm) && t.outcome == Outcome::Verified);
    println!(
        "{}",
        serde_json::json!({"schema":"reflexcore.cs16.obstruction-readback.v1","qualified_probe":passed,"diagnostic":diagnostic,"trials":trials,"face":face})
    );
    Ok(())
}

#[derive(Default, Serialize)]
struct FaceTrial {
    pairs: u8,
    blocked_samples: u8,
    braking_samples: u8,
    ready: bool,
    #[serde(skip)]
    started_brake: bool,
    #[serde(skip)]
    readiness_seen: bool,
    #[serde(skip)]
    before: bool,
}

fn read_face(log: &[u8], session: &str, trials: &[Trial]) -> Result<[FaceTrial; 4]> {
    let mut result: [FaceTrial; 4] = std::array::from_fn(|_| FaceTrial::default());
    let mut finished = 0;
    observation::for_line(BufReader::new(log), 4096, |line| {
        let Some((_, body)) = line.strip_prefix("L ").and_then(|l| l.split_once(": ")) else {
            return Ok(());
        };
        if body.starts_with("RC_ROD_TERMINAL ") {
            finished += 1;
            return Ok(());
        }
        if !body.starts_with("RC_RF_") {
            return Ok(());
        }
        let words: Vec<_> = body.split_ascii_whitespace().take(19).collect();
        let [kind, bound, trial, round, life, owner, fields @ ..] = words.as_slice() else {
            return Err("invalid face observation".into());
        };
        let t = trials.get(finished).ok_or("late face observation")?;
        if *bound != session
            || trial.parse::<usize>()? != finished + 1
            || t.actor != Some([round.parse()?, life.parse()?, owner.parse()?])
        {
            return Err("foreign face observation".into());
        }
        let row = &mut result[finished];
        match (*kind, fields) {
            ("RC_RF_BRAKE", []) if t.arm == 1 && !row.started_brake => row.started_brake = true,
            ("RC_RF_READY", [seconds, speed, clear])
                if row.started_brake && !row.readiness_seen =>
            {
                row.readiness_seen = true;
                let ready = bool_marker(clear)?;
                row.ready = ready
                    && (0.0..=0.240).contains(&seconds.parse::<f64>()?)
                    && (0.0..=35.0).contains(&speed.parse::<f64>()?);
            }
            ("RC_RF_PRE", [n, node, brake, x, y, vx, vy, forward, side, legal])
                if n.parse::<u8>()? == row.pairs + 1 && row.pairs < 24 && !row.before =>
            {
                node.parse::<i32>()?;
                point(&[*x, *y, *vx])?;
                point(&[*vy, *forward, *side])?;
                row.braking_samples += u8::from(bool_marker(brake)?);
                row.blocked_samples += u8::from(!bool_marker(legal)?);
                row.before = true;
            }
            ("RC_RF_POST", [n, x, y, vx, vy])
                if n.parse::<u8>()? == row.pairs + 1 && row.before =>
            {
                point(&[*x, *y, *vx])?;
                point(&[*vy, "0", "0"])?;
                row.pairs += 1;
                row.before = false;
            }
            ("RC_RF_CHANGE", [old, new, reason]) => {
                old.parse::<i32>()?;
                new.parse::<i32>()?;
                reason.parse::<i32>()?;
            }
            _ => return Err("malformed or duplicate face observation".into()),
        }
        Ok(())
    })?;
    if result.iter().any(|row| row.before) {
        return Err("incomplete before/after face observation".into());
    }
    Ok(result)
}

#[derive(Clone, Copy, Serialize)]
struct Collision {
    entity: u32,
    solid: u32,
    movement: u32,
    fraction: f64,
    hit: i32,
    start_solid: bool,
    walk: bool,
}
impl Collision {
    fn open(self) -> bool {
        self.walk
    }
    fn blocked(self) -> bool {
        !self.walk
            && !self.start_solid
            && self.solid == 2
            && self.movement == 13
            && self.entity > 0
            && self.hit == self.entity as i32
            && self.fraction < 0.985
    }
}
#[derive(Default, Serialize)]
struct Diagnostic {
    admitted: bool,
    refusal: Option<String>,
    absent: Option<Collision>,
    legacy_box: Option<Collision>,
    present: Option<Collision>,
    direct: Option<Collision>,
    left: Option<Collision>,
    right: Option<Collision>,
    removed: Option<Collision>,
    trials_witnessed: [bool; 4],
    terminal_reasons: [Option<String>; 4],
}
#[derive(Default)]
struct LegWitness {
    actor: Option<Actor>,
    initial: Option<Point>,
    progress: Option<Point>,
    collision: [Option<Collision>; 4],
}
fn bool_marker(value: &str) -> Result<bool> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err("invalid obstruction marker".into()),
    }
}
fn pair_open(a: Option<Collision>, b: Option<Collision>, reference: u32) -> bool {
    a.zip(b).is_some_and(|(a, b)| {
        a.entity == reference && b.entity == reference && a.open() && b.open()
    })
}
fn read_diagnostic(
    log: &[u8],
    session: &str,
    trials: &[Trial],
    refused: bool,
) -> Result<Diagnostic> {
    let mut diag = Diagnostic::default();
    let mut static_step = 0;
    let mut completed = 0;
    let mut blocked = false;
    const STATIC_LABELS: [&str; 7] = [
        "absent",
        "legacy_box",
        "present",
        "direct",
        "left",
        "right",
        "removed",
    ];
    let mut guids: [LegWitness; 4] = std::array::from_fn(|_| LegWitness::default());
    observation::for_line(BufReader::new(log), 4096, |line| {
        let Some((_, body)) = line.strip_prefix("L ").and_then(|l| l.split_once(": ")) else {
            return Ok(());
        };
        if body.starts_with("RC_RO_BLOCK ") {
            blocked = true;
        }
        if body.starts_with("RC_RO_END ") {
            if !refused
                && diag
                    .terminal_reasons
                    .get(completed)
                    .is_none_or(Option::is_none)
            {
                return Err("terminal effect has no preceding diagnostic reason".into());
            }
            completed += 1;
            blocked = false;
        }
        if !body.starts_with("RC_ROD_") {
            return Ok(());
        }
        let fields: Vec<_> = body.split_ascii_whitespace().take(16).collect();
        let [tag, bound, rest @ ..] = fields.as_slice() else {
            return Err("invalid diagnostic evidence".into());
        };
        if *bound != session || diag.refusal.is_some() {
            return Err("foreign or late diagnostic evidence".into());
        }
        match (*tag, rest) {
            ("RC_ROD_REFUSED", [reason]) if !diag.admitted => {
                diag.refusal = Some((*reason).into());
                return Ok(());
            }
            ("RC_ROD_ADMITTED", []) if !diag.admitted => {
                if static_step != STATIC_LABELS.len() {
                    return Err("diagnostic phases missing".into());
                }
                let (absent, present, removed, direct) = diag
                    .absent
                    .zip(diag.present)
                    .zip(diag.removed)
                    .zip(diag.direct)
                    .map(|(((a, p), r), d)| (a, p, r, d))
                    .ok_or("missing reversible obstruction trace")?;
                if !absent.open()
                    || absent.entity != 0
                    || !removed.open()
                    || removed.entity != 0
                    || !present.blocked()
                    || !direct.blocked()
                    || present.entity != direct.entity
                    || !pair_open(diag.left, diag.right, present.entity)
                {
                    return Err(
                        "diagnostic admission did not establish reversible obstruction".into(),
                    );
                }
                diag.admitted = true;
                return Ok(());
            }
            _ => {}
        }
        let [trial, round, life, owner, body @ ..] = rest else {
            return Err("invalid diagnostic scope".into());
        };
        let n = trial
            .parse::<usize>()?
            .checked_sub(1)
            .filter(|n| *n < 4)
            .ok_or("invalid diagnostic trial")?;
        if n != completed || diag.terminal_reasons[n].is_some() {
            return Err("late or out-of-order diagnostic trial evidence".into());
        }
        let key = [round.parse::<u32>()?, life.parse()?, owner.parse()?];
        let leg = &mut guids[n];
        if leg.actor.is_some_and(|old| old != key) {
            return Err("mixed actor generations in diagnostic evidence".into());
        }
        leg.actor = Some(key);
        match (*tag, body) {
            ("RC_ROD_TRACE", [label, entity, solid, movement, fraction, hit, initial, allowed]) => {
                let collision = Collision {
                    entity: entity.parse()?,
                    solid: solid.parse()?,
                    movement: movement.parse()?,
                    fraction: fraction.parse()?,
                    hit: hit.parse()?,
                    start_solid: bool_marker(initial)?,
                    walk: bool_marker(allowed)?,
                };
                if !(0.0..=1.0).contains(&collision.fraction) {
                    return Err("invalid hull trace fraction".into());
                }
                if !diag.admitted {
                    if STATIC_LABELS.get(static_step) != Some(label) {
                        return Err("out-of-order diagnostic phase".into());
                    }
                    static_step += 1;
                }
                let dest = match *label {
                    "absent" if !diag.admitted && n == 0 => &mut diag.absent,
                    "legacy_box" if !diag.admitted && n == 0 => &mut diag.legacy_box,
                    "present" if !diag.admitted && n == 0 => &mut diag.present,
                    "removed" if !diag.admitted && n == 0 => &mut diag.removed,
                    "direct" if !diag.admitted && n == 0 => &mut diag.direct,
                    "left" if !diag.admitted && n == 0 => &mut diag.left,
                    "right" if !diag.admitted && n == 0 => &mut diag.right,
                    "trial_original" if diag.admitted && leg.progress.is_some() && !blocked => {
                        &mut leg.collision[0]
                    }
                    "trial_direct" if diag.admitted && leg.progress.is_some() && !blocked => {
                        &mut leg.collision[1]
                    }
                    "trial_left" if diag.admitted && leg.progress.is_some() && !blocked => {
                        &mut leg.collision[2]
                    }
                    "trial_right" if diag.admitted && leg.progress.is_some() && !blocked => {
                        &mut leg.collision[3]
                    }
                    _ => return Err("out-of-scope hull trace".into()),
                };
                if dest.replace(collision).is_some() {
                    return Err("duplicate hull trace".into());
                }
            }
            ("RC_ROD_INITIAL", pos) if diag.admitted && leg.initial.is_none() => {
                leg.initial = Some(point(pos)?)
            }
            ("RC_ROD_PROGRESS", pos)
                if diag.admitted && leg.initial.is_some() && leg.progress.is_none() =>
            {
                leg.progress = Some(point(pos)?)
            }
            ("RC_ROD_TERMINAL", [reason])
                if reason.len() <= 48
                    && reason.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') =>
            {
                diag.terminal_reasons[n] = Some((*reason).into());
            }
            ("RC_ROD_PLACED", pos) => {
                point(pos)?;
            }
            ("RC_ROD_GATE" | "RC_ROD_SUFFIX", bits) => {
                for bit in bits {
                    bool_marker(bit)?;
                }
            }
            _ => return Err("unknown, malformed or repeated diagnostic witness".into()),
        }
        Ok(())
    })?;
    if refused != diag.refusal.is_some() || refused == diag.admitted {
        return Err("diagnostic disposition differs from capture".into());
    }
    for (i, (t, w)) in trials.iter().zip(&guids).enumerate() {
        diag.trials_witnessed[i] = t.actor == w.actor
            && t.block_origin == w.progress
            && w.initial
                .zip(w.progress)
                .is_some_and(|(a, p)| (p[0] - a[0]) >= 11.5)
            && w.collision[0].zip(w.collision[1]).is_some_and(|(a, b)| {
                a.blocked()
                    && b.blocked()
                    && a.entity == b.entity
                    && pair_open(w.collision[2], w.collision[3], a.entity)
            })
            && match t.outcome {
                Outcome::Verified => diag.terminal_reasons[i].as_deref() == Some("arrival"),
                _ => diag.terminal_reasons[i].is_some(),
            };
    }
    Ok(diag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn receipt_stage_must_be_one_direct_campaign_in_the_local_temp_root() {
        let root = Path::new(r"C:\lab");
        assert!(stage_in(root, &root.join("rc-ap-00881afa")));
        for other in [
            r"D:\lab\rc-ap-00881afa",
            r"C:\lab\..\rc-ap-00881afa",
            r"C:\lab\rc-ap-00",
            r"C:\lab\rc-ap-0000000g",
            r"\\server\lab\rc-ap-00881afa",
        ] {
            assert!(!stage_in(root, Path::new(other)));
        }
    }
    #[test]
    fn brake_readiness_uses_the_same_240_ms_limit_as_the_motor() {
        let trial = Trial {
            actor: Some([1, 2, 3]),
            block_origin: None,
            arm: 1,
            selected_node: Some(1),
            progress_units: 0.0,
            reach_ms: None,
            outcome: Outcome::Unobserved,
        };
        let observed = |time| {
            let log =
                format!("L t: RC_RF_BRAKE s 1 1 2 3\nL t: RC_RF_READY s 1 1 2 3 {time} 35 1\n");
            read_face(log.as_bytes(), "s", std::slice::from_ref(&trial)).unwrap()[0].ready
        };
        assert!(observed("0.240"));
        assert!(!observed("0.241"));
    }
    #[test]
    fn diagnostic_requires_ordered_reversal_and_the_exact_hull_hit() {
        let header = "L t: RC_ROD_TRACE s 1 1 1 1";
        let log = format!(
            "{header} absent 0 0 0 1 -1 0 1\n\
            {header} legacy_box 2 2 0 1 -1 0 1\n\
            {header} present 4 2 13 0.4 4 0 0\n\
            {header} direct 4 2 13 0.2 4 0 0\n\
            {header} left 4 2 13 1 -1 0 1\n\
            {header} right 4 2 13 1 -1 0 1\n\
            {header} removed 0 0 0 1 -1 0 1\nL t: RC_ROD_ADMITTED s\n"
        );
        assert!(
            read_diagnostic(log.as_bytes(), "s", &[], false)
                .unwrap()
                .admitted
        );
        for bad in [
            log.replace("0.4 4 0 0", "0.4 5 0 0"),
            log.replace("removed 0 0 0 1 -1 0 1", "removed 4 2 13 0.3 4 0 0"),
            log.replace("absent 0", "removed 0"),
            format!("{log}L t: RC_RO_END s 1 1 1 1 0\nL t: RC_ROD_TERMINAL s 1 1 1 1 arrival\n"),
        ] {
            assert!(read_diagnostic(bad.as_bytes(), "s", &[], false).is_err());
        }
    }
    #[test]
    fn ownership_and_dispatch_are_required_before_pose_is_verified() {
        let mut lines = String::new();
        for (i, arm) in ARMS.into_iter().enumerate() {
            let trial = i + 1;
            let (node, y) = if arm == 0 { (2, -910) } else { (1, -690) };
            for row in [
                format!("OPEN s {trial} {trial} 1 4 {arm}"),
                format!("BLOCK s {trial} {trial} 1 4 -815 -800 164"),
                format!("MOTOR s {trial} {trial} 1 4 {node} -815 -800 164"),
                format!("POSE s {trial} {trial} 1 4 800 -722 {y} 164"),
                format!("END s {trial} {trial} 1 4 1"),
            ] {
                lines.push_str(&format!("L t: RC_RO_{row}\n"));
            }
        }
        lines.push_str("L t: RC_RO_COMPLETE s 4\n");
        assert!(read(Cursor::new(&lines), "s")
            .unwrap()
            .iter()
            .all(|t| t.outcome == Outcome::Verified));
        assert!(read(
            Cursor::new(lines.replace("MOTOR s 1 1 1 4", "MOTOR s 1 1 8 4")),
            "s"
        )
        .is_err());
        assert_eq!(
            read(
                Cursor::new(lines.replace("END s 1 1 1 4 1", "END s 1 1 1 4 2")),
                "s"
            )
            .unwrap()[0]
                .outcome,
            Outcome::Interrupted
        );
    }
}
