//! Staged issuance over the financial fake: document facts, the display
//! formatter, the four admitted steps and the issue journal.

#[path = "support/doubles.rs"]
mod doubles;
#[path = "support/finance_fake.rs"]
mod finance_fake;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use doubles::{FailingValidator, MemoryBlobStore, NoValidator, PassingValidator, ScriptedRenderer};
use doubles::{Step, fake_sha256};
use finance_fake::{Fake, now};
use serde_json::Value;
use wl_application::documents::display::{date_text, money_text};
use wl_application::documents::facts::{Printed, SnapshotCodec};
use wl_application::documents::issuance::{
    IssuancePorts, IssueTemplates, IssuedCopy, ResolvedTemplate, TemplateRequest, WorkingCopies,
};
use wl_application::documents::journal;
use wl_application::documents::*;
use wl_application::files::{FileEntryTx, FolderTx};
use wl_application::finance::{credits, invoices};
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

// Doubles.

/// Counts what is held and can revoke the policy.
#[derive(Clone, Default)]
struct Probe {
    held: Arc<AtomicUsize>,
    revoked: Arc<AtomicBool>,
}

impl Probe {
    fn held(&self) -> usize {
        self.held.load(Ordering::SeqCst)
    }
}

struct Held(Arc<AtomicUsize>);

impl Held {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count.clone())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl ProfileLock for Probe {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(Held::new(&self.held)))
    }
}

impl AccessGate for Probe {
    fn guarded<T>(
        &self,
        _: OperationId,
        _: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        if self.revoked.load(Ordering::SeqCst) {
            return Err(BackendError::AccessDenied);
        }
        let _held = Held::new(&self.held);
        action(Grant {
            policy_revision: Some(1),
        })
    }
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
        unimplemented!("issuance previews nothing")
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
    probe: Probe,
    /// What was held at each write.
    held: Mutex<Vec<usize>>,
    /// Refuse the write with this reason.
    refuse: Mutex<Option<SkipReason>>,
    written: Mutex<Vec<(RenditionId, String)>>,
}

