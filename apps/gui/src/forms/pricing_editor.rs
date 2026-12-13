//! The pricing editor shared by the job and quote forms (C21, C22, C32). The
//! host keeps a [`PricingForm`] in its draft and its worker runs
//! [`load_choices`] and [`preview`]. Every total shown is the backend's preview;
//! nothing is computed here.
#![allow(
    dead_code,
    reason = "used by the job and quote forms (TASK-38, TASK-39)"
)]

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_decimal};
use wl_backend_api::{
    ArchivedFilter, CatalogQuery, ClientId, Cursor, FieldReason, ItemPreview, ItemPricing,
    Language, MAX_PAGE_SIZE, Page, PageRequest, PriceSource, PricingBackend, PricingMode,
    PricingView, RateChoice, RuleViolation, ServiceId, UnitConversion, UnitId, UnitRatioId,
    UnitRatioView, UnitView,
};

use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Field};
use crate::widgets::paged::{Remote, RequestTag, Tags};

/// What is typed for the pricing of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricingForm {
    pub mode: PricingMode,
    pub unit: Option<UnitId>,
    pub quantity: String,
    /// Set when the quantity is stated in another unit.
    pub ratio: Option<UnitRatioId>,
    pub source_quantity: String,
    /// The rate is typed instead of the applicable price being used.
    pub manual: bool,
    /// The unit price, or the total of a flat item.
    pub rate: String,
}

impl Default for PricingForm {
    fn default() -> Self {
        Self {
            mode: PricingMode::PerUnit,
            unit: None,
            quantity: String::new(),
            ratio: None,
            source_quantity: String::new(),
            manual: false,
            rate: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PricingInput {
    Unit,
    Quantity,
    SourceQuantity,
    Rate,
}

/// An entry that cannot be sent, shown beside its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused {
    pub input: PricingInput,
    pub reason: FieldReason,
}

struct Reader {
    language: Language,
    refused: Vec<Refused>,
}

impl Reader {
    fn refuse<V>(&mut self, input: PricingInput, reason: FieldReason) -> Option<V> {
        self.refused.push(Refused { input, reason });
        None
    }

    /// A required decimal, in canonical form.
    fn decimal(&mut self, input: PricingInput, text: &str) -> Option<String> {
        if text.trim().is_empty() {
            return self.refuse(input, FieldReason::Required);
        }
        match canonical(self.language, text) {
            Some(value) => Some(value),
            None => self.refuse(input, FieldReason::Malformed),
        }
    }
}

/// The canonical text of a decimal typed in the regional format.
pub fn canonical(language: Language, text: &str) -> Option<String> {
    let format = RegionalFormat::for_language(language);
    wl_backend_api::input::parse_decimal(format, text.trim()).ok()
}

/// A canonical decimal as the owner reads it.
pub fn localized(language: Language, canonical: &str) -> String {
    let format = RegionalFormat::for_language(language);
    format_decimal(format, canonical).unwrap_or_else(|_| canonical.to_owned())
}

impl PricingForm {
    /// The request, with decimals in canonical form.
    pub fn pricing(&self, language: Language) -> Result<ItemPricing, Vec<Refused>> {
        let mut reader = Reader {
            language,
            refused: Vec::new(),
        };
        let mut pricing = ItemPricing {
            mode: self.mode,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Resolve,
        };
        match self.mode {
            PricingMode::PerUnit => self.per_unit(&mut reader, &mut pricing),
            PricingMode::Flat => {
                let total = reader.decimal(PricingInput::Rate, &self.rate);
                pricing.rate = total.map_or(RateChoice::Resolve, RateChoice::Manual);
            }
            PricingMode::Free => {}
        }
        if reader.refused.is_empty() {
            Ok(pricing)
        } else {
            Err(reader.refused)
        }
    }

    fn per_unit(&self, reader: &mut Reader, pricing: &mut ItemPricing) {
        pricing.unit = self
            .unit
            .or_else(|| reader.refuse(PricingInput::Unit, FieldReason::Required));
        match self.ratio {
            None => pricing.quantity = reader.decimal(PricingInput::Quantity, &self.quantity),
            Some(ratio) => {
                let source = reader.decimal(PricingInput::SourceQuantity, &self.source_quantity);
                pricing.conversion = source.map(|source_quantity| UnitConversion {
                    ratio,
                    source_quantity,
                });
            }
        }
        if self.manual {
            let rate = reader.decimal(PricingInput::Rate, &self.rate);
            pricing.rate = rate.map_or(RateChoice::Resolve, RateChoice::Manual);
        }
    }
}

/// The active units and ratios an item may use.
#[derive(Debug, Clone, Default)]
pub struct Choices {
    pub units: Vec<UnitView>,
    pub ratios: Vec<UnitRatioView>,
}

/// Every row of a short reference list.
pub fn all_rows<T>(
    mut page: impl FnMut(&PageRequest) -> wl_backend_api::Result<Page<T>>,
) -> Result<Vec<T>, Failure> {
    let mut rows = Vec::new();
    let mut cursor: Option<Cursor> = None;
    loop {
        let request = PageRequest {
            limit: Some(MAX_PAGE_SIZE),
            cursor,
        };
        let next = page(&request)?;
        rows.extend(next.rows);
        match next.next {
            Some(following) => cursor = Some(following),
            None => return Ok(rows),
        }
    }
}

/// Run on the worker thread.
pub fn load_choices(backend: &impl PricingBackend) -> Result<Choices, Failure> {
    let query = CatalogQuery {
        archived: ArchivedFilter::Active,
    };
    Ok(Choices {
        units: all_rows(|page| backend.list_units(&query, page))?,
        ratios: all_rows(|page| backend.list_ratios(&query, page))?,
    })
}

/// Run on the worker thread.
pub fn preview(
    backend: &impl PricingBackend,
    request: &ItemPreview,
) -> Result<PricingView, Failure> {
    Ok(backend.preview_item(request)?)
}

/// What the host knows about the item.
#[derive(Debug, Clone, Copy)]
pub struct Item<'a> {
    pub client: ClientId,
    pub currency: &'a str,
    pub service: Option<ServiceId>,
}

/// What surrounds the inputs.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub refused: &'a [Refused],
    /// Set right after a refused save: the first refused input takes the focus.
    pub focus: bool,
    pub currency: &'a str,
    pub language: Language,
}

