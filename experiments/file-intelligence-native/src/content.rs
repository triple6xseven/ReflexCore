use crate::{
    keywords::{normalize, refusal, summarize, Match, MAX_FILES, MAX_FILE_BYTES},
    source,
    store::{parse_file_id, Snapshot},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::Path;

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
    #[serde(flatten)]
    evidence: Match,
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
    let terms = normalize(&request.terms)?;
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
        files.push(Hit {
            id,
            evidence: summarize(&bytes, terms.clone())?,
        });
    }
    Ok(Receipt {
        scope: request.scope,
        generation: request.generation,
        files,
        skipped_before_date,
    })
}