impl WorkingCopies for Copies {
    type Written = (RenditionId, String);
    fn write(&self, copy: &IssuedCopy<'_>) -> std::result::Result<Self::Written, SkipReason> {
        self.held.lock().unwrap().push(self.probe.held());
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

type Hook = Box<dyn FnMut(usize) + Send>;

/// Checks that nothing is held, runs its hook, then renders one page.
struct Renderer {
    probe: Probe,
    inner: ScriptedRenderer,
    held: Mutex<Vec<usize>>,
    hook: Mutex<Option<Hook>>,
}

impl RenderPort for Renderer {
    fn render(&self, job: &RenderJob, cancel: &CancelToken) -> Result<RenderOutput> {
        self.held.lock().unwrap().push(self.probe.held());
        let nth = self.held.lock().unwrap().len();
        // Taken out, so that a hook may issue through another renderer.
        let hook = self.hook.lock().unwrap().take();
        if let Some(mut hook) = hook {
            hook(nth);
            *self.hook.lock().unwrap() = Some(hook);
        }
        self.inner.render(job, cancel)
    }
}

struct Validator {
    probe: Probe,
    inner: &'static dyn ValidatorPort,
}

impl ValidatorPort for Validator {
    fn validate(&self, pdf: &[u8], cancel: &CancelToken) -> ValidationOutcome {
        assert_eq!(self.probe.held(), 0, "nothing is held during validation");
        self.inner.validate(pdf, cancel)
    }
    fn status(&self) -> ValidatorStatus {
        self.inner.status()
    }
}

struct Blobs {
    inner: MemoryBlobStore,
    full: AtomicBool,
    /// Revoked by the next read, the last thing before a working copy is written.
    revoke_on_get: Mutex<Option<Arc<AtomicBool>>>,
}

impl BlobStore for Blobs {
    fn put(&self, bytes: &[u8]) -> Result<BlobRef> {
        if self.full.load(Ordering::SeqCst) {
            return Err(BackendError::DiskFull);
        }
        self.inner.put(bytes)
    }
    fn get(&self, sha256: &str) -> Result<Vec<u8>> {
        if let Some(revoked) = self.revoke_on_get.lock().unwrap().take() {
            revoked.store(true, Ordering::SeqCst);
        }
        self.inner.get(sha256)
    }
    fn state(&self, sha256: &str) -> Result<BlobState> {
        self.inner.state(sha256)
    }
    fn stored_before(&self, cutoff: UtcTimestamp) -> Result<Vec<BlobRef>> {
        self.inner.stored_before(cutoff)
    }
    fn remove(&self, sha256: &str) -> Result<()> {
        self.inner.remove(sha256)
    }
}

// The world.

struct World {
    fake: Fake,
    probe: Probe,
    renderer: Renderer,
    validator: Validator,
    blobs: Blobs,
    packager: Packager,
    copies: Copies,
    cancel: CancelToken,
}

type Runner = UseCase<Fake, Probe, Probe, Hashing>;

fn runner(fake: &Fake, probe: &Probe) -> Runner {
    UseCase::new(
        fake.clone(),
        probe.clone(),
        probe.clone(),
        Hashing,
        Box::new(FixedClock::new(now())),
        Box::new(fake.clone()),
        Box::new(fake.clone()),
        AuditActor::Cli,
    )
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

impl World {
    /// Jobs 1 to 4 in EUR and job 5 in USD, an issuer, and every page rendered.
    fn new() -> Self {
        Self::with(&PassingValidator, [])
    }

    fn with(validator: &'static dyn ValidatorPort, steps: impl IntoIterator<Item = Step>) -> Self {
        let fake = Fake::default();
        fake.edit(|data| {
            data.clients = vec![client()];
            data.jobs = (1..=4).map(|n| job(n, "EUR", 123_456)).collect();
            data.jobs.push(job(5, "USD", 100_000));
            data.docs.issuer = Some(issuer());
        });
        let probe = Probe::default();
        let mut script: Vec<Step> = steps.into_iter().collect();
        script.extend(std::iter::repeat_n(Step::Pages(1), 8));
        Self {
            fake,
            renderer: Renderer {
                probe: probe.clone(),
                inner: ScriptedRenderer::new(script),
                held: Mutex::default(),
                hook: Mutex::default(),
            },
            validator: Validator {
                probe: probe.clone(),
                inner: validator,
            },
            copies: Copies {
                probe: probe.clone(),
                ..Copies::default()
            },
            probe,
            blobs: Blobs {
                inner: MemoryBlobStore::default(),
                full: AtomicBool::new(false),
                revoke_on_get: Mutex::default(),
            },
            packager: Packager::default(),
            cancel: CancelToken::default(),
        }
    }

    fn runner(&self) -> Runner {
        runner(&self.fake, &self.probe)
    }

    fn ports(&self) -> IssuancePorts<'_, Json, Templates, Copies> {
        IssuancePorts {
            renderer: &self.renderer,
            validator: &self.validator,
            blobs: &self.blobs,
            packager: &self.packager,
            codec: &Json,
            templates: &Templates,
            copies: &self.copies,
            cancel: &self.cancel,
        }
    }

    fn draft(&self, currency: &str, jobs: &[u8], components: Vec<ComponentInput>) -> InvoiceDetail {
        draft(&self.runner(), currency, jobs, components)
    }

    fn issue(
        &self,
        draft: &InvoiceDetail,
        request: &IssueInvoice,
        key: &str,
        execution: Execution,
    ) -> Result<Outcome<InvoiceDetail>> {
        invoices::issue_documented(
            &self.runner(),
            &self.ports(),
            draft.id,
            draft.revision,
            request,
            Some(&IdempotencyKey(key.to_owned())),
            execution,
        )
    }

    fn plan(&self, draft: &InvoiceDetail, request: &IssueInvoice) -> Result<Plan> {
        match self.issue(draft, request, "plan", Execution::DryRun)? {
            Outcome::Planned(plan) => Ok(plan),
            Outcome::Applied(_) => panic!("a dry run applies nothing"),
        }
    }

    fn confirm(
        &self,
        draft: &InvoiceDetail,
        request: &IssueInvoice,
        key: &str,
    ) -> Result<InvoiceDetail> {
        let token = self.plan(draft, request)?.token;
        self.apply(draft, request, key, &token)
    }

    fn apply(
        &self,
        draft: &InvoiceDetail,
        request: &IssueInvoice,
        key: &str,
        token: &PlanToken,
    ) -> Result<InvoiceDetail> {
        match self.issue(draft, request, key, Execution::Confirm(token.clone()))? {
            Outcome::Applied(detail) => Ok(detail),
            Outcome::Planned(_) => panic!("a confirmed operation is applied"),
        }
    }

    fn stages(&self) -> Vec<(JournalStage, u32, Option<String>)> {
        let journals = self.fake.data().docs.journals;
        journals
            .into_iter()
            .map(|row| (row.stage, row.attempt, row.error_code))
            .collect()
    }

    /// Nothing numbered, nothing frozen, nothing published.
    fn assert_unissued(&self) {
        let data = self.fake.data();
        assert!(data.numbers.is_empty(), "no number is allocated");
        assert!(data.docs.facts.is_empty());
        assert!(data.docs.renditions.is_empty());
        assert!(
            data.idempotency
                .iter()
                .all(|row| { row.operation != OperationId::InvoiceIssue })
        );
        assert!(self.copies.written.lock().unwrap().is_empty());
    }

    fn data_json(&self, sha256: &str) -> Value {
        serde_json::from_slice(&self.blobs.get(sha256).unwrap()).unwrap()
    }
}

fn draft(
    run: &Runner,
    currency: &str,
    jobs: &[u8],
    components: Vec<ComponentInput>,
) -> InvoiceDetail {
    let request = NewInvoiceDraft {
        client: acme(),
        currency: currency.to_owned(),
        jobs: jobs.iter().map(|n| JobId(id(0x60 + n))).collect(),
        components,
        notes: None,
        due_on: None,
    };
    invoices::create_draft(run, &request, None).unwrap()
}

fn request() -> IssueInvoice {
    IssueInvoice {
        document: Default::default(),
        issue_on: date("2027-01-10"),
        due_on: None,
        rate: None,
    }
}

fn ordinary() -> IssueInvoice {
    IssueInvoice {
        document: IssueDocumentOptions {
            format: ArchiveChoice::OrdinaryConfirmed,
            ..Default::default()
        },
        ..request()
    }
}

/// Issues an invoice the M4 way, taking the next number.
fn take_a_number(fake: &Fake, job: u8) {
    let run = runner(fake, &Probe::default());
    let other = draft(&run, "EUR", &[job], Vec::new());
    let issue = |execution| {
        invoices::issue(&run, other.id, other.revision, &request(), None, execution).unwrap()
    };
    let Outcome::Planned(plan) = issue(Execution::DryRun) else {
        panic!("a dry run applies nothing");
    };
    issue(Execution::Confirm(plan.token));
}

// Facts and display.

#[test]
fn fr_i18n_04_display_formatter_golden_values() {
    let it = |amount, currency| money_text(Language::It, amount, currency);
    let en = |amount, currency| money_text(Language::En, amount, currency);
    assert_eq!(it("1234.56", "EUR"), "1.234,56 €");
    assert_eq!(en("1234.56", "EUR"), "€1,234.56");
    assert_eq!(it("1234.56", "USD"), "1.234,56 USD");
    assert_eq!(en("1234.56", "USD"), "USD 1,234.56");
    assert_eq!(it("-10.00", "EUR"), "-10,00 €");
    assert_eq!(en("-10.00", "EUR"), "-€10.00");
    assert_eq!(en("-10.00", "USD"), "-USD 10.00");
    assert_eq!(it("0.00", "EUR"), "0,00 €");
    assert_eq!(en("1234567", "JPY"), "JPY 1,234,567");
    assert_eq!(it("100000.00", "EUR"), "100.000,00 €");
    assert_eq!(
        date_text(Language::It, date("2026-12-14")),
        "14 dicembre 2026"
    );
    assert_eq!(
        date_text(Language::En, date("2027-01-03")),
        "3 January 2027"
    );
}

#[test]
fn fr_i18n_04_it_en_non_display_members_identical() {
    let world = World::new();
    let discount_and_tax = vec![
        ComponentInput {
            kind: ComponentKind::Discount,
            label: "Sconto".to_owned(),
            value: ComponentValue::Percent("10".to_owned()),
            taxable: false,
        },
        ComponentInput {
            kind: ComponentKind::Tax,
            label: "IVA".to_owned(),
            value: ComponentValue::Percent("22".to_owned()),
            taxable: false,
        },
    ];
    let draft = world.draft("USD", &[5], discount_and_tax);
    let request = IssueInvoice {
        rate: Some(RateInput {
            rate: "0.92".to_owned(),
            rate_on: date("2027-01-10"),
            catalogue_rate: None,
        }),
        ..request()
    };

    world.confirm(&draft, &request, "fx").unwrap();

    let facts_row = world.fake.data().docs.facts.remove(0);
    let frozen = world.blobs.get(&facts_row.facts_sha256).unwrap();
    assert!(!String::from_utf8_lossy(&frozen).contains("display"));
    let facts = Printed::read(&Json, DocumentType::Invoice, &frozen).unwrap();
    let render = |language| -> Value {
        serde_json::from_slice(&facts.data_json(&Json, language).unwrap()).unwrap()
    };
    let (mut italian, mut english) = (render(Language::It), render(Language::En));
    assert_eq!(italian["totals"]["total"]["amount"], "1098.00");
    assert_eq!(italian["totals"]["total"]["display"], "1.098,00 USD");
    assert_eq!(english["totals"]["total"]["display"], "USD 1,098.00");
    assert_eq!(italian["totals"]["base_total"]["display"], "1.010,16 €");
    assert_eq!(italian["components"][0]["amount"]["amount"], "-100.00");
    assert_eq!(italian["fx"]["rate"], "0.92");
    assert_eq!(
        italian["document"]["display"]["issue_on"],
        "10 gennaio 2027"
    );
    assert_eq!(english["document"]["display"]["due_on"], "11 March 2027");
    for snapshot in [&mut italian, &mut english] {
        strip(snapshot, "display");
        // The language the template writes in is the one difference.
        strip(snapshot, "language");
    }
    assert_eq!(italian, english);
}

// Staged issuance.

#[test]
fn fr_tpl_15_nothing_held_during_render_and_one_commit() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let plan = world.plan(&draft, &request()).unwrap();
    assert!(
        world.fake.data().docs.journals.is_empty(),
        "a dry run writes nothing"
    );
    assert!(world.renderer.inner.jobs().is_empty());
    let Some(FinancialPreview::InvoiceIssue(preview)) = plan.financial.as_deref() else {
        panic!("an invoice preview");
    };
    let options = preview.document.as_ref().unwrap();
    assert_eq!(options.template, Some(TemplateVersionId(id(VERSION))));
    assert_eq!(options.language, Some(Language::It));
    assert_eq!(options.format, ArchiveChoice::PdfA2u);

    let detail = world.apply(&draft, &request(), "one", &plan.token).unwrap();

    assert_eq!(
        *world.renderer.held.lock().unwrap(),
        [0],
        "nothing held, one render"
    );
    assert_eq!(world.probe.held(), 0);
    let number = detail.number.unwrap();
    assert_eq!(number, plan.provisional[0].number);
    let data = world.fake.data();
    assert_eq!(data.numbers.len(), 1);
    let rendition = &data.docs.renditions[0];
    assert_eq!(rendition.role, RenditionRole::Original);
    assert_eq!(rendition.format, PdfFormat::PdfA2u);
    assert_eq!(rendition.validation.state, ValidationState::Passed);
    assert!(rendition.validation.report_sha256.is_some());
    assert_eq!(data.docs.facts[0].issuer_revision, 3);
    assert!(!data.docs.facts[0].captured_after_issue);
    assert_eq!(
        world.data_json(&rendition.snapshot_sha256)["document"]["number"],
        number.as_str()
    );
    for sha256 in [&rendition.pdf_sha256, &rendition.bundle_sha256] {
        assert_eq!(world.blobs.state(sha256).unwrap(), BlobState::Present);
    }
    assert_eq!(world.stages(), [(JournalStage::Published, 0, None)]);
    let original = detail.original.unwrap();
    assert_eq!(
        original.working_copy,
        WorkingCopy::Published(FileEntryId(id(0xee)))
    );
    assert_eq!(original.rendition.id, rendition.id);
}

#[test]
fn fr_tpl_15_the_worker_gets_data_strings_params_and_logo() {
    let world = World::new();
    let logo = world.blobs.put(b"\x89PNG\r\n\x1a\n synthetic").unwrap();
    world.fake.edit(|data| {
        data.docs.blobs.push(logo.clone());
        data.docs.issuer.as_mut().unwrap().logo_sha256 = Some(logo.sha256.clone());
    });
    let draft = world.draft("EUR", &[1], Vec::new());

    world.confirm(&draft, &request(), "logo").unwrap();

    let job = world.renderer.inner.jobs().remove(0);
    let names: Vec<_> = job.files.iter().map(|file| file.path.0.as_str()).collect();
    let logo_name = format!("logo-{}.png", logo.sha256);
    for name in [
        "main.typ",
        "strings.json",
        "data.json",
        "params.json",
        &logo_name,
    ] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    let params = job
        .files
        .iter()
        .find(|file| file.path.0 == "params.json")
        .unwrap();
    assert_eq!(&*params.bytes, br#"{"footer":""}"#);
    let data = job
        .files
        .iter()
        .find(|file| file.path.0 == "data.json")
        .unwrap();
    let data: Value = serde_json::from_slice(&data.bytes).unwrap();
    assert_eq!(data["issuer"]["logo"], logo_name.as_str());
    let bundle = world.packager.0.lock().unwrap().remove(0);
    assert!(bundle.files.iter().all(|file| file.path.0 != "params.json"));
    assert!(bundle.files.iter().any(|file| file.path.0 == logo_name));
    assert!(bundle.pdf_a);
}

#[test]
fn fr_tpl_15_a_taken_number_renders_again() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let plan = world.plan(&draft, &request()).unwrap();
    let fake = world.fake.clone();
    *world.renderer.hook.lock().unwrap() = Some(Box::new(move |nth| {
        if nth == 1 {
            take_a_number(&fake, 2);
        }
    }));

    let detail = world
        .apply(&draft, &request(), "race", &plan.token)
        .unwrap();

    assert_eq!(*world.renderer.held.lock().unwrap(), [0, 0]);
    let number = detail.number.unwrap();
    assert_ne!(number, plan.provisional[0].number);
    let data = world.fake.data();
    assert_eq!(data.numbers.len(), 2);
    let printed = world.data_json(&data.docs.renditions[0].snapshot_sha256);
    assert_eq!(printed["document"]["number"], number.as_str());
    assert_eq!(world.stages(), [(JournalStage::Published, 1, None)]);
}

#[test]
fn fr_tpl_15_the_third_race_is_number_race() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let plan = world.plan(&draft, &request()).unwrap();
    let fake = world.fake.clone();
    *world.renderer.hook.lock().unwrap() = Some(Box::new(move |nth| {
        take_a_number(&fake, 1 + u8::try_from(nth).unwrap());
    }));

