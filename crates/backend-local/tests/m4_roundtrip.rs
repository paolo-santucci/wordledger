//! NFR-05 round trip of a populated schema-5 dataset: the version-3 generator
//! fills every finance table, then the archive is backed up, verified, restored
//! and exported again with no difference in counts or per-currency totals. A
//! finance total that does not reconcile activates nothing.
//!
//! Each test runs again in a child process with its own `XDG_DATA_HOME`. Where
//! that is not honoured, the development profiles it made are removed at the end.

#[path = "support/issuing.rs"]
mod issuing;

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
use wl_application::{
    ArchiveCodec, ArchiveManifest, BusinessStore, BusinessTx, ExtractLimits, ProfileCatalog,
};
use wl_backend_api::{
    AllocationInput, ArchiveRejection, BackendError, BatchSelection, BuildInfo, CancelToken,
    CashAmounts, CivilDate, CivilDateTime, ClientId, CrmBackend, DocumentTarget, Execution,
    ExportFormat, ExportRequest, FinanceBackend, FinanceSettingsAdmin, FixtureAdmin, FixtureSize,
    IdempotencyKey, InvoiceBatchRequest, IssueInvoice, ItemPricing, JobId, NewCashMovement,
    NewClient, NewInvoiceDraft, NewJob, OperationStage, Outcome, PartyKind, PaymentId, PricingMode,
    ProgressSink, RateChoice, RateInput, ReportKind, RestoreAdmin, Result, Reversal, StageRestore,
    SummaryQuery, UserConfirmed, WorkBackend,
};
use wl_backend_local::{ArchiveProtection, DiagnosticsBackend, GuiBackend};
use wl_backup::ZipAgeCodec;
use wl_domain::DatasetSummary;
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog};
use wl_platform::SystemClock;

const CHILD: &str = "WL_M4_ROUNDTRIP_CHILD";
const SEED: u64 = 20_261_213;
const FINANCE_TABLES: usize = 21;

/// Runs `body` in a child of this test binary with a data directory of its own.
fn isolated(test: &str, body: impl FnOnce(&Path)) {
    if let Some(work) = env::var_os(CHILD) {
        return body(Path::new(&work));
    }
    let work = tempfile::tempdir().unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, work.path())
        .env("XDG_DATA_HOME", work.path().join("data"))
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed in its child process");
}

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

/// A development profile that no other run uses, removed with all it holds.
struct Profile(String);

impl Profile {
    fn new(role: &str) -> Self {
        Self(format!("m4-roundtrip-{role}-{}", std::process::id()))
    }

    fn root(&self) -> PathBuf {
        wl_platform::development_profile_dir(&self.0).unwrap()
    }

    fn diagnostics(&self) -> DiagnosticsBackend {
        let build = BuildInfo {
            git_sha: "test".to_owned(),
            toolchain: "test".to_owned(),
            profile: "debug".to_owned(),
        };
        DiagnosticsBackend::open(&self.0, build).unwrap()
    }

    fn gui(&self) -> GuiBackend {
        GuiBackend::open_profile(&self.0).unwrap()
    }

    fn summary(&self) -> DatasetSummary {
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(self.root()));
        store.read(|tx| tx.summary()).unwrap()
    }

    fn has_dataset(&self) -> bool {
        let catalog = SqliteProfileCatalog::new(self.root());
        catalog.active().unwrap().is_some()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        // Best effort: only synthetic data can be left.
        let _ = fs::remove_dir_all(self.root());
    }
}

struct Published {
    archive: PathBuf,
    manifest: ArchiveManifest,
}

/// One plaintext backup of `profile` in `work/name`, read back with the codec,
/// which checks every entry against the manifest.
fn publish(profile: &Profile, work: &Path, name: &str) -> Published {
    let destination = work.join(name);
    fs::create_dir(&destination).unwrap();
    let backup = profile
        .diagnostics()
        .backup(&destination, ArchiveProtection::Plaintext)
        .unwrap();
    let archive = destination.join(backup.file_name);
    let manifest = extract(&archive, &work.join(format!("{name}-extracted")));
    Published { archive, manifest }
}

fn extract(archive: &Path, into: &Path) -> ArchiveManifest {
    let staging = tempfile::tempdir().unwrap();
    let codec = ZipAgeCodec::new(SystemClock);
    let plain = codec.open(archive, None, staging.path()).unwrap();
    codec
        .extract(&plain, &ExtractLimits::default(), into)
        .unwrap()
}

