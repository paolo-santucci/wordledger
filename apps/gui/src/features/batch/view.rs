//! The two batch wizards (V79, V80). Views draw what the model holds and
//! return what was asked for; every figure is the one the backend sent.
// <!-- CANON GAP: V79 and V80 ask for filter, sort and the export of a
// diagnostic report; the previews have no query and no export operation. -->
// <!-- CANON GAP: V79 lists an excluded count per client and currency; the
// preview gives excluded jobs without their group, so they have their own
// table. -->
// <!-- CANON GAP: a report is reopened from the batches of this session; there
// is no operation that lists earlier batches. -->

use eframe::egui;
use wl_backend_api::{
    BatchItemPlan, BatchItemReport, BatchItemStatus, BatchReport, CashPreview, FieldId, Language,
    LegRole, PaymentBatchPreview,
};

use super::model::{Intent, Item, Model, Stage, Tab, Wizard};
use super::tables::{self, Rows, Tables};
use super::worker::{InvoiceLines, Pick};
use crate::features::{Context, Feature};
use crate::forms::flow::{Refused, Step, Typed, commit_buttons, failed};
use crate::i18n::Catalog;
use crate::messages::reason_text;
use crate::widgets::amount::{amount, available};
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::grid::core::GridCore;
use crate::widgets::grid::view::Cell;
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::{self, Tone};
use crate::widgets::{form, scroll};

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let mut intents = Vec::new();
        // Taken out while the page reads the rest of the model.
        let mut tables = std::mem::take(&mut self.tables);
        let page = egui::ScrollArea::vertical()
            .scroll_source(scroll::SOURCE)
            .id_salt("batch")
            .show(ui, |ui| {
                if self.report().is_some() {
                    steps(ui, Stage::Report, texts);
                    report(ui, self, &mut tables.report, texts, &mut intents);
                } else {
                    wizard(ui, self, &mut tables, texts, &mut intents);
                }
            });
        self.tables = tables;
        scroll::unfocusable(ui, page.id);
        picker(ui, self, texts, &mut intents);
        if !intents.is_empty() {
            ui.ctx().request_repaint();
        }
        for intent in intents {
            self.act(intent, cx);
        }
    }

    fn invalidate(&mut self) {
        self.drop_reads();
    }

    fn is_dirty(&self) -> bool {
        self.invoicing.is_dirty() || self.payments.is_dirty()
    }

    fn is_saving(&self) -> bool {
        self.invoicing.flow.is_committing() || self.payments.flow.is_committing()
    }

    // <!-- CANON GAP: V43 offers Save; a batch cannot be committed without its
    // review, so Save only asks for the plan and stays. -->
    fn save(&mut self, cx: &mut Context) {
        self.send(false, cx);
    }

    fn discard(&mut self) {
        self.invoicing = Wizard::default();
        self.payments = Wizard::default();
        self.picking = None;
    }
}

/// C54, compact: the stages in order, the current one marked in words.
fn steps(ui: &mut egui::Ui, current: Stage, texts: &'static Catalog) {
    let stages = [
        (Stage::Selection, "batch.step.selection"),
        (Stage::Preview, "batch.step.preview"),
        (Stage::Commit, "batch.step.commit"),
        (Stage::Report, "batch.step.report"),
    ];
    ui.horizontal_wrapped(|ui| {
        for (number, (stage, name)) in (1..).zip(stages) {
            let text = format!("{number}. {}", texts.tr(name));
            if stage == current {
                ui.strong(format!("▶ {text}"));
            } else if stage < current {
                ui.label(format!("✔ {text}"));
            } else {
                ui.weak(text);
            }
        }
    });
    ui.separator();
}

