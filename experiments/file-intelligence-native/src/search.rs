use crate::store::{Row, Snapshot};
use memchr::memmem::Finder;
use serde::Deserialize;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::io;
use std::ops::Range;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const MAX_PAGE: u32 = 200;
const MAX_OFFSET: u32 = 1_000_000;
const TOP_WINDOW: usize = 4_096;
const DEADLINE: Duration = Duration::from_secs(12);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    pub(crate) query_id: i64,
    query: Query,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    scope: i64,
    generation: Option<i64>,
    name: Option<String>,
    exact: Option<bool>,
    extension: Option<String>,
    kind: Option<String>,
    path: Option<String>,
    min_bytes: Option<i64>,
    max_bytes: Option<i64>,
    created_after_ms: Option<i64>,
    created_before_ms: Option<i64>,
    modified_after_ms: Option<i64>,
    modified_before_ms: Option<i64>,
    sort: Option<String>,
    descending: Option<bool>,
    offset: Option<u32>,
    limit: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Size,
    Modified,
    Created,
    Path,
}

#[derive(Clone, Copy)]
struct Bounds {
    low: Option<i64>,
    high: Option<i64>,
}

impl Bounds {
    fn active(self) -> bool {
        self.low.is_some() || self.high.is_some()
    }

    fn includes(self, value: Option<i64>) -> bool {
        value.is_some_and(|v| {
            self.low.is_none_or(|low| v >= low) && self.high.is_none_or(|high| v <= high)
        })
    }

    fn reversed(self) -> bool {
        matches!((self.low, self.high), (Some(low), Some(high)) if low > high)
    }
}

struct Filter<'query> {
    substring: Option<Finder<'query>>,
    extension: Option<&'query str>,
    directory: Option<bool>,
    parents: Option<Vec<bool>>,
    size: Bounds,
    created: Bounds,
    modified: Bounds,
    metadata: bool,
}

impl Filter<'_> {
    fn matches(&self, snapshot: &Snapshot, index: usize) -> bool {
        if self
            .substring
            .as_ref()
            .is_some_and(|term| term.find(snapshot.key(index).as_bytes()).is_none())
        {
            return false;
        }
        if !self.metadata {
            return true;
        }

        let row = snapshot.metadata(index);
        self.parents
            .as_ref()
            .is_none_or(|parents| parents[row.parent() as usize])
            && self.directory.is_none_or(|dir| row.is_directory() == dir)
            && (!self.size.active() || self.size.includes(row.size()))
            && (!self.created.active() || self.created.includes(row.created()))
            && (!self.modified.active() || self.modified.includes(row.modified()))
            && self.extension.is_none_or(|ext| row.extension() == ext)
    }
}

// Use the same one-code-point transforms as the Windows observation keys.
fn fold(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut mapped = c.to_uppercase();
            let first = mapped.next().unwrap_or(c);
            if mapped.next().is_none() {
                first
            } else {
                c
            }
        })
        .collect()
}

fn key_bound(snapshot: &Snapshot, key: &str, inclusive: bool) -> usize {
    let (mut low, mut high) = (0, snapshot.len());
    while low < high {
        let middle = low + (high - low) / 2;
        let order = snapshot.key(middle).cmp(key);
        if order == Ordering::Less || (inclusive && order == Ordering::Equal) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

struct Matches<'snapshot, 'query> {
    snapshot: &'snapshot Snapshot,
    filter: Filter<'query>,
    positions: Range<usize>,
    descending: bool,
    remaining_checks: usize,
    deadline: Instant,
}

impl Matches<'_, '_> {
    fn next(&mut self) -> io::Result<Option<usize>> {
        loop {
            let position = if self.descending {
                self.positions.next_back()
            } else {
                self.positions.next()
            };
            let Some(index) = position else {
                return Ok(None);
            };
            if self.remaining_checks == 0 {
                require_before_deadline(self.deadline)?;
                self.remaining_checks = 1_024;
            }
            self.remaining_checks -= 1;
            if self.filter.matches(self.snapshot, index) {
                return Ok(Some(index));
            }
        }
    }

    fn count(mut self) -> io::Result<usize> {
        if !self.filter.metadata && self.filter.substring.is_none() {
            return Ok(self.positions.len());
        }
        let mut count = 0;
        while self.next()?.is_some() {
            count += 1;
        }
        Ok(count)
    }
}

fn require_before_deadline(deadline: Instant) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "File search exceeded its time limit",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RankKey<'row> {
    Number(i64),
    Path(&'row str, &'row str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Rank<'row> {
    key: Option<RankKey<'row>>,
    id: i64,
    index: usize,
    descending: bool,
}

impl Ord for Rank<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        let direction = |order: Ordering| {
            if self.descending {
                order.reverse()
            } else {
                order
            }
        };
        self.descending
            .cmp(&other.descending)
            .then_with(|| match (self.key, other.key) {
                (Some(left), Some(right)) => direction(left.cmp(&right)),
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (None, None) => Ordering::Equal,
            })
            .then_with(|| direction(self.id.cmp(&other.id)))
            .then_with(|| self.index.cmp(&other.index))
    }
}

