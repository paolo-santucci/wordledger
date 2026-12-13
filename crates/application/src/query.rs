//! Keyset positions of list operations, and the cursors that carry them.
//!
//! A cursor is `checksum~operation~id~key`, where the key keeps only the bytes
//! that are safe on a command line and percent-escapes the rest. The checksum
//! detects a cursor altered or truncated on its way; it does not authenticate
//! one, and need not: a position gives no access beyond the list itself.
//!
//! A name too long for the bounded cursor is left out of it and read back from
//! the row the cursor points at; rows are archived, never deleted.

use wl_backend_api::{BackendError, Cursor, OperationId, RequestProblem, Result};
use wl_domain::RecordId;

const SEPARATOR: char = '~';
const ESCAPE: u8 = b'%';
/// Stands for a key left out of the cursor; [`escape`] never writes it.
const KEY_IN_ROW: &str = "*";

/// The last row of a page: its sort key and, to break ties, its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyset {
    pub key: String,
    pub id: RecordId,
}

/// The cursor of the list operation `op` for the position `last`. A sort key
/// that does not fit the bounded cursor is `InvalidValue`.
pub fn encode_cursor(op: OperationId, last: &Keyset) -> Result<Cursor> {
    issue(op, last.id, &escape(&last.key))
}

/// [`encode_cursor`] for a list whose rows can be read back by id: a sort key
/// that does not fit is left to [`decode_row_cursor`] to find.
pub fn encode_row_cursor(op: OperationId, last: &Keyset) -> Result<Cursor> {
    encode_cursor(op, last).or_else(|_| issue(op, last.id, KEY_IN_ROW))
}

fn issue(op: OperationId, id: RecordId, key: &str) -> Result<Cursor> {
    let body = format!("{}{SEPARATOR}{id}{SEPARATOR}{key}", op.code());
    let cursor = Cursor(format!("{}{SEPARATOR}{body}", checksum(&body)));
    cursor.validate().map_err(|_| BackendError::InvalidValue)?;
    Ok(cursor)
}

/// The position in a cursor that [`encode_cursor`] issued for `op`.
pub fn decode_cursor(op: OperationId, cursor: &Cursor) -> Result<Keyset> {
    decode_row_cursor(op, cursor, |_| Ok(None))
}

/// The position in a cursor that [`encode_row_cursor`] issued for `op`.
/// `row_key` gives the sort key of a row, or `None` if there is no such row.
pub fn decode_row_cursor(
    op: OperationId,
    cursor: &Cursor,
    row_key: impl FnOnce(RecordId) -> Result<Option<String>>,
) -> Result<Keyset> {
    const BAD: BackendError = BackendError::InvalidRequest(RequestProblem::Cursor);
    cursor.validate()?;
    let (id, key) = position(op, &cursor.0).ok_or(BAD)?;
    let key = match key {
        KEY_IN_ROW => row_key(id)?.ok_or(BAD)?,
        escaped => unescape(escaped).ok_or(BAD)?,
    };
    Ok(Keyset { key, id })
}

/// The id and the still escaped key of a sound cursor of `op`.
fn position(op: OperationId, text: &str) -> Option<(RecordId, &str)> {
    let (sum, body) = text.split_once(SEPARATOR)?;
    if sum != checksum(body) {
        return None;
    }
    let (code, rest) = body.split_once(SEPARATOR)?;
    let (id, key) = rest.split_once(SEPARATOR)?;
    if code != op.code() {
        return None;
    }
    Some((RecordId::parse(id).ok()?, key))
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
