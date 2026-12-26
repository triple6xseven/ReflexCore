//! Stable key for directory and entry names in both metadata stores.
pub(super) fn fold(text: &str) -> String {
    // Preserve original spellings. Use a simple, locale-independent uppercase
    // key, without folding one code point into an unrelated multi-letter name.
    text.chars()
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
