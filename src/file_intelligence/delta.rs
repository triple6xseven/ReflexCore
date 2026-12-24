//! One explicit, metadata-only checkpoint per indexed scope. Delta never
//! opens a source path or treats a stored observation as live verification.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const MAX_FILES: usize = 20_000;
const MAX_DOCUMENT: usize = 4 * 1024 * 1024;
const LIMIT: &str = "Delta supports up to 20,000 files and 4 MiB of metadata per observation.";
const INVALID: &str = "The Delta checkpoint is invalid or unsupported. Preserve the index.";
const STALE: &str = "The selected snapshot or checkpoint changed. Refresh Delta.";
const ROOT: &str = "Delta requires the same identified root folder in both snapshots.";
const TABLE: &str = "CREATE TABLE file_delta_checkpoint(
    scope INTEGER PRIMARY KEY REFERENCES scope(id) ON DELETE CASCADE,
    document BLOB NOT NULL CHECK(length(document) BETWEEN 1 AND 4194304),
    digest BLOB NOT NULL CHECK(length(digest)=32))";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    scope: i64,
    generation: i64,
    action: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    baseline: Option<String>,
    name: Option<String>,
    batch: Option<BatchRequest>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchRequest {
    run: String,
    references: Vec<String>,
}

struct Effects {
    binding: String,
    files: BTreeMap<String, crate::batch::shelf::SavedOutput>,
}

impl BatchRequest {
    fn effects(
        &self,
        before: CheckpointHeader<'_>,
        after: ObservationHeader<'_>,
    ) -> Result<Effects> {
        let outputs = crate::batch::shelf::saved_outputs(&self.run, &self.references).ok_or(
            "The saved Batch list has expired or is invalid. Save verified outputs from a new run.",
        )?;
        self.effects_from_outputs(before, after, outputs)
    }

    // Separate validation of already-verified receipts from the Shelf lookup.
    // The production entry calls this only with saved_outputs above.
    fn effects_from_outputs(
        &self,
        before: CheckpointHeader<'_>,
        after: ObservationHeader<'_>,
        outputs: Vec<crate::batch::shelf::SavedOutput>,
    ) -> Result<Effects> {
        let mut files = BTreeMap::new();
        for output in outputs {
            if format!("{:016x}", output.directory.0) != after.volume
                || windows::hex_id(output.directory.1) != after.root_file
            {
                return Err(
                    "Select the Batch destination folder itself as the indexed scope.".into(),
                );
            }
            let observed = i64::try_from(output.observed)?;
            if before.observation.scanned_utc_ms > before.saved_utc_ms
                || before.saved_utc_ms >= observed
                || observed >= after.scanned_utc_ms
            {
                return Err("Save the checkpoint before converting, then refresh the output folder after Batch completes.".into());
            }
            if files.insert(output.name.clone(), output).is_some() {
                return Err("The saved Batch list contains duplicate output names.".into());
            }
        }
        // Bind the reply to this exact ordered list without returning any
        // capability or recording the run secret in the index.
        let mut digest = Sha256::new();
        digest.update(&self.run);
        for reference in &self.references {
            digest.update(b"\n");
            digest.update(reference);
        }
        Ok(Effects {
            binding: format!("{:x}", digest.finalize()),
            files,
        })
    }
}

impl Effects {
    fn matches(&self, path: &str, file: &Metadata) -> bool {
        let Some(output) = self.files.get(path) else {
            return false;
        };
        let converted = |ticks| i64::try_from(ticks).ok().and_then(windows::milliseconds);
        file.id.as_deref() == Some(windows::hex_id(output.file.1).as_str())
            && file.size == i64::try_from(output.bytes).ok()
            && file.created.is_some()
            && file.created == converted(output.created)
            && file.modified.is_some()
            && file.modified == converted(output.modified)
    }
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 60 && !name.chars().any(char::is_control)
}

fn identity(value: &str, len: usize) -> bool {
    value.len() == len
        && value.bytes().any(|b| b != b'0')
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Metadata {
    id: Option<String>,
    size: Option<i64>,
    created: Option<i64>,
    modified: Option<i64>,
    attributes: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    scope: i64,
    root: String,
    volume: String,
    root_file: String,
    generation: i64,
    scanned_utc_ms: i64,
    coverage: String,
    skipped: i64,
    files: BTreeMap<String, Metadata>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    version: u8,
    id: String,
    name: String,
    saved_utc_ms: i64,
    observation: Observation,
}

// A checkpoint's selection and batch evidence are independent of how its
// file rows are stored. Keep these borrowed views out of the v1 JSON wire
// format; a future bounded row store can supply the same verified metadata.
#[derive(Clone, Copy)]
struct ObservationHeader<'a> {
    scope: i64,
    root: &'a str,
    volume: &'a str,
    root_file: &'a str,
    generation: i64,
    scanned_utc_ms: i64,
    coverage: &'a str,
}

impl ObservationHeader<'_> {
    fn same_root(&self, scope: &Scope) -> bool {
        scope.root_volume.as_deref() == Some(self.volume)
            && scope.root_file.as_deref() == Some(self.root_file)
    }

    fn valid_selection(&self, scope: &Scope) -> bool {
        self.scope == scope.id && self.root == scope.root && self.generation <= scope.generation
    }
}

#[derive(Clone, Copy)]
struct CheckpointHeader<'a> {
    id: &'a str,
    name: &'a str,
    saved_utc_ms: i64,
    observation: ObservationHeader<'a>,
}

impl CheckpointHeader<'_> {
    fn descriptor(self) -> Json {
        json!({
            "id": self.id, "name": self.name, "generation": self.observation.generation,
            "scanned_utc_ms": self.observation.scanned_utc_ms, "coverage": self.observation.coverage
        })
    }
}

