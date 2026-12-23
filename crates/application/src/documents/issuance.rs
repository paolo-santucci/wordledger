//! Staged issuance of a document and its business record (AD-12).
//!
//! The M4 use case of an invoice or a credit note supplies its plan, its
//! printed facts and its commit; this module renders them outside the lock,
//! keeps the journal and publishes number, facts and original in one commit.

use std::collections::BTreeMap;
use std::sync::Arc;

use wl_backend_api::snapshot::SCHEMA_MAJOR;
use wl_backend_api::{
    ArchiveChoice, BackendError, CancelToken, DocumentType, Execution, FieldId, FileEntryId,
    FinancialPreview, IdempotencyKey, IssueDocumentOptions, IssuedDocument, Language, OperationId,
    Outcome, ParamValue, ParameterView, PdfFormat, RecordRef, RenderDiagnostic, RenditionId,
    RenditionRole, RenditionRow, Result, SkipReason, TemplateVersionId, UnavailableValidator,
    ValidatorProblem, VirtualPath, WorkingCopy,
};
use wl_domain::{CivilDate, IdSource, RecordId, UtcTimestamp};

use super::facts::{self, Printed, SnapshotCodec};
use super::journal;
use super::{
    BlobRef, BlobStore, BlobTx, FactsTx, IssueJournalTx, IssuerTx, JournalStage, RecordKey,
    RenderFile, RenderFileKind, RenderJob, RenderOperation, RenderOutcome, RenderPort, RenditionTx,
    StoredFacts, StoredIssueJournal, StoredRendition, StoredValidation, ValidationOutcome,
    ValidationReport, ValidationState, ValidatorPort, WorkerLimits,
};
use crate::files::{FileEntryTx, FolderTx};
use crate::runner::{
    Audited, Ctx, Issuance, JournalEntry, JournalRequest, PlanBody, Refusal, UseCase,
};
use crate::templates::{BundleInput, PackageFile, TemplatePackager, TemplateTx};
use crate::{AccessGate, BusinessStore, CrmTx, Fingerprinter, ProfileLock};

const DATA_PATH: &str = "data.json";
const PARAMS_PATH: &str = "params.json";

// Ports.

/// The template an issue asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateRequest {
    pub doc_type: DocumentType,
    pub schema_major: u32,
    pub language: Language,
    pub client: wl_backend_api::ClientId,
    pub explicit: Option<TemplateVersionId>,
}

/// A published template version with its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTemplate {
    pub version: TemplateVersionId,
    pub main: VirtualPath,
    /// The manifest, sources, strings and assets, never a font; never the sample,
    /// `data.json` or `params.json`.
    pub files: Vec<RenderFile>,
    /// The manifest parameters, whose defaults become `params.json`.
    pub parameters: Vec<ParameterView>,
}

/// Template resolution: explicit choice, then client default, then global.
pub trait IssueTemplates: Send + Sync {
    /// `TemplateDefaultMissing` or `TemplateIncompatible` when nothing fits;
    /// a candidate is never silently replaced (FR-20).
    fn resolve<Tx: TemplateTx + BlobTx>(
        &self,
        tx: &mut Tx,
        request: &TemplateRequest,
    ) -> Result<ResolvedTemplate>;

    /// The bytes of `sample.json` of a stored or bundled version. A read: it
    /// never registers the version.
    ///
    /// # Errors
    ///
    /// `NotFound` for an unknown version, `TemplateInvalid` for a version
    /// without `sample.json`.
    fn sample<Tx: TemplateTx + BlobTx>(
        &self,
        tx: &mut Tx,
        version: TemplateVersionId,
    ) -> Result<Vec<u8>>;

    /// Stores the rows of a resolved version that the dataset does not hold yet,
    /// in the transaction that first names it: a bundled template until then.
    fn register<Tx: TemplateTx + BlobTx>(
        &self,
        _tx: &mut Tx,
        _version: TemplateVersionId,
        _ids: &dyn IdSource,
        _at: UtcTimestamp,
    ) -> Result<()> {
        Ok(())
    }
}

