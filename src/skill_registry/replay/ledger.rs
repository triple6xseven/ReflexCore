//! One session, one private database. Persist the choice before permitting
//! dispatch. No API accepts a saved selection or an exported training row.
use super::decision::{App, Choice, Phase, Scope, Settlement};
use crate::{skill_transfer::canonical_digest, Result};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};

const DDL: &str = "
PRAGMA trusted_schema=OFF;
PRAGMA synchronous=FULL;
PRAGMA locking_mode=EXCLUSIVE;
PRAGMA foreign_keys=ON;
CREATE TABLE run_policy(
 session TEXT PRIMARY KEY, run TEXT NOT NULL, compatibility TEXT NOT NULL,
 collect_samples INTEGER NOT NULL, admit_preview INTEGER NOT NULL, source TEXT NOT NULL
);
CREATE TABLE decisions(
 generation INTEGER PRIMARY KEY,
 selection TEXT NOT NULL UNIQUE,
 before_json TEXT NOT NULL,
 disposition TEXT NOT NULL CHECK(disposition IN
 ('pending','unknown','learned','verified','interrupted','conflict','stale')),
 effect TEXT UNIQUE,
 after_json TEXT
);
CREATE UNIQUE INDEX one_pending ON decisions(disposition) WHERE disposition='pending';
CREATE TABLE examples(
 effect TEXT PRIMARY KEY REFERENCES decisions(effect),
 sample_json TEXT NOT NULL
);
CREATE TABLE capsules(
 digest TEXT PRIMARY KEY,
 content TEXT NOT NULL
);
CREATE TRIGGER freeze_capsule BEFORE UPDATE ON capsules
BEGIN SELECT RAISE(ABORT, 'frozen capsule'); END;
CREATE TRIGGER keep_capsule BEFORE DELETE ON capsules
BEGIN SELECT RAISE(ABORT, 'frozen capsule'); END;
CREATE TABLE preview_registry(
 slot INTEGER PRIMARY KEY CHECK(slot=1),
 capsule TEXT NOT NULL REFERENCES capsules(digest),
 target TEXT NOT NULL REFERENCES decisions(effect),
 retention TEXT NOT NULL REFERENCES decisions(effect)
);
";

#[derive(Serialize)]
struct Capsule {
    schema: &'static str,
    compatibility: String,
    lesson: String,
    source: String,
    goal: u8,
    revision: u64,
}

impl Capsule {
    fn id(&self) -> Result<String> {
        Ok(canonical_digest("reflexcore.replay.capsule.v1", self)?)
    }
}

pub(super) struct Ledger {
    db: Connection,
    session: String,
    run: String,
    compatibility: String,
    lesson: Option<(u64, String)>,
    frozen: Option<Capsule>,
    adapted: Option<String>,
    retained: Option<String>,
    goal: u8,
    route: Vec<(App, Phase)>,
    next: usize,
    learn: bool,
    admit: bool,
}

