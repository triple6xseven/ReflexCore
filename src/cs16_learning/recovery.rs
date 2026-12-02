//! Independent readback for the bounded recovery development study.
use super::{adaptive, digest, observation, store, Path, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};

const TRIALS: usize = 16;
const LOG_BYTES: u64 = 4 << 20;
const HORIZON_MS: u32 = 2200;
type Point = [f64; 3];

#[derive(Deserialize)]
struct Receipt {
    schema: String,
    state: String,
    session: String,
    stage: std::path::PathBuf,
    planned: usize,
    terminal: usize,
    spent_s: f64,
    starts_sha256: String,
    protocol_sha256: String,
    fixture_module_sha256: String,
    opponent_sha256: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Actor {
    round: u32,
    life: u32,
    userid: u32,
}

impl Actor {
    fn parse(round: &str, life: &str, userid: &str) -> Result<Self> {
        let actor = Self {
            round: round.parse()?,
            life: life.parse()?,
            userid: userid.parse()?,
        };
        if actor.round == 0 || actor.life == 0 || !(1..=65535).contains(&actor.userid) {
            return Err("invalid recovery actor".into());
        }
        Ok(actor)
    }
}

fn point(x: &str, y: &str, z: &str) -> Result<Point> {
    let point = [x.parse::<f64>()?, y.parse::<f64>()?, z.parse::<f64>()?];
    if point.iter().any(|v| !v.is_finite() || v.abs() > 16_384.0) {
        return Err("invalid recovery coordinate".into());
    }
    Ok(point)
}

fn horizontal(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn distinguishable(origin: Point, a: Point, b: Point) -> bool {
    let distance = [horizontal(origin, a), horizontal(origin, b)];
    if distance[0].min(distance[1]) <= 31.99 || horizontal(a, b) < 63.99 {
        return false;
    }
    let dot = (a[0] - origin[0]) * (b[0] - origin[0]) + (a[1] - origin[1]) * (b[1] - origin[1]);
    let angle = (dot / (distance[0] * distance[1]))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees();
    angle >= 34.49
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    NoRecovery,
    NoDistinctChoice,
    Interrupted,
    Reached,
    TimedOut,
    PlacementUnavailable,
    MissingEvidence,
}

#[derive(Serialize)]
struct Trial {
    arm: usize,
    outcome: Outcome,
    motor_applied: bool,
    move_24_ms: Option<u32>,
    reached_ms: Option<u32>,
    best_progress_units: f64,
}

struct Choice {
    origin: Point,
    target: Point,
    motor: bool,
    last_ms: Option<u32>,
    move_24_ms: Option<u32>,
    reached_ms: Option<u32>,
    best_progress_units: f64,
}

impl Choice {
    fn pose(&mut self, ms: u32, at: Point) -> Result<()> {
        if ms > 3000 || self.last_ms.is_some_and(|last| ms <= last) {
            return Err("unordered or late recovery pose".into());
        }
        self.last_ms = Some(ms);
        if self.motor {
            let progress = horizontal(self.origin, self.target) - horizontal(at, self.target);
            self.best_progress_units = self.best_progress_units.max(progress);
            if progress >= 24.0 {
                self.move_24_ms.get_or_insert(ms);
            }
            if horizontal(at, self.target) <= 26.01 && (at[2] - self.target[2]).abs() <= 24.01 {
                self.reached_ms.get_or_insert(ms);
            }
        }
        Ok(())
    }
}

struct Open {
    actor: Actor,
    choice: Option<Choice>,
}

fn read_trials(reader: impl BufRead, session: &str, arms: &[usize]) -> Result<Vec<Trial>> {
    let mut trials = Vec::with_capacity(TRIALS);
    let mut open: Option<Open> = None;
    let mut complete = false;
    observation::for_line(reader, 4096, |line| {
        let Some((_, payload)) = line
            .strip_prefix("L ")
            .and_then(|line| line.split_once(": "))
        else {
            return Ok(());
        };
        if !payload.starts_with("RC_RD_") {
            return Ok(());
        }
        let fields: Vec<_> = payload.split_ascii_whitespace().take(18).collect();
        let [kind, bound, trial, rest @ ..] = fields.as_slice() else {
            return Err("malformed recovery evidence".into());
        };
        let number = trial.parse::<usize>()?;
        if *bound != session || complete {
            return Err("foreign or late recovery evidence".into());
        }
        if *kind == "RC_RD_COMPLETE"
            && number == TRIALS
            && trials.len() == TRIALS
            && rest.is_empty()
        {
            complete = true;
            return Ok(());
        }
        if number != trials.len() + 1 || number > TRIALS {
            return Err("missing or out-of-order recovery trial".into());
        }
        let arm = arms[number - 1];
        match (*kind, rest) {
            ("RC_RD_OPEN", [round, life, userid, actual]) => {
                if open.is_some() || actual.parse::<usize>()? != arm {
                    return Err("invalid or duplicate recovery opening".into());
                }
                open = Some(Open {
                    actor: Actor::parse(round, life, userid)?,
                    choice: None,
                });
            }
            (
                "RC_RD_CHOICE",
                [round, life, userid, a, b, chosen, ox, oy, oz, ax, ay, az, bx, by, bz],
            ) => {
                let current = open.as_mut().ok_or("recovery choice without open trial")?;
                let nodes = [a.parse::<u16>()?, b.parse::<u16>()?];
                let selected = chosen.parse::<u16>()?;
                let (origin, first, second) =
                    (point(ox, oy, oz)?, point(ax, ay, az)?, point(bx, by, bz)?);
                if current.actor != Actor::parse(round, life, userid)?
                    || current.choice.is_some()
                    || nodes[0] == nodes[1]
                    || !nodes.iter().all(|n| (1..=256).contains(n))
                    || selected != nodes[arm]
                    || !distinguishable(origin, first, second)
                {
                    return Err("unbound or indistinguishable recovery choice".into());
                }
                current.choice = Some(Choice {
                    origin,
                    target: [first, second][arm],
                    motor: false,
                    last_ms: None,
                    move_24_ms: None,
                    reached_ms: None,
                    best_progress_units: 0.0,
                });
            }
            ("RC_RD_MOTOR", [round, life, userid, x, y, z]) => {
                let current = open.as_mut().ok_or("recovery motor without open trial")?;
                if current.actor != Actor::parse(round, life, userid)? {
                    return Err("foreign recovery motor".into());
                }
                let choice = current
                    .choice
                    .as_mut()
                    .ok_or("recovery motor without choice")?;
                let at = point(x, y, z)?;
                if choice.motor
                    || horizontal(at, choice.origin) > 16.0
                    || (at[2] - choice.origin[2]).abs() > 16.0
                {
                    return Err("duplicate or distant recovery motor".into());
                }
                choice.motor = true;
            }
            ("RC_RD_POSE", [round, life, userid, ms, x, y, z]) => {
                let current = open.as_mut().ok_or("recovery pose without open trial")?;
                if current.actor != Actor::parse(round, life, userid)? {
                    return Err("foreign recovery pose".into());
                }
                current
                    .choice
                    .as_mut()
                    .ok_or("recovery pose without choice")?
                    .pose(ms.parse()?, point(x, y, z)?)?;
            }
            ("RC_RD_END", [kind, recoveries]) => {
                let recoveries = recoveries.parse::<u32>()?;
                if recoveries > 100 {
                    return Err("unbounded recovery attempts".into());
                }
                let current = open.take();
                let choice = current.as_ref().and_then(|opening| opening.choice.as_ref());
                let outcome = match (*kind, &current, choice) {
                    ("5", None, None) if recoveries == 0 => Outcome::PlacementUnavailable,
                    ("1", Some(_), None) if recoveries == 0 => Outcome::NoRecovery,
                    ("1", Some(_), None) => Outcome::NoDistinctChoice,
                    ("2", Some(_), Some(_)) => Outcome::Interrupted,
                    ("3", Some(_), Some(c))
                        if c.reached_ms.is_some() && c.last_ms == c.reached_ms =>
                    {
                        Outcome::Reached
                    }
                    ("4", Some(_), Some(c))
                        if c.motor
                            && c.reached_ms.is_none()
                            && c.last_ms.is_some_and(|ms| ms >= HORIZON_MS) =>
                    {
                        Outcome::TimedOut
                    }
                    ("3" | "4", Some(_), Some(_)) => Outcome::MissingEvidence,
                    _ => return Err("invalid recovery terminal classification".into()),
                };
                if choice.is_some() && recoveries == 0 {
                    return Err("a recovery choice needs an observed trigger".into());
                }
                trials.push(Trial {
                    arm,
                    outcome,
                    motor_applied: choice.is_some_and(|c| c.motor),
                    move_24_ms: choice.and_then(|c| c.move_24_ms),
                    reached_ms: choice.and_then(|c| c.reached_ms),
                    best_progress_units: choice.map_or(0.0, |c| c.best_progress_units),
                });
            }
            _ => return Err("unknown or malformed recovery witness".into()),
        }
        Ok(())
    })?;
    if !complete {
        return Err("incomplete recovery trial stream".into());
    }
    Ok(trials)
}

fn schedule(text: &str) -> Result<[usize; TRIALS]> {
    let mut arms = [0; TRIALS];
    let mut poses = BTreeSet::new();
    let mut first = None;
    let mut previous = 0;
    for (index, line) in text.lines().enumerate() {
        let fields: Vec<_> = line.split_ascii_whitespace().take(6).collect();
        let [site @ ("0" | "1"), x, y, z, arm @ ("0" | "1")] = fields.as_slice() else {
            return Err("malformed recovery schedule".into());
        };
        let at = point(x, y, z)?.map(f64::to_bits);
        if index >= TRIALS {
            return Err("too many recovery development trials".into());
        }
        let arm = arm.parse::<usize>()?;
        if index % 2 == 0 {
            if arm != (index / 2) % 2 || !poses.insert(at) {
                return Err(
                    "recovery development poses must be disjoint and counterbalanced".into(),
                );
            }
            first = Some((*site, at));
        } else if first != Some((*site, at)) || arms[index - 1] == arm {
            return Err("recovery arms must share the same starting pose".into());
        }
        previous = index + 1;
        arms[index] = arm;
    }
    if previous != TRIALS {
        return Err("missing recovery development starts".into());
    }
    Ok(arms)
}

fn verify_hash(path: &Path, max: u64, hash: &str) -> Result<()> {
    if adaptive::sha_bytes(path, max)? != hash.to_ascii_lowercase() {
        return Err("recovery evidence identity differs".into());
    }
    Ok(())
}

pub(super) fn inspect(evidence: &Path) -> Result<()> {
    let receipt: Receipt = store::json_file(&evidence.join("recovery-development.json"), 8192)?;
    if receipt.schema != "reflexcore.cs16.recovery-development.v1"
        || receipt.state != "recovery_development_captured"
        || receipt.planned != TRIALS
        || receipt.terminal != TRIALS
        || !digest(&receipt.session, 32)
        || !(0.0..=305.0).contains(&receipt.spent_s)
        || store::safe_file(&evidence.join("recovery-development.owner"), 128)?.is_none()
    {
        return Err("no complete owned recovery development run".into());
    }
    verify_hash(
        &evidence.join("protocol.md"),
        32 << 10,
        &receipt.protocol_sha256,
    )?;
    let server = receipt.stage.join("s");
    let game = server.join("cstrike");
    let lobby = game.join("addons/reflex-lobby");
    let learning = store::root(&lobby.join("learning"))?;
    let (map, session) = store::scope(&learning)?.ok_or("missing owned recovery identity")?;
    if session != receipt.session
        || store::baseline(&learning)?.as_deref() != Some(&receipt.fixture_module_sha256)
        || store::read_text(&lobby.join("learning-routes.txt"), 80)?.as_deref()
            != Some(&adaptive::fixed_routes(&lobby)?)
    {
        return Err("recovery run does not match the owned scope".into());
    }
    verify_hash(&game.join("maps/de_dust2.bsp"), 64 << 20, &map)?;
    verify_hash(
        &game.join("addons/amxmodx/plugins/reflexcore_lobby.amxx"),
        2 << 20,
        &receipt.fixture_module_sha256,
    )?;
    verify_hash(
        &game.join("addons/yapb/bin/yapb.dll"),
        8 << 20,
        &receipt.opponent_sha256,
    )?;
    let starts = store::read_text(&lobby.join("practice-starts.txt"), 8192)?
        .ok_or("missing recovery schedule")?;
    use sha2::{Digest, Sha256};
    if format!("{:x}", Sha256::digest(starts.as_bytes()))
        != receipt.starts_sha256.to_ascii_lowercase()
    {
        return Err("recovery schedule digest differs".into());
    }
    let arms = schedule(&starts)?;
    let log_file = store::safe_file(&server.join("qconsole.log"), LOG_BYTES)?
        .ok_or("missing engine recovery log")?;
    let trials = read_trials(
        BufReader::new(log_file.take(LOG_BYTES + 1)),
        &session,
        &arms,
    )?;
    let observable = |trial: &Trial| matches!(trial.outcome, Outcome::Reached | Outcome::TimedOut);
    let pairs = trials
        .chunks_exact(2)
        .filter(|pair| pair.iter().all(observable));
    let paired = pairs.clone().count();
    let varied = pairs
        .filter(|p| {
            p[0].outcome != p[1].outcome
                || p[0]
                    .reached_ms
                    .zip(p[1].reached_ms)
                    .is_some_and(|(a, b)| a.abs_diff(b) >= 250)
        })
        .count();
    let reached = trials
        .iter()
        .filter(|t| t.outcome == Outcome::Reached)
        .count();
    let unexplained = trials
        .iter()
        .filter(|t| t.outcome == Outcome::MissingEvidence)
        .count();
    println!(
        "{}",
        serde_json::json!({
            "schema":"reflexcore.cs16.recovery-development-readback.v1",
            "session":session,"engine_terminal":trials.len(),
            "paired":paired,"varied_pairs":varied,"reached":reached,"unexplained":unexplained,
            "eligible_to_design_training":unexplained == 0 && paired >= 4 && varied > 0 && reached > 0,
            "trials":trials,
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn readback_distinguishes_no_choice_missing_motion_and_arrival() {
        let mut rows = vec![
            "RC_RD_OPEN s 1 4 5 6 0".to_string(),
            "RC_RD_CHOICE s 1 4 5 6 3 4 3 0 0 0 100 0 0 0 100 0".into(),
            "RC_RD_MOTOR s 1 4 5 6 0 0 0".into(),
            "RC_RD_POSE s 1 4 5 6 400 90 0 0".into(),
            "RC_RD_END s 1 3 1".into(),
            "RC_RD_OPEN s 2 5 6 6 0".into(),
            "RC_RD_END s 2 1 1".into(),
            "RC_RD_OPEN s 3 6 7 6 0".into(),
            "RC_RD_CHOICE s 3 6 7 6 3 4 3 0 0 0 100 0 0 0 100 0".into(),
            "RC_RD_END s 3 3 1".into(),
        ];
        rows.extend((4..=TRIALS).map(|id| format!("RC_RD_END s {id} 5 0")));
        rows.push("RC_RD_COMPLETE s 16".into());
        let log = rows
            .iter()
            .map(|row| format!("L date: {row}\n"))
            .collect::<String>();
        let parse = |s: &str| read_trials(Cursor::new(s), "s", &[0; TRIALS]);
        let observed = parse(&log).unwrap();
        assert_eq!(observed[0].outcome, Outcome::Reached);
        assert_eq!(observed[0].move_24_ms, Some(400));
        assert_eq!(observed[1].outcome, Outcome::NoDistinctChoice);
        assert_eq!(observed[2].outcome, Outcome::MissingEvidence);
        assert_eq!(observed[3].outcome, Outcome::PlacementUnavailable);
        assert!(parse(&log.replace("MOTOR s 1 4 5 6", "MOTOR s 1 4 5 7")).is_err());
        assert!(parse(&log.replace("CHOICE s 1 4 5 6 3 4 3", "CHOICE s 1 4 5 6 3 4 4")).is_err());
        assert!(parse(&log.replace("RC_RD_END s 2 1 1", "RC_RD_END s 1 1 1")).is_err());
        assert!(parse(&log.replace(" 100 0 0 0 100 0", " 100 0 0 110 0 0")).is_err());
        assert!(parse(&log.replace("RC_RD_COMPLETE s 16", "")).is_err());
    }
}
