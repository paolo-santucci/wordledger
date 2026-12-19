use super::{SearchIndex, SearchSource};

#[test]
fn the_search_ports_are_object_safe() {
    fn index(_: &dyn SearchIndex) {}
    fn source(_: &dyn SearchSource) {}
    fn article(_: &dyn super::ArticleText) {}
    let _ = (index, source, article);
}
