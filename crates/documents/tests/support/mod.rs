//! Synthetic protocol v2 messages shared by the framing and client tests.

use wl_documents::VirtualPath;
use wl_documents::framing::sha256_hex;
use wl_documents::protocol::{
    FileEntry, FileKind, Operation, PROTOCOL_VERSION, RenderRequest, WorkerLimits,
};

pub fn path(text: &str) -> VirtualPath {
    VirtualPath::new(text).expect("synthetic path is valid")
}

pub fn entry(name: &str, kind: FileKind, bytes: &[u8]) -> FileEntry {
    FileEntry {
        path: path(name),
        kind,
        len: bytes.len() as u64,
        sha256: sha256_hex(bytes),
    }
}

pub fn request(operation: Operation) -> (RenderRequest, Vec<Vec<u8>>) {
    let blobs = vec![b"Synthetic".to_vec(), b"{}".to_vec()];
    let request = RenderRequest {
        protocol: PROTOCOL_VERSION,
        request_id: "req-1".to_owned(),
        operation,
        main: path("main.typ"),
        files: vec![
            entry("main.typ", FileKind::Source, &blobs[0]),
            entry("data.json", FileKind::Data, &blobs[1]),
        ],
        today: "2026-12-14".to_owned(),
        limits: WorkerLimits::default(),
    };
    (request, blobs)
}
