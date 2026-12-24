//! Discovery is descriptive only. No path, capability or command comes from the vocabulary.
use super::{Operation, Skill, SKILLS};
use serde::Serialize;
use std::borrow::Cow;

pub(crate) const MAX_FILES: usize = 16;
pub(crate) const MAX_ENTRIES: usize = 128;
pub(crate) const MAX_NAME_BYTES: usize = 80;
pub(crate) const MAX_COMPARISON_BYTES: u64 = 1024 * 1024;

// Each slot accepts a complete registered noun phrase, never an arbitrary
// operand. Only the operator's Shelf selection can supply a file.
const PNG_EN: &[&str] = &[
    "preview {item} as png",
    "preview {item} to png",
    "show the png preview for {item}",
    "convert {item} to png",
    "prepare a png from {item}",
];
const PNG_RU: &[&str] = &[
    "предпросмотр {item} в png",
    "покажи предпросмотр {item} в png",
    "покажи превью {item} в png",
    "подготовь png из {item}",
    "преобразуй {item} в png",
    "переведи {item} в png",
    "конвертируй {item} в png",
];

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
        Operation::PreviewShelfPng => Vocabulary {
            action: "preview_shelf_png",
            aliases_en: &[
                "webp",
                "this webp",
                "this shelf webp",
                "shelf webp",
                "selected webp",
                "the selected webp",
                "the selected shelf webp",
            ],
            aliases_ru: &[
                "webp",
                "этот webp",
                "этого webp",
                "выбранный webp",
                "выбранного webp",
                "webp из shelf",
                "этот webp из shelf",
                "этого webp из shelf",
                "выбранный webp из shelf",
                "выбранного webp из shelf",
            ],
            questions: &[],
            examples: &[
                "Preview this Shelf WebP as PNG",
                "Подготовь PNG из выбранного WebP",
            ],
            negative_examples: &["Convert this JPEG to PNG", "Переведи все WebP в PNG"],
        },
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
    if skill.operation == Operation::PreviewShelfPng {
        return Some(serde_json::json!({
            "schema":"reflexcore.skill.semantic.v1",
            "vocabulary":words, "patterns":{"en":PNG_EN, "ru":PNG_RU},
            "object_types":["selected_shelf_webp"],
            "parameters":[
                {"name":"image","type":"webp","required":true,"source":"shelf_transfer_to_batch"},
                {"name":"folder","type":"absolute_local_directory","required":true,"source":"batch_output_folder"}
            ],
            "environment":"windows_local_drive", "availability":"requires_batch_selection",
            "foreground":"operator_selection_only", "reads_content":true, "recursive":false,
            "limits":{"files":1}, "cancellation":"owner_eof_or_global_stop",
            "recovery":"select_again_and_reverify", "reversibility":"preview_only",
            "compatibility":"pinned_shelf_and_batch_proof_v1", "conversion":"separate_batch_confirmation"
        }));
    }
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
        if self.action == "preview_shelf_png" {
            return [(PNG_EN, self.aliases_en), (PNG_RU, self.aliases_ru)]
                .iter()
                .any(|(frames, names)| {
                    frames.iter().any(|frame| {
                        let Some((verb, tail)) = frame.split_once("{item}") else {
                            return false;
                        };
                        phrase
                            .strip_prefix(verb)
                            .and_then(|rest| rest.strip_suffix(tail))
                            .is_some_and(|item| names.contains(&item))
                    })
                });
        }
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

