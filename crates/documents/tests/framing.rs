mod support;

use serde_json::{Value, json};
use support::{entry, path, request};
use wl_documents::framing::{
    MAX_FILE_BYTES, MAX_HEADER_BYTES, ProtocolError, ResponseBounds, read_request, read_response,
    sha256_hex, write_request, write_response,
};
use wl_documents::protocol::{
    Denial, Diagnostic, FailureClass, FileKind, Operation, PROTOCOL_VERSION, PageHeader,
    PdfStandard, RenderResponse, ResponseOutcome, Severity,
};

fn encoded(request: &wl_documents::protocol::RenderRequest, blobs: &[Vec<u8>]) -> Vec<u8> {
    let mut frame = Vec::new();
    write_request(&mut frame, request, blobs).expect("synthetic request encodes");
    frame
}

/// A request frame with a hand-built header, so invalid values reach the reader.
fn frame(magic: &[u8; 4], header: &Value, blobs: &[Vec<u8>]) -> Vec<u8> {
    let header = serde_json::to_vec(header).expect("header encodes");
    let mut frame = magic.to_vec();
    frame.extend((header.len() as u32).to_le_bytes());
    frame.extend(header);
    for blob in blobs {
        frame.extend((blob.len() as u64).to_le_bytes());
        frame.extend(blob);
    }
    frame
}

fn header() -> (Value, Vec<Vec<u8>>) {
    let (request, blobs) = request(Operation::Check);
    (
        serde_json::to_value(request).expect("request encodes"),
        blobs,
    )
}

fn rejected(frame: &[u8]) -> ProtocolError {
    read_request(&mut &frame[..]).expect_err("the frame must be rejected")
}

fn assert_header_rejected(change: impl FnOnce(&mut Value)) {
    let (mut header, blobs) = header();
    change(&mut header);
    rejected(&frame(b"WLR2", &header, &blobs));
}

#[test]
fn fr_tpl_02_framing_round_trips_and_rejects() {
    let pdf = Operation::Pdf {
        standard: PdfStandard::A2u,
        ident: "a".repeat(64),
        timestamp_unix: 1_797_206_400,
    };
    let (sent, blobs) = request(pdf);
    let (received, received_blobs) =
        read_request(&mut &encoded(&sent, &blobs)[..]).expect("round trip");
    assert_eq!(received, sent);
    assert_eq!(received_blobs, blobs);

    let (valid, blobs) = header();
    assert!(read_request(&mut &frame(b"WLR2", &valid, &blobs)[..]).is_ok());
    rejected(&frame(b"XXXX", &valid, &blobs));
    rejected(&frame(b"WLS2", &valid, &blobs));

    let mut huge_header = b"WLR2".to_vec();
    huge_header.extend((MAX_HEADER_BYTES as u32 + 1).to_le_bytes());
    assert!(matches!(rejected(&huge_header), ProtocolError::TooLarge(_)));

    assert_header_rejected(|header| header["path"] = json!("/etc/passwd"));
    assert_header_rejected(|header| header["files"][0]["host"] = json!("x"));
    assert_header_rejected(|header| header["limits"]["extra"] = json!(1));
    assert_header_rejected(|header| header["protocol"] = json!(1));
    assert_header_rejected(|header| header["protocol"] = json!(3));
    assert_header_rejected(|header| header["request_id"] = json!(""));
    assert_header_rejected(|header| header["request_id"] = json!("a/b"));
    assert_header_rejected(|header| header["request_id"] = json!("a".repeat(65)));
    assert_header_rejected(|header| header["today"] = json!("2026-13-01"));
    assert_header_rejected(|header| header["main"] = json!("other.typ"));
    assert_header_rejected(|header| header["main"] = json!("data.json"));
    assert_header_rejected(|header| header["files"][1]["path"] = json!("MAIN.typ"));
}

#[test]
fn fr_tpl_02_framing_bounds_files_before_reading_them() {
    // No blob follows any of these headers: the header alone must be refused.
    let (mut many, _) = header();
    let extra = (0..501)
        .map(|index| entry(&format!("f{index}.txt"), FileKind::Asset, b""))
        .collect::<Vec<_>>();
    many["files"] = serde_json::to_value(extra).expect("entries encode");
    many["main"] = json!("f0.txt");
    assert!(matches!(
        rejected(&frame(b"WLR2", &many, &[])),
        ProtocolError::TooLarge("too many files")
    ));

    let (mut big, _) = header();
    big["files"][0]["len"] = json!(MAX_FILE_BYTES + 1);
    assert!(matches!(
        rejected(&frame(b"WLR2", &big, &[])),
        ProtocolError::TooLarge("file is too large")
    ));

    let (mut total, _) = header();
    let files = (0..4)
        .map(|index| {
            let mut file = entry(&format!("f{index}.typ"), FileKind::Source, b"");
            file.len = MAX_FILE_BYTES;
            file
        })
        .collect::<Vec<_>>();
    total["files"] = serde_json::to_value(files).expect("entries encode");
    total["main"] = json!("f0.typ");
    assert!(matches!(
        rejected(&frame(b"WLR2", &total, &[])),
        ProtocolError::TooLarge("request is too large")
    ));
}