#[derive(Default)]
pub struct PricingEditor {
    pub choices: Remote<Choices>,
    preview: Remote<PricingView>,
    asked: Option<ItemPreview>,
}

impl PricingEditor {
    /// The preview to send, when what is typed changed since the last one. An
    /// entry that cannot be read drops the total that no longer matches it.
    pub fn preview_request(
        &mut self,
        tags: &mut Tags,
        view: &'static str,
        item: Item,
        form: &PricingForm,
        language: Language,
    ) -> Option<(RequestTag, ItemPreview)> {
        let Ok(pricing) = form.pricing(language) else {
            self.invalidate_preview();
            return None;
        };
        let request = ItemPreview {
            client: item.client,
            currency: item.currency.to_owned(),
            service: item.service,
            pricing,
        };
        if self.asked.as_ref() == Some(&request) {
            return None;
        }
        self.asked = Some(request.clone());
        Some((self.preview.begin(tags, view), request))
    }

    /// `false` for a stale reply, which changes nothing.
    pub fn accept_preview(
        &mut self,
        tag: RequestTag,
        result: Result<PricingView, Failure>,
    ) -> bool {
        self.preview.accept(tag, result)
    }

    pub fn invalidate(&mut self) {
        self.choices.invalidate();
        self.invalidate_preview();
    }

    fn invalidate_preview(&mut self) {
        self.preview.invalidate();
        self.asked = None;
    }

