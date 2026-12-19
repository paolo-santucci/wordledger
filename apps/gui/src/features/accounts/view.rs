//! The client account (V53), the fixed summaries (V89), realized FX (V114) and
//! potential FX (V115, V116). Every figure is the one the backend sent: native
//! and base amounts stay apart, and coverage is told in words.
// <!-- CANON GAP: V53, V89, V114 and V115 are reached from the client records
// and the overview; here they are four sections of one module, and an account
// entry has no link to its record, as a module cannot open another's record. -->
// <!-- CANON GAP: C44 draws each figure as a card; eleven separate figures with
// native amounts and coverage are C84 label and value rows instead. -->
// <!-- CANON GAP: V89 names outstanding and expenses, V114 splits gains into
// payment and refund ones and V115 lets the rate be typed; the summary has no
// such figure and the rates come from the catalogue only. -->
// <!-- CANON GAP: no file dialog exists, so the export path is typed, as a
// backup destination is. The printable statement of V132 is not built. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_decimal};
use wl_backend_api::{
    AccountEntry, Amount, CivilDate, ClientAccountView, CurrencyExposure, ExportFormat,
    FieldReason, Figure, FinanceFlag, FinancialSummaryView, Language, PositionKind, RealizedCause,
    RealizedFxRow, RecordKind, RecordRef, ValuationPosition, ValuationRate, ValuationRateSource,
    ValuationView,
};

use super::model::{Intent, Model, Tab, period_refusal};
use crate::features::{Context, Feature};
use crate::forms::flow::{failed, figure, shown_date};
use crate::i18n::Catalog;
use crate::widgets::amount::{amount, available, gain_or_loss};
use crate::widgets::form::{self, Field};
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::{self, Tone};

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let mut intents = Vec::new();
        ui.heading(texts.tr("accounts.title"));
        sections(ui, self.tab, texts, &mut intents);
        client(ui, self, texts, &mut intents);
        filters(ui, self, texts, &mut intents);
        ui.add_space(SECTION_GAP);
        match self.tab {
            Tab::Account => account(ui, self, texts, &mut intents),
            Tab::Summary => summary(ui, self, texts, &mut intents),
            Tab::Realized => realized(ui, self, texts, &mut intents),
            Tab::Valuation => valuation(ui, self, texts, &mut intents),
        }
        let title = texts.tr("accounts.client.choose");
        if let Some(event) = self.picker.show(ui.ctx(), title, None, texts) {
            intents.push(Intent::Picker(event));
        }
        if !intents.is_empty() {
            ui.ctx().request_repaint();
        }
        for intent in intents {
            self.act(intent, cx);
        }
    }

    /// Nothing is typed into a record here, so there is no draft to keep.
    fn invalidate(&mut self) {
        self.invalidate_reports();
        self.picker = Default::default();
    }
}

fn sections(ui: &mut egui::Ui, open: Tab, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    ui.horizontal_wrapped(|ui| {
        for (tab, name) in [
            (Tab::Account, "accounts.tab.account"),
            (Tab::Summary, "accounts.tab.summary"),
            (Tab::Realized, "accounts.tab.realized"),
            (Tab::Valuation, "accounts.tab.valuation"),
        ] {
            if ui.selectable_label(open == tab, texts.tr(name)).clicked() {
                intents.push(Intent::Show(tab));
            }
        }
    });
}

fn client(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let every = match model.tab {
        Tab::Account => "accounts.client.required",
        _ => "accounts.client.all",
    };
    let name = model.client.as_ref().map(|(_, name)| name.as_str());
    let name = name.unwrap_or_else(|| texts.tr(every));
    figure(ui, texts.tr("accounts.field.client"), name);
    ui.horizontal(|ui| {
        if ui.button(texts.tr("accounts.client.choose")).clicked() {
            intents.push(Intent::ChooseClient);
        }
        if model.tab != Tab::Account
            && model.client.is_some()
            && ui.button(texts.tr("accounts.client.clear")).clicked()
        {
            intents.push(Intent::AllClients);
        }
    });
}

fn date_field(
    ui: &mut egui::Ui,
    label: &'static str,
    required: bool,
    error: Option<FieldReason>,
    value: &mut String,
    texts: &'static Catalog,
) {
    let field = Field {
        label: texts.tr(label),
        required,
        error,
        focus: false,
    };
    form::date(ui, field, value, texts);
}