/// The hash of every exported file but the audit trail, which a restore extends.
fn exports(manifest: &ArchiveManifest) -> BTreeMap<String, String> {
    manifest
        .entries
        .iter()
        .filter(|entry| entry.path.starts_with("export/") && !entry.path.contains("audit_event"))
        .map(|entry| (entry.path.clone(), entry.sha256.clone()))
        .collect()
}

/// The finance tables of a summary with their row counts.
fn finance_counts(summary: &DatasetSummary) -> Vec<(String, u64)> {
    counted_by_name(&summary.counts)
        .into_iter()
        .filter(|(table, _)| table.starts_with("fin_"))
        .collect()
}

/// `RecordCounts` by field name, read from its `Debug` form so that a table
/// added later is counted too.
fn counted_by_name(counts: &wl_domain::RecordCounts) -> Vec<(String, u64)> {
    let text = format!("{counts:?}");
    let body = text.split_once('{').unwrap().1.trim_end_matches('}');
    body.split(',')
        .map(|field| {
            let (name, value) = field.split_once(':').unwrap();
            (name.trim().to_owned(), value.trim().parse().unwrap())
        })
        .collect()
}

fn date() -> CivilDate {
    CivilDate::parse("2026-12-01").unwrap()
}

/// Plans, then confirms what the plan showed.
fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan: {:?}", run(Execution::DryRun));
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
    }
}

