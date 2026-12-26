use crate::{
    content_witness::{Metadata, Witness},
    keywords::{normalize, refusal, summarize, Match, MAX_FILES},
    source,
    store::Snapshot,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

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
    let (_, _root_pins) = snapshot.pin_content_root()?;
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
        let witness = Witness {
            volume: snapshot
                .volume()
                .ok_or_else(|| refusal("Selected snapshot has no volume"))?,
            file_id: row
                .file_id
                .ok_or_else(|| refusal("Selected file has no physical identity"))?,
            metadata: Metadata {
                size: row.size,
                created: row.created,
                modified: row.modified,
                attributes: row.attributes,
            },
        };
        let (_parents, attributes) = source::open_content_attributes(
            root,
            snapshot.directory_relative(row.parent),
            row.name,
        )?;
        let Some(bytes) = witness.read(&attributes, request.modified_since_utc_ms)? else {
            skipped_before_date += 1;
            continue;
        };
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
