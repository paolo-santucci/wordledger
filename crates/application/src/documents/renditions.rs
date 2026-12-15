//! Generation, regeneration, listing and verification of renditions, the facts
//! of records issued before documents existed, and the issuer they print.

use std::collections::BTreeMap;
use std::sync::Arc;

use wl_backend_api::snapshot::{Decimal, Fx, InvoiceReference, Issuer, Line, SCHEMA_MAJOR};
use wl_backend_api::{
    ArchiveChoice, BackendError, BlobCheck, CancelToken, CaptureFacts, ClientId, ConsequenceCode,
    CreditNoteId, DocumentQuery, DocumentTarget, DocumentType, Execution, FactsView,
    GenerateDocument, IdempotencyKey, IncidentId, IntegrityReport, IntegrityState, InvoiceId,
    IssuerInput, IssuerView, JobId, Language, OperationId, Outcome, Page, ParamValue, Patch,
    PaymentId, PdfFormat, PlannedRecord, ProjectId, QuoteId, RecordKind, RecordRef, RefundId,
    Regenerate, RenderDiagnostic, RenditionId, RenditionRole, RenditionRow, RenditionView, Result,
    Serialize, SettingState, TemplateVersionId, TemplateVersionRef, UnavailableValidator,
    ValidationView, ValidatorProblem, ValidatorRun, ValidatorStatus, VirtualPath,
};
use wl_domain::{CivilDate, RecordId, UtcTimestamp};

pub(crate) mod sheet;

use self::sheet::{Sheet, Subject};
use super::facts::{self, CreditNoteParts, InvoiceParts, Printed, SnapshotCodec};
use super::issuance::{IssueTemplates, ResolvedTemplate, TemplateRequest, logo_path};
use super::{
    BlobRef, BlobState, BlobStore, RecordKey, RenderFile, RenderFileKind, RenderJob,
    RenderOperation, RenderOutcome, RenderPort, StoredFacts, StoredIssuer, StoredRendition,
    StoredValidation, ValidationOutcome, ValidationState, ValidatorPort, WorkerLimits,
};
use super::{BlobTx as _, FactsTx as _, IssuerTx as _, RenditionTx as _};
use crate::BusinessTx as _;
use crate::files::{Filesystem, IncidentTx as _, StoredIncident, StoredSubject};
use crate::finance::invoices::consequence;
use crate::finance::views::{
    created_position, currency, filtered_page, number_text, posted_rate, subject,
};
use crate::revision::expose;
use crate::runner::{Audited, Ctx, PlanBody, UseCase};
use crate::templates::{BundleInput, PackageFile, TemplatePackager};
use crate::{AccessGate, AuditSubject, BusinessStore, Fingerprinter, ProfileLock};

const DATA_PATH: &str = "data.json";
const PARAMS_PATH: &str = "params.json";

/// What making a document needs beyond the business store.
pub struct DocumentPorts<'a, C, T> {
    pub renderer: &'a dyn RenderPort,
    pub validator: &'a dyn ValidatorPort,
    pub blobs: &'a dyn BlobStore,
    pub packager: &'a dyn TemplatePackager,
    pub codec: &'a C,
    pub templates: &'a T,
}

// Reads.

pub fn list<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &DocumentQuery,
) -> Result<Page<RenditionRow>> {
    let op = OperationId::DocumentList;
    run.read(op, |tx, _| {
        filtered_page(
            tx,
            op,
            &query.page,
            |tx, after, limit| tx.list_renditions(query, after, limit),
            |row: &StoredRendition| created_position(row.created_at, row.id.0),
            |tx, row| {
                Ok(Some(RenditionRow {
                    id: row.id,
                    record: record_ref(tx, row.record)?,
                    doc_type: row.doc_type,
                    role: row.role,
                    language: row.language,
                    format: row.format,
                    created_at: row.created_at,
                }))
            },
        )
    })
}

pub fn get<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    blobs: &dyn BlobStore,
    id: RenditionId,
) -> Result<RenditionView> {
    run.read(OperationId::DocumentGet, |tx, _| {
        let row = rendition(tx, id)?;
        view(tx, blobs, row)
    })
}

/// Checks every stored byte sequence of a rendition and records an incident for
/// each one that is altered or missing (FR-10).
pub fn verify<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    blobs: &dyn BlobStore,
    id: RenditionId,
) -> Result<IntegrityReport> {
    let op = OperationId::DocumentVerify;
    let hashes = run.read(op, |tx, _| {
        let row = rendition(tx, id)?;
        let mut hashes = vec![row.pdf_sha256, row.bundle_sha256, row.snapshot_sha256];
        hashes.extend(row.validation.report_sha256);
        if let Some(facts) = row.facts {
            hashes.push(frozen(tx, facts)?.facts_sha256);
        }
        Ok(hashes)
    })?;
    let mut checks = Vec::new();
    for sha256 in hashes {
        let state = integrity(blobs.state(&sha256)?);
        if state != IntegrityState::Intact {
            record_incident(run, op, &sha256);
        }
        checks.push(BlobCheck {
            expected_sha256: sha256,
            state,
        });
    }
    let has = |state| checks.iter().any(|check| check.state == state);
    let state = if has(IntegrityState::Altered) {
        IntegrityState::Altered
    } else if has(IntegrityState::Missing) {
        IntegrityState::Missing
    } else {
        IntegrityState::Intact
    };
    Ok(IntegrityReport {
        rendition: id,
        state,
        blobs: checks,
    })
}

