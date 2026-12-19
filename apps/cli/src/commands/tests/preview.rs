//! The commands that carry over the M5 reads: document preview as a Netpbm
//! stream, the issuer, and the template reads (FR-15, FR-16, FR-17).

use super::*;
use serde_json::json;
use wl_backend_api::{PreviewPages, RasterPage, Resolution};

const FIRST_HEADER: &[u8] =
    b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n";
const SECOND_HEADER: &[u8] =
    b"P7\nWIDTH 1\nHEIGHT 2\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n";
const FIRST_PIXELS: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
const SECOND_PIXELS: [u8; 8] = [9, 10, 11, 12, 13, 14, 15, 16];
/// From sha256sum over the eight bytes above.
const FIRST_SHA256: &str = "66840dda154e8a113c31dd0ad32f7f3a366a80e8136979d8f5a101d3d29d6f72";
const SECOND_SHA256: &str = "74aeae04b0a57b8f19bb67f2b742072ee0b8f9ce5efd298f0134a16791c73607";

fn page(index: u32, width: u32, height: u32, rgba: &[u8]) -> RasterPage {
    RasterPage {
        index,
        width,
        height,
        rgba: rgba.to_vec(),
    }
}

fn two_pages() -> PreviewPages {
    PreviewPages {
        page_count: 2,
        draft: false,
        pages: vec![page(1, 2, 1, &FIRST_PIXELS), page(2, 1, 2, &SECOND_PIXELS)],
        warnings: Vec::new(),
    }
}

fn no_pages(page_count: u32) -> PreviewPages {
    PreviewPages {
        page_count,
        draft: false,
        pages: Vec::new(),
        warnings: Vec::new(),
    }
}

/// Pages of one pixel each, numbered from `first` to `last`.
fn pixels(first: u32, last: u32, page_count: u32) -> PreviewPages {
    let pages = (first..=last).map(|index| page(index, 1, 1, &[0, 0, 0, 255]));
    PreviewPages {
        page_count,
        draft: false,
        pages: pages.collect(),
        warnings: Vec::new(),
    }
}

fn stream(mock: &MockBackend, arguments: &[&str], terminal: bool) -> Result<Vec<u8>, Failure> {
    let answer = parse_and_run(mock, arguments)?;
    answer.render(None, terminal).map(|printed| printed.stdout)
}

const PREVIEW: [&str; 5] = ["document", "preview", ID, "--language", "en"];

#[test]
fn fr_cli_01_preview_pam() {
    let mock = MockBackend::new();
    mock.queue("document_preview", Ok(two_pages()));

    let bytes = stream(&mock, &PREVIEW, false).unwrap();

    let expected = [FIRST_HEADER, &FIRST_PIXELS, SECOND_HEADER, &SECOND_PIXELS].concat();
    assert_eq!(bytes, expected);
    assert!(bytes.starts_with(b"P7"));
    let call = &mock.calls()[0];
    assert_eq!(call.method, "document_preview");
    for part in ["first_page: 1", "last_page: 8", "language: En"] {
        assert!(
            call.arguments.contains(part),
            "{part} in {}",
            call.arguments
        );
    }
}

