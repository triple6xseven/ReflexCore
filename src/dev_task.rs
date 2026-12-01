//! Versioned, worktree-local task state. Existing journals and campaign rows remain authoritative.
use super::{engineering_memory, git, Inputs, Result};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{io::Read, path::Path, time::Duration};

const MAX_TASKS: i64 = 128;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Task {
    pub version: i64,
    pub status: Status,
    objective: String,
    criteria: String,
    last_verified: String,
    next: String,
    #[serde(default)]
    pending: Option<Pending>,
    #[serde(default)]
    required: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blockers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    result_evidence: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unresolved: Vec<Pending>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ci: Option<Ci>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    experiment: Option<String>,
    #[serde(default)]
    artifact: Option<String>,
    #[serde(default)]
    campaign: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Active,
    Blocked,
    Completed,
    Archived,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Pending {
    id: String,
    operation: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Ci {
    commit: String,
    run: u64,
    attempt: u16,
}

pub(super) struct Stored {
    pub id: String,
    pub task: Task,
    pub head: String,
    pub revision: String,
    pub baseline: Inputs,
}

fn line(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && !s.chars().any(|c| c.is_control() || matches!(c, '<' | '>'))
}

fn dependency(path: &str) -> bool {
    path.len() <= 120
        && ["src/", "tools/", "tasks/", "docs/", "examples/", "plugins/"]
            .iter()
            .any(|prefix| path.starts_with(prefix))
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && !segment.starts_with('.')
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        })
}

impl Task {
    pub fn from_stdin() -> Result<Self> {
        let mut bytes = Vec::new();
        std::io::stdin().take(8193).read_to_end(&mut bytes)?;
        if bytes.len() > 8192 {
            return Err("Task input exceeds budget".into());
        }
        let input: Self =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?;
        if serde_json::to_string(&input)?.len() > 2600
            || input.version < 0
            || ![
                &input.objective,
                &input.criteria,
                &input.last_verified,
                &input.next,
            ]
            .into_iter()
            .all(|s| line(s, 180))
            || input.required.len() > 6
            || input
                .required
                .iter()
                .any(|id| !engineering_memory::valid_topic(id))
            || input
                .required
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != input.required.len()
            || input.dependencies.len() > 12
            || input.dependencies.iter().any(|name| !dependency(name))
            || input
                .experiment
                .as_ref()
                .is_some_and(|s| !engineering_memory::valid_topic(s))
            || input
                .artifact
                .as_ref()
                .is_some_and(|s| !engineering_memory::valid_topic(s))
            || input
                .campaign
                .as_deref()
                .is_some_and(|s| s != "intent-repair-v2")
            || input
                .pending
                .as_ref()
                .is_some_and(|p| !engineering_memory::valid_topic(&p.id) || !line(&p.operation, 96))
            || input.blockers.len() > 2
            || input.blockers.iter().any(|b| !line(b, 100))
            || input.result_evidence.len() > 3
            || input
                .result_evidence
                .iter()
                .any(|id| !engineering_memory::valid_topic(id))
            || input.unresolved.len() > 3
            || input
                .unresolved
                .iter()
                .any(|p| !engineering_memory::valid_topic(&p.id) || !line(&p.operation, 96))
            || input.ci.as_ref().is_some_and(|ci| {
                ci.attempt == 0
                    || ci.run == 0
                    || ci.commit.len() != 40
                    || !ci
                        .commit
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            })
            || (matches!(input.status, Status::Completed | Status::Archived)
                && (input.pending.is_some() || !input.unresolved.is_empty()))
        {
            return Err("Invalid task checkpoint".into());
        }
        Ok(input)
    }
}

fn table(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='task_checkpoint' AND type='table')",
        [],
        |r| r.get(0),
    )?)
}

fn readonly(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_millis(250))?;
    Ok(db)
}

