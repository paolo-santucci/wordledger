//! CSV and JSON export of the reports (FR-45). CSV text that a spreadsheet
//! would evaluate is neutralized here; numbers are never altered, and an
//! unavailable value is an empty cell with its status beside it (OQ-50).

use wl_backend_api::{
    AccountEntry, Amount, Availability, BackendError, ExportDocument, ExportFormat, ExportRequest,
    FinanceFlag, OperationId, RecordKind, RecordRef, ReportKind, Result, Serialize,
    UnavailableReason, ValuationRate, ValuationRateSource,
};
use wl_domain::{CivilDate, CodeSet, UtcTimestamp};

use crate::runner::{Ctx, UseCase};
use crate::{AccessGate, BusinessStore, CsvRenderer, Fingerprinter, ProfileLock};

use super::accounts::{self, Statement};
use super::reports::{self, Realized, ReportTx};
use super::views::ALLOCATION_POLICY;

/// The JSON form of a report. This crate has no serializer of its own.
pub trait ReportCodec: Send + Sync {
    /// One object with the report, every entry it lists, the policy version and
    /// when it was generated. Stored text is never altered.
    fn report_json<R, E>(
        &self,
        policy: &str,
        generated_at: UtcTimestamp,
        report: &R,
        entries: &[E],
    ) -> Result<String>
    where
        R: Serialize + ?Sized,
        E: Serialize;
}

/// Renders a report under `op`, which is `finance.export` or
/// `finance.save_export`.
pub fn export<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    op: OperationId,
    codec: &impl ReportCodec,
    renderer: &(impl CsvRenderer + ?Sized),
    request: &ExportRequest,
) -> Result<ExportDocument> {
    if !matches!(
        op,
        OperationId::FinanceExport | OperationId::FinanceSaveExport
    ) {
        return Err(BackendError::Unsupported);
    }
    run.read(op, |tx, ctx| {
        let report = gather(tx, ctx, &request.report)?;
        let (media_type, extension, content) = match request.format {
            ExportFormat::Csv => ("text/csv", "csv", renderer.render_csv(&report.table()?)?),
            ExportFormat::Json => ("application/json", "json", report.json(codec, ctx.now)?),
        };
        Ok(ExportDocument {
            file_name: format!("{}.{extension}", report.stem()),
            media_type: media_type.to_owned(),
            content,
            policy: ALLOCATION_POLICY.to_owned(),
            generated_at: ctx.now,
        })
    })
}

/// A report read whole: an export is never paged or truncated.
enum Report {
    Account(Box<Statement>),
    Summary(Box<wl_backend_api::FinancialSummaryView>),
    RealizedFx(wl_backend_api::SummaryQuery, Vec<Realized>),
    Valuation(Box<wl_backend_api::ValuationView>),
}

fn gather(tx: &mut impl ReportTx, ctx: &Ctx, kind: &ReportKind) -> Result<Report> {
    Ok(match kind {
        ReportKind::Account(query) => {
            Report::Account(Box::new(accounts::statement(tx, ctx, query)?))
        }
        ReportKind::Summary(query) => Report::Summary(Box::new(reports::summary_of(tx, query)?)),
        ReportKind::RealizedFx(query) => {
            Report::RealizedFx(query.clone(), reports::realized_rows(tx, query)?)
        }
        ReportKind::Valuation(query) => {
            Report::Valuation(Box::new(reports::valuation_of(tx, query)?))
        }
    })
}

impl Report {
    fn stem(&self) -> String {
        let period = |from: CivilDate, to: CivilDate| format!("{from}_{to}");
        match self {
            Self::Account(statement) => format!(
                "account-{}-{}",
                statement.client.code.as_str(),
                statement.view.as_of
            ),
            Self::Summary(view) => format!("summary-{}", period(view.from, view.to)),
            Self::RealizedFx(query, _) => {
                format!("realized-fx-{}", period(query.from, query.to))
            }
            Self::Valuation(view) => format!("valuation-{}", view.totals.as_of),
        }
    }

    fn json(&self, codec: &impl ReportCodec, at: UtcTimestamp) -> Result<String> {
        match self {
            Self::Account(statement) => {
                let entries: Vec<&AccountEntry> =
                    statement.entries.iter().map(|(_, entry)| entry).collect();
                codec.report_json(ALLOCATION_POLICY, at, &statement.view, &entries)
            }
            Self::Summary(view) => {
                codec.report_json(ALLOCATION_POLICY, at, view.as_ref(), &[(); 0])
            }
            Self::RealizedFx(query, rows) => {
                let entries: Vec<_> = rows.iter().map(|row| &row.row).collect();
                codec.report_json(ALLOCATION_POLICY, at, query, &entries)
            }
            Self::Valuation(view) => {
                codec.report_json(ALLOCATION_POLICY, at, &view.totals, &view.positions)
            }
        }
    }

    fn table(&self) -> Result<Vec<Vec<String>>> {
        Ok(match self {
            Self::Account(statement) => account_table(statement),
            Self::Summary(view) => summary_table(view),
            Self::RealizedFx(_, rows) => realized_table(rows),
            Self::Valuation(view) => valuation_table(view),
        })
    }
}