/// The verified bytes of a blob; damage is recorded as an incident.
pub(super) fn verified<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    blobs: &dyn BlobStore,
    op: OperationId,
    sha256: &str,
) -> Result<Vec<u8>> {
    let found = blobs.get(sha256);
    if matches!(found, Err(BackendError::BlobIntegrity(_))) {
        record_incident(run, op, sha256);
    }
    found
}

/// Best effort: a dataset that cannot be written must still report the damage
/// to the caller, which the failed check does.
fn record_incident<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    op: OperationId,
    sha256: &str,
) {
    let _ = run.step(op, &[], |tx, ctx| {
        if tx.open_incident(&StoredSubject::Blob, sha256)?.is_some() {
            return Ok(());
        }
        tx.insert_incident(&StoredIncident {
            id: IncidentId(ctx.ids.next_id()),
            subject: StoredSubject::Blob,
            expected_sha256: sha256.to_owned(),
            // The content store gives no altered bytes to hash.
            observed_sha256: None,
            detected_at: ctx.now,
            resolved: None,
        })
    });
}

// Generation and regeneration.

/// Everything one render is made of, read in one transaction.
pub(super) struct Source {
    pub sheet: Sheet,
    pub template: ResolvedTemplate,
}

struct Order {
    source: Source,
    record: RecordKey,
    language: Language,
    format: PdfFormat,
    role: RenditionRole,
    facts: Option<RecordId>,
    /// The issued PDF of the record, for the bundle of a regeneration.
    original: Option<String>,
    at: UtcTimestamp,
}

struct Made {
    data: BlobRef,
    pdf: BlobRef,
    bundle: BlobRef,
    logo: Option<BlobRef>,
    validation: StoredValidation,
    report: Option<BlobRef>,
    page_count: u32,
    compiler: String,
    fonts_sha256: String,
    warnings: Vec<RenderDiagnostic>,
}

struct Done(RenditionView);

impl Audited for Done {
    fn subject(&self) -> AuditSubject {
        subject(self.0.record.kind, self.0.record.id)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.0.id.0]
    }
}

/// A new document from a record. An invoice or credit note is made from its
/// frozen facts only, and only while it has no original.
pub fn generate<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    request: &GenerateDocument,
    key: &IdempotencyKey,
    cancel: &CancelToken,
) -> Result<RenditionView> {
    let prepare = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
        let record = RecordKey {
            kind: request.record.kind,
            id: request.record.id,
        };
        let (sheet, facts, role) = match request.doc_type {
            DocumentType::Invoice | DocumentType::CreditNote => {
                if record.kind != frozen_kind(request.doc_type) {
                    return Err(BackendError::InvalidValue);
                }
                if tx.original_of(record)?.is_some() {
                    return Err(BackendError::OriginalExists);
                }
                let facts = facts_of_issued(tx, record)?.ok_or(BackendError::InvalidValue)?;
                let sheet = frozen_sheet(tx, ports.blobs, ports.codec, &facts)?;
                (sheet, Some(facts.id), RenditionRole::Regeneration)
            }
            doc_type => {
                let subject = Subject {
                    record: &request.record,
                    doc_type,
                    period: request.period,
                    language: request.language,
                    issuer: current_issuer(tx, ports.blobs)?,
                };
                (
                    Sheet::current(tx, ctx, subject)?,
                    None,
                    RenditionRole::Generated,
                )
            }
        };
        let client = client_of(tx, record)?;
        let template = resolve(
            tx,
            ports.templates,
            &sheet,
            request.language,
            client,
            request.template,
        )?;
        Ok(Order {
            source: Source { sheet, template },
            record,
            language: request.language,
            format: request.format,
            role,
            facts,
            original: None,
            at: ctx.now,
        })
    };
    produce_and_commit(
        run,
        ports,
        OperationId::DocumentGenerate,
        &[],
        key,
        request,
        cancel,
        prepare,
    )
}

