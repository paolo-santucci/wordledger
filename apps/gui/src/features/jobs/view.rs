//! The jobs views: the list (V01), the picker and the C51 cancellation. The
//! record and the form have their own files. Views draw what the model holds
//! and return what the owner asked for.
// <!-- CANON GAP: V01 billing column and billing/date filters belong to M4;
// multi-selection and column tools have no M3 backend. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date_time};
use wl_backend_api::{CivilDateTime, Coded, Language, WorkStatus};

use super::model::{Intent, Panel, Pick};
use super::worker::Listed;
use super::{Model, view_form, view_record};
use crate::features::catalog::editing::EditIntent;
use crate::features::{Context, Feature};
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::state::{self, PanelAction};
use crate::widgets::status::Tone;

const STATUSES: [(Option<WorkStatus>, &str); 4] = [
    (None, "jobs.filter.any"),
    (Some(WorkStatus::Open), "jobs.status.open"),
    (Some(WorkStatus::Completed), "jobs.status.completed"),
    (Some(WorkStatus::Cancelled), "jobs.status.cancelled"),
];

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let mut intents = Vec::new();
        ui.heading(texts.tr("jobs.title"));
        if self.edit.open.is_some() {
            view_form::show(ui, self, texts, &mut intents);
        } else if self.shown.is_some() {
            view_record::show(ui, self, texts, &mut intents);
        } else {
            list(ui, self, texts, &mut intents);
        }
        cancellation(ui.ctx(), self, texts, &mut intents);
        if let Some(pick) = self.pick
            && let Some(event) = self.picker.show(ui.ctx(), title(pick, texts), None, texts)
        {
            intents.push(Intent::Picker(event));
        }
        if !intents.is_empty() {
            ui.ctx().request_repaint();
        }
        for intent in intents {
            self.act(intent, cx);
        }
    }

    fn invalidate(&mut self) {
        self.invalidate_reads();
    }

    fn is_dirty(&self) -> bool {
        self.edit.is_dirty()
    }

    fn is_saving(&self) -> bool {
        self.edit.is_saving()
    }

    fn save(&mut self, cx: &mut Context) {
        self.act(Intent::Editor(EditIntent::Save), cx);
    }

    fn discard(&mut self) {
        self.edit.discard();
    }

    fn close_editor(&mut self) {
        self.edit.close();
    }
}

fn title(pick: Pick, texts: &'static Catalog) -> &'static str {
    texts.tr(match pick {
        Pick::Filter | Pick::Client => "field.job.client",
        Pick::Project | Pick::Move => "field.job.project",
        Pick::Contact => "field.job.contact",
    })
}

/// The C43 words of a work status; an unknown one needs review.
pub fn status_text(status: &Coded<WorkStatus>, texts: &'static Catalog) -> (Tone, String) {
    match status.value.filter(|_| !status.needs_review) {
        Some(WorkStatus::Open) => (Tone::Neutral, texts.tr("jobs.status.open").to_owned()),
        Some(WorkStatus::Completed) => {
            (Tone::Neutral, texts.tr("jobs.status.completed").to_owned())
        }
        Some(WorkStatus::Cancelled) => {
            (Tone::Warning, texts.tr("jobs.status.cancelled").to_owned())
        }
        None => {
            let args = [("code", status.code.as_str())];
            (
                Tone::Warning,
                texts.tr_args("jobs.status.needs_review", &args),
            )
        }
    }
}

pub fn when(at: Option<CivilDateTime>, language: Language) -> String {
    let format = RegionalFormat::for_language(language);
    at.map(|at| format_date_time(format, at))
        .unwrap_or_default()
}

fn list(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    actions(ui, model, texts, intents);
    filters(ui, model, texts, intents);
    if let Some(panel) = model.list.panel() {
        let create = Some(texts.tr("jobs.new"));
        match state::show(ui, panel, create, texts) {
            Some(PanelAction::Create) => intents.push(Intent::New),
            Some(PanelAction::Retry) => intents.push(Intent::Retry),
            None => {}
        }
        return;
    }
    if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::More);
    }
    table(ui, model, texts, intents);
}

fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let selected = model
        .selected
        .and_then(|index| model.list.rows().get(index));
    ui.horizontal_wrapped(|ui| {
        if ui.button(texts.tr("jobs.new")).clicked() {
            intents.push(Intent::New);
        }
        if let Some(listed) = selected
            && ui.button(texts.tr("jobs.open")).clicked()
        {
            intents.push(Intent::Open(listed.row.id));
        }
    });
}

fn filters(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    ui.horizontal_wrapped(|ui| {
        for (status, name) in STATUSES {
            let chosen = model.filter.status == status;
            if ui.radio(chosen, texts.tr(name)).clicked() {
                intents.push(Intent::Status(status));
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        let client = model.filter.client.as_ref();
        if ui
            .radio(client.is_none(), texts.tr("jobs.filter.all_clients"))
            .clicked()
        {
            intents.push(Intent::AllClients);
        }
        let label = match client {
            Some((_, name)) => texts.tr_args("jobs.filter.of_client", &[("client", name)]),
            None => texts.tr("jobs.filter.client").to_owned(),
        };
        if ui.radio(client.is_some(), label).clicked() {
            intents.push(Intent::Choose(Pick::Filter));
        }
    });
}

fn table(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let columns = [
        Column::text(texts.tr("jobs.column.code"), 120.0),
        Column::text(texts.tr("field.job.name"), 220.0),
        Column::text(texts.tr("field.job.client"), 200.0),
        Column::text(texts.tr("field.job.deadline_at"), 150.0),
        Column::number(texts.tr("pricing.total"), 120.0),
        Column::text(texts.tr("jobs.column.status"), 160.0),
    ];
    let rows = model.list.rows();
    let row = |index: usize| job_row(&rows[index], model.language(), texts);
    let event = grid::show(
        ui,
        "jobs",
        &columns,
        rows.len(),
        model.selected,
        model.list.has_more(),
        row,
        texts,
    );
    intents.extend(event.map(|event| match event {
        GridEvent::Select(index) => Intent::Select(index),
        GridEvent::Open(index) => Intent::Open(rows[index].row.id),
        GridEvent::More => Intent::More,
    }));
}

fn job_row(listed: &Listed, language: Language, texts: &'static Catalog) -> Row {
    let job = &listed.row;
    let (tone, status) = status_text(&job.status, texts);
    let total = localized(language, &job.total.amount);
    Row::new([
        job.code.clone(),
        job.name.clone(),
        listed.client.clone(),
        when(job.deadline_at, language),
        format!("{total} {}", job.total.currency),
    ])
    .status(tone, status)
}

/// C51: cancelling keeps the record and cannot be undone in M3.
fn cancellation(
    ctx: &egui::Context,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(Panel::Cancel { focus }) = &mut model.panel else {
        return;
    };
    let code = model.record.value().map(|record| record.job.code.as_str());
    let title = texts.tr_args("jobs.cancel.title", &[("code", code.unwrap_or_default())]);
    let dialog = Confirmation {
        id: "jobs-cancel",
        title: &title,
        consequences: &[texts.tr("jobs.cancel.body")],
        accept: texts.tr("jobs.cancel_accept"),
    };
    if let Some(accepted) = dialog::show(ctx, &dialog, focus, texts) {
        intents.push(Intent::ConfirmCancel(accepted));
    }
}