/// An issued original to be copied under the Business root.
pub struct IssuedCopy<'a> {
    pub record: RecordKey,
    pub rendition: RenditionId,
    pub number: &'a str,
    pub pdf: &'a [u8],
    pub sha256: &'a str,
}

/// The working copy of an original. A lost or repeated write never harms the
/// stored original.
pub trait WorkingCopies: Send + Sync {
    type Written;

    /// Writes the file, with no lock or transaction held.
    fn write(&self, copy: &IssuedCopy<'_>) -> std::result::Result<Self::Written, SkipReason>;
    /// Records the written file as a protected entry.
    fn record<Tx: FolderTx + FileEntryTx + BlobTx>(
        &self,
        tx: &mut Tx,
        written: Self::Written,
        ids: &dyn IdSource,
        at: UtcTimestamp,
    ) -> Result<FileEntryId>;
    /// The entry recorded for a rendition, if there is one.
    fn recorded<Tx: FileEntryTx>(
        &self,
        tx: &mut Tx,
        record: RecordKey,
        rendition: RenditionId,
    ) -> Result<Option<FileEntryId>>;
}

/// What an issue needs beyond the business store.
pub struct IssuancePorts<'a, C, T, W> {
    pub renderer: &'a dyn RenderPort,
    pub validator: &'a dyn ValidatorPort,
    pub blobs: &'a dyn BlobStore,
    pub packager: &'a dyn TemplatePackager,
    pub codec: &'a C,
    pub templates: &'a T,
    pub copies: &'a W,
    pub cancel: &'a CancelToken,
}

/// What the use case of one record contributes to its issue.
pub(crate) trait Issuable<S: BusinessStore> {
    type Done: Audited;