#[test]
fn fr_tpl_02_framing_rejects_blobs_that_disagree_with_the_header() {
    let (request, blobs) = request(Operation::Check);
    let valid = encoded(&request, &blobs);

    let mut altered = valid.clone();
    *altered.last_mut().expect("frame has bytes") ^= 1;
    assert_eq!(
        rejected(&altered),
        ProtocolError::Malformed("blob hash mismatch")
    );

    assert_eq!(
        rejected(&valid[..valid.len() - 1]),
        ProtocolError::Malformed("truncated frame")
    );

    let mut trailing = valid.clone();
    trailing.push(0);
    assert_eq!(
        rejected(&trailing),
        ProtocolError::Malformed("trailing bytes")
    );

    let (header, mut wrong_length) = header();
    wrong_length[0].push(b'!');
    assert_eq!(
        rejected(&frame(b"WLR2", &header, &wrong_length)),
        ProtocolError::Malformed("blob length mismatch")
    );

    let mut sink = Vec::new();
    assert!(write_request(&mut sink, &request, &blobs[..1]).is_err());
    assert!(write_request(&mut sink, &request, &wrong_length).is_err());
    assert!(sink.is_empty(), "nothing is written for an invalid request");
}

#[test]
fn fr_tpl_02_raster_requests_are_bounded() {
    let raster = |first_page, last_page, pixels_per_pt: &str| {
        let (request, blobs) = request(Operation::Raster {
            first_page,
            last_page,
            pixels_per_pt: pixels_per_pt.to_owned(),
        });
        write_request(&mut Vec::new(), &request, &blobs)
    };
    assert!(raster(1, 8, "0.25").is_ok());
    assert!(raster(3, 3, "4").is_ok());
    assert!(raster(1, 9, "1").is_err(), "9 pages");
    assert!(raster(0, 1, "1").is_err(), "pages are numbered from 1");
    assert!(raster(2, 1, "1").is_err());
    for scale in ["0.24", "4.01", "-1", "1e0", "", "1.", ".5", "NaN"] {
        assert!(raster(1, 1, scale).is_err(), "{scale}");
    }
}

fn response(outcome: ResponseOutcome) -> RenderResponse {
    RenderResponse {
        protocol: PROTOCOL_VERSION,
        request_id: "req-1".to_owned(),
        compiler: "typst 0.14.2".to_owned(),
        fonts_sha256: sha256_hex(b"fonts"),
        outcome,
        warnings: Vec::new(),
    }
}

fn round_trip(sent: &RenderResponse, blobs: &[Vec<u8>]) {
    let mut frame = Vec::new();
    write_response(&mut frame, sent, blobs).expect("response encodes");
    let (received, received_blobs) =
        read_response(&mut &frame[..], &ResponseBounds::default()).expect("round trip");
    assert_eq!(&received, sent);
    assert_eq!(received_blobs, blobs);
}

#[test]
fn fr_tpl_02_responses_round_trip_and_are_bounded() {
    let pdf = vec![b"%PDF-synthetic".to_vec()];
    let pdf_response = response(ResponseOutcome::Pdf {
        page_count: 1,
        sha256: sha256_hex(&pdf[0]),
    });
    round_trip(&pdf_response, &pdf);
    round_trip(&response(ResponseOutcome::Checked { page_count: 2 }), &[]);
    let pages = vec![PageHeader {
        index: 1,
        width: 2,
        height: 3,
    }];
    let raster = response(ResponseOutcome::Raster {
        page_count: 1,
        pages,
    });
    round_trip(&raster, &[vec![0; 24]]);
    round_trip(
        &response(ResponseOutcome::Failed {
            class: FailureClass::Denied(Denial::Plugin),
            diagnostics: vec![Diagnostic {
                severity: Severity::Error,
                path: Some(path("main.typ")),
                line: Some(1),
                column: Some(2),
                message: "denied: plugin".to_owned(),
                missing_glyph: None,
            }],
        }),
        &[],
    );

    let mut sink = Vec::new();
    assert!(write_response(&mut sink, &pdf_response, &[b"other".to_vec()]).is_err());
    assert!(write_response(&mut sink, &raster, &[vec![0; 23]]).is_err());

    let mut frame = Vec::new();
    write_response(&mut frame, &pdf_response, &pdf).expect("response encodes");
    let small = ResponseBounds { pdf: 4, raster: 4 };
    assert!(matches!(
        read_response(&mut &frame[..], &small),
        Err(ProtocolError::TooLarge(_))
    ));
}
