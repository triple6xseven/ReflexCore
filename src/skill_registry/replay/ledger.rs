//! One session, one private database. Persist the choice before permitting
//! dispatch. No API accepts a saved selection or an exported training row.
use super::decision::{App, Choice, Phase, Provenance, Scope, Settlement};
use crate::{skill_transfer::canonical_digest, Result};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};

// Only an admitted operator demonstration gets an archive. This is a digest
// of the exercise's own local encrypted lesson store, never a user's profile.
pub(super) const ARCHIVE: &str =
    "CREATE TABLE lesson_store(slot INTEGER PRIMARY KEY REFERENCES completion(slot), sha256 TEXT NOT NULL)";

pub(super) const DDL: &str = "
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
CREATE TABLE completion(
 slot INTEGER PRIMARY KEY CHECK(slot=1),
 session TEXT NOT NULL REFERENCES run_policy(session),
 final_effect TEXT NOT NULL REFERENCES decisions(effect),
 capsule TEXT NOT NULL REFERENCES capsules(digest),
 target TEXT NOT NULL REFERENCES decisions(effect),
 retention TEXT NOT NULL REFERENCES decisions(effect)
);
CREATE VIEW preview_registry AS
 SELECT slot, capsule, target, retention
 FROM completion JOIN run_policy USING(session) WHERE admit_preview=1;
";

#[derive(Serialize)]
pub(super) struct Capsule {
    schema: &'static str,
    pub compatibility: String,
    lesson: String,
    source: String,
    pub goal: u8,
    pub revision: u64,
}

impl Capsule {
    pub(super) fn new(
        compatibility: String,
        lesson: String,
        source: String,
        goal: u8,
        revision: u64,
    ) -> Self {
        Self {
            schema: "reflexcore.replay.search-on.v1",
            compatibility,
            lesson,
            source,
            goal,
            revision,
        }
    }

    pub(super) fn id(&self) -> Result<String> {
        Ok(canonical_digest("reflexcore.replay.capsule.v1", self)?)
    }
}

// Teach a different filter last. Picking the most recent lesson is wrong.
pub(super) fn route(demonstrated: bool, controls: bool) -> Vec<(App, Phase)> {
    use App::*;
    use Phase::*;
    let mut route = vec![
        (Forms, if demonstrated { Demonstrate } else { Teach }),
        (Forms, Teach),
        (Forms, Source),
        (Wpf, Adapt),
    ];
    if controls {
        for app in [Forms, Wpf] {
            for phase in [Stop, Stale, Revert] {
                route.push((app, phase));
            }
        }
    }
    route.extend([(Forms, Retain), (Wpf, TargetCheck)]);
    route
}

pub(super) fn recall_route(windows_find: bool) -> Vec<(App, Phase)> {
    let mut route = vec![(App::Wpf, Phase::ReopenTarget)];
    if windows_find {
        route.push((App::WindowsFind, Phase::NativeFind));
    }
    route.push((App::Forms, Phase::ReopenSource));
    route.push((App::Wpf, Phase::TargetCheck));
    route
}

pub(super) enum Task {
    Qualify {
        goal: u8,
        learn: bool,
        admit: bool,
        controls: bool,
    },
    Recall {
        rule: Capsule,
        windows_find: bool,
    },
}

pub(super) fn example(
    phase: Phase,
    selection: &str,
    effect: &str,
    compatibility: &str,
    features: [f32; 8],
    metrics: [f32; 4],
    provenance: Option<&Provenance>,
) -> String {
    let mut row = json!({"schema":"reflexcore.replay.sample.v1","features":features,
        "metrics":metrics, "selection":selection, "effect":effect,
        "panel":phase.panel(), "compatibility":compatibility});
    if let Some(proof) = provenance {
        row["schema"] = "reflexcore.replay.sample.v2".into();
        row["provenance"] = json!(proof);
    }
    row.to_string()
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
    last_read: Option<u64>,
    aborted: bool,
    learn: bool,
    archive: bool,
    source: &'static str,
}

impl Ledger {
    pub fn new(
        db: Connection,
        session: String,
        run: String,
        compatibility: String,
        task: Task,
    ) -> Result<Self> {
        let (goal, learn, admit, route, source, frozen) = match task {
            Task::Qualify {
                goal,
                learn,
                admit,
                controls,
            } if goal <= 2 => (
                goal,
                learn,
                admit,
                route(goal == 0, controls || admit),
                if goal == 0 { "replay_hook" } else { "supplied" },
                None,
            ),
            Task::Recall { rule, windows_find }
                if rule.compatibility == compatibility && (1..=2).contains(&rule.goal) =>
            {
                (
                    rule.goal,
                    false,
                    false,
                    recall_route(windows_find),
                    if windows_find {
                        "recall_windows"
                    } else {
                        "recall"
                    },
                    Some(rule),
                )
            }
            _ => return Err("unavailable search task".into()),
        };
        db.execute_batch(DDL)?;
        db.execute(
            "INSERT INTO run_policy VALUES(?1,?2,?3,?4,?5,?6)",
            params![session, run, compatibility, learn, admit, source],
        )?;
        if let Some(rule) = &frozen {
            db.execute(
                "INSERT INTO capsules VALUES(?1,?2)",
                params![rule.id()?, serde_json::to_string(rule)?],
            )?;
        }
        Ok(Self {
            db,
            session,
            run,
            compatibility,
            lesson: None,
            frozen,
            adapted: None,
            retained: None,
            goal,
            route,
            next: 0,
            last_read: None,
            aborted: false,
            learn,
            archive: goal == 0 && admit,
            source,
        })
    }

