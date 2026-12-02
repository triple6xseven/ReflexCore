//! Read-only verification of the frozen, owned reversible obstruction probe.
use super::{digest, observation, store, Path, Result};
use crate::recovery_outcome::{classify, Outcome};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read};

const ARMS: [u8; 4] = [0, 1, 1, 0];
const ENDPOINTS: [[f64; 3]; 2] = [[-722.0, -690.0, 164.1], [-722.0, -910.0, 167.45]];
type Point = [f64; 3];
type Actor = [u32; 3];

#[derive(Deserialize)]
struct Receipt {
    state: String,
    listener_verified: bool,
    planned: usize,
    terminal: usize,
    stage: std::path::PathBuf,
    session: String,
    protocol_sha256: String,
    fixture_module_sha256: String,
}

#[derive(Serialize)]
struct Trial {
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
fn check(path: &Path, max: u64, hash: &str) -> Result<()> {
    let file = store::safe_file(path, max)?.ok_or("missing obstruction artifact")?;
    let mut sha = Sha256::new();
    let n = std::io::copy(&mut file.take(max + 1), &mut sha)?;
    if n > max || format!("{:x}", sha.finalize()) != hash.to_ascii_lowercase() {
        return Err("obstruction artifact digest mismatch".into());
    }
    Ok(())
}
pub(super) fn inspect(path: &Path) -> Result<()> {
    let r: Receipt = store::json_file(&path.join("recovery-obstruction.json"), 8192)?;
    if r.state != "obstruction_captured"
        || !r.listener_verified
        || r.planned != 4
        || r.terminal != 4
        || !digest(&r.session, 32)
        || store::safe_file(&path.join("acquisition.owner"), 128)?.is_none()
    {
        return Err("no complete owned obstruction capture".into());
    }
    check(&path.join("protocol.md"), 32768, &r.protocol_sha256)?;
    let server = r.stage.join("s");
    let game = server.join("cstrike");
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
    let file = store::safe_file(&server.join("qconsole.log"), 4 << 20)?
        .ok_or("missing obstruction log")?;
    let trials = read(BufReader::new(file.take((4 << 20) + 1)), &session)?;
    let passed = trials
        .iter()
        .all(|t| t.selected_node == Some(2 - t.arm) && t.outcome == Outcome::Verified);
    println!(
        "{}",
        serde_json::json!({"schema":"reflexcore.cs16.obstruction-readback.v1","qualified_probe":passed,"trials":trials})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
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
