//! Jobs, quotes and price lists.

use super::csv::{Cell, Layout, Sheet, text};
use super::money::{country, invoice_client};
use super::numbers::{Locale, dated, decimal, rate};
use super::parties::{ITALIAN, client_id};

pub const JOBS: usize = 120;
pub const QUOTES: usize = 30;
pub const INVOICES: usize = 60;
pub const PRICE_LISTS: usize = 5;
pub const PRICE_ITEMS: usize = 20;

pub const ISO: Layout = Layout {
    delimiter: ',',
    eol: "\n",
};

pub fn invoice_id(number: usize) -> String {
    format!("INV-{number:04}")
}

/// Each invoice carries two jobs; every tenth job is not invoiced yet.
pub fn jobs() -> Sheet {
    let mut sheet = Sheet::new(
        ITALIAN,
        &[
            "ID",
            "CLIENT_ID",
            "INVOICE_ID",
            "TITLE",
            "STATUS",
            "SRC_LANG",
            "TGT_LANG",
            "WORDS",
            "WORD_RATE",
            "CURRENCY",
            "DELIVERY",
        ],
    );
    for j in 0..JOBS {
        let invoice = j % INVOICES + 1;
        let client = invoice_client(invoice);
        let kind = ["contratto", "manuale", "brevetto", "sito web", "catalogo"][j % 5];
        sheet.push(vec![
            text(format!("J-{:04}", j + 1)),
            text(client_id(client)),
            if j % 10 == 9 {
                Cell::Null
            } else {
                text(invoice_id(invoice))
            },
            text(format!("Traduzione {kind} \u{2013} lotto {:03}", j + 1)),
            text(if j == 76 {
                "ZZ"
            } else {
                ["N", "W", "D", "I"][j % 4]
            }),
            text("it"),
            text(["en", "fr", "de", "es"][j % 4]),
            if j % 17 == 16 {
                Cell::Empty
            } else {
                text((800 + j * 37 % 9000).to_string())
            },
            if j % 23 == 22 {
                Cell::Null
            } else {
                text(rate(800 + 50 * (j % 5) as i64, Locale::It))
            },
            text(country(client).1.code()),
            text(dated(j, Locale::It)),
        ]);
    }
    sheet
}

pub fn quotes() -> Sheet {
    let mut sheet = Sheet::new(
        ISO,
        &[
            "ID",
            "CLIENT_ID",
            "JOB_ID",
            "STATUS",
            "TOTAL",
            "CURRENCY",
            "QUOTE_DATE",
        ],
    );
    for q in 0..QUOTES {
        let client = invoice_client(q % INVOICES + 1);
        let currency = country(client).1;
        let total = match q {
            11 => Cell::Null,
            19 => Cell::Empty,
            _ => text(decimal(
                5_000 + (q as i64 * 1_234) % 90_000,
                currency.scale(),
                Locale::Iso,
            )),
        };
        sheet.push(vec![
            text(format!("Q-{:04}", q + 1)),
            text(client_id(client)),
            text(format!("J-{:04}", q + 1)),
            text(if q == 6 { "?" } else { ["O", "A", "R"][q % 3] }),
            total,
            text(currency.code()),
            text(dated(q, Locale::Iso)),
        ]);
    }
    sheet
}

pub fn price_lists() -> Sheet {
    let mut sheet = Sheet::new(ISO, &["ID", "NAME", "CURRENCY", "CLIENT_ID"]);
    let names = [
        "Listino standard",
        "Listino legale",
        "Listino tecnico",
        "Listino editoriale",
        "Cennik \u{142}\u{F3}dzki",
    ];
    let currencies = ["EUR", "EUR", "USD", "GBP", "EUR"];
    for i in 0..PRICE_LISTS {
        sheet.push(vec![
            text(format!("PL-{:03}", i + 1)),
            text(format!("{} (synthetic)", names[i])),
            text(currencies[i]),
            if i == 0 {
                Cell::Null
            } else {
                text(client_id(i * 7 - 1))
            },
        ]);
    }
    sheet
}

pub fn price_items() -> Sheet {
    let mut sheet = Sheet::new(
        ITALIAN,
        &[
            "ID",
            "PRICELIST_ID",
            "SERVICE",
            "UNIT",
            "PRICE",
            "VALID_FROM",
            "NOTE",
        ],
    );
    for i in 0..PRICE_ITEMS {
        sheet.push(vec![
            text(format!("PI-{:03}", i + 1)),
            text(format!("PL-{:03}", i % PRICE_LISTS + 1)),
            text(["Traduzione", "Revisione", "Correzione", "Interpretariato"][i % 4]),
            text(if i == 13 {
                "X?"
            } else {
                ["parola", "ora", "cartella", "pagina"][i % 4]
            }),
            if i == 5 {
                Cell::Empty
            } else {
                text(rate(400 + 125 * i as i64, Locale::It))
            },
            text(dated(i, Locale::It)),
            match i % 4 {
                0 => text("tariffa minima 25,00 \u{20AC}"),
                1 => Cell::Null,
                _ => Cell::Empty,
            },
        ]);
    }
    sheet
}
