//! Word categories for Slovobot v1.7.0: built-in slang/toxic dictionaries,
//! word matching and per-message hit counting for rankings and the Taboo game.

use std::collections::{BTreeMap, BTreeSet};

/// Minimum token length kept from message text.
const MIN_TOKEN_LEN: usize = 2;
/// Targets of at least this length also match inflected forms by prefix.
const MIN_PREFIX_MATCH_LEN: usize = 4;
/// Extra characters an inflected token may gain over the target word.
const MAX_INFLECTION_CHARS: usize = 5;
/// Valid length bounds (in chars) for a normalized dictionary word.
const NORMALIZE_MIN_LEN: usize = 2;
const NORMALIZE_MAX_LEN: usize = 32;

/// A word category used by dictionaries, stats and the Taboo game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WordCategory {
    /// Profanity (built-in filter, not editable per chat).
    Mat,
    /// Internet slang: editable dictionary plus daily stats.
    Slang,
    /// Toxic words and insults: editable dictionary plus daily stats.
    Toxic,
    /// Top words of the current chat from `/top` (not stored in `word_category_stats`).
    Top,
}

impl WordCategory {
    /// Key stored in `word_category_stats.category`.
    pub const fn as_db(&self) -> Option<&'static str> {
        match self {
            Self::Mat => Some("mat"),
            Self::Slang => Some("slang"),
            Self::Toxic => Some("toxic"),
            Self::Top => None,
        }
    }

    /// Parse a user-provided argument (`/words_top slang`, `/taboo токсик`, ...).
    pub fn from_arg(arg: &str) -> Option<Self> {
        match arg.trim().to_lowercase().as_str() {
            "mat" | "мат" => Some(Self::Mat),
            "slang" | "сленг" => Some(Self::Slang),
            "toxic" | "токсик" | "токсичные" => Some(Self::Toxic),
            "top" | "топ" => Some(Self::Top),
            _ => None,
        }
    }

    /// Human-readable Russian title (safe for user-facing messages).
    pub const fn title_ru(&self) -> &'static str {
        match self {
            Self::Mat => "Мат",
            Self::Slang => "Сленг",
            Self::Toxic => "Токсик",
            Self::Top => "Топ-слова чата",
        }
    }
}

/// Built-in Russian internet slang, lowercase and already normalized.
pub const DEFAULT_SLANG_WORDS: &[&str] = &[
    "кринж",
    "имба",
    "база",
    "рофл",
    "чилл",
    "вайб",
    "скуф",
    "альтушка",
    "тред",
    "хайп",
    "пруф",
    "флекс",
    "тильт",
    "абьюз",
    "газлайт",
    "душнила",
    "жиза",
    "чел",
    "краш",
    "токсик",
    "нормис",
    "синк",
    "фича",
    "баг",
    "релиз",
    "деплой",
    "созвон",
    "фидбек",
    "инсайт",
    "триггер",
    "скам",
    "фейк",
    "мем",
    "тролль",
    "оффтоп",
];

/// Built-in non-profane Russian toxic words and insults, lowercase and already normalized.
pub const DEFAULT_TOXIC_WORDS: &[&str] = &[
    "тупой",
    "дебил",
    "идиот",
    "клоун",
    "бездарь",
    "лох",
    "нытик",
    "тормоз",
    "бесишь",
    "заткнись",
    "отвали",
    "бред",
    "чушь",
    "позор",
    "убогий",
    "дурак",
    "придурок",
    "бестолочь",
    "дичь",
    "треш",
    "дно",
    "фуфло",
    "криворукий",
    "школота",
    "хейтер",
];

/// Normalize a dictionary word: trim surrounding punctuation, lowercase,
/// fold yo to ye. Returns `None` when the result is not a valid word
/// (empty, contains spaces, or length outside 2..=32 chars).
pub fn normalize_word(raw: &str) -> Option<String> {
    let trimmed = raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '-');
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        match ch {
            'Ё' | 'ё' => out.push('е'),
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    let len = out.chars().count();
    if (NORMALIZE_MIN_LEN..=NORMALIZE_MAX_LEN).contains(&len) {
        Some(out)
    } else {
        None
    }
}

