use std::path::Path;
pub fn observation_names<'a>(
    paths: impl IntoIterator<Item = &'a str>,
) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let mut parents = std::collections::HashSet::new();
    for name in paths {
        names.insert(name.to_owned());
        for parent in Path::new(name).ancestors().skip(1) {
            let spelling = parent.as_os_str();
            if parents.contains(spelling) {
                continue;
            }
            // Bound the memo even when every input has a different parent.
            // Each uncached parent still produces the same names below.
            if parents.len() < 64 {
                parents.insert(spelling);
            }
            for instruction in ["AGENTS.md", "AGENTS.override.md"] {
                names.insert(
                    parent
                        .join(instruction)
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                );
            }
        }
    }
    names
}


#[cfg(test)]
mod revision_inventory_tests {
    use super::*;

    #[test]
    fn exact_parent_spellings_and_overflow_match_previous_inventory() {
        let mut input: Vec<_> = (0..384)
            .map(|i| format!("src/owned{}/nested{}/file{i}.rs", i % 8, i % 4))
            .collect();
        input.extend((0..128).map(|i| format!("unique{i}/fixture.rs")));
        input.extend(["a//b/./file", "a/b/file", "a/../b/file", "a\\b/file",
            "C:\\fixture\\file", "", "🧪/fixture"].map(str::to_owned));
        let mut expected = std::collections::BTreeSet::new();
        for name in &input {
            expected.insert(name.clone());
            for parent in Path::new(name).ancestors().skip(1) {
                for instruction in ["AGENTS.md", "AGENTS.override.md"] {
                    expected.insert(parent.join(instruction).to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"));
                }
            }
        }
        assert_eq!(observation_names(input.iter().map(String::as_str)), expected);
    }
}
