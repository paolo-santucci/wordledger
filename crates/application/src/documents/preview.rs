//! Raster previews, which change nothing (AD-16). The data is read in one short
//! transaction and rendered with nothing held, by the worker, template and
//! snapshot builder an issue uses.

use std::collections::BTreeMap;

use wl_backend_api::{
    BackendError, CancelToken, CreditNoteId, DocumentTarget, DocumentType, InvoiceId, Language,
    OperationId, ParamValue, ParamValues, PreviewPages, PreviewRequest, PreviewSource, RecordKind,
    RecordRef, Result,
};

use super::facts::{self, InvoiceParts, SnapshotCodec};
use super::issuance::IssueTemplates;
use super::renditions::sheet::{Sheet, Subject, no_client};
use super::renditions::{
    self, DocumentPorts, Source, client_of, current_issuer, defaults, frozen_sheet, render_job,
    stored_sheet, template_files,
};
use super::{BlobStore, RecordKey, RenderOperation, RenderOutcome};
use crate::finance::invoices::DEFAULT_TERMS_DAYS;
use crate::finance::views::{currency, price_draft};
use crate::finance::{StoredClientFacts, credits};
use crate::runner::{Ctx, UseCase};
use crate::templates::TemplateFileRole;
use crate::{AccessGate, BusinessStore, Fingerprinter, ProfileLock};

/// The most pages one request renders.
const MAX_PAGES: u32 = 8;

/// Renders pages of a record, a stored rendition or a sample. It writes nothing
/// and allocates no number; a draft carries a draft marker instead.
pub fn preview<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    request: &PreviewRequest,
    cancel: &CancelToken,
) -> Result<PreviewPages> {
    let pages = request.first_page..=request.last_page;
    if *pages.start() == 0 || pages.is_empty() || pages.end() - pages.start() >= MAX_PAGES {
        return Err(BackendError::InvalidValue);
    }
    let Source { sheet, template } = run.read(OperationId::DocumentPreview, |tx, ctx| {
        match &request.source {
            PreviewSource::Record(record) => record_source(tx, ctx, ports, record, request),
            PreviewSource::Rendition(id) => {
                let row = renditions::rendition(tx, *id)?;
                let sheet = stored_sheet(tx, ports.blobs, ports.codec, &row)?;
                let client = client_of(tx, row.record)?;
                let version = request.template.or(Some(row.template_version));
                let template = renditions::resolve(
                    tx,
                    ports.templates,
                    &sheet,
                    request.language,
                    client,
                    version,
                )?;
                Ok(Source { sheet, template })
            }
            PreviewSource::Sample(doc_type) => sample_source(tx, ports, *doc_type, request),
        }
    })?;
    let params = parameters(defaults(&template), request.params.as_ref())?;
    let data_json = sheet.data_json(ports.codec, request.language)?;
    let (files, _) = template_files(ports.blobs, &sheet, &template)?;
    let operation = RenderOperation::Raster {
        first_page: request.first_page,
        last_page: request.last_page,
        pixels_per_pt: request.pixels_per_pt.clone(),
    };
    let job = render_job(
        ports.codec,
        &template,
        files,
        &data_json,
        &params,
        operation,
        sheet.today()?,
    )?;
    let output = ports.renderer.render(&job, cancel)?;
    match output.outcome {
        RenderOutcome::Raster { page_count, pages } => Ok(PreviewPages {
            page_count,
            draft: sheet.is_draft(),
            pages,
            warnings: output.warnings,
        }),
        RenderOutcome::Failed { failure, .. } => Err(failure.into()),
        _ => Err(BackendError::RenderFailed),
    }
}

/// The template defaults with the unsaved customization over them. A key the
/// template does not declare, or a value of another type, is refused.
fn parameters(
    mut values: BTreeMap<String, ParamValue>,
    changes: Option<&ParamValues>,
) -> Result<BTreeMap<String, ParamValue>> {
    for (key, value) in changes.into_iter().flatten() {
        let current = values.get_mut(key).ok_or(BackendError::InvalidValue)?;
        if std::mem::discriminant(current) != std::mem::discriminant(value) {
            return Err(BackendError::InvalidValue);
        }
        *current = value.clone();
    }
    Ok(values)
}