/// A completed job of 3.00 USD for `client`.
fn completed_job(gui: &GuiBackend, client: ClientId) -> JobId {
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some("USD".into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("3.00".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let completed = CivilDateTime::parse("2026-11-30T12:00").unwrap();
    gui.complete_job(job.id, job.revision, completed).unwrap();
    job.id
}

/// The finance tables the generator leaves empty: a batch run, and two part
/// payments of which the first is reversed, so that its share moves to the
/// second, and then the whole second movement is reversed.
fn add_batch_and_corrections(gui: &GuiBackend) {
    let client = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic round trip".into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: Some("USD".into()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    let client = gui.create_client(&client, None).unwrap().id;
    let batch = InvoiceBatchRequest {
        selection: BatchSelection {
            jobs: vec![completed_job(gui, client)],
            ..BatchSelection::default()
        },
        components: Vec::new(),
    };
    let key = IdempotencyKey("m4-roundtrip-batch".into());
    let report = confirmed(|ex| gui.commit_invoice_batch(&batch, &key, ex));
    assert_eq!(report.items.len(), 1);

    let draft = NewInvoiceDraft {
        client,
        currency: "USD".into(),
        jobs: vec![completed_job(gui, client)],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = IssueInvoice {
        document: issuing::options(),
        issue_on: date(),
        due_on: None,
        rate: Some(RateInput {
            rate: "0.335".into(),
            rate_on: date(),
            catalogue_rate: None,
        }),
    };
    let invoice = confirmed(|ex| {
        gui.issue_invoice(
            draft.id,
            draft.revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    });
    let payment = NewCashMovement {
        client,
        currency: "USD".into(),
        date: date(),
        amounts: CashAmounts::Gross("1.00".into()),
        rate: request.rate.clone(),
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations: vec![AllocationInput {
            document: DocumentTarget::Invoice(invoice.id),
            document_amount: "1.00".into(),
            cash_amount: None,
            effective_on: None,
        }],
    };
    let first = confirmed(|ex| gui.record_payment(&payment, None, ex));
    let second = confirmed(|ex| gui.record_payment(&payment, None, ex));
    let reversal = Reversal {
        effective_on: date(),
        reason: "Synthetic".into(),
    };
    let allocation = &first.settlements[0];
    let revision = gui.invoice(invoice.id).unwrap().revision;
    confirmed(|ex| gui.reverse_settlement(allocation.id.unwrap(), revision, &reversal, ex));
    let allocation = &second.settlements[0];
    let revision = gui.invoice(invoice.id).unwrap().revision;
    confirmed(|ex| gui.reverse_settlement(allocation.id.unwrap(), revision, &reversal, ex));
    let second = second.row.id.id;
    let movement = gui.payment(PaymentId(second)).unwrap();
    confirmed(|ex| gui.reverse_payment(PaymentId(second), movement.row.revision, &reversal, ex));
}

/// The period summary of the whole fixture, as the owner saves it.
fn report(gui: &GuiBackend, destination: &Path) -> String {
    let request = ExportRequest {
        report: ReportKind::Summary(SummaryQuery {
            from: CivilDate::parse("2000-01-01").unwrap(),
            to: CivilDate::parse("2099-12-31").unwrap(),
            client: None,
        }),
        format: ExportFormat::Csv,
    };
    gui.save_export(&request, destination).unwrap();
    fs::read_to_string(destination).unwrap()
}

#[test]
fn a_generated_finance_dataset_survives_backup_verify_restore_and_export() {
    isolated(
        "a_generated_finance_dataset_survives_backup_verify_restore_and_export",
        |work| {
            assert_eq!(wl_fixtures::GENERATOR_VERSION, 4);
            let source = Profile::new("source");
            source.diagnostics().seed(FixtureSize::Small, SEED).unwrap();
            issuing::ready(&source.gui());
            add_batch_and_corrections(&source.gui());
            let first = publish(&source, work, "first");
            let tables = finance_counts(&first.manifest.summary);
            assert_eq!(tables.len(), FINANCE_TABLES);
            for (table, rows) in &tables {
                assert!(*rows > 0, "{table} is not exercised");
            }
            let target = Profile::new("target");
            let gui = target.gui();
            let request = StageRestore {
                archive: first.archive.clone(),
                identity: None,
            };

            let staged = gui
                .stage_restore(request, &Quiet, &CancelToken::default())
                .unwrap();
            gui.activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
                .unwrap();

            assert_eq!(staged.summary, first.manifest.summary);
            let mut expected = first.manifest.summary.clone();
            expected.counts.audit_event = target.summary().counts.audit_event;
            assert_eq!(target.summary(), expected);
            let second = publish(&target, work, "second");
            let mut exported = second.manifest.summary.clone();
            exported.counts.audit_event = expected.counts.audit_event;
            assert_eq!(exported, expected);
            let files = exports(&first.manifest);
            for (table, _) in &tables {
                assert!(
                    files.contains_key(&format!("export/json/{table}.json")),
                    "{table} is not exported"
                );
            }
            assert_eq!(exports(&second.manifest), files);
            assert_eq!(
                report(&target.gui(), &work.join("target.csv")),
                report(&source.gui(), &work.join("source.csv"))
            );
        },
    );
}

/// The archive of `published` rebuilt whole, with every hash valid, around a
/// manifest that states one minor unit more in a finance total.
fn with_a_tampered_total(published: &Published, work: &Path) -> PathBuf {
    let tree = work.join("tampered");
    let status = Command::new("unzip")
        .arg("-q")
        .arg(&published.archive)
        .arg("-d")
        .arg(&tree)
        .status()
        .expect("unzip is missing");
    assert!(status.success());
    for generated in ["manifest.json", "SHA256SUMS", "README-RECOVERY.txt"] {
        fs::remove_file(tree.join(generated)).unwrap();
    }
    let mut manifest = published.manifest.clone();
    manifest
        .summary
        .totals
        .add("fin_invoice.total_minor", "EUR", 1)
        .unwrap();
    assert_ne!(manifest.summary, published.manifest.summary);
    let plain = ZipAgeCodec::new(SystemClock)
        .build(&tree, &manifest)
        .unwrap();
    plain.path
}

#[test]
fn an_archive_with_a_tampered_finance_total_is_refused_and_nothing_is_activated() {
    isolated(
        "an_archive_with_a_tampered_finance_total_is_refused_and_nothing_is_activated",
        |work| {
            let source = Profile::new("untouched");
            source.diagnostics().seed(FixtureSize::Small, SEED).unwrap();
            let published = publish(&source, work, "sound");
            let archive = with_a_tampered_total(&published, work);
            let target = Profile::new("refusing");
            let request = StageRestore {
                archive,
                identity: None,
            };

            let refused = target
                .gui()
                .stage_restore(request, &Quiet, &CancelToken::default());

            assert_eq!(
                refused.map(drop),
                Err(BackendError::ArchiveRejected(
                    ArchiveRejection::ReconciliationMismatch
                ))
            );
            assert!(!target.has_dataset());
        },
    );
}