impl PartialOrd for Rank<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn rank(snapshot: &Snapshot, index: usize, sort: Sort, descending: bool) -> Rank<'_> {
    let row = snapshot.metadata(index);
    let key = match sort {
        Sort::Name => Some(RankKey::Path("", snapshot.key(index))),
        Sort::Path => Some(RankKey::Path(
            snapshot.directory_key(row.parent()),
            snapshot.key(index),
        )),
        Sort::Size => row.size().map(RankKey::Number),
        Sort::Modified => row.modified().map(RankKey::Number),
        Sort::Created => row.created().map(RankKey::Number),
    };
    Rank {
        key,
        id: row.id(),
        index,
        descending,
    }
}

fn shallow_ranked_page(
    snapshot: &Snapshot,
    matches: &mut Matches<'_, '_>,
    sort: Sort,
    descending: bool,
    offset: usize,
    limit: usize,
) -> io::Result<(Vec<usize>, usize)> {
    let window = offset + limit;
    let mut heap = BinaryHeap::with_capacity(window);
    let mut count = 0;
    while let Some(index) = matches.next()? {
        count += 1;
        let candidate = rank(snapshot, index, sort, descending);
        if heap.len() < window {
            heap.push(candidate);
        } else if let Some(mut worst) = heap.peek_mut() {
            if candidate < *worst {
                *worst = candidate;
            }
        }
    }
    let page = heap
        .into_sorted_vec()
        .into_iter()
        .skip(offset)
        .map(|entry| entry.index)
        .collect();
    Ok((page, count))
}

fn deep_ranked_page(
    snapshot: &Snapshot,
    matches: &mut Matches<'_, '_>,
    sort: Sort,
    descending: bool,
    offset: usize,
    limit: usize,
) -> io::Result<(Vec<usize>, usize)> {
    // Store just ordinal values. Select the requested window without sorting
    // either all preceding entries or the unused tail of the result.
    let mut ordinals = Vec::<u32>::new();
    while let Some(index) = matches.next()? {
        ordinals.push(u32::try_from(index).map_err(io::Error::other)?);
    }
    let count = ordinals.len();
    if offset >= count {
        return Ok((Vec::new(), count));
    }
    let compare = |a: &u32, b: &u32| {
        rank(snapshot, *a as usize, sort, descending).cmp(&rank(
            snapshot,
            *b as usize,
            sort,
            descending,
        ))
    };
    ordinals.select_nth_unstable_by(offset, &compare);
    let tail = &mut ordinals[offset..];
    if limit < tail.len() {
        tail.select_nth_unstable_by(limit, &compare);
    }
    let page_len = limit.min(tail.len());
    let page = &mut tail[..page_len];
    page.sort_unstable_by(compare);
    Ok((page.iter().map(|index| *index as usize).collect(), count))
}

fn display_path(root: &str, relative: &str) -> String {
    if relative.is_empty() {
        root.to_owned()
    } else if root.ends_with('\\') {
        format!("{root}{relative}")
    } else {
        format!("{root}\\{relative}")
    }
}

fn entry(snapshot: &Snapshot, row: Row<'_>) -> Value {
    let directory = display_path(snapshot.root(), snapshot.directory_relative(row.parent));
    let path = display_path(&directory, row.name);
    json!({
        "id": row.id,
        "name": row.name,
        "directory": directory,
        "path": path,
        "kind": if row.is_directory { "directory" } else { "file" },
        "extension": row.extension.to_lowercase(),
        "size_bytes": row.size,
        "allocation_bytes": null,
        "created_utc_ms": row.created,
        "modified_utc_ms": row.modified,
        "attributes": row.attributes,
        "file_id": row.file_id,
        "volume_id": snapshot.volume(),
    })
}

