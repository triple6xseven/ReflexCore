//! Conservative, pure rank for the multi-term retrieval fallback.
//! Receives normalized terms within one already scoped route. No expansion
//! across routes, recent files, records, filesystem, or runtime observations.
//! The caller keeps all legacy exact and whole-word results in a higher tier.

const MIN_QUERY_TERMS: usize = 2;
const MAX_QUERY_TERMS: usize = 12;
// At most 24 committed keys and five reviewed static fallback aliases.
const MAX_KEYS: usize = 29;
const MAX_ROUTE_TERMS: usize = 128;
const MAX_TERM_BYTES: usize = 128;
const TOPIC_WEIGHT: u16 = 16;

fn valid_term(term: &str) -> bool {
    !term.is_empty()
        && term.len() <= MAX_TERM_BYTES
        && term.chars().all(char::is_alphanumeric)
}

fn negation(term: &str) -> bool {
    // Match whole normalized terms only. The tokenizer should preserve or
    // reject exclusion intent before discarding other words; refuse it here
    // as well rather than ranking a negated concept as a positive match.
    matches!(
        term.to_lowercase().as_str(),
        "no" | "not"
            | "never"
            | "without"
            | "exclude"
            | "excluding"
            | "except"
            | "avoid"
            | "dont"
            | "cannot"
            | "cant"
            | "neither"
            | "nor"
            | "не"
            | "нет"
            | "без"
            | "кроме"
            | "исключи"
            | "исключить"
            | "избегай"
            | "избежать"
            | "никогда"
            | "ни"
    )
}

fn valid_route_terms(terms: &[String]) -> bool {
    terms.len() <= MAX_ROUTE_TERMS && terms.iter().all(|term| valid_term(term))
}

// At most 12 significant query terms. One bit per term means no repeated
// topic/alias term can inflate either coverage or score.
fn matches(query: &[String], terms: &[String]) -> u16 {
    query.iter().enumerate().fold(0, |mask, (index, word)| {
        if terms.iter().any(|term| term == word) {
            mask | (1u16 << index)
        } else {
            mask
        }
    })
}

