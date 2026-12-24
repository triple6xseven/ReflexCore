//! Rebuildable retrieval index for checked-in engineering records.
use super::{ancestry, git, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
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
        self.status_with(head, superseded, None)
    }

    // Share status classification, not the rebuildable index. For exact
    // evidence use the same decisions against a non-replacing, read-only
    // Git observation; legacy lookup retains its existing backend.
    fn status_with(
        &self,
        head: &str,
        superseded: bool,
        evidence: Option<&EvidenceGit<'_>>,
    ) -> &'static str {
        if superseded {
            return "superseded";
        }
        let tested_commit = self.tested_commit.as_deref().unwrap_or(&self.commit);
        let is_ancestor = |base: &str, tip: &str| match evidence {
            Some(source) => source
                .command()
                .args(["merge-base", "--is-ancestor", base, tip])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success()),
            None => ancestry(base, tip),
        };
        if !is_ancestor(&self.commit, head)
            || (tested_commit != self.commit && !is_ancestor(tested_commit, &self.commit))
        {
            return "uncertain";
        }
        let reference = format!("{}:{}", self.commit, self.reference);
        let args = ["cat-file", "-e", reference.as_str()];
        if match evidence {
            Some(source) => source.read(&args).is_err(),
            None => git(&args).is_err(),
        } {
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
            let code = match evidence {
                Some(source) => source.diff(flags, self.dependencies.iter().map(String::as_str)),
                None => Command::new("git")
                    .args(["--literal-pathspecs", "diff", "--quiet"])
                    .args(flags)
                    .arg("--")
                    .args(&self.dependencies)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .ok()
                    .and_then(|exit| exit.code()),
            };
            match code {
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

pub(in super::super) fn lookup(
    common: &Path,
    head: &str,
    component: &str,
    query: &str,
    search: bool,
) -> Result<Vec<Value>> {
    if !plain(query, 128)
        || !query
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_./ ".contains(&c))
    {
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
            candidates.push((std::cmp::Reverse(4), &route.topic, &route.shard));
            continue;
        }
        let rank = route.rank(query);
        if rank > 0 && (search || route.topic == query) {
            candidates.push((std::cmp::Reverse(rank), &route.topic, &route.shard));
        }
    }
    candidates.sort_unstable();
    let mut result = Vec::new();
    let limit = if matches!(candidates.first(), Some((std::cmp::Reverse(4), ..))) {
        1
    } else {
        2
    };
    for (std::cmp::Reverse(rank), topic, shard) in candidates.into_iter().take(limit) {
        let file = format!("docs/knowledge/{shard}.json");
        let blob = blob_at(head, &file)?;
        let mut records = if rank == 4 {
            let records = read_records(
                &blob,
                common,
                head,
                component,
                Selection::Id { id: query, topic },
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

// Exact evidence bypasses the mutable, rebuildable SQLite index entirely.
// Only committed regular catalogue blobs are content sources; the separate
// Git worktree observations below can downgrade status but never alter text.
const MAX_EVIDENCE_BLOB: usize = 65_536;
const MAX_COMPONENT_SHARDS: usize = 4;

struct EvidenceGit<'a> {
    directory: Option<&'a Path>,
}

impl EvidenceGit<'_> {
    fn command(&self) -> Command {
        let mut command = Command::new("git");
        command
            .args(["--no-replace-objects", "--literal-pathspecs", "-c", "core.fsmonitor=false"])
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_TERMINAL_PROMPT", "0");
        if let Some(directory) = self.directory {
            command.current_dir(directory);
        }
        command
    }

    fn read(&self, args: &[&str]) -> Result<Vec<u8>> {
        let result = self.command().args(args).output()?;
        if !result.status.success() {
            return Err("Committed knowledge observation unavailable".into());
        }
        Ok(result.stdout)
    }

    fn diff<'p>(&self, flags: &[&str], paths: impl IntoIterator<Item = &'p str>) -> Option<i32> {
        self.command()
            .args(["diff", "--quiet", "--no-ext-diff", "--no-textconv"])
            .args(flags)
            .arg("--")
            .args(paths)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok()
            .and_then(|exit| exit.code())
    }

    fn blob(&self, head: &str, file: &str) -> Result<Option<(String, Vec<u8>)>> {
        let entry = self.read(&["ls-tree", "-z", head, "--", file])?;
        if entry.is_empty() {
            return Ok(None);
        }
        // A path may be absent, but a directory, symlink, gitlink, malformed
        // or ambiguous entry must not be reinterpreted as a JSON blob.
        let entry = entry
            .strip_suffix(b"\0")
            .filter(|entry| !entry.contains(&0))
            .ok_or("Invalid committed knowledge tree entry")?;
        let (header, listed) = std::str::from_utf8(entry)?
            .split_once('\t')
            .ok_or("Invalid committed knowledge tree entry")?;
        let fields: Vec<&str> = header.split(' ').collect();
        if listed != file
            || fields.len() != 3
            || !matches!(fields[0], "100644" | "100755")
            || fields[1] != "blob"
            || !oid(fields[2])
        {
            return Err("Knowledge source is not one regular committed blob".into());
        }
        let blob = fields[2];
        if self.read(&["cat-file", "-t", blob])? != b"blob\n" {
            return Err("Invalid committed knowledge object type".into());
        }
        let size = String::from_utf8(self.read(&["cat-file", "-s", blob])?)?
            .trim()
            .parse::<usize>()?;
        if size == 0 || size > MAX_EVIDENCE_BLOB {
            return Err("Invalid committed knowledge blob size".into());
        }
        // Read by validated immutable object ID, not a mutable checkout path.
        let data = self.read(&["cat-file", "blob", blob])?;
        if data.len() != size {
            return Err("Committed knowledge blob size mismatch".into());
        }
        Ok(Some((blob.to_owned(), data)))
    }
}

fn evidence_sha(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn evidence_component(component: &str) -> bool {
    matches!(component, "bridge" | "mcp" | "universal")
}

fn evidence_catalog(bytes: &[u8]) -> Result<Catalog> {
    // Deserialize the entire selected catalogue, including the records not
    // requested. Supersedes chains must stay in the same scope and precede
    // their replacements, exactly as with the existing catalogue validator.
    let catalog: Catalog = serde_json::from_slice(bytes)
        .map_err(|_| "Invalid checked-in engineering catalog")?;
    if catalog.schema != 1 || catalog.records.len() > 96 {
        return Err("Invalid checked-in engineering catalog".into());
    }
    let mut ids = HashMap::new();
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

fn evidence_directory(bytes: &[u8]) -> Result<Directory> {
    let directory: Directory = serde_json::from_slice(bytes)
        .map_err(|_| "Invalid catalogue directory")?;
    if directory.schema != 2 || directory.routes.len() > 512 {
        return Err("Invalid catalogue directory".into());
    }
    let mut topics = HashSet::new();
    let mut ids = HashSet::new();
    let mut shards: HashMap<&str, HashSet<&str>> = HashMap::new();
    for route in &directory.routes {
        if !super::valid_topic(&route.shard)
            || !super::valid_topic(&route.topic)
            || !evidence_component(&route.component)
            || route.keys.len() > 24
            || route.keys.iter().any(|key| !plain(key, 128))
            || !topics.insert((&route.component, &route.topic))
            || route.record_ids.len() > 96
            || route
                .record_ids
                .iter()
                .any(|id| !super::valid_topic(id) || !ids.insert((&route.component, id)))
        {
            return Err("Invalid knowledge route".into());
        }
        let component_shards = shards.entry(&route.component).or_default();
        component_shards.insert(&route.shard);
        if component_shards.len() > MAX_COMPONENT_SHARDS {
            return Err("Too many knowledge shards in component".into());
        }
    }
    Ok(directory)
}

fn verify_evidence_admission(catalog: &Catalog, directory: &Directory, shard: &str) -> Result<()> {
    // Check every record in this selected shard against the directory's
    // exact admission, not merely the requested record. A foreign record or
    // a missing explicit ID is a malformed source, not a partial answer.
    let observed: HashSet<_> = catalog
        .records
        .iter()
        .map(|r| (r.component.as_str(), r.topic.as_str(), r.id.as_str()))
        .collect();
    let admitted: HashSet<_> = directory
        .routes
        .iter()
        .filter(|route| route.shard == shard)
        .flat_map(|route| {
            route.record_ids.iter().map(move |id| {
                (route.component.as_str(), route.topic.as_str(), id.as_str())
            })
        })
        .collect();
    if observed != admitted {
        return Err("Committed knowledge shard does not match explicit admissions".into());
    }
    Ok(())
}

pub(in super::super) fn lookup_evidence(
    head: &str,
    component: &str,
    record_id: &str,
    field: &str,
    expected_sha: Option<&str>,
) -> Result<Option<Value>> {
    lookup_evidence_at(&EvidenceGit { directory: None }, head, component, record_id, field, expected_sha)
}

fn lookup_evidence_at(
    source: &EvidenceGit<'_>,
    head: &str,
    component: &str,
    record_id: &str,
    field: &str,
    expected_sha: Option<&str>,
) -> Result<Option<Value>> {
    if !oid(head)
        || !evidence_component(component)
        || !super::valid_topic(record_id)
        || !matches!(field, "statement" | "rationale")
        || expected_sha.is_some_and(|digest| !evidence_sha(digest))
    {
        return Err("Invalid literal knowledge evidence request".into());
    }
    if source.read(&["cat-file", "-t", head])? != b"commit\n" {
        return Err("Knowledge source revision is not a commit".into());
    }
    let Some((catalogue_blob, bytes)) = source.blob(head, CATALOG)? else {
        return Ok(None);
    };
    let header: Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Invalid committed knowledge header")?;
    let (catalog, record_blob, file, selected_topic) = match header["schema"].as_u64() {
        Some(1) => (
            evidence_catalog(&bytes)?,
            catalogue_blob.clone(),
            CATALOG.to_owned(),
            None,
        ),
        Some(2) => {
            let directory = evidence_directory(&bytes)?;
            let Some(route) = directory.routes.iter().find(|route| {
                route.component == component && route.record_ids.iter().any(|id| id == record_id)
            }) else {
                // In schema 2 an ID must be explicitly admitted. Never fall
                // back to a topic, key, term expansion, or another scope.
                return Ok(None);
            };
            let file = format!("docs/knowledge/{}.json", route.shard);
            let (blob, data) = source
                .blob(head, &file)?
                .ok_or("Missing admitted knowledge shard")?;
            let catalog = evidence_catalog(&data)?;
            verify_evidence_admission(&catalog, &directory, &route.shard)?;
            (catalog, blob, file, Some(route.topic.clone()))
        }
        _ => return Err("Invalid committed knowledge schema".into()),
    };

    let record = catalog.records.iter().find(|record| {
        record.component == component
            && record.id == record_id
            && selected_topic.as_ref().is_none_or(|topic| record.topic == *topic)
    });
    let Some(record) = record else {
        if selected_topic.is_some() {
            return Err("Missing admitted knowledge record".into());
        }
        return Ok(None);
    };
    let text = if field == "statement" { &record.statement } else { &record.rationale };
    let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
    // Refuse the request before constructing a descriptor or collecting
    // mutable status observations. The error deliberately contains no text.
    if expected_sha.is_some_and(|expected| expected != digest) {
        return Err("Knowledge evidence digest mismatch".into());
    }

    let superseded = catalog.records.iter().any(|other| {
        other.component == record.component
            && other.topic == record.topic
            && other.supersedes.as_deref() == Some(record_id)
    });
    let mut status = record.status_with(head, superseded, Some(source));
    // Status is an observation about the chosen committed evidence, not proof
    // of an action. Unpublished catalogue edits only downgrade active;
    // superseded, historical, stale and uncertain remain unchanged.
    if status == "active" {
        for flags in [&["--cached", head][..], &[head][..]] {
            match source.diff(flags, [CATALOG, file.as_str()]) {
                Some(0) => {}
                Some(1) => {
                    status = "stale";
                    break;
                }
                _ => {
                    status = "uncertain";
                    break;
                }
            }
        }
    }
    let mut value = json!({
        "scope": record.component,
        "record_id": record.id,
        "topic": record.topic,
        "field": field,
        "offset": 0,
        "length": text.len(),
        "text": text,
        "sha256": digest,
        "source_revision": head,
        "record_commit": record.commit,
        "source": record.reference,
        "status": status,
        "catalogue_blob": catalogue_blob,
        "record_blob": record_blob,
    });
    if let Some(tested_commit) = &record.tested_commit {
        value["tested_commit"] = json!(tested_commit);
    }
    Ok(Some(value))
}

#[cfg(test)]
mod evidence_tests {
    use super::*;
    use std::{fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};

    // Test only private fixture repositories. No process-wide chdir or Git
    // environment mutation; parallel unit tests cannot cross one another.
    struct Fixture {
        dir: PathBuf,
        origin: String,
    }

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "reflex-literal-evidence-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir(&dir).unwrap();
            let mut fixture = Self { dir, origin: String::new() };
            fixture.git(&["init", "-q", "--object-format=sha1"]);
            fixture.git(&["config", "user.name", "Reflex Evidence Fixture"]);
            fixture.git(&["config", "user.email", "fixture@example.invalid"]);
            fixture.git(&["config", "commit.gpgsign", "false"]);
            fixture.git(&["config", "core.autocrlf", "false"]);
            fixture.write("docs/proof.md", b"fixture proof\n");
            fixture.origin = fixture.commit();
            fixture
        }

        fn git(&self, args: &[&str]) -> String {
            String::from_utf8(
                EvidenceGit { directory: Some(&self.dir) }.read(args).unwrap()
            ).unwrap().trim().to_owned()
        }

        fn write(&self, name: &str, data: &[u8]) {
            let path = self.dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }

        fn json(&self, name: &str, value: &Value) {
            self.write(name, &serde_json::to_vec(value).unwrap());
        }

        fn commit(&self) -> String {
            self.git(&["add", "--all"]);
            self.git(&["-c", "commit.gpgsign=false", "commit", "-qm", "Synthetic evidence fixture"]);
            self.git(&["rev-parse", "HEAD"])
        }

        fn record(&self, id: &str, topic: &str, component: &str, statement: &str) -> Value {
            json!({
                "id": id, "component": component, "topic": topic, "kind": "decision",
                "statement": statement, "rationale": "An independent rationale.",
                "reference": "docs/proof.md", "commit": self.origin,
                "dependencies": ["docs/proof.md"], "created": "2026-01-01",
                "validated": "2026-01-02",
            })
        }

        fn legacy(&self, records: Vec<Value>) -> String {
            self.json(CATALOG, &json!({"schema":1,"records":records}));
            self.commit()
        }

        fn routed(&self, routes: Vec<Value>, records: Vec<Value>) -> String {
            self.json(CATALOG, &json!({"schema":2,"routes":routes}));
            self.json("docs/knowledge/unit.json", &json!({"schema":1,"records":records}));
            self.commit()
        }

        fn lookup(&self, head: &str, scope: &str, id: &str, field: &str,
                  hash: Option<&str>) -> Result<Option<Value>> {
            lookup_evidence_at(&EvidenceGit { directory: Some(&self.dir) }, head, scope, id, field, hash)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn route(scope: &str, topic: &str, ids: &[&str]) -> Value {
        json!({"component":scope,"topic":topic,"shard":"unit",
               "keys":["exact phrase","topic-only"],"record_ids":ids})
    }

    #[test]
    fn exact_evidence_validates_request_before_observation() {
        let git = EvidenceGit { directory: Some(Path::new("nonexistent-literal-evidence-repo")) };
        let head = "a".repeat(40);
        let invalid = [
            ("HEAD", "bridge", "id", "statement", None),
            (&head, "unknown", "id", "statement", None),
            (&head, "bridge", "a b", "statement", None),
            (&head, "bridge", "../a", "statement", None),
            (&head, "bridge", "", "statement", None),
            (&head, "bridge", "id", "Statement", None),
            (&head, "bridge", "id", "both", None),
            (&head, "bridge", "id", "statement", Some("missing")),
        ];
        for (revision,scope,id,field,digest) in invalid {
            let error = lookup_evidence_at(&git,revision,scope,id,field,digest).unwrap_err();
            assert_eq!(error.to_string(), "Invalid literal knowledge evidence request");
        }
        let uppercase = "A".repeat(64);
        assert!(lookup_evidence_at(&git,&head,"bridge","id","statement",Some(&uppercase)).is_err());
    }

    #[test]
    fn legacy_exact_id_uses_one_utf8_field_not_topic_or_cache() {
        let f = Fixture::new();
        let text = "Текст 😀";
        let record = f.record("record-alpha","topic-alpha","bridge",text);
        let head = f.legacy(vec![record]);
        // A corrupt mutable cache must not affect evidence or be modified.
        let cache = f.dir.join(".git/reflex-knowledge-index-v1.sqlite");
        fs::write(&cache, b"not a database").unwrap();
        let actual = f.lookup(&head,"bridge","record-alpha","statement",None).unwrap().unwrap();
        let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
        let blob = f.git(&["rev-parse", &format!("{head}:{CATALOG}")]);
        assert_eq!(actual, json!({
            "scope":"bridge","record_id":"record-alpha","topic":"topic-alpha",
            "field":"statement","offset":0,"length":text.len(),"text":text,"sha256":digest,
            "source_revision":head,"record_commit":f.origin,"source":"docs/proof.md",
            "status":"active","catalogue_blob":blob,"record_blob":blob
        }));
        assert_eq!(f.lookup(&head,"bridge","record-alpha","statement",Some(&digest)).unwrap(), Some(actual));
        let rationale = f.lookup(&head,"bridge","record-alpha","rationale",None).unwrap().unwrap();
        assert_eq!(rationale["text"], "An independent rationale.");
        assert_ne!(rationale["sha256"], digest);
        let wrong = "0".repeat(64);
        let error = f.lookup(&head,"bridge","record-alpha","statement",Some(&wrong)).unwrap_err();
        assert_eq!(error.to_string(),"Knowledge evidence digest mismatch");
        assert!(!error.to_string().contains(text));
        for (scope,id) in [("bridge","topic-alpha"),("mcp","record-alpha"),("bridge","Record-alpha")] {
            assert_eq!(f.lookup(&head,scope,id,"statement",None).unwrap(), None);
        }
        assert_eq!(fs::read(cache).unwrap(), b"not a database");
    }

    #[test]
    fn schema2_explicit_admission_and_distinct_blob_ids() {
        let f = Fixture::new();
        let mut a = f.record("record-alpha","topic-alpha","bridge","A statement");
        a["tested_commit"] = json!(f.origin);
        let b = f.record("record-beta","topic-alpha","bridge","B statement");
        let u = f.record("record-universal","topic-alpha","universal","Foreign statement");
        let head = f.routed(
            vec![route("bridge","topic-alpha",&["record-alpha","record-beta"]),
                 route("universal","topic-alpha",&["record-universal"])],
            vec![a,b,u],
        );
        let value = f.lookup(&head,"bridge","record-alpha","statement",None).unwrap().unwrap();
        assert_eq!(value["text"], "A statement");
        assert_eq!(value["tested_commit"], f.origin);
        assert_eq!(value["catalogue_blob"], f.git(&["rev-parse",&format!("{head}:{CATALOG}")]));
        assert_eq!(value["record_blob"], f.git(&["rev-parse",&format!("{head}:docs/knowledge/unit.json")]));
        assert_ne!(value["catalogue_blob"],value["record_blob"]);
        assert_eq!(f.lookup(&head,"bridge","record-beta","statement",None).unwrap().unwrap()["text"],"B statement");
        for query in ["topic-alpha","exact","topic-only","record-universal"] {
            assert_eq!(f.lookup(&head,"bridge",query,"statement",None).unwrap(), None);
        }
    }

    #[test]
    fn source_admission_mismatch_refused_without_partial_result() {
        let f = Fixture::new();
        let a = f.record("record-alpha","topic-alpha","bridge","Approved literal");
        let extra = f.record("extra","topic-alpha","bridge","Unadmitted literal");
        let cases = [
            (vec![route("bridge","topic-alpha",&["record-alpha","missing"])], vec![a.clone()]),
            (vec![route("bridge","topic-alpha",&["record-alpha"])], vec![a.clone(),extra]),
            (vec![route("bridge","wrong-topic",&["record-alpha"])], vec![a.clone()]),
            (vec![route("universal","topic-alpha",&["record-alpha"])], vec![a]),
        ];
        for (i,(routes,records)) in cases.into_iter().enumerate() {
            let head = f.routed(routes,records);
            let scope = if i == 3 {"universal"} else {"bridge"};
            assert!(f.lookup(&head,scope,"record-alpha","statement",None).is_err());
        }
    }

    #[test]
    fn dirty_workspace_changes_status_not_committed_text() {
        let f = Fixture::new();
        let a = f.record("a","topic-a","bridge","Original literal");
        let head = f.routed(vec![route("bridge","topic-a",&["a"])],vec![a.clone()]);
        let one = f.lookup(&head,"bridge","a","statement",None).unwrap().unwrap();
        assert_eq!(one["status"],"active");
        let mut changed = a;
        changed["statement"] = json!("Dirty worktree content");
        f.json("docs/knowledge/unit.json",&json!({"schema":1,"records":[changed]}));
        let dirty = f.lookup(&head,"bridge","a","statement",None).unwrap().unwrap();
        assert_eq!(dirty["status"],"stale");
        for key in ["text","sha256","source_revision","record_blob","catalogue_blob"] {
            assert_eq!(dirty[key],one[key]);
        }
        f.git(&["add","docs/knowledge/unit.json"]);
        f.git(&["restore","--worktree","--source",&head,"docs/knowledge/unit.json"]);
        assert_eq!(f.lookup(&head,"bridge","a","statement",None).unwrap().unwrap()["status"],"stale");
        f.git(&["restore","--staged","--source",&head,"docs/knowledge/unit.json"]);
        assert_eq!(f.lookup(&head,"bridge","a","statement",None).unwrap().unwrap()["status"],"active");
        f.write("docs/proof.md",b"modified dependency\n");
        assert_eq!(f.lookup(&head,"bridge","a","statement",None).unwrap().unwrap()["status"],"stale");
    }

    #[test]
    fn status_keeps_historical_superseded_invalidated_and_uncertain() {
        let f = Fixture::new();
        let old = f.record("old","topic-a","bridge","Earlier literal");
        let mut recent = f.record("recent","topic-a","bridge","Current literal");
        recent["supersedes"] = json!("old");
        let mut historical = f.record("history","topic-b","bridge","Measured literal");
        historical["kind"] = json!("experiment");
        let mut invalidated = f.record("invalid","topic-c","bridge","Invalidated literal");
        invalidated["kind"] = json!("invalidation");
        let mut uncertain = f.record("unknown","topic-d","bridge","Uncertain literal");
        uncertain["commit"] = json!("f".repeat(40));
        let head = f.legacy(vec![old,recent,historical,invalidated,uncertain]);
        f.write(CATALOG,b"unpublished malformed edit");
        for (id,status) in [("old","superseded"),("recent","stale"),("history","historical"),
                           ("invalid","invalidated"),("unknown","uncertain")] {
            assert_eq!(f.lookup(&head,"bridge",id,"statement",None).unwrap().unwrap()["status"],status);
        }
    }

    #[test]
    fn malformed_catalogue_and_records_refused() {
        let f = Fixture::new();
        let a = f.record("a","topic-a","bridge","Literal");
        let mut invalid = f.record("other","topic-b","bridge","Invalid metadata");
        invalid["reference"] = json!("../bad");
        let mut stale_link = f.record("other","topic-b","bridge","Invalid supersedes");
        stale_link["supersedes"] = json!("a");
        for records in [vec![a.clone(),a.clone()],vec![a.clone(),invalid],vec![a.clone(),stale_link]] {
            let head = f.legacy(records);
            assert!(f.lookup(&head,"bridge","a","statement",None).is_err());
        }
        let mut long = a.clone();
        long["statement"] = json!("я".repeat(151));
        let head = f.legacy(vec![long]);
        assert!(f.lookup(&head,"bridge","a","statement",None).is_err());
        let head = f.routed(
            vec![route("bridge","topic-a",&["a"]),route("bridge","topic-b",&["a"])],
            vec![a.clone()],
        );
        assert!(f.lookup(&head,"bridge","a","statement",None).is_err());
        // Missing explicit ID is not a legacy topic/key fallback.
        let head = f.routed(vec![route("bridge","topic-a",&[])],vec![a]);
        assert_eq!(f.lookup(&head,"bridge","a","statement",None).unwrap(),None);
    }

    #[test]
    fn absent_oversized_and_nonregular_blob_rejected_or_absent() {
        let f = Fixture::new();
        assert_eq!(f.lookup(&f.origin,"bridge","a","statement",None).unwrap(),None);
        f.write(CATALOG,&vec![b'x';MAX_EVIDENCE_BLOB+1]);
        let head = f.commit();
        assert!(f.lookup(&head,"bridge","a","statement",None).is_err());
        // Index a real Git symlink entry portably (do not create a filesystem
        // symlink, which requires privileges on some Windows hosts).
        f.write("link-target.txt",b"literal-target");
        let link = f.git(&["hash-object","-w","link-target.txt"]);
        f.git(&["update-index","--add","--cacheinfo",&format!("120000,{link},{CATALOG}")]);
        f.git(&["commit","-qm","git symlink fixture"]);
        let head = f.git(&["rev-parse","HEAD"]);
        assert!(f.lookup(&head,"bridge","a","statement",None).is_err());
    }

    #[test]
    fn nonregular_shard_rejected_under_regular_catalog() {
        // With core.symlinks=false Git preserves an indexed symlink even
        // after its worktree file is rewritten. Start with a clean index.
        let f = Fixture::new();
        f.write("link-target.txt",b"literal-target");
        let link = f.git(&["hash-object","-w","link-target.txt"]);
        let head = f.routed(vec![route("bridge","topic-a",&["a"])],
                            vec![f.record("a","topic-a","bridge","Literal")]);
        assert!(f.lookup(&head,"bridge","a","statement",None).unwrap().is_some());
        f.git(&["update-index","--add","--cacheinfo",&format!("120000,{link},docs/knowledge/unit.json")]);
        f.git(&["commit","-qm","git symlink shard fixture"]);
        let head = f.git(&["rev-parse","HEAD"]);
        assert!(f.lookup(&head,"bridge","a","statement",None).is_err());
    }

    #[test]
    fn replace_refs_do_not_substitute_committed_literal() {
        let f = Fixture::new();
        let original = f.legacy(vec![f.record("a","topic-a","bridge","Original")]);
        let replacement = f.legacy(vec![f.record("a","topic-a","bridge","Replacement")]);
        f.git(&["replace",&original,&replacement]);
        let value = f.lookup(&original,"bridge","a","statement",None).unwrap().unwrap();
        assert_eq!(value["text"],"Original");
        assert_eq!(value["source_revision"],original);
        // Current worktree contains replacement bytes and is deliberately
        // observed as stale, not as the selected committed field.
        assert_eq!(value["status"],"stale");
    }
}
