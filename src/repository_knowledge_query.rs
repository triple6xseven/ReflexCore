//! Literal input validation and deterministic lexical terms for the committed
//! repository knowledge catalogue. No paths are resolved, no files accessed,
//! and no query is treated as an instruction or pattern.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

fn russian(c: char) -> bool {
    matches!(c, 'А'..='Я' | 'а'..='я' | 'Ё' | 'ё')
}

/// Preserve the original ASCII query grammar and byte bound. Add only the
/// explicitly supported Russian alphabet; Unicode whitespace, controls,
/// formatting marks, wildcards, quotes and other alphabets remain invalid.
/// Unlike the legacy grammar, a query consisting solely of spaces is empty.
pub(super) fn valid(query: &str) -> bool {
    (1..=128).contains(&query.len())
        && query.chars().any(|c| c != ' ')
        && query.chars().all(|c| {
            c.is_ascii_alphanumeric() || russian(c) || matches!(c, ' ' | '-' | '_' | '.' | '/')
        })
}

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || russian(c)
}

fn alphabet(c: char) -> u8 {
    if c.is_ascii_alphabetic() {
        1
    } else if russian(c) {
        2
    } else {
        0
    }
}

// Request glue only. Keep semantic/technical terms, explicit negatives,
// without/без, and on/off: those distinctions can change the evidence sought.
fn stopword(term: &str) -> bool {
    matches!(
        term,
        "please" | "show" | "tell" | "find" | "me" | "where" | "what" | "how"
            | "the" | "a" | "an" | "of" | "for" | "to" | "in" | "about"
            | "is" | "are" | "do" | "does" | "can" | "could" | "would"
            | "which" | "this" | "that" | "and"
            | "пожалуйста" | "покажи" | "покажите" | "найди" | "найдите"
            | "расскажи" | "расскажите" | "объясни" | "объясните" | "мне"
            | "где" | "как" | "что" | "какой" | "какая" | "какие"
            | "про" | "об" | "о" | "в" | "во" | "на" | "из" | "для"
            | "с" | "со" | "по" | "это" | "этот" | "эта" | "и"
    )
}