fn filters(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let mut ask = "accounts.show";
    match model.tab {
        Tab::Account => {
            let error = model.refusals.account_on;
            let entry = &mut model.entries.account_on;
            date_field(ui, "accounts.field.as_of", false, error, entry, texts);
        }
        Tab::Summary | Tab::Realized => {
            let report = match model.tab {
                Tab::Summary => &model.summary,
                _ => &model.realized,
            };
            let refused = period_refusal(report.reply.failure());
            let error = model.refusals.from;
            let entry = &mut model.entries.from;
            date_field(ui, "accounts.field.from", true, error, entry, texts);
            let error = model.refusals.to.or(refused);
            let entry = &mut model.entries.to;
            date_field(ui, "accounts.field.to", true, error, entry, texts);
        }
        Tab::Valuation => {
            ask = "accounts.refresh";
            let error = model.refusals.valued_on;
            let entry = &mut model.entries.valued_on;
            date_field(ui, "accounts.field.valued_on", true, error, entry, texts);
        }
    }
    let ready = model.tab != Tab::Account || model.client.is_some();
    let button = egui::Button::new(texts.tr(ask));
    if ui.add_enabled(ready, button).clicked() {
        intents.push(Intent::Ask);
    }
}

/// The report once it is here; its loading or failure instead until then.
fn arrived<'a, V>(
    ui: &mut egui::Ui,
    reply: &'a Remote<V>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) -> Option<&'a V> {
    if reply.is_loading() {
        state::show(ui, Panel::Loading, None, texts);
    }
    if let Some(failure) = reply.failure()
        && period_refusal(Some(failure)).is_none()
        && state::error(ui, failure, texts) == Some(PanelAction::Retry)
    {
        intents.push(Intent::Retry);
    }
    reply.value()
}

fn coverage(ui: &mut egui::Ui, complete: bool, texts: &'static Catalog) {
    let (tone, text) = if complete {
        (Tone::Success, "accounts.coverage.complete")
    } else {
        (Tone::Warning, "accounts.coverage.incomplete")
    };
    status::label(ui, tone, texts.tr(text));
}

/// C37 for a file: the format, the path and what became of the last try.
fn export(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.add_space(SECTION_GAP);
    ui.horizontal(|ui| {
        for (format, name) in [
            (ExportFormat::Csv, "accounts.export.csv"),
            (ExportFormat::Json, "accounts.export.json"),
        ] {
            let chosen = model.format == format;
            if ui.radio(chosen, texts.tr(name)).clicked() {
                intents.push(Intent::Format(format));
            }
        }
    });
    let field = Field {
        label: texts.tr("accounts.field.path"),
        required: true,
        error: model.refusals.path,
        focus: false,
    };
    form::text(ui, field, &mut model.entries.path, texts);
    let idle = !model.export.is_loading();
    let button = egui::Button::new(texts.tr("accounts.export"));
    if ui.add_enabled(idle, button).clicked() {
        intents.push(Intent::Export);
    }
    if !idle {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
    }
    if let Some(saved) = model.export.value() {
        let bytes = saved.bytes.to_string();
        let args = [("file", saved.file_name.as_str()), ("bytes", &bytes)];
        status::label(
            ui,
            Tone::Neutral,
            &texts.tr_args("accounts.export.saved", &args),
        );
    }
    if let Some(failure) = model.export.failure() {
        status::label(ui, Tone::Warning, texts.tr("accounts.export.failed"));
        // The general words of a refused destination speak of backups.
        match failure.detail(texts) {
            Some(detail) => {
                ui.label(detail);
            }
            None => failed(ui, failure, texts),
        }
    }
    ui.add_space(SECTION_GAP);
}

fn is_left(amount: &Amount) -> bool {
    amount
        .amount
        .bytes()
        .any(|digit| matches!(digit, b'1'..=b'9'))
}

fn kind_word(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::CreditNote => "accounts.kind.credit_note",
        RecordKind::Payment => "accounts.kind.payment",
        RecordKind::Refund => "accounts.kind.refund",
        RecordKind::Settlement => "accounts.kind.adjustment",
        RecordKind::LegacyInvoice => "accounts.kind.legacy_invoice",
        RecordKind::LegacyPayment => "accounts.kind.legacy_payment",
        _ => "accounts.kind.invoice",
    }
}

