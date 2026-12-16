//! The display block of a render snapshot, for one language.
//!
//! Formatter 1 writes what the core already computed: it places marks around
//! canonical decimal text and never does arithmetic.

use wl_backend_api::Language;
use wl_backend_api::snapshot::{
    ComponentLine, CreditNoteSnapshot, DocumentHead, InvoiceSnapshot, Line, MoneyValue, Totals,
};
use wl_domain::CivilDate;

/// The version of the formatter, recorded in every snapshot.
pub const FORMATTER: u32 = 1;

const ITALIAN_MONTHS: [&str; 12] = [
    "gennaio",
    "febbraio",
    "marzo",
    "aprile",
    "maggio",
    "giugno",
    "luglio",
    "agosto",
    "settembre",
    "ottobre",
    "novembre",
    "dicembre",
];
const ENGLISH_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A canonical amount as printed: `1.234,56 €` in Italian, `€1,234.56` in
/// English. Only the euro has a symbol; other currencies keep their code.
pub fn money_text(language: Language, amount: &str, currency: &str) -> String {
    let unsigned = amount.strip_prefix('-');
    let sign = if unsigned.is_some() { "-" } else { "" };
    let unsigned = unsigned.unwrap_or(amount);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let (group, mark) = match language {
        Language::It => ('.', ','),
        Language::En => (',', '.'),
    };
    let mut number = grouped(whole, group);
    if let Some(fraction) = fraction {
        number.push(mark);
        number.push_str(fraction);
    }
    match (language, currency) {
        (Language::It, "EUR") => format!("{sign}{number} €"),
        (Language::It, code) => format!("{sign}{number} {code}"),
        (Language::En, "EUR") => format!("{sign}€{number}"),
        (Language::En, code) => format!("{sign}{code} {number}"),
    }
}

/// A long date in the document language.
pub fn date_text(language: Language, date: CivilDate) -> String {
    let months = match language {
        Language::It => &ITALIAN_MONTHS,
        Language::En => &ENGLISH_MONTHS,
    };
    let month = usize::from(date.month()).saturating_sub(1);
    let name = months.get(month).copied().unwrap_or_default();
    format!("{} {name} {}", date.day(), date.year())
}

fn grouped(digits: &str, separator: char) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}

/// Fills the display members of an invoice for `language`.
pub fn invoice(snapshot: &mut InvoiceSnapshot, language: Language) {
    snapshot.formatter = FORMATTER;
    head(&mut snapshot.document, language);
    lines(&mut snapshot.lines, language);
    components(&mut snapshot.components, language);
    totals(&mut snapshot.totals, language);
    if let Some(fx) = &mut snapshot.fx {
        fx.rate_on.display = date_text(language, fx.rate_on.date);
    }
}

/// Fills the display members of a credit note for `language`.
pub fn credit_note(snapshot: &mut CreditNoteSnapshot, language: Language) {
    snapshot.formatter = FORMATTER;
    head(&mut snapshot.document, language);
    let invoiced_on = &mut snapshot.invoice.issue_on;
    invoiced_on.display = date_text(language, invoiced_on.date);
    lines(&mut snapshot.lines, language);
    components(&mut snapshot.components, language);
    totals(&mut snapshot.totals, language);
    if let Some(fx) = &mut snapshot.fx {
        fx.rate_on.display = date_text(language, fx.rate_on.date);
    }
}

fn head(document: &mut DocumentHead, language: Language) {
    document.language = code(language).to_owned();
    let printed = |date: Option<CivilDate>| date.map(|date| date_text(language, date));
    document.display.issue_on = printed(document.issue_on);
    document.display.due_on = printed(document.due_on);
}

/// The code a snapshot writes its language as.
pub(crate) fn code(language: Language) -> &'static str {
    match language {
        Language::It => "it",
        Language::En => "en",
    }
}

fn money(value: &mut MoneyValue, language: Language) {
    value.display = money_text(language, &value.amount.0, &value.currency);
}

fn lines(lines: &mut [Line], language: Language) {
    for line in lines {
        money(&mut line.amount, language);
    }
}

fn components(components: &mut [ComponentLine], language: Language) {
    for component in components {
        money(&mut component.amount, language);
    }
}

fn totals(totals: &mut Totals, language: Language) {
    money(&mut totals.net, language);
    money(&mut totals.tax_total, language);
    money(&mut totals.total, language);
    if let Some(base) = &mut totals.base_total {
        money(base, language);
    }
}