// Reviewed explicit bilingual catalogue vocabulary, drawn from committed
// route topics/keys and core engineering nouns. Canonicals and variants are
// listed once: no generic stemming, suffix stripping or fuzzy expansion.
// Distinctions such as identity/identifier, verification/check/validation,
// approval/confirmation, cancellation/cancelled and stop/stopped survive.
// Ambiguous translations (packet/package, permission/resolution, stream/
// thread) deliberately have no Russian aliases here. "Windows" is also not
// singularized to "window", since the catalogue uses both senses.
const CONCEPTS: &[(&str, &[&str])] = &[
    ("queue", &[
        "queues", "очередь", "очереди", "очередей", "очередью",
        "очередям", "очередями", "очередях",
    ]),
    ("cache", &[
        "caches", "кэш", "кэша", "кэше", "кэшем", "кэши", "кэшей", "кеш",
        "кеша", "кеше", "кешем", "кеши", "кешей",
    ]),
    ("version", &[
        "versions", "версия", "версии", "версию", "версий", "версией",
        "версиям", "версиями", "версиях",
    ]),
    ("build", &[
        "builds", "сборка", "сборки", "сборку", "сборок", "сборкой",
        "сборке", "сборкам", "сборками", "сборках",
    ]),
    ("plugin", &[
        "plugins", "плагин", "плагина", "плагине", "плагином", "плагины",
        "плагинов", "плагину", "плагинам", "плагинами", "плагинах",
    ]),
    ("session", &[
        "sessions", "сессия", "сессии", "сессию", "сессий", "сессией",
        "сессиям", "сессиями", "сессиях",
    ]),
    ("connection", &[
        "connections", "соединение", "соединения", "соединению",
        "соединением", "соединении", "соединений", "подключение",
        "подключения", "подключению", "подключением",
        "подключении", "подключений",
    ]),
    ("source", &[
        "sources", "источник", "источника", "источнике", "источнику",
        "источником", "источники", "источников", "источникам",
        "источниками", "источниках",
    ]),
    ("search", &[
        "searches", "поиск", "поиска", "поиске", "поиску", "поиском",
        "поиски", "поисков",
    ]),
    ("semantic", &[
        "семантический", "семантическая", "семантическое",
        "семантические", "семантического", "семантической",
        "семантических", "семантическому", "семантическим",
    ]),
    ("identity", &[
        "identities", "идентичность", "идентичности", "идентичностью",
        "идентичностей",
    ]),
    ("identifier", &[
        "identifiers", "идентификатор", "идентификатора",
        "идентификаторы", "идентификаторов", "идентификатору",
        "идентификатором", "идентификаторе",
    ]),
    ("branch", &[
        "branches", "ветка", "ветки", "веток", "ветку", "веткой", "ветке",
        "веткам", "ветками", "ветках", "ветвь", "ветви", "ветвей",
    ]),
    ("revision", &[
        "revisions", "ревизия", "ревизии", "ревизий", "ревизию",
        "ревизией", "ревизиям", "ревизиями", "ревизиях",
    ]),
    ("commit", &[
        "commits", "коммит", "коммита", "коммиту", "коммитом", "коммите",
        "коммиты", "коммитов",
    ]),
    ("repository", &[
        "repositories", "репозиторий", "репозитория", "репозиторию",
        "репозиторием", "репозитории", "репозиториев",
        "репозиториям",
    ]),
    ("worktree", &[
        "worktrees", "ворктри",
    ]),
    ("state", &[
        "states", "состояние", "состояния", "состоянию", "состоянием",
        "состоянии", "состояний", "состояниям", "состояниями",
        "состояниях",
    ]),
    ("task", &[
        "tasks", "задача", "задачи", "задачу", "задачей", "задач",
        "задачам", "задачами", "задачах",
    ]),
    ("process", &[
        "processes", "процесс", "процесса", "процессу", "процессом",
        "процессе", "процессы", "процессов",
    ]),
    ("runtime", &[
        "runtimes", "рантайм", "рантайма", "рантайму", "рантаймом",
        "рантайме", "рантаймы", "рантаймов",
    ]),
    ("worker", &[
        "workers", "воркер", "воркера", "воркеру", "воркером", "воркере",
        "воркеры", "воркеров",
    ]),
    ("supervisor", &[
        "supervisors", "супервизор", "супервизора", "супервизору",
        "супервизором", "супервизоры", "супервизоров",
    ]),
    ("memory", &[
        "memories", "память", "памяти", "памятью",
    ]),
    ("model", &[
        "models", "модель", "модели", "моделей", "моделью", "моделям",
        "моделями", "моделях",
    ]),
    ("skill", &[
        "skills", "навык", "навыка", "навыку", "навыком", "навыке",
        "навыки", "навыков", "навыкам", "навыками", "навыках",
    ]),
    ("verification", &[
        "verifications", "верификация", "верификации", "верификацию",
        "верификацией", "верификаций",
    ]),
    ("verified", &[
        "верифицированный", "верифицированная",
        "верифицированное", "верифицированные",
    ]),
    ("checked", &[
        "проверенный", "проверенная", "проверенное", "проверенные",
        "проверен", "проверена", "проверено", "проверены",
    ]),
    ("validation", &[
        "validations", "валидация", "валидации", "валидацию",
        "валидацией", "валидаций",
    ]),
    ("check", &[
        "checks", "проверка", "проверки", "проверку", "проверкой",
        "проверке", "проверок", "проверкам", "проверками",
        "проверках",
    ]),
    ("approval", &[
        "approvals", "одобрение", "одобрения", "одобрению", "одобрением",
        "одобрении", "одобрений",
    ]),
    ("authorization", &[
        "authorizations", "авторизация", "авторизации", "авторизацию",
        "авторизацией", "авторизаций",
    ]),
    ("admission", &[
        "admissions", "допуск", "допуска", "допуску", "допуском", "допуске",
        "допуски", "допусков",
    ]),
    ("confirmation", &[
        "confirmations", "подтверждение", "подтверждения",
        "подтверждению", "подтверждением", "подтверждении",
        "подтверждений",
    ]),
    ("confirmed", &[
        "подтвержденный", "подтвержденная", "подтвержденное",
        "подтвержденные", "подтвержден", "подтверждена",
        "подтверждено", "подтверждены",
    ]),
    ("receipt", &[
        "receipts", "квитанция", "квитанции", "квитанцию", "квитанцией",
        "квитанций",
    ]),
    ("cancellation", &[
        "cancellations", "отмена", "отмены", "отмену", "отменой", "отмене",
        "отменам", "отменами", "отменах",
    ]),
    ("cancel", &[
        "отменить",
    ]),
    ("cancelled", &[
        "canceled", "отменен", "отменена", "отменено", "отменены",
        "отмененный", "отмененная", "отмененное", "отмененные",
    ]),
    ("stop", &[
        "stops", "остановка", "остановки", "остановку", "остановкой",
        "остановке", "остановок", "остановкам", "остановками",
        "остановках", "остановить",
    ]),
    ("stopped", &[
        "остановлен", "остановлена", "остановлено", "остановлены",
        "остановленный", "остановленная", "остановленное",
        "остановленные",
    ]),
    ("recovery", &[
        "recoveries", "восстановление", "восстановления",
        "восстановлению", "восстановлением", "восстановлении",
        "восстановлений",
    ]),
    ("checkpoint", &[
        "checkpoints", "чекпоинт", "чекпоинта", "чекпоинты", "чекпоинтов",
    ]),
    ("rollback", &[
        "rollbacks", "откат", "отката", "откату", "откатом", "откате",
        "откаты", "откатов",
    ]),
    ("installation", &[
        "installations", "установка", "установки", "установку",
        "установкой", "установке", "установок", "инсталляция",
        "инсталляции",
    ]),
    ("installer", &[
        "installers", "установщик", "установщика", "установщику",
        "установщиком", "установщике", "установщики",
        "установщиков",
    ]),
    ("deployment", &[
        "deployments", "развертывание", "развертывания",
        "развертыванию", "развертыванием", "развертывании",
    ]),
    ("release", &[
        "releases", "релиз", "релиза", "релизу", "релизом", "релизе",
        "релизы", "релизов",
    ]),
    ("update", &[
        "updates", "обновление", "обновления", "обновлению",
        "обновлением", "обновлении", "обновлений",
    ]),
    ("file", &[
        "files", "файл", "файла", "файлу", "файлом", "файле", "файлы",
        "файлов", "файлам", "файлами", "файлах",
    ]),
    ("folder", &[
        "folders", "папка", "папки", "папку", "папкой", "папке", "папок",
        "папкам", "папками", "папках",
    ]),
    ("directory", &[
        "directories", "директория", "директории", "директорию",
        "директорией", "директорий",
    ]),
    ("catalog", &[
        "catalogue", "catalogs", "catalogues", "каталог", "каталога", "каталогу",
        "каталогом", "каталоге", "каталоги", "каталогов",
    ]),
    ("record", &[
        "records", "запись", "записи", "записей", "записью", "записям",
        "записями", "записях",
    ]),
    ("artifact", &[
        "artifacts", "артефакт", "артефакта", "артефакту", "артефактом",
        "артефакте", "артефакты", "артефактов",
    ]),
    ("evidence", &[
        "свидетельство", "свидетельства", "свидетельству",
        "свидетельством", "свидетельстве", "свидетельств",
    ]),
    ("proof", &[
        "proofs", "доказательство", "доказательства",
        "доказательству", "доказательством", "доказательстве",
        "доказательств",
    ]),
    ("observation", &[
        "observations", "наблюдение", "наблюдения", "наблюдению",
        "наблюдением", "наблюдении", "наблюдений",
    ]),
    ("observer", &[
        "observers", "наблюдатель", "наблюдателя", "наблюдателю",
        "наблюдателем", "наблюдатели", "наблюдателей",
    ]),
    ("witness", &[
        "witnesses", "свидетель", "свидетеля", "свидетелю", "свидетелем",
        "свидетели", "свидетелей",
    ]),
    ("frame", &[
        "frames", "кадр", "кадра", "кадру", "кадром", "кадре", "кадры",
        "кадров", "кадрам", "кадрами", "кадрах",
    ]),
    ("window", &[
        "окно", "окна", "окну", "окном", "окне", "окон", "окнам",
        "окнами", "окнах",
    ]),
    ("capture", &[
        "captures", "захват", "захвата", "захвату", "захватом", "захвате",
        "захваты", "захватов",
    ]),
    ("screen", &[
        "screens", "экран", "экрана", "экрану", "экраном", "экране",
        "экраны", "экранов",
    ]),
    ("preview", &[
        "previews", "предпросмотр", "предпросмотра", "предпросмотру",
        "предпросмотром", "предпросмотре", "превью",
    ]),
    ("text", &[
        "texts", "текст", "текста", "тексту", "текстом", "тексте",
        "тексты", "текстов",
    ]),
    ("counter", &[
        "counters", "счетчик", "счетчика", "счетчику", "счетчиком",
        "счетчике", "счетчики", "счетчиков",
    ]),
    ("descriptor", &[
        "descriptors", "дескриптор", "дескриптора", "дескриптору",
        "дескриптором", "дескрипторе", "дескрипторы",
        "дескрипторов",
    ]),
    ("schema", &[
        "schemas", "схема", "схемы", "схему", "схемой", "схеме", "схем",
    ]),
    ("error", &[
        "errors", "ошибка", "ошибки", "ошибку", "ошибкой", "ошибке",
        "ошибок",
    ]),
    ("hash", &[
        "hashes", "хеш", "хеша", "хешу", "хешем", "хеше", "хеши", "хешей",
        "хэш", "хэша", "хэшу", "хэшем", "хэше", "хэши", "хэшей",
    ]),
    ("provider", &[
        "providers", "провайдер", "провайдера", "провайдеру",
        "провайдером", "провайдере", "провайдеры", "провайдеров",
    ]),
    ("server", &[
        "servers", "сервер", "сервера", "серверу", "сервером", "сервере",
        "серверы", "серверов",
    ]),
    ("client", &[
        "clients", "клиент", "клиента", "клиенту", "клиентом", "клиенте",
        "клиенты", "клиентов",
    ]),
    ("limit", &[
        "limits", "лимит", "лимита", "лимиту", "лимитом", "лимите",
        "лимиты", "лимитов",
    ]),
    ("usage", &[
        "использование", "использования", "использованию",
        "использованием", "использовании",
    ]),
    ("performance", &[
        "производительность", "производительности",
        "производительностью",
    ]),
    ("latency", &[
        "latencies", "латентность", "латентности", "латентностью",
    ]),
    ("benchmark", &[
        "benchmarks", "бенчмарк", "бенчмарка", "бенчмарку", "бенчмарком",
        "бенчмарке", "бенчмарки", "бенчмарков",
    ]),
    ("training", &[
        "обучение", "обучения", "обучению", "обучением", "обучении",
    ]),
    ("evaluation", &[
        "evaluations", "оценивание", "оценивания", "оцениванию",
        "оцениванием", "оценивании",
    ]),
    ("calibration", &[
        "calibrations", "калибровка", "калибровки", "калибровку",
        "калибровкой", "калибровке",
    ]),
    ("experiment", &[
        "experiments", "эксперимент", "эксперимента", "эксперименту",
        "экспериментом", "эксперименте", "эксперименты",
        "экспериментов",
    ]),
    ("research", &[
        "исследование", "исследования", "исследованию",
        "исследованием", "исследовании", "исследований",
    ]),
    ("test", &[
        "tests", "тест", "теста", "тесту", "тестом", "тесте", "тесты",
        "тестов",
    ]),
    ("profile", &[
        "profiles", "профиль", "профиля", "профилю", "профилем", "профиле",
        "профили", "профилей",
    ]),
    ("overlay", &[
        "overlays", "оверлей", "оверлея", "оверлею", "оверлеем", "оверлее",
        "оверлеи", "оверлеев",
    ]),
    ("studio", &[
        "студия", "студии", "студию", "студией",
    ]),
    ("codex", &[
        "кодекс", "кодекса", "кодексу", "кодексом", "кодексе",
    ]),
];