fn wizard(
    ui: &mut egui::Ui,
    model: &mut Model,
    tables: &mut Tables,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.horizontal(|ui| {
        for (tab, name) in [
            (Tab::Invoicing, "batch.tab.invoices"),
            (Tab::Payments, "batch.tab.payments"),
        ] {
            let chosen = model.tab == tab;
            if ui.selectable_label(chosen, texts.tr(name)).clicked() {
                intents.push(Intent::Tab(tab));
            }
        }
    });
    let included = model.has_included();
    match model.tab {
        Tab::Invoicing => {
            steps(ui, model.invoicing.stage(), texts);
            ui.add_enabled_ui(!model.invoicing.is_locked(), |ui| {
                selection(ui, model, texts, intents);
            });
            if let Some(lines) = model.invoicing.lines() {
                invoice_preview(ui, tables, lines, model.language(), texts);
            }
            let ready = !model.invoicing.flow.entries.is_empty();
            let actions = Actions {
                ready,
                included,
                accept: "batch.invoices.confirm",
            };
            actions.show(ui, &model.invoicing, texts, intents);
        }
        Tab::Payments => {
            steps(ui, model.payments.stage(), texts);
            let locked = model.payments.is_locked();
            ui.add_enabled_ui(!locked, |ui| receipts(ui, model, texts, intents));
            if let Some(preview) = model.payments.lines() {
                payment_preview(ui, model, tables, preview, texts);
            }
            let ready = !model.payments.flow.entries.items.is_empty();
            let actions = Actions {
                ready,
                included,
                accept: "batch.payments.confirm",
            };
            actions.show(ui, &model.payments, texts, intents);
        }
    }
    runs(ui, model, texts, intents);
}

/// The preview, commit and recovery controls below the entries.
struct Actions {
    ready: bool,
    included: bool,
    accept: &'static str,
}

impl Actions {
    fn show<E: Typed, P>(
        &self,
        ui: &mut egui::Ui,
        wizard: &Wizard<E, P>,
        texts: &'static Catalog,
        intents: &mut Vec<Intent>,
    ) {
        ui.add_space(SECTION_GAP);
        let flow = &wizard.flow;
        if let Some(failure) = wizard.preview_failure()
            && state::error(ui, failure, texts) == Some(PanelAction::Retry)
        {
            intents.push(Intent::Preview);
        }
        if let Some(failure) = flow.failure {
            failed(ui, failure, texts);
        }
        if flow.stale {
            match conflict::show(ui, &[], texts) {
                Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
                Some(Resolution::Reload) => intents.push(Intent::Reload),
                _ => {}
            }
        }
        if wizard.is_unfinished() {
            status::label(ui, Tone::Warning, texts.tr("batch.unfinished"));
            ui.horizontal(|ui| {
                if ui.button(texts.tr("batch.retry")).clicked() {
                    intents.push(Intent::Retry);
                }
                if ui.button(texts.tr("batch.start_over")).clicked() {
                    intents.push(Intent::StartOver);
                }
            });
            return;
        }
        if wizard.is_previewing() {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        }
        if wizard.lines().is_none() {
            let preview = egui::Button::new(texts.tr("batch.preview"));
            let enabled = self.ready && !wizard.is_locked() && !wizard.is_previewing();
            if ui.add_enabled(enabled, preview).clicked() {
                intents.push(Intent::Preview);
            }
            return;
        }
        if !self.included {
            status::label(ui, Tone::Warning, texts.tr("batch.nothing_included"));
        }
        ui.add_enabled_ui(self.included, |ui| {
            let step = commit_buttons(ui, flow, "batch.review", (self.accept, None), texts);
            intents.extend(step.map(|step| match step {
                Step::Plan => Intent::Review,
                Step::Commit => Intent::Commit,
            }));
        });
    }
}

fn selection(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    ui.label(texts.tr("batch.selection.help"));
    ui.horizontal_wrapped(|ui| {
        for (pick, name) in [
            (Pick::Clients, "batch.add.client"),
            (Pick::Projects, "batch.add.project"),
            (Pick::Jobs, "batch.add.job"),
        ] {
            if ui.button(texts.tr(name)).clicked() {
                intents.push(Intent::Add(pick));
            }
        }
    });
    let selection = &model.invoicing.flow.entries;
    if selection.is_empty() {
        ui.weak(texts.tr("batch.selection.empty"));
    }
    let mut chosen = |ui: &mut egui::Ui, kind: &str, name: &str, intent: Intent| {
        ui.horizontal(|ui| {
            ui.label(format!("{}: {name}", texts.tr(kind)));
            let remove = texts.tr_args("batch.remove", &[("name", name)]);
            if ui.button(remove).clicked() {
                intents.push(intent);
            }
        });
    };
    for (index, (_, name)) in selection.clients.iter().enumerate() {
        chosen(ui, "batch.column.client", name, Intent::RemoveClient(index));
    }
    for (index, (_, name)) in selection.projects.iter().enumerate() {
        chosen(
            ui,
            "batch.column.project",
            name,
            Intent::RemoveProject(index),
        );
    }
    for (index, (_, name)) in selection.jobs.iter().enumerate() {
        chosen(ui, "batch.column.job", name, Intent::RemoveJob(index));
    }
}