/// A further rendition of a stored one, from the same frozen content. The
/// original and earlier renditions are never touched.
pub fn regenerate<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    id: RenditionId,
    request: &Regenerate,
    key: &IdempotencyKey,
    cancel: &CancelToken,
) -> Result<RenditionView> {
    let prepare = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
        let row = rendition(tx, id)?;
        let sheet = stored_sheet(tx, ports.blobs, ports.codec, &row)?;
        let language = request.language.unwrap_or(row.language);
        let client = client_of(tx, row.record)?;
        let version = request.template.or(Some(row.template_version));
        let template = resolve(tx, ports.templates, &sheet, language, client, version)?;
        let original = tx
            .original_of(row.record)?
            .map(|original| original.pdf_sha256);
        Ok(Order {
            source: Source { sheet, template },
            record: row.record,
            language,
            format: request.format.unwrap_or(row.format),
            role: RenditionRole::Regeneration,
            facts: row.facts,
            original,
            at: ctx.now,
        })
    };
    use wl_backend_api::Fields;
    produce_and_commit(
        run,
        ports,
        OperationId::DocumentRegenerate,
        &request.fields(),
        key,
        &(id, request),
        cancel,
        prepare,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "the keyed contract of one rendition and its ports"
)]
fn produce_and_commit<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    op: OperationId,
    fields: &[wl_backend_api::FieldId],
    key: &IdempotencyKey,
    payload: &impl Serialize,
    cancel: &CancelToken,
    prepare: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<Order>,
) -> Result<RenditionView> {
    let commit = |tx: &mut S::Tx<'_>, ctx: &Ctx, order: Order, made: Made| {
        check(cancel)?;
        let blobs = [&made.data, &made.pdf, &made.bundle];
        for blob in blobs.into_iter().chain(&made.logo).chain(&made.report) {
            tx.register_blob(blob, ctx.now)?;
        }
        let row = StoredRendition {
            id: RenditionId(ctx.ids.next_id()),
            record: order.record,
            doc_type: order.source.sheet.doc_type()?,
            role: order.role,
            facts: order.facts,
            snapshot_sha256: made.data.sha256,
            template_version: order.source.template.version,
            language: order.language,
            format: order.format,
            choice: match order.format {
                PdfFormat::PdfA2u => ArchiveChoice::PdfA2u,
                PdfFormat::Pdf => ArchiveChoice::OrdinaryConfirmed,
            },
            pdf_sha256: made.pdf.sha256,
            bundle_sha256: made.bundle.sha256,
            page_count: made.page_count,
            compiler: made.compiler,
            fonts_sha256: made.fonts_sha256,
            validation: made.validation,
            warnings: made.warnings,
            journal: None,
            created_at: ctx.now,
        };
        ports
            .templates
            .register(tx, row.template_version, ctx.ids, ctx.now)?;
        tx.insert_rendition(&row)?;
        view(tx, ports.blobs, row).map(Done)
    };
    let replay = |tx: &mut S::Tx<'_>, ids: &[RecordId]| {
        let id = ids.first().ok_or(BackendError::DatasetDamaged)?;
        let row = rendition(tx, RenditionId(*id))?;
        view(tx, ports.blobs, row).map(Done)
    };
    let done = run.staged(
        op,
        fields,
        Some(key),
        payload,
        prepare,
        |order| make(ports, order, cancel),
        commit,
        replay,
    )?;
    Ok(done.0)
}

fn check(cancel: &CancelToken) -> Result<()> {
    if cancel.is_cancelled() {
        Err(BackendError::Cancelled)
    } else {
        Ok(())
    }
}

/// Renders, validates and bundles with nothing held.
fn make(
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    order: &Order,
    cancel: &CancelToken,
) -> Result<Made> {
    check(cancel)?;
    let Source { sheet, template } = &order.source;
    let data_json = sheet.data_json(ports.codec, order.language)?;
    let data = ports.blobs.put(&data_json)?;
    let (files, logo) = template_files(ports.blobs, sheet, template)?;
    let operation = RenderOperation::Pdf {
        format: order.format,
        ident: data.sha256.clone(),
        timestamp: order.at,
    };
    let params = defaults(template);
    let job = render_job(
        ports.codec,
        template,
        files.clone(),
        &data_json,
        &params,
        operation,
        sheet.today()?,
    )?;
    let output = ports.renderer.render(&job, cancel)?;
    let (page_count, pdf) = match output.outcome {
        RenderOutcome::Pdf { page_count, bytes } => (page_count, bytes),
        RenderOutcome::Failed { failure, .. } => return Err(failure.into()),
        _ => return Err(BackendError::RenderFailed),
    };
    let (validation, report) = validate(ports, order.format, &pdf, cancel)?;
    let original = order
        .original
        .as_deref()
        .map(|sha256| ports.blobs.get(sha256))
        .transpose()?;
    let stored = ports.blobs.put(&pdf)?;
    let bundle = ports.packager.bundle(&BundleInput {
        files: package(files),
        main: template.main.clone(),
        data_json: Arc::from(data_json),
        original_pdf: original.map(Arc::from),
        compiler: output.compiler.clone(),
        fonts_sha256: output.fonts_sha256.clone(),
        pdf_a: order.format == PdfFormat::PdfA2u,
        timestamp: order.at,
    })?;
    let bundle = ports.blobs.put(&bundle.bytes)?;
    check(cancel)?;
    Ok(Made {
        data,
        pdf: stored,
        bundle,
        logo,
        validation,
        report,
        page_count,
        compiler: output.compiler,
        fonts_sha256: output.fonts_sha256,
        warnings: output.warnings,
    })
}

