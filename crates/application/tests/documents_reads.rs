//! Regeneration, capture, preview, export and integrity of issued and
//! generated documents, over the financial fake.

#[path = "support/doubles.rs"]
mod doubles;
#[path = "support/finance_fake.rs"]
mod finance_fake;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use doubles::fake_sha256;
use doubles::{FailingValidator, MemoryBlobStore, PassingValidator, ScriptedRenderer, Step};
use finance_fake::{Fake, now};
use serde_json::Value;
use wl_application::documents::bundle;
use wl_application::documents::facts::SnapshotCodec;
use wl_application::documents::issuance::{
    IssuancePorts, IssueTemplates, IssuedCopy, ResolvedTemplate, TemplateRequest, WorkingCopies,
};
use wl_application::documents::preview;
use wl_application::documents::renditions::{self, DocumentPorts};
use wl_application::documents::*;
use wl_application::files::{
    DesktopPort, FileEntryTx, FileStat, Filesystem, FolderTx, ListedEntry, ManagedFs, Placement,
};
use wl_application::finance::{CashRef, StoredCash, credits, invoices};
use wl_application::runner::UseCase;
use wl_application::templates::{
    Bundle, BundleInput, ImportLimits, PackageFile, TemplateManifest, TemplatePackager, TemplateTx,
    UnpackedPackage,
};
use wl_application::{
    AccessGate, AuditActor, Fingerprinter, Grant, HeldLock, LockKind, ProfileLock, StoredClient,
    StoredJob, StoredJobPricing,
};
use wl_backend_api::*;
use wl_domain::files::RelPath;
use wl_domain::{CivilDate, FixedClock, HumanCode, IdSource, RecordId, UtcTimestamp};

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn acme() -> ClientId {
    ClientId(id(1))
}

fn date(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

struct Hashing;

impl Fingerprinter for Hashing {
    fn of<T: Serialize + ?Sized>(&self, value: &T) -> Result<String> {
        Ok(fake_sha256(&Json.encode(value)?))
    }
}

struct Json;

fn strip(value: &mut Value, member: &str) {
    match value {
        Value::Object(map) => {
            map.remove(member);
            map.values_mut().for_each(|item| strip(item, member));
        }
        Value::Array(items) => items.iter_mut().for_each(|item| strip(item, member)),
        _ => {}
    }
}

impl SnapshotCodec for Json {
    fn encode<V: Serialize + ?Sized>(&self, value: &V) -> Result<Vec<u8>> {
        let value = serde_json::to_value(value).map_err(|_| BackendError::InvalidValue)?;
        Ok(value.to_string().into_bytes())
    }
    fn encode_without<V: Serialize + ?Sized>(&self, value: &V, member: &str) -> Result<Vec<u8>> {
        let mut value = serde_json::to_value(value).map_err(|_| BackendError::InvalidValue)?;
        strip(&mut value, member);
        Ok(value.to_string().into_bytes())
    }
    fn decode<V: DeserializeOwned>(&self, json: &[u8]) -> Result<V> {
        serde_json::from_slice(json).map_err(|_| BackendError::DatasetDamaged)
    }
}

struct Templates;

const VERSION: u8 = 0x77;

impl IssueTemplates for Templates {
    fn resolve<Tx: TemplateTx + BlobTx>(
        &self,
        _: &mut Tx,
        request: &TemplateRequest,
    ) -> Result<ResolvedTemplate> {
        let file = |path: &str, kind| RenderFile {
            path: VirtualPath(path.to_owned()),
            kind,
            bytes: Arc::from(path.as_bytes()),
        };
        Ok(ResolvedTemplate {
            version: request.explicit.unwrap_or(TemplateVersionId(id(VERSION))),
            main: VirtualPath("main.typ".to_owned()),
            files: vec![
                file("main.typ", RenderFileKind::Source),
                file("strings.json", RenderFileKind::Data),
                file("template.json", RenderFileKind::Data),
            ],
            parameters: vec![ParameterView {
                key: "footer".to_owned(),
                kind: ParameterKind::Text,
                label: LocalizedText {
                    it: "Piè".to_owned(),
                    en: "Footer".to_owned(),
                },
                default: ParamValue::Text(String::new()),
                min: None,
                max: None,
                choices: Vec::new(),
                max_chars: Some(200),
            }],
        })
    }

    fn sample<Tx: TemplateTx + BlobTx>(&self, _: &mut Tx, _: TemplateVersionId) -> Result<Vec<u8>> {
        Err(BackendError::TemplateInvalid)
    }
}

#[derive(Default)]
struct Packager(Mutex<Vec<BundleInput>>);

impl TemplatePackager for Packager {
    fn unpack(&self, _: &[u8], _: ImportLimits) -> Result<UnpackedPackage> {
        unimplemented!("issuance imports nothing")
    }
    fn manifest(&self, _: &[u8]) -> Result<TemplateManifest> {
        unimplemented!("issuance reads no manifest")
    }
    fn pack(&self, _: &[PackageFile]) -> Result<Vec<u8>> {
        unimplemented!("issuance packs nothing")
    }
    fn bundle(&self, input: &BundleInput) -> Result<Bundle> {
        self.0.lock().unwrap().push(input.clone());
        Ok(Bundle {
            bytes: [&b"ZIP "[..], &input.data_json].concat(),
            omitted: Vec::new(),
        })
    }
}

#[derive(Default)]
struct Copies {
    /// Refuse the write with this reason.
    refuse: Mutex<Option<SkipReason>>,
    written: Mutex<Vec<(RenditionId, String)>>,
}

impl WorkingCopies for Copies {
    type Written = (RenditionId, String);
    fn write(&self, copy: &IssuedCopy<'_>) -> std::result::Result<Self::Written, SkipReason> {
        match *self.refuse.lock().unwrap() {
            Some(reason) => Err(reason),
            None => Ok((copy.rendition, copy.number.to_owned())),
        }
    }
    fn record<Tx: FolderTx + FileEntryTx + BlobTx>(
        &self,
        _: &mut Tx,
        written: Self::Written,
        _: &dyn IdSource,
        _: UtcTimestamp,
    ) -> Result<FileEntryId> {
        self.written.lock().unwrap().push(written);
        Ok(FileEntryId(id(0xee)))
    }
    fn recorded<Tx: FileEntryTx>(
        &self,
        _: &mut Tx,
        _: RecordKey,
        rendition: RenditionId,
    ) -> Result<Option<FileEntryId>> {
        let written = self.written.lock().unwrap();
        let found = written.iter().any(|(done, _)| *done == rendition);
        Ok(found.then_some(FileEntryId(id(0xee))))
    }
}

#[derive(Clone, Default)]
struct Probe;

impl ProfileLock for Probe {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(()))
    }
}

