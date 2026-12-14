//! SHA-256 over the canonical JSON of a payload: compact, with the keys of
//! every object in order, so equal content always gives the same digest.

use serde::Serialize;
use serde_json::Value;
use wl_application::Fingerprinter;
use wl_backend_api::{BackendError, Result};

use crate::sha256_hex;

#[derive(Debug, Clone, Copy, Default)]
pub struct Sha256Fingerprinter;

impl Fingerprinter for Sha256Fingerprinter {
    fn of<T: Serialize + ?Sized>(&self, value: &T) -> Result<String> {
        let value = serde_json::to_value(value).map_err(|_| BackendError::InvalidValue)?;
        Ok(sha256_hex(canonical(value).to_string().as_bytes()))
    }
}

/// Sorted here rather than left to `serde_json`, whose map keeps insertion
/// order as soon as any crate in the build asks for `preserve_order`.
pub(crate) fn canonical(value: Value) -> Value {
    match value {
        Value::Array(items) => items.into_iter().map(canonical).collect(),
        Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().collect();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            let sorted = entries
                .into_iter()
                .map(|(key, item)| (key, canonical(item)));
            Value::Object(sorted.collect())
        }
        scalar => scalar,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn digest(value: &(impl Serialize + ?Sized)) -> String {
        Sha256Fingerprinter.of(value).unwrap()
    }

    #[derive(Serialize)]
    struct Forward {
        a: u8,
        b: Nested,
    }
    #[derive(Serialize)]
    struct Backward {
        b: Nested,
        a: u8,
    }
    #[derive(Serialize, Clone, Copy)]
    struct Nested {
        c: u8,
    }

    #[test]
    fn key_order_does_not_change_the_fingerprint() {
        let b = Nested { c: 2 };

        assert_eq!(digest(&Forward { a: 1, b }), digest(&Backward { b, a: 1 }));
    }

    #[test]
    fn the_fingerprint_is_the_digest_of_the_canonical_text() {
        assert_eq!(
            digest(&Backward {
                b: Nested { c: 2 },
                a: 1
            }),
            crate::sha256_hex(br#"{"a":1,"b":{"c":2}}"#)
        );
    }

    #[test]
    fn any_changed_value_changes_the_fingerprint() {
        let original = json!({ "op": "client.archive", "ids": ["a", "b"], "revision": 1 });
        let changed = [
            json!({ "op": "client.unarchive", "ids": ["a", "b"], "revision": 1 }),
            json!({ "op": "client.archive", "ids": ["b", "a"], "revision": 1 }),
            json!({ "op": "client.archive", "ids": ["a", "b"], "revision": 2 }),
            json!({ "op": "client.archive", "ids": ["a", "b"], "revision": "1" }),
            json!({ "op": "client.archive", "ids": ["a", "b"], "revision": null }),
        ];

        for value in changed {
            assert_ne!(digest(&value), digest(&original), "{value}");
        }
        assert_eq!(digest(&original).len(), 64);
    }
}