fn invoice_preview(
    ui: &mut egui::Ui,
    tables: &mut Tables,
    lines: &InvoiceLines,
    language: Language,
    texts: &'static Catalog,
) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr_plural(
        "batch.preview.drafts",
        lines.groups.len() as u64,
        &[("n", &lines.groups.len().to_string())],
    ));
    if lines.groups.is_empty() && lines.excluded.is_empty() {
        state::show(ui, Panel::NoData, None, texts);
        return;
    }
    if !lines.groups.is_empty() {
        let rows = Rows {
            len: lines.groups.len(),
            key: |index: usize| {
                let group = &lines.groups[index];
                (group.client_id, group.currency.clone())
            },
            cell: |index: usize, column: &str| {
                let group = &lines.groups[index];
                Cell::text(match column {
                    "client" => group.client.clone(),
                    "currency" => group.currency.clone(),
                    "eligible" => group.jobs.len().to_string(),
                    "total" => amount(&group.total, language),
                    _ => group.jobs.join(", "),
                })
            },
        };
        let core = &mut tables.drafts;
        tables::show(ui, "batch-drafts", core, tables::DRAFTS, &rows, texts);
    }
    if lines.excluded.is_empty() {
        return;
    }
    ui.strong(texts.tr_plural(
        "batch.preview.excluded",
        lines.excluded.len() as u64,
        &[("n", &lines.excluded.len().to_string())],
    ));
    let rows = Rows {
        len: lines.excluded.len(),
        key: |index: usize| lines.excluded[index].0,
        cell: |index: usize, column: &str| {
            let (_, job, why) = &lines.excluded[index];
            match column {
                "job" => Cell::text(job.clone()),
                _ => Cell::status(Tone::Warning, reason_text(why.code(), false, texts)),
            }
        },
    };
    let core = &mut tables.excluded;
    tables::show(ui, "batch-excluded", core, tables::EXCLUDED, &rows, texts);
}

fn receipts(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let flow = &mut model.payments.flow;
    ui.label(texts.tr("batch.payments.help"));
    ui.horizontal_wrapped(|ui| {
        for (pick, name) in [
            (Pick::Invoices, "batch.add.invoice"),
            (Pick::Payments, "batch.add.payment"),
        ] {
            if ui.button(texts.tr(name)).clicked() {
                intents.push(Intent::Add(pick));
            }
        }
    });
    if flow.entries.items.is_empty() {
        ui.weak(texts.tr("batch.selection.empty"));
        return;
    }
    let mut refused = Refused {
        errors: &flow.errors,
        focus: &mut flow.focus,
    };
    let entries = &mut flow.entries;
    if entries.items.iter().any(|item| item.existing.is_none()) {
        let label = texts.tr("batch.field.date");
        let field = refused.field(FieldId::CashDate, label, true, &entries.on);
        form::date(ui, field, &mut entries.on, texts);
    }
    for (index, item) in entries.items.iter_mut().enumerate() {
        ui.push_id(index, |ui| {
            receipt(ui, index, item, &mut refused, texts, intents);
        });
    }
}

