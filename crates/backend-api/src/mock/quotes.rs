//! The quote operations of the mock.

use super::*;

impl QuoteBackend for MockBackend {
    listed! {
        fn list_quotes(q: &QuoteQuery, p: &PageRequest) -> Page<QuoteRow>;
    }

    by_id! {
        fn quote(id: QuoteId) -> QuoteView;
        fn clone_quote(id: QuoteId, key: Option<&IdempotencyKey>) -> QuoteView;
    }

    by_revision! {
        fn update_quote(id: QuoteId, rev: i64, p: &QuotePatch) -> QuoteView;
        fn decide_quote(id: QuoteId, rev: i64, d: QuoteDecision) -> QuoteView;
        fn convert_quote(id: QuoteId, rev: i64, to: ConversionTarget, key: Option<&IdempotencyKey>) -> ConversionView;
    }

    scripted! {
        fn create_quote(r: &NewQuote, key: Option<&IdempotencyKey>) -> QuoteView;
    }
}
