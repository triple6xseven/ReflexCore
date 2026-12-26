//! Scope and corroborate v2 approach outcomes from the owned engine.
use super::{digest, store, Result, HORIZON_MS};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

#[path = "observation/geometry.rs"]
mod geometry;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Attempt {
    round: u32,
    life: u32,
    userid: u32,
    sequence: u32,
}

impl Attempt {
    fn parse(fields: &[&str]) -> Option<Self> {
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
    attempt: Attempt,
    pub team: u8,
    pub goal: u8,
    pub selected: u16,
    pub alternative: i32,
    pub travel: u32,
    // Keep the existing persisted Sample shape and qualification input unchanged.
    #[serde(skip)]
    alternate_travel: Option<u32>,
    reason: u32,
    elapsed: u32,
    progress: u16,
    stall: u32,
    damage_in: u16,
    damage_out: u32,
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
            alternate_travel: u32::try_from(alternate_travel).ok(),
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
    owner_attacks_in_open_intervals: u32,
    witnessed_route_steps: u32,
    closer_after_route_step: u32,
    retained: u32,
    duplicate_or_invalid: u32,
    corroborated_damage: u32,
    unmatched_damage: u32,
    interruption: u32,
    legal_alternative: u32,
    equal_recorded_travel: u32,
    different_recorded_travel: u32,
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
    owner_attacks_in_open_intervals: u32,
    moves: BTreeMap<Attempt, (RouteStep, u32, u32)>,
    hits: BTreeMap<Attempt, (u32, u32)>,
    trials: BTreeMap<Attempt, (u32, u32, u32)>,
    campaign_completed: bool,
}

fn discard_attempt(engine: &mut Engine, practice: &mut Practice, attempt: Attempt) {
    engine.moves.remove(&attempt);
    engine.hits.remove(&attempt);
    engine.trials.remove(&attempt);
    if practice.first == Some(attempt) {
        practice.first_ended = None;
    }
}

fn observed_attack(payload: &str) -> Option<(&str, u32)> {
    let (identity, event) = payload.strip_prefix('"')?.split_once("\" attacked \"")?;
    let (name, actor) = identity.split_once('<')?;
    let owned_name = match name {
        "ReflexCore" | "ReflexCore [BOT]" => true,
        numbered => numbered
            .strip_prefix('(')
            .and_then(|value| value.strip_suffix(")ReflexCore [BOT]"))
            .is_some_and(|number| {
                number
                    .parse::<u8>()
                    .is_ok_and(|slot| (1..32).contains(&slot) && slot.to_string() == number)
            }),
    };
    if !owned_name {
        return None;
    }
    let (userid, _) = actor.split_once("><BOT><")?;
    let actor_id = userid.parse::<u32>().ok()?;
    if userid != actor_id.to_string() {
        return None;
    }
    event
        .split_once("(damage \"")
        .and_then(|(_, n)| n.split_once('"'))
        .and_then(|(n, _)| n.parse::<u32>().ok())
        .filter(|&n| n > 0)
        .map(|_| (name, actor_id))
}

struct RouteStep {
    selected: u16,
    alternative: i32,
    before: u32,
    after: u32,
}

impl RouteStep {
    fn parse(fields: &[&str]) -> Option<Self> {
        let [selected, alternative, before, after] = fields else {
            return None;
        };
        let step = Self {
            selected: selected.parse().ok()?,
            alternative: alternative.parse().ok()?,
            before: before.parse().ok()?,
            after: after.parse().ok()?,
        };
        ((1..=256).contains(&step.selected)
            && (1..=256).contains(&step.alternative)
            && i32::from(step.selected) != step.alternative
            && step.before <= 1_000_000
            && step.after <= 1_000_000)
            .then_some(step)
    }
}

struct Interval {
    attempt: Attempt,
    hit: bool,
    open: bool,
    step: Option<RouteStep>,
}

#[derive(Default)]
struct Markers {
    started: bool,
    ended: bool,
    step_seen: bool,
}

// Count out-of-order receipts against the same budget as complete attempts.
fn markers_for(index: &mut BTreeMap<Attempt, Markers>, key: Attempt) -> Result<&mut Markers> {
    if index.len() >= 50_000 && !index.contains_key(&key) {
        return Err("engine witness index exceeds its sample bound".into());
    }
    Ok(index.entry(key).or_default())
}

fn scan_engine(reader: impl BufRead, session: &str) -> Result<Engine> {
    let mut engine = Engine::default();
    let mut practice = Practice::default();
    let mut markers = BTreeMap::new();
    let mut intervals = BTreeMap::<u32, Interval>::new();
    let mut latest_round = 0;
    for_line(reader, 4096, |line| {
        let Some((_, payload)) = line.strip_prefix("L ").and_then(|s| s.split_once(": ")) else {
            return Ok(());
        };
        let words: Vec<_> = payload.split_ascii_whitespace().take(11).collect();
        match words.as_slice() {
            ["RC_PRACTICE_START", index, round, life] => {
                let (index, round, life) = (
                    index.parse::<u32>()?,
                    round.parse::<u32>()?,
                    life.parse::<u32>()?,
                );
                if practice.active.is_some() || index != practice.completed + 1 || index > 24 {
                    return Err("invalid or duplicate practice start".into());
                }
                practice.active = Some((index, round, life));
                practice.first = None;
                practice.first_ended = None;
            }
            ["RC_PRACTICE_TERMINAL", index, placed] => {
                let index = index.parse::<u32>()?;
                if index != practice.completed + 1
                    || index > 24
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
                        engine.trials.insert(first, (index, reason, total));
                    }
                } else if *placed == "placed=1" {
                    return Err("missing practice start".into());
                }
                practice.completed += 1;
            }
            ["RC_PRACTICE_COMPLETE", "24"] if practice.completed == 24 => {
                engine.campaign_completed = true;
            }
            ["RC_APPROACH_START", id, round, life, actor, sequence] if *id == session => {
                if let Some(attempt) = Attempt::parse(&[round, life, actor, sequence]) {
                    let seen = markers_for(&mut markers, attempt)?;
                    if std::mem::replace(&mut seen.started, true) {
                        discard_attempt(&mut engine, &mut practice, attempt);
                        if let Some(interval) = intervals.get_mut(&attempt.userid) {
                            if interval.attempt == attempt {
                                interval.open = false;
                            }
                        }
                    } else if attempt.round >= latest_round {
                        if attempt.round > latest_round {
                            intervals.clear();
                            latest_round = attempt.round;
                        }
                        if intervals.get(&attempt.userid).is_some_and(|previous| {
                            (attempt.life, attempt.sequence)
                                <= (previous.attempt.life, previous.attempt.sequence)
                        }) {
                            return Ok(());
                        }
                        if practice.first.is_none()
                            && practice.active.is_some_and(|(_, round, life)| {
                                round == attempt.round && life == attempt.life
                            })
                        {
                            practice.first = Some(attempt);
                        }
                        // A new attempt replaces only this actor's previous open interval.
                        intervals.insert(
                            attempt.userid,
                            Interval {
                                attempt,
                                hit: false,
                                open: true,
                                step: None,
                            },
                        );
                    }
                }
            }
            ["RC_APPROACH_MOVE", id, round, life, actor, sequence, fields @ ..]
                if *id == session =>
            {
                let Some(attempt) = Attempt::parse(&[round, life, actor, sequence]) else {
                    return Ok(());
                };
                let seen = markers_for(&mut markers, attempt)?;
                let duplicate = std::mem::replace(&mut seen.step_seen, true);
                // Late or repeated receipt for an already closed attempt revokes its witness.
                engine.moves.remove(&attempt);
                let Some(interval) = intervals.get_mut(&attempt.userid) else {
                    return Ok(());
                };
                if interval.attempt != attempt || !interval.open {
                    return Ok(());
                }
                interval.step = if duplicate {
                    None
                } else {
                    RouteStep::parse(fields)
                };
            }
            ["RC_APPROACH_END", id, round, life, actor, sequence, reason, total]
                if *id == session =>
            {
                let end = Attempt::parse(&[round, life, actor, sequence]);
                let Some(attempt) = end else {
                    return Ok(());
                };
                let seen = markers_for(&mut markers, attempt)?;
                if !seen.started {
                    // Ignore the orphan for damage as before. It precludes a unique movement.
                    seen.step_seen = true;
                    return Ok(());
                }
                if std::mem::replace(&mut seen.ended, true) {
                    discard_attempt(&mut engine, &mut practice, attempt);
                    return Ok(());
                }
                let Some(interval) = intervals.get_mut(&attempt.userid) else {
                    return Ok(());
                };
                if !interval.open || interval.attempt != attempt {
                    return Ok(());
                }
                interval.open = false;
                if let (Some(reason), Some(total)) = (
                    reason.strip_prefix("reason=").and_then(|n| n.parse().ok()),
                    total
                        .strip_prefix("damage_out=")
                        .and_then(|n| n.parse().ok()),
                ) {
                    if interval.hit {
                        engine.hits.insert(attempt, (reason, total));
                    }
                    if let Some(step) = interval.step.take() {
                        engine.moves.insert(attempt, (step, reason, total));
                    }
                    if practice.first == Some(attempt) && matches!(reason, 3..=5) {
                        practice.first_ended = Some((reason, total));
                    }
                }
            }
            _ => {
                if let Some((name, userid)) = observed_attack(payload) {
                    if let Some(interval) = intervals.get_mut(&userid).filter(|window| window.open)
                    {
                        if name == "ReflexCore" {
                            interval.hit = true;
                        } else {
                            engine.owner_attacks_in_open_intervals += 1;
                        }
                    }
                }
            }
        }
        Ok(())
    })?;
    Ok(engine)
}