impl Ledger {
    pub fn new(
        db: Connection,
        session: String,
        run: String,
        compatibility: String,
        goal: u8,
        learn: bool,
        admit: bool,
        controls: bool,
    ) -> Result<Self> {
        use App::*;
        use Phase::*;
        if goal > 2 {
            return Err("unavailable search task".into());
        }
        db.execute_batch(DDL)?;
        db.execute(
            "INSERT INTO run_policy VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                session,
                run,
                compatibility,
                learn,
                admit,
                if goal == 0 { "replay_hook" } else { "supplied" }
            ],
        )?;
        // Teach a different filter last. Picking the most recent lesson is wrong.
        let mut route = vec![
            (Forms, if goal == 0 { Demonstrate } else { Teach }),
            (Forms, Teach),
            (Forms, Source),
            (Wpf, Adapt),
        ];
        if controls || admit {
            for app in [Forms, Wpf] {
                for phase in [Stop, Stale, Revert] {
                    route.push((app, phase));
                }
            }
        }
        route.extend([(Forms, Retain), (Wpf, TargetCheck)]);
        Ok(Self {
            db,
            session,
            run,
            compatibility,
            lesson: None,
            frozen: None,
            adapted: None,
            retained: None,
            goal,
            route,
            next: 0,
            learn,
            admit,
        })
    }

    pub fn next_scope(&self) -> Result<Option<Scope>> {
        let Some(&(app, phase)) = self.route.get(self.next) else {
            return Ok(None);
        };
        let requested = if self.next == 1 {
            3 - self.goal
        } else {
            self.goal
        };
        let (goal, revision, capsule) = match phase {
            Phase::Demonstrate | Phase::Teach => (requested, 0, None),
            Phase::Source => (
                requested,
                self.lesson.as_ref().ok_or("no teaching proof")?.0,
                None,
            ),
            _ => {
                let rule = self.frozen.as_ref().ok_or("missing source proof")?;
                let digest = rule.id()?;
                if rule.goal != requested || rule.compatibility != self.compatibility {
                    return Err("wrong capsule task".into());
                }
                let content: String = self.db.query_row(
                    "SELECT content FROM capsules WHERE digest=?1",
                    [&digest],
                    |r| r.get(0),
                )?;
                if content != serde_json::to_string(rule)? {
                    return Err("changed capsule".into());
                }
                if phase == Phase::TargetCheck && self.admit {
                    let found = self.db.query_row(
                        "SELECT COUNT(*) FROM preview_registry WHERE slot=1 AND capsule=?1 AND target=?2 AND retention=?3",
                        params![digest, self.adapted, self.retained], |r| r.get::<_, i64>(0))?;
                    if found != 1 {
                        return Err("unqualified replay preview".into());
                    }
                }
                (rule.goal, rule.revision, Some(digest))
            }
        };
        Ok(Some(Scope {
            session: self.session.clone(),
            run: self.run.clone(),
            compatibility: self.compatibility.clone(),
            generation: (self.next + 1) as u8,
            app,
            phase,
            goal,
            revision,
            capsule,
            collect: self.learn && phase.panel().is_some_and(|p| p.is_training()),
        }))
    }

    pub fn reserve(&self, choice: &Choice) -> Result<()> {
        if self.next_scope()?.ok_or("route exhausted")?.id()? != choice.scope.id()? {
            return Err("unexpected replay generation".into());
        }
        self.db.execute(
            "INSERT INTO decisions(generation,selection,before_json,disposition)
            VALUES(?1,?2,?3,'pending')",
            params![
                choice.scope.generation,
                choice.id()?,
                serde_json::to_string(choice)?
            ],
        )?;
        Ok(())
    }

    pub fn interrupt(&self) -> Result<usize> {
        Ok(self.db.execute(
            "UPDATE decisions SET disposition='unknown' WHERE disposition='pending'",
            [],
        )?)
    }

    pub fn finish(&mut self, result: Settlement) -> Result<()> {
        let scope = &result.scope;
        if self.next_scope()?.ok_or("route exhausted")?.id()? != scope.id()? {
            return Err("out-of-order effect".into());
        }
        let effect = result.effect()?;
        let tx = self.db.transaction()?;
        if tx.execute(
            "UPDATE decisions SET disposition=?1,effect=?2,after_json=?3
                        WHERE generation=?4 AND selection=?5 AND disposition='pending'",
            params![
                result.disposition,
                effect,
                serde_json::to_string(&result)?,
                scope.generation,
                result.selection
            ],
        )? != 1
        {
            return Err("no live pending decision".into());
        }
        if let Some(sample) = result.sample(self.learn)? {
            let item = json!({"schema":"reflexcore.replay.sample.v1","features":sample.features,
                "metrics":sample.metrics, "selection":result.selection, "effect":effect,
                "panel":scope.phase.panel(), "compatibility":scope.compatibility});
            tx.execute(
                "INSERT INTO examples VALUES(?1,?2)",
                params![effect, item.to_string()],
            )?;
        }
        let mut capsule = None;
        match scope.phase {
            Phase::Teach
                if self.next == 1 && self.lesson.as_ref().map(|l| l.0) == Some(result.revision) =>
            {
                return Err("lesson revision reused".into())
            }
            Phase::Source => {
                let rule = Capsule {
                    schema: "reflexcore.replay.search-on.v1",
                    goal: scope.goal,
                    revision: result.revision,
                    compatibility: self.compatibility.clone(),
                    lesson: self.lesson.as_ref().ok_or("unproven lesson")?.1.clone(),
                    source: effect.clone(),
                };
                tx.execute(
                    "INSERT INTO capsules VALUES(?1,?2)",
                    params![rule.id()?, serde_json::to_string(&rule)?],
                )?;
                capsule = Some(rule);
            }
            Phase::Retain if self.admit => {
                let target = self.adapted.as_ref().ok_or("missing target proof")?;
                tx.execute(
                    "INSERT INTO preview_registry VALUES(1,?1,?2,?3)",
                    params![scope.capsule, target, effect],
                )?;
            }
            _ => {}
        }
        tx.commit()?;
        match scope.phase {
            Phase::Teach | Phase::Demonstrate if self.next == 0 => {
                self.goal = result.selected;
                self.lesson = Some((result.revision, effect));
            }
            Phase::Source => self.frozen = capsule,
            Phase::Adapt => self.adapted = Some(effect),
            Phase::Retain => self.retained = Some(effect),
            _ => {}
        }
        self.next += 1;
        Ok(())
    }

    pub fn report(&self) -> Result<Value> {
        let count = |sql| self.db.query_row(sql, [], |r| r.get::<_, i64>(0));
        Ok(json!({
            "schema":"reflexcore.replay.qualification.v1",
            "scope":"owned_windows", "complete":self.next==self.route.len(),
            "run":self.run,"compatibility":self.compatibility,
            "gesture": if self.route[0].1 == Phase::Demonstrate { "replay_hook" } else { "supplied" },
            "goal":match self.goal {1=>"match_case", 2=>"whole_word",_=>"waiting_for_example"},
            "capsule":self.frozen.as_ref().map(Capsule::id).transpose()?,
            "source_retained":self.retained.is_some(),
            "preview_admitted":count("SELECT COUNT(*) FROM preview_registry")?==1,
            "verified":count("SELECT COUNT(*) FROM decisions WHERE disposition='verified'")?,
            "negative_controls":count("SELECT COUNT(*) FROM decisions WHERE disposition IN ('interrupted','conflict','stale')")?,
            "interrupted_or_pending":count("SELECT COUNT(*) FROM decisions WHERE disposition IN ('unknown','pending')")?,
            "training_opt_in":self.learn,"samples":count("SELECT COUNT(*) FROM examples")?,
            "dispatch_authority":false,"model_updated":false
        }))
    }
}