    let refused = world.apply(&draft, &request(), "race", &plan.token);

    assert_eq!(refused.unwrap_err(), BackendError::NumberRace);
    assert_eq!(world.renderer.held.lock().unwrap().len(), 3);
    let data = world.fake.data();
    assert_eq!(data.numbers.len(), 3, "only the other issues are numbered");
    assert!(data.docs.renditions.is_empty());
    assert_eq!(
        world.stages(),
        [(JournalStage::Failed, 2, Some("NUMBER_RACE".to_owned()))]
    );
}

#[test]
fn fr_tpl_11_validation_not_passed_commits_nothing() {
    let cases: [(&'static dyn ValidatorPort, BackendError); 2] = [
        (&FailingValidator, BackendError::PdfValidationFailed),
        (
            &NoValidator,
            BackendError::ValidationUnavailable(ValidatorProblem::NotConfigured),
        ),
    ];
    for (validator, expected) in cases {
        let world = World::with(validator, []);
        let draft = world.draft("EUR", &[1], Vec::new());

        let refused = world.confirm(&draft, &request(), "pdfa");

        assert_eq!(refused.unwrap_err(), expected);
        world.assert_unissued();
        assert_eq!(
            world.stages(),
            [(JournalStage::Failed, 0, Some(expected.code().to_owned()))]
        );
    }
}

#[test]
fn fr_tpl_11_ordinary_pdf_is_recorded_without_a_pdf_a_claim() {
    let world = World::with(&NoValidator, []);
    let draft = world.draft("EUR", &[1], Vec::new());

    world.confirm(&draft, &ordinary(), "pdf").unwrap();

    let rendition = world.fake.data().docs.renditions.remove(0);
    assert_eq!(rendition.format, PdfFormat::Pdf);
    assert_eq!(rendition.choice, ArchiveChoice::OrdinaryConfirmed);
    assert_eq!(rendition.validation.state, ValidationState::NotRequested);
    assert_eq!(rendition.validation.profile, None);
    assert!(!world.packager.0.lock().unwrap()[0].pdf_a);
}

#[test]
fn fr_tpl_15_render_failure_and_disk_full_leave_the_draft_unnumbered() {
    let world = World::with(&PassingValidator, [Step::Failure(RenderFailure::Compile)]);
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;

    let refused = world.apply(&draft, &request(), "k", &token);
    assert_eq!(refused.unwrap_err(), BackendError::RenderFailed);
    world.blobs.full.store(true, Ordering::SeqCst);
    let refused = world.apply(&draft, &request(), "k", &token);
    assert_eq!(refused.unwrap_err(), BackendError::DiskFull);
    world.assert_unissued();

    world.blobs.full.store(false, Ordering::SeqCst);
    world.apply(&draft, &request(), "k", &token).unwrap();
    let stages: Vec<_> = world.stages().into_iter().map(|(s, a, _)| (s, a)).collect();
    assert_eq!(
        stages,
        [
            (JournalStage::Failed, 0),
            (JournalStage::Failed, 1),
            (JournalStage::Published, 2)
        ]
    );
}

#[test]
fn fr_tpl_15_retry_replays_and_another_payload_is_a_mismatch() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    let first = world.apply(&draft, &request(), "same", &token).unwrap();

    let again = world.apply(&draft, &request(), "same", &token).unwrap();

    assert_eq!(again.number, first.number);
    assert_eq!(again.original, first.original);
    assert_eq!(world.renderer.held.lock().unwrap().len(), 1);
    assert_eq!(world.fake.data().numbers.len(), 1);
    assert_eq!(world.copies.written.lock().unwrap().len(), 1);
    let other = world.apply(&draft, &ordinary(), "same", &token);
    assert_eq!(other.unwrap_err(), BackendError::IdempotencyMismatch);
}