pub(crate) fn run(
    snapshot: &Snapshot,
    request: Request,
    publish: impl FnOnce(&Value) -> io::Result<()>,
) -> Result<Value> {
    let start = Instant::now();
    let Request { query_id, query } = request;
    if query_id <= 0 {
        return Err("Expected a positive search query identity".into());
    }
    let Some(generation) = query.generation.filter(|generation| *generation > 0) else {
        return Err("Expected the indexed snapshot generation".into());
    };
    if query.scope != snapshot.scope() {
        return Err("Indexed scope not found".into());
    }
    if generation != snapshot.generation() {
        return Err("Snapshot changed; refresh the results".into());
    }
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);
    if limit == 0 || limit > MAX_PAGE || offset > MAX_OFFSET {
        return Err("Result page is outside the supported range".into());
    }
    let (offset, limit) = (offset as usize, limit as usize);
    for (value, limit) in [
        (&query.name, 512),
        (&query.extension, 128),
        (&query.path, 2_048),
    ] {
        if value
            .as_ref()
            .is_some_and(|text| text.len() > limit || text.contains('\0'))
        {
            return Err("Search text exceeds the supported range".into());
        }
    }

    let size = Bounds {
        low: query.min_bytes,
        high: query.max_bytes,
    };
    let created = Bounds {
        low: query.created_after_ms,
        high: query.created_before_ms,
    };
    let modified = Bounds {
        low: query.modified_after_ms,
        high: query.modified_before_ms,
    };
    if query.min_bytes.is_some_and(|v| v < 0)
        || query.max_bytes.is_some_and(|v| v < 0)
        || size.reversed()
        || created.reversed()
        || modified.reversed()
    {
        return Err("Invalid search range".into());
    }
    let directory = match query.kind.as_deref() {
        None => None,
        Some("file") => Some(false),
        Some("directory") => Some(true),
        _ => return Err("Unsupported file type filter".into()),
    };
    let sort = match query.sort.as_deref().unwrap_or("name") {
        "name" => Sort::Name,
        "size" => Sort::Size,
        "modified" => Sort::Modified,
        "created" => Sort::Created,
        "path" => Sort::Path,
        _ => return Err("Unsupported file search sort".into()),
    };
    let descending = query.descending.unwrap_or(false);

    let name = query
        .name
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(fold);
    let extension = query
        .extension
        .as_deref()
        .map(|ext| fold(ext.strip_prefix('.').unwrap_or(ext)));
    let path = query
        .path
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(|value| fold(&value.replace('/', "\\")));
    let parents = path.as_deref().map(|path| {
        let finder = Finder::new(path);
        (0..snapshot.directory_count())
            .map(|index| {
                finder
                    .find(snapshot.directory_key(index as u32).as_bytes())
                    .is_some()
            })
            .collect::<Vec<_>>()
    });
    let (positions, substring) = if parents
        .as_ref()
        .is_some_and(|list| !list.iter().any(|hit| *hit))
    {
        (0..0, None)
    } else if let Some(exact) = name.as_deref().filter(|_| query.exact == Some(true)) {
        (
            key_bound(snapshot, exact, false)..key_bound(snapshot, exact, true),
            None,
        )
    } else {
        (0..snapshot.len(), name.as_deref().map(Finder::new))
    };
    let metadata = extension.is_some()
        || directory.is_some()
        || parents.is_some()
        || size.active()
        || created.active()
        || modified.active();
    let mut matches = Matches {
        snapshot,
        positions,
        descending: descending && sort == Sort::Name,
        filter: Filter {
            substring,
            extension: extension.as_deref(),
            directory,
            parents,
            size,
            created,
            modified,
            metadata,
        },
        remaining_checks: 0,
        deadline: start + DEADLINE,
    };

    let (indices, before_count, ranked) = if sort == Sort::Name {
        let mut skipped = 0;
        if !metadata && matches.filter.substring.is_none() {
            let skip = offset.min(matches.positions.len());
            if descending {
                matches.positions.end -= skip;
            } else {
                matches.positions.start += skip;
            }
            skipped = skip;
        } else {
            while skipped < offset && matches.next()?.is_some() {
                skipped += 1;
            }
        }
        let mut indices = Vec::with_capacity(limit);
        while indices.len() < limit {
            let Some(index) = matches.next()? else { break };
            indices.push(index);
        }
        let matched_so_far = skipped + indices.len();
        (indices, matched_so_far, false)
    } else {
        let (page, count) = if offset + limit <= TOP_WINDOW {
            shallow_ranked_page(snapshot, &mut matches, sort, descending, offset, limit)?
        } else {
            deep_ranked_page(snapshot, &mut matches, sort, descending, offset, limit)?
        };
        (page, count, true)
    };

    require_before_deadline(start + DEADLINE)?;
    let rows: Vec<_> = indices
        .into_iter()
        .map(|index| entry(snapshot, snapshot.row(index)))
        .collect();
    let page_elapsed = start.elapsed().as_secs_f64() * 1_000.0;
    let mut response = json!({
        "phase": "first_page",
        "scope": query.scope,
        "generation": generation,
        "query_id": query_id,
        "offset": offset,
        "limit": limit,
        "rows": rows,
        "elapsed_ms": page_elapsed,
        "freshness": "cached",
    });
    publish(&response)?;

    let count_start = Instant::now();
    let total = if ranked {
        before_count
    } else {
        before_count + matches.count()?
    };
    require_before_deadline(start + DEADLINE)?;
    let count_elapsed = count_start.elapsed().as_secs_f64() * 1_000.0;
    response
        .as_object_mut()
        .expect("search response object")
        .remove("phase");
    response["total"] = total.into();
    response["elapsed_ms"] = (start.elapsed().as_secs_f64() * 1_000.0).into();
    response["page_elapsed_ms"] = page_elapsed.into();
    response["count_elapsed_ms"] = count_elapsed.into();
    Ok(response)
}