/// The number of a record, else its code, else what it is.
fn name_of(record: &RecordRef, texts: &'static Catalog) -> String {
    let name = record.number.as_ref().or(record.code.as_ref());
    name.cloned()
        .unwrap_or_else(|| texts.tr(kind_word(record.kind)).to_owned())
}

fn flag_word(flag: FinanceFlag) -> &'static str {
    match flag {
        FinanceFlag::LegacyRecord => "accounts.flag.legacy_record",
        FinanceFlag::MissingRate => "accounts.flag.missing_rate",
        FinanceFlag::IncompleteMovement => "accounts.flag.incomplete_movement",
        FinanceFlag::UnknownCode
        | FinanceFlag::DuplicateBilling
        | FinanceFlag::BilledWhileCancelled
        | FinanceFlag::LegacyPaidStatus => "accounts.flag.needs_review",
    }
}

/// A grid that only reads: its one event is the next page.
#[allow(clippy::too_many_arguments, reason = "one call per list view")]
fn read_only_grid<T>(
    ui: &mut egui::Ui,
    id: &str,
    columns: &[Column],
    list: &PagedList<T>,
    row: impl Fn(&T) -> Row,
    more: Intent,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let rows = list.rows();
    let at = |index: usize| row(&rows[index]);
    let event = grid::show(
        ui,
        id,
        columns,
        rows.len(),
        None,
        list.has_more(),
        at,
        texts,
    );
    if event == Some(GridEvent::More) {
        intents.push(more);
    }
}

/// The panel of a list without rows, or its failure above the rows kept.
fn list_state<T>(
    ui: &mut egui::Ui,
    list: &PagedList<T>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) -> bool {
    if let Some(panel) = list.panel().filter(|panel| *panel != Panel::NoData) {
        if state::show(ui, panel, None, texts) == Some(PanelAction::Retry) {
            intents.push(Intent::Retry);
        }
        return false;
    }
    if let Some(failure) = list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::Retry);
    }
    !list.rows().is_empty()
}

fn has_nothing(view: &ClientAccountView) -> bool {
    let counts = &view.counts;
    let records = [
        counts.invoices,
        counts.credit_notes,
        counts.payments,
        counts.refunds,
        counts.adjustments,
    ];
    view.complete && view.balances.is_empty() && records.iter().all(|count| *count == 0)
}

fn account(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let language = model.language();
    let Some(view) = arrived(ui, &model.account.reply, texts, intents) else {
        return;
    };
    let empty = has_nothing(view);
    figure(
        ui,
        texts.tr("accounts.field.as_of"),
        &shown_date(view.as_of, language),
    );
    figure(ui, texts.tr("accounts.field.base"), &view.base_currency);
    if empty {
        state::show(ui, Panel::NoData, None, texts);
    } else {
        coverage(ui, view.complete, texts);
        for balance in &view.balances {
            ui.add_space(SECTION_GAP);
            ui.strong(&balance.currency);
            for (label, value) in [
                ("accounts.figure.open_receivable", &balance.open_receivable),
                ("accounts.figure.overdue", &balance.overdue),
                (
                    "accounts.figure.unallocated_cash",
                    &balance.unallocated_cash,
                ),
                (
                    "accounts.figure.unrefunded_credit",
                    &balance.unrefunded_credit,
                ),
                (
                    "accounts.figure.base_open_receivable",
                    &balance.base_open_receivable,
                ),
                (
                    "accounts.figure.base_unrefunded_credit",
                    &balance.base_unrefunded_credit,
                ),
            ] {
                figure(ui, texts.tr(label), &amount(value, language));
            }
            coverage(ui, balance.complete, texts);
        }
        ui.add_space(SECTION_GAP);
        let counts = &view.counts;
        for (label, count) in [
            ("accounts.count.invoices", counts.invoices),
            ("accounts.count.credit_notes", counts.credit_notes),
            ("accounts.count.payments", counts.payments),
            ("accounts.count.refunds", counts.refunds),
            ("accounts.count.adjustments", counts.adjustments),
        ] {
            figure(ui, texts.tr(label), &count.to_string());
        }
    }
    export(ui, model, texts, intents);
    if list_state(ui, &model.activity, texts, intents) {
        activity(ui, model, texts, intents);
    }
}