pub(super) fn select(
    path: &Path,
    branch: &str,
    component: Option<&str>,
    id: Option<&str>,
) -> Result<(Option<Stored>, &'static str)> {
    if !path.exists() {
        return Ok((None, "absent"));
    }
    let db = readonly(path)?;
    if !table(&db)? {
        return Ok((None, "absent"));
    }
    let mut q = db.prepare(
        "SELECT id,payload,head,inputs,revision FROM task_checkpoint
        WHERE branch=?1 AND (?2 IS NULL OR component=?2)
        AND ((?3 IS NOT NULL AND id=?3) OR (?3 IS NULL AND status IN ('active','blocked')))
        ORDER BY id LIMIT 2",
    )?;
    let mut rows = q.query(params![branch, component, id])?;
    let Some(row) = rows.next()? else {
        return Ok((None, "absent"));
    };
    let stored = Stored {
        id: row.get(0)?,
        task: serde_json::from_str(&row.get::<_, String>(1)?)?,
        head: row.get(2)?,
        baseline: serde_json::from_str(&row.get::<_, String>(3)?)?,
        revision: row.get(4)?,
    };
    if rows.next()?.is_some() {
        return Ok((None, "ambiguous"));
    }
    Ok((Some(stored), "selected"))
}

#[allow(dead_code)] // Used by the standalone observer, not the ReflexCore CLI.
pub(super) fn scope(path: &Path, branch: &str) -> Result<Option<String>> {
    if !path.exists() {
        return Ok(None);
    }
    let db = readonly(path)?;
    if !table(&db)? {
        return Ok(None);
    }
    let mut q=db.prepare("SELECT component FROM task_checkpoint WHERE branch=?1 AND status IN ('active','blocked') LIMIT 2")?;
    let components = q
        .query_map([branch], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(if components.len() == 1 {
        components.into_iter().next()
    } else {
        None
    })
}

pub(super) fn save(
    path: &Path,
    branch: &str,
    component: &str,
    id: &str,
    mut task: Task,
    head: &str,
    revision: &str,
    inputs: &Inputs,
) -> Result<Value> {
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(2))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS task_checkpoint(
        branch TEXT, component TEXT, id TEXT, status TEXT, payload TEXT, head TEXT, inputs TEXT, revision TEXT,
        PRIMARY KEY(branch,component,id));",
    )?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let raw: Option<String> = tx
        .query_row(
            "SELECT payload FROM task_checkpoint WHERE branch=?1 AND component=?2 AND id=?3",
            params![branch, component, id],
            |row| row.get(0),
        )
        .optional()?;
    let prior = raw
        .as_deref()
        .map(serde_json::from_str::<Task>)
        .transpose()?;
    if prior.as_ref().map_or(0, |p| p.version) != task.version {
        return Ok(json!({"state":"version_conflict","task_id":id,"current":prior}));
    }
    match (prior.as_ref().map(|p| p.status), task.status) {
        (Some(Status::Archived), _)
        | (Some(Status::Completed), Status::Active | Status::Blocked | Status::Completed)
        | (None | Some(Status::Active | Status::Blocked), Status::Archived) => {
            return Err("Invalid task lifecycle transition".into())
        }
        _ => {}
    }
    if prior.as_ref().is_some_and(|p| {
        p.last_verified == task.last_verified
            && (p
                .pending
                .as_ref()
                .is_some_and(|old| Some(old) != task.pending.as_ref())
                || p.unresolved
                    .iter()
                    .any(|old| !task.unresolved.contains(old)))
    }) {
        return Err("Record the observed outcome before replacing a pending operation".into());
    }
    if prior.is_none()
        && tx.query_row("SELECT COUNT(*) FROM task_checkpoint", [], |r| {
            r.get::<_, i64>(0)
        })? >= MAX_TASKS
    {
        return Err("Task checkpoint capacity reached".into());
    }
    if String::from_utf8(git(&["rev-parse", "HEAD"])?)?.trim() != head
        || String::from_utf8(git(&["symbolic-ref", "--short", "HEAD"])?)?.trim() != branch
    {
        return Err("Worktree changed during task update".into());
    }
    task.version = task
        .version
        .checked_add(1)
        .ok_or("Task version exhausted")?;
    let status = serde_json::to_value(task.status)?;
    tx.execute(
        "INSERT OR REPLACE INTO task_checkpoint VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            branch,
            component,
            id,
            status.as_str(),
            serde_json::to_string(&task)?,
            head,
            serde_json::to_string(inputs)?,
            revision
        ],
    )?;
    tx.commit()?;
    Ok(json!({"state":"saved","task_id":id,"version":task.version,"head":head}))
}