/// One item; its labels carry its number, so that no two inputs share a name.
fn receipt(
    ui: &mut egui::Ui,
    index: usize,
    item: &mut Item,
    refused: &mut Refused,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let n = (index + 1).to_string();
    let args = [("n", n.as_str())];
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        let title = texts.tr_args("batch.item", &args);
        ui.strong(format!(
            "{title}: {} · {}",
            item.client_name, item.allocation.name
        ));
        if let Some(payment) = &item.existing {
            let left = format!("{} {}", payment.unallocated.amount, payment.currency);
            ui.label(texts.tr_args(
                "batch.item.existing",
                &[("payment", &payment.name), ("amount", &left)],
            ));
        }
        if ui
            .button(texts.tr_args("batch.item.remove", &args))
            .clicked()
        {
            intents.push(Intent::RemoveItem(index));
        }
    });
    if item.existing.is_none() {
        let label = texts.tr_args("batch.field.received", &args);
        let field = refused.field(FieldId::CashAmounts, &label, false, &item.received);
        form::number(ui, field, &mut item.received, &item.currency, texts);
        let label = texts.tr_args("batch.field.currency", &args);
        let field = refused.field(FieldId::CashCurrency, &label, true, &item.currency);
        form::text(ui, field, &mut item.currency, texts);
        let label = texts.tr_args("batch.field.rate", &args);
        let field = refused.field(FieldId::CashRate, &label, false, &item.rate);
        form::number(ui, field, &mut item.rate, "", texts);
    }
    let cross = item.allocation.is_cross(item.cash_currency());
    let cash_currency = item.cash_currency().trim().to_uppercase();
    let row = &mut item.allocation;
    let label = texts.tr_args("batch.field.allocated", &args);
    let field = refused.field(
        FieldId::AllocationDocumentAmount,
        &label,
        false,
        &row.document_amount,
    );
    form::number(ui, field, &mut row.document_amount, &row.currency, texts);
    if cross {
        let label = texts.tr_args("batch.field.allocated_cash", &args);
        let field = refused.field(
            FieldId::AllocationCashAmount,
            &label,
            false,
            &row.cash_amount,
        );
        form::number(ui, field, &mut row.cash_amount, &cash_currency, texts);
    }
}

/// What the preview says of the item at this position. An item it does not
/// list would be refused.
struct Eligibility<'a> {
    plan: Option<&'a CashPreview>,
    tone: Tone,
    text: String,
}

fn eligibility<'a>(
    preview: &'a PaymentBatchPreview,
    position: u32,
    texts: &'static Catalog,
) -> Eligibility<'a> {
    let found = preview.items.iter().find(|(at, _)| *at == position);
    let (plan, tone, text) = match found.map(|(_, plan)| plan) {
        Some(BatchItemPlan::Planned(plan)) => (
            Some(plan.as_ref()),
            Tone::Neutral,
            texts.tr("batch.eligibility.included").to_owned(),
        ),
        Some(BatchItemPlan::Excluded(why)) => {
            (None, Tone::Warning, reason_text(why.code(), false, texts))
        }
        None => (
            None,
            Tone::Danger,
            texts.tr("batch.eligibility.refused").to_owned(),
        ),
    };
    Eligibility { plan, tone, text }
}

/// The position the backend gives the item at this index, counted from one.
fn position(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// The amounts an item would move, as the backend planned them.
#[derive(Default)]
struct Figures {
    received: String,
    allocation: String,
    remaining: String,
}

fn figures(plan: &CashPreview, language: Language) -> Figures {
    let mut figures = Figures {
        received: available(&plan.movement.gross, language),
        ..Figures::default()
    };
    let mut legs = plan.settlements.settlements.iter().flat_map(|s| &s.legs);
    if let Some(leg) = legs.find(|leg| leg.role == LegRole::Target) {
        figures.allocation = amount(&leg.amount, language);
        let mut balances = plan.settlements.balances.iter();
        if let Some(balance) = balances.find(|b| b.record.id == leg.record.id) {
            figures.remaining = amount(&balance.after.outstanding, language);
        }
    }
    figures
}

fn payment_preview(
    ui: &mut egui::Ui,
    model: &Model,
    tables: &mut Tables,
    preview: &PaymentBatchPreview,
    texts: &'static Catalog,
) {
    let language = model.language();
    let items = &model.payments.flow.entries.items;
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("batch.step.preview"));
    let rows = Rows {
        len: items.len(),
        key: position,
        cell: |index: usize, column: &str| {
            let item = &items[index];
            let found = eligibility(preview, position(index), texts);
            let plan = || found.plan.map(|plan| figures(plan, language));
            match column {
                "client" => Cell::text(item.client_name.clone()),
                "invoice" => Cell::text(item.allocation.name.clone()),
                "received" => Cell::text(plan().unwrap_or_default().received),
                "allocation" => Cell::text(plan().unwrap_or_default().allocation),
                "remaining" => Cell::text(plan().unwrap_or_default().remaining),
                _ => Cell::status(found.tone, found.text),
            }
        },
    };
    let core = &mut tables.payments;
    tables::show(ui, "batch-payments", core, tables::PAYMENTS, &rows, texts);
}