#[test]
fn fr_tpl_15_a_missing_issuer_or_language_writes_no_journal() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    world.fake.edit(|data| data.docs.issuer = None);
    let gaps = BackendError::IssuerIncomplete(IssuerGaps {
        legal_name: true,
        address: true,
    });
    assert_eq!(world.plan(&draft, &request()).unwrap_err(), gaps);
    assert_eq!(
        world.apply(&draft, &request(), "k", &token).unwrap_err(),
        gaps
    );

    world.fake.edit(|data| {
        data.docs.issuer = Some(issuer());
        data.clients[0].locale = None;
    });
    let refused = world.plan(&draft, &request());
    assert_eq!(refused.unwrap_err(), BackendError::DocumentLanguageRequired);
    assert!(world.stages().is_empty());
    world.assert_unissued();
}

#[test]
fn fr_tpl_15_a_change_during_the_render_is_plan_stale() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    let fake = world.fake.clone();
    *world.renderer.hook.lock().unwrap() = Some(Box::new(move |_| {
        fake.edit(|data| data.docs.issuer.as_mut().unwrap().address = "Moved".to_owned());
    }));

    let refused = world.apply(&draft, &request(), "k", &token);

    assert_eq!(refused.unwrap_err(), BackendError::PlanStale);
    world.assert_unissued();
    assert_eq!(
        world.stages(),
        [(JournalStage::Abandoned, 0, Some("PLAN_STALE".to_owned()))]
    );
}