    fn record(&self) -> RecordKey;
    fn options(&self) -> &IssueDocumentOptions;
    fn client(&self, tx: &mut S::Tx<'_>) -> Result<wl_backend_api::ClientId>;
    /// The plan of the business change.
    fn plan(&self, tx: &mut S::Tx<'_>, ctx: &Ctx) -> Result<PlanBody>;
    /// Every printed fact of the record as it would be issued now, with the
    /// number it would get.
    fn printed(
        &self,
        tx: &mut S::Tx<'_>,
        language: Language,
        issuer: wl_backend_api::snapshot::Issuer,
    ) -> Result<Printed>;
    /// The business change.
    fn commit(&self, tx: &mut S::Tx<'_>, ctx: &Ctx) -> Result<Self::Done>;
    /// The legal number the committed record holds.
    fn number(&self, tx: &mut S::Tx<'_>) -> Result<String>;
    fn replay(&self, tx: &mut S::Tx<'_>, ids: &[RecordId]) -> Result<Self::Done>;
}

// The stages.

/// Everything one attempt renders, read in one transaction.
struct Draft {
    printed: Printed,
    language: Language,
    choice: ArchiveChoice,
    template: ResolvedTemplate,
    logo: Option<Logo>,
    issuer_revision: i64,
}

#[derive(Clone)]
struct Logo {
    blob: BlobRef,
    path: VirtualPath,
    bytes: Arc<[u8]>,
}

struct Prepared {
    journal: JournalEntry,
    draft: Draft,
    at: UtcTimestamp,
}

struct Rendered {
    data: BlobRef,
    facts: BlobRef,
    pdf: BlobRef,
    bundle: BlobRef,
    validation: Validation,
    page_count: u32,
    compiler: String,
    fonts_sha256: String,
    warnings: Vec<RenderDiagnostic>,
}

/// What the validator said, with its report once stored.
struct Validation {
    state: ValidationState,
    report: Option<(ValidationReport, BlobRef)>,
}

impl Validation {
    fn not_requested() -> Self {
        Self {
            state: ValidationState::NotRequested,
            report: None,
        }
    }

    fn stored(&self) -> StoredValidation {
        let report = self.report.as_ref();
        StoredValidation {
            state: self.state,
            tool: report.map(|(run, _)| run.tool.clone()),
            version: report.map(|(run, _)| run.version.clone()),
            profile: report.map(|(run, _)| run.profile.clone()),
            report_sha256: report.map(|(_, blob)| blob.sha256.clone()),
        }
    }

    /// Why a PDF/A with this outcome may not be published (FR-27).
    fn refusal(&self, unavailable: Option<ValidatorProblem>) -> Option<BackendError> {
        match self.state {
            ValidationState::Passed | ValidationState::NotRequested => None,
            ValidationState::Failed => Some(BackendError::PdfValidationFailed),
            ValidationState::TimedOut => Some(BackendError::ValidationUnavailable(
                ValidatorProblem::TimedOut,
            )),
            ValidationState::Unavailable => Some(BackendError::ValidationUnavailable(
                unavailable.unwrap_or(ValidatorProblem::NotRunnable),
            )),
        }
    }
}

fn format_of(choice: ArchiveChoice) -> PdfFormat {
    match choice {
        ArchiveChoice::PdfA2u => PdfFormat::PdfA2u,
        ArchiveChoice::OrdinaryConfirmed => PdfFormat::Pdf,
    }
}

/// The virtual name of a stored logo. It carries the digest, so that frozen
/// facts name the logo they were printed with.
pub(crate) fn logo_path(sha256: &str, bytes: &[u8]) -> Result<VirtualPath> {
    let extension = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xff, 0xd8, 0xff, ..] => "jpg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'<', ..] => "svg",
        _ => return Err(BackendError::InvalidValue),
    };
    Ok(VirtualPath(format!("logo-{sha256}.{extension}")))
}

fn text(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes).map_err(|_| BackendError::InvalidValue)
}

fn file(path: &str, kind: RenderFileKind, bytes: &[u8]) -> RenderFile {
    RenderFile {
        path: VirtualPath(path.to_owned()),
        kind,
        bytes: Arc::from(bytes),
    }
}

struct Pipeline<'a, I, C, T, W> {
    record: I,
    operation: OperationId,
    ports: &'a IssuancePorts<'a, C, T, W>,
}

impl<I, C: SnapshotCodec, T: IssueTemplates, W: WorkingCopies> Pipeline<'_, I, C, T, W> {
    /// Refuses when the issuer or language is missing or no template fits, then
    /// reads what would be rendered.
    fn draft<S: BusinessStore>(&self, tx: &mut S::Tx<'_>) -> Result<Draft>
    where
        I: Issuable<S>,
    {
        let issuer = tx.issuer()?;
        let logo = match issuer.as_ref().and_then(|row| row.logo_sha256.as_deref()) {
            Some(sha256) => Some(self.logo(sha256)?),
            None => None,
        };
        let printed_logo = logo.as_ref().map(|logo| logo.path.0.clone());
        let printed_issuer = facts::issuer(issuer.as_ref(), printed_logo)?;
        let client = self.record.client(tx)?;
        let locale = tx
            .client(client)?
            .ok_or(BackendError::DatasetDamaged)?
            .locale;
        let options = self.record.options();
        let language = facts::language(options.language, locale.as_deref())?;
        let printed = self.record.printed(tx, language, printed_issuer)?;
        let template = self.ports.templates.resolve(
            tx,
            &TemplateRequest {
                doc_type: printed.doc_type(),
                schema_major: SCHEMA_MAJOR,
                language,
                client,
                explicit: options.template,
            },
        )?;
        Ok(Draft {
            printed,
            language,
            choice: options.format,
            template,
            logo,
            issuer_revision: issuer.map_or(0, |row| row.revision),
        })
    }

    fn logo(&self, sha256: &str) -> Result<Logo> {
        let bytes = self.ports.blobs.get(sha256)?;
        Ok(Logo {
            blob: BlobRef {
                sha256: sha256.to_owned(),
                byte_len: bytes.len() as u64,
            },
            path: logo_path(sha256, &bytes)?,
            bytes: Arc::from(bytes),
        })
    }

    fn check_cancelled(&self) -> Result<()> {
        if self.ports.cancel.is_cancelled() {
            Err(BackendError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// The template files and the logo: what the render and the bundle share.
    fn sources(draft: &Draft) -> Vec<RenderFile> {
        let mut files = draft.template.files.clone();
        files.extend(draft.logo.iter().map(|logo| RenderFile {
            path: logo.path.clone(),
            kind: RenderFileKind::Asset,
            bytes: logo.bytes.clone(),
        }));
        files
    }

    fn job(&self, prepared: &Prepared, data: &BlobRef, data_json: &[u8]) -> Result<RenderJob> {
        let draft = &prepared.draft;
        let parameters = &draft.template.parameters;
        let params: BTreeMap<&str, &ParamValue> = parameters
            .iter()
            .map(|parameter| (parameter.key.as_str(), &parameter.default))
            .collect();
        let mut files = Self::sources(draft);
        files.push(file(DATA_PATH, RenderFileKind::Data, data_json));
        files.push(file(
            PARAMS_PATH,
            RenderFileKind::Data,
            &self.ports.codec.encode(&params)?,
        ));
        Ok(RenderJob {
            operation: RenderOperation::Pdf {
                format: format_of(draft.choice),
                ident: data.sha256.clone(),
                timestamp: prepared.at,
            },
            main: draft.template.main.clone(),
            files,
            today: self.issue_date(draft)?,
            limits: WorkerLimits::default(),
        })
    }

    fn issue_date(&self, draft: &Draft) -> Result<CivilDate> {
        let head = match &draft.printed {
            Printed::Invoice(snapshot) => &snapshot.document,
            Printed::CreditNote(snapshot) => &snapshot.document,
        };
        head.issue_on.ok_or(BackendError::InvalidValue)
    }

    fn validate(
        &self,
        format: PdfFormat,
        pdf: &[u8],
    ) -> std::result::Result<Validation, Refusal<Box<Validation>>> {
        if format != PdfFormat::PdfA2u {
            return Ok(Validation::not_requested());
        }
        let outcome = self.ports.validator.validate(pdf, self.ports.cancel);
        self.check_cancelled()?;
        let mut unavailable = None;
        let (state, run) = match outcome {
            ValidationOutcome::Passed(run) => (ValidationState::Passed, Some(run)),
            ValidationOutcome::Failed(run) => (ValidationState::Failed, Some(run)),
            ValidationOutcome::TimedOut => (ValidationState::TimedOut, None),
            ValidationOutcome::Unavailable(why) => {
                unavailable = Some(match why {
                    UnavailableValidator::NotConfigured => ValidatorProblem::NotConfigured,
                    UnavailableValidator::NotRunnable | UnavailableValidator::VersionUnreadable => {
                        ValidatorProblem::NotRunnable
                    }
                });
                (ValidationState::Unavailable, None)
            }
        };
        let report = match run {
            Some(run) => {
                let blob = self.ports.blobs.put(&run.report)?;
                Some((run, blob))
            }
            None => None,
        };
        let validation = Validation { state, report };
        match validation.refusal(unavailable) {
            Some(cause) => Err(Refusal {
                cause,
                evidence: Some(Box::new(validation)),
            }),
            None => Ok(validation),
        }
    }

    fn produce(
        &self,
        prepared: &Prepared,
    ) -> std::result::Result<Rendered, Refusal<Box<Validation>>> {
        self.check_cancelled()?;
        let Self { ports, .. } = self;
        let draft = &prepared.draft;
        let data_json = draft.printed.data_json(ports.codec, draft.language)?;
        let data = ports.blobs.put(&data_json)?;
        let facts = ports.blobs.put(&draft.printed.facts_json(ports.codec)?)?;
        let job = self.job(prepared, &data, &data_json)?;
        let output = ports.renderer.render(&job, ports.cancel)?;
        let (page_count, bytes) = match output.outcome {
            RenderOutcome::Pdf { page_count, bytes } => (page_count, bytes),
            RenderOutcome::Failed { failure, .. } => return Err(BackendError::from(failure).into()),
            _ => return Err(BackendError::RenderFailed.into()),
        };
        let format = format_of(draft.choice);
        let validation = self.validate(format, &bytes)?;
        let pdf = ports.blobs.put(&bytes)?;
        let bundle = ports.packager.bundle(&BundleInput {
            files: Self::sources(draft)
                .into_iter()
                .map(|file| PackageFile {
                    path: file.path,
                    bytes: file.bytes,
                })
                .collect(),
            main: draft.template.main.clone(),
            data_json: Arc::from(data_json),
            original_pdf: Some(Arc::from(bytes)),
            compiler: output.compiler.clone(),
            fonts_sha256: output.fonts_sha256.clone(),
            pdf_a: format == PdfFormat::PdfA2u,
            timestamp: prepared.at,
        })?;
        let bundle = ports.blobs.put(&bundle.bytes)?;
        self.check_cancelled()?;
        Ok(Rendered {
            data,
            facts,
            pdf,
            bundle,
            validation,
            page_count,
            compiler: output.compiler,
            fonts_sha256: output.fonts_sha256,
            warnings: output.warnings,
        })
    }
}

impl<S, I, C, T, W> Issuance<S> for Pipeline<'_, I, C, T, W>
where
    S: BusinessStore,
    I: Issuable<S>,
    C: SnapshotCodec,
    T: IssueTemplates,
    W: WorkingCopies,
{
    type Prepared = Prepared;
    type Rendered = Rendered;
    type Evidence = Box<Validation>;
    type Done = I::Done;

    fn plan(&self, tx: &mut S::Tx<'_>, ctx: &Ctx) -> Result<PlanBody> {
        let mut body = self.record.plan(tx, ctx)?;
        let draft = self.draft(tx)?;
        let options = IssueDocumentOptions {
            template: Some(draft.template.version),
            language: Some(draft.language),
            format: draft.choice,
        };
        match body.financial.as_mut() {
            Some(FinancialPreview::InvoiceIssue(preview)) => preview.document = Some(options),
            Some(FinancialPreview::CreditIssue(preview)) => preview.document = Some(options),
            _ => return Err(BackendError::Storage),
        }
        Ok(body)
    }

    fn claim(&self, tx: &mut S::Tx<'_>, request: &JournalRequest) -> Result<Option<Vec<RecordId>>> {
        let row = self.row(tx, request)?;
        Ok(row
            .filter(|row| matches!(row.stage, JournalStage::Committed | JournalStage::Published))
            .map(|row| vec![row.record.id]))
    }

    fn replay(&self, tx: &mut S::Tx<'_>, ids: &[RecordId]) -> Result<I::Done> {
        self.record.replay(tx, ids)
    }

    fn prepare(&self, tx: &mut S::Tx<'_>, ctx: &Ctx, request: &JournalRequest) -> Result<Prepared> {
        let draft = self.draft(tx)?;
        let facts_json = text(draft.printed.facts_json(self.ports.codec)?)?;
        let found = self.row(tx, request)?;
        let attempt = found.as_ref().map_or(0, |row| row.attempt + 1);
        let live = found.as_ref().filter(|row| journal::is_live(row.stage));
        let row = StoredIssueJournal {
            id: live.map_or_else(|| ctx.ids.next_id(), |row| row.id),
            key: request.key.clone(),
            request_sha256: request.request_sha256.clone(),
            operation: self.operation.code().to_owned(),
            record: self.record.record(),
            stage: JournalStage::Prepared,
            attempt,
            provisional_number: draft.printed.number().to_owned(),
            facts_json,
            pdf_sha256: None,
            bundle_sha256: None,
            report_sha256: None,
            validation: None,
            error_code: None,
            created_at: live.map_or(ctx.now, |row| row.created_at),
            updated_at: ctx.now,
        };
        match live {
            Some(live) if journal::permits(live.stage, row.stage) => tx.update_journal(&row)?,
            Some(_) => return Err(BackendError::Storage),
            None => tx.insert_journal(&row)?,
        }
        Ok(Prepared {
            journal: JournalEntry {
                id: row.id,
                attempt,
            },
            draft,
            at: ctx.now,
        })
    }

    fn journal(&self, prepared: &Prepared) -> JournalEntry {
        prepared.journal
    }

    fn render(
        &self,
        prepared: &Prepared,
    ) -> std::result::Result<Rendered, Refusal<Box<Validation>>> {
        self.produce(prepared)
    }

    fn rendered(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        request: &JournalRequest,
        prepared: &Prepared,
        rendered: &Rendered,
    ) -> Result<()> {
        let entry = prepared.journal;
        let mut row = journal::owned(tx, request.key, entry, JournalStage::Prepared)?;
        for blob in [&rendered.pdf, &rendered.bundle] {
            tx.register_blob(blob, ctx.now)?;
        }
        row.pdf_sha256 = Some(rendered.pdf.sha256.clone());
        row.bundle_sha256 = Some(rendered.bundle.sha256.clone());
        record_validation(tx, &mut row, &rendered.validation, ctx.now)?;
        journal::advance(tx, row, JournalStage::Rendered, ctx.now)
    }

    fn commit(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        request: &JournalRequest,
        prepared: &Prepared,
        rendered: &Rendered,
    ) -> Result<I::Done> {
        let row = journal::owned(tx, request.key, prepared.journal, JournalStage::Rendered)?;
        self.check_cancelled()?;
        self.still_printed(tx, &prepared.draft)?;
        let done = self.record.commit(tx, ctx)?;
        if self.record.number(tx)? != prepared.draft.printed.number() {
            return Err(BackendError::NumberRace);
        }
        self.publish(tx, ctx, &row, prepared, rendered)?;
        journal::advance(tx, row, JournalStage::Committed, ctx.now)?;
        Ok(done)
    }

    fn refuse(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        request: &JournalRequest,
        entry: JournalEntry,
        refusal: &Refusal<Box<Validation>>,
    ) -> Result<()> {
        let open = tx.journal_by_key(request.key)?.filter(|row| {
            row.id == entry.id
                && row.attempt == entry.attempt
                && matches!(row.stage, JournalStage::Prepared | JournalStage::Rendered)
        });
        let Some(mut row) = open else {
            return Ok(());
        };
        // Nothing failed when the request itself no longer applies.
        let stage = match refusal.cause {
            BackendError::PlanStale
            | BackendError::Conflict
            | BackendError::Cancelled
            | BackendError::NotFound => JournalStage::Abandoned,
            _ => JournalStage::Failed,
        };
        row.error_code = Some(refusal.cause.code().to_owned());
        if let Some(validation) = &refusal.evidence {
            record_validation(tx, &mut row, validation, ctx.now)?;
        }
        journal::advance(tx, row, stage, ctx.now)
    }
}

fn record_validation(
    tx: &mut impl BlobTx,
    row: &mut StoredIssueJournal,
    validation: &Validation,
    at: UtcTimestamp,
) -> Result<()> {
    if let Some((_, blob)) = &validation.report {
        tx.register_blob(blob, at)?;
        row.report_sha256 = Some(blob.sha256.clone());
    }
    row.validation = Some(validation.state);
    Ok(())
}

impl<I, C: SnapshotCodec, T: IssueTemplates, W: WorkingCopies> Pipeline<'_, I, C, T, W> {
    fn row(
        &self,
        tx: &mut impl IssueJournalTx,
        request: &JournalRequest,
    ) -> Result<Option<StoredIssueJournal>> {
        journal::row_of(
            tx,
            request.key,
            &request.request_sha256,
            self.operation.code(),
        )
    }

    /// Refuses to publish a render that no longer says what the data says. A
    /// number another issue took is the one difference worth another render.
    fn still_printed<S: BusinessStore>(&self, tx: &mut S::Tx<'_>, rendered: &Draft) -> Result<()>
    where
        I: Issuable<S>,
    {
        let now = self.draft(tx)?;
        let number = rendered.printed.number();
        let same = now.printed.clone().numbered(number) == rendered.printed
            && now.template == rendered.template
            && now.language == rendered.language;
        if !same {
            Err(BackendError::PlanStale)
        } else if now.printed.number() != number {
            Err(BackendError::NumberRace)
        } else {
            Ok(())
        }
    }

    /// The frozen facts and the original, in the transaction of the issue.
    fn publish<S: BusinessStore>(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        row: &StoredIssueJournal,
        prepared: &Prepared,
        rendered: &Rendered,
    ) -> Result<()>
    where
        I: Issuable<S>,
    {
        let draft = &prepared.draft;
        let logo = draft.logo.as_ref().map(|logo| &logo.blob);
        for blob in [&rendered.data, &rendered.facts].into_iter().chain(logo) {
            tx.register_blob(blob, ctx.now)?;
        }
        self.ports
            .templates
            .register(tx, draft.template.version, ctx.ids, ctx.now)?;
        let record = self.record.record();
        let facts = ctx.ids.next_id();
        tx.insert_facts(&StoredFacts {
            id: facts,
            record,
            schema_type: draft.printed.doc_type(),
            schema_major: SCHEMA_MAJOR,
            language: draft.language,
            facts_sha256: rendered.facts.sha256.clone(),
            issuer_revision: draft.issuer_revision,
            captured_after_issue: false,
            created_at: ctx.now,
        })?;
        tx.insert_rendition(&StoredRendition {
            id: RenditionId(ctx.ids.next_id()),
            record,
            doc_type: draft.printed.doc_type(),
            role: RenditionRole::Original,
            facts: Some(facts),
            snapshot_sha256: rendered.data.sha256.clone(),
            template_version: draft.template.version,
            language: draft.language,
            format: format_of(draft.choice),
            choice: draft.choice,
            pdf_sha256: rendered.pdf.sha256.clone(),
            bundle_sha256: rendered.bundle.sha256.clone(),
            page_count: rendered.page_count,
            compiler: rendered.compiler.clone(),
            fonts_sha256: rendered.fonts_sha256.clone(),
            validation: rendered.validation.stored(),
            warnings: rendered.warnings.clone(),
            journal: Some(row.id),
            created_at: ctx.now,
        })
    }
}

// Entry and working copy.

/// Issues one record with its document. Without a `key` the journal gets one of
/// its own.
#[expect(
    clippy::too_many_arguments,
    reason = "the sensitive contract of one record and its ports"
)]
pub(crate) fn issue<S, I, C, T, W>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &IssuancePorts<'_, C, T, W>,
    operation: OperationId,
    record: I,
    fields: &[FieldId],
    key: Option<&IdempotencyKey>,
    execution: Execution,
    payload: &impl wl_backend_api::Serialize,
) -> Result<Outcome<(I::Done, Option<IssuedDocument>)>>
where
    S: BusinessStore,
    I: Issuable<S>,
    C: SnapshotCodec,
    T: IssueTemplates,
    W: WorkingCopies,
{
    let key = key.cloned().unwrap_or_else(|| run.fresh_key());
    let key_record = record.record();
    let pipeline = Pipeline {
        record,
        operation,
        ports,
    };
    let done = match run.issued(operation, fields, &key, execution, payload, &pipeline)? {
        Outcome::Planned(plan) => return Ok(Outcome::Planned(plan)),
        Outcome::Applied(done) => done,
    };
    // The issue is committed: a copy that cannot be made or read now must not
    // report it as refused. A retry of the key answers it again.
    let issued = publish_copy(run, ports, operation, &key, key_record)
        .ok()
        .flatten();
    Ok(Outcome::Applied((done, issued)))
}

/// Writes the working copy of a committed issue, as the last step of an issue,
/// its replay or its recovery. A copy that cannot be made leaves the issue as it
/// is. `None` for a record without an original.
pub fn publish_copy<S, C, T, W>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &IssuancePorts<'_, C, T, W>,
    operation: OperationId,
    key: &IdempotencyKey,
    record: RecordKey,
) -> Result<Option<IssuedDocument>>
where
    S: BusinessStore,
    W: WorkingCopies,
{
    let (row, rendition) = run.step(operation, &[], |tx, _| {
        Ok((tx.journal_by_key(key)?, tx.original_of(record)?))
    })?;
    let Some(rendition) = rendition else {
        return Ok(None);
    };
    let row = row.filter(|row| row.record == record && journal::is_live(row.stage));
    // A committed row holds the allocated number.
    let number = row.as_ref().map(|row| row.provisional_number.clone());
    let pending = row.filter(|row| row.stage == JournalStage::Committed);
    let working_copy = match pending {
        None => run.step(operation, &[], |tx, _| {
            let entry = ports.copies.recorded(tx, record, rendition.id)?;
            Ok(entry.map_or(
                WorkingCopy::Skipped(SkipReason::NoBusinessRoot),
                WorkingCopy::Published,
            ))
        })?,
        // The issue is committed: what fails from here is tried again later.
        Some(row) => copy(run, ports, operation, row, &rendition).unwrap_or(WorkingCopy::Pending),
    };
    Ok(Some(IssuedDocument {
        rendition: RenditionRow {
            id: rendition.id,
            record: RecordRef {
                kind: record.kind,
                id: record.id,
                code: None,
                number,
            },
            doc_type: rendition.doc_type,
            role: rendition.role,
            language: rendition.language,
            format: rendition.format,
            created_at: rendition.created_at,
        },
        working_copy,
    }))
}