impl AccessGate for Probe {
    fn guarded<T>(
        &self,
        _: OperationId,
        _: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        action(Grant {
            policy_revision: Some(1),
        })
    }
}

fn client() -> StoredClient {
    StoredClient {
        id: acme(),
        code: HumanCode::parse("CL-000001").unwrap(),
        kind: "client".to_owned(),
        name: "Synthetic client".to_owned(),
        company: None,
        salutation: None,
        address: Some("2 Imaginary Square".to_owned()),
        country: Some("IT".to_owned()),
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        notes: None,
        locale: Some("it".to_owned()),
        currency: "EUR".to_owned(),
        minimum_fee_minor: None,
        minimum_fee_scope: None,
        invoice_threshold_minor: None,
        invoice_period: None,
        payment_terms_days: Some(60),
        pm_contact: None,
        converted_at: None,
        archived_at: None,
        created_at: now(),
        revision: 0,
    }
}

fn job(n: u8, currency: &str, amount_minor: i64) -> StoredJob {
    StoredJob {
        id: JobId(id(0x60 + n)),
        code: HumanCode::parse(&format!("JB-{n:06}")).unwrap(),
        client: acme(),
        project: None,
        contact: None,
        name: format!("Synthetic job {n}"),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: currency.to_owned(),
        pricing: StoredJobPricing::Legacy {
            quantity: "1".to_owned(),
            unit_price_minor: amount_minor,
            amount_minor,
        },
        assigned_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: "delivered".to_owned(),
        work_notes: None,
        instructions: None,
        origin_quote: None,
        origin_quote_item: None,
        created_at: now(),
        revision: 0,
    }
}

fn issuer() -> StoredIssuer {
    StoredIssuer {
        legal_name: "Synthetic Translation Studio".to_owned(),
        address: "1 Example Street".to_owned(),
        country: Some("IT".to_owned()),
        vat_id: None,
        tax_code: None,
        email: None,
        phone: None,
        payment_details: None,
        logo_sha256: None,
        revision: 3,
    }
}