impl Observation {
    fn header(&self) -> ObservationHeader<'_> {
        ObservationHeader {
            scope: self.scope,
            root: &self.root,
            volume: &self.volume,
            root_file: &self.root_file,
            generation: self.generation,
            scanned_utc_ms: self.scanned_utc_ms,
            coverage: &self.coverage,
        }
    }
}

impl Checkpoint {
    fn header(&self) -> CheckpointHeader<'_> {
        CheckpointHeader {
            id: &self.id,
            name: &self.name,
            saved_utc_ms: self.saved_utc_ms,
            observation: self.observation.header(),
        }
    }
}

// Only compare needs the encoded byte count, not the document itself. Keep
// serializing after the cap so a later serialization error still precedes LIMIT.
#[derive(Default)]
struct DocumentBytes(usize);

impl Write for DocumentBytes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len()).min(MAX_DOCUMENT + 1);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn check_document_size<T: Serialize + ?Sized>(document: &T) -> Result<()> {
    let mut bytes = DocumentBytes::default();
    serde_json::to_writer(&mut bytes, document)?;
    if bytes.0 > MAX_DOCUMENT {
        return Err(LIMIT.into());
    }
    Ok(())
}

fn coverage(scope: &Scope) -> &'static str {
    if scope.coverage == "complete" && scope.skipped == 0 {
        "complete"
    } else {
        "partial"
    }
}

impl Observation {
    fn validate(&self) -> Result<()> {
        if self.files.len() > MAX_FILES
            || self.generation < 1
            || self.skipped < 0
            || !matches!(self.coverage.as_str(), "partial" | "complete")
            || (self.skipped > 0 && self.coverage == "complete")
            || !identity(&self.volume, 16)
            || !identity(&self.root_file, 32)
        {
            return Err(INVALID.into());
        }
        for (path, file) in &self.files {
            if path.encode_utf16().count() > 32768
                || path
                    .split('\\')
                    .any(|part| !local_files::index_name(part) || windows::excluded(part))
                || file.size.is_some_and(|s| s < 0)
                || file.id.as_ref().is_some_and(|id| !identity(id, 32))
                || file.attributes & (windows::UNSAFE_ATTRIBUTES | 0x10) != 0
            {
                return Err(INVALID.into());
            }
        }
        Ok(())
    }

    fn collect(db: &Connection, scope: &Scope) -> Result<Self> {
        if !(0..=MAX_FILES as i64).contains(&scope.files) {
            return Err(LIMIT.into());
        }
        let mut files = BTreeMap::new();
        let mut path_bytes = 0;
        let mut statement = db.prepare(&format!(
            "SELECT d.relative,e.name,e.file_id,e.size,e.created,e.modified,e.attributes
             {ENTRY_TABLES} WHERE e.scope=? AND e.is_directory=0 LIMIT ?"
        ))?;
        let mut rows = statement.query(params![scope.id, (MAX_FILES + 1) as i64])?;
        while let Some(row) = rows.next()? {
            let directory = row.get_ref(0)?.as_str()?;
            let name = row.get_ref(1)?.as_str()?;
            path_bytes += directory.len() + name.len() + 1;
            if files.len() == MAX_FILES || path_bytes > MAX_DOCUMENT {
                return Err(LIMIT.into());
            }
            let id = row.get_ref(2)?.as_str_or_null()?;
            if !local_files::index_name(name) || id.is_some_and(|s| s.len() != 32) {
                return Err(INVALID.into());
            }
            let path = if directory.is_empty() {
                name.to_owned()
            } else {
                format!("{directory}\\{name}")
            };
            let metadata = Metadata {
                id: id.map(str::to_owned),
                size: row.get(3)?,
                created: row.get(4)?,
                modified: row.get(5)?,
                attributes: row.get(6)?,
            };
            if files.insert(path, metadata).is_some() {
                return Err(INVALID.into());
            }
        }
        if files.len() as i64 != scope.files {
            return Err(INVALID.into());
        }
        let observation = Self {
            scope: scope.id,
            root: scope.root.clone(),
            volume: scope.root_volume.clone().ok_or(ROOT)?,
            root_file: scope.root_file.clone().ok_or(ROOT)?,
            generation: scope.generation,
            scanned_utc_ms: scope.scanned_utc_ms,
            coverage: coverage(scope).into(),
            skipped: scope.skipped,
            files,
        };
        observation.validate()?;
        Ok(observation)
    }
}

fn table_exists(db: &Connection) -> Result<bool> {
    let schema = db
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name='file_delta_checkpoint' COLLATE NOCASE",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    match schema {
        Some(sql) if sql == TABLE => Ok(true),
        None => Ok(false),
        _ => Err(INVALID.into()),
    }
}

fn load(db: &Connection, scope: &Scope) -> Result<Option<Checkpoint>> {
    if !table_exists(db)? {
        return Ok(None);
    }
    let mut statement =
        db.prepare("SELECT document,digest FROM file_delta_checkpoint WHERE scope=?")?;
    let mut rows = statement.query([scope.id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let bytes = row.get_ref(0)?.as_blob()?;
    if bytes.len() > MAX_DOCUMENT || &Sha256::digest(bytes)[..] != row.get_ref(1)?.as_blob()? {
        return Err(INVALID.into());
    }
    let record: Checkpoint = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let header = record.header();
    if record.version != 1
        || !valid_name(header.name)
        || !identity(header.id, 56)
        || !header.observation.valid_selection(scope)
    {
        return Err(INVALID.into());
    }
    record.observation.validate()?;
    Ok(Some(record))
}

fn save(db: &Connection, record: &Checkpoint) -> Result<()> {
    let bytes = serde_json::to_vec(record)?;
    if bytes.len() > MAX_DOCUMENT {
        return Err(LIMIT.into());
    }
    if !table_exists(db)? {
        db.execute_batch(TABLE)?;
    }
    let hash = Sha256::digest(&bytes);
    db.execute(
        "INSERT INTO file_delta_checkpoint(scope,document,digest) VALUES(?,?,?)
         ON CONFLICT(scope) DO UPDATE SET document=excluded.document,digest=excluded.digest",
        params![record.observation.scope, bytes, &hash[..]],
    )?;
    Ok(())
}

// File IDs are meaningful only within the validated volume. SQLite's
// observations say nothing about aliases outside the selected folder.
struct Object<'a> {
    path: &'a str,
    size: Option<i64>,
    shared: bool,
    inconsistent: bool,
}

struct Identities<'a> {
    objects: HashMap<&'a str, Object<'a>>,
    logical: Option<i64>,
    all_identified: bool,
}

