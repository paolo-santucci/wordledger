//! Binary framing of protocol v2 on both pipes.
//!
//! A frame is a magic, a little-endian `u32` header length, the header JSON and,
//! for each blob in header order, a little-endian `u64` length and the bytes.
//! Writers and readers refuse a count, length or hash that disagrees with the
//! header, and readers check every size before they allocate for it.

use std::fmt::Write as _;
use std::io::{self, Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

pub use crate::protocol::{
    MAX_FILE_BYTES, MAX_HEADER_BYTES, MAX_PDF_BYTES, MAX_RASTER_BYTES, MAX_REQUEST_BYTES,
    ProtocolError,
};
use crate::protocol::{PageHeader, RenderRequest, RenderResponse, ResponseOutcome, ensure};

pub const REQUEST_MAGIC: [u8; 4] = *b"WLR2";
pub const RESPONSE_MAGIC: [u8; 4] = *b"WLS2";

/// The largest blobs a response reader accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResponseBounds {
    pub pdf: u64,
    /// Total over all pages of one response.
    pub raster: u64,
}

impl Default for ResponseBounds {
    fn default() -> Self {
        Self {
            pdf: MAX_PDF_BYTES,
            raster: MAX_RASTER_BYTES,
        }
    }
}

/// What the header promises about one blob.
struct Expected<'a> {
    len: BlobLength,
    sha256: Option<&'a str>,
}

enum BlobLength {
    Exactly(u64),
    AtMost(u64),
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // Writing to a String cannot fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Writes nothing unless the request and its blobs are valid.
pub fn write_request<B: AsRef<[u8]>>(
    writer: &mut impl Write,
    request: &RenderRequest,
    blobs: &[B],
) -> Result<(), ProtocolError> {
    request.validate()?;
    write_frame(
        writer,
        REQUEST_MAGIC,
        request,
        &request_blobs(request),
        blobs,
    )
}

pub fn read_request(
    reader: &mut impl Read,
) -> Result<(RenderRequest, Vec<Vec<u8>>), ProtocolError> {
    let request: RenderRequest = read_header(reader, REQUEST_MAGIC)?;
    request.validate()?;
    let blobs = read_blobs(reader, &request_blobs(&request))?;
    Ok((request, blobs))
}

/// Writes nothing unless the response and its blobs agree.
pub fn write_response<B: AsRef<[u8]>>(
    writer: &mut impl Write,
    response: &RenderResponse,
    blobs: &[B],
) -> Result<(), ProtocolError> {
    response.validate()?;
    let expected = response_blobs(&response.outcome, &ResponseBounds::default())?;
    write_frame(writer, RESPONSE_MAGIC, response, &expected, blobs)
}

pub fn read_response(
    reader: &mut impl Read,
    bounds: &ResponseBounds,
) -> Result<(RenderResponse, Vec<Vec<u8>>), ProtocolError> {
    let response: RenderResponse = read_header(reader, RESPONSE_MAGIC)?;
    response.validate()?;
    let blobs = read_blobs(reader, &response_blobs(&response.outcome, bounds)?)?;
    Ok((response, blobs))
}

fn request_blobs(request: &RenderRequest) -> Vec<Expected<'_>> {
    request
        .files
        .iter()
        .map(|file| Expected {
            len: BlobLength::Exactly(file.len),
            sha256: Some(&file.sha256),
        })
        .collect()
}

fn response_blobs<'a>(
    outcome: &'a ResponseOutcome,
    bounds: &ResponseBounds,
) -> Result<Vec<Expected<'a>>, ProtocolError> {
    match outcome {
        ResponseOutcome::Pdf { sha256, .. } => Ok(vec![Expected {
            len: BlobLength::AtMost(bounds.pdf),
            sha256: Some(sha256),
        }]),
        ResponseOutcome::Raster { pages, .. } => raster_blobs(pages, bounds.raster),
        ResponseOutcome::Checked { .. } | ResponseOutcome::Failed { .. } => Ok(Vec::new()),
    }
}

fn raster_blobs(pages: &[PageHeader], bound: u64) -> Result<Vec<Expected<'_>>, ProtocolError> {
    let mut remaining = bound;
    pages
        .iter()
        .map(|page| {
            let len = (u64::from(page.width) * u64::from(page.height))
                .checked_mul(4)
                .filter(|len| *len <= remaining)
                .ok_or(ProtocolError::TooLarge("raster pages are too large"))?;
            remaining -= len;
            Ok(Expected {
                len: BlobLength::Exactly(len),
                sha256: None,
            })
        })
        .collect()
}