/// A text cell: one a spreadsheet would evaluate gets a leading quote.
fn text(value: impl Into<String>) -> String {
    let value = value.into();
    if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value
    }
}

/// A numeric or date cell, written as it is.
fn number(value: impl ToString) -> String {
    value.to_string()
}

fn empty() -> String {
    String::new()
}

fn reason_code(reason: UnavailableReason) -> &'static str {
    match reason {
        UnavailableReason::NetOnlyMovement => "net_only_movement",
        UnavailableReason::LegacyWithoutRate => "legacy_without_rate",
        UnavailableReason::NoValuationRate => "no_valuation_rate",
        UnavailableReason::UnknownCurrency => "unknown_currency",
        UnavailableReason::NotApplicable => "not_applicable",
    }
}

/// The amount cell and the status cell of a value that may be unknown.
fn known(value: &Availability<Amount>) -> [String; 2] {
    match value {
        Availability::Available(amount) => [number(&amount.amount), text("available")],
        Availability::Unavailable(reason) => [empty(), text(reason_code(*reason))],
    }
}

fn optional(value: Option<&Amount>) -> String {
    value.map_or_else(empty, |amount| number(&amount.amount))
}

fn header(names: &[&str]) -> Vec<Vec<String>> {
    vec![names.iter().map(|name| (*name).to_owned()).collect()]
}

fn kind_code(kind: RecordKind) -> String {
    text(kind.code())
}

fn record_code(record: &RecordRef) -> [String; 2] {
    [
        text(record.code.clone().unwrap_or_default()),
        text(record.number.clone().unwrap_or_default()),
    ]
}

fn flag_code(flag: FinanceFlag) -> &'static str {
    match flag {
        FinanceFlag::LegacyRecord => "legacy_record",
        FinanceFlag::MissingRate => "missing_rate",
        FinanceFlag::DuplicateBilling => "duplicate_billing",
        FinanceFlag::BilledWhileCancelled => "billed_while_cancelled",
        FinanceFlag::LegacyPaidStatus => "legacy_paid_status",
        FinanceFlag::IncompleteMovement => "incomplete_movement",
        FinanceFlag::UnknownCode => "unknown_code",
    }
}

fn account_table(statement: &Statement) -> Vec<Vec<String>> {
    let view = &statement.view;
    let mut rows = header(&[
        "section",
        "client_code",
        "client_name",
        "as_of",
        "record_kind",
        "record",
        "number",
        "date",
        "currency",
        "open_receivable",
        "overdue",
        "unallocated_cash",
        "unrefunded_credit",
        "base_currency",
        "base_open_receivable",
        "base_unrefunded_credit",
        "amount",
        "amount_status",
        "base_amount",
        "base_status",
        "open",
        "flags",
        "complete",
        "policy",
    ]);
    let lead = |section: &str| {
        vec![
            text(section),
            text(statement.client.code.as_str()),
            text(statement.client.name.as_str()),
            number(view.as_of),
        ]
    };
    for balance in &view.balances {
        let mut row = lead("balance");
        row.extend([empty(), empty(), empty(), empty(), text(&*balance.currency)]);
        row.extend([
            number(&balance.open_receivable.amount),
            number(&balance.overdue.amount),
            number(&balance.unallocated_cash.amount),
            number(&balance.unrefunded_credit.amount),
            text(&*view.base_currency),
            number(&balance.base_open_receivable.amount),
            number(&balance.base_unrefunded_credit.amount),
        ]);
        row.extend([empty(), empty(), empty(), empty(), empty(), empty()]);
        row.extend([number(balance.complete), text(ALLOCATION_POLICY)]);
        rows.push(row);
    }
    for (_, entry) in &statement.entries {
        let currency = match &entry.native {
            Availability::Available(amount) => amount.currency.as_str(),
            Availability::Unavailable(_) => "",
        };
        let flags: Vec<_> = entry.flags.iter().copied().map(flag_code).collect();
        let mut row = lead("entry");
        row.push(kind_code(entry.record.kind));
        row.extend(record_code(&entry.record));
        row.extend([number(entry.date), text(currency)]);
        row.extend([empty(), empty(), empty(), empty()]);
        row.extend([text(&*view.base_currency), empty(), empty()]);
        row.extend(known(&entry.native));
        row.extend(known(&entry.base));
        row.extend([
            optional(entry.open.as_ref()),
            text(flags.join(" ")),
            number(view.complete),
            text(ALLOCATION_POLICY),
        ]);
        rows.push(row);
    }
    rows
}