impl<'a> Identities<'a> {
    fn new(observation: &'a Observation) -> Self {
        let mut objects = HashMap::new();
        let mut logical = Some(0_i64);
        let mut all_identified = true;
        for (path, file) in &observation.files {
            let Some(id) = file.id.as_deref() else {
                all_identified = false;
                logical = None;
                continue;
            };
            objects
                .entry(id)
                .and_modify(|object: &mut Object| {
                    object.shared = true;
                    if object.size != file.size {
                        object.inconsistent = true;
                        logical = None;
                    }
                })
                .or_insert_with(|| {
                    logical = logical.and_then(|total| total.checked_add(file.size?));
                    Object {
                        path,
                        size: file.size,
                        shared: false,
                        inconsistent: false,
                    }
                });
        }
        Self {
            objects,
            logical,
            all_identified,
        }
    }

    fn single(&self, file: &Metadata, other: &Self) -> bool {
        // An unidentified row on either side can hide another name for this
        // object. Complete directory enumeration alone is not identity proof.
        if !self.all_identified || !other.all_identified {
            return false;
        }
        file.id.as_deref().is_some_and(|id| {
            self.objects.get(id).is_some_and(|object| !object.shared)
                && !other.objects.contains_key(id)
        })
    }

    fn consistent(&self, file: &Metadata) -> bool {
        file.id
            .as_deref()
            .and_then(|id| self.objects.get(id))
            .is_some_and(|object| !object.inconsistent)
    }
}

fn growth(old: &Identities, new: &Identities) -> Vec<Json> {
    let mut directories = HashMap::<&str, i64>::new();
    for (side, other, sign) in [(old, new, -1), (new, old, 1)] {
        for (id, object) in &side.objects {
            if object.shared || other.objects.get(id).is_some_and(|peer| peer.shared) {
                continue;
            }
            if let Some(size) = object.size {
                let directory = object
                    .path
                    .rsplit_once('\\')
                    .map_or(".", |(parent, _)| parent);
                *directories.entry(directory).or_default() += sign * size;
            }
        }
    }
    let mut ranked = directories
        .into_iter()
        .filter(|(_, bytes)| *bytes > 0)
        .collect::<Vec<_>>();
    ranked.sort_unstable_by_key(|&(path, size)| (std::cmp::Reverse(size), path));
    ranked
        .into_iter()
        .take(20)
        .map(|(directory, bytes)| json!({ "directory":directory, "bytes":bytes }))
        .collect()
}

fn compare(before: &Observation, after: &Observation, effects: Option<&Effects>) -> Result<Json> {
    let old = Identities::new(before);
    let new = Identities::new(after);
    let complete = before.coverage == "complete" && after.coverage == "complete";
    let net = old
        .logical
        .zip(new.logical)
        .filter(|_| complete)
        .map(|(old, new)| new - old);
    let directories = if net.is_some() {
        growth(&old, &new)
    } else {
        Vec::new()
    };
    // Reserve room for the Windows root label, summary and descriptor.
    // Cap the detail prefix without cutting off the aggregate calculation.
    let mut detail_budget =
        (MAX_PREVIEW_BYTES - 256 * 1024).saturating_sub(serde_json::to_vec(&directories)?.len());
    let mut rows = Vec::new();
    let mut matched = Vec::new();
    let mut counts = BTreeMap::from([
        ("added", 0),
        ("missing", 0),
        ("metadata", 0),
        ("replaced", 0),
        ("uncertain", 0),
        ("unchanged", 0usize),
    ]);
    let paths = before
        .files
        .keys()
        .chain(after.files.keys())
        .collect::<BTreeSet<_>>();
    for path in &paths {
        let a = before.files.get(*path);
        let b = after.files.get(*path);
        // No link-count witness in this backend. An ID seen under another
        // name is insufficient to distinguish a move from alias changes.
        let kind = match (a, b) {
            (Some(x), Some(y)) if old.consistent(x) && new.consistent(y) => {
                if x.id != y.id {
                    "replaced"
                } else if x != y {
                    "metadata"
                } else {
                    "unchanged"
                }
            }
            (Some(x), None) if complete && old.single(x, &new) => "missing",
            (None, Some(y)) if complete && new.single(y, &old) => "added",
            _ => "uncertain",
        };
        *counts.entry(kind).or_default() += 1;
        // The ordinary comparison already excludes partial coverage,
        // replacements and ambiguous identities. Match across the full
        // observation even if this path is outside the visible detail page.
        if kind == "added"
            && effects.is_some_and(|batch| b.is_some_and(|file| batch.matches(path, file)))
        {
            matched.push(*path);
        }
        if kind != "unchanged" && rows.len() < MAX_PAGE as usize && detail_budget > 0 {
            let row = json!({"kind":kind,"path":path,"before":a.and_then(|m| m.size),"after":b.and_then(|m| m.size)});
            let size = serde_json::to_vec(&row)?.len() + 1;
            if size <= detail_budget {
                rows.push(row);
            }
            detail_budget = detail_budget.saturating_sub(size);
        }
    }
    let mut report = json!(counts);
    report["total"] = json!(paths.len() - counts["unchanged"]);
    report["net_bytes"] = json!(net);
    report["rows"] = Json::Array(rows);
    report["growth"] = Json::Array(directories);
    if let Some(batch) = effects {
        report["batch"] = json!({
            "binding": batch.binding,
            "saved": batch.files.len(),
            "matched": matched,
            "unmatched": batch.files.len() - matched.len(),
            "unattributed": paths.len() - counts["unchanged"] - matched.len()
        });
    }
    Ok(report)
}

