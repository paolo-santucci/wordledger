//! The canonical form of a proposal payload (AD-25): compact JSON with the
//! keys of every object in order and decimals as strings, so the same action
//! always gives the same bytes and the same SHA-256.

use serde_json::Value;
use wl_backend_api::{
    BackendError, FieldError, FieldId, FieldReason, ProposedAction, Result, Serialize,
};

use crate::Fingerprinter;

/// Largest payload, in bytes of canonical text: 256 KiB.
pub const MAX_PAYLOAD_BYTES: usize = 256 * 1024;

/// The text that is stored and the digest of exactly that text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canonical {
    pub text: String,
    pub sha256: String,
}

fn payload_error(reason: FieldReason) -> BackendError {
    BackendError::Validation(FieldError {
        field: FieldId::ProposalPayload,
        reason,
    })
}

/// Canonical text and digest of `action`. A payload over [`MAX_PAYLOAD_BYTES`]
/// is refused.
pub fn encode_payload<F: Fingerprinter>(
    action: &ProposedAction,
    fingerprinter: &F,
) -> Result<Canonical> {
    let value = canonical_value(action)?;
    let text = value.to_string();
    if text.len() > MAX_PAYLOAD_BYTES {
        return Err(payload_error(FieldReason::TooLong));
    }
    Ok(Canonical {
        sha256: fingerprinter.of(&value)?,
        text,
    })
}

/// The action a stored payload holds. Unknown fields, an operation outside
/// the allowlist and an oversized text are all refused.
pub fn decode_payload(text: &str) -> Result<ProposedAction> {
    if text.len() > MAX_PAYLOAD_BYTES {
        return Err(payload_error(FieldReason::TooLong));
    }
    serde_json::from_str(text).map_err(|_| payload_error(FieldReason::Malformed))
}

/// Canonical text of any serialisable value, for what is stored beside the
/// payload (the plan).
pub(super) fn canonical_text<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    Ok(canonical_value(value)?.to_string())
}

fn canonical_value<T: Serialize + ?Sized>(value: &T) -> Result<Value> {
    let value = serde_json::to_value(value).map_err(|_| BackendError::InvalidValue)?;
    sorted(value)
}

/// Sorted here rather than left to `serde_json`, whose map keeps insertion
/// order as soon as any crate in the build asks for `preserve_order`. A
/// fractional number is refused: amounts and rates travel as decimal strings.
fn sorted(value: Value) -> Result<Value> {
    match value {
        Value::Array(items) => items.into_iter().map(sorted).collect(),
        Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().collect();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            entries
                .into_iter()
                .map(|(key, item)| Ok((key, sorted(item)?)))
                .collect::<Result<_>>()
        }
        Value::Number(number) if !(number.is_i64() || number.is_u64()) => {
            Err(payload_error(FieldReason::Malformed))
        }
        scalar => Ok(scalar),
    }
}