fn copy<S, C, T, W>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &IssuancePorts<'_, C, T, W>,
    operation: OperationId,
    row: StoredIssueJournal,
    rendition: &StoredRendition,
) -> Result<WorkingCopy>
where
    S: BusinessStore,
    W: WorkingCopies,
{
    let pdf = ports.blobs.get(&rendition.pdf_sha256)?;
    let issued = IssuedCopy {
        record: rendition.record,
        rendition: rendition.id,
        number: &row.provisional_number,
        pdf: &pdf,
        sha256: &rendition.pdf_sha256,
    };
    // The write makes folders and files: a revoked caller leaves it pending.
    let written = run.while_admitted(operation, || ports.copies.write(&issued))?;
    let written = match written {
        Ok(written) => written,
        // Trying again could not help.
        Err(reason @ (SkipReason::NoBusinessRoot | SkipReason::PathRefused)) => {
            run.step(operation, &[], |tx, ctx| {
                journal::advance(tx, row, JournalStage::Published, ctx.now)
            })?;
            return Ok(WorkingCopy::Skipped(reason));
        }
        Err(reason) => return Ok(WorkingCopy::Skipped(reason)),
    };
    run.step(operation, &[], |tx, ctx| {
        let entry = ports.copies.record(tx, written, ctx.ids, ctx.now)?;
        journal::advance(tx, row, JournalStage::Published, ctx.now)?;
        Ok(WorkingCopy::Published(entry))
    })
}
