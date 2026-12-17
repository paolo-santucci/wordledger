//! The text a saved view keeps for a list query (FR-33, FR-60).
//!
//! A view stores the filter and the sort of a list as JSON text, and the views
//! service checks that text with the same serde types ([`JobQuery`] and
//! [`SortSpec`]). This codec writes and reads exactly that text, so a stored
//! view round-trips: query, text, query. The graphical interface has no JSON
//! dependency and reaches the codec through this crate.
//!
//! The text is deterministic (keys sorted, no floats: the queries hold none),
//! bounded before it is parsed, and every unreadable input is a
//! [`ViewCodecError`]. The filter does not repeat the sort; the sort is its
//! own text, as the definition has a separate field for it. The definition
//! version (`ViewDefinition::v`) is the caller's to check.

use serde_json::Value;
use wl_backend_api::{
    DeserializeOwned, InvoiceQuery, InvoiceSortKey, JobQuery, JobSortKey, Serialize, SortSpec,
};

/// The most bytes of one stored filter or sort that is read or written.
pub const MAX_VIEW_QUERY_BYTES: usize = 16 * 1024;

const SORT_FIELD: &str = "sort";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewCodecError {
    /// The text is longer than [`MAX_VIEW_QUERY_BYTES`].
    TooLarge,
    /// Not JSON, an unknown or repeated field, a value of the wrong type or
    /// of the wrong range.
    Unreadable,
}

/// A query as the two texts of a view definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredQuery {
    pub filter: String,
    pub sort: String,
}

pub fn encode_job_query(query: &JobQuery) -> Result<StoredQuery, ViewCodecError> {
    encode(query)
}

pub fn decode_job_query(filter: &str, sort: Option<&str>) -> Result<JobQuery, ViewCodecError> {
    decode(
        filter,
        sort,
        |query: &mut JobQuery, sort: SortSpec<JobSortKey>| {
            query.sort = sort;
        },
    )
}

pub fn encode_invoice_query(query: &InvoiceQuery) -> Result<StoredQuery, ViewCodecError> {
    encode(query)
}

pub fn decode_invoice_query(
    filter: &str,
    sort: Option<&str>,
) -> Result<InvoiceQuery, ViewCodecError> {
    decode(
        filter,
        sort,
        |query: &mut InvoiceQuery, sort: SortSpec<InvoiceSortKey>| query.sort = sort,
    )
}

/// Both texts go through `Value`, whose objects keep their keys sorted.
fn encode<Q: Serialize>(query: &Q) -> Result<StoredQuery, ViewCodecError> {
    let Value::Object(mut fields) =
        serde_json::to_value(query).map_err(|_| ViewCodecError::Unreadable)?
    else {
        return Err(ViewCodecError::Unreadable);
    };
    let sort = fields
        .remove(SORT_FIELD)
        .ok_or(ViewCodecError::Unreadable)?;
    Ok(StoredQuery {
        filter: bounded_text(&Value::Object(fields))?,
        sort: bounded_text(&sort)?,
    })
}

fn bounded_text(value: &Value) -> Result<String, ViewCodecError> {
    let text = serde_json::to_string(value).map_err(|_| ViewCodecError::Unreadable)?;
    check_text(&text)?;
    Ok(text)
}

/// Bounds the text and requires a JSON object: serde would also read a
/// struct from an array of its fields, a form no encoder here writes.
fn check_text(text: &str) -> Result<(), ViewCodecError> {
    if text.len() > MAX_VIEW_QUERY_BYTES {
        return Err(ViewCodecError::TooLarge);
    }
    if !text.trim_start().starts_with('{') {
        return Err(ViewCodecError::Unreadable);
    }
    Ok(())
}

/// The typed structs refuse unknown and repeated fields, which a parse through
/// `Value` would not (the last repeated key would win), so both texts are read
/// straight into their types.
fn decode<Q: DeserializeOwned, K: DeserializeOwned>(
    filter: &str,
    sort: Option<&str>,
    set_sort: impl FnOnce(&mut Q, SortSpec<K>),
) -> Result<Q, ViewCodecError> {
    check_text(filter)?;
    let mut query: Q = serde_json::from_str(filter).map_err(|_| ViewCodecError::Unreadable)?;
    if let Some(text) = sort {
        check_text(text)?;
        let spec: SortSpec<K> =
            serde_json::from_str(text).map_err(|_| ViewCodecError::Unreadable)?;
        set_sort(&mut query, spec);
    }
    Ok(query)
}
