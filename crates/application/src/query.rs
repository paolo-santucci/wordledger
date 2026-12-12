//! Keyset positions of list operations, and the cursors that carry them.
//!
//! A cursor is `checksum~operation~id~key`, where the key keeps only the bytes
//! that are safe on a command line and percent-escapes the rest. The checksum
//! detects a cursor altered or truncated on its way; it does not authenticate
//! one, and need not: a position gives no access beyond the list itself.

use wl_backend_api::{BackendError, Cursor, OperationId, RequestProblem, Result};
use wl_domain::RecordId;

const SEPARATOR: char = '~';
const ESCAPE: u8 = b'%';

/// The last row of a page: its sort key and, to break ties, its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyset {
    pub key: String,
    pub id: RecordId,
}

/// The cursor of the list operation `op` for the position `last`. A sort key
/// that does not fit the bounded cursor is `InvalidValue`.
pub fn encode_cursor(op: OperationId, last: &Keyset) -> Result<Cursor> {
    let body = format!(
        "{}{SEPARATOR}{}{SEPARATOR}{}",
        op.code(),
        last.id,
        escape(&last.key)
    );
    let cursor = Cursor(format!("{}{SEPARATOR}{body}", checksum(&body)));
    cursor.validate().map_err(|_| BackendError::InvalidValue)?;
    Ok(cursor)
}

/// The position in a cursor that [`encode_cursor`] issued for `op`.
pub fn decode_cursor(op: OperationId, cursor: &Cursor) -> Result<Keyset> {
    cursor.validate()?;
    position(op, &cursor.0).ok_or(BackendError::InvalidRequest(RequestProblem::Cursor))
}

fn position(op: OperationId, text: &str) -> Option<Keyset> {
    let (sum, body) = text.split_once(SEPARATOR)?;
    if sum != checksum(body) {
        return None;
    }
    let (code, rest) = body.split_once(SEPARATOR)?;
    let (id, key) = rest.split_once(SEPARATOR)?;
    if code != op.code() {
        return None;
    }
    Some(Keyset {
        key: unescape(key)?,
        id: RecordId::parse(id).ok()?,
    })
}

/// 64-bit FNV-1a, in hex.
fn checksum(body: &str) -> String {
    let sum = body.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{sum:016x}")
}

fn escape(key: &str) -> String {
    key.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"._:-".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02x}")
            }
        })
        .collect()
}

fn unescape(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut key = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        if byte == ESCAPE {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            key.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            key.push(byte);
        }
    }
    String::from_utf8(key).ok()
}