/// A PDF/A-2u rendition exists only with a passed validation (FR-27).
fn validate(
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    format: PdfFormat,
    pdf: &[u8],
    cancel: &CancelToken,
) -> Result<(StoredValidation, Option<BlobRef>)> {
    let mut stored = StoredValidation {
        state: ValidationState::NotRequested,
        tool: None,
        version: None,
        profile: None,
        report_sha256: None,
    };
    if format != PdfFormat::PdfA2u {
        return Ok((stored, None));
    }
    let outcome = ports.validator.validate(pdf, cancel);
    check(cancel)?;
    let run = match outcome {
        ValidationOutcome::Passed(run) => run,
        ValidationOutcome::Failed(_) => return Err(BackendError::PdfValidationFailed),
        ValidationOutcome::TimedOut => {
            return Err(BackendError::ValidationUnavailable(
                ValidatorProblem::TimedOut,
            ));
        }
        ValidationOutcome::Unavailable(why) => {
            let problem = match why {
                UnavailableValidator::NotConfigured => ValidatorProblem::NotConfigured,
                UnavailableValidator::NotRunnable | UnavailableValidator::VersionUnreadable => {
                    ValidatorProblem::NotRunnable
                }
            };
            return Err(BackendError::ValidationUnavailable(problem));
        }
    };
    let report = ports.blobs.put(&run.report)?;
    stored.state = ValidationState::Passed;
    stored.tool = Some(run.tool);
    stored.version = Some(run.version);
    stored.profile = Some(run.profile);
    stored.report_sha256 = Some(report.sha256.clone());
    Ok((stored, Some(report)))
}

/// The template files and the logo the sheet names: what a render and its
/// bundle share.
pub(super) fn template_files(
    blobs: &dyn BlobStore,
    sheet: &Sheet,
    template: &ResolvedTemplate,
) -> Result<(Vec<RenderFile>, Option<BlobRef>)> {
    let mut files = template.files.clone();
    let named = sheet.issuer().logo.as_deref();
    let sha256 = named
        .and_then(|name| name.strip_prefix("logo-"))
        .and_then(|name| name.split_once('.'))
        .map(|(sha256, _)| sha256);
    let Some(sha256) = sha256 else {
        return Ok((files, None));
    };
    let bytes = blobs.get(sha256)?;
    let blob = BlobRef {
        sha256: sha256.to_owned(),
        byte_len: bytes.len() as u64,
    };
    files.push(RenderFile {
        path: logo_path(sha256, &bytes)?,
        kind: RenderFileKind::Asset,
        bytes: Arc::from(bytes),
    });
    Ok((files, Some(blob)))
}

pub(super) fn package(files: Vec<RenderFile>) -> Vec<PackageFile> {
    files
        .into_iter()
        .map(|file| PackageFile {
            path: file.path,
            bytes: file.bytes,
        })
        .collect()
}

pub(super) fn defaults(template: &ResolvedTemplate) -> BTreeMap<String, ParamValue> {
    template
        .parameters
        .iter()
        .map(|parameter| (parameter.key.clone(), parameter.default.clone()))
        .collect()
}

pub(super) fn render_job(
    codec: &impl SnapshotCodec,
    template: &ResolvedTemplate,
    mut files: Vec<RenderFile>,
    data_json: &[u8],
    params: &BTreeMap<String, ParamValue>,
    operation: RenderOperation,
    today: CivilDate,
) -> Result<RenderJob> {
    let params = codec.encode(params)?;
    for (path, bytes) in [(DATA_PATH, data_json), (PARAMS_PATH, params.as_slice())] {
        files.push(RenderFile {
            path: VirtualPath(path.to_owned()),
            kind: RenderFileKind::Data,
            bytes: Arc::from(bytes),
        });
    }
    Ok(RenderJob {
        operation,
        main: template.main.clone(),
        files,
        today,
        limits: WorkerLimits::default(),
    })
}

pub(super) fn resolve<Tx: crate::templates::TemplateTx + super::BlobTx>(
    tx: &mut Tx,
    templates: &impl IssueTemplates,
    sheet: &Sheet,
    language: Language,
    client: ClientId,
    explicit: Option<TemplateVersionId>,
) -> Result<ResolvedTemplate> {
    templates.resolve(
        tx,
        &TemplateRequest {
            doc_type: sheet.doc_type()?,
            schema_major: SCHEMA_MAJOR,
            language,
            client,
            explicit,
        },
    )
}

// Stored content.

pub(super) fn rendition(
    tx: &mut impl super::RenditionTx,
    id: RenditionId,
) -> Result<StoredRendition> {
    tx.rendition(id)?.ok_or(BackendError::NotFound)
}

fn frozen(tx: &mut impl super::FactsTx, id: RecordId) -> Result<StoredFacts> {
    tx.facts(id)?.ok_or(BackendError::DatasetDamaged)
}

pub(super) fn frozen_sheet(
    tx: &mut impl super::BlobTx,
    blobs: &dyn BlobStore,
    codec: &impl SnapshotCodec,
    facts: &StoredFacts,
) -> Result<Sheet> {
    tx.blob(&facts.facts_sha256)?
        .ok_or(BackendError::DatasetDamaged)?;
    let json = blobs.get(&facts.facts_sha256)?;
    Printed::read(codec, facts.schema_type, &json).map(Sheet::Printed)
}