#[derive(Default)]
struct Desktop {
    answer: Option<DesktopUnavailable>,
    seen: Mutex<Vec<(String, Vec<u8>)>>,
}

impl DesktopPort for Desktop {
    fn open(&self, _: &Path) -> Result<DesktopOutcome> {
        Ok(self
            .answer
            .map_or(DesktopOutcome::Done, DesktopOutcome::Unavailable))
    }
    fn print(&self, path: &Path) -> Result<DesktopOutcome> {
        self.open(path)
    }
    fn trash(&self, _: &Path) -> Result<DesktopOutcome> {
        unimplemented!()
    }
    fn reveal(&self, _: &Path) -> Result<DesktopOutcome> {
        unimplemented!()
    }
    fn choose_file(&self) -> Result<Option<UserChosenPath>> {
        unimplemented!()
    }
    fn choose_folder(&self) -> Result<Option<UserChosenPath>> {
        unimplemented!()
    }
    fn viewer_copy(&self, name: &str, bytes: &[u8]) -> Result<PathBuf> {
        self.seen
            .lock()
            .unwrap()
            .push((name.to_owned(), bytes.to_vec()));
        Ok(PathBuf::from("/outbox").join(name))
    }
}

/// Files by absolute path; only what saving and reading a chosen file need.
#[derive(Clone, Default)]
struct Disk(Arc<Mutex<std::collections::BTreeMap<PathBuf, Vec<u8>>>>);

struct Root(Disk, PathBuf);

impl Filesystem for Disk {
    type Root = Root;
    fn open_root(&self, root: &Path) -> Result<Root> {
        Ok(Root(self.clone(), root.to_owned()))
    }
    fn stat_external(&self, _: &Path) -> Result<Option<FileStat>> {
        unimplemented!()
    }
    fn read_external(&self, path: &Path) -> Result<Vec<u8>> {
        let files = self.0.lock().unwrap();
        files.get(path).cloned().ok_or(BackendError::FileMissing)
    }
}

impl ManagedFs for Root {
    fn resolve(&self, _: &RelPath) -> Result<PathBuf> {
        unimplemented!()
    }
    fn relative(&self, _: &Path) -> Result<Option<RelPath>> {
        unimplemented!()
    }
    fn ensure_dir(&self, _: &RelPath) -> Result<()> {
        unimplemented!()
    }
    fn place(
        &self,
        bytes: &[u8],
        path: &RelPath,
        _: Option<ConflictResolution>,
    ) -> Result<Placement> {
        let mut files = (self.0).0.lock().unwrap();
        let target = self.1.join(path.as_str());
        if files.contains_key(&target) {
            return Ok(Placement::Conflict);
        }
        files.insert(target, bytes.to_vec());
        Ok(Placement::Placed(path.clone()))
    }
    fn move_in(
        &self,
        _: &UserChosenPath,
        _: &RelPath,
        _: Option<ConflictResolution>,
    ) -> Result<Placement> {
        unimplemented!()
    }
    fn stat(&self, _: &RelPath) -> Result<Option<FileStat>> {
        unimplemented!()
    }
    fn read(&self, _: &RelPath) -> Result<Vec<u8>> {
        unimplemented!()
    }
    fn hash(&self, _: &RelPath) -> Result<String> {
        unimplemented!()
    }
    fn list(&self, _: Option<&RelPath>) -> Result<Vec<ListedEntry>> {
        unimplemented!()
    }
    fn rename_no_replace(&self, _: &RelPath, _: &RelPath) -> Result<()> {
        unimplemented!()
    }
    fn trash(&self, _: &RelPath) -> Result<DesktopOutcome> {
        unimplemented!()
    }
    fn delete_permanently(&self, _: &RelPath) -> Result<()> {
        unimplemented!()
    }
    fn remove_created(&self, _: &RelPath, _: &str) -> Result<bool> {
        unimplemented!()
    }
}

struct World {
    fake: Fake,
    renderer: ScriptedRenderer,
    blobs: MemoryBlobStore,
    packager: Packager,
    copies: Copies,
}

type Runner = UseCase<Fake, Probe, Probe, Hashing>;

impl World {
    fn new() -> Self {
        Self::with([])
    }

