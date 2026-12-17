use super::{
    ContentHasher, ExportSource, ImportRunStore, ImportSink, SourceFiles, TabularCodec,
    TransferGate, TransferLog,
};

#[test]
fn the_transfer_ports_are_object_safe() {
    fn runs(_: &dyn ImportRunStore) {}
    fn codec(_: &dyn TabularCodec) {}
    fn gate(_: &dyn TransferGate) {}
    fn hasher(_: &dyn ContentHasher) {}
    fn source(_: &dyn ExportSource) {}
    fn files(_: &dyn SourceFiles) {}
    fn sink(_: &dyn ImportSink) {}
    fn log(_: &dyn TransferLog) {}
    let _ = (runs, codec, gate, hasher, source, files, sink, log);
}
