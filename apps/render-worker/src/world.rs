//! The restricted compiler world: request files and bundled fonts, nothing else.

use std::collections::HashMap;

use typst::diag::{FileError, FileResult, PackageError, StrResult};
use typst::foundations::{Binding, Bytes, Datetime, Func, NativeFunc, NoneValue, Value, func};
use typst::syntax::{FileId, Source, VirtualPath};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use wl_documents::framing::sha256_hex;
use wl_documents::protocol::{FileKind, RenderRequest};

pub const PLUGIN_DENIED: &str = "denied: plugin";
pub const PACKAGE_DENIED: &str = "denied: package";

/// Replaces Typst's `plugin`, so that no WebAssembly is ever loaded.
#[func(name = "plugin")]
fn denied_plugin(#[variadic] _arguments: Vec<Value>) -> StrResult<NoneValue> {
    Err(PLUGIN_DENIED.into())
}

fn restricted_library() -> Library {
    let mut library = Library::builder().build();
    let denied: Func = denied_plugin::func();
    library
        .global
        .scope_mut()
        .bind("plugin".into(), Binding::detached(denied));
    // `std` still holds the module as it was built.
    library.std = Binding::detached(library.global.clone());
    library
}

struct VirtualFile {
    path: wl_documents::VirtualPath,
    bytes: Bytes,
    /// Present only for files the request declares as sources.
    source: Option<Source>,
}

pub struct RequestWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    fonts_sha256: String,
    files: HashMap<FileId, VirtualFile>,
    main: FileId,
    today: Datetime,
}

impl RequestWorld {
    /// `blobs[i]` is the content of `request.files[i]`. The error is a fixed
    /// text about an unusable request.
    pub fn new(request: &RenderRequest, blobs: Vec<Vec<u8>>) -> Result<Self, &'static str> {
        let today = parse_date(&request.today).ok_or("invalid date")?;
        let mut fonts = Vec::new();
        let mut font_hashes = String::new();
        for data in typst_assets::fonts() {
            font_hashes.push_str(&sha256_hex(data));
            fonts.extend(Font::iter(Bytes::new(data)));
        }
        let mut files = HashMap::new();
        for (entry, blob) in request.files.iter().zip(blobs) {
            let id = file_id(&entry.path);
            let bytes = Bytes::new(blob);
            if entry.kind == FileKind::Font {
                let before = fonts.len();
                fonts.extend(Font::iter(bytes.clone()));
                if fonts.len() == before {
                    return Err("a font file is not a font");
                }
                font_hashes.push_str(&entry.sha256);
            }
            let source = match entry.kind {
                FileKind::Source => Some(source_of(id, &bytes)?),
                _ => None,
            };
            let file = VirtualFile {
                path: entry.path.clone(),
                bytes,
                source,
            };
            files.insert(id, file);
        }
        Ok(Self {
            library: LazyHash::new(restricted_library()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            fonts_sha256: sha256_hex(font_hashes.as_bytes()),
            files,
            main: file_id(&request.main),
            today,
        })
    }

    /// Identifies the bundled and requested fonts, in load order.
    pub fn fonts_sha256(&self) -> &str {
        &self.fonts_sha256
    }

    /// The request's own name for a file; `None` for anything else.
    pub fn request_path(&self, id: FileId) -> Option<&wl_documents::VirtualPath> {
        self.files.get(&id).map(|file| &file.path)
    }

    fn lookup(&self, id: FileId) -> FileResult<&VirtualFile> {
        if id.package().is_some() {
            let reason = PackageError::Other(Some(PACKAGE_DENIED.into()));
            return Err(FileError::Package(reason));
        }
        self.files.get(&id).ok_or(FileError::AccessDenied)
    }
}

fn file_id(path: &wl_documents::VirtualPath) -> FileId {
    FileId::new(None, VirtualPath::new(path.as_str()))
}

fn source_of(id: FileId, bytes: &Bytes) -> Result<Source, &'static str> {
    let text = bytes.as_str().map_err(|_| "a source file is not UTF-8")?;
    Ok(Source::new(id, text.to_owned()))
}

/// `text` has the shape `YYYY-MM-DD`, which the protocol has checked.
fn parse_date(text: &str) -> Option<Datetime> {
    let mut parts = text.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    Datetime::from_ymd(year, month, day)
}

impl World for RequestWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.lookup(id)?
            .source
            .clone()
            .ok_or(FileError::AccessDenied)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Ok(self.lookup(id)?.bytes.clone())
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<i64>) -> Option<Datetime> {
        Some(self.today)
    }
}
