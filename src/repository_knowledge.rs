//! Rebuildable retrieval index for checked-in engineering records.
#[path = "repository_knowledge_query.rs"]
mod query_terms;
#[path = "repository_knowledge_rank.rs"]
mod query_rank;
use super::{ancestry, git, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::Path,
    process::{Command, Stdio},
};

const CATALOG: &str = "docs/engineering-knowledge.json";
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS catalog(
    blob TEXT PRIMARY KEY, indexed INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS knowledge(
    blob TEXT, component TEXT, topic TEXT, id TEXT, record TEXT,
    PRIMARY KEY(blob,component,topic,id)
);";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    id: String,
    component: String,
    topic: String,
    kind: String,
    statement: String,
    rationale: String,
    reference: String,
    commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tested_commit: Option<String>,
    dependencies: Vec<String>,
    created: String,
    validated: String,
    #[serde(default)]
    supersedes: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    schema: u8,
    records: Vec<Record>,
}

fn plain(text: &str, limit: usize) -> bool {
    !text.is_empty() && text.len() <= limit && !text.chars().any(char::is_control)
}

fn oid(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn path(value: &str) -> bool {
    value.len() <= 96
        && !value.contains("..")
        && !value.contains("//")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-. ".contains(&b))
        && (["src/", "tools/", "tasks/", "docs/", "examples/"]
            .iter()
            .any(|prefix| value.starts_with(prefix))
            || matches!(
                value,
                "AGENTS.md" | "Cargo.toml" | "Cargo.lock" | "CHANGELOG.md"
            )
            || matches!(
                value,
                "packaging/Build-WindowsRelease.ps1"
                    | "packaging/ReflexCore-InstallWizard.cs"
                    | "packaging/ReflexCore-ShellRegistration.cs"
                    | "companion3d/companion.gd"
                    | "companion3d/check_overlay.gd"
                    | "browser/chrome/png-watch.js"
                    | "tests/managed_console.py"
                    | "tests/shared_provider.py"
                    | "games/cs16-practice/reflexcore_lobby_actor.inc"
                    | "games/cs16-practice/reflexcore_lobby_navigation.inc"
            )
            || value
                .strip_prefix("ui/")
                .is_some_and(|file| file.ends_with(".cs") && !file.contains('/')))
}

#[test]
fn overlay_dependencies_are_limited_to_the_reviewed_sources() {
    assert!(path("companion3d/check_overlay.gd"));
    assert!(path("packaging/ReflexCore-ShellRegistration.cs"));
    assert!(!path("companion3d/other.gd"));
    assert!(!path("packaging/other.cs"));
    assert!(!path("companion3d/../companion3d/companion.gd"));
}

impl Record {
    fn valid(&self) -> bool {
        super::valid_topic(&self.id)
            && super::valid_topic(&self.topic)
            && matches!(self.component.as_str(), "bridge" | "mcp" | "universal")
            && matches!(
                self.kind.as_str(),
                "decision"
                    | "alternative"
                    | "defect"
                    | "regression"
                    | "experiment"
                    | "performance"
                    | "constraint"
                    | "contract"
                    | "compatibility"
                    | "milestone"
                    | "research"
                    | "unresolved"
                    | "invalidation"
            )
            && plain(&self.statement, 300)
            && plain(&self.rationale, 300)
            && oid(&self.commit)
            && self.tested_commit.as_deref().is_none_or(oid)
            && path(&self.reference)
            && !self.dependencies.is_empty()
            && self.dependencies.len() <= 8
            && self.dependencies.iter().all(|p| path(p))
            && plain(&self.created, 10)
            && plain(&self.validated, 10)
            && self
                .supersedes
                .as_ref()
                .is_none_or(|id| super::valid_topic(id) && id != &self.id)
    }

    fn status(&self, head: &str, superseded: bool) -> &'static str {
        if superseded {
            return "superseded";
        }
        let tested_commit = self.tested_commit.as_deref().unwrap_or(&self.commit);
        if !ancestry(&self.commit, head)
            || (tested_commit != self.commit && !ancestry(tested_commit, &self.commit))
        {
            return "uncertain";
        }
        if git(&[
            "cat-file",
            "-e",
            &format!("{}:{}", self.commit, self.reference),
        ])
        .is_err()
        {
            return "uncertain";
        }
        if self.kind == "invalidation" {
            return "invalidated";
        }
        if matches!(
            self.kind.as_str(),
            "performance" | "experiment" | "milestone" | "alternative" | "defect"
        ) {
            return "historical";
        }
        // Verify both the index and the current working content against the evidence commit.
        for flags in [&["--cached", tested_commit][..], &[tested_commit][..]] {
            let status = Command::new("git")
                .args(["--literal-pathspecs", "diff", "--quiet"])
                .args(flags)
                .arg("--")
                .args(&self.dependencies)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match status.ok().and_then(|exit| exit.code()) {
                Some(0) => {}
                Some(1) => return "stale",
                _ => return "uncertain",
            }
        }
        "active"
    }
}