/// Tokenize text without dropping Russian stop words so custom Taboo words
/// like «спасибо», «ладно», «короче» still match. Still skips URLs, slash
/// commands and `@mentions`.
fn extract_tokens(text: &str) -> BTreeMap<String, i64> {
    let mut counts = BTreeMap::new();
    for raw in text.split_whitespace() {
        let lower = raw.to_lowercase();
        if lower.starts_with('/')
            || lower.starts_with('@')
            || lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("www.")
            || lower.starts_with("t.me/")
        {
            continue;
        }
        // Split on non-word punctuation inside a whitespace token (e.g. "кринж,дебил").
        for part in raw.split(|c: char| !c.is_alphanumeric() && c != '-') {
            if let Some(norm) = normalize_word(part)
                && norm.chars().count() >= MIN_TOKEN_LEN
            {
                *counts.entry(norm).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// True when a tokenized message word matches the normalized target word:
/// exact match, or prefix match for inflected forms when the target is at
/// least `MIN_PREFIX_MATCH_LEN` chars long (Russian case endings).
fn token_matches(token: &str, target: &str) -> bool {
    if token == target {
        return true;
    }
    let target_len = target.chars().count();
    target_len >= MIN_PREFIX_MATCH_LEN
        && token.chars().count() <= target_len + MAX_INFLECTION_CHARS
        && token.starts_with(target)
}

/// First word from `words` found in the message text (returned in its
/// normalized form), or `None`.
pub fn match_category_words(text: &str, words: &[String]) -> Option<String> {
    let tokens = extract_tokens(text);
    if tokens.is_empty() {
        return None;
    }
    for raw in words {
        let Some(target) = normalize_word(raw) else {
            continue;
        };
        if tokens.keys().any(|token| token_matches(token, &target)) {
            return Some(target);
        }
    }
    None
}

/// Count occurrences of slang and toxic words in `text`: built-in
/// dictionaries merged with per-chat extras (duplicates are dropped).
/// Returns `(slang_hits, toxic_hits)`, saturating at `i32::MAX`.
pub fn count_category_hits(
    text: &str,
    slang_extra: &[String],
    toxic_extra: &[String],
) -> (i32, i32) {
    let tokens = extract_tokens(text);
    if tokens.is_empty() {
        return (0, 0);
    }
    let slang = merged_words(DEFAULT_SLANG_WORDS, slang_extra);
    let toxic = merged_words(DEFAULT_TOXIC_WORDS, toxic_extra);
    (count_hits(&tokens, &slang), count_hits(&tokens, &toxic))
}

/// Return the merged sorted list of words for an editable category.
pub fn merged_category_words(category: WordCategory, extra: &[String]) -> Vec<String> {
    let defaults = match category {
        WordCategory::Slang => DEFAULT_SLANG_WORDS,
        WordCategory::Toxic => DEFAULT_TOXIC_WORDS,
        WordCategory::Mat | WordCategory::Top => &[],
    };
    merged_words(defaults, extra).into_iter().collect()
}

/// Normalized, deduplicated merge of a built-in list with per-chat extras.
fn merged_words(defaults: &[&str], extra: &[String]) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for w in defaults {
        if let Some(norm) = normalize_word(w) {
            set.insert(norm);
        }
    }
    for w in extra {
        if let Some(norm) = normalize_word(w) {
            set.insert(norm);
        }
    }
    set
}

/// Total occurrences of any target word in the token map.
fn count_hits(tokens: &BTreeMap<String, i64>, targets: &BTreeSet<String>) -> i32 {
    let mut hits = 0i32;
    for target in targets {
        let mut matched = 0i64;
        for (token, cnt) in tokens {
            if token_matches(token, target) {
                matched += *cnt;
            }
        }
        hits = hits.saturating_add(i32::try_from(matched).unwrap_or(i32::MAX));
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_validates_words() {
        assert_eq!(normalize_word("  Кринж! ").as_deref(), Some("кринж"));
        assert_eq!(normalize_word("Ёлка").as_deref(), Some("елка"));
        assert_eq!(normalize_word("..."), None);
        assert_eq!(normalize_word("a"), None);
        assert_eq!(normalize_word("one two"), None);
        assert_eq!(normalize_word(&"е".repeat(33)), None);
        assert!(
            DEFAULT_SLANG_WORDS
                .iter()
                .chain(DEFAULT_TOXIC_WORDS.iter())
                .all(|w| normalize_word(w).as_deref() == Some(w)),
            "built-in lists must be pre-normalized"
        );
    }

    #[test]
    fn matches_words_including_stopwords_and_skips_noise() {
        let words = vec![
            "кринж".to_string(),
            "дно".to_string(),
            "короче".to_string(),
            "спасибо".to_string(),
        ];
        assert_eq!(
            match_category_words("ну это просто кринж", &words).as_deref(),
            Some("кринж")
        );
        assert_eq!(
            match_category_words("это дно", &words).as_deref(),
            Some("дно")
        );
        assert_eq!(
            match_category_words("короче, спасибо!", &words).as_deref(),
            Some("короче")
        );
        assert_eq!(
            match_category_words("/stat https://t.me/x @user", &words),
            None
        );
        assert_eq!(
            match_category_words("типа скуфович", &["скуф".to_string()]).as_deref(),
            Some("скуф")
        );
    }

    #[test]
    fn counts_hits_per_category() {
        assert_eq!(
            count_category_hits("кринж и кринж, дебил", &[], &[]),
            (2, 1)
        );
        assert_eq!(
            count_category_hits("крутой кастом", &["крутой".to_string()], &[]),
            (1, 0)
        );
        assert_eq!(
            count_category_hits("https://example.com кринж", &[], &[]),
            (1, 0)
        );
        assert_eq!(
            count_category_hits("полный дебилы вокруг", &[], &["дебил".to_string()]),
            (0, 1)
        );
    }

    #[test]
    fn category_aliases_roundtrip() {
        assert_eq!(WordCategory::from_arg("SLANG"), Some(WordCategory::Slang));
        assert_eq!(WordCategory::from_arg("токсик"), Some(WordCategory::Toxic));
        assert_eq!(WordCategory::from_arg("топ"), Some(WordCategory::Top));
        assert_eq!(WordCategory::from_arg("мат"), Some(WordCategory::Mat));
        assert_eq!(WordCategory::from_arg("мусор"), None);
        assert_eq!(WordCategory::Mat.as_db(), Some("mat"));
        assert_eq!(WordCategory::Slang.as_db(), Some("slang"));
        assert_eq!(WordCategory::Toxic.as_db(), Some("toxic"));
        assert_eq!(WordCategory::Top.as_db(), None);
    }
}
