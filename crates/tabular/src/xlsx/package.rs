//! The ZIP container: every byte read is counted here, and nothing trusts
//! a size from a header.

use std::{
    cell::Cell,
    collections::HashSet,
    io::{self, BufReader, Cursor, Read},
};

use quick_xml::{Reader, events::Event};
use zip::ZipArchive;

use super::XlsxLimits;
use crate::limits::TabularError;

/// Total decompressed bytes and the first limit that tripped.
struct Meter {
    total: Cell<u64>,
    max_total: u64,
    tripped: Cell<Option<TabularError>>,
}

impl Meter {
    fn trip(&self, error: TabularError) -> io::Error {
        self.tripped.set(Some(error));
        io::Error::other("limit reached")
    }

    /// The limit that stopped a read, or `Malformed` for a plain failure.
    fn failure(&self) -> TabularError {
        self.tripped.get().unwrap_or(TabularError::Malformed)
    }
}

/// A reader that stops one byte past its entry ceiling or the archive total.
struct Bounded<'m, R> {
    inner: R,
    meter: &'m Meter,
    entry_cap: u64,
    entry_read: u64,
}

impl<R: Read> Read for Bounded<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let entry_room = self.entry_cap.saturating_sub(self.entry_read);
        let total_room = self.meter.max_total.saturating_sub(self.meter.total.get());
        let allowed = entry_room.min(total_room).saturating_add(1);
        let limit = usize::try_from(allowed)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        let count = self.inner.read(&mut buf[..limit])?;
        self.entry_read += count as u64;
        self.meter.total.set(self.meter.total.get() + count as u64);
        if self.entry_read > self.entry_cap || self.meter.total.get() > self.meter.max_total {
            return Err(self.meter.trip(TabularError::TooLarge));
        }
        Ok(count)
    }
}

pub(super) struct Package<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    meter: Meter,
    seen: HashSet<usize>,
    max_ratio: u64,
}

impl<'a> Package<'a> {
    /// Opens the archive and vets the entry count and every name before any
    /// entry is decompressed.
    pub(super) fn open(bytes: &'a [u8], limits: &XlsxLimits) -> Result<Self, TabularError> {
        let archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| TabularError::Malformed)?;
        if archive.len() > limits.max_entries {
            return Err(TabularError::TooLarge);
        }
        for name in archive.file_names() {
            let name = name.map_err(|_| TabularError::Malformed)?;
            if is_unsafe_name(&name) {
                return Err(TabularError::UnsafeEntry);
            }
        }
        Ok(Self {
            archive,
            meter: Meter {
                total: Cell::new(0),
                max_total: limits.max_expanded,
                tripped: Cell::new(None),
            },
            seen: HashSet::new(),
            max_ratio: limits.max_ratio,
        })
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.archive.index_for_name(name).is_some()
    }

    /// Streams the events of one XML part. A DOCTYPE is refused; `ceiling` is
    /// a further cap on the part's decompressed size.
    pub(super) fn parse_xml(
        &mut self,
        name: &str,
        ceiling: u64,
        mut on_event: impl FnMut(&Event<'_>) -> Result<(), TabularError>,
    ) -> Result<(), TabularError> {
        let index = self
            .archive
            .index_for_name(name)
            .ok_or(TabularError::Malformed)?;
        self.seen.insert(index);
        let Self {
            archive,
            meter,
            max_ratio,
            ..
        } = self;
        let file = archive
            .by_index(index)
            .map_err(|_| TabularError::Malformed)?;
        let entry_cap = file
            .compressed_size()
            .saturating_mul(*max_ratio)
            .min(ceiling);
        let bounded = Bounded {
            inner: file,
            meter,
            entry_cap,
            entry_read: 0,
        };
        let mut reader = Reader::from_reader(BufReader::new(bounded));
        reader.config_mut().expand_empty_elements = true;
        let mut buffer = Vec::new();
        let mut depth = 0_usize;
        let mut saw_root = false;
        loop {
            buffer.clear();
            match reader.read_event_into(&mut buffer) {
                Ok(Event::Eof) => break,
                Ok(Event::DocType(_)) => return Err(TabularError::UnsafeEntry),
                Ok(event) => {
                    match event {
                        Event::Start(_) => {
                            depth += 1;
                            saw_root = true;
                        }
                        Event::End(_) => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    on_event(&event)?;
                }
                Err(_) => return Err(meter.failure()),
            }
        }
        io::copy(&mut reader.into_inner(), &mut io::sink()).map_err(|_| meter.failure())?;
        // A part with no root element, or cut short, is not a document.
        if saw_root && depth == 0 {
            Ok(())
        } else {
            Err(TabularError::Malformed)
        }
    }

    /// Decompresses every entry no part reader consumed, so the totals and
    /// ratios cover the whole archive.
    pub(super) fn drain_rest(&mut self) -> Result<(), TabularError> {
        let Self {
            archive,
            meter,
            seen,
            max_ratio,
        } = self;
        for index in 0..archive.len() {
            if seen.contains(&index) {
                continue;
            }
            let file = archive
                .by_index(index)
                .map_err(|_| TabularError::Malformed)?;
            let entry_cap = file.compressed_size().saturating_mul(*max_ratio);
            let mut bounded = Bounded {
                inner: file,
                meter,
                entry_cap,
                entry_read: 0,
            };
            io::copy(&mut bounded, &mut io::sink()).map_err(|_| meter.failure())?;
        }
        Ok(())
    }
}

/// Names that escape the package, and the parts that carry external content
/// or code. Compared case-insensitively.
fn is_unsafe_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.is_empty()
        || name.starts_with('/')
        || name.contains(['\\', '\0'])
        || name.as_bytes().get(1) == Some(&b':')
        || name.split('/').any(|part| part == "." || part == "..")
        || lower.contains("externallinks/")
        || lower.contains("vbaproject")
        || lower.contains("macrosheets/")
}

/// A relationship target resolved against `xl/`.
pub(super) fn resolve_target(target: &str) -> Result<String, TabularError> {
    let path = match target.strip_prefix('/') {
        Some(absolute) => absolute.to_owned(),
        None => format!("xl/{target}"),
    };
    if target.contains(':') || is_unsafe_name(&path) {
        return Err(TabularError::UnsafeEntry);
    }
    Ok(path)
}
