use std::io::{Read, Write};
use typst::{Library, LibraryExt, World, diag::{FileError, FileResult},
    foundations::{Bytes, Datetime}, layout::PagedDocument,
    syntax::{FileId, Source, VirtualPath}, text::{Font, FontBook}, utils::LazyHash};
use wl_documents::SmokeRequest;

struct MemoryWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main: Source,
    data: Bytes,
    data_id: FileId,
}
impl MemoryWorld {
    fn new(data: Vec<u8>) -> Self {
        let fonts: Vec<Font> = typst_assets::fonts().flat_map(|bytes| Font::iter(Bytes::new(bytes))).collect();
        let book = FontBook::from_fonts(&fonts);
        let main = Source::new(FileId::new(None, VirtualPath::new("main.typ")),
            include_str!("../../../templates/smoke/main.typ").to_string());
        Self {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(book), fonts, main, data: Bytes::new(data),
            data_id: FileId::new(None, VirtualPath::new("data.json")),
        }
    }
}
impl World for MemoryWorld {
    fn library(&self) -> &LazyHash<Library> { &self.library }
    fn book(&self) -> &LazyHash<FontBook> { &self.book }
    fn main(&self) -> FileId { self.main.id() }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() { Ok(self.main.clone()) } else { Err(FileError::AccessDenied) }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.data_id { Ok(self.data.clone()) } else { Err(FileError::AccessDenied) }
    }
    fn font(&self, index: usize) -> Option<Font> { self.fonts.get(index).cloned() }
    fn today(&self, _: Option<i64>) -> Option<Datetime> { None }
}
fn render(request: SmokeRequest) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(request.schema_version == 1 && request.label.chars().count() <= 200, "Invalid smoke request");
    let world = MemoryWorld::new(serde_json::to_vec(&request)?);
    let doc = typst::compile::<PagedDocument>(&world).output
        .map_err(|e| anyhow::anyhow!("Typst diagnostics: {e:?}"))?;
    typst_pdf::pdf(&doc, &Default::default()).map_err(|e| anyhow::anyhow!("PDF diagnostics: {e:?}"))
}
fn main() -> anyhow::Result<()> {
    let mut input = Vec::new();
    std::io::stdin().take(16385).read_to_end(&mut input)?;
    anyhow::ensure!(input.len() <= 16384, "Request too large");
    let pdf = render(serde_json::from_slice(&input)?)?;
    std::io::stdout().write_all(&pdf)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn render_pdf() {
        let bytes = super::render(super::SmokeRequest { schema_version: 1, label: "Synthetic document".into() }).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
    }
}