fn summary_table(view: &wl_backend_api::FinancialSummaryView) -> Vec<Vec<String>> {
    let mut rows = header(&[
        "figure", "scope", "currency", "amount", "status", "complete", "from", "to", "policy",
    ]);
    let mut add = |name: &str, scope: &str, currency: &str, value: [String; 2], complete| {
        let [amount, status] = value;
        rows.push(vec![
            text(name),
            text(scope),
            text(currency),
            amount,
            status,
            number(complete),
            number(view.from),
            number(view.to),
            text(view.policy.as_str()),
        ]);
    };
    let figures = [
        ("net_turnover", &view.net_turnover),
        ("gross_receipts", &view.gross_receipts),
        ("net_receipts", &view.net_receipts),
        ("refunds", &view.refunds),
        ("bank_fees", &view.bank_fees),
        ("non_cash_adjustments", &view.non_cash_adjustments),
        ("realized_gains", &view.realized_gains),
        ("realized_losses", &view.realized_losses),
        ("realized_net", &view.realized_net),
        ("credit_rounding_residual", &view.credit_rounding_residual),
    ];
    for (name, figure) in figures {
        for amount in &figure.by_currency {
            let value = [number(&amount.amount), text("available")];
            add(name, "native", &amount.currency, value, figure.complete);
        }
        let base = known(&figure.base);
        add(name, "base", &view.base_currency, base, figure.complete);
    }
    let potential = &view.potential;
    for exposure in &potential.by_currency {
        add(
            "potential",
            "native",
            &exposure.currency,
            known(&exposure.potential),
            potential.complete,
        );
    }
    add(
        "potential",
        "base",
        &view.base_currency,
        known(&potential.potential),
        potential.complete,
    );
    rows
}

fn realized_table(rows: &[Realized]) -> Vec<Vec<String>> {
    let mut table = header(&[
        "settlement",
        "kind",
        "cause",
        "effective_on",
        "seq",
        "client",
        "document_kind",
        "document_code",
        "document_number",
        "movement_code",
        "document_currency",
        "document_rate",
        "document_rate_on",
        "movement_rate",
        "movement_rate_on",
        "base_currency",
        "amount",
        "status",
        "policy",
        "movement_currency",
    ]);
    for realized in rows {
        let Realized { row, seq, .. } = realized;
        let cause = match row.cause {
            wl_backend_api::RealizedCause::Posting => "posting",
            wl_backend_api::RealizedCause::Conguaglio => "conguaglio",
            wl_backend_api::RealizedCause::Reversal => "reversal",
        };
        let rates = [&row.document_rate, &row.movement_rate];
        // Every snapshot converts into the same base currency.
        let base = rates
            .iter()
            .find_map(|rate| rate.as_ref())
            .map_or("", |rate| &rate.base_currency);
        let mut cells = vec![
            text(row.settlement.0.to_string()),
            text(row.kind.code()),
            text(cause),
            number(row.effective_on),
            number(seq),
            text(row.client.0.to_string()),
            kind_code(row.document.kind),
        ];
        cells.extend(record_code(&row.document));
        cells.push(text(
            row.movement
                .as_ref()
                .and_then(|movement| movement.code.clone())
                .unwrap_or_default(),
        ));
        cells.push(text(&*realized.document_currency));
        for rate in rates {
            cells.push(rate.as_ref().map_or_else(empty, |rate| number(&rate.rate)));
            cells.push(
                rate.as_ref()
                    .map_or_else(empty, |rate| number(rate.rate_on)),
            );
        }
        cells.push(text(base));
        cells.extend(known(&row.amount));
        cells.push(text(row.policy.as_str()));
        cells.push(text(realized.movement_currency.clone().unwrap_or_default()));
        table.push(cells);
    }
    table
}

fn rate_cells(rate: Option<&ValuationRate>) -> [String; 3] {
    let Some(rate) = rate else {
        return [empty(), empty(), empty()];
    };
    let source = match rate.source {
        ValuationRateSource::Catalogue(_) => "catalogue",
        ValuationRateSource::Override => "override",
    };
    [
        number(&rate.rate),
        rate.rate_on.map_or_else(empty, number),
        text(source),
    ]
}

fn valuation_table(view: &wl_backend_api::ValuationView) -> Vec<Vec<String>> {
    let mut rows = header(&[
        "record_kind",
        "record",
        "number",
        "position",
        "currency",
        "exposure",
        "base_currency",
        "historical_base",
        "rate",
        "rate_on",
        "rate_source",
        "current_base",
        "current_base_status",
        "potential",
        "potential_status",
        "as_of",
        "complete",
        "policy",
    ]);
    for position in &view.positions {
        let kind = match position.kind {
            wl_backend_api::PositionKind::Receivable => "receivable",
            wl_backend_api::PositionKind::RefundableCredit => "refundable_credit",
        };
        let mut row = vec![kind_code(position.record.kind)];
        row.extend(record_code(&position.record));
        row.extend([
            text(kind),
            text(position.currency.as_str()),
            number(&position.native_exposure.amount),
            text(position.historical_base.currency.as_str()),
            number(&position.historical_base.amount),
        ]);
        row.extend(rate_cells(position.rate.as_ref()));
        row.extend(known(&position.current_base));
        row.extend(known(&position.potential));
        row.extend([
            number(view.totals.as_of),
            number(view.totals.complete),
            text(ALLOCATION_POLICY),
        ]);
        rows.push(row);
    }
    rows
}