enum Selection<'a> {
    Topic(&'a str),
    Id { id: &'a str, topic: &'a str },
    Legacy(&'a str),
}

// Shared validation of a committed, blob-bounded shard. Search does not
// need to populate SQLite for unselected records.
fn validated_catalog(blob: &str) -> Result<Catalog> {
    let catalog: Catalog = serde_json::from_slice(&git(&["cat-file", "blob", blob])?)?;
    let mut ids = HashMap::new();
    if catalog.schema != 1 || catalog.records.len() > 96 {
        return Err("Invalid checked-in engineering catalog".into());
    }
    for record in &catalog.records {
        let scope = (&record.component, &record.topic);
        if !record.valid()
            || record
                .supersedes
                .as_ref()
                .is_some_and(|id| ids.get(id) != Some(&scope))
            || ids.insert(&record.id, scope).is_some()
        {
            return Err("Invalid checked-in engineering catalog".into());
        }
    }
    Ok(catalog)
}

fn read_records(
    blob: &str,
    common: &Path,
    head: &str,
    component: &str,
    selection: Selection<'_>,
) -> Result<Vec<Value>> {
    let mut db = Connection::open(common.join("reflex-knowledge-index-v1.sqlite"))?;
    db.busy_timeout(std::time::Duration::from_secs(2))?;
    db.execute_batch(SCHEMA)?;
    let present: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM catalog WHERE blob=?1)",
        [blob],
        |r| r.get(0),
    )?;
    if !present {
        let catalog = validated_catalog(blob)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO catalog VALUES(?1,unixepoch())",
            [blob],
        )?;
        for record in catalog.records {
            tx.execute(
                "INSERT OR IGNORE INTO knowledge VALUES(?1,?2,?3,?4,?5)",
                params![
                    blob,
                    record.component,
                    record.topic,
                    record.id,
                    serde_json::to_string(&record)?
                ],
            )?;
        }
        tx.execute(
            "DELETE FROM catalog WHERE blob IN
            (SELECT blob FROM catalog WHERE blob<>?1 ORDER BY indexed DESC,blob LIMIT -1 OFFSET 3)",
            [blob],
        )?;
        tx.execute(
            "DELETE FROM knowledge WHERE blob NOT IN (SELECT blob FROM catalog)",
            [],
        )?;
        tx.commit()?;
    }
    let (query, topic, exact) = match selection {
        Selection::Topic(topic) => (topic, None, false),
        Selection::Id { id, topic } => (id, Some(topic), true),
        // The legacy directory is itself the only shard.
        Selection::Legacy(query) => (
            query,
            None,
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM knowledge WHERE blob=?1 AND component=?2 AND id=?3)",
                params![blob, component, query],
                |r| r.get::<_, bool>(0),
            )?,
        ),
    };
    let mut statement = db.prepare(if exact {
        "SELECT record FROM knowledge WHERE blob=?1 AND component=?2 AND id=?3 AND (?4 IS NULL OR topic=?4)"
    } else {
        "SELECT record FROM knowledge WHERE blob=?1 AND component=?2 AND topic=?3 AND ?4 IS NULL ORDER BY rowid DESC LIMIT 2"
    })?;
    let mut rows = statement.query(params![blob, component, query, topic])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let record: Record = serde_json::from_str(&row.get::<_, String>(0)?)?;
        if !record.valid() {
            return Err("Invalid indexed engineering record".into());
        }
        let newer:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM knowledge
            WHERE blob=?1 AND component=?2 AND topic=?3 AND json_extract(record,'$.supersedes')=?4)",
            params![blob,component,record.topic,record.id],|r|r.get(0))?;
        if record.component != component
            || topic.is_some_and(|t| record.topic != t)
            || if exact {
                record.id != query
            } else {
                record.topic != query
            }
        {
            return Err("Indexed scope mismatch".into());
        }
        let status = record.status(head, newer);
        let mut value = json!({"id":record.id,"schema":1,"kind":record.kind,"statement":record.statement,
            "rationale":record.rationale,"source":record.reference,"commit":record.commit,
            "dependencies":record.dependencies,"created":record.created,"validated":record.validated,"status":status});
        if let Some(tested_commit) = record.tested_commit {
            value["tested_commit"] = tested_commit.into();
        }
        result.push(value);
    }
    Ok(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Directory {
    schema: u8,
    routes: Vec<Route>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    component: String,
    topic: String,
    shard: String,
    keys: Vec<String>,
    #[serde(default)]
    record_ids: Vec<String>,
}

fn blob_at(head: &str, file: &str) -> Result<String> {
    let blob = String::from_utf8(git(&["rev-parse", "--verify", &format!("{head}:{file}")])?)?;
    let blob = blob.trim();
    if !oid(blob)
        || String::from_utf8(git(&["cat-file", "-s", blob])?)?
            .trim()
            .parse::<usize>()?
            > 65536
    {
        return Err("Invalid knowledge blob size or identity".into());
    }
    Ok(blob.to_owned())
}

// Reviewed bilingual lookup synonyms for existing route topics. Kept
// separate from schema-2 keys so exact ID/topic/key and whole-token results
// stay byte-for-byte compatible with older observers and committed catalogs.
// A synonym never creates a route, reads a path, or changes evidence status.
fn semantic_aliases(component: &str, topic: &str) -> &'static [&'static str] {
    match (component, topic) {
        ("bridge", "mcp-exact-task-identity") => &[
            "exact task id lookup",
            "retained queue receipt",
            "отмена задачи по идентификатору",
            "поиск результата задачи",
        ],
        ("bridge", "task-recovery") => &[
            "interrupted task checkpoint",
            "resume after context compaction",
            "lost response recovery",
            "восстановление задачи после прерывания",
            "снимок контекста и продолжение",
        ],
        ("bridge", "protected-main") => &[
            "required Windows CI",
            "protected branch merge",
            "защита ветки main проверки CI",
        ],
        ("bridge", "build-provenance") => &[
            "build source fingerprint",
            "release executable provenance",
            "отпечаток исходников сборки",
        ],
        ("bridge", "windows-single-active-installation") => &[
            "canonical runtime rollback",
            "single Windows installation",
            "единственная установка откат версии",
        ],
        ("bridge", "handoff-publication") => &[
            "approval binding",
            "verified publication receipt",
            "staging file identity",
            "подтверждение публикации файла",
        ],
        ("bridge", "studio-supervisor-identity") => &[
            "runtime owner identity",
            "stale process rejection",
            "владелец сессии Studio",
        ],
        ("bridge", "notepad-cancel-wait") => &[
            "foreground readiness cancellation",
            "отмена ожидания окна",
        ],
        ("mcp", "revision-guard") => &[
            "linked worktree branch validation",
            "проверка ветки рабочей копии",
        ],
        ("universal", "skill-experience") => &[
            "verified compatible experience",
            "skill transfer compatibility",
            "совместимость опыта навыка",
            "проверенные результаты обучения",
        ],
        ("universal", "semantic-folder-discovery") => &[
            "folder intent matching",
            "duplicate content inspection",
            "поиск дубликатов файлов",
            "распознавание намерения проверки папки",
        ],
        ("universal", "semantic-shelf-preview") => &[
            "selected image conversion preview",
            "Shelf WebP PNG preview",
            "предпросмотр выбранного изображения PNG",
        ],
        ("universal", "composition-timing") => &[
            "composition latency benchmark",
            "измерение задержки композиции",
        ],
        ("universal", "phase-c-queue") => &[
            "interrupted composition queue recovery",
            "verified output attempt binding",
            "восстановление очереди композиции",
        ],
        ("universal", "controlled-admission") => &[
            "operator approval admission",
            "immutable skill proposal",
            "допуск навыка подтверждение оператора",
        ],
        ("universal", "frozen-neural-evaluation") => &[
            "held out verified evaluation",
            "paired frozen benchmark",
            "независимая проверка обучения",
        ],
        ("universal", "focused-transport-reliability") => &[
            "loopback timeout cancellation",
            "stalled generation transport",
            "таймаут транспорта отмена",
        ],
        ("universal", "native-focused-transport") => &[
            "native Ollama HTTP",
            "нативный транспорт Ollama",
        ],
        ("universal", "managed-neural-execution") => &[
            "durable generation reservation",
            "provider disconnect unresolved generation",
            "резервирование генерации после отключения",
        ],
        ("universal", "model-console-lifecycle") => &[
            "model residency lease",
            "cancel model loading",
            "загрузка модели владение отмена",
        ],
        ("universal", "world-reconciliation") => &[
            "fresh frame predicate verification",
            "сверка состояния свежего кадра",
        ],
        ("universal", "cognitive-routing") => &[
            "bounded reasoning route",
            "reflex focused router",
            "маршрутизация рассуждений",
        ],
        ("universal", "verified-artifact") => &[
            "independent file readback",
            "verified predecessor snapshot",
            "независимая проверка артефакта",
        ],
        ("universal", "skill-sdk") => &[
            "declarative skill package validation",
            "проверка пакета навыка SDK",
        ],
        _ => &[],
    }
}