fn budget(campaign: &str) -> Result<Value> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or("No runtime root")?;
    let path = Path::new(&root).join("ReflexCore/neural-runtime/campaign-v2.sqlite");
    let mut db = readonly(&path)?;
    let tx = db.transaction()?;
    let (attempts,seconds,generations,updates,microbatches): (i64,i64,i64,i64,i64)=tx.query_row(
        "SELECT COUNT(*),COALESCE(SUM(seconds),0),COALESCE(SUM(generations),0),COALESCE(SUM(updates),0),COALESCE(SUM(microbatches),0) FROM attempt WHERE campaign=?1",
        [campaign],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    if attempts == 0 {
        return Err("Campaign has no durable rows".into());
    }
    let pending: Option<(i64, String)> = tx
        .query_row(
            "SELECT id,status FROM attempt WHERE campaign=?1 AND status!='ended'",
            [campaign],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(
        json!({"campaign":campaign,"status":"observed","attempts":attempts,"charged_seconds":seconds,"generations":generations,"updates":updates,"microbatches":microbatches,"pending":pending}),
    )
}

pub(super) fn summary(
    stored: &Stored,
    common: &Path,
    head: &str,
    component: &str,
) -> (Value, Vec<Value>) {
    let t = &stored.task;
    let mut included = Vec::new();
    let mut unavailable = Vec::new();
    let mut pages = Vec::new();
    for id in t
        .required
        .iter()
        .chain(&t.result_evidence)
        .collect::<std::collections::BTreeSet<_>>()
    {
        match engineering_memory::repository_knowledge::lookup(common, head, component, id, false) {
            Ok(records) => match records.iter().find(|r| r["id"] == *id) {
                Some(r) => {
                    let mut entry = json!({"id":id,"status":r["status"],"commit":r["commit"],"source":r["source"],"statement":r["statement"]});
                    if let Some(tested) = r.get("tested_commit") {
                        entry["tested_commit"] = tested.clone();
                    }
                    included.push(entry);
                    pages.push(r.clone());
                }
                None => {
                    unavailable.push(json!({"id":id,"reason":"missing"}));
                    pages.push(json!({"id":id,"status":"unavailable","reason":"missing"}));
                }
            },
            Err(_) => {
                unavailable.push(json!({"id":id,"reason":"unavailable"}));
                pages.push(json!({"id":id,"status":"unavailable","reason":"lookup_failed"}));
            }
        }
    }
    let summary = json!({"id":stored.id,"version":t.version,"status":t.status,"objective":t.objective,"criteria":t.criteria,
        "last_verified":t.last_verified,"next":t.next,"pending":t.pending,"checkpoint_head":stored.head,
        "blockers":t.blockers,"result_evidence":t.result_evidence,"unresolved":t.unresolved,"ci":t.ci,
        "experiment":t.experiment,"artifact":t.artifact,"budget":t.campaign.as_deref().map(|c|budget(c).unwrap_or_else(|_|json!({"campaign":c,"status":"unknown"}))),
        "required_evidence":{"included":included,"unavailable":unavailable,
            "detail_query":(!t.required.is_empty()).then_some("Use a snapshot-bound evidence page or an exact memory_query")}});
    (summary, pages)
}