    /// Jobs 1 to 4, an issuer, and `steps` before one page per render.
    fn with(steps: impl IntoIterator<Item = Step>) -> Self {
        let fake = Fake::default();
        fake.edit(|data| {
            data.clients = vec![client()];
            data.jobs = (1..=4).map(|n| job(n, "EUR", 123_456)).collect();
            data.docs.issuer = Some(issuer());
        });
        let mut script: Vec<Step> = steps.into_iter().collect();
        script.extend(std::iter::repeat_n(Step::Pages(1), 40));
        Self {
            fake,
            renderer: ScriptedRenderer::new(script),
            blobs: MemoryBlobStore::default(),
            packager: Packager::default(),
            copies: Copies::default(),
        }
    }

    fn run(&self) -> Runner {
        UseCase::new(
            self.fake.clone(),
            Probe,
            Probe,
            Hashing,
            Box::new(FixedClock::new(now())),
            Box::new(self.fake.clone()),
            Box::new(self.fake.clone()),
            AuditActor::Cli,
        )
    }

    fn ports(&self) -> DocumentPorts<'_, Json, Templates> {
        DocumentPorts {
            renderer: &self.renderer,
            validator: &PassingValidator,
            blobs: &self.blobs,
            packager: &self.packager,
            codec: &Json,
            templates: &Templates,
        }
    }

    fn issuance<'a>(
        &'a self,
        cancel: &'a CancelToken,
    ) -> IssuancePorts<'a, Json, Templates, Copies> {
        IssuancePorts {
            renderer: &self.renderer,
            validator: &PassingValidator,
            blobs: &self.blobs,
            packager: &self.packager,
            codec: &Json,
            templates: &Templates,
            copies: &self.copies,
            cancel,
        }
    }

    fn draft(&self, job: u8) -> InvoiceDetail {
        let request = NewInvoiceDraft {
            client: acme(),
            currency: "EUR".to_owned(),
            jobs: vec![JobId(id(0x60 + job))],
            components: vec![ComponentInput {
                kind: ComponentKind::Tax,
                label: "IVA".to_owned(),
                value: ComponentValue::Percent("22".to_owned()),
                taxable: false,
            }],
            notes: None,
            due_on: None,
        };
        invoices::create_draft(&self.run(), &request, None).unwrap()
    }

    /// An invoice issued with its document.
    fn issued(&self, job: u8) -> InvoiceDetail {
        let draft = self.draft(job);
        let cancel = CancelToken::default();
        let issue = |execution| {
            invoices::issue_documented(
                &self.run(),
                &self.issuance(&cancel),
                draft.id,
                draft.revision,
                &request(),
                None,
                execution,
            )
            .unwrap()
        };
        let Outcome::Planned(plan) = issue(Execution::DryRun) else {
            panic!("a dry run applies nothing");
        };
        let Outcome::Applied(detail) = issue(Execution::Confirm(plan.token)) else {
            panic!("a confirmed issue applies");
        };
        detail
    }

    /// An invoice issued before documents existed.
    fn issued_without_facts(&self, job: u8) -> InvoiceDetail {
        let draft = self.draft(job);
        let run = self.run();
        let issue = |execution| {
            invoices::issue(&run, draft.id, draft.revision, &request(), None, execution).unwrap()
        };
        let Outcome::Planned(plan) = issue(Execution::DryRun) else {
            panic!("a dry run applies nothing");
        };
        let Outcome::Applied(detail) = issue(Execution::Confirm(plan.token)) else {
            panic!("a confirmed issue applies");
        };
        detail
    }

    fn renditions(&self) -> Vec<StoredRendition> {
        self.fake.data().docs.renditions
    }

    fn json(&self, sha256: &str) -> Value {
        serde_json::from_slice(&self.blobs.get(sha256).unwrap()).unwrap()
    }

    /// The data the last render was given.
    fn rendered(&self) -> Value {
        let job = self.renderer.jobs().pop().unwrap();
        let data = job.files.iter().find(|file| file.path.0 == "data.json");
        serde_json::from_slice(&data.unwrap().bytes).unwrap()
    }

    fn regenerate(
        &self,
        source: RenditionId,
        language: Language,
        key: &str,
    ) -> Result<RenditionView> {
        renditions::regenerate(
            &self.run(),
            &self.ports(),
            source,
            &Regenerate {
                language: Some(language),
                ..Regenerate::default()
            },
            &IdempotencyKey(key.to_owned()),
            &CancelToken::default(),
        )
    }

    fn generate(
        &self,
        record: RecordRef,
        doc_type: DocumentType,
        language: Language,
    ) -> Result<RenditionView> {
        let request = GenerateDocument {
            record,
            doc_type,
            period: (doc_type == DocumentType::AccountStatement)
                .then(|| (date("2027-01-01"), date("2027-01-31"))),
            template: None,
            language,
            format: PdfFormat::Pdf,
        };
        let key = IdempotencyKey(format!("{}-{language:?}", doc_type.code()));
        renditions::generate(
            &self.run(),
            &self.ports(),
            &request,
            &key,
            &CancelToken::default(),
        )
    }

    fn preview(&self, source: PreviewSource) -> Result<PreviewPages> {
        let request = PreviewRequest {
            doc_type: None,
            period: None,
            source,
            template: None,
            params: None,
            language: Language::It,
            first_page: 1,
            last_page: 8,
            pixels_per_pt: "1".to_owned(),
        };
        preview::preview(
            &self.run(),
            &self.ports(),
            &request,
            &CancelToken::default(),
        )
    }

    fn capture(&self, invoice: &InvoiceDetail, execution: Execution) -> Result<Outcome<FactsView>> {
        renditions::capture_facts(
            &self.run(),
            &self.blobs,
            &Json,
            &Disk::default(),
            record(RecordKind::Invoice, invoice.id.0),
            invoice.revision,
            &CaptureFacts {
                issuer: issuer_input(),
                language: Language::It,
            },
            execution,
        )
    }

    fn confirm_capture(&self, invoice: &InvoiceDetail) -> FactsView {
        let Outcome::Planned(plan) = self.capture(invoice, Execution::DryRun).unwrap() else {
            panic!("a dry run applies nothing");
        };
        match self
            .capture(invoice, Execution::Confirm(plan.token))
            .unwrap()
        {
            Outcome::Applied(view) => view,
            Outcome::Planned(_) => panic!("a confirmed capture applies"),
        }
    }
}

