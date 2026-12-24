#![allow(dead_code)]
use serde::{Deserialize,Serialize};
use serde_json::{json,Value as Json};
use std::collections::{BTreeMap,BTreeSet,HashMap};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
const MAX_PREVIEW_BYTES:usize=8*1024*1024;
const MAX_PAGE:u32=200;
// Only compare's optional Batch attribution is stubbed for this no-Batch
// qualification. No Windows, scanner, index writer, real filesystem.
struct Effects { binding:String, files:BTreeMap<String,()> }
impl Effects { fn matches(&self,_:&str,_:&Metadata)->bool{false} }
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

// File IDs are meaningful only within the validated volume. SQLite's
// observations say nothing about aliases outside the selected folder.
struct Object<'a> {
    path: &'a str,
    metadata: &'a Metadata,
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
                    // Separate size accounting from metadata agreement. Two
                    // names of one file may carry mixed observations even
                    // when their logical byte counts agree.
                    if object.metadata != file {
                        object.inconsistent = true;
                    }
                    if object.metadata.size != file.size {
                        logical = None;
                    }
                })
                .or_insert_with(|| {
                    logical = logical.and_then(|total| total.checked_add(file.size?));
                    Object {
                        path,
                        metadata: file,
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
            if let Some(size) = object.metadata.size {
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

#[cfg(test)]
mod tests{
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
    fn mixed_alias_stamps_cannot_prove_same_path_metadata_changes() -> Result<()> {
        let entries = [("a", 1, 100), ("b", 1, 100), ("other", 2, 10)];
        let known = observation(&entries);
        // Same physical identity and size, but a conflicting observed stamp
        // on one of its names. This is possible in a non-atomic directory scan.
        for change in [
            |m: &mut Metadata| m.modified = Some(200),
            |m: &mut Metadata| m.created = Some(51),
            |m: &mut Metadata| m.attributes = 33,
            |m: &mut Metadata| m.modified = None,
        ] {
            let mut mixed = observation(&entries);
            change(mixed.files.get_mut("a").unwrap());
            for (old, new) in [(&known, &mixed), (&mixed, &known)] {
                let report = compare(old, new, None)?;
                assert_eq!(report["uncertain"], 2);
                assert_eq!(report["metadata"], 0);
                assert_eq!(report["unchanged"], 1);
                // Size agreement is independent of conflicting timestamps.
                assert_eq!(report["net_bytes"], 0);
                assert_eq!(report["growth"], json!([]));
            }
        }
        let mut coherent = observation(&entries);
        for name in ["a", "b"] {
            coherent.files.get_mut(name).unwrap().modified = Some(200);
        }
        let report = compare(&known, &coherent, None)?;
        assert_eq!(report["metadata"], 2);
        assert_eq!(report["uncertain"], 0);
        assert_eq!(report["unchanged"], 1);
        assert_eq!(report["net_bytes"], 0);

        let unchanged = compare(&known, &known, None)?;
        assert_eq!(unchanged["unchanged"], 3);
        assert_eq!(unchanged["total"], 0);

        let mut bad_size = observation(&entries);
        bad_size.files.get_mut("a").unwrap().size = Some(101);
        let report = compare(&known, &bad_size, None)?;
        assert_eq!(report["uncertain"], 2);
        assert!(report["net_bytes"].is_null());
        Ok(())
    }



#[test]
fn print_exact_mixed_snapshot_report() -> Result<()> {
 let known=observation(&[("a",1,100),("b",1,100),("other",2,10)]);
 let mut mixed=observation(&[("a",1,100),("b",1,100),("other",2,10)]);
 mixed.files.get_mut("a").unwrap().modified=Some(200);
 println!("{}",compare(&known,&mixed,None)?);
 Ok(())
}
}