/// Score only if every significant query term occurs in the same route's
/// topic or registered keys. Terms have been normalized by the caller;
/// equality is exact (no substring, stemming, or fuzzy matching here).
/// Topic coverage is primary, and maximum co-occurrence in any one alias
/// is secondary. Both counts are unique and bounded by 12, so scores are
/// in 1..=205, independent of input order and repeated keys. The caller
/// must compare these scores only within the fallback tier.
pub(super) fn relevance(query: &[String], topic: &[String], keys: &[Vec<String>]) -> Option<u16> {
    if !(MIN_QUERY_TERMS..=MAX_QUERY_TERMS).contains(&query.len())
        || keys.len() > MAX_KEYS
        || !valid_route_terms(topic)
        || keys.iter().any(|terms| !valid_route_terms(terms))
    {
        return None;
    }
    for (index, term) in query.iter().enumerate() {
        if !valid_term(term) || negation(term) || query[..index].iter().any(|prior| prior == term) {
            return None;
        }
    }

    let topic_matches = matches(query, topic);
    let mut coverage = topic_matches;
    let mut best_alias = 0;
    for terms in keys {
        let alias_matches = matches(query, terms);
        coverage |= alias_matches;
        best_alias = best_alias.max(alias_matches.count_ones() as u16);
    }

    let required = (1u16 << query.len()) - 1;
    if coverage != required {
        return None;
    }
    Some(1 + TOPIC_WEIGHT * topic_matches.count_ones() as u16 + best_alias)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    fn aliases(texts: &[&str]) -> Vec<Vec<String>> {
        texts.iter().map(|text| words(text)).collect()
    }

    #[test]
    fn full_same_route_coverage_can_span_topic_and_different_aliases() {
        let query = words("queue cancel receipt");
        let topic = words("queue lifecycle");
        let keys = aliases(&["cancel marker", "terminal receipt"]);
        assert_eq!(relevance(&query, &topic, &keys), Some(18));
        assert_eq!(
            relevance(&query, &[], &aliases(&["queue", "cancel", "receipt"])),
            Some(2)
        );
    }

    #[test]
    fn partial_unrelated_and_substring_only_routes_do_not_match() {
        let query = words("queue cancel receipt");
        for (topic, keys) in [
            ("queue", aliases(&["cancel marker"])),
            ("unrelated", aliases(&["queue"])),
            ("queue cancellation", aliases(&["receipt"])),
            ("queue", aliases(&["cancel", "receipts"])),
        ] {
            assert_eq!(relevance(&query, &words(topic), &keys), None);
        }
        // No union across different routes: each invocation must cover
        // all significant terms in that route by itself.
        assert_eq!(
            relevance(&query, &words("queue"), &aliases(&["cancel"])),
            None
        );
        assert_eq!(
            relevance(&query, &words("receipt"), &aliases(&["cancel"])),
            None
        );
    }

    #[test]
    fn topic_is_primary_and_coherent_aliases_win_equal_topic_coverage() {
        let query = words("queue cancel receipt");
        let topic = words("queue");
        let scattered = relevance(&query, &topic, &aliases(&["cancel", "receipt"])).unwrap();
        let coherent = relevance(&query, &topic, &aliases(&["cancel receipt"])).unwrap();
        let stronger = relevance(&query, &topic, &aliases(&["queue cancel receipt"])).unwrap();
        assert!(stronger > coherent && coherent > scattered);
        assert!(
            relevance(&query, &words("queue cancel"), &aliases(&["receipt"])).unwrap()
                > stronger
        );
    }

    #[test]
    fn repeated_aliases_and_terms_do_not_inflate_score() {
        let query = words("queue receipt");
        let baseline = relevance(&query, &words("queue"), &aliases(&["queue receipt"]));
        let topic = words("queue queue queue");
        let keys = vec![words("receipt queue queue receipt"); MAX_KEYS];
        assert_eq!(relevance(&query, &topic, &keys), baseline);
        assert_eq!(
            relevance(&words("queue receipt queue"), &topic, &keys),
            None
        );
        assert_eq!(
            relevance(&words("queue queue"), &topic, &keys),
            None
        );
    }

    #[test]
    fn english_and_russian_negation_do_not_become_positive_terms() {
        for exclusion in [
            "no", "not", "NOT", "never", "without", "exclude", "excluding", "except", "avoid",
            "dont", "cannot", "cant", "neither", "nor", "не", "НЕ", "нет", "без", "кроме",
            "исключи", "исключить", "избегай", "избежать", "никогда", "ни",
        ] {
            let query = vec![String::from("queue"), exclusion.to_owned()];
            assert_eq!(relevance(&query, &query, &[]), None);
        }
    }

    #[test]
    fn exact_normalized_russian_terms_are_supported() {
        let query = words("очередь отмена квитанция");
        let topic = words("очередь");
        let keys = aliases(&["отмена", "квитанция подтверждение"]);
        assert_eq!(relevance(&query, &topic, &keys), Some(18));
        assert_eq!(
            relevance(&query, &topic, &aliases(&["отмена", "квитанции"])),
            None
        );
        assert!(relevance(
            &words("контроль безопасность"),
            &words("контроль"),
            &aliases(&["безопасность"])
        )
        .is_some());
    }

    #[test]
    fn bounds_and_invalid_normalized_terms_fail_closed() {
        let query: Vec<_> = (0..MAX_QUERY_TERMS).map(|id| format!("term{id}")).collect();
        assert_eq!(relevance(&query, &query, &[query.clone()]), Some(205));
        let mut too_many = query.clone();
        too_many.push(String::from("extra"));
        assert_eq!(relevance(&too_many, &too_many, &[]), None);
        assert_eq!(relevance(&[], &query, &[]), None);
        assert_eq!(relevance(&words("term0"), &query, &[]), None);

        let query = words("queue receipt");
        assert_eq!(
            relevance(&query, &query, &vec![words("queue receipt"); 29]),
            Some(35)
        );
        assert_eq!(
            relevance(&query, &query, &vec![words("queue receipt"); 30]),
            None
        );
        let mut topic = vec![String::from("queue"); MAX_ROUTE_TERMS - 1];
        topic.push(String::from("receipt"));
        assert!(relevance(&query, &topic, &[]).is_some());
        topic.push(String::from("extra"));
        assert_eq!(relevance(&query, &topic, &[]), None);
        assert_eq!(relevance(&query, &query, &[topic]), None);
        for term in [
            String::new(),
            "a".repeat(MAX_TERM_BYTES + 1),
            String::from("bad term"),
            String::from("../path"),
        ] {
            let invalid = vec![String::from("queue"), term];
            assert_eq!(relevance(&invalid, &invalid, &[]), None);
            assert_eq!(relevance(&query, &query, &[invalid]), None);
        }
    }

    #[test]
    fn query_topic_and_alias_order_do_not_change_rank() {
        let mut query = words("queue cancel receipt");
        let mut topic = words("queue receipt");
        let mut keys = aliases(&["cancel queue", "receipt cancel queue", "queue"]);
        let original = relevance(&query, &topic, &keys).unwrap();
        query.reverse();
        topic.reverse();
        keys.reverse();
        for key in &mut keys {
            key.reverse();
        }
        assert_eq!(relevance(&query, &topic, &keys), Some(original));
    }
}
