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
    fn matches(&self, phrase: &str, folder: Option<(&str, bool)>) -> bool {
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
        let Some((noun, group_only)) = folder else {
            return false;
        };
        if group_only && self.action != "group_equal_bytes" {
            return false;
        }
        self.aliases_en.contains(&noun) || self.aliases_ru.contains(&noun)
    }
}

// The folder verbs and optional location suffixes are common to all folder
// vocabularies. Group remains an explicit duplicate-only verb.
fn folder_noun(phrase: &str) -> Option<(&str, bool)> {
    let ordinary = [
        "find ",
        "show ",
        "list ",
        "найди ",
        "покажи ",
        "выведи ",
        "перечисли ",
    ]
    .iter()
    .find_map(|verb| phrase.strip_prefix(verb));
    let (noun, group_only) = match ordinary {
        Some(noun) => (noun, false),
        None => (
            phrase
                .strip_prefix("group ")
                .or_else(|| phrase.strip_prefix("сгруппируй "))?,
            true,
        ),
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
    Some((noun.strip_prefix("the ").unwrap_or(noun), group_only))
}

// Called only after the control-character guard. In accepted ASCII input,
// spaces are the only whitespace. Keep canonical lowercase ASCII borrowed;
// other phrases need at most one whitespace buffer, not a Vec of word slices.
// Unicode still goes through str::to_lowercase, not per-character casing:
// context-sensitive mappings (e.g. final sigma) must remain unchanged.
fn normalized(brief: &str) -> Cow<'_, str> {
    let trimmed = brief.trim();
    let ascii = trimmed.is_ascii();
    let compact = !trimmed.contains("  ")
        && (ascii || !trimmed.chars().any(|c| c != ' ' && c.is_whitespace()));
    if compact {
        return if ascii {
            if trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
                Cow::Owned(trimmed.to_ascii_lowercase())
            } else {
                Cow::Borrowed(trimmed)
            }
        } else {
            Cow::Owned(trimmed.to_lowercase())
        };
    }
    let mut text = String::with_capacity(trimmed.len());
    for word in trimmed.split_whitespace() {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(word);
    }
    if ascii {
        text.make_ascii_lowercase();
        Cow::Owned(text)
    } else {
        Cow::Owned(text.to_lowercase())
    }
}

/// A whole-utterance match proposes one registered skill. Do not recover by dropping
/// extra clauses, paths, quoted operands, negations or exclusions.
pub(crate) fn resolve(brief: &str) -> Option<&'static Skill> {
    if brief.len() > 768 || brief.chars().any(|c| c.is_control()) {
        return None;
    }
    let text = normalized(brief);
    let phrase = text.strip_suffix(['.', '!', '?']).unwrap_or(&text);
    let folder = folder_noun(phrase);
    let mut matched = SKILLS.iter().filter(|skill| {
        vocabulary(skill.operation).is_some_and(|words| words.matches(phrase, folder))
    });
    let skill = matched.next()?;
    matched.next().is_none().then_some(skill)
}

pub(super) fn normalized_output(brief:&str)->Option<String>{
    if brief.len() > 768 || brief.chars().any(|c| c.is_control()) {
        return None;
    }
    let text = normalized(brief);
    Some(text.to_string())
}

pub(super) fn phrases() -> Vec<(Operation,String)> {
    let mut out=Vec::new();
    for skill in SKILLS {
        let Some(v)=vocabulary(skill.operation) else { continue; };
        if skill.operation==Operation::PreviewShelfPng {
            for (frames,names) in [(PNG_EN,v.aliases_en),(PNG_RU,v.aliases_ru)] {
                for frame in frames {for name in names {for punct in ["",".","!","?"] {
                    out.push((skill.operation,format!("{}{}",frame.replace("{item}",name),punct)));
                }}}
            }
        } else {
            for alias in v.aliases_en.iter().chain(v.aliases_ru) {
                for verb in ["find ","show ","list ","найди ","покажи ","выведи ","перечисли ","group ","сгруппируй "] {
                    if (verb=="group "||verb=="сгруппируй ") && skill.operation!=Operation::FindDuplicateContent {continue}
                    for article in ["","the "] {for suffix in [""," in this folder"," here"," в этой папке"," здесь"," тут"] {
                        for punct in ["",".","!","?"] {out.push((skill.operation,format!("{verb}{article}{alias}{suffix}{punct}")));}
                    }}
                }
            }
            for q in v.questions { for punct in ["",".","!","?"] {out.push((skill.operation,format!("{q}{punct}")));}}
        }
    }
    out
}
pub(super) fn negatives() -> Vec<&'static str> {
    SKILLS.iter().filter_map(|s|vocabulary(s.operation)).flat_map(|v|v.negative_examples.iter().copied()).collect()
}
