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
    let max_key = counts.keys().map(String::len).max().unwrap_or(0);
    let mut ascii = String::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        // Each source scalar contributes at least one UTF-8 byte after
        // lowercasing and occupies at most four bytes beforehand. Never
        // discard a possible match just because its source spelling is wider.
        if word.is_empty() || word.len() > 4 * max_key {
            continue;
        }
        let lower;
        let key = if word.is_ascii() {
            if word.len() > max_key {
                continue;
            }
            if word.bytes().any(|b| b.is_ascii_uppercase()) {
                ascii.clear();
                ascii.push_str(word);
                ascii.make_ascii_lowercase();
                &ascii
            } else {
                word
            }
        } else {
            // Use whole-string conversion (including contextual Greek sigma).
            lower = word.to_lowercase();
            &lower
        };
        if let Some(count) = counts.get_mut(key) {
            *count += 1;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_limit_is_not_a_raw_source_word_limit() {
        let term = format!("{}k", "a".repeat(47));
        let wide = format!("{}K", "a".repeat(47));
        assert_eq!(term.len(), MAX_TERM_BYTES);
        assert!(wide.len() > MAX_TERM_BYTES);
        let text = format!("{wide} {term} {wide}s");
        let hit = summarize(text.as_bytes(), normalize(&[term.clone()]).unwrap()).unwrap();
        assert!(hit.matched);
        assert_eq!(hit.terms[0].term, term);
        assert_eq!(hit.terms[0].count, 2);
        // Only document spelling benefits from the wider-source allowance.
        assert!(normalize(&[wide]).is_err());
    }

    #[test]
    fn ascii_fast_path_keeps_unicode_context_and_whole_word_counts() {
        let terms = normalize(&["log".into(), "ΟΣ".into(), "карта".into()]).unwrap();
        let hit = summarize("log LOG catalog ΟΣ ος ΚΟΣ КАРТА карта".as_bytes(), terms).unwrap();
        assert!(hit.matched);
        assert_eq!(
            hit.terms
                .iter()
                .map(|x| (x.term.as_str(), x.count))
                .collect::<Vec<_>>(),
            [("log", 2), ("ος", 2), ("карта", 2)]
        );
    }
}
