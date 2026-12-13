//! Discovery is descriptive only. No path, capability or command comes from the vocabulary.
use super::{Operation, Skill, SKILLS};
use serde::Serialize;

pub(crate) const MAX_FILES: usize = 16;
pub(crate) const MAX_ENTRIES: usize = 128;
pub(crate) const MAX_NAME_BYTES: usize = 80;
pub(crate) const MAX_COMPARISON_BYTES: u64 = 1024 * 1024;

#[derive(Serialize)]
pub(super) struct Vocabulary {
    action: &'static str,
    aliases_en: &'static [&'static str],
    aliases_ru: &'static [&'static str],
    questions: &'static [&'static str],
    examples: &'static [&'static str],
    negative_examples: &'static [&'static str],
}

pub(super) fn vocabulary(operation: Operation) -> Option<Vocabulary> {
    Some(match operation {
        Operation::FindLargest => Vocabulary {
            action: "rank_by_bytes",
            aliases_en: &[
                "largest file",
                "largest files",
                "biggest file",
                "biggest files",
            ],
            aliases_ru: &[
                "самый большой файл",
                "самые большие файлы",
                "самый крупный файл",
                "самые крупные файлы",
                "самый тяжёлый файл",
                "самый тяжелый файл",
            ],
            questions: &[
                "какой файл самый большой",
                "which files are the largest",
                "какой файл здесь самый большой",
                "что здесь больше всего весит",
            ],
            examples: &["Show the largest files", "Какой файл самый большой?"],
            negative_examples: &["Show the largest folder", "Самый большой лог за сегодня"],
        },
        Operation::FindEmpty => Vocabulary {
            action: "filter_zero_bytes",
            aliases_en: &[
                "empty files",
                "zero-byte files",
                "zero byte files",
                "0 byte files",
            ],
            aliases_ru: &[
                "пустые файлы",
                "файлы нулевого размера",
                "файлы размером 0 байт",
                "zero-byte файлы",
                "файлы по 0 байт",
            ],
            questions: &[],
            examples: &["Find empty files", "Покажи пустые файлы"],
            negative_examples: &["Remove empty files", "Покажи пустые папки"],
        },
        Operation::FindDuplicateContent => Vocabulary {
            action: "group_equal_bytes",
            aliases_en: &[
                "duplicates",
                "duplicate files",
                "identical files",
                "exact duplicates",
                "duplicate contents",
                "files with identical contents",
            ],
            aliases_ru: &[
                "дубликаты",
                "точные дубликаты",
                "одинаковые файлы",
                "дубликаты файлов",
                "файлы с одинаковым содержимым",
            ],
            questions: &[],
            examples: &["Find exact duplicates", "Найди дубликаты файлов"],
            negative_examples: &["Find duplicate names", "Сгруппируй похожие фотографии"],
        },
        _ => return None,
    })
}

pub(super) fn describe(skill: &Skill) -> Option<serde_json::Value> {
    let words = vocabulary(skill.operation)?;
    Some(serde_json::json!({
        "schema":"reflexcore.skill.semantic.v1",
        "vocabulary":words,
        "object_types":["selected_local_folder"],
        "parameters":[{"name":"folder","type":"absolute_local_directory","required":true,"source":"explicit_selection_or_path"}],
        "environment":"windows_local_drive",
        "availability":"requires_fresh_folder_selection",
        "foreground":"operator_selection_only",
        "reads_content":skill.operation == Operation::FindDuplicateContent,
        "recursive":false,
        "limits":{"files":MAX_FILES,"entries":MAX_ENTRIES,"name_utf8_bytes":MAX_NAME_BYTES,
            "equal_size_comparison_bytes":if skill.operation == Operation::FindDuplicateContent { MAX_COMPARISON_BYTES } else { 0 }},
        "cancellation":"owner_eof_or_global_stop",
        "recovery":"select_again_and_reverify",
        "reversibility":"no_writes",
        "compatibility":"pinned_direct_file_inventory_v1"
    }))
}

impl Vocabulary {
    fn matches(&self, phrase: &str) -> bool {
        if self.questions.contains(&phrase) {
            return true;
        }
        let Some(noun) = [
            "find ",
            "show ",
            "list ",
            "найди ",
            "покажи ",
            "выведи ",
            "перечисли ",
        ]
        .iter()
        .find_map(|verb| phrase.strip_prefix(verb))
        .or_else(|| {
            if self.action == "group_equal_bytes" {
                phrase
                    .strip_prefix("group ")
                    .or_else(|| phrase.strip_prefix("сгруппируй "))
            } else {
                None
            }
        }) else {
            return false;
        };
        let noun = [
            " in this folder",
            " here",
            " в этой папке",
            " здесь",
            " тут",
        ]
        .iter()
        .find_map(|suffix| noun.strip_suffix(suffix))
        .unwrap_or(noun);
        let noun = noun.strip_prefix("the ").unwrap_or(noun);
        self.aliases_en.contains(&noun) || self.aliases_ru.contains(&noun)
    }
}

/// A whole-utterance match proposes one registered skill. Do not recover by dropping
/// extra clauses, paths, quoted operands, negations or exclusions.
pub(crate) fn resolve(brief: &str) -> Option<&'static Skill> {
    if brief.len() > 768 || brief.chars().any(|c| c.is_control()) {
        return None;
    }
    let text = brief
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let phrase = text.strip_suffix(['.', '!', '?']).unwrap_or(&text);
    let mut matched = SKILLS
        .iter()
        .filter(|skill| vocabulary(skill.operation).is_some_and(|words| words.matches(phrase)));
    let skill = matched.next()?;
    matched.next().is_none().then_some(skill)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_examples_bind_one_implementation_and_reject_negative_examples() {
        let mut count = 0;
        for skill in SKILLS {
            let Some(words) = vocabulary(skill.operation) else {
                continue;
            };
            count += 1;
            for example in words.examples {
                let found = resolve(example).expect("registered example");
                assert_eq!((found.id, found.version), (skill.id, skill.version));
                assert_eq!(found.catalog_entry()["permission"], "read_selected_folder");
            }
            for negative in words.negative_examples {
                assert!(resolve(negative).is_none());
            }
        }
        assert_eq!(count, 3);
    }

    #[test]
    fn accepts_complete_phrases_only() {
        for (request, expected) in [
            ("Show the largest file here.", Operation::FindLargest),
            ("Покажи zero-byte файлы здесь.", Operation::FindEmpty),
            (
                "Group duplicates in this folder.",
                Operation::FindDuplicateContent,
            ),
        ] {
            assert_eq!(resolve(request).unwrap().operation, expected);
        }
        for brief in [
            "Don't show empty files",
            "Удали одинаковые файлы",
            "Покажи не пустые файлы",
            "Find largest files except doc.txt",
            "Find empty files and send a report",
            "Find file \"empty files\"",
            "List\u{202e} empty files",
            "show\nempty files",
            "Find empty files under C:\\",
            "Сгруппируй пустые файлы",
        ] {
            assert!(resolve(brief).is_none(), "{brief}");
        }
    }
}