fn write_frame<B: AsRef<[u8]>>(
    writer: &mut impl Write,
    magic: [u8; 4],
    header: &impl Serialize,
    expected: &[Expected<'_>],
    blobs: &[B],
) -> Result<(), ProtocolError> {
    ensure(blobs.len() == expected.len(), "blob count mismatch")?;
    for (blob, expected) in blobs.iter().zip(expected) {
        expected.check_length(blob.as_ref().len() as u64)?;
        expected.check_hash(blob.as_ref())?;
    }
    let header = serde_json::to_vec(header)
        .map_err(|_| ProtocolError::Malformed("header cannot be encoded"))?;
    let header_len = checked_header_length(header.len())?;
    let written = |_: io::Error| ProtocolError::Malformed("frame could not be written");
    writer.write_all(&magic).map_err(written)?;
    writer
        .write_all(&header_len.to_le_bytes())
        .map_err(written)?;
    writer.write_all(&header).map_err(written)?;
    for blob in blobs {
        let blob = blob.as_ref();
        writer
            .write_all(&(blob.len() as u64).to_le_bytes())
            .map_err(written)?;
        writer.write_all(blob).map_err(written)?;
    }
    writer.flush().map_err(written)
}

fn checked_header_length(len: usize) -> Result<u32, ProtocolError> {
    u32::try_from(len)
        .ok()
        .filter(|_| len <= MAX_HEADER_BYTES)
        .ok_or(ProtocolError::TooLarge("header is too large"))
}

fn read_header<T: DeserializeOwned>(
    reader: &mut impl Read,
    magic: [u8; 4],
) -> Result<T, ProtocolError> {
    ensure(read_array(reader)? == magic, "wrong magic")?;
    let len = u32::from_le_bytes(read_array(reader)?);
    checked_header_length(len as usize)?;
    let header = read_exactly(reader, u64::from(len))?;
    serde_json::from_slice(&header).map_err(|_| ProtocolError::Malformed("invalid header"))
}

/// Reads every promised blob and requires the stream to end after the last one.
fn read_blobs(
    reader: &mut impl Read,
    expected: &[Expected<'_>],
) -> Result<Vec<Vec<u8>>, ProtocolError> {
    let mut blobs = Vec::with_capacity(expected.len());
    for expected in expected {
        let len = u64::from_le_bytes(read_array(reader)?);
        expected.check_length(len)?;
        let blob = read_exactly(reader, len)?;
        expected.check_hash(&blob)?;
        blobs.push(blob);
    }
    let trailing = io::copy(&mut reader.take(1), &mut io::sink());
    ensure(matches!(trailing, Ok(0)), "trailing bytes")?;
    Ok(blobs)
}

fn read_array<const N: usize>(reader: &mut impl Read) -> Result<[u8; N], ProtocolError> {
    let mut bytes = [0; N];
    reader
        .read_exact(&mut bytes)
        .map_err(|_| ProtocolError::Malformed("truncated frame"))?;
    Ok(bytes)
}

/// Grows with the bytes that actually arrive, not with the announced length.
fn read_exactly(reader: &mut impl Read, len: u64) -> Result<Vec<u8>, ProtocolError> {
    let mut bytes = Vec::new();
    let read = reader.take(len).read_to_end(&mut bytes);
    ensure(read.is_ok() && bytes.len() as u64 == len, "truncated frame")?;
    Ok(bytes)
}

impl Expected<'_> {
    fn check_length(&self, len: u64) -> Result<(), ProtocolError> {
        match self.len {
            BlobLength::Exactly(expected) => ensure(len == expected, "blob length mismatch"),
            BlobLength::AtMost(bound) if len <= bound => Ok(()),
            BlobLength::AtMost(_) => Err(ProtocolError::TooLarge("blob is too large")),
        }
    }

    fn check_hash(&self, blob: &[u8]) -> Result<(), ProtocolError> {
        match self.sha256 {
            Some(expected) => ensure(sha256_hex(blob) == expected, "blob hash mismatch"),
            None => Ok(()),
        }
    }
}