#[test]
fn fr_cli_01_preview_to_a_terminal_is_refused_before_anything_is_rendered() {
    let mock = MockBackend::new();
    mock.queue("document_preview", Ok(two_pages()));

    let failure = stream(&mock, &PREVIEW, true).unwrap_err();

    assert_eq!(failure.status(), 2);
    assert!(failure.line().contains(r#""code":"STDOUT_IS_TERMINAL""#));
    assert!(mock.calls().is_empty());
}

#[test]
fn fr_cli_01_preview_takes_no_path_option() {
    for flag in ["--output", "--out", "--path", "--file", "-o"] {
        let parsed = Args::try_parse_from(["wordlegger-cli", "document", "preview", ID, flag, "x"]);
        assert!(parsed.is_err(), "{flag}");
    }
}

#[test]
fn fr_cli_01_preview_page_zero_is_a_usage_error() {
    let parsed = Args::try_parse_from(["wordlegger-cli", "document", "preview", ID, "--page", "0"]);
    assert!(parsed.is_err());
}

#[test]
fn fr_cli_01_preview_json_is_metadata_without_pixels() {
    let mock = MockBackend::new();
    mock.queue("document_preview", Ok(two_pages()));
    let answer = parse_and_run(&mock, &PREVIEW).unwrap();

    // JSON is text, so a terminal takes it.
    let printed = answer.render(Some(Format::Json), true).unwrap();

    let shown: serde_json::Value = serde_json::from_slice(&printed.stdout).unwrap();
    let expected = json!({
        "page_count": 2,
        "pages": [
            {"index": 1, "width": 2, "height": 1, "sha256": FIRST_SHA256},
            {"index": 2, "width": 1, "height": 2, "sha256": SECOND_SHA256},
        ],
    });
    assert_eq!(shown, expected);
    assert!(!String::from_utf8(printed.stdout).unwrap().contains("rgba"));
}

#[test]
fn fr_cli_01_preview_of_a_document_without_pages_is_an_empty_stream() {
    let mock = MockBackend::new();
    mock.queue("document_preview", Ok(no_pages(0)));
    assert!(stream(&mock, &PREVIEW, false).unwrap().is_empty());

    let mock = MockBackend::new();
    mock.queue("document_preview", Ok(no_pages(0)));
    let answer = parse_and_run(&mock, &PREVIEW).unwrap();
    let printed = answer.render(Some(Format::Json), false).unwrap();
    let shown: serde_json::Value = serde_json::from_slice(&printed.stdout).unwrap();
    assert_eq!(shown, json!({"page_count": 0, "pages": []}));
}

#[test]
fn fr_cli_01_preview_asks_for_one_page_when_one_is_named() {
    let mock = MockBackend::new();
    mock.queue("document_preview", Ok(pixels(2, 2, 3)));

    let bytes = stream(&mock, &[&PREVIEW[..], &["--page", "2"]].concat(), false).unwrap();

    assert_eq!(bytes.windows(3).filter(|part| *part == b"P7\n").count(), 1);
    let arguments = &mock.calls()[0].arguments;
    assert!(arguments.contains("first_page: 2") && arguments.contains("last_page: 2"));
}

#[test]
fn fr_cli_01_preview_of_a_page_past_the_end_exits_5() {
    let mock = MockBackend::new();
    mock.queue("document_preview", Ok(no_pages(2)));

    let failure = stream(&mock, &[&PREVIEW[..], &["--page", "3"]].concat(), false).unwrap_err();

    assert_eq!(failure.status(), 5);
}

#[test]
fn fr_cli_01_preview_asks_again_for_pages_past_the_eighth() {
    let mock = MockBackend::new();
    mock.queue("document_preview", Ok(pixels(1, 8, 10)));
    mock.queue("document_preview", Ok(pixels(9, 10, 10)));

    let bytes = stream(&mock, &PREVIEW, false).unwrap();

    let header = b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n";
    let page = [&header[..], &[0, 0, 0, 255]].concat();
    assert_eq!(bytes, page.repeat(10));
    let calls = mock.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls[1].arguments.contains("first_page: 9"));
    assert!(calls[1].arguments.contains("last_page: 16"));
}

#[test]
fn fr_cli_01_the_template_and_issuer_reads_call_their_operations() {
    let template = format!("template_get(TemplateId(RecordId({ID})))");
    for (arguments, method) in [
        (&["issuer", "get"][..], "issuer_get()"),
        (&["template", "get", ID][..], template.as_str()),
        (
            &["template", "resolve", "--type", "invoice"][..],
            "template_resolve(Invoice, None, It)",
        ),
        (
            &[
                "template",
                "resolve",
                "--type",
                "credit_note",
                "--language",
                "en",
            ][..],
            "template_resolve(CreditNote, None, En)",
        ),
    ] {
        let call = call_of(arguments);
        // The call is shown as the mock formats it; only the shape is fixed.
        assert!(
            call.starts_with(method.split('(').next().unwrap()),
            "{arguments:?} {call}"
        );
        if !method.starts_with("template_get") {
            assert_eq!(call, method, "{arguments:?}");
        }
    }
}

#[test]
fn fr_cli_01_template_resolve_names_the_client() {
    let mock = MockBackend::new();
    let resolution = Resolution {
        resolved: None,
        source: None,
        rejected: Vec::new(),
    };
    mock.queue("template_resolve", Ok(resolution));

    let shown = text(
        &parse_and_run(
            &mock,
            &["template", "resolve", "--type", "invoice", "--client", ID],
        )
        .unwrap(),
        Format::Json,
    )
    .unwrap();

    let call = &mock.calls()[0];
    assert!(
        call.arguments.starts_with("(Invoice, Some(ClientId("),
        "{call:?}"
    );
    assert!(call.arguments.ends_with(", It)"), "{call:?}");
    let resolved: serde_json::Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(resolved["resolved"], serde_json::Value::Null);
}

#[test]
fn fr_cli_01_the_four_reads_are_cli_read_and_mcp_hidden() {
    for operation in [
        OperationId::DocumentPreview,
        OperationId::IssuerGet,
        OperationId::TemplateGet,
        OperationId::TemplateResolve,
    ] {
        let spec = operation.spec();
        assert_eq!(spec.cli, Exposure::Read, "{operation:?}");
        assert_eq!(spec.mcp, Exposure::Hidden, "{operation:?}");
    }
}