fn entry_row(entry: &AccountEntry, language: Language, texts: &'static Catalog) -> Row {
    let flags: Vec<&str> = entry
        .flags
        .iter()
        .map(|flag| texts.tr(flag_word(*flag)))
        .collect();
    let open = entry.open.as_ref();
    let cells = [
        name_of(&entry.record, texts),
        texts.tr(kind_word(entry.record.kind)).to_owned(),
        shown_date(entry.date, language),
        available(&entry.native, language),
        available(&entry.base, language),
        open.map_or_else(|| "—".to_owned(), |open| amount(open, language)),
    ];
    if flags.is_empty() {
        Row::new(cells)
    } else {
        Row::new(cells).status(Tone::Warning, flags.join(" · "))
    }
}

fn activity(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let columns = [
        Column::text(texts.tr("accounts.column.record"), 136.0),
        Column::text(texts.tr("accounts.column.type"), 136.0),
        Column::text(texts.tr("accounts.column.date"), 112.0),
        Column::number(texts.tr("accounts.column.amount"), 136.0),
        Column::number(texts.tr("accounts.column.base"), 136.0),
        Column::number(texts.tr("accounts.column.open"), 136.0),
        Column::text(texts.tr("accounts.column.notes"), 280.0),
    ];
    let language = model.language();
    let row = |entry: &AccountEntry| entry_row(entry, language, texts);
    let more = Intent::MoreActivity;
    read_only_grid(
        ui,
        "account-activity",
        &columns,
        &model.activity,
        row,
        more,
        texts,
        intents,
    );
}

/// One figure of a period: the base value, then each currency on its own.
fn period_figure(
    ui: &mut egui::Ui,
    label: &'static str,
    value: &Figure,
    signed: bool,
    language: Language,
    texts: &'static Catalog,
) {
    let base = if signed {
        gain_or_loss(&value.base, language)
    } else {
        available(&value.base, language)
    };
    figure(ui, texts.tr(label), &base);
    if !value.by_currency.is_empty() {
        let natives: Vec<String> = value
            .by_currency
            .iter()
            .map(|native| amount(native, language))
            .collect();
        figure(ui, texts.tr("accounts.figure.native"), &natives.join(" · "));
    }
    if !value.complete {
        coverage(ui, false, texts);
    }
}

fn summary(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let language = model.language();
    let Some(view) = arrived(ui, &model.summary.reply, texts, intents) else {
        return;
    };
    period(ui, view, language, texts);
    coverage(ui, view.complete, texts);
    for (label, value, signed) in [
        ("accounts.figure.net_turnover", &view.net_turnover, false),
        (
            "accounts.figure.gross_receipts",
            &view.gross_receipts,
            false,
        ),
        ("accounts.figure.net_receipts", &view.net_receipts, false),
        ("accounts.figure.refunds", &view.refunds, false),
        ("accounts.figure.bank_fees", &view.bank_fees, false),
        (
            "accounts.figure.non_cash",
            &view.non_cash_adjustments,
            false,
        ),
        ("accounts.figure.realized_gains", &view.realized_gains, true),
        (
            "accounts.figure.realized_losses",
            &view.realized_losses,
            true,
        ),
        ("accounts.figure.realized_net", &view.realized_net, true),
        (
            "accounts.figure.rounding",
            &view.credit_rounding_residual,
            false,
        ),
    ] {
        period_figure(ui, label, value, signed, language, texts);
    }
    ui.add_space(SECTION_GAP);
    let totals = &view.potential;
    figure(
        ui,
        texts.tr("accounts.figure.potential"),
        &gain_or_loss(&totals.potential, language),
    );
    covered(ui, totals.valued, totals.unavailable, texts);
    coverage(ui, totals.complete, texts);
    currencies(ui, &totals.by_currency, language, texts);
    export(ui, model, texts, intents);
}

fn period(
    ui: &mut egui::Ui,
    view: &FinancialSummaryView,
    language: Language,
    texts: &'static Catalog,
) {
    let shown = |on: CivilDate| shown_date(on, language);
    let range = format!("{} – {}", shown(view.from), shown(view.to));
    figure(ui, texts.tr("accounts.field.period"), &range);
    figure(ui, texts.tr("accounts.field.base"), &view.base_currency);
}