fn for_line(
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
    let mut summary = Summary {
        owner_attacks_in_open_intervals: engine.owner_attacks_in_open_intervals,
        ..Summary::default()
    };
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
        if let Some((step, reason, total)) = engine.moves.get(&attempt) {
            if (step.selected, step.alternative, *reason, *total)
                == (row.selected, row.alternative, row.reason, row.damage_out)
            {
                summary.witnessed_route_steps += 1;
                summary.closer_after_route_step += u32::from(step.after < step.before);
            }
        }
        summary.legal_alternative += u32::from(row.alternative > 0);
        if let Some(distance) = row
            .alternate_travel
            .filter(|_| row.selected > 0 && row.alternative > 0)
        {
            summary.equal_recorded_travel += u32::from(distance == row.travel);
            summary.different_recorded_travel += u32::from(distance != row.travel);
        }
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
    summary: Summary,
    pub eligible: Vec<Sample>,
}

pub(super) fn cohort(path: &Path) -> Result<Cohort> {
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
        campaign_completed: engine.campaign_completed,
        summary,
        eligible,
    })
}

pub(super) fn inspect(path: &Path) -> Result<()> {
    let path = store::root(path)?;
    let data = cohort(&path)?;
    // Existing historical reports without the four original routes stay readable.
    let (state, audit) = if !data.campaign_completed {
        ("not_complete", None)
    } else {
        match geometry::audit(&path, &data.routes, &data.eligible) {
            Ok(report) => ("available", Some(report)),
            Err(_) => ("unavailable", None),
        }
    };
    println!(
        "{}",
        serde_json::json!({
            "schema":"reflexcore.cs16.learning.observation.v2","map":data.map,"routes":data.routes,"behavior":data.behavior,
            "session":data.session,"summary":data.summary,"practice_complete":data.campaign_completed,
            "eligible_practice_starts":data.eligible.len(),"qualification":"NOT_RUN",
            "route_geometry_state":state,"route_geometry":audit
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn route_step_requires_one_matching_dispatch_inside_its_terminal_interval() {
        let session = "1".repeat(32);
        let scope = ["map", "routes", "policy", session.as_str()];
        let start = format!("L t: RC_APPROACH_START {session} 1 4 3 2\n");
        let step = format!("L t: RC_APPROACH_MOVE {session} 1 4 3 2 7 11 450 412\n");
        let end = format!("L t: RC_APPROACH_END {session} 1 4 3 2 reason=5 damage_out=0\n");
        let row = format!("rc_approach_v2 map routes policy {session} 1 4 3 2 1 1 7 11 400 450 5 7850 6000 300 0 0\n");
        let verify = |trace: String, rows: &str| {
            let engine = scan_engine(trace.as_bytes(), &session).unwrap();
            let (summary, training) = summarize(rows.as_bytes(), &scope, &engine).unwrap();
            assert!(training.is_empty());
            (
                summary.witnessed_route_steps,
                summary.closer_after_route_step,
            )
        };
        let good = format!("{start}{step}{end}");
        assert_eq!(verify(good.clone(), &row), (1, 1));
        // A late duplicate for another actor cannot erase this actor's witness.
        let other = |s: &str| s.replace("1 4 3 2", "1 4 8 2");
        assert_eq!(
            verify(
                format!("{start}{}{step}{}{end}", other(&good), other(&step)),
                &format!("{row}{}", other(&row))
            ),
            (1, 1)
        );
        for after in ["450", "460"] {
            assert_eq!(verify(good.replace("412", after), &row), (1, 0));
        }
        for invalid in [
            format!("{start}{end}"),
            format!("{step}{start}{end}"),
            format!("{step}{good}"),
            format!("{end}{good}"),
            format!("{}{good}", step.replace("450 412", "bad")),
            format!("{start}{step}{}{end}", step.replace("450 412", "bad")),
            format!("{start}{step}"),
            format!("{start}{step}{step}{end}"),
            format!("{good}{step}"),
            format!("{good}{end}"),
            good.replace("450 412", "450 412 extra"),
            good.replace("450 412", "450 -3"),
            good.replace("7 11 450", "11 7 450"),
            good.replace("reason=5", "reason=6"),
        ] {
            assert_eq!(verify(invalid, &row), (0, 0));
        }
        for foreign_key in ["2 4 3 2", "1 5 3 2", "1 4 8 2", "1 4 3 1"] {
            let foreign = step.replace("1 4 3 2", foreign_key);
            assert_eq!(verify(format!("{start}{foreign}{end}"), &row), (0, 0));
        }
        assert_eq!(verify(good.clone(), &row.repeat(2)), (0, 0));
        assert_eq!(verify(good, &row.replace("policy", "earlier")), (0, 0));
    }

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
        assert_eq!(summary.equal_recorded_travel, 0);
        assert_eq!(summary.different_recorded_travel, 1);
        let same = row.replace("400 450", "400 400");
        let (equal, _) = summarize(Cursor::new(same.as_bytes()), &scope, &engine).unwrap();
        assert_eq!(equal.equal_recorded_travel, 1);
        assert_eq!(equal.different_recorded_travel, 0);
        let missing = row.replace("3 5 400 450", "3 -1 400 -1");
        let (unknown, _) = summarize(Cursor::new(missing.as_bytes()), &scope, &engine).unwrap();
        assert_eq!(unknown.equal_recorded_travel, 0);
        assert_eq!(unknown.different_recorded_travel, 0);
        for bad in [
            trace.replace("<3><BOT>", "<5><BOT>"),
            trace.replace("ReflexCore<", "ReflexCore [BOT]<"),
            trace.replace("ReflexCore<3>", "ReflexCore<03>"),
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

    #[test]
    fn repeated_engine_terminal_quarantines_only_its_exact_actor_attempt() {
        let session = "1".repeat(32);
        let scope = ["map", "routes", "behavior", session.as_str()];
        let start = |userid| format!("L t: RC_APPROACH_START {session} 1 1 {userid} 1\n");
        let end = |userid, damage| {
            format!("L t: RC_APPROACH_END {session} 1 1 {userid} 1 reason=4 damage_out={damage}\n")
        };
        let hit = |userid| {
            format!("L t: \"ReflexCore<{userid}><BOT><TERRORIST>\" attacked \"Fixture<4><BOT><CT>\" with \"ak47\" (damage \"21\")\n")
        };
        let row = |userid| {
            format!("rc_approach_v2 map routes behavior {session} 1 1 {userid} 1 1 1 3 5 400 450 4 8000 6000 300 0 21\n")
        };
        let rows = row(3) + &row(7);
        for duplicate in [None, Some(21), Some(22)] {
            let trace = format!(
                "L t: RC_PRACTICE_START 1 1 1\n{}{}{}L t: RC_PRACTICE_TERMINAL 1 placed=1\nL t: RC_PRACTICE_START 2 1 1\n{}{}{}{}L t: RC_PRACTICE_TERMINAL 2 placed=1\n",
                start(3), hit(3), end(3, 21), start(7),
                duplicate.map(|damage| end(3, damage)).unwrap_or_default(),
                hit(7), end(7, 21)
            );
            let engine = scan_engine(Cursor::new(trace.as_bytes()), &session).unwrap();
            let (summary, eligible) =
                summarize(Cursor::new(rows.as_bytes()), &scope, &engine).unwrap();
            assert_eq!(summary.retained, 2);
            assert_eq!(
                summary.corroborated_damage,
                if duplicate.is_some() { 1 } else { 2 }
            );
            assert_eq!(summary.unmatched_damage, u32::from(duplicate.is_some()));
            let users: Vec<_> = eligible
                .iter()
                .map(|sample| sample.row.attempt.userid)
                .collect();
            assert_eq!(
                users,
                if duplicate.is_some() {
                    vec![7]
                } else {
                    vec![3, 7]
                }
            );
        }
    }

    #[test]
    fn recognizes_goldsrc_owner_display_names_without_using_them_as_userids() {
        let attack = |name: &str| {
            format!(
                r#""{name}<17><BOT><CT>" attacked "target<2><BOT><TERRORIST>" with "usp" (damage "21")"#
            )
        };
        for name in ["ReflexCore", "ReflexCore [BOT]", "(2)ReflexCore [BOT]"] {
            assert_eq!(observed_attack(&attack(name)), Some((name, 17)));
        }
        for name in [
            "(02)ReflexCore [BOT]",
            "(32)ReflexCore [BOT]",
            "other [BOT]",
        ] {
            assert_eq!(observed_attack(&attack(name)), None);
        }
        assert_eq!(
            observed_attack(&attack("ReflexCore [BOT]").replacen("><BOT>", "><HUMAN>", 1)),
            None
        );
    }

    #[test]
    fn stale_starts_still_count_toward_the_engine_index_bound() {
        use std::fmt::Write as _;

        let session = "1".repeat(32);
        let mut trace = format!("L t: RC_APPROACH_START {session} 1 2 3 1\n");
        for sequence in 1..=50_000 {
            writeln!(
                &mut trace,
                "L t: RC_APPROACH_START {session} 1 1 3 {sequence}"
            )
            .unwrap();
        }

        let error = scan_engine(Cursor::new(trace.as_bytes()), &session)
            .err()
            .expect("stale starts must not escape the witness index bound");
        assert_eq!(
            error.to_string(),
            "engine witness index exceeds its sample bound"
        );
    }

    #[test]
    fn interleaved_intervals_match_only_exact_actor_and_lifecycle() {
        let session = "1".repeat(32);
        let other_session = "2".repeat(32);
        let format_start = |round, life, userid, sequence| {
            format!("L t: RC_APPROACH_START {session} {round} {life} {userid} {sequence}\n")
        };
        let format_end = |round, life, userid, sequence| {
            format!("L t: RC_APPROACH_END {session} {round} {life} {userid} {sequence} reason=4 damage_out=21\n")
        };
        let hit = |userid| {
            format!("L t: \"ReflexCore<{userid}><BOT><TERRORIST>\" attacked \"Fixture<4><BOT><CT>\" with \"ak47\" (damage \"21\")\n")
        };
        let key = |round, life, userid, sequence| Attempt {
            round,
            life,
            userid,
            sequence,
        };
        let first = key(1, 1, 3, 1);
        let other = key(1, 1, 7, 1);
        let next_life = key(1, 2, 3, 2);
        // Unknown ends must not close a current interval; an unrelated attack
        // must not witness the actor whose end appears at that point in the log.
        let trace = format_start(1, 1, 3, 1)
            + &format_start(1, 1, 7, 1)
            + &format_end(1, 1, 99, 1)
            + &format_end(1, 2, 3, 1)
            + &hit(99)
            + &format_end(1, 1, 7, 1).replace(&session, &other_session)
            + &hit(7)
            + &hit(3)
            + &format_end(1, 1, 3, 1)
            + &format_end(1, 1, 7, 1);
        let engine = scan_engine(Cursor::new(trace.as_bytes()), &session).unwrap();
        assert_eq!(engine.hits.get(&first), Some(&(4, 21)));
        assert_eq!(engine.hits.get(&other), Some(&(4, 21)));
        assert!(engine.trials.is_empty());

        let owner_trace = trace.replace("ReflexCore<7>", "(2)ReflexCore [BOT]<7>");
        let owner_engine = scan_engine(Cursor::new(owner_trace.as_bytes()), &session).unwrap();
        assert_eq!(owner_engine.owner_attacks_in_open_intervals, 1);
        assert!(owner_engine.hits.contains_key(&first));
        assert!(!owner_engine.hits.contains_key(&other));

        let replay = trace + &format_end(1, 1, 3, 1);
        let engine = scan_engine(Cursor::new(replay.as_bytes()), &session).unwrap();
        assert_eq!(engine.hits.len(), 1);
        assert!(engine.hits.contains_key(&other));

        let replacement = format_start(1, 1, 3, 1)
            + &format_start(1, 1, 7, 1)
            + &hit(3)
            + &format_start(1, 2, 3, 2)
            + &format_start(1, 1, 3, 3)
            + &format_start(1, 1, 3, 1)
            + &format_end(1, 1, 3, 1)
            + &hit(7)
            + &format_end(1, 1, 7, 1)
            + &format_end(1, 2, 3, 2);
        let engine = scan_engine(Cursor::new(replacement.as_bytes()), &session).unwrap();
        assert_eq!(engine.hits.len(), 1);
        assert!(engine.hits.contains_key(&other));
        assert!(!engine.hits.contains_key(&next_life));
        let next_hit =
            replacement.replace(&format_end(1, 2, 3, 2), &(hit(3) + &format_end(1, 2, 3, 2)));
        let engine = scan_engine(Cursor::new(next_hit.as_bytes()), &session).unwrap();
        assert_eq!(engine.hits.get(&next_life), Some(&(4, 21)));

        let next_round = format_start(1, 1, 3, 1)
            + &format_start(2, 2, 7, 2)
            + &hit(3)
            + &format_end(1, 1, 3, 1)
            + &hit(7)
            + &format_end(2, 2, 7, 2);
        let engine = scan_engine(Cursor::new(next_round.as_bytes()), &session).unwrap();
        assert_eq!(engine.hits.len(), 1);
        assert!(engine.hits.contains_key(&key(2, 2, 7, 2)));
    }
}