/// What a rendition was made from: the frozen facts, else its own snapshot.
pub(super) fn stored_sheet(
    tx: &mut (impl super::BlobTx + super::FactsTx),
    blobs: &dyn BlobStore,
    codec: &impl SnapshotCodec,
    row: &StoredRendition,
) -> Result<Sheet> {
    match row.facts {
        Some(id) => {
            let facts = frozen(tx, id)?;
            frozen_sheet(tx, blobs, codec, &facts)
        }
        None => Sheet::decode(codec, row.doc_type, &blobs.get(&row.snapshot_sha256)?),
    }
}

pub(super) fn frozen_kind(doc_type: DocumentType) -> RecordKind {
    match doc_type {
        DocumentType::CreditNote => RecordKind::CreditNote,
        _ => RecordKind::Invoice,
    }
}

/// The frozen facts of an invoice or credit note. An issued one without them is
/// `FactsMissing`; a draft has `None`.
pub(super) fn facts_of_issued<Tx>(tx: &mut Tx, record: RecordKey) -> Result<Option<StoredFacts>>
where
    Tx: super::FactsTx + crate::InvoiceTx + crate::CreditTx,
{
    let issued = match record.kind {
        RecordKind::Invoice => tx
            .invoice(InvoiceId(record.id))?
            .ok_or(BackendError::NotFound)?
            .posting
            .is_some(),
        RecordKind::CreditNote => tx
            .credit_note(CreditNoteId(record.id))?
            .ok_or(BackendError::NotFound)?
            .posting
            .is_some(),
        _ => return Err(BackendError::InvalidValue),
    };
    let facts = tx.facts_of(record)?;
    if issued && facts.is_none() {
        return Err(BackendError::FactsMissing);
    }
    Ok(facts)
}

/// The issuer as it would be printed now.
pub(super) fn current_issuer(
    tx: &mut impl super::IssuerTx,
    blobs: &dyn BlobStore,
) -> Result<Issuer> {
    let stored = tx.issuer()?;
    let logo = match stored.as_ref().and_then(|row| row.logo_sha256.as_deref()) {
        Some(sha256) => Some(logo_path(sha256, &blobs.get(sha256)?)?.0),
        None => None,
    };
    facts::issuer(stored.as_ref(), logo)
}

/// The client a record belongs to.
pub(super) fn client_of<Tx>(tx: &mut Tx, record: RecordKey) -> Result<ClientId>
where
    Tx: crate::finance::settlement::SettlementTx + crate::WorkTx + crate::QuoteTx,
{
    let id = record.id;
    let client = match record.kind {
        RecordKind::Client => Some(ClientId(id)),
        RecordKind::Invoice => tx.invoice(InvoiceId(id))?.map(|row| row.client),
        RecordKind::CreditNote => tx.credit_note(CreditNoteId(id))?.map(|row| row.client),
        RecordKind::Quote => tx.quote(QuoteId(id))?.map(|row| row.client),
        RecordKind::Project => tx.project(ProjectId(id))?.map(|row| row.client),
        RecordKind::Job => tx.job(JobId(id))?.map(|row| row.client),
        RecordKind::Payment => tx.payment(PaymentId(id))?.map(|row| row.client),
        RecordKind::Refund => tx.refund(RefundId(id))?.map(|row| row.client),
        // The general price list is made for no client.
        RecordKind::Issuer => Some(sheet::no_client()),
        _ => return Err(BackendError::InvalidValue),
    };
    client.ok_or(BackendError::NotFound)
}

/// A record with the code and number a user knows it by.
pub(super) fn record_ref<Tx>(tx: &mut Tx, record: RecordKey) -> Result<RecordRef>
where
    Tx: crate::finance::settlement::SettlementTx + crate::WorkTx + crate::QuoteTx,
{
    let id = record.id;
    let code = |code: wl_domain::HumanCode| Some(code.as_str().to_owned());
    let (code, number) = match record.kind {
        RecordKind::Invoice => tx.invoice(InvoiceId(id))?.map_or((None, None), |row| {
            (code(row.code), number_text(row.posting.as_ref()))
        }),
        RecordKind::CreditNote => tx
            .credit_note(CreditNoteId(id))?
            .map_or((None, None), |row| {
                (code(row.code), number_text(row.posting.as_ref()))
            }),
        RecordKind::Client => (
            tx.client(ClientId(id))?.and_then(|row| code(row.code)),
            None,
        ),
        RecordKind::Quote => (tx.quote(QuoteId(id))?.and_then(|row| code(row.code)), None),
        RecordKind::Project => (
            tx.project(ProjectId(id))?.and_then(|row| code(row.code)),
            None,
        ),
        RecordKind::Job => (tx.job(JobId(id))?.and_then(|row| code(row.code)), None),
        RecordKind::Payment => (
            tx.payment(PaymentId(id))?.and_then(|row| code(row.code)),
            None,
        ),
        RecordKind::Refund => (
            tx.refund(RefundId(id))?.and_then(|row| code(row.code)),
            None,
        ),
        _ => (None, None),
    };
    Ok(RecordRef {
        kind: record.kind,
        id,
        code,
        number,
    })
}

