//! The FTS5 query for a search text. Every term becomes one string literal with
//! its quotes doubled, followed by a prefix star, and the terms are joined with
//! AND. NEAR, `*`, `-`, `:`, parentheses, `OR` and a lone quote are therefore
//! ordinary characters; the whole expression is then bound as one parameter.

use wl_backend_api::SearchText;

/// NUL ends a string for SQLite, so it is dropped from a term. `None` when no
/// term has a letter or a digit: such a term tokenises to nothing, and a search
/// for nothing finds nothing.
pub(super) fn match_expression(text: &SearchText) -> Option<String> {
    let terms: Vec<String> = text
        .as_str()
        .split_whitespace()
        .map(|term| term.replace('\0', ""))
        .filter(|term| term.chars().any(char::is_alphanumeric))
        .map(|term| format!("\"{}\"*", term.replace('"', "\"\"")))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" AND "))
}
