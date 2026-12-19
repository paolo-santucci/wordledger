//! The saved-view codec of the job and invoice lists.
//!
//! The text is the JSON the views service checks. This crate has no JSON
//! dependency, so the reading and the writing are the backend's
//! (`wl_backend_local`); this type only fits them to [`ViewCodec`]. A text the
//! backend refuses (too large, unknown field, wrong type) is "unreadable".

use wl_backend_api::{InvoiceQuery, JobQuery};
use wl_backend_local::{
    decode_invoice_query, decode_job_query, encode_invoice_query, encode_job_query,
};

use super::view_bar::{EncodedQuery, ViewCodec};

#[derive(Debug, Clone, Copy, Default)]
#[allow(
    dead_code,
    reason = "the saved-view bar that owns the codec is not drawn by any list yet"
)]
pub struct StoredQueryCodec;

impl ViewCodec<JobQuery> for StoredQueryCodec {
    fn encode(&self, query: &JobQuery) -> EncodedQuery {
        encode_job_query(query).map_or_else(|_| fallback(), fit)
    }

    fn decode(&self, filter: &str, sort: Option<&str>) -> Option<JobQuery> {
        decode_job_query(filter, sort).ok()
    }
}

impl ViewCodec<InvoiceQuery> for StoredQueryCodec {
    fn encode(&self, query: &InvoiceQuery) -> EncodedQuery {
        encode_invoice_query(query).map_or_else(|_| fallback(), fit)
    }

    fn decode(&self, filter: &str, sort: Option<&str>) -> Option<InvoiceQuery> {
        decode_invoice_query(filter, sort).ok()
    }
}

#[allow(
    dead_code,
    reason = "the saved-view bar that owns the codec is not drawn by any list yet"
)]
fn fit(stored: wl_backend_local::StoredQuery) -> EncodedQuery {
    EncodedQuery {
        filter: stored.filter,
        sort: Some(stored.sort),
    }
}

/// A query the codec cannot write (a text over the bound; the search text is
/// capped far below it, so none arises today) saves as the empty filter, which
/// the service refuses on its own check rather than storing a truncated one.
#[allow(
    dead_code,
    reason = "the saved-view bar that owns the codec is not drawn by any list yet"
)]
fn fallback() -> EncodedQuery {
    EncodedQuery {
        filter: String::new(),
        sort: None,
    }
}
