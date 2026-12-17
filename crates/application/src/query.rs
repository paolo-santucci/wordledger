//! Keyset positions of list operations, and the cursors that carry them.
//!
//! A cursor is `checksum~operation~id~key`, where the key keeps only the bytes
//! that are safe on a command line and percent-escapes the rest. The checksum
//! detects a cursor altered or truncated on its way; it does not authenticate
//! one, and need not: a position gives no access beyond the list itself.
//!
//! A name too long for the bounded cursor is left out of it and read back from
//! the row the cursor points at; rows are archived, never deleted.
//!
//! The lists that sort, search and filter in the store (schema 7) use the
//! version 2 cursor instead: base64url JSON of `{v, op, qh, key, id}`, bound to
//! the query that issued it (see [`list_page`]).

use wl_backend_api::{
    BackendError, Cursor, CursorV2, ListQuery, OperationId, Page, PageRequest, QueryHash,
    RequestProblem, Result,
};
use wl_domain::RecordId;

use crate::Fingerprinter;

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

/// Where a keyset page of a typed list resumes: after the row `id`, whose sort
/// position the store wrote. `position` is `None` when the cursor left it out
/// for being too long; the store then reads it back from the row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListAfter {
    pub id: RecordId,
    pub position: Option<String>,
}

/// A row of a typed list with the sort position the store computed for it.
/// The position is opaque here and goes back to the store unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed<T> {
    pub id: RecordId,
    pub row: T,
    pub position: String,
}

/// The rows a typed list read, and how many rows match its whole query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing<T> {
    pub rows: Vec<Listed<T>>,
    pub total: u64,
}

/// Stands for a position left out of the cursor. The store never writes a
/// position that begins with it.
const POSITION_IN_ROW: &str = "*";

const BAD_CURSOR: BackendError = BackendError::InvalidRequest(RequestProblem::Cursor);

/// One page of a typed list: `fetch` reads up to the limit plus one row after
/// the position the cursor names, and this adds the cursor of the next page.
///
/// A cursor issued for another operation or another query is
/// `CursorMismatch`; one that is not a sound version 2 cursor is the cursor
/// request error. The page size is not part of the query, so it may change
/// between pages.
pub fn list_page<Q: ListQuery, T>(
    fingerprinter: &impl Fingerprinter,
    query: &Q,
    page: &PageRequest,
    fetch: impl FnOnce(Option<&ListAfter>, u16) -> Result<Listing<T>>,
) -> Result<Page<T>> {
    let limit = page.limit()?;
    let after = page
        .cursor
        .as_ref()
        .map(|cursor| decode_list_cursor(fingerprinter, query, cursor))
        .transpose()?;
    // One row more than the page tells whether another page follows.
    let mut listing = fetch(after.as_ref(), limit + 1)?;
    let more = listing.rows.len() > usize::from(limit);
    listing.rows.truncate(usize::from(limit));
    let next = match listing.rows.last() {
        Some(last) if more => Some(encode_list_cursor(
            fingerprinter,
            query,
            last.id,
            &last.position,
        )?),
        _ => None,
    };
    Ok(Page {
        rows: listing.rows.into_iter().map(|listed| listed.row).collect(),
        next,
        total: Some(listing.total),
    })
}

/// The first 16 bytes of the fingerprint of the canonical query.
fn query_hash(fingerprinter: &impl Fingerprinter, query: &impl ListQuery) -> Result<QueryHash> {
    let digest = fingerprinter.of(&query.canonical())?;
    digest
        .get(..2 * 16)
        .and_then(|head| head.parse().ok())
        .ok_or(BackendError::Storage)
}

/// The cursor after row `id`, whose position the store wrote. A position that
/// does not fit the bounded cursor is left to the store to read back.
fn encode_list_cursor<Q: ListQuery>(
    fingerprinter: &impl Fingerprinter,
    query: &Q,
    id: RecordId,
    position: &str,
) -> Result<Cursor> {
    let hash = query_hash(fingerprinter, query)?;
    let issue = |key: &str| {
        let payload = CursorV2::new(Q::OPERATION, hash, key, id.to_string());
        let json = serde_json::to_vec(&payload).map_err(|_| BackendError::Storage)?;
        let cursor = Cursor(base64url(&json));
        cursor.validate().map_err(|_| BackendError::InvalidValue)?;
        Ok(cursor)
    };
    issue(position).or_else(|_| issue(POSITION_IN_ROW))
}

fn decode_list_cursor<Q: ListQuery>(
    fingerprinter: &impl Fingerprinter,
    query: &Q,
    cursor: &Cursor,
) -> Result<ListAfter> {
    cursor.validate()?;
    let json = unbase64url(&cursor.0).ok_or(BAD_CURSOR)?;
    let payload: CursorV2 = serde_json::from_slice(&json).map_err(|_| BAD_CURSOR)?;
    if payload.v != CursorV2::VERSION {
        return Err(BAD_CURSOR);
    }
    if payload.op != Q::OPERATION.code() || payload.qh != query_hash(fingerprinter, query)? {
        return Err(BackendError::CursorMismatch);
    }
    Ok(ListAfter {
        id: RecordId::parse(&payload.id).map_err(|_| BAD_CURSOR)?,
        position: (payload.key != POSITION_IN_ROW).then_some(payload.key),
    })
}

const BASE64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64 with the URL alphabet and no padding.
fn base64url(bytes: &[u8]) -> String {
    let sextet = |value: u32, shift: u32| char::from(BASE64URL[(value >> shift & 0x3f) as usize]);
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let value = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |value, (index, byte)| {
                value | u32::from(*byte) << (16 - 8 * index)
            });
        let digits = chunk.len() + 1;
        text.extend(
            [18, 12, 6, 0]
                .iter()
                .take(digits)
                .map(|shift| sextet(value, *shift)),
        );
    }
    text
}

/// The bytes of unpadded URL-alphabet base64; `None` for anything else.
fn unbase64url(text: &str) -> Option<Vec<u8>> {
    if text.len() % 4 == 1 {
        return None;
    }
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let (mut buffer, mut bits) = (0_u32, 0_u32);
    for digit in text.bytes() {
        let value = BASE64URL.iter().position(|candidate| *candidate == digit)?;
        buffer = buffer << 6 | u32::try_from(value).ok()?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push(u8::try_from(buffer >> bits & 0xff).ok()?);
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::{base64url, unbase64url};

    #[test]
    fn base64url_matches_the_rfc_4648_vectors_without_padding() {
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg"),
            ("fooba", "Zm9vYmE"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64url(plain.as_bytes()), coded);
            assert_eq!(unbase64url(coded).as_deref(), Some(plain.as_bytes()));
        }
        // The two URL-safe digits take the place of + and /.
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(unbase64url("-_8").as_deref(), Some(&[0xfb, 0xff][..]));
    }

    #[test]
    fn base64url_refuses_padding_other_alphabets_and_an_impossible_length() {
        for bad in [
            "Zg==",
            "Zm9v+A",
            "Zm9v/A",
            "Z",
            "Zm9vY",
            "Zm 9v",
            "Zm9v\u{e9}",
        ] {
            assert_eq!(unbase64url(bad), None, "{bad}");
        }
    }
}