fn covered(ui: &mut egui::Ui, valued: u32, missing: u32, texts: &'static Catalog) {
    let (valued, missing) = (valued.to_string(), missing.to_string());
    let args = [("valued", valued.as_str()), ("missing", &missing)];
    figure(
        ui,
        texts.tr("accounts.field.coverage"),
        &texts.tr_args("accounts.valuation.counts", &args),
    );
}

fn rate_text(rate: Option<&ValuationRate>, language: Language, texts: &'static Catalog) -> String {
    let Some(rate) = rate else {
        return texts.tr("shell.value.unavailable").to_owned();
    };
    let format = RegionalFormat::for_language(language);
    let value = format_decimal(format, &rate.rate).unwrap_or_else(|_| rate.rate.clone());
    let source = match rate.source {
        ValuationRateSource::Catalogue(_) => "accounts.rate.catalogue",
        ValuationRateSource::Override => "accounts.rate.override",
    };
    let on = rate.rate_on.map(|on| shown_date(on, language));
    let words = [Some(value), on, Some(texts.tr(source).to_owned())];
    words.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// What is exposed in each currency, never added across currencies.
fn currencies(
    ui: &mut egui::Ui,
    exposures: &[CurrencyExposure],
    language: Language,
    texts: &'static Catalog,
) {
    for exposure in exposures {
        ui.add_space(SECTION_GAP);
        ui.strong(&exposure.currency);
        for (label, value) in [
            ("accounts.figure.receivable", &exposure.receivable),
            ("accounts.figure.refundable", &exposure.refundable),
        ] {
            figure(ui, texts.tr(label), &amount(value, language));
        }
        let rate = rate_text(exposure.rate.as_ref(), language, texts);
        figure(ui, texts.tr("accounts.field.rate"), &rate);
        figure(
            ui,
            texts.tr("accounts.figure.potential"),
            &gain_or_loss(&exposure.potential, language),
        );
    }
}

/// V116: what cannot be valued, on which date and how much it is.
fn missing_rates(
    ui: &mut egui::Ui,
    view: &ValuationView,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let totals = &view.totals;
    let mut missing = totals.by_currency.iter().filter(|e| e.rate.is_none());
    let Some(first) = missing.next() else {
        return;
    };
    ui.add_space(SECTION_GAP);
    status::label(ui, Tone::Warning, texts.tr("accounts.missing.title"));
    for exposure in std::iter::once(first).chain(missing) {
        figure(ui, texts.tr("accounts.column.currency"), &exposure.currency);
        figure(
            ui,
            texts.tr("accounts.field.valued_on"),
            &shown_date(totals.as_of, language),
        );
        for (label, value) in [
            ("accounts.figure.receivable", &exposure.receivable),
            ("accounts.figure.refundable", &exposure.refundable),
        ] {
            if is_left(value) {
                figure(ui, texts.tr(label), &amount(value, language));
            }
        }
    }
    if ui.button(texts.tr("accounts.missing.open_rates")).clicked() {
        intents.push(Intent::OpenRates);
    }
}

fn position_row(position: &ValuationPosition, language: Language, texts: &'static Catalog) -> Row {
    let kind = match position.kind {
        PositionKind::Receivable => "accounts.kind.receivable",
        PositionKind::RefundableCredit => "accounts.kind.refundable",
    };
    Row::new([
        name_of(&position.record, texts),
        texts.tr(kind).to_owned(),
        amount(&position.native_exposure, language),
        amount(&position.historical_base, language),
        rate_text(position.rate.as_ref(), language, texts),
        available(&position.current_base, language),
        gain_or_loss(&position.potential, language),
    ])
}

fn positions(ui: &mut egui::Ui, view: &ValuationView, language: Language, texts: &'static Catalog) {
    let columns = [
        Column::text(texts.tr("accounts.column.record"), 136.0),
        Column::text(texts.tr("accounts.column.type"), 136.0),
        Column::number(texts.tr("accounts.column.exposure"), 136.0),
        Column::number(texts.tr("accounts.column.historical"), 136.0),
        Column::text(texts.tr("accounts.field.rate"), 240.0),
        Column::number(texts.tr("accounts.column.current"), 136.0),
        Column::number(texts.tr("accounts.figure.potential"), 200.0),
    ];
    let row = |index: usize| position_row(&view.positions[index], language, texts);
    let count = view.positions.len();
    grid::show(
        ui,
        "valuation-positions",
        &columns,
        count,
        None,
        false,
        row,
        texts,
    );
    if view.truncated {
        status::label(ui, Tone::Warning, texts.tr("accounts.valuation.truncated"));
    }
}

fn valuation(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let language = model.language();
    let Some(view) = arrived(ui, &model.valuation.reply, texts, intents) else {
        return;
    };
    let totals = &view.totals;
    figure(
        ui,
        texts.tr("accounts.field.valued_on"),
        &shown_date(totals.as_of, language),
    );
    let none = view.positions.is_empty() && totals.valued == 0 && totals.unavailable == 0;
    if none {
        ui.add_space(SECTION_GAP);
        ui.vertical_centered(|ui| ui.strong(texts.tr("accounts.valuation.none")));
    } else {
        figure(
            ui,
            texts.tr("accounts.figure.potential"),
            &gain_or_loss(&totals.potential, language),
        );
        covered(ui, totals.valued, totals.unavailable, texts);
        coverage(ui, totals.complete, texts);
        missing_rates(ui, view, language, texts, intents);
    }
    export(ui, model, texts, intents);
    if let Some(view) = model.valuation.reply.value()
        && !view.positions.is_empty()
    {
        currencies(ui, &view.totals.by_currency, language, texts);
        positions(ui, view, language, texts);
    }
}

fn cause_word(cause: RealizedCause) -> &'static str {
    match cause {
        RealizedCause::Posting => "accounts.cause.posting",
        RealizedCause::Conguaglio => "accounts.cause.conguaglio",
        RealizedCause::Reversal => "accounts.cause.reversal",
    }
}