impl Route {
    fn rank(&self, query: &str) -> u8 {
        if self.topic == query {
            return 3;
        }
        if self.component == query || self.keys.iter().any(|s| s.eq_ignore_ascii_case(query)) {
            return 2;
        }
        if query.len() >= 3
            && std::iter::once(&self.topic).chain(&self.keys).any(|key| {
                key.split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|word| word.eq_ignore_ascii_case(query))
            })
        {
            1
        } else {
            0
        }
    }
}

// A last-resort search of the already committed engineering descriptions,
// never arbitrary repository files. A complete matching record is required;
// do not combine terms across unrelated records. A component with too many
// shards cannot yield a partial search presented as complete.
type Candidate<'a> = (std::cmp::Reverse<u8>, std::cmp::Reverse<u16>, &'a String, &'a String, Option<String>);
fn evidence_candidates<'a>(
    directory: &'a Directory, head: &str, component: &str, terms: &[String],
) -> Result<Vec<Candidate<'a>>> {
    // Reject invalid or negated terms before any shard reads.
    if query_rank::relevance(terms, &[], &[terms.to_vec()]).is_none() {
        return Ok(Vec::new());
    }
    let scoped: Vec<_> = directory.routes.iter().filter(|r| r.component == component).collect();
    let shards: std::collections::BTreeSet<_> = scoped.iter().map(|r| &r.shard).collect();
    if shards.len() > 4 { return Ok(Vec::new()); }
    let mut best = std::collections::BTreeMap::<&String, Candidate<'_>>::new();
    for shard in shards {
        let file = format!("docs/knowledge/{shard}.json");
        let blob = blob_at(head, &file)?;
        let catalog = validated_catalog(&blob)?;
        for record in &catalog.records {
            if record.component != component { continue; }
            // Require explicit record admission in the committed directory.
            let Some(route) = scoped.iter().find(|r| r.shard == *shard && r.topic == record.topic
                && r.record_ids.iter().any(|id| id == &record.id)) else { continue; };
            let topic = query_terms::terms(&route.topic);
            let keys = route.keys.iter().map(String::as_str)
                .chain(semantic_aliases(&route.component, &route.topic).iter().copied())
                .map(query_terms::terms).collect::<Vec<_>>();
            // Keep the 29 route-key bound, then use a separate two-field
            // record check with the same full-term coverage requirement.
            // Combine topic/aliases into one lexical set for this record;
            // the two prose fields retain their own coherence score.
            let mut context = topic.clone();
            for k in keys { context.extend(k); }
            context.sort_unstable(); context.dedup();
            if context.len() > 128 { continue; }
            let prose = [query_terms::terms(&record.statement), query_terms::terms(&record.rationale)];
            let Some(score) = query_rank::relevance(terms, &context, &prose) else { continue; };
            // Matching a real record's prose is mandatory; otherwise the
            // existing directory fallback ought to have matched already.
            if !prose.iter().any(|field| field.iter().any(|word| terms.contains(word))) { continue; }
            let candidate=(std::cmp::Reverse(0), std::cmp::Reverse(score), &route.topic, &route.shard, Some(record.id.clone()));
            if best.get(&route.topic).is_none_or(|previous| &candidate < previous) {
                best.insert(&route.topic, candidate);
            }
        }
    }
    Ok(best.into_values().collect())
}

