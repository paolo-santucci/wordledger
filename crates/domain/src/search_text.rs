//! The text a user searches for, normalised and bounded. It carries no SQL or
//! full-text syntax: operators, quotes and wildcards are ordinary characters, and
//! the store that runs the search owns the escaping.

use std::fmt;

use unicode_normalization::UnicodeNormalization;

const MAX_CHARS: usize = 256;
const MAX_TERMS: usize = 16;

/// Search text that is empty, too long or has too many terms. Adapters map it to
/// `SEARCH_QUERY_INVALID`. The message never echoes the rejected text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchTextError;

impl fmt::Display for SearchTextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid search text")
    }
}

impl std::error::Error for SearchTextError {}

/// NFC-normalised, trimmed text of 1..=256 characters with at most 16
/// whitespace-separated terms.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SearchText(String);

impl SearchText {
    pub fn new(text: &str) -> Result<Self, SearchTextError> {
        let normalised: String = text.nfc().collect();
        let trimmed = normalised.trim();
        let within_bounds = (1..=MAX_CHARS).contains(&trimmed.chars().count())
            && trimmed.split_whitespace().count() <= MAX_TERMS;
        if within_bounds {
            Ok(Self(trimmed.to_owned()))
        } else {
            Err(SearchTextError)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The whitespace-separated terms, verbatim: quotes, `OR` and `*` are plain text.
    pub fn terms(&self) -> impl Iterator<Item = &str> {
        self.0.split_whitespace()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(text: &str) -> Vec<String> {
        SearchText::new(text)
            .expect("valid")
            .terms()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn fr_other_01_search_text() {
        let composed = SearchText::new("Cafe\u{301}").expect("valid");
        assert_eq!(composed.as_str(), "Caf\u{e9}");
        assert_eq!(composed.as_str().chars().count(), 4);

        assert_eq!(SearchText::new(" \t\n "), Err(SearchTextError));
        assert_eq!(SearchText::new(""), Err(SearchTextError));
        assert!(SearchText::new(&"a".repeat(256)).is_ok());
        assert_eq!(SearchText::new(&"a".repeat(257)), Err(SearchTextError));

        let sixteen = ["t"; 16].join(" ");
        assert!(SearchText::new(&sixteen).is_ok());
        let seventeen = ["t"; 17].join(" ");
        assert_eq!(SearchText::new(&seventeen), Err(SearchTextError));

        assert_eq!(terms(r#""a" OR b*"#), ["\"a\"", "OR", "b*"]);
    }

    #[test]
    fn length_counts_characters_after_normalisation() {
        // 256 decomposed letters compose to 256 characters, not 512.
        let decomposed = "e\u{301}".repeat(256);
        assert_eq!(
            SearchText::new(&decomposed)
                .expect("valid")
                .as_str()
                .chars()
                .count(),
            256
        );
    }

    #[test]
    fn surrounding_and_inner_whitespace_is_dropped_from_terms() {
        assert_eq!(terms("  acme \t srl  "), ["acme", "srl"]);
    }

    #[test]
    fn error_message_does_not_echo_input() {
        assert_eq!(SearchTextError.to_string(), "invalid search text");
    }
}