fn realized_row(row: &RealizedFxRow, language: Language, texts: &'static Catalog) -> Row {
    let rate = |rate: &Option<wl_backend_api::RateSnapshotView>| match rate {
        Some(rate) => {
            let format = RegionalFormat::for_language(language);
            let value = format_decimal(format, &rate.rate).unwrap_or_else(|_| rate.rate.clone());
            format!("{value} · {}", shown_date(rate.rate_on, language))
        }
        None => "—".to_owned(),
    };
    let movement = row.movement.as_ref();
    Row::new([
        name_of(&row.document, texts),
        movement.map_or_else(|| "—".to_owned(), |record| name_of(record, texts)),
        shown_date(row.effective_on, language),
        gain_or_loss(&row.amount, language),
        texts.tr(cause_word(row.cause)).to_owned(),
        rate(&row.document_rate),
        rate(&row.movement_rate),
    ])
}

fn realized(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let language = model.language();
    let Some(view) = arrived(ui, &model.realized.reply, texts, intents) else {
        return;
    };
    period(ui, view, language, texts);
    coverage(ui, view.realized_net.complete, texts);
    for (label, value, signed) in [
        ("accounts.figure.realized_gains", &view.realized_gains, true),
        (
            "accounts.figure.realized_losses",
            &view.realized_losses,
            true,
        ),
        ("accounts.figure.realized_net", &view.realized_net, true),
        ("accounts.figure.net_turnover", &view.net_turnover, false),
        (
            "accounts.figure.gross_receipts",
            &view.gross_receipts,
            false,
        ),
        ("accounts.figure.refunds", &view.refunds, false),
    ] {
        period_figure(ui, label, value, signed, language, texts);
    }
    export(ui, model, texts, intents);
    if !list_state(ui, &model.rows, texts, intents) {
        if model.rows.panel() == Some(Panel::NoData) {
            ui.vertical_centered(|ui| ui.strong(texts.tr("accounts.realized.none")));
        }
        return;
    }
    let columns = [
        Column::text(texts.tr("accounts.column.record"), 136.0),
        Column::text(texts.tr("accounts.column.movement"), 136.0),
        Column::text(texts.tr("accounts.column.date"), 112.0),
        Column::number(texts.tr("accounts.column.difference"), 200.0),
        Column::text(texts.tr("accounts.column.cause"), 144.0),
        Column::text(texts.tr("accounts.column.document_rate"), 184.0),
        Column::text(texts.tr("accounts.column.movement_rate"), 184.0),
    ];
    let row = |found: &RealizedFxRow| realized_row(found, language, texts);
    let more = Intent::MoreRows;
    read_only_grid(
        ui,
        "realized-fx",
        &columns,
        &model.rows,
        row,
        more,
        texts,
        intents,
    );
}