// Preserve Unicode whitespace and whole-string lowercasing semantics;
// avoid a vector of word slices and a second allocation on ASCII input.
fn normalized_brief(brief: &str) -> Option<Cow<'_, str>> {
    if brief.len() > 768 {
        return None;
    }
    // A canonical ASCII brief already has the desired normalization.
    // Reject controls (including DEL) and distinguish repeated/edge spaces.
    if brief.is_ascii() {
        let mut canonical = !brief.starts_with(' ') && !brief.ends_with(' ');
        let mut previous_space = false;
        for byte in brief.bytes() {
            if byte.is_ascii_control() {
                return None;
            }
            let space = byte == b' ';
            canonical &= !byte.is_ascii_uppercase() && !(previous_space && space);
            previous_space = space;
        }
        if canonical {
            return Some(Cow::Borrowed(brief));
        }
    } else if brief.chars().any(|c| c.is_control()) {
        return None;
    }
    let mut text = String::with_capacity(brief.len());
    for part in brief.split_whitespace() {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(part);
    }
    if text.is_ascii() {
        text.make_ascii_lowercase();
        Some(Cow::Owned(text))
    } else {
        Some(Cow::Owned(text.to_lowercase()))
    }
}

/// A whole-utterance match proposes one registered skill. Do not recover by dropping
/// extra clauses, paths, quoted operands, negations or exclusions.
pub(crate) fn resolve(brief: &str) -> Option<&'static Skill> {
    let text = normalized_brief(brief)?;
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
    fn normalization_preserves_whole_utterance_and_unicode_exactly() {
        fn reference(brief: &str) -> Option<String> {
            if brief.len() > 768 || brief.chars().any(|c| c.is_control()) {
                return None;
            }
            Some(
                brief
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase(),
            )
        }
        let pieces = [
            "SHOW",
            " the ",
            "Покажи",
            " ТЯЖЁЛЫЙ ",
            "ΟΣ",
            " İ ",
            "\u{2003}",
            "\u{00a0}",
            ".",
            "\n",
            "\0",
            "😀",
            "",
        ];
        for a in pieces {
            for b in pieces {
                for c in pieces {
                    let text = format!("{a}{b}{c}");
                    assert_eq!(
                        normalized_brief(&text).as_deref(),
                        reference(&text).as_deref(),
                        "{text:?}"
                    );
                }
            }
        }
        for brief in [
            "A".repeat(768),
            "A".repeat(769),
            "Я".repeat(384),
            "Я".repeat(385),
        ] {
            assert_eq!(
                normalized_brief(&brief).as_deref(),
                reference(&brief).as_deref()
            );
        }
    }

    #[test]
    fn canonical_ascii_is_borrowed_and_other_inputs_keep_exact_semantics() {
        for brief in ["", "show empty files", "preview this shelf webp as png."] {
            assert!(
                matches!(normalized_brief(brief), Some(Cow::Borrowed(value)) if value == brief)
            );
        }
        for brief in [
            " show empty files",
            "show  empty files",
            "SHOW EMPTY FILES",
            "show empty files ",
        ] {
            assert!(
                matches!(normalized_brief(brief), Some(Cow::Owned(value)) if value == "show empty files")
            );
        }
        assert!(normalized_brief("show empty files\u{7f}").is_none());
    }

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
                let expected = if found.operation == Operation::PreviewShelfPng {
                    "review_selected_shelf_image"
                } else {
                    "read_selected_folder"
                };
                assert_eq!(found.catalog_entry()["permission"], expected);
            }
            for negative in words.negative_examples {
                assert!(resolve(negative).is_none());
            }
        }
        assert_eq!(count, 4);
    }

    #[test]
    fn accepts_complete_phrases_only() {
        for (request, expected) in [
            ("Show the largest file here.", Operation::FindLargest),
            ("Покажи zero-byte файлы здесь.", Operation::FindEmpty),
            (
                "Convert the selected Shelf WebP to PNG.",
                Operation::PreviewShelfPng,
            ),
            ("Покажи превью этого WebP в PNG", Operation::PreviewShelfPng),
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
            "Preview this WebP as PNG and open it",
            "Convert C:/sample.webp to PNG",
            "Не преобразуй этот WebP в PNG",
            "Переведи выбранный WebP из Shelf в PNG без подтверждения",
        ] {
            assert!(resolve(brief).is_none(), "{brief}");
        }
    }
}
