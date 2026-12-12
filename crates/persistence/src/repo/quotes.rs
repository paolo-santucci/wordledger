//! Not implemented yet: every method answers `Unsupported`.

use wl_application::{QuoteTx, StoredConversion, StoredQuote, StoredQuoteItem, query::Keyset};
use wl_backend_api::{BackendError, JobId, QuoteId, QuoteQuery, Result};

use crate::SqliteBusinessTx;

impl QuoteTx for SqliteBusinessTx<'_> {
    fn quote(&mut self, _id: QuoteId) -> Result<Option<StoredQuote>> {
        Err(BackendError::Unsupported)
    }

    fn list_quotes(
        &mut self,
        _query: &QuoteQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredQuote>> {
        Err(BackendError::Unsupported)
    }

    fn insert_quote(&mut self, _quote: &StoredQuote) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_quote(&mut self, _quote: &StoredQuote) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn items(&mut self, _quote: QuoteId) -> Result<Vec<StoredQuoteItem>> {
        Err(BackendError::Unsupported)
    }

    fn replace_items(&mut self, _quote: QuoteId, _items: &[StoredQuoteItem]) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn mark_converted(&mut self, _quote: QuoteId, _conversion: &StoredConversion) -> Result<bool> {
        Err(BackendError::Unsupported)
    }

    fn converted_jobs(&mut self, _quote: QuoteId) -> Result<Vec<JobId>> {
        Err(BackendError::Unsupported)
    }
}
