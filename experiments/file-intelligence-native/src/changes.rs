use crate::{
    pair::{self, Pair},
    store::{Row, Snapshot},
    Result,
};
use serde::Serialize;
use std::cmp::Ordering;
use std::sync::atomic::{AtomicBool, Ordering::Acquire};

const MAX_PAIR_ROWS: usize = 200_000;
pub(crate) const MAX_PAGE: usize = 128;
const MAX_PATH_BYTES: usize = 4096;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Added,
    Missing,
    MovedOrRenamed,
    MetadataChanged,
    Uncertain,
}

#[derive(Default, Serialize)]
struct Summary {
    added: usize,
    missing: usize,
    moved_or_renamed: usize,
    metadata_changed: usize,
    uncertain: usize,
}

impl Summary {
    fn record(&mut self, kind: Kind) {
        *match kind {
            Kind::Added => &mut self.added,
            Kind::Missing => &mut self.missing,
            Kind::MovedOrRenamed => &mut self.moved_or_renamed,
            Kind::MetadataChanged => &mut self.metadata_changed,
            Kind::Uncertain => &mut self.uncertain,
        } += 1;
    }
}

#[derive(Serialize)]
struct Detail {
    kind: Kind,
    reason: Option<&'static str>,
    before: Option<String>,
    after: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Page<'a> {
    #[serde(flatten)]
    pair: Pair<'a>,
    summary: Summary,
    total: usize,
    offset: usize,
    next_offset: Option<usize>,
    rows: Vec<Detail>,
}

fn check(cancelled: &AtomicBool) -> Result<()> {
    if cancelled.load(Acquire) {
        return Err("Snapshot comparison cancelled".into());
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Entry<'a> {
    parent: &'a str,
    row: Row<'a>,
}

impl<'a> Entry<'a> {
    fn key(self) -> (&'a str, &'a str) {
        (self.parent, self.row.name)
    }

    fn path(self) -> Result<String> {
        if self.parent.len() + self.row.name.len() + 1 > MAX_PATH_BYTES {
            return Err("Snapshot comparison path exceeds the page budget".into());
        }
        Ok(if self.parent.is_empty() {
            self.row.name.to_owned()
        } else {
            format!("{}\\{}", self.parent, self.row.name)
        })
    }

    fn identity(self) -> Option<&'a str> {
        self.row.file_id.filter(|id| {
            id.len() == 32
                && id.bytes().any(|byte| byte != b'0')
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        })
    }

    fn metadata(self) -> (bool, Option<i64>, Option<i64>, Option<i64>, u32) {
        (
            self.row.is_directory,
            self.row.size,
            self.row.created,
            self.row.modified,
            self.row.attributes,
        )
    }

    fn unaliased(self) -> bool {
        self.row.is_directory || self.row.single_link
    }
}

struct Index<'a> {
    snapshot: &'a Snapshot,
    paths: Vec<u32>,
    identities: Vec<u32>,
}

impl<'a> Index<'a> {
    fn new(snapshot: &'a Snapshot, cancelled: &AtomicBool) -> Result<Self> {
        let mut index = Self {
            snapshot,
            paths: (0..snapshot.len() as u32).collect(),
            identities: Vec::with_capacity(snapshot.len()),
        };
        let row = |ordinal| Self::entry(snapshot, ordinal);
        index
            .paths
            .sort_unstable_by_key(|&ordinal| row(ordinal).key());
        check(cancelled)?;
        if index
            .paths
            .windows(2)
            .any(|pair| row(pair[0]).key() == row(pair[1]).key())
        {
            return Err("Duplicate relative path in a managed snapshot".into());
        }
        index.identities.extend(
            index
                .paths
                .iter()
                .copied()
                .filter(|&i| row(i).identity().is_some()),
        );
        index
            .identities
            .sort_unstable_by_key(|&ordinal| row(ordinal).row.file_id);
        check(cancelled)?;
        Ok(index)
    }

    fn entry(snapshot: &'a Snapshot, ordinal: u32) -> Entry<'a> {
        let row = snapshot.row(ordinal as usize);
        Entry {
            parent: snapshot.directory_relative(row.parent),
            row,
        }
    }

    fn at(&self, index: usize) -> Option<Entry<'a>> {
        self.paths
            .get(index)
            .map(|&ordinal| Self::entry(self.snapshot, ordinal))
    }

    fn contains(&self, entry: Entry<'_>) -> bool {
        self.paths
            .binary_search_by(|&ordinal| {
                Self::entry(self.snapshot, ordinal).key().cmp(&entry.key())
            })
            .is_ok()
    }

    fn peers(&self, identity: &str) -> (usize, Option<Entry<'a>>) {
        let id = |ordinal| {
            Self::entry(self.snapshot, ordinal)
                .row
                .file_id
                .unwrap_or_default()
        };
        let lower = self
            .identities
            .partition_point(|&ordinal| id(ordinal) < identity);
        let upper = self
            .identities
            .partition_point(|&ordinal| id(ordinal) <= identity);
        let size = upper - lower;
        (
            size,
            (size == 1).then(|| Self::entry(self.snapshot, self.identities[lower])),
        )
    }
}

