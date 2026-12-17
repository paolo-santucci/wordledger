use super::{ArticleFiles, ArticleStore, MarkdownParser};

#[test]
fn the_knowledge_ports_are_object_safe() {
    fn store(_: &dyn ArticleStore) {}
    fn files(_: &dyn ArticleFiles) {}
    fn parser(_: &dyn MarkdownParser) {}
    let _ = (store, files, parser);
}