    pub fn next_scope(&self) -> Result<Option<Scope>> {
        if self.aborted {
            return Err("interrupted replay session".into());
        }
        let Some(&(app, phase)) = self.route.get(self.next) else {
            return Ok(None);
        };
        let requested = if self.next == 1 && phase == Phase::Teach {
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
                if phase == Phase::TargetCheck {
                    let found = self.db.query_row(
                        "SELECT COUNT(*) FROM decisions WHERE disposition='verified'
                         AND effect IN (?1,?2)",
                        params![self.adapted, self.retained],
                        |r| r.get::<_, i64>(0),
                    )?;
                    if found != 2 {
                        return Err("missing target or retention proof".into());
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
        if self
            .last_read
            .is_some_and(|end| choice.observed_at() <= end)
            || self.next_scope()?.ok_or("route exhausted")?.id()? != choice.scope.id()?
        {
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

    pub fn interrupt(&mut self) -> Result<usize> {
        self.aborted = true;
        Ok(self.db.execute(
            "UPDATE decisions SET disposition='unknown' WHERE disposition='pending'",
            [],
        )?)
    }

    pub fn interrupt_and_review(
        &mut self,
        apps: &crate::local_files::Directory,
    ) -> Result<Option<super::history::Interruption>> {
        if self.interrupt()? == 0 {
            return Ok(None);
        }
        // A failed diagnostic must not hide the original error or turn
        // an interrupted session into a successful one.
        Ok(super::history::interrupted(&self.db, apps).ok().flatten())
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
            let item = example(
                scope.phase,
                &result.selection,
                &effect,
                &scope.compatibility,
                sample.features,
                sample.metrics,
                Some(&result.provenance),
            );
            tx.execute("INSERT INTO examples VALUES(?1,?2)", params![effect, item])?;
        }
        let mut capsule = None;
        match scope.phase {
            Phase::Teach
                if self.next == 1 && self.lesson.as_ref().map(|l| l.0) == Some(result.revision) =>
            {
                return Err("lesson revision reused".into())
            }
            Phase::Source => {
                let rule = Capsule::new(
                    self.compatibility.clone(),
                    self.lesson.as_ref().ok_or("unproven lesson")?.1.clone(),
                    effect.clone(),
                    scope.goal,
                    result.revision,
                );
                tx.execute(
                    "INSERT INTO capsules VALUES(?1,?2)",
                    params![rule.id()?, serde_json::to_string(&rule)?],
                )?;
                capsule = Some(rule);
            }
            _ => {}
        }
        tx.commit()?;
        self.last_read = Some(result.observed_at());
        match scope.phase {
            Phase::Teach | Phase::Demonstrate if self.next == 0 => {
                self.goal = result.selected;
                self.lesson = Some((result.revision, effect));
            }
            Phase::Source => self.frozen = capsule,
            Phase::Adapt | Phase::ReopenTarget => self.adapted = Some(effect),
            Phase::Retain | Phase::ReopenSource => self.retained = Some(effect),
            _ => {}
        }
        self.next += 1;
        Ok(())
    }

    // Called only after a clean actor exit. One durable row publishes both the
    // completion and (when requested) its preview. A crash cannot split them.
    pub fn archive_requested(&self) -> bool {
        self.archive
    }

    pub fn seal(&mut self, profile: Option<String>) -> Result<()> {
        if self.aborted || self.next != self.route.len() || profile.is_some() != self.archive {
            return Err("incomplete replay session".into());
        }
        let capsule = self.frozen.as_ref().ok_or("missing capsule")?.id()?;
        let tx = self.db.transaction()?;
        if tx.execute(
            "INSERT INTO completion
             SELECT 1,?1,effect,?2,?3,?4 FROM decisions
             WHERE generation=?5 AND disposition='verified'
             AND NOT EXISTS (SELECT 1 FROM decisions WHERE disposition IN ('pending','unknown'))",
            params![
                self.session,
                capsule,
                self.adapted,
                self.retained,
                u8::try_from(self.next)?
            ],
        )? != 1
        {
            return Err("missing final replay proof".into());
        }
        if let Some(hash) = profile {
            tx.execute(ARCHIVE, [])?;
            tx.execute("INSERT INTO lesson_store VALUES(1,?1)", [hash])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn report(&self) -> Result<Value> {
        let count = |sql| self.db.query_row(sql, [], |r| r.get::<_, i64>(0));
        Ok(json!({
            "schema":"reflexcore.replay.qualification.v1",
            "scope":"owned_windows", "complete":count("SELECT COUNT(*) FROM completion")?==1,
            "run":self.run,"compatibility":self.compatibility,
            "gesture": self.source,
            "archive_recorded":self.archive && count("SELECT COUNT(*) FROM completion")?==1,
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