    /// The inputs and, below them, the preview of the backend.
    pub fn show(
        &self,
        ui: &mut egui::Ui,
        form: &mut PricingForm,
        entry: Entry,
        texts: &'static Catalog,
    ) {
        ui.horizontal(|ui| {
            for (mode, name) in [
                (PricingMode::PerUnit, "pricing.mode.per_unit"),
                (PricingMode::Flat, "pricing.mode.flat"),
                (PricingMode::Free, "pricing.mode.free"),
            ] {
                ui.radio_value(&mut form.mode, mode, texts.tr(name));
            }
        });
        let first = entry.refused.first().map(|refused| refused.input);
        let field = |label, input| {
            let found = entry.refused.iter().find(|refused| refused.input == input);
            Field {
                label,
                required: true,
                error: found.map(|refused| refused.reason),
                focus: entry.focus && first == Some(input),
            }
        };
        match form.mode {
            PricingMode::PerUnit => {
                self.volume(ui, form, &field, texts);
                ui.radio_value(&mut form.manual, false, texts.tr("pricing.rate.applicable"));
                ui.radio_value(&mut form.manual, true, texts.tr("pricing.rate.manual"));
                if form.manual {
                    let label = field(texts.tr("pricing.rate"), PricingInput::Rate);
                    form::number(ui, label, &mut form.rate, entry.currency, texts);
                }
            }
            PricingMode::Flat => {
                let label = field(texts.tr("pricing.flat_total"), PricingInput::Rate);
                form::number(ui, label, &mut form.rate, entry.currency, texts);
            }
            PricingMode::Free => {}
        }
        self.total(ui, entry.currency, entry.language, texts);
    }

    fn volume<'a>(
        &self,
        ui: &mut egui::Ui,
        form: &mut PricingForm,
        field: &impl Fn(&'a str, PricingInput) -> Field<'a>,
        texts: &'static Catalog,
    ) where
        'static: 'a,
    {
        let empty = Choices::default();
        let choices = self.choices.value().unwrap_or(&empty);
        unit_choice(
            ui,
            form,
            choices,
            field(texts.tr("field.price.unit"), PricingInput::Unit),
            texts,
        );
        ratio_choice(ui, form, choices, texts);
        if form.ratio.is_some() {
            let label = field(
                texts.tr("pricing.source_quantity"),
                PricingInput::SourceQuantity,
            );
            form::text(ui, label, &mut form.source_quantity, texts);
        } else {
            let label = field(texts.tr("pricing.quantity"), PricingInput::Quantity);
            form::text(ui, label, &mut form.quantity, texts);
        }
    }

    /// C32 with the source of the rate. No price is words, never zero.
    fn total(
        &self,
        ui: &mut egui::Ui,
        currency: &str,
        language: Language,
        texts: &'static Catalog,
    ) {
        let shown = self.preview.value();
        let amount = shown.map(|view| localized(language, &view.total.amount));
        let label = texts.tr("pricing.total");
        form::derived_amount(ui, label, amount.as_deref(), currency, texts);
        if self.preview.is_loading() {
            ui.spinner();
        }
        match self.preview.failure() {
            Some(Failure::Backend(wl_backend_api::BackendError::Rule(RuleViolation::NoPrice))) => {
                ui.label(texts.tr("pricing.no_price"));
            }
            Some(failure) => {
                ui.label(failure.detail(texts).unwrap_or(failure.message(texts)));
            }
            None => {}
        }
        let Some(view) = shown else { return };
        if let Some(rate) = &view.rate {
            let rate = localized(language, rate);
            form::read_only(ui, texts.tr("pricing.rate"), &format!("{rate} {currency}"));
        }
        if let Some(source) = view.price_source.value {
            ui.label(texts.tr(source_text(source)));
        }
        if let Some(minimum) = &view.minimum_fee_applied {
            let amount = localized(language, &minimum.amount);
            let label = texts.tr("pricing.minimum_fee");
            form::derived_amount(ui, label, Some(&amount), &minimum.currency, texts);
        }
    }
}

/// C18, the unit the item is priced in.
fn unit_choice(
    ui: &mut egui::Ui,
    form: &mut PricingForm,
    choices: &Choices,
    field: Field,
    texts: &'static Catalog,
) {
    let selected = choices.units.iter().find(|unit| Some(unit.id) == form.unit);
    let selected = selected.map_or(texts.tr("pricing.choose"), |unit| &unit.name);
    let label = texts.tr_args("shell.field.required", &[("label", field.label)]);
    let caption = ui.label(label);
    let response = egui::ComboBox::from_id_salt("pricing-unit")
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for unit in &choices.units {
                let chosen = form.unit == Some(unit.id);
                if ui.selectable_label(chosen, &unit.name).clicked() {
                    form.unit = Some(unit.id);
                    form.ratio = None;
                }
            }
        })
        .response
        .labelled_by(caption.id);
    if field.focus {
        response.request_focus();
    }
    if let Some(reason) = field.error {
        form::validation(ui, reason, texts);
    }
}

