//! What issuing needs since M5: the render worker, a saved issuer and an
//! explicit ordinary PDF where no validator is configured.

// Each test binary uses what it needs of this.
#![allow(dead_code)]

use std::process::Command;
use std::sync::OnceLock;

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
///
/// The build runs once per test binary. Tests run in parallel, and every Cargo
/// build links the worker into `target/<profile>` again; a test that spawns the
/// worker while another one is linking it can find it missing or locked, which
/// the backend reports only as `RENDER_FAILED`.
pub fn build_worker() {
    static BUILT: OnceLock<bool> = OnceLock::new();
    let built = BUILT.get_or_init(|| {
        let status = Command::new(env!("CARGO"))
            .args([
                "build",
                "--quiet",
                "--locked",
                "-p",
                "wordledger-render-worker",
            ])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status();
        // Cargo that cannot start leaves the worker to an earlier build.
        status.map_or(true, |status| status.success())
    });
    assert!(*built, "the render worker does not build");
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