fn integrity(state: BlobState) -> IntegrityState {
    match state {
        BlobState::Present => IntegrityState::Intact,
        BlobState::Missing => IntegrityState::Missing,
        BlobState::Altered => IntegrityState::Altered,
    }
}

fn validation_view(stored: StoredValidation) -> Result<ValidationView> {
    let run = || match (
        stored.tool,
        stored.version,
        stored.profile,
        stored.report_sha256,
    ) {
        (Some(tool), Some(version), Some(profile), Some(report_sha256)) => Ok(ValidatorRun {
            tool,
            version,
            profile,
            report_sha256,
        }),
        _ => Err(BackendError::DatasetDamaged),
    };
    Ok(match stored.state {
        ValidationState::Passed => ValidationView::Passed(run()?),
        ValidationState::Failed => ValidationView::Failed(run()?),
        ValidationState::TimedOut => ValidationView::TimedOut,
        // No rendition is published with this state; the reason is not stored.
        ValidationState::Unavailable => {
            ValidationView::Unavailable(UnavailableValidator::NotRunnable)
        }
        ValidationState::NotRequested => ValidationView::NotRequested,
    })
}

fn view<Tx>(tx: &mut Tx, blobs: &dyn BlobStore, row: StoredRendition) -> Result<RenditionView>
where
    Tx: crate::finance::settlement::SettlementTx
        + crate::WorkTx
        + crate::QuoteTx
        + crate::DocumentStoreTx,
{
    let damaged = BackendError::DatasetDamaged;
    let version = tx.version(row.template_version)?.ok_or(damaged)?;
    let captured_after_issue = match row.facts {
        Some(id) => frozen(tx, id)?.captured_after_issue,
        None => false,
    };
    Ok(RenditionView {
        id: row.id,
        record: record_ref(tx, row.record)?,
        doc_type: row.doc_type,
        role: row.role,
        template: TemplateVersionRef {
            template: version.template,
            version: version.id,
            version_no: version.version_no,
        },
        language: row.language,
        format: row.format,
        choice: row.choice,
        validation: validation_view(row.validation)?,
        pdf_bytes: tx.blob(&row.pdf_sha256)?.ok_or(damaged)?.byte_len,
        integrity: integrity(blobs.state(&row.pdf_sha256)?),
        pdf_sha256: row.pdf_sha256,
        page_count: row.page_count,
        compiler: row.compiler,
        fonts_sha256: row.fonts_sha256,
        captured_after_issue,
        warnings: row.warnings,
        created_at: row.created_at,
    })
}

// Facts of records issued before documents existed.

struct Captured(FactsView);

impl Audited for Captured {
    fn subject(&self) -> AuditSubject {
        subject(self.0.record.kind, self.0.record.id)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.0.record.id]
    }
}

/// An image chosen for the issuer, read before anything is held.
struct Logo {
    bytes: Vec<u8>,
}

fn chosen_logo(
    files: &impl Filesystem,
    choice: &Patch<wl_backend_api::UserChosenPath>,
) -> Result<Option<Logo>> {
    match choice {
        Patch::Set(path) => Ok(Some(Logo {
            bytes: files.read_external(path.path())?,
        })),
        Patch::Keep | Patch::Clear => Ok(None),
    }
}

/// The issuer row `input` describes, over the one stored. The chosen logo is
/// stored as a blob and returned for registration.
fn entered_issuer(
    blobs: &dyn BlobStore,
    input: &IssuerInput,
    logo: Option<&Logo>,
    stored: Option<&StoredIssuer>,
) -> Result<(StoredIssuer, Option<BlobRef>)> {
    let added = match logo {
        Some(logo) => {
            // Refuses what is not an image before storing it.
            logo_path("", &logo.bytes)?;
            Some(blobs.put(&logo.bytes)?)
        }
        None => None,
    };
    let logo_sha256 = match &input.logo {
        Patch::Keep => stored.and_then(|row| row.logo_sha256.clone()),
        Patch::Clear => None,
        Patch::Set(_) => added.as_ref().map(|blob| blob.sha256.clone()),
    };
    let row = StoredIssuer {
        legal_name: input.legal_name.clone(),
        address: input.address.clone(),
        country: input.country.clone(),
        vat_id: input.vat_id.clone(),
        tax_code: input.tax_code.clone(),
        email: input.email.clone(),
        phone: input.phone.clone(),
        payment_details: input.payment_details.clone(),
        logo_sha256,
        revision: stored.map_or(0, |row| row.revision),
    };
    // A blank name or address is refused.
    facts::issuer(Some(&row), None)?;
    Ok((row, added))
}

/// An issued record as its facts would print it, and its stored revision.
struct Issued {
    printed: Printed,
    code: String,
    revision: i64,
}