/// The quantity as it is, or converted by a ratio that ends in the unit.
fn ratio_choice(
    ui: &mut egui::Ui,
    form: &mut PricingForm,
    choices: &Choices,
    texts: &'static Catalog,
) {
    let unit = form.unit;
    ui.radio_value(&mut form.ratio, None, texts.tr("pricing.direct"));
    for ratio in choices.ratios.iter().filter(|ratio| Some(ratio.to) == unit) {
        let from = choices.units.iter().find(|unit| unit.id == ratio.from);
        let from = from.map_or("", |unit| &unit.name);
        let args = [("unit", from), ("ratio", ratio.ratio.as_str())];
        let text = texts.tr_args("pricing.converted_from", &args);
        ui.radio_value(&mut form.ratio, Some(ratio.id), text);
    }
}

/// The caption of a rate source (C22).
pub fn source_text(source: PriceSource) -> &'static str {
    match source {
        PriceSource::Client => "pricing.source.client",
        PriceSource::General => "pricing.source.general",
        PriceSource::Manual => "pricing.source.manual",
        PriceSource::None => "pricing.source.none",
        PriceSource::Legacy => "pricing.source.legacy",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::{Amount, BackendError, Coded, RecordId};

    fn id(n: u8) -> RecordId {
        RecordId::from_bytes([n; 16])
    }

    fn item() -> Item<'static> {
        Item {
            client: ClientId(id(1)),
            currency: "EUR",
            service: Some(ServiceId(id(2))),
        }
    }

    fn form(quantity: &str) -> PricingForm {
        PricingForm {
            unit: Some(UnitId(id(3))),
            quantity: quantity.to_owned(),
            manual: true,
            rate: "0,0855".to_owned(),
            ..PricingForm::default()
        }
    }

    fn total(amount: &str) -> PricingView {
        PricingView {
            mode: Coded {
                value: Some(PricingMode::PerUnit),
                code: "per_unit".to_owned(),
                needs_review: false,
            },
            currency: "EUR".to_owned(),
            quantity: "1000".to_owned(),
            unit: None,
            conversion: None,
            rate: None,
            price_source: Coded {
                value: Some(PriceSource::Manual),
                code: "manual".to_owned(),
                needs_review: false,
            },
            price: None,
            minimum_fee_applied: None,
            total: Amount {
                currency: "EUR".to_owned(),
                amount: amount.to_owned(),
            },
        }
    }

    fn ask(
        editor: &mut PricingEditor,
        tags: &mut Tags,
        form: &PricingForm,
    ) -> Option<(RequestTag, ItemPreview)> {
        editor.preview_request(tags, "job", item(), form, Language::It)
    }

    fn entry(language: Language) -> Entry<'static> {
        Entry {
            refused: &[],
            focus: false,
            currency: "EUR",
            language,
        }
    }

    /// Every text of one frame of the editor.
    fn shown(editor: &PricingEditor, form: &mut PricingForm) -> String {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let texts = crate::i18n::catalog(Language::It);
                editor.show(ui, form, entry(Language::It), texts);
            });
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let texts = update
            .nodes
            .iter()
            .filter_map(|(_, node)| node.value().or(node.label()));
        texts.collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_refused_save_focuses_the_first_refused_input() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let editor = PricingEditor::default();
        let mut form = PricingForm {
            unit: Some(UnitId(id(3))),
            ..PricingForm::default()
        };
        let refused = form.pricing(Language::En).expect_err("no quantity");
        let mut focused = String::new();
        for first in [true, false] {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let texts = crate::i18n::catalog(Language::En);
                    let entry = Entry {
                        refused: &refused,
                        focus: first,
                        currency: "EUR",
                        language: Language::En,
                    };
                    editor.show(ui, &mut form, entry, texts);
                });
            });
            let update = output.platform_output.accesskit_update.expect("a tree");
            let node = update.nodes.iter().find(|(id, _)| *id == update.focus);
            let labels = node.into_iter().flat_map(|(_, node)| node.labelled_by());
            focused = labels
                .filter_map(|label| update.nodes.iter().find(|(id, _)| id == label))
                .filter_map(|(_, label)| label.value().or(label.label()))
                .collect();
        }
        assert!(focused.contains("Quantity"), "{focused:?}");
    }

    #[test]
    fn an_italian_rate_is_sent_canonical() {
        let pricing = form("1.000").pricing(Language::It).expect("readable");
        assert_eq!(pricing.rate, RateChoice::Manual("0.0855".to_owned()));
        assert_eq!(pricing.quantity.as_deref(), Some("1000"));
    }

    #[test]
    fn each_mode_sends_only_what_it_uses() {
        let mut flat = form("5");
        flat.mode = PricingMode::Flat;
        let sent = flat.pricing(Language::It).expect("readable");
        assert_eq!((sent.unit, sent.quantity), (None, None));
        assert_eq!(sent.rate, RateChoice::Manual("0.0855".to_owned()));
        flat.mode = PricingMode::Free;
        let sent = flat.pricing(Language::It).expect("readable");
        assert_eq!(sent.rate, RateChoice::Resolve);
    }

    #[test]
    fn what_cannot_be_read_is_refused_beside_its_input() {
        let refused = PricingForm {
            quantity: "1.5".to_owned(),
            ..PricingForm::default()
        }
        .pricing(Language::It)
        .expect_err("refused");
        let found: Vec<_> = refused.iter().map(|r| (r.input, r.reason)).collect();
        assert_eq!(
            found,
            [
                (PricingInput::Unit, FieldReason::Required),
                (PricingInput::Quantity, FieldReason::Malformed),
            ]
        );
    }

    #[test]
    fn a_preview_is_asked_once_and_a_stale_reply_is_ignored() {
        let (mut editor, mut tags) = (PricingEditor::default(), Tags::default());
        let (old, _) = ask(&mut editor, &mut tags, &form("1")).expect("a first preview");
        assert!(ask(&mut editor, &mut tags, &form("1")).is_none());
        let (new, _) = ask(&mut editor, &mut tags, &form("2")).expect("a changed one");
        assert!(!editor.accept_preview(old, Ok(total("9.00"))));
        assert!(!shown(&editor, &mut form("2")).contains("9,00"));
        assert!(editor.accept_preview(new, Ok(total("85.00"))));
        assert!(shown(&editor, &mut form("2")).contains("85,00 EUR"));
    }

    #[test]
    fn an_unreadable_entry_drops_the_total_and_its_pending_reply() {
        let (mut editor, mut tags) = (PricingEditor::default(), Tags::default());
        let (tag, _) = ask(&mut editor, &mut tags, &form("1")).expect("a preview");
        assert!(ask(&mut editor, &mut tags, &form("x")).is_none());
        assert!(!editor.accept_preview(tag, Ok(total("85.00"))));
    }

    #[test]
    fn no_price_is_said_in_words_and_never_shown_as_zero() {
        let (mut editor, mut tags) = (PricingEditor::default(), Tags::default());
        let (tag, _) = ask(&mut editor, &mut tags, &form("1")).expect("a preview");
        let failure = Failure::from(BackendError::Rule(RuleViolation::NoPrice));
        editor.accept_preview(tag, Err(failure));
        let text = shown(&editor, &mut form("1"));
        let texts = crate::i18n::catalog(Language::It);
        assert!(text.contains(texts.tr("pricing.no_price")), "{text}");
        assert!(text.contains(texts.tr("shell.value.unavailable")));
        assert!(!text.contains("0,00"));
    }

    #[test]
    fn every_input_is_reached_and_changed_by_keyboard() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let editor = PricingEditor::default();
        let mut form = PricingForm::default();
        let frame = |key: Option<egui::Key>, form: &mut PricingForm| {
            let events = key
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                })
                .into_iter()
                .collect();
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let texts = crate::i18n::catalog(Language::En);
                    editor.show(ui, form, entry(Language::En), texts);
                });
            });
        };
        frame(None, &mut form);
        // The second radio of the mode row is the flat amount.
        for key in [egui::Key::Tab, egui::Key::Tab, egui::Key::Space] {
            frame(Some(key), &mut form);
        }
        assert_eq!(form.mode, PricingMode::Flat);
    }
}