fn record(kind: RecordKind, id: RecordId) -> RecordRef {
    RecordRef {
        kind,
        id,
        code: None,
        number: None,
    }
}

fn request() -> IssueInvoice {
    IssueInvoice {
        document: Default::default(),
        issue_on: date("2027-01-10"),
        due_on: None,
        rate: None,
    }
}

/// The stored issuer as the owner would type it.
fn issuer_input() -> IssuerInput {
    let stored = issuer();
    IssuerInput {
        legal_name: stored.legal_name,
        address: stored.address,
        country: stored.country,
        vat_id: None,
        tax_code: None,
        email: None,
        phone: None,
        payment_details: None,
        logo: Patch::Keep,
    }
}

#[test]
fn fr_tpl_12_regeneration_uses_frozen_facts_only() {
    let world = World::new();
    world.issued(1);
    let original = world.renditions()[0].clone();
    let frozen = world.json(&original.snapshot_sha256);

    world.fake.edit(|data| {
        data.clients[0].name = "Renamed client".to_owned();
        data.jobs[0] = job(1, "EUR", 999);
        data.docs.issuer.as_mut().unwrap().legal_name = "Renamed studio".to_owned();
    });
    let view = world
        .regenerate(original.id, Language::En, "again")
        .unwrap();

    assert_eq!(view.role, RenditionRole::Regeneration);
    assert_eq!(view.language, Language::En);
    assert_eq!(view.integrity, IntegrityState::Intact);
    let renders = world.renderer.jobs().len();
    let english = world.rendered();
    assert_eq!(english["client"]["name"], frozen["client"]["name"]);
    assert_eq!(english["issuer"], frozen["issuer"]);
    assert_eq!(
        english["totals"]["total"]["amount"],
        frozen["totals"]["total"]["amount"]
    );
    assert_eq!(english["totals"]["total"]["display"], "€1,506.16");
    assert_eq!(world.renditions()[0], original);

    let replay = world
        .regenerate(original.id, Language::En, "again")
        .unwrap();
    assert_eq!(replay.id, view.id);
    assert_eq!(
        world.renderer.jobs().len(),
        renders,
        "a replay renders nothing"
    );
}