#[test]
fn fr_tpl_15_a_draft_edited_during_the_render_is_plan_stale() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    let fake = world.fake.clone();
    *world.renderer.hook.lock().unwrap() = Some(Box::new(move |_| {
        fake.edit(|data| data.invoices[0].revision += 1);
    }));

    let refused = world.apply(&draft, &request(), "k", &token);

    assert_eq!(refused.unwrap_err(), BackendError::PlanStale);
    world.assert_unissued();
    assert_eq!(
        world.stages(),
        [(JournalStage::Abandoned, 0, Some("PLAN_STALE".to_owned()))]
    );
}

#[test]
fn fr_tpl_15_a_resumed_key_leaves_the_newer_attempt_alone() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    let fake = world.fake.clone();
    // Another process takes the row over while this one renders.
    *world.renderer.hook.lock().unwrap() = Some(Box::new(move |_| {
        fake.edit(|data| data.docs.journals[0].attempt += 1);
    }));

    let refused = world.apply(&draft, &request(), "k", &token);

    assert_eq!(refused.unwrap_err(), BackendError::PlanStale);
    world.assert_unissued();
    assert_eq!(world.stages(), [(JournalStage::Prepared, 1, None)]);
}

#[test]
fn nfr_m5_07_revocation_during_the_render_publishes_nothing() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    let revoked = world.probe.revoked.clone();
    *world.renderer.hook.lock().unwrap() = Some(Box::new(move |_| {
        revoked.store(true, Ordering::SeqCst);
    }));

    let refused = world.apply(&draft, &request(), "k", &token);

    assert_eq!(refused.unwrap_err(), BackendError::AccessDenied);
    world.assert_unissued();
}