pub(in super::super) fn lookup(
    common: &Path,
    head: &str,
    component: &str,
    query: &str,
    search: bool,
) -> Result<Vec<Value>> {
    if !query_terms::valid(query) {
        return Err("Invalid knowledge query".into());
    }
    // Older worktrees may have no durable catalogue or a single schema-1 catalogue.
    if git(&["ls-tree", head, "--", CATALOG])?.is_empty() {
        return Ok(Vec::new());
    }
    let root = blob_at(head, CATALOG)?;
    let bytes = git(&["cat-file", "blob", &root])?;
    let header: Value = serde_json::from_slice(&bytes)?;
    if header["schema"] == 1 {
        return read_records(&root, common, head, component, Selection::Legacy(query));
    }
    let directory: Directory = serde_json::from_slice(&bytes)?;
    if directory.schema != 2 || directory.routes.len() > 512 {
        return Err("Invalid catalogue directory".into());
    }
    let mut candidates = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    for route in &directory.routes {
        if !super::valid_topic(&route.shard)
            || !super::valid_topic(&route.topic)
            || !matches!(route.component.as_str(), "bridge" | "universal" | "mcp")
            || route.keys.len() > 24
            || route.keys.iter().any(|s| !plain(s, 128))
            || !seen.insert((&route.component, &route.topic))
            || route.record_ids.len() > 96
            || route
                .record_ids
                .iter()
                .any(|id| !super::valid_topic(id) || !ids.insert((&route.component, id)))
        {
            return Err("Invalid knowledge route".into());
        }
        if route.component != component {
            continue;
        }
        if route.record_ids.iter().any(|id| id == query) {
            candidates.push((
                std::cmp::Reverse(4), std::cmp::Reverse(0), &route.topic, &route.shard, None::<String>,
            ));
            continue;
        }
        let rank = route.rank(query);
        if rank > 0 && (search || route.topic == query) {
            candidates.push((
                std::cmp::Reverse(rank), std::cmp::Reverse(0), &route.topic, &route.shard, None::<String>,
            ));
        }
    }
    // Exact lookups never pay for fallback tokenization. The entire directory
    // was validated above; evaluate only the already selected component.
    if search && candidates.is_empty() {
        let terms = query_terms::terms(query);
        if (2..=12).contains(&terms.len()) {
            for route in directory.routes.iter().filter(|route| route.component == component) {
                let topic = query_terms::terms(&route.topic);
                let keys = route.keys.iter().map(String::as_str)
                    .chain(semantic_aliases(&route.component, &route.topic).iter().copied())
                    .map(query_terms::terms).collect::<Vec<_>>();
                if let Some(relevance) = query_rank::relevance(&terms, &topic, &keys) {
                    candidates.push((
                        std::cmp::Reverse(0), std::cmp::Reverse(relevance), &route.topic, &route.shard, None::<String>,
                    ));
                }
            }
        }
    }
    if search && candidates.is_empty() {
        let terms = query_terms::terms(query);
        if (2..=12).contains(&terms.len()) {
            candidates = evidence_candidates(&directory, head, component, &terms)?;
        }
    }
    candidates.sort_unstable();
    let mut result = Vec::new();
    let limit = if matches!(candidates.first(), Some((std::cmp::Reverse(4), ..))) {
        1
    } else {
        2
    };
    for (std::cmp::Reverse(rank), _, topic, shard, matched_id) in candidates.into_iter().take(limit) {
        let file = format!("docs/knowledge/{shard}.json");
        let blob = blob_at(head, &file)?;
        let mut records = if rank == 4 || matched_id.is_some() {
            let records = read_records(
                &blob,
                common,
                head,
                component,
                Selection::Id { id: matched_id.as_deref().unwrap_or(query), topic },
            )?;
            if records.len() != 1 {
                return Err("Missing exact knowledge record".into());
            }
            records
        } else {
            read_records(&blob, common, head, component, Selection::Topic(topic))?
        };
        if search {
            records.truncate(1);
        }
        // Evidence is selected from the committed directory. Signal unpublished catalogue edits.
        if !records.is_empty() {
            for extra in [vec!["--cached"], vec![]] {
                let status = Command::new("git")
                    .args(["--literal-pathspecs", "diff", "--quiet"])
                    .args(extra)
                    .args([head, "--", CATALOG, &file])
                    .status()?;
                if !status.success() {
                    for record in &mut records {
                        if record["status"] == "active" {
                            record["status"] = if status.code() == Some(1) {
                                "stale"
                            } else {
                                "uncertain"
                            }
                            .into();
                        }
                    }
                    break;
                }
            }
        }
        result.extend(records);
    }
    Ok(result)
}