fn issued_record<Tx>(
    tx: &mut Tx,
    record: &RecordRef,
    language: Language,
    issuer: Issuer,
) -> Result<Issued>
where
    Tx: crate::InvoiceTx + crate::CreditTx + crate::RateTx,
{
    let not_issued = BackendError::InvalidValue;
    let fx = |rate: Option<wl_backend_api::RateSnapshotView>| {
        rate.map(|rate| Fx {
            base_currency: rate.base_currency,
            rate: Decimal(rate.rate),
            rate_on: facts::date(rate.rate_on),
        })
    };
    match record.kind {
        RecordKind::Invoice => {
            let id = InvoiceId(record.id);
            let invoice = tx.invoice(id)?.ok_or(BackendError::NotFound)?;
            let posting = invoice.posting.ok_or(not_issued)?;
            let client = invoice.client_facts.ok_or(BackendError::DatasetDamaged)?;
            let currency = currency(&invoice.currency)?;
            let lines = tx.invoice_lines(id)?;
            let components = tx.components(DocumentTarget::Invoice(id))?;
            let rate = fx(posted_rate(tx, &posting)?);
            let base = self::currency(&posting.base_currency)?;
            let printed = facts::invoice(
                issuer,
                InvoiceParts {
                    language,
                    number: posting.number.text.clone(),
                    issue_on: posting.issue_on,
                    due_on: invoice.due_on.ok_or(BackendError::DatasetDamaged)?,
                    client: &client,
                    lines: &lines,
                    figures: facts::Figures {
                        currency,
                        components: &components,
                        net_minor: posting.net_minor,
                        tax_total_minor: posting.tax_total_minor,
                        total_minor: posting.total_minor,
                        base_total: (currency != base)
                            .then(|| facts::money(base, posting.base_total_minor)),
                        fx: rate,
                    },
                    notes: invoice.notes,
                },
            )?;
            Ok(Issued {
                printed,
                code: invoice.code.as_str().to_owned(),
                revision: invoice.revision,
            })
        }
        RecordKind::CreditNote => {
            let id = CreditNoteId(record.id);
            let note = tx.credit_note(id)?.ok_or(BackendError::NotFound)?;
            let posting = note.posting.ok_or(not_issued)?;
            let invoice = tx
                .invoice(note.invoice)?
                .ok_or(BackendError::DatasetDamaged)?;
            let invoiced = invoice.posting.ok_or(BackendError::DatasetDamaged)?;
            let client = invoice.client_facts.ok_or(BackendError::DatasetDamaged)?;
            let currency = currency(&note.currency)?;
            let base = self::currency(&posting.base_currency)?;
            let billed = tx.invoice_lines(note.invoice)?;
            let lines = (1..)
                .zip(tx.credit_lines(id)?)
                .map(|(position, line)| {
                    let source = billed
                        .iter()
                        .find(|billed| billed.id == line.invoice_line)
                        .ok_or(BackendError::DatasetDamaged)?;
                    Ok(Line {
                        position,
                        description: source.description.clone(),
                        quantity: None,
                        unit: None,
                        rate: None,
                        amount: facts::money(currency, line.amount_minor),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let components = tx.components(DocumentTarget::CreditNote(id))?;
            let rate = fx(posted_rate(tx, &posting)?);
            let printed = facts::credit_note(
                issuer,
                CreditNoteParts {
                    language,
                    number: posting.number.text.clone(),
                    issue_on: posting.issue_on,
                    client: &client,
                    invoice: InvoiceReference {
                        number: invoiced.number.text,
                        issue_on: facts::date(invoiced.issue_on),
                    },
                    lines,
                    figures: facts::Figures {
                        currency,
                        components: &components,
                        net_minor: posting.net_minor,
                        tax_total_minor: posting.tax_total_minor,
                        total_minor: posting.total_minor,
                        base_total: (currency != base)
                            .then(|| facts::money(base, posting.base_total_minor)),
                        fx: rate,
                    },
                    notes: note.notes,
                },
            );
            Ok(Issued {
                printed,
                code: note.code.as_str().to_owned(),
                revision: note.revision,
            })
        }
        _ => Err(BackendError::InvalidValue),
    }
}

/// Freezes the facts of a record issued before documents existed, with the
/// issuer and language the owner confirms. No financial value changes.
#[expect(
    clippy::too_many_arguments,
    reason = "the sensitive contract of one record and its ports"
)]
pub fn capture_facts<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    blobs: &dyn BlobStore,
    codec: &impl SnapshotCodec,
    files: &impl Filesystem,
    record: RecordRef,
    expected_revision: i64,
    request: &CaptureFacts,
    execution: Execution,
) -> Result<Outcome<FactsView>> {
    let logo = chosen_logo(files, &request.issuer.logo)?;
    let key = RecordKey {
        kind: record.kind,
        id: record.id,
    };
    // Reads and checks what would be frozen. The plan stores no logo, so only
    // the confirmed capture prints one.
    let read = |tx: &mut S::Tx<'_>, logo: Option<&Logo>| {
        let stored = tx.issuer()?;
        let (row, added) = entered_issuer(blobs, &request.issuer, logo, stored.as_ref())?;
        let printed_logo = match row.logo_sha256.as_deref() {
            Some(sha256) => Some(logo_path(sha256, &blobs.get(sha256)?)?.0),
            None => None,
        };
        let printed_issuer = facts::issuer(Some(&row), printed_logo)?;
        let found = issued_record(tx, &record, request.language, printed_issuer)?;
        if expose(tx.epoch()?, found.revision)? != expected_revision || tx.facts_of(key)?.is_some()
        {
            return Err(BackendError::Conflict);
        }
        Ok((found, added, row.revision))
    };
    let plan = |tx: &mut S::Tx<'_>, _: &Ctx| {
        if let Some(chosen) = &logo {
            logo_path("", &chosen.bytes)?;
        }
        let (found, _, _) = read(tx, None)?;
        Ok(PlanBody {
            affected: vec![PlannedRecord {
                kind: record.kind,
                id: record.id,
                code: Some(found.code),
                revision: expected_revision,
            }],
            consequences: vec![consequence(ConsequenceCode::RecordCreated, 1)?],
            financial: None,
            provisional: Vec::new(),
        })
    };
    let apply = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
        let (found, added, issuer_revision) = read(tx, logo.as_ref())?;
        let json = found.printed.facts_json(codec)?;
        let blob = blobs.put(&json)?;
        for blob in [Some(&blob), added.as_ref()].into_iter().flatten() {
            tx.register_blob(blob, ctx.now)?;
        }
        tx.insert_facts(&StoredFacts {
            id: ctx.ids.next_id(),
            record: key,
            schema_type: found.printed.doc_type(),
            schema_major: SCHEMA_MAJOR,
            language: request.language,
            facts_sha256: blob.sha256.clone(),
            issuer_revision,
            captured_after_issue: true,
            created_at: ctx.now,
        })?;
        Ok(Captured(FactsView {
            record: record_ref(tx, key)?,
            language: request.language,
            schema_major: SCHEMA_MAJOR,
            facts_sha256: blob.sha256,
            captured_after_issue: true,
        }))
    };
    let outcome = run.sensitive(
        OperationId::DocumentCaptureFacts,
        &[],
        execution,
        &(&record, expected_revision, request),
        plan,
        apply,
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(captured) => Outcome::Applied(captured.0),
    })
}