#[test]
fn fr_tpl_12_failed_regeneration_adds_no_row_and_no_second_original() {
    let world = World::with([Step::Pages(1), Step::Failure(RenderFailure::Compile)]);
    let invoice = world.issued(1);
    let before = world.renditions();

    let failed = world.regenerate(before[0].id, Language::En, "fails");

    assert_eq!(failed.unwrap_err(), BackendError::RenderFailed);
    assert_eq!(world.renditions(), before);
    let again = world.generate(
        record(RecordKind::Invoice, invoice.id.0),
        DocumentType::Invoice,
        Language::It,
    );
    assert_eq!(again.unwrap_err(), BackendError::OriginalExists);
}

#[test]
fn fr_tpl_11_pdf_a_regeneration_needs_a_passed_validation() {
    let world = World::new();
    world.issued(1);
    let before = world.renditions();
    let ports = DocumentPorts {
        validator: &FailingValidator,
        ..world.ports()
    };

    let failed = renditions::regenerate(
        &world.run(),
        &ports,
        before[0].id,
        &Regenerate::default(),
        &IdempotencyKey("invalid".to_owned()),
        &CancelToken::default(),
    );

    assert_eq!(failed.unwrap_err(), BackendError::PdfValidationFailed);
    assert_eq!(world.renditions(), before);
}

#[test]
fn fr_tpl_12_m4_record_without_facts() {
    let world = World::new();
    let invoice = world.issued_without_facts(1);
    let reference = record(RecordKind::Invoice, invoice.id.0);
    let generate = || world.generate(reference.clone(), DocumentType::Invoice, Language::It);
    let previewed = || world.preview(PreviewSource::Record(reference.clone()));
    assert_eq!(generate().unwrap_err(), BackendError::FactsMissing);
    assert_eq!(previewed().unwrap_err(), BackendError::FactsMissing);
    let stored = world.fake.data().invoices;

    let stale = InvoiceDetail {
        revision: invoice.revision + 1,
        ..invoice.clone()
    };
    let refused = world.capture(&stale, Execution::DryRun);
    assert_eq!(refused.unwrap_err(), BackendError::Conflict);
    let view = world.confirm_capture(&invoice);

    assert!(view.captured_after_issue);
    assert_eq!(world.fake.data().invoices, stored, "no financial change");
    let rendition = generate().unwrap();
    assert!(rendition.captured_after_issue);
    assert_eq!(rendition.role, RenditionRole::Regeneration);
    assert!(previewed().is_ok());
    let second = world.capture(&invoice, Execution::DryRun);
    assert_eq!(second.unwrap_err(), BackendError::Conflict);
}

#[test]
fn fr_tpl_12_captured_facts_equal_the_facts_frozen_at_issue() {
    let world = World::new();
    let invoice = world.issued(1);
    let frozen = world.fake.data().docs.facts[0].facts_sha256.clone();
    world.fake.edit(|data| {
        data.docs.facts.clear();
        data.docs.renditions.clear();
    });

    let view = world.confirm_capture(&invoice);

    assert_eq!(view.facts_sha256, frozen);
}

#[test]
fn fr_tpl_12_captured_credit_note_facts_equal_the_issued_ones() {
    let world = World::new();
    let invoice = world.issued(1);
    let run = world.run();
    let draft = credits::create_draft(
        &run,
        &NewCreditNoteDraft {
            invoice: invoice.id,
            scope: CreditScope::Remainder,
            notes: None,
        },
        None,
    )
    .unwrap();
    let drafted = PreviewSource::Record(record(RecordKind::CreditNote, draft.row.id.id));
    assert!(world.preview(drafted).unwrap().draft);
    assert_eq!(world.rendered()["document"]["number"], Value::Null);

    let cancel = CancelToken::default();
    let request = IssueCreditNote {
        issue_on: date("2027-01-11"),
        document: Default::default(),
    };
    let issue = |execution| {
        credits::issue_documented(
            &run,
            &world.issuance(&cancel),
            CreditNoteId(draft.row.id.id),
            draft.row.revision,
            &request,
            None,
            execution,
        )
        .unwrap()
    };
    let Outcome::Planned(plan) = issue(Execution::DryRun) else {
        panic!("a dry run applies nothing");
    };
    let Outcome::Applied(issued) = issue(Execution::Confirm(plan.token)) else {
        panic!("a confirmed issue applies");
    };
    let frozen = world.fake.data().docs.facts[1].facts_sha256.clone();
    world.fake.edit(|data| {
        data.docs.facts.remove(1);
        data.docs.renditions.remove(1);
    });

    let capture = |execution| {
        renditions::capture_facts(
            &run,
            &world.blobs,
            &Json,
            &Disk::default(),
            record(RecordKind::CreditNote, draft.row.id.id),
            issued.row.revision,
            &CaptureFacts {
                issuer: issuer_input(),
                language: Language::It,
            },
            execution,
        )
        .unwrap()
    };
    let Outcome::Planned(plan) = capture(Execution::DryRun) else {
        panic!("a dry run applies nothing");
    };
    let Outcome::Applied(view) = capture(Execution::Confirm(plan.token)) else {
        panic!("a confirmed capture applies");
    };

    assert_eq!(view.facts_sha256, frozen);
}