fn concept(term: &str) -> Option<&'static str> {
    static INDEX: OnceLock<BTreeMap<&'static str, &'static str>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index = BTreeMap::new();
        for &(canonical, aliases) in CONCEPTS {
            index.insert(canonical, canonical);
            for &alias in aliases {
                index.insert(alias, canonical);
            }
        }
        index
    }).get(term).copied()
}

fn add_term(raw: &str, result: &mut BTreeSet<String>) {
    if raw.is_empty() {
        return;
    }
    let normalized: String = raw
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'ё' { 'е' } else { c })
        .collect();
    if !stopword(&normalized) {
        result.insert(concept(&normalized).unwrap_or(&normalized).to_owned());
    }
}

/// Sorted, deduplicated observable terms from a query or a catalogue key.
/// ASCII/Russian separators, camelCase, and acronym-to-word boundaries split
/// source symbols such as `MCPSourceState` into `mcp`, `source`, `state`.
/// The caller checks the query's 2..=12 unique term fallback budget; this
/// function never truncates an oversized query into a different search.
/// Inputs are bounded by the query and catalogue validation boundaries.
pub(super) fn terms(text: &str) -> Vec<String> {
    let mut result = BTreeSet::new();
    for word in text.split(|c| !word_char(c)).filter(|word| !word.is_empty()) {
        let mut start = 0;
        let mut previous: Option<char> = None;
        let mut chars = word.char_indices().peekable();
        while let Some((at, current)) = chars.next() {
            if let Some(prior) = previous {
                let different_alphabet =
                    alphabet(prior) != 0 && alphabet(current) != 0 && alphabet(prior) != alphabet(current);
                let mixed_case = current.is_uppercase()
                    && (prior.is_lowercase()
                        || prior.is_ascii_digit()
                        || (prior.is_uppercase()
                            && chars.peek().is_some_and(|(_, next)| {
                                next.is_lowercase() && alphabet(*next) == alphabet(current)
                            })));
                if different_alphabet || mixed_case {
                    add_term(&word[start..at], &mut result);
                    start = at;
                }
            }
            previous = Some(current);
        }
        add_term(&word[start..], &mut result);
    }
    result.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_ascii_grammar_and_literal_paths_are_preserved() {
        for b in 0u8..=127 {
            let query = format!("A{}Z", char::from(b));
            assert_eq!(valid(&query), b.is_ascii_alphanumeric() || b" -_./".contains(&b));
        }
        for query in ["tools/ReflexCore-Mcp.ps1", "../../src/file.rs", "  build cache  ", "../", ".", "---"] {
            assert!(valid(query)); // Literal catalogue search, not path resolution.
        }
        assert!(!valid(""));
        assert!(!valid("   "));
        assert_eq!(terms("../../src/file.rs"), ["file", "rs", "src"]);
        assert!(terms("---- ///").is_empty());
    }

    #[test]
    fn russian_alphabet_and_utf8_byte_bound_are_exact() {
        assert!(valid("АЯаяЁё Queue 01"));
        assert!(valid(&"я".repeat(64)));
        assert!(!valid(&"я".repeat(65)));
        assert!(valid(&format!("{}я", "x".repeat(126))));
        assert!(!valid(&format!("{}я", "x".repeat(127))));
        assert!(valid(&"a".repeat(128)));
        assert!(!valid(&"a".repeat(129)));
        for query in [
            "MCP\ncache", "MCP\tcache", "MCP\0cache", "cache\u{202e}source",
            "cache\u{200d}source", "cache\u{00a0}source", "query “cache”",
            "query \"cache\"", "query 'cache'", "cache*", "cache?",
            "cache\\plugin", "cache:plugin", "Україна", "білорусь",
            "е\u{308}", "é", "α", "検索", "cache—plugin",
        ] {
            assert!(!valid(query), "unexpected valid query: {query:?}");
        }
    }

    #[test]
    fn splits_paths_camel_case_and_acronyms_without_splitting_numbers() {
        assert_eq!(
            terms("tasks/Test-McpRuntimeDiscovery.ps1"),
            ["discovery", "mcp", "ps1", "runtime", "task", "test"]
        );
        assert_eq!(terms("MCPSourceState mcp_source_state"), ["mcp", "source", "state"]);
        assert_eq!(terms("getTaskResult URLPath JSON2Reader CS16 UIA"),
            ["cs16", "get", "json2", "path", "reader", "result", "task", "uia", "url"]);
        assert_eq!(terms("src/repository_knowledge.rs"), ["knowledge", "repository", "rs", "src"]);
        assert_eq!(terms("MCPочередь"), ["mcp", "queue"]);
        assert_ne!(terms("mсp"), terms("mcp")); // Cyrillic с is not Latin c.
    }

    #[test]
    fn request_glue_and_explicit_aliases_are_conservative() {
        assert_eq!(terms("Find the plugin cache please"), ["cache", "plugin"]);
        assert_eq!(terms("Пожалуйста найди кэша плагина"), ["cache", "plugin"]);
        assert_eq!(terms("Где версия сборки сессии источника"), ["build", "session", "source", "version"]);
        assert_eq!(terms("семантического поиска"), ["search", "semantic"]);
        assert_eq!(terms("Подключение Очереди"), ["connection", "queue"]);
        assert_eq!(terms("ЁЖ еж"), ["еж"]);
        assert_ne!(terms("очередность"), terms("очередь"));
        assert_ne!(terms("верный"), terms("версия"));
        assert_ne!(terms("поисковый"), terms("поиск"));
    }

    #[test]
    fn glossary_forms_have_one_normalized_non_glue_destination_each() {
        let mut seen = BTreeMap::new();
        for &(canonical, aliases) in CONCEPTS {
            assert!(canonical.bytes().all(|b| b.is_ascii_lowercase()));
            for form in std::iter::once(canonical).chain(aliases.iter().copied()) {
                assert!(valid(form));
                assert!(form.chars().all(word_char));
                assert!(seen.insert(form, canonical).is_none(), "conflicting form: {form}");
                assert_eq!(concept(form), Some(canonical));
                assert_eq!(terms(form), [canonical], "unreachable form: {form}");
                assert_eq!(terms(&form.to_uppercase()), [canonical], "case mismatch: {form}");
            }
        }
        assert!(seen.len() > 500);
        assert_eq!(terms("Кадров состояния Моделей памяти"), ["frame", "memory", "model", "state"]);
        assert_eq!(terms("branches revisions commits tasks"), ["branch", "commit", "revision", "task"]);
        assert_eq!(terms("Идентичности задач и ревизии ветки"), ["branch", "identity", "revision", "task"]);
        assert_eq!(terms("MCPКадра"), ["frame", "mcp"]);
        assert_eq!(terms("Windows window"), ["window", "windows"]);
    }

    #[test]
    fn negation_and_distinct_states_survive_and_long_term_lists_are_not_truncated() {
        assert_eq!(terms("MCP on"), ["mcp", "on"]);
        assert_eq!(terms("MCP off"), ["mcp", "off"]);
        assert_eq!(terms("not no never without cache"), ["cache", "never", "no", "not", "without"]);
        assert_eq!(terms("не нет без кэша"), ["cache", "без", "не", "нет"]);
        assert_ne!(terms("неверная версия"), terms("верная версия"));
        assert_ne!(terms("неподключение"), terms("подключение"));
        assert_ne!(terms("cancelled task"), terms("cancel task"));
        assert_ne!(terms("permission denied"), terms("permission granted"));
        assert_ne!(terms("отмена задачи"), terms("остановка задачи"));
        assert_ne!(terms("отмена задачи"), terms("отменён задачи"));
        assert_ne!(terms("остановки задач"), terms("остановлены задачи"));
        assert_ne!(terms("верификации"), terms("валидации"));
        assert_ne!(terms("проверенные"), terms("верифицированные"));
        assert_ne!(terms("подтверждение"), terms("одобрение"));
        assert_ne!(terms("неверифицированный"), terms("верифицированный"));
        let query = "one two three four five six seven eight nine ten eleven twelve thirteen";
        assert!(valid(query));
        assert_eq!(terms(query).len(), 13);
        assert!(terms("пожалуйста покажи мне").is_empty());
    }
}