/// The reports of this session, to be opened again.
fn runs(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    if model.report_loading() {
        state::show(ui, Panel::Loading, None, texts);
    }
    if let Some(failure) = model.report_failure()
        && state::error(ui, failure, texts) == Some(PanelAction::Retry)
    {
        intents.extend(model.asked.map(Intent::Open));
    }
    if model.runs.is_empty() {
        return;
    }
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("batch.reports"));
    for run in &model.runs {
        let open = texts.tr_args("batch.report.open", &[("code", &run.code)]);
        if ui.button(open).clicked() {
            intents.push(Intent::Open(run.id));
        }
    }
}

fn item_status(status: BatchItemStatus) -> (Tone, &'static str) {
    match status {
        BatchItemStatus::Pending => (Tone::Warning, "batch.status.pending"),
        BatchItemStatus::Applied => (Tone::Neutral, "batch.status.applied"),
        BatchItemStatus::Failed => (Tone::Danger, "batch.status.failed"),
        BatchItemStatus::Excluded => (Tone::Warning, "batch.status.excluded"),
    }
}

/// C60: one row per item with its status in words.
fn report(
    ui: &mut egui::Ui,
    model: &Model,
    core: &mut GridCore<u32>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(report) = model.report() else {
        return;
    };
    ui.strong(texts.tr_args("batch.report.title", &[("code", &report.code)]));
    if !report.finished {
        status::label(ui, Tone::Warning, texts.tr("batch.report.unfinished"));
    }
    if ui.button(texts.tr("batch.report.close")).clicked() {
        intents.push(Intent::CloseReport);
    }
    if report.items.is_empty() {
        state::show(ui, Panel::NoData, None, texts);
        return;
    }
    let rows = Rows {
        len: report.items.len(),
        key: |index: usize| report.items[index].position,
        cell: |index: usize, column: &str| {
            let item = &report.items[index];
            match column {
                "item" => Cell::text(item_label(model, report, item.position, texts)),
                "result" => Cell::text(results(item)),
                "reason" => Cell::text(item.reason.as_deref().map_or_else(String::new, |code| {
                    reason_text(code, item.status == BatchItemStatus::Failed, texts)
                })),
                _ => {
                    let (tone, status) = item_status(item.status);
                    Cell::status(tone, texts.tr(status))
                }
            }
        },
    };
    tables::show(ui, "batch-report", core, tables::REPORT, &rows, texts);
}

fn item_label(
    model: &Model,
    report: &BatchReport,
    position: u32,
    texts: &'static Catalog,
) -> String {
    model.item_name(report, position).map_or_else(
        || texts.tr_args("batch.item", &[("n", &position.to_string())]),
        |name| format!("{position}. {name}"),
    )
}

/// The numbers or codes of what an item made.
fn results(item: &BatchItemReport) -> String {
    let codes = item.results.iter().filter_map(|record| {
        let code = record.number.as_ref().or(record.code.as_ref());
        code.cloned()
    });
    codes.collect::<Vec<String>>().join(", ")
}

fn picker(ui: &egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let Some(picking) = &mut model.picking else {
        return;
    };
    let title = texts.tr(match picking.pick {
        Pick::Clients => "batch.add.client",
        Pick::Projects => "batch.add.project",
        Pick::Jobs => "batch.add.job",
        Pick::Invoices => "batch.add.invoice",
        Pick::Payments => "batch.add.payment",
    });
    if let Some(event) = picking.picker.show(ui.ctx(), title, None, texts) {
        intents.push(Intent::Picker(event));
    }
}