#[test]
fn fr_tpl_10_preview_writes_nothing() {
    let world = World::new();
    let draft = world.draft(1);
    world.fake.take_calls();
    let before = world.fake.data();

    let pages = world
        .preview(PreviewSource::Record(record(
            RecordKind::Invoice,
            draft.id.0,
        )))
        .unwrap();

    assert!(pages.draft);
    let data = world.rendered();
    assert_eq!(data["document"]["draft"], true);
    assert_eq!(data["document"]["number"], Value::Null);
    assert_eq!(data["totals"]["total"]["amount"], "1506.16");
    assert!(world.fake.take_calls().is_empty(), "no sequence, no write");
    let after = world.fake.data();
    assert_eq!(after.counters.len(), before.counters.len());
    assert_eq!(after.audit.len(), before.audit.len());
    assert!(after.docs.blobs.is_empty() && after.docs.renditions.is_empty());
    assert!(world.blobs.is_empty());
}

#[test]
fn fr_file_10_altered_original_is_reported_and_never_exported() {
    let world = World::new();
    world.issued(1);
    let original = world.renditions()[0].clone();
    let run = world.run();
    let pdf = bundle::export_pdf(&run, &world.blobs, original.id).unwrap();
    assert_eq!(pdf.sha256, original.pdf_sha256);
    assert_eq!(fake_sha256(&pdf.bytes), pdf.sha256);
    let zip = bundle::export_bundle(&run, &world.ports(), original.id).unwrap();
    assert_eq!(zip.sha256, original.bundle_sha256);
    assert!(zip.complete);

    world.blobs.alter(&original.pdf_sha256, b"tampered");
    let report = renditions::verify(&run, &world.blobs, original.id).unwrap();
    renditions::verify(&run, &world.blobs, original.id).unwrap();

    assert_eq!(report.state, IntegrityState::Altered);
    assert!(report.blobs.iter().any(|blob| {
        blob.expected_sha256 == original.pdf_sha256 && blob.state == IntegrityState::Altered
    }));
    assert_eq!(world.fake.data().docs.incidents.len(), 1);
    let refused = bundle::export_pdf(&run, &world.blobs, original.id);
    assert!(matches!(refused, Err(BackendError::BlobIntegrity(_))));
    let view = renditions::get(&run, &world.blobs, original.id).unwrap();
    assert_eq!(view.integrity, IntegrityState::Altered);
    assert_eq!(view.template.version, original.template_version);
    let unknown = renditions::get(&run, &world.blobs, RenditionId(id(0xfa)));
    assert_eq!(unknown.unwrap_err(), BackendError::NotFound);
    let rows = renditions::list(&run, &DocumentQuery::default())
        .unwrap()
        .rows;
    assert_eq!(rows.len(), 1);
    assert!(rows[0].record.number.is_some());
}

#[test]
fn fr_tpl_18_open_and_save_as_leave_stored_bytes_alone() {
    let world = World::new();
    world.issued(1);
    let original = world.renditions()[0].clone();
    let run = world.run();
    let desktop = Desktop {
        answer: Some(DesktopUnavailable::NoHandler),
        ..Desktop::default()
    };

    let outcome = bundle::open(
        &run,
        &world.blobs,
        &desktop,
        original.id,
        DesktopAction::Print,
    )
    .unwrap();

    assert_eq!(
        outcome,
        DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler)
    );
    let (_, shown) = desktop.seen.lock().unwrap().remove(0);
    assert_eq!(fake_sha256(&shown), original.pdf_sha256);

    let disk = Disk::default();
    let target = UserChosenPath::new(PathBuf::from("/home/synthetic/invoice.pdf"));
    let save = || {
        bundle::save_as(
            &run,
            &world.ports(),
            &disk,
            original.id,
            SaveWhat::Pdf,
            &target,
        )
    };
    save().unwrap();
    assert_eq!(save().unwrap_err(), BackendError::Conflict);
    assert_eq!(
        world.blobs.state(&original.pdf_sha256).unwrap(),
        BlobState::Present
    );
}

