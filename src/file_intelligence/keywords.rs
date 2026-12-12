use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io};

pub(super) const MAX_FILES: usize = 16;
pub(super) const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_TERM_BYTES: usize = 48;

#[derive(Serialize)]
pub(super) struct Match {
    sha256: String,
    pub(super) matched: bool,
    terms: Vec<Frequency>,
}

#[derive(Serialize)]
struct Frequency {
    term: String,
    count: u32,
}

pub(super) fn refusal(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

pub(super) fn normalize(terms: &[String]) -> io::Result<BTreeMap<String, u32>> {
    if !(1..=8).contains(&terms.len()) {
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

pub(super) fn summarize(bytes: &[u8], mut counts: BTreeMap<String, u32>) -> io::Result<Match> {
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
    Ok(Match {
        sha256: format!("{:x}", Sha256::digest(bytes)),
        matched: counts.values().all(|&count| count > 0),
        terms: counts
            .into_iter()
            .filter(|&(_, count)| count > 0)
            .map(|(term, count)| Frequency { term, count })
            .collect(),
    })
}