/// An issued invoice or credit note from its frozen facts, a draft as it would
/// be issued today, and any other record as it is now. A client record is its
/// price list unless the request names the account statement.
fn record_source<Tx>(
    tx: &mut Tx,
    ctx: &Ctx,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    record: &RecordRef,
    request: &PreviewRequest,
) -> Result<Source>
where
    Tx: crate::finance::settlement::SettlementTx
        + crate::WorkTx
        + crate::QuoteTx
        + crate::PricingTx
        + crate::NumberingTx
        + crate::DocumentStoreTx,
{
    let key = RecordKey {
        kind: record.kind,
        id: record.id,
    };
    let language = request.language;
    let sheet = match record.kind {
        RecordKind::Invoice | RecordKind::CreditNote => {
            match renditions::facts_of_issued(tx, key)? {
                Some(facts) => frozen_sheet(tx, ports.blobs, ports.codec, &facts)?,
                None => draft_sheet(tx, ctx, ports.blobs, key, language)?.into_draft(),
            }
        }
        kind => {
            let doc_type = match kind {
                RecordKind::Quote => DocumentType::Quotation,
                RecordKind::Project => DocumentType::ProjectConfirmation,
                RecordKind::Job => DocumentType::JobConfirmation,
                RecordKind::Payment => DocumentType::PaymentSummary,
                RecordKind::Refund => DocumentType::RefundSummary,
                RecordKind::Client | RecordKind::Issuer => {
                    request.doc_type.unwrap_or(DocumentType::PriceList)
                }
                _ => return Err(BackendError::InvalidValue),
            };
            let subject = Subject {
                record,
                doc_type,
                period: request.period,
                language,
                issuer: current_issuer(tx, ports.blobs)?,
            };
            Sheet::current(tx, ctx, subject)?
        }
    };
    let client = client_of(tx, key)?;
    let template = renditions::resolve(
        tx,
        ports.templates,
        &sheet,
        language,
        client,
        request.template,
    )?;
    Ok(Source { sheet, template })
}

fn draft_sheet<Tx>(
    tx: &mut Tx,
    ctx: &Ctx,
    blobs: &dyn BlobStore,
    key: RecordKey,
    language: Language,
) -> Result<Sheet>
where
    Tx: crate::finance::settlement::SettlementTx + crate::NumberingTx + crate::DocumentStoreTx,
{
    let issuer = current_issuer(tx, blobs)?;
    if key.kind == RecordKind::CreditNote {
        let id = CreditNoteId(key.id);
        return credits::draft_printed(tx, id, ctx.today, language, issuer).map(Sheet::Printed);
    }
    let id = InvoiceId(key.id);
    let invoice = tx.invoice(id)?.ok_or(BackendError::NotFound)?;
    let lines = tx.invoice_lines(id)?;
    let entered = tx.components(DocumentTarget::Invoice(id))?;
    let priced = price_draft(tx, &invoice, &lines, &entered)?;
    let client = tx
        .client(invoice.client)?
        .ok_or(BackendError::DatasetDamaged)?;
    let terms = client.payment_terms_days.unwrap_or(DEFAULT_TERMS_DAYS);
    let due_on = match invoice.due_on {
        Some(entered) => entered,
        None => ctx
            .today
            .checked_add_days(i64::from(terms))
            .ok_or(BackendError::ArithmeticOverflow)?,
    };
    let facts_of_client = StoredClientFacts {
        name: client.name,
        company: client.company,
        address: client.address,
        country: client.country,
        vat_id: client.vat_id,
        tax_code: client.tax_code,
        payment_terms_days: client.payment_terms_days.map(i64::from),
    };
    let figures = &priced.figures;
    let printed = facts::invoice(
        issuer,
        InvoiceParts {
            language,
            number: String::new(),
            issue_on: ctx.today,
            due_on,
            client: &facts_of_client,
            lines: &lines,
            figures: facts::Figures {
                currency: currency(&invoice.currency)?,
                components: &priced.components,
                net_minor: figures.net.minor(),
                tax_total_minor: figures.tax_total.minor(),
                total_minor: figures.total.minor(),
                // A draft has no exchange rate yet.
                base_total: None,
                fx: None,
            },
            notes: invoice.notes,
        },
    )?;
    Ok(Sheet::Printed(printed))
}

/// The sample snapshot of the chosen or global default template.
fn sample_source<Tx>(
    tx: &mut Tx,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    doc_type: DocumentType,
    request: &PreviewRequest,
) -> Result<Source>
where
    Tx: crate::DocumentStoreTx,
{
    let template = ports.templates.resolve(
        tx,
        &super::issuance::TemplateRequest {
            doc_type,
            schema_major: wl_backend_api::snapshot::SCHEMA_MAJOR,
            language: request.language,
            client: no_client(),
            explicit: request.template,
        },
    )?;
    let sample = tx
        .version_files(template.version)?
        .into_iter()
        .find(|file| file.role == TemplateFileRole::Sample)
        .ok_or(BackendError::TemplateInvalid)?;
    let sheet = Sheet::decode(ports.codec, doc_type, &ports.blobs.get(&sample.sha256)?)?;
    Ok(Source { sheet, template })
}