#[test]
fn nfr_m5_07_revocation_after_the_commit_writes_no_working_copy() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    *world.blobs.revoke_on_get.lock().unwrap() = Some(world.probe.revoked.clone());

    let detail = world.apply(&draft, &request(), "k", &token).unwrap();

    assert!(world.probe.revoked.load(Ordering::SeqCst));
    assert!(world.copies.held.lock().unwrap().is_empty(), "no write");
    assert_eq!(detail.original.unwrap().working_copy, WorkingCopy::Pending);
    assert_eq!(world.stages(), [(JournalStage::Committed, 0, None)]);
}

#[test]
fn nfr_m5_07_the_permission_is_held_while_the_copy_is_written() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());

    world.confirm(&draft, &request(), "k").unwrap();

    // The dataset lock and the gate, so no restriction is acknowledged meanwhile.
    assert_eq!(*world.copies.held.lock().unwrap(), [2]);
}

// The journal and recovery.

/// Runs a confirmation that dies while rendering.
fn crash_while_rendering(world: &World, draft: &InvoiceDetail, token: &PlanToken) {
    *world.renderer.hook.lock().unwrap() = Some(Box::new(|nth| {
        assert!(nth > 1, "synthetic crash");
    }));
    let crashed = catch_unwind(AssertUnwindSafe(|| {
        world.apply(draft, &request(), "k", token)
    }));
    assert!(crashed.is_err());
    *world.renderer.hook.lock().unwrap() = None;
}

