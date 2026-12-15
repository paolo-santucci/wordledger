//! What issuing needs since M5: the render worker, a saved issuer and an
//! explicit ordinary PDF where no validator is configured.

// Each test binary uses what it needs of this.
#![allow(dead_code)]

use std::process::Command;

use wl_backend_api::{
    ArchiveChoice, DocumentBackend, DocumentSettingsAdmin, IssueDocumentOptions, IssuerInput,
    Language,
};
use wl_backend_local::GuiBackend;

/// The options of an issue with neither a validator nor a client locale.
pub fn options() -> IssueDocumentOptions {
    IssueDocumentOptions {
        template: None,
        language: Some(Language::En),
        format: ArchiveChoice::OrdinaryConfirmed,
    }
}

/// The worker is not part of this package: the test builds it. Where Cargo
/// cannot run, as under Wine, a workspace build has made it already.
pub fn build_worker() {
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "--quiet",
            "--locked",
            "-p",
            "wordlegger-render-worker",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status();
    if let Ok(status) = status {
        assert!(status.success(), "the render worker does not build");
    }
}

/// The issuer every sample saves.
pub fn issuer() -> IssuerInput {
    IssuerInput {
        legal_name: "Synthetic Studio".into(),
        address: "1 Test Street".into(),
        country: Some("IT".into()),
        vat_id: None,
        tax_code: None,
        email: None,
        phone: None,
        payment_details: None,
        logo: Default::default(),
    }
}

pub fn ready(gui: &GuiBackend) {
    build_worker();
    // A seeded dataset already holds one.
    let revision = gui.issuer_get().unwrap().revision;
    gui.issuer_save(revision, &issuer()).unwrap();
}