#[test]
fn fr_tpl_12_issuer_is_created_lazily_and_saved_by_revision() {
    let world = World::new();
    world.fake.edit(|data| data.docs.issuer = None);
    let run = world.run();
    let disk = Disk::default();
    let empty = renditions::issuer_get(&run).unwrap();
    assert_eq!(empty.state, SettingState::NotYetCreated);
    assert!(world.fake.data().docs.issuer.is_none());

    let logo = PathBuf::from("/home/synthetic/logo.png");
    disk.0
        .lock()
        .unwrap()
        .insert(logo.clone(), b"\x89PNG synthetic".to_vec());
    let input = IssuerInput {
        logo: Patch::Set(UserChosenPath::new(logo)),
        ..issuer_input()
    };
    let save = |revision, input: &IssuerInput| {
        renditions::issuer_save(&run, &world.blobs, &disk, revision, input)
    };
    let saved = save(None, &input).unwrap();

    assert_eq!(saved.state, SettingState::Saved);
    assert!(saved.logo_sha256.is_some());
    assert_eq!(
        save(None, &issuer_input()).unwrap_err(),
        BackendError::Conflict
    );
    let kept = save(saved.revision, &issuer_input()).unwrap();
    assert_eq!(kept.logo_sha256, saved.logo_sha256);
    assert_ne!(kept.revision, saved.revision);
    let blank = IssuerInput {
        address: " ".to_owned(),
        ..issuer_input()
    };
    assert!(matches!(
        save(kept.revision, &blank),
        Err(BackendError::IssuerIncomplete(_))
    ));
}

#[test]
fn fr_tpl_07_other_documents_generate_in_both_languages() {
    let world = World::new();
    world.issued(1);
    let payment = PaymentId(id(0x90));
    world.fake.edit(|data| {
        data.payments.push(StoredCash {
            movement: CashRef::Payment(payment),
            code: HumanCode::parse("PM-000001").unwrap(),
            client: acme(),
            currency: "EUR".to_owned(),
            scale: 2,
            completeness: "complete".to_owned(),
            gross_minor: Some(5_000),
            observed_net_minor: None,
            base_currency: "EUR".to_owned(),
            base_scale: 2,
            base_gross_minor: Some(5_000),
            fx_snapshot: None,
            date: date("2027-01-12"),
            method: None,
            reference: None,
            notes: None,
            ledger_seq: 0,
            created_at: now(),
            revision: 0,
        });
    });
    for language in [Language::It, Language::En] {
        let job = world.generate(
            record(RecordKind::Job, id(0x62)),
            DocumentType::JobConfirmation,
            language,
        );
        assert_eq!(job.unwrap().role, RenditionRole::Generated);
        assert_eq!(world.rendered()["totals"]["total"]["amount"], "1234.56");
        world
            .generate(
                record(RecordKind::Payment, payment.0),
                DocumentType::PaymentSummary,
                language,
            )
            .unwrap();
        assert_eq!(world.rendered()["unallocated"]["amount"], "50.00");
        world
            .generate(
                record(RecordKind::Client, acme().0),
                DocumentType::AccountStatement,
                language,
            )
            .unwrap();
        let statement = world.rendered();
        assert_eq!(statement["entries"].as_array().unwrap().len(), 2);
        assert_eq!(statement["balances"][0]["opening"]["amount"], "0.00");
        assert_eq!(statement["balances"][0]["closing"]["amount"], "1456.16");
    }
    let generated = world.renditions().pop().unwrap();
    let again = world
        .regenerate(generated.id, Language::It, "statement")
        .unwrap();
    assert_eq!(again.role, RenditionRole::Regeneration);
    assert_eq!(world.rendered()["document"]["language"], "it");
    let wrong = world.generate(
        record(RecordKind::Job, id(0x62)),
        DocumentType::Quotation,
        Language::It,
    );
    assert_eq!(wrong.unwrap_err(), BackendError::InvalidValue);
}

#[test]
fn fr_tpl_11_validator_status_is_the_port_answer() {
    let world = World::new();
    let status = renditions::validator_status(&world.run(), &PassingValidator).unwrap();
    assert_eq!(status.state, ValidatorState::Ready);
}