#[test]
fn fr_tpl_15_an_interrupted_issue_resumes_under_its_key() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    crash_while_rendering(&world, &draft, &token);
    assert_eq!(world.stages(), [(JournalStage::Prepared, 0, None)]);
    world.assert_unissued();

    world.apply(&draft, &request(), "k", &token).unwrap();

    assert_eq!(world.stages(), [(JournalStage::Published, 1, None)]);
    assert_eq!(world.fake.data().numbers.len(), 1);
}

#[test]
fn fr_tpl_15_recovery_abandons_and_the_retry_starts_again() {
    let world = World::new();
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;
    crash_while_rendering(&world, &draft, &token);

    let pending = world
        .fake
        .clone()
        .write_tx(|tx| journal::recover(tx, now()))
        .unwrap();

    assert!(pending.is_empty());
    assert_eq!(world.stages(), [(JournalStage::Abandoned, 0, None)]);
    world.apply(&draft, &request(), "k", &token).unwrap();
    let stages: Vec<_> = world.stages().into_iter().map(|(s, a, _)| (s, a)).collect();
    assert_eq!(
        stages,
        [(JournalStage::Abandoned, 0), (JournalStage::Published, 1)]
    );
}

#[test]
fn fr_tpl_15_a_committed_issue_only_retries_its_working_copy() {
    let world = World::new();
    *world.copies.refuse.lock().unwrap() = Some(SkipReason::WriteFailed);
    let draft = world.draft("EUR", &[1], Vec::new());
    let token = world.plan(&draft, &request()).unwrap().token;

    let first = world.apply(&draft, &request(), "k", &token).unwrap();

    let skipped = WorkingCopy::Skipped(SkipReason::WriteFailed);
    assert_eq!(first.original.unwrap().working_copy, skipped);
    assert_eq!(world.stages(), [(JournalStage::Committed, 0, None)]);
    let pending = world
        .fake
        .clone()
        .write_tx(|tx| journal::recover(tx, now()))
        .unwrap();
    assert_eq!(pending.len(), 1, "a committed row is never abandoned");

    *world.copies.refuse.lock().unwrap() = None;
    let again = world.apply(&draft, &request(), "k", &token).unwrap();

    let published = WorkingCopy::Published(FileEntryId(id(0xee)));
    assert_eq!(again.original.unwrap().working_copy, published);
    assert_eq!(world.stages(), [(JournalStage::Published, 0, None)]);
    assert_eq!(world.renderer.held.lock().unwrap().len(), 1);
    assert_eq!(world.fake.data().numbers.len(), 1);
}