impl Request {
    fn writes(&self) -> bool {
        matches!(self.action.as_str(), "save" | "forget")
    }

    fn validate(&self) -> Result<()> {
        let valid = match self.action.as_str() {
            "status" => self.name.is_none() && self.baseline.is_none(),
            "save" => self.name.as_deref().is_some_and(valid_name),
            "compare" | "compare_batch" | "forget" => {
                self.name.is_none() && self.baseline.is_some()
            }
            _ => false,
        };
        if !valid
            || (self.action == "compare_batch") != self.batch.is_some()
            || self.scope <= 0
            || self.generation <= 0
            || self.baseline.as_deref().is_some_and(|id| !identity(id, 56))
        {
            return Err("Choose a current folder and a checkpoint name of 1–60 characters.".into());
        }
        Ok(())
    }

    fn selected(&self, db: &Connection) -> Result<Scope> {
        let scope = load_scope(db, self.scope)?;
        if scope.generation != self.generation {
            return Err(STALE.into());
        }
        Ok(scope)
    }

    fn execute(&self, db: &mut Connection, deadline: Instant) -> Result<String> {
        let tx = if self.writes() {
            db.transaction_with_behavior(TransactionBehavior::Immediate)?
        } else {
            db.transaction()?
        };
        let scope = self.selected(&tx)?;
        let mut baseline = load(&tx, &scope)?;
        if self.action != "status"
            && self.baseline.as_deref() != baseline.as_ref().map(|b| b.header().id)
        {
            return Err(STALE.into());
        }
        if matches!(self.action.as_str(), "save" | "compare" | "compare_batch") {
            if let Some(record) = &baseline {
                if !record.header().observation.same_root(&scope) {
                    return Err(ROOT.into());
                }
            }
        }
        let mut report = Json::Null;
        match self.action.as_str() {
            "save" => {
                let record = Checkpoint {
                    version: 1,
                    id: crate::task_integrity::run_id(),
                    name: self.name.clone().ok_or(INVALID)?,
                    saved_utc_ms: SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64,
                    observation: Observation::collect(&tx, &scope)?,
                };
                save(&tx, &record)?;
                baseline = load(&tx, &scope)?;
                if baseline.as_ref().map(|b| &b.id) != Some(&record.id) {
                    return Err(INVALID.into());
                }
            }
            "compare" | "compare_batch" => {
                let checkpoint = baseline.as_ref().ok_or(STALE)?;
                let prior = &checkpoint.observation;
                if scope.generation <= checkpoint.header().observation.generation {
                    return Err("Refresh this scope to compare a newer observation.".into());
                }
                let current = Observation::collect(&tx, &scope)?;
                check_document_size(&current)?;
                let effects = self
                    .batch
                    .as_ref()
                    .map(|request| request.effects(checkpoint.header(), current.header()))
                    .transpose()?;
                report = compare(prior, &current, effects.as_ref())?;
            }
            "forget" => {
                if tx.execute(
                    "DELETE FROM file_delta_checkpoint WHERE scope=?",
                    [scope.id],
                )? != 1
                    || load(&tx, &scope)?.is_some()
                {
                    return Err(STALE.into());
                }
                baseline = None;
            }
            "status" => {}
            _ => return Err(INVALID.into()),
        }
        let descriptor = baseline.as_ref().map(|record| record.header().descriptor());
        let response = json!({
            "scope":scope.id,"generation":scope.generation,"root":scope.root,
            "scanned_utc_ms":scope.scanned_utc_ms,"coverage":coverage(&scope),
            "baseline":descriptor, "report":report
        })
        .to_string();
        if response.len() > MAX_PREVIEW_BYTES || Instant::now() >= deadline {
            return Err("Delta exceeded its response or time limit.".into());
        }
        tx.commit()?;
        Ok(response)
    }
}