enum Relation<'a> {
    Separate,
    Move(Entry<'a>),
    Uncertain(&'static str),
}

fn relate<'a>(
    entry: Entry<'_>,
    same: &Index<'_>,
    other: &Index<'a>,
    complete: bool,
) -> Relation<'a> {
    if !complete {
        return Relation::Uncertain("partial_coverage");
    }
    let Some(identity) = entry.identity() else {
        return Relation::Uncertain("identity_unavailable");
    };
    let (others, peer) = other.peers(identity);
    if others == 0 {
        return Relation::Separate;
    }
    if others > 1 || same.peers(identity).0 > 1 {
        return Relation::Uncertain("link_aliases");
    }
    let peer = peer.expect("one verified peer");
    if entry.row.is_directory != peer.row.is_directory || same.contains(peer) {
        return Relation::Uncertain("identity_at_another_observed_path");
    }
    if !entry.unaliased() || !peer.unaliased() {
        return Relation::Uncertain("single_link_unproved");
    }
    if entry.row.created.is_none() || entry.row.created != peer.row.created {
        return Relation::Uncertain("creation_time_unproved");
    }
    Relation::Move(peer)
}

impl Page<'_> {
    fn record(
        &mut self,
        limit: usize,
        kind: Kind,
        reason: Option<&'static str>,
        before: Option<Entry<'_>>,
        after: Option<Entry<'_>>,
    ) -> Result<()> {
        self.summary.record(kind);
        if self.total >= self.offset && self.rows.len() < limit {
            self.rows.push(Detail {
                kind,
                reason,
                before: before.map(Entry::path).transpose()?,
                after: after.map(Entry::path).transpose()?,
            });
        }
        self.total += 1;
        Ok(())
    }
}

pub(crate) fn compare<'a>(
    current: &'a Snapshot,
    previous: Option<&'a Snapshot>,
    offset: usize,
    limit: usize,
    cancelled: &AtomicBool,
) -> Result<Page<'a>> {
    check(cancelled)?;
    if !(1..=MAX_PAGE).contains(&limit) || offset > MAX_PAIR_ROWS {
        return Err("Snapshot comparison pagination exceeds its bounds".into());
    }
    let pair = pair::describe(current, previous);
    let complete = pair.comparison == "complete";
    let available = pair.comparison != "no_baseline";
    let mut page = Page {
        pair,
        summary: Summary::default(),
        total: 0,
        offset,
        next_offset: None,
        rows: Vec::with_capacity(limit),
    };
    let Some(previous) = previous.filter(|_| available) else {
        return Ok(page);
    };
    if current.len() + previous.len() > MAX_PAIR_ROWS {
        return Err("Snapshot pair exceeds the comparison row budget".into());
    }
    let old = Index::new(previous, cancelled)?;
    let new = Index::new(current, cancelled)?;
    let (mut i, mut j) = (0, 0);
    loop {
        check(cancelled)?;
        let before = old.at(i);
        let after = new.at(j);
        match (before, after) {
            (None, None) => break,
            (Some(before), Some(after)) if before.key() == after.key() => {
                match (before.identity(), after.identity()) {
                    (Some(a), Some(b))
                        if a != b || before.row.is_directory != after.row.is_directory =>
                    {
                        page.record(
                            limit,
                            Kind::Uncertain,
                            Some("identity_changed"),
                            Some(before),
                            Some(after),
                        )?;
                    }
                    (Some(_), Some(_)) if before.metadata() != after.metadata() => {
                        page.record(
                            limit,
                            Kind::MetadataChanged,
                            None,
                            Some(before),
                            Some(after),
                        )?;
                    }
                    (None, _) | (_, None) if before.metadata() != after.metadata() => {
                        page.record(
                            limit,
                            Kind::Uncertain,
                            Some("identity_unavailable"),
                            Some(before),
                            Some(after),
                        )?;
                    }
                    _ => {}
                }
                i += 1;
                j += 1;
            }
            (Some(before), after)
                if after.is_none_or(|after| before.key().cmp(&after.key()) == Ordering::Less) =>
            {
                let (kind, reason, peer) = match relate(before, &old, &new, complete) {
                    Relation::Separate => (Kind::Missing, None, None),
                    Relation::Move(peer) => (Kind::MovedOrRenamed, None, Some(peer)),
                    Relation::Uncertain(reason) => (Kind::Uncertain, Some(reason), None),
                };
                page.record(limit, kind, reason, Some(before), peer)?;
                i += 1;
            }
            (_, Some(after)) => {
                match relate(after, &new, &old, complete) {
                    Relation::Separate => {
                        page.record(limit, Kind::Added, None, None, Some(after))?
                    }
                    Relation::Uncertain(reason) => {
                        page.record(limit, Kind::Uncertain, Some(reason), None, Some(after))?;
                    }
                    Relation::Move(_) => {} // The earlier observation emits the pair once.
                }
                j += 1;
            }
            _ => unreachable!("ordered path merge"),
        }
    }
    let end = offset + page.rows.len();
    page.next_offset = (end < page.total).then_some(end);
    Ok(page)
}
