//! Scope and corroborate v2 approach outcomes from the owned engine.
use super::{digest, store, Result, HORIZON_MS};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

#[path = "observation/geometry.rs"]
mod geometry;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) struct Attempt {
    pub round: u32,
    pub life: u32,
    pub userid: u32,
    pub sequence: u32,
}

impl Attempt {
    pub(super) fn parse(fields: &[&str]) -> Option<Self> {
        let [round, life, userid, sequence] = fields else {
            return None;
        };
        let attempt = Self {
            round: round.parse().ok()?,
            life: life.parse().ok()?,
            userid: userid.parse().ok()?,
            sequence: sequence.parse().ok()?,
        };
        (attempt.round > 0
            && attempt.life > 0
            && (1..=65535).contains(&attempt.userid)
            && (1..=50_000).contains(&attempt.sequence))
        .then_some(attempt)
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Row {
    pub attempt: Attempt,
    pub team: u8,
    pub goal: u8,
    pub selected: u16,
    pub alternative: i32,
    pub travel: u32,
    pub alternate_travel: i32,
    reason: u32,
    elapsed: u32,
    progress: u16,
    stall: u32,
    damage_in: u16,
    damage_out: u32,
}

impl Row {
    pub fn effect(self, engaged: bool) -> super::Effect {
        super::Effect {
            elapsed_ms: self.elapsed,
            progress_bp: self.progress,
            stall_ms: self.stall,
            damage: self.damage_in,
            reached: self.reason == 3,
            engaged,
        }
    }
}

impl Row {
    pub(super) fn parse(line: &str, scope: &[&str; 4]) -> Option<Self> {
        let tokens: Vec<_> = line.split_ascii_whitespace().take(22).collect();
        if tokens.len() != 21 || tokens[0] != "rc_approach_v2" || tokens[1..5] != scope[..] {
            return None;
        }
        let attempt = Attempt::parse(&tokens[5..9])?;
        let mut values = [0_i32; 12];
        for (out, token) in values.iter_mut().zip(&tokens[9..]) {
            *out = token.parse().ok()?;
        }
        let [team, goal, selected, alternative, travel, alternate_travel, reason, elapsed, progress, stall, damage_in, damage_out] =
            values;
        if !(1..=2).contains(&team)
            || !(1..=2).contains(&goal)
            || !(0..=256).contains(&selected)
            || !(-1..=256).contains(&alternative)
            || selected == alternative
            || !(0..=250_000).contains(&travel)
            || (alternative == -1 && alternate_travel != -1)
            || (alternative >= 0 && !(0..=250_000).contains(&alternate_travel))
            || !(3..=8).contains(&reason)
            || !(1..=HORIZON_MS as i32).contains(&elapsed)
            || !(0..=10_000).contains(&progress)
            || !(0..=elapsed).contains(&stall)
            || !(0..=100).contains(&damage_in)
            || !(0..=3200).contains(&damage_out)
        {
            return None;
        }
        Some(Self {
            attempt,
            team: team as u8,
            goal: goal as u8,
            selected: selected as u16,
            alternative,
            travel: travel as u32,
            alternate_travel,
            reason: reason as u32,
            elapsed: elapsed as u32,
            progress: progress as u16,
            stall: stall as u32,
            damage_in: damage_in as u16,
            damage_out: damage_out as u32,
        })
    }
}

#[derive(Default, Debug, Serialize)]
struct Summary {
    retained: u32,
    duplicate_or_invalid: u32,
    corroborated_damage: u32,
    unmatched_damage: u32,
    interruption: u32,
    legal_alternative: u32,
    reached: u32,
    completed_horizon: u32,
    replanned: u32,
    goal_changed: u32,
    life_ended: u32,
}

#[derive(Default)]
struct Practice {
    active: Option<(u32, u32, u32)>,
    first: Option<Attempt>,
    first_ended: Option<(u32, u32)>,
    completed: u32,
}

#[derive(Default)]
struct Engine {
    hits: BTreeMap<Attempt, (u32, u32)>,
    trials: BTreeMap<Attempt, (u32, u32, u32)>,
    first_interruptions: BTreeMap<u32, u32>,
    campaign_completed: bool,
    completed_panel: bool,
}

fn observed_attack(payload: &str, userid: u32) -> bool {
    if !payload.starts_with("\"ReflexCore<") {
        return false;
    }
    let Some((actor, event)) = payload[1..].split_once("\" attacked \"") else {
        return false;
    };
    actor.starts_with(&format!("ReflexCore<{userid}><BOT><"))
        && event
            .split_once("(damage \"")
            .and_then(|(_, n)| n.split_once('"'))
            .and_then(|(n, _)| n.parse::<u32>().ok())
            .is_some_and(|n| n > 0)
}

fn scan_engine(reader: impl BufRead, session: &str) -> Result<Engine> {
    let mut engine = Engine::default();
    let mut practice = Practice::default();
    let mut started = BTreeSet::new();
    let mut open: Option<(Attempt, bool)> = None;
    for_line(reader, 4096, |line| {
        let Some((_, payload)) = line.strip_prefix("L ").and_then(|s| s.split_once(": ")) else {
            return Ok(());
        };
        let words: Vec<_> = payload.split_ascii_whitespace().take(9).collect();
        match words.as_slice() {
            ["RC_PRACTICE_START", index, round, life] => {
                let (index, round, life) = (
                    index.parse::<u32>()?,
                    round.parse::<u32>()?,
                    life.parse::<u32>()?,
                );
                if practice.active.is_some() || index != practice.completed + 1 || index > 36 {
                    return Err("invalid or duplicate practice start".into());
                }
                practice.active = Some((index, round, life));
                practice.first = None;
                practice.first_ended = None;
            }
            ["RC_PRACTICE_TERMINAL", index, placed] => {
                let index = index.parse::<u32>()?;
                if index != practice.completed + 1
                    || index > 36
                    || !matches!(*placed, "placed=0" | "placed=1")
                {
                    return Err("invalid or duplicate practice terminal witness".into());
                }
                if let Some((start, _, _)) = practice.active.take() {
                    if start != index || *placed != "placed=1" {
                        return Err("mismatched practice terminal witness".into());
                    }
                    if let (Some(first), Some((reason, total))) =
                        (practice.first.take(), practice.first_ended)
                    {
                        if matches!(reason, 3..=5) {
                            engine.trials.insert(first, (index, reason, total));
                        } else {
                            engine.first_interruptions.insert(index, reason);
                        }
                    }
                } else if *placed == "placed=1" {
                    return Err("missing practice start".into());
                }
                practice.completed += 1;
            }
            ["RC_PRACTICE_COMPLETE", "24"] if practice.completed == 24 => {
                engine.campaign_completed = true;
            }
            ["RC_PRACTICE_COMPLETE", "36"] if practice.completed == 36 => {
                engine.completed_panel = true;
            }
            ["RC_APPROACH_START", id, round, life, actor, sequence] if *id == session => {
                if let Some(attempt) = Attempt::parse(&[round, life, actor, sequence]) {
                    // A missing terminal witness cannot be joined over the next attempt.
                    open = None;
                    if !started.insert(attempt) {
                        engine.hits.remove(&attempt);
                        engine.trials.remove(&attempt);
                        if practice.first == Some(attempt) {
                            practice.first_ended = None;
                        }
                    } else {
                        if practice.first.is_none()
                            && practice.active.is_some_and(|(_, round, life)| {
                                round == attempt.round && life == attempt.life
                            })
                        {
                            practice.first = Some(attempt);
                        }
                        open = Some((attempt, false));
                    }
                }
            }
            ["RC_APPROACH_END", id, round, life, actor, sequence, reason, total]
                if *id == session =>
            {
                if let (Some((attempt, hit)), Some(end)) =
                    (open.take(), Attempt::parse(&[round, life, actor, sequence]))
                {
                    if attempt == end {
                        if let (Some(reason), Some(total)) = (
                            reason.strip_prefix("reason=").and_then(|n| n.parse().ok()),
                            total
                                .strip_prefix("damage_out=")
                                .and_then(|n| n.parse().ok()),
                        ) {
                            if hit {
                                engine.hits.insert(attempt, (reason, total));
                            }
                            if practice.first == Some(attempt) && matches!(reason, 3..=8) {
                                practice.first_ended = Some((reason, total));
                            }
                        }
                    }
                }
            }
            _ => {
                if let Some((attempt, hit)) = &mut open {
                    if !*hit {
                        *hit = observed_attack(payload, attempt.userid);
                    }
                }
            }
        }
        if started.len() > 50_000 {
            return Err("engine witness index exceeds its sample bound".into());
        }
        Ok(())
    })?;
    Ok(engine)
}

pub(super) fn for_line(
    mut reader: impl BufRead,
    bound: u64,
    mut visit: impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        let size = (&mut reader)
            .take(bound + 1)
            .read_until(b'\n', &mut buffer)?;
        if size == 0 || !buffer.ends_with(b"\n") && size as u64 <= bound {
            return Ok(());
        }
        if size as u64 > bound {
            return Err("approach evidence exceeds line bound".into());
        }
        visit(&String::from_utf8_lossy(&buffer))?;
    }
}

fn summarize(
    reader: impl BufRead,
    scope: &[&str; 4],
    engine: &Engine,
) -> Result<(Summary, Vec<Sample>)> {
    let mut rows = BTreeMap::new();
    let mut duplicate = BTreeSet::new();
    let mut summary = Summary::default();
    for_line(reader, 512, |line| {
        // Retained data from an earlier session is history.
        if line.split_ascii_whitespace().nth(4) != Some(scope[3]) {
            return Ok(());
        }
        if let Some(row) = Row::parse(line, scope) {
            let attempt = row.attempt;
            if rows.insert(attempt, row).is_some() {
                duplicate.insert(attempt);
                summary.duplicate_or_invalid += 1;
            }
        } else {
            summary.duplicate_or_invalid += 1;
        }
        Ok(())
    })?;
    let mut eligible = Vec::new();
    for (attempt, row) in rows {
        if duplicate.contains(&attempt) {
            continue;
        }
        summary.retained += 1;
        summary.legal_alternative += u32::from(row.alternative > 0);
        summary.interruption += u32::from(row.reason >= 6);
        summary.reached += u32::from(row.reason == 3);
        summary.completed_horizon += u32::from(matches!(row.reason, 4 | 5));
        summary.replanned += u32::from(row.reason == 6);
        summary.goal_changed += u32::from(row.reason == 7);
        summary.life_ended += u32::from(row.reason == 8);
        let engaged =
            row.damage_out > 0 && engine.hits.get(&attempt) == Some(&(row.reason, row.damage_out));
        if row.damage_out > 0 {
            if engaged {
                summary.corroborated_damage += 1;
            } else {
                summary.unmatched_damage += 1;
            }
        }
        if let Some(&(start, reason, damage_out)) = engine.trials.get(&attempt) {
            if row.selected > 0 && row.reason == reason && row.damage_out == damage_out {
                eligible.push(Sample {
                    start,
                    row,
                    engaged,
                });
            }
        }
    }
    eligible.sort_by_key(|sample: &Sample| sample.start);
    Ok((summary, eligible))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sample {
    pub start: u32,
    pub row: Row,
    pub engaged: bool,
}

#[derive(Serialize)]
pub(super) struct Cohort {
    pub map: String,
    pub routes: String,
    pub behavior: String,
    pub session: String,
    pub campaign_completed: bool,
    pub completed_panel: bool,
    summary: Summary,
    pub eligible: Vec<Sample>,
    pub first_interruptions: BTreeMap<u32, u32>,
}

pub(super) fn cohort(path: &Path) -> Result<Cohort> {
    read_cohort(path, false)
}

pub(super) fn panel(path: &Path) -> Result<Cohort> {
    read_cohort(path, true)
}

fn read_cohort(path: &Path, evaluation: bool) -> Result<Cohort> {
    let path = store::root(path)?;
    let (map, session) = store::scope(&path)?.ok_or("no owned lobby identity")?;
    let behavior = store::baseline(&path)?.ok_or("no owned behavior identity")?;
    let route_file = path
        .parent()
        .ok_or("missing lobby directory")?
        .join("learning-routes.txt");
    let routes = store::read_text(&route_file, 80)?.ok_or("no owned navigation graph identity")?;
    let routes = routes.trim_end_matches(['\r', '\n']);
    if !digest(routes, 64) {
        return Err("invalid navigation graph identity".into());
    }
    let server = path.ancestors().nth(4).ok_or("missing server directory")?;
    let witness = store::safe_file(&server.join("qconsole.log"), 32 * 1024 * 1024)?;
    let engine = match witness {
        Some(file) => scan_engine(BufReader::new(file.take(32 * 1024 * 1024 + 1)), &session)?,
        None => Engine::default(),
    };
    let (summary, eligible) =
        match store::safe_file(&path.join("approaches-v2.tsv"), 8 * 1024 * 1024)? {
            Some(file) => summarize(
                BufReader::new(file.take(8 * 1024 * 1024 + 1)),
                &[&map, routes, &behavior, &session],
                &engine,
            )?,
            None => (Summary::default(), Vec::new()),
        };
    Ok(Cohort {
        map,
        routes: routes.into(),
        behavior,
        session,
        campaign_completed: engine.campaign_completed && !engine.completed_panel,
        completed_panel: engine.completed_panel && !engine.campaign_completed,
        summary,
        first_interruptions: engine.first_interruptions,
        eligible: if engine.completed_panel && !evaluation {
            Vec::new()
        } else {
            eligible
        },
    })
}

pub(super) fn inspect(path: &Path) -> Result<()> {
    let data = cohort(path)?;
    let alternatives: Vec<_> = data
        .eligible
        .iter()
        .filter(|s| s.row.alternative > 0)
        .collect();
    let distinguishable = alternatives
        .iter()
        .filter(|s| s.row.travel.min(4096) != (s.row.alternate_travel as u32).min(4096))
        .count();
    let distinct_contexts = data
        .eligible
        .iter()
        .map(|s| (s.row.team, s.row.goal, s.row.selected))
        .collect::<BTreeSet<_>>()
        .len();
    let route_geometry = if data.campaign_completed {
        Some(geometry::audit(path, &data.routes, &data.eligible)?)
    } else {
        None
    };
    println!(
        "{}",
        serde_json::json!({
            "route_geometry":route_geometry,
            "schema":"reflexcore.cs16.learning.observation.v2","map":data.map,"routes":data.routes,"behavior":data.behavior,
            "session":data.session,"summary":data.summary,"practice_complete":data.campaign_completed,
            "eligible_practice_starts":data.eligible.len(),"qualification":"NOT_RUN",
            "eligible_with_alternative":alternatives.len(),"distinguishable_model_inputs":distinguishable,
            "eligible_contexts":distinct_contexts,
            "eligible_reached":data.eligible.iter().filter(|s| s.row.reason==3).count(),
            "eligible_corroborated_engagement":data.eligible.iter().filter(|s| s.engaged).count(),
            "eligible_stall_ms":data.eligible.iter().map(|s| u64::from(s.row.stall)).sum::<u64>(),
            "eligible_damage_received":data.eligible.iter().map(|s| u64::from(s.row.damage_in)).sum::<u64>()
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn practice_keeps_only_the_witnessed_first_selected_approach_per_start() {
        let session = "1".repeat(32);
        let scope = ["map", "routes", "behavior", session.as_str()];
        let marker = |i| {
            format!("L t: RC_APPROACH_START {session} 1 1 3 {i}\nL t: RC_APPROACH_END {session} 1 1 3 {i} reason=5 damage_out=0\n")
        };
        let trace = format!(
            "L t: RC_PRACTICE_START 1 1 1\n{}{}L t: RC_PRACTICE_TERMINAL 1 placed=1\n",
            marker(1),
            marker(2)
        );
        let row = |i| {
            format!("rc_approach_v2 map routes behavior {session} 1 1 3 {i} 1 1 3 5 400 450 5 7850 6000 300 0 0\n")
        };
        let rows = row(1) + &row(2);
        let engine = scan_engine(Cursor::new(trace.as_bytes()), &session).unwrap();
        let (_, eligible) = summarize(Cursor::new(rows.as_bytes()), &scope, &engine).unwrap();
        assert_eq!(eligible.len(), 1);
        assert_eq!(eligible[0].row.attempt.sequence, 1);
        assert!(!engine.campaign_completed);

        for bad in [
            trace.replace("reason=5", "reason=6"),
            trace.replace("damage_out=0", "damage_out=1"),
            trace.replace("START 1 1 1", "START 1 1 2"),
            trace.replace("TERMINAL 1 placed=1", ""),
        ] {
            let engine = scan_engine(Cursor::new(bad.as_bytes()), &session).unwrap();
            let (_, eligible) = summarize(Cursor::new(rows.as_bytes()), &scope, &engine).unwrap();
            assert!(eligible.is_empty());
        }
        let interrupted = trace.replacen("reason=5", "reason=6", 1);
        let engine = scan_engine(Cursor::new(interrupted.as_bytes()), &session).unwrap();
        assert_eq!(engine.first_interruptions.get(&1), Some(&6));
        assert!(engine.trials.is_empty());
    }

    #[test]
    fn only_damage_between_matching_engine_markers_is_corroborated() {
        let session = "1".repeat(32);
        let hit = r#""ReflexCore<3><BOT><TERRORIST>" attacked "Fixture<4><BOT><CT>" with "ak47" (damage "21")"#;
        let row = format!("rc_approach_v2 map routes behavior {session} 1 1 3 1 1 1 3 5 400 450 4 8000 6000 300 0 21\n");
        let trace = format!(
            "L t: RC_APPROACH_START {session} 1 1 3 1\nL t: {hit}\nL t: RC_APPROACH_END {session} 1 1 3 1 reason=4 damage_out=21\n"
        );
        let engine = scan_engine(Cursor::new(trace.as_bytes()), &session).unwrap();
        let scope = ["map", "routes", "behavior", session.as_str()];
        let (summary, _) = summarize(Cursor::new(row.as_bytes()), &scope, &engine).unwrap();
        assert_eq!(summary.corroborated_damage, 1);
        assert_eq!(summary.legal_alternative, 1);
        for bad in [
            trace.replace("<3><BOT>", "<5><BOT>"),
            trace.replace("1 1 3 1 reason=", "1 1 3 2 reason="),
            trace.replace("L t: \"ReflexCore", "L t: \"another\" say \"ReflexCore"),
            trace.replace("damage_out=21", "damage_out=22"),
        ] {
            let engine = scan_engine(Cursor::new(bad.as_bytes()), &session).unwrap();
            let (summary, _) = summarize(Cursor::new(row.as_bytes()), &scope, &engine).unwrap();
            assert_eq!(summary.corroborated_damage, 0);
            assert_eq!(summary.unmatched_damage, 1);
        }
        let (duplicate, _) = summarize(Cursor::new(row.repeat(2)), &scope, &engine).unwrap();
        assert_eq!(duplicate.retained, 0);
        assert_eq!(duplicate.duplicate_or_invalid, 1);
    }
}