// Issuer and validator.

fn issuer_view(epoch: u32, stored: Option<StoredIssuer>) -> Result<IssuerView> {
    let Some(row) = stored else {
        return Ok(IssuerView {
            state: SettingState::NotYetCreated,
            legal_name: None,
            address: None,
            country: None,
            vat_id: None,
            tax_code: None,
            email: None,
            phone: None,
            payment_details: None,
            logo_sha256: None,
            revision: None,
        });
    };
    Ok(IssuerView {
        state: SettingState::Saved,
        legal_name: Some(row.legal_name),
        address: Some(row.address),
        country: row.country,
        vat_id: row.vat_id,
        tax_code: row.tax_code,
        email: row.email,
        phone: row.phone,
        payment_details: row.payment_details,
        logo_sha256: row.logo_sha256,
        revision: Some(expose(epoch, row.revision)?),
    })
}

pub fn issuer_get<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
) -> Result<IssuerView> {
    run.read(OperationId::IssuerGet, |tx, _| {
        let stored = tx.issuer()?;
        issuer_view(tx.epoch()?, stored)
    })
}

struct Saved(IssuerView);

impl Audited for Saved {
    fn subject(&self) -> AuditSubject {
        // The issuer is one row without an identifier of its own.
        subject(RecordKind::Issuer, RecordId::from_bytes([0; 16]))
    }

    fn result_ids(&self) -> Vec<RecordId> {
        Vec::new()
    }
}

/// Creates the issuer on the first save, then replaces it at the revision the
/// caller read.
pub fn issuer_save<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    blobs: &dyn BlobStore,
    files: &impl Filesystem,
    expected_revision: Option<i64>,
    input: &IssuerInput,
) -> Result<IssuerView> {
    let logo = chosen_logo(files, &input.logo)?;
    let saved = run.write(OperationId::IssuerSave, &[], |tx, ctx| {
        let stored = tx.issuer()?;
        let epoch = tx.epoch()?;
        let current = stored
            .as_ref()
            .map(|row| expose(epoch, row.revision))
            .transpose()?;
        if current != expected_revision {
            return Err(BackendError::Conflict);
        }
        let (mut row, added) = entered_issuer(blobs, input, logo.as_ref(), stored.as_ref())?;
        row.revision = stored.map_or(0, |stored| stored.revision + 1);
        if let Some(blob) = &added {
            tx.register_blob(blob, ctx.now)?;
        }
        tx.save_issuer(&row)?;
        issuer_view(epoch, Some(row)).map(Saved)
    })?;
    Ok(saved.0)
}

pub fn validator_status<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    validator: &dyn ValidatorPort,
) -> Result<ValidatorStatus> {
    run.read(OperationId::ValidatorStatus, |_, _| Ok(()))?;
    Ok(validator.status())
}