pub(super) fn run(input: &[u8]) -> Result<()> {
    let request: Request = decode(input)?;
    request.validate()?;
    let mut index = store::Index::existing()?.ok_or("Index a folder before using Delta.")?;
    if request.writes() {
        request.selected(&index.db)?;
        index = index.into_writer()?;
        store::enable_writer(&index.db)?;
    }
    let deadline = Instant::now() + PREVIEW_TIMEOUT;
    let output = store::interruptible(
        &mut index.db,
        move || Instant::now() >= deadline,
        |db| request.execute(db, deadline),
    )?;
    drop(index);
    println!("{output}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observation(entries: &[(&str, u8, i64)]) -> Observation {
        Observation {
            scope: 1,
            root: r"C:\Fixture".into(),
            volume: "a".repeat(16),
            root_file: "b".repeat(32),
            generation: 1,
            scanned_utc_ms: 10,
            coverage: "complete".into(),
            skipped: 0,
            files: entries
                .iter()
                .map(|&(path, id, size)| {
                    (
                        path.into(),
                        Metadata {
                            id: (id != 0).then(|| format!("{id:032x}")),
                            size: Some(size),
                            created: Some(50),
                            modified: Some(100),
                            attributes: 32,
                        },
                    )
                })
                .collect(),
        }
    }

    #[test]
    fn counting_document_matches_encoded_limit_and_escaping() -> Result<()> {
        for length in [MAX_DOCUMENT - 3, MAX_DOCUMENT - 2, MAX_DOCUMENT - 1] {
            let value = "x".repeat(length);
            let encoded = serde_json::to_vec(&value)?;
            assert_eq!(encoded.len(), length + 2); // JSON quotes count too.
            let result = check_document_size(&value);
            if encoded.len() > MAX_DOCUMENT {
                assert_eq!(result.unwrap_err().to_string(), LIMIT);
            } else {
                result?;
            }
        }
        for value in ["\\\"\n.é🦀".repeat(10), "\\\"\n.é🦀".repeat(400_000)] {
            let encoded = serde_json::to_vec(&value)?;
            let mut count = DocumentBytes::default();
            serde_json::to_writer(&mut count, &value)?;
            assert_eq!(count.0, encoded.len().min(MAX_DOCUMENT + 1));
            assert_eq!(check_document_size(&value).is_ok(), encoded.len() <= MAX_DOCUMENT);
        }
        let mut count = DocumentBytes(MAX_DOCUMENT);
        assert_eq!(count.write(b"a")?, 1);
        assert_eq!(count.write(b"more")?, 4);
        assert_eq!(count.write(b"")?, 0);
        assert_eq!(count.0, MAX_DOCUMENT + 1);
        Ok(())
    }

    #[test]
    fn counting_document_matches_real_observation_encoding() -> Result<()> {
        for (files, padding) in [(1_000, 12), (10_000, 12), (20_000, 12), (20_000, 120)] {
            let mut record = observation(&[]);
            for i in 0..files {
                record.files.insert(
                    format!("directory\\каталог\\{i:08}-{}.txt", "x".repeat(padding)),
                    Metadata {
                        id: Some(format!("{:032x}", i + 1)),
                        size: Some(50 + i as i64),
                        created: Some(1_730_000_000_000),
                        modified: Some(1_730_000_000_500),
                        attributes: 32,
                    },
                );
            }
            record.validate()?;
            let encoded = serde_json::to_vec(&record)?;
            let mut count = DocumentBytes::default();
            serde_json::to_writer(&mut count, &record)?;
            assert_eq!(count.0, encoded.len().min(MAX_DOCUMENT + 1));
            assert_eq!(check_document_size(&record).is_ok(), encoded.len() <= MAX_DOCUMENT);
            if files == 20_000 && padding == 12 {
                // Keep all individual names valid while reaching the actual JSON cap.
                let extra = MAX_DOCUMENT - 1 - encoded.len();
                let per_path = extra / files;
                let remainder = extra % files;
                record.files = record.files.into_iter().enumerate().map(|(i, (path, metadata))| {
                    let padding = per_path + usize::from(i < remainder);
                    (path + &"x".repeat(padding), metadata)
                }).collect();
                for expected in [MAX_DOCUMENT - 1, MAX_DOCUMENT, MAX_DOCUMENT + 1] {
                    record.validate()?;
                    assert_eq!(serde_json::to_vec(&record)?.len(), expected);
                    assert_eq!(check_document_size(&record).is_ok(), expected <= MAX_DOCUMENT);
                    if expected != MAX_DOCUMENT + 1 {
                        let (path, metadata) = record.files.pop_last().unwrap();
                        assert!(record.files.insert(path + "x", metadata).is_none());
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn counting_document_preserves_late_serialization_error() {
        // A non-string map key is rejected after the oversized first element.
        let value = ("x".repeat(MAX_DOCUMENT), BTreeMap::from([(vec![1_u8], 0_u8)]));
        let expected = serde_json::to_vec(&value).unwrap_err();
        let actual = check_document_size(&value).unwrap_err();
        assert_eq!(actual.to_string(), expected.to_string());
        assert!(actual.downcast_ref::<serde_json::Error>().is_some());
    }

    #[test]
    fn exact_names_and_identities_are_separate_evidence() -> Result<()> {
        let old = observation(&[
            ("a", 1, 100),
            ("changed", 2, 4),
            ("gone", 3, 6),
            ("keep", 4, 10),
            ("same", 5, 40),
        ]);
        let new = observation(&[
            ("b", 1, 100),
            ("changed", 2, 8),
            ("keep", 4, 10),
            ("same", 6, 40),
            (r"work\new", 7, 11),
        ]);
        let result = compare(&old, &new, None)?;
        for kind in ["added", "missing", "metadata", "unchanged", "replaced"] {
            assert_eq!(result[kind], 1);
        }
        assert_eq!(result["uncertain"], 2);
        assert_eq!(result["total"], 6);
        assert_eq!(result["net_bytes"], 9);
        assert_eq!(result["growth"], json!([{"directory":"work","bytes":11}]));
        Ok(())
    }

    #[test]
    fn shared_file_identity_is_counted_once_and_partial_coverage_has_no_net() -> Result<()> {
        let old = observation(&[("keep", 1, 100), ("missing", 2, 8)]);
        let mut new = observation(&[("keep", 1, 100), (r"nested\other", 1, 100), ("new", 3, 20)]);
        let diff = compare(&old, &new, None)?;
        assert_eq!(diff["net_bytes"], 12);
        assert_eq!(diff["unchanged"], 1);
        assert_eq!(diff["uncertain"], 1);
        assert_eq!(diff["growth"], json!([{"directory":".","bytes":12}]));
        new.coverage = "partial".into();
        let partial = compare(&old, &new, None)?;
        assert_eq!(partial["uncertain"], 3);
        assert_eq!(partial["missing"], 0);
        assert!(partial["net_bytes"].is_null());
        assert_eq!(partial["growth"], json!([]));
        for unknown in [
            observation(&[("a", 0, 10)]),
            observation(&[("a", 1, 10), ("b", 1, 11)]),
        ] {
            let result = compare(&old, &unknown, None)?;
            assert!(result["net_bytes"].is_null());
            assert_eq!(result["growth"], json!([]));
        }
        Ok(())
    }

    #[test]
    fn unidentified_aliases_cannot_prove_addition_removal_or_batch_attribution() -> Result<()> {
        let known = observation(&[("new", 1, 8), ("keep", 2, 20)]);
        let unknown = observation(&[("old", 0, 8), ("keep", 2, 24)]);
        let mut id = [0; 16];
        id[15] = 1;
        let output = crate::batch::shelf::SavedOutput {
            name: "new".into(),
            directory: (1, [1; 16]),
            file: (1, id),
            created: 116_444_736_000_500_000,
            modified: 116_444_736_001_000_000,
            bytes: 8,
            observed: 1,
        };
        let batch = Effects {
            binding: "fixture".into(),
            files: BTreeMap::from([(output.name.clone(), output)]),
        };
        // Same name, physical identity, byte count and dates as the receipt.
        assert!(batch.matches("new", &known.files["new"]));
        for (before, after) in [(&unknown, &known), (&known, &unknown)] {
            let diff = compare(before, after, Some(&batch))?;
            assert_eq!(diff["added"], 0);
            assert_eq!(diff["missing"], 0);
            assert_eq!(diff["uncertain"], 2);
            assert_eq!(diff["metadata"], 1); // The same-path proof still holds.
            assert_eq!(diff["batch"]["matched"], json!([]));
        }
        let empty = observation(&[]);
        let unverified_alias = observation(&[("new", 1, 8), ("alias", 0, 8)]);
        for (before, after) in [(&empty, &unverified_alias), (&unverified_alias, &empty)] {
            let diff = compare(before, after, Some(&batch))?;
            assert_eq!(diff["uncertain"], 2);
            assert_eq!(diff["batch"]["unmatched"], 1);
        }
        let verified = compare(&empty, &known, Some(&batch))?;
        assert_eq!(verified["added"], 2);
        assert_eq!(verified["batch"]["matched"], json!(["new"]));
        // Size evidence is independent from identity evidence.
        let mut no_size = observation(&[("other", 3, 10)]);
        no_size.files.get_mut("other").unwrap().size = None;
        let diff = compare(&no_size, &known, Some(&batch))?;
        assert_eq!(diff["missing"], 1);
        assert_eq!(diff["added"], 2);
        assert_eq!(diff["batch"]["matched"], json!(["new"]));
        assert!(diff["net_bytes"].is_null());
        Ok(())
    }

    #[test]
    fn checkpoint_is_additive_integrity_checked_and_scope_owned() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.execute_batch(
            "CREATE TABLE scope(id INTEGER PRIMARY KEY); INSERT INTO scope VALUES(1);",
        )?;
        let scope = db.query_row(
            r"SELECT 1,'C:\Fixture',1,1,1,0,'complete',10,1,5,NULL,NULL,NULL",
            [],
            scope_row,
        )?;
        let mut record = Checkpoint {
            version: 1,
            id: crate::task_integrity::run_id(),
            name: "Before build".into(),
            saved_utc_ms: 11,
            observation: observation(&[("a", 1, 5)]),
        };
        assert!(load(&db, &scope)?.is_none() && !table_exists(&db)?);
        save(&db, &record)?;
        assert_eq!(load(&db, &scope)?.unwrap().id, record.id);
        let previous = record.id.clone();
        record.id = crate::task_integrity::run_id();
        {
            let tx = db.transaction()?;
            save(&tx, &record)?;
            assert_eq!(load(&tx, &scope)?.unwrap().id, record.id);
            // Drop the replacement before commit.
        }
        assert_eq!(load(&db, &scope)?.unwrap().id, previous);
        db.execute("UPDATE file_delta_checkpoint SET digest=zeroblob(32)", [])?;
        assert!(load(&db, &scope).is_err());
        db.execute("DELETE FROM scope WHERE id=1", [])?;
        assert!(load(&db, &scope)?.is_none());
        Ok(())
    }
    // Synthetic action-level fixture: use the native v1 scope/directory/entry
    // shape, but never discover or open the operator's index.
    fn action_fixture() -> Result<Connection> {
        let db = Connection::open_in_memory()?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.execute_batch(
            r"CREATE TABLE scope(
                id INTEGER PRIMARY KEY AUTOINCREMENT, root TEXT NOT NULL UNIQUE,
                root_volume TEXT, root_file TEXT, generation INTEGER NOT NULL,
                files INTEGER NOT NULL, dirs INTEGER NOT NULL, skipped INTEGER NOT NULL,
                coverage TEXT NOT NULL CHECK(coverage IN ('complete','partial')),
                scanned_ms INTEGER NOT NULL, elapsed_ms INTEGER NOT NULL,
                logical INTEGER NOT NULL, previous_logical INTEGER);
             CREATE TABLE directory(
                id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
                relative TEXT NOT NULL, path_key TEXT NOT NULL,
                logical INTEGER NOT NULL DEFAULT 0, files INTEGER NOT NULL DEFAULT 0);
             CREATE INDEX directory_scope ON directory(scope);
             CREATE TABLE entry(
                id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
                parent INTEGER NOT NULL REFERENCES directory(id) ON DELETE CASCADE,
                name TEXT NOT NULL, name_key TEXT NOT NULL, extension TEXT NOT NULL,
                is_directory INTEGER NOT NULL, size INTEGER, created INTEGER, modified INTEGER,
                attributes INTEGER NOT NULL, file_id TEXT);
             CREATE INDEX entry_name ON entry(scope,name_key);
             CREATE INDEX entry_size ON entry(scope,size DESC);
             INSERT INTO scope(id,root,root_volume,root_file,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES
                (1,'C:\Decoy','aaaaaaaaaaaaaaaa','aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',1,2,1,0,'complete',100,1,30),
                (7,'C:\Target','bbbbbbbbbbbbbbbb','bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',1,2,1,0,'complete',100,1,30);
             INSERT INTO directory(id,scope,relative,path_key) VALUES (10,1,'','ROOT'),(70,7,'','ROOT');"
        )?;
        for (scope, parent) in [(1_i64, 10_i64), (7, 70)] {
            for (name, id, size) in [("keep", 1, 10), ("gone", 2, 20)] {
                db.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,created,modified,attributes,file_id) VALUES(?,?,?,?,'',0,?,100,100,32,?)",params![scope,parent,name,name,size,format!("{id:032x}")])?;
            }
        }
        // Both directions of cross-scope parent references must be excluded by ENTRY_TABLES.
        db.execute_batch("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes,file_id) VALUES (7,10,'decoy','DECOY','',0,999,32,NULL),(1,70,'decoy','DECOY','',0,999,32,NULL);")?;
        Ok(db)
    }

    fn action(db: &mut Connection, value: Json, deadline: Instant) -> Result<Json> {
        let request: Request = decode(&serde_json::to_vec(&value)?)?;
        request.validate()?;
        Ok(serde_json::from_str(&request.execute(db, deadline)?)?)
    }

    fn action_request(
        scope: i64,
        generation: i64,
        action: &str,
        baseline: Option<&str>,
        name: Option<&str>,
    ) -> Json {
        json!({"scope":scope,"generation":generation,"action":action,"baseline":baseline,"name":name})
    }

    fn checkpoint_bytes(db: &Connection, scope: i64) -> Result<(Vec<u8>, Vec<u8>)> {
        Ok(db.query_row(
            "SELECT document,digest FROM file_delta_checkpoint WHERE scope=?",
            [scope],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    #[test]
    fn native_actions_preserve_v1_wire_and_scope_isolation() -> Result<()> {
        let mut db = action_fixture()?;
        let deadline = || Instant::now() + Duration::from_secs(12);
        let absent = action(
            &mut db,
            action_request(7, 1, "status", None, None),
            deadline(),
        )?;
        assert!(absent["baseline"].is_null() && !table_exists(&db)?);
        let decoy = action(
            &mut db,
            action_request(1, 1, "save", None, Some("decoy")),
            deadline(),
        )?;
        let decoy_bytes = checkpoint_bytes(&db, 1)?;
        let saved = action(
            &mut db,
            action_request(7, 1, "save", None, Some("before")),
            deadline(),
        )?;
        let id = saved["baseline"]["id"].as_str().ok_or(INVALID)?.to_owned();
        let before = checkpoint_bytes(&db, 7)?;
        assert_eq!(Sha256::digest(&before.0)[..], before.1);
        let record: Checkpoint = serde_json::from_slice(&before.0)?;
        assert_eq!(record.version, 1);
        assert_eq!(record.observation.scope, 7);
        assert_eq!(serde_json::to_vec(&record)?, before.0);
        assert_eq!(record.observation.files.len(), 2);
        assert!(!record.observation.files.contains_key("decoy"));
        assert_eq!(
            saved["baseline"],
            json!({"id":id,"name":"before","generation":1,"scanned_utc_ms":100,"coverage":"complete"})
        );
        let scope = load_scope(&db, 7)?;
        let status = action(
            &mut db,
            action_request(7, 1, "status", None, None),
            deadline(),
        )?;
        assert_eq!(status, saved);
        assert_eq!(checkpoint_bytes(&db, 7)?, before);
        assert!(action(
            &mut db,
            action_request(7, 1, "compare", Some(&id), None),
            deadline()
        )
        .is_err());
        // Actual native request guard validates baseline before a replacement.
        assert_eq!(
            action(
                &mut db,
                action_request(
                    7,
                    1,
                    "save",
                    decoy["baseline"]["id"].as_str(),
                    Some("wrong")
                ),
                deadline()
            )
            .unwrap_err()
            .to_string(),
            STALE
        );
        // The expired write stages a replacement but must roll it back.
        assert!(action(
            &mut db,
            action_request(7, 1, "save", Some(&id), Some("expired")),
            Instant::now()
        )
        .is_err());
        assert_eq!(checkpoint_bytes(&db, 7)?, before);
        assert!(db.is_autocommit());
        db.execute_batch("UPDATE entry SET size=11 WHERE scope=7 AND parent=70 AND name='keep'; UPDATE entry SET name='new',name_key='NEW',file_id='00000000000000000000000000000003',size=22 WHERE scope=7 AND parent=70 AND name='gone'; UPDATE scope SET generation=2,scanned_ms=200 WHERE id=7;")?;
        assert_eq!(
            action(
                &mut db,
                action_request(7, 1, "status", None, None),
                deadline()
            )
            .unwrap_err()
            .to_string(),
            STALE
        );
        let current = Observation::collect(&db, &load_scope(&db, 7)?)?;
        let report = action(
            &mut db,
            action_request(7, 2, "compare", Some(&id), None),
            deadline(),
        )?;
        assert_eq!(
            report["report"],
            compare(&record.observation, &current, None)?
        );
        assert_eq!(report["report"]["added"], 1);
        assert_eq!(report["report"]["missing"], 1);
        assert_eq!(report["report"]["metadata"], 1);
        assert_eq!(report["report"]["net_bytes"], 3);
        // A replaced physical root does not revoke the ability to inspect/forget
        // the explicitly chosen historical checkpoint, but prevents comparison or save.
        db.execute(
            "UPDATE scope SET root_file='cccccccccccccccccccccccccccccccc' WHERE id=7",
            [],
        )?;
        assert_eq!(
            action(
                &mut db,
                action_request(7, 2, "compare", Some(&id), None),
                deadline()
            )
            .unwrap_err()
            .to_string(),
            ROOT
        );
        assert_eq!(
            action(
                &mut db,
                action_request(7, 2, "save", Some(&id), Some("wrong root")),
                deadline()
            )
            .unwrap_err()
            .to_string(),
            ROOT
        );
        assert_eq!(
            action(
                &mut db,
                action_request(7, 2, "status", None, None),
                deadline()
            )?["baseline"],
            saved["baseline"]
        );
        assert!(action(
            &mut db,
            action_request(7, 2, "forget", Some(&id), None),
            Instant::now()
        )
        .is_err());
        assert_eq!(checkpoint_bytes(&db, 7)?, before);
        let forgotten = action(
            &mut db,
            action_request(7, 2, "forget", Some(&id), None),
            deadline(),
        )?;
        assert!(forgotten["baseline"].is_null());
        assert!(load(&db, &scope)?.is_none());
        assert_eq!(checkpoint_bytes(&db, 1)?, decoy_bytes);
        Ok(())
    }

    #[test]
    fn native_actions_preserve_unknown_checkpoint_and_existing_limit() -> Result<()> {
        let mut db = action_fixture()?;
        let deadline = || Instant::now() + Duration::from_secs(12);
        let saved = action(
            &mut db,
            action_request(7, 1, "save", None, Some("before")),
            deadline(),
        )?;
        let id = saved["baseline"]["id"].as_str().ok_or(INVALID)?.to_owned();
        let old = checkpoint_bytes(&db, 7)?;
        // Simulate an unsupported future format with a correct outer digest; it
        // must never be treated as absence or silently overwritten.
        let marker = serde_json::to_vec(&json!({"version":7,"id":id}))?;
        db.execute(
            "UPDATE file_delta_checkpoint SET document=?,digest=? WHERE scope=7",
            params![&marker, &Sha256::digest(&marker)[..]],
        )?;
        let foreign = checkpoint_bytes(&db, 7)?;
        for request in [
            action_request(7, 1, "status", None, None),
            action_request(7, 1, "save", None, Some("overwrite")),
            action_request(7, 1, "forget", Some(&id), None),
        ] {
            assert_eq!(
                action(&mut db, request, deadline())
                    .unwrap_err()
                    .to_string(),
                INVALID
            );
            assert_eq!(checkpoint_bytes(&db, 7)?, foreign);
        }
        db.execute(
            "UPDATE file_delta_checkpoint SET document=?,digest=? WHERE scope=7",
            params![old.0, old.1],
        )?;
        // A semantically valid v1 document with a re-hashed but foreign
        // scope ID is not a valid selected checkpoint.
        let mut wrong_scope: Checkpoint = serde_json::from_slice(&checkpoint_bytes(&db, 7)?.0)?;
        wrong_scope.observation.scope = 1;
        let bytes = serde_json::to_vec(&wrong_scope)?;
        db.execute(
            "UPDATE file_delta_checkpoint SET document=?,digest=? WHERE scope=7",
            params![&bytes, &Sha256::digest(&bytes)[..]],
        )?;
        assert_eq!(
            action(
                &mut db,
                action_request(7, 1, "status", None, None),
                deadline()
            )
            .unwrap_err()
            .to_string(),
            INVALID
        );
        db.execute(
            "UPDATE file_delta_checkpoint SET document=?,digest=? WHERE scope=7",
            params![old.0, old.1],
        )?;
        // Real oversized source, not a forged count. Existing v1 limit remains
        // unchanged until the streaming packed reader/writer is ready.
        db.execute_batch("DELETE FROM entry WHERE scope=7; WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<20001) INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes,file_id) SELECT 7,70,printf('f%05d',i),printf('F%05d',i),'',0,1,32,printf('%032x',i) FROM n; UPDATE scope SET files=20001,generation=2 WHERE id=7;")?;
        let before = checkpoint_bytes(&db, 7)?;
        assert_eq!(
            action(
                &mut db,
                action_request(7, 2, "compare", Some(&id), None),
                deadline()
            )
            .unwrap_err()
            .to_string(),
            LIMIT
        );
        assert_eq!(
            action(
                &mut db,
                action_request(7, 2, "save", Some(&id), Some("too large")),
                deadline()
            )
            .unwrap_err()
            .to_string(),
            LIMIT
        );
        assert_eq!(checkpoint_bytes(&db, 7)?, before);
        assert_eq!(
            action(
                &mut db,
                action_request(7, 2, "status", None, None),
                deadline()
            )?["baseline"],
            saved["baseline"]
        );
        Ok(())
    }

    #[test]
    fn format_neutral_headers_preserve_batch_receipt_authority() -> Result<()> {
        let before = Checkpoint {
            version: 1,
            id: "a".repeat(56),
            name: "Before".into(),
            saved_utc_ms: 110,
            observation: observation(&[]),
        };
        let mut after = observation(&[]);
        after.scanned_utc_ms = 200;
        after.volume = "0000000000000001".into();
        after.root_file = "bb".repeat(16);
        let request = BatchRequest {
            run: "fixture-run".into(),
            references: vec!["ref-A".into(), "ref-B".into()],
        };
        let output = |name: &str, observed: u64, volume: u64| crate::batch::shelf::SavedOutput {
            name: name.into(),
            directory: (volume, [0xbb; 16]),
            file: (volume, [1; 16]),
            created: 116_444_736_000_500_000,
            modified: 116_444_736_001_000_000,
            bytes: 8,
            observed,
        };
        let effects = request.effects_from_outputs(
            before.header(),
            after.header(),
            vec![output("new", 150, 1)],
        )?;
        assert_eq!(
            effects.binding,
            format!("{:x}", Sha256::digest(b"fixture-run\nref-A\nref-B"))
        );
        let file = Metadata {
            id: Some("01".repeat(16)),
            size: Some(8),
            created: Some(50),
            modified: Some(100),
            attributes: 32,
        };
        assert!(effects.matches("new", &file));
        assert!(!effects.matches("other", &file));
        assert!(request
            .effects_from_outputs(before.header(), after.header(), vec![output("new", 110, 1)])
            .is_err());
        assert!(request
            .effects_from_outputs(before.header(), after.header(), vec![output("new", 200, 1)])
            .is_err());
        assert!(request
            .effects_from_outputs(before.header(), after.header(), vec![output("new", 150, 2)])
            .is_err());
        assert!(request
            .effects_from_outputs(
                before.header(),
                after.header(),
                vec![output("new", 150, 1), output("new", 151, 1)]
            )
            .is_err());
        Ok(())
    }
}
