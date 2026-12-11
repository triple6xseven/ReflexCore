use crate::{
    source,
    store::{parse_file_id, Snapshot},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::Path;

const MAX_FILES: usize = 16;
const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_TERMS: usize = 8;
const MAX_TERM_BYTES: usize = 48;
const FILETIME_UNIX_MS: i64 = 11_644_473_600_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    scope: i64,
    generation: i64,
    ids: Vec<i64>,
    terms: Vec<String>,
    modified_since_utc_ms: Option<i64>,
}

#[derive(Serialize)]
pub(crate) struct Receipt {
    scope: i64,
    generation: i64,
    files: Vec<Hit>,
    skipped_before_date: usize,
}

#[derive(Serialize)]
struct Hit {
    id: i64,
    sha256: String,
    terms: Vec<Frequency>,
    matched: bool,
}

#[derive(Serialize)]
struct Frequency {
    term: String,
    count: u32,
}

fn refusal(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

fn normalize_terms(terms: &[String]) -> io::Result<BTreeMap<String, u32>> {
    if !(1..=MAX_TERMS).contains(&terms.len()) {
        return Err(refusal("Select one to eight content keywords"));
    }
    let mut counts = BTreeMap::new();
    for term in terms {
        if term.is_empty()
            || term.len() > MAX_TERM_BYTES
            || !term.chars().all(char::is_alphanumeric)
        {
            return Err(refusal("Keywords must be short whole words"));
        }
        if counts.insert(term.to_lowercase(), 0).is_some() {
            return Err(refusal("Select distinct content keywords"));
        }
    }
    Ok(counts)
}

fn summarize(bytes: &[u8], mut counts: BTreeMap<String, u32>, id: i64) -> io::Result<Hit> {
    let text = std::str::from_utf8(bytes).map_err(|_| refusal("Expected UTF-8 text"))?;
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    {
        return Err(refusal("Text contains unsupported control characters"));
    }
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if !word.is_empty() && word.len() <= MAX_TERM_BYTES {
            if let Some(count) = counts.get_mut(&word.to_lowercase()) {
                *count += 1;
            }
        }
    }
    Ok(Hit {
        id,
        sha256: format!("{:x}", Sha256::digest(bytes)),
        matched: counts.values().all(|&count| count > 0),
        terms: counts
            .into_iter()
            .filter(|&(_, count)| count > 0)
            .map(|(term, count)| Frequency { term, count })
            .collect(),
    })
}

pub(crate) fn run(snapshot: &Snapshot, request: Request) -> io::Result<Receipt> {
    if request.scope != snapshot.scope() || request.generation != snapshot.generation() {
        return Err(refusal(
            "Content request does not match the snapshot generation",
        ));
    }
    let ids: BTreeSet<_> = request.ids.iter().copied().collect();
    if !(1..=MAX_FILES).contains(&ids.len())
        || ids.len() != request.ids.len()
        || ids.iter().any(|&id| id <= 0)
    {
        return Err(refusal("Select one to sixteen distinct indexed files"));
    }
    let terms = normalize_terms(&request.terms)?;
    let mut ordinals = BTreeMap::new();
    for ordinal in 0..snapshot.len() {
        let id = snapshot.metadata(ordinal).id();
        if ids.contains(&id) && ordinals.insert(id, ordinal).is_some() {
            return Err(refusal("Selected file ID is ambiguous"));
        }
    }
    if ordinals.len() != ids.len() {
        return Err(refusal("A selected file is absent from the snapshot"));
    }
    let (volume, _root_pins) = snapshot.pin_content_root()?;
    let root = Path::new(snapshot.root());
    let mut files = Vec::new();
    let mut skipped_before_date = 0;
    for id in request.ids {
        let row = snapshot.row(ordinals[&id]);
        let extension = Path::new(row.name)
            .extension()
            .and_then(|part| part.to_str());
        if row.is_directory
            || !extension.is_some_and(|extension| {
                extension.eq_ignore_ascii_case("txt") || extension.eq_ignore_ascii_case("md")
            })
        {
            return Err(refusal(
                "Content accepts explicitly selected TXT and Markdown files",
            ));
        }
        let expected_id = parse_file_id(
            row.file_id
                .ok_or_else(|| refusal("Selected file has no physical identity"))?,
        )?;
        let size = row
            .size
            .and_then(|size| u64::try_from(size).ok())
            .filter(|&size| size <= MAX_FILE_BYTES)
            .ok_or_else(|| {
                refusal("Selected file exceeds the 64 KiB content limit or has unknown size")
            })?;
        let (_parents, file) =
            source::open_content(root, snapshot.directory_relative(row.parent), row.name)?;
        let observed = file.metadata()?;
        let modified = i64::try_from(observed.last_write_time())
            .ok()
            .filter(|&ticks| ticks > 0)
            .map(|ticks| ticks / 10_000 - FILETIME_UNIX_MS)
            .ok_or_else(|| refusal("Selected file modification time is unavailable"))?;
        if expected_id == [0; 16]
            || source::identity(&file)? != (volume, expected_id)
            || observed.file_size() != size
            || Some(modified) != row.modified
        {
            return Err(refusal("Selected file changed after the snapshot"));
        }
        if request
            .modified_since_utc_ms
            .is_some_and(|cutoff| modified < cutoff)
        {
            skipped_before_date += 1;
            continue;
        }
        let mut bytes = Vec::with_capacity(size as usize);
        file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size {
            return Err(refusal("Selected file size changed during content reading"));
        }
        files.push(summarize(&bytes, terms.clone(), id)?);
    }
    Ok(Receipt {
        scope: request.scope,
        generation: request.generation,
        files,
        skipped_before_date,
    })
}