#[test]
fn fr_tpl_15_issue_without_a_business_root_is_finished() {
    let world = World::new();
    *world.copies.refuse.lock().unwrap() = Some(SkipReason::NoBusinessRoot);
    let draft = world.draft("EUR", &[1], Vec::new());

    let detail = world.confirm(&draft, &request(), "k").unwrap();

    let skipped = WorkingCopy::Skipped(SkipReason::NoBusinessRoot);
    assert_eq!(detail.original.unwrap().working_copy, skipped);
    assert_eq!(world.stages(), [(JournalStage::Published, 0, None)]);
}

#[test]
fn fr_tpl_15_the_journal_refuses_every_backward_stage() {
    use JournalStage as S;
    const ALL: [S; 6] = [
        S::Prepared,
        S::Rendered,
        S::Committed,
        S::Published,
        S::Failed,
        S::Abandoned,
    ];
    let allowed = [
        (S::Prepared, S::Prepared),
        (S::Prepared, S::Rendered),
        (S::Prepared, S::Failed),
        (S::Prepared, S::Abandoned),
        (S::Rendered, S::Prepared),
        (S::Rendered, S::Committed),
        (S::Rendered, S::Failed),
        (S::Rendered, S::Abandoned),
        (S::Committed, S::Published),
    ];
    for from in ALL {
        for to in ALL {
            assert_eq!(
                journal::permits(from, to),
                allowed.contains(&(from, to)),
                "{from:?} to {to:?}"
            );
        }
    }
}

// Credit notes and generation.

#[test]
fn fr_tpl_15_a_credit_note_is_issued_with_its_original() {
    let world = World::new();
    let invoice_draft = world.draft("EUR", &[1], Vec::new());
    let invoice = world
        .confirm(&invoice_draft, &request(), "invoice")
        .unwrap();
    let draft = NewCreditNoteDraft {
        invoice: invoice.id,
        scope: CreditScope::Remainder,
        notes: None,
    };
    let note = credits::create_draft(&world.runner(), &draft, None).unwrap();
    let issue = IssueCreditNote {
        document: Default::default(),
        issue_on: date("2027-01-10"),
    };
    let apply = |execution| {
        credits::issue_documented(
            &world.runner(),
            &world.ports(),
            CreditNoteId(note.row.id.id),
            note.row.revision,
            &issue,
            None,
            execution,
        )
        .unwrap()
    };
    let Outcome::Planned(plan) = apply(Execution::DryRun) else {
        panic!("a dry run applies nothing");
    };

    let Outcome::Applied(issued) = apply(Execution::Confirm(plan.token)) else {
        panic!("a confirmed operation is applied");
    };

    let number = issued.number.unwrap();
    assert_eq!(
        issued.original.unwrap().rendition.doc_type,
        DocumentType::CreditNote
    );
    let rendition = world.fake.data().docs.renditions.remove(1);
    let printed = world.data_json(&rendition.snapshot_sha256);
    assert_eq!(printed["document"]["number"], number.as_str());
    assert_eq!(
        printed["invoice"]["number"],
        invoice.number.unwrap().as_str()
    );
    assert_eq!(printed["totals"]["total"]["display"], "1.234,56 €");
    assert_eq!(printed["lines"][0]["description"], "Synthetic job 1");
}

#[test]
fn fr_tpl_15_staged_work_runs_outside_the_lock_and_replays() {
    struct Made(RecordId);
    impl wl_application::runner::Audited for Made {
        fn subject(&self) -> wl_application::AuditSubject {
            wl_application::AuditSubject {
                kind: "invoice",
                id: self.0,
            }
        }
        fn result_ids(&self) -> Vec<RecordId> {
            vec![self.0]
        }
    }
    let world = World::new();
    let key = IdempotencyKey("generate".to_owned());
    let produced = AtomicUsize::new(0);
    let run = |payload: u8| {
        world.runner().staged(
            OperationId::DocumentRegenerate,
            &[],
            Some(&key),
            &payload,
            |_, _| Ok(7_u8),
            |prepared| {
                assert_eq!(world.probe.held(), 0);
                produced.fetch_add(1, Ordering::SeqCst);
                Ok(*prepared)
            },
            |_, _, _, made| Ok(Made(id(made))),
            |_, ids| Ok(Made(ids[0])),
        )
    };

    assert_eq!(run(1).unwrap().0, id(7));
    assert_eq!(run(1).unwrap().0, id(7));
    assert_eq!(produced.load(Ordering::SeqCst), 1);
    assert!(matches!(run(2), Err(BackendError::IdempotencyMismatch)));
}
