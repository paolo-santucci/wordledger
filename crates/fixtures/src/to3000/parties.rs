//! Clients and contacts.

use super::csv::{Cell, Layout, Sheet, text};
use super::money::country;
use super::numbers::{Locale, dated};

pub const CLIENTS: usize = 40;
pub const CONTACTS: usize = 50;

pub const ITALIAN: Layout = Layout {
    delimiter: ';',
    eol: "\r\n",
};

const COMPANY: [&str; 10] = [
    "Alderi\u{E0}",
    "Brunvik",
    "Calvessa",
    "D\u{F6}rinth",
    "\u{C9}varelle",
    "Fanshaw",
    "Gorvan\u{E9}",
    "Halvick",
    "Istrel",
    "Jorvane",
];
const LINE: [&str; 5] = ["Linguistica", "Traduzioni", "Editoria", "Servizi", "Studio"];
const FIRST: [&str; 8] = [
    "Zo\u{EB}",
    "Andr\u{E9}",
    "Ren\u{E9}e",
    "S\u{F8}ren",
    "Chlo\u{E9}",
    "J\u{F6}rg",
    "Ilse",
    "Matteo",
];
const LAST: [&str; 10] = [
    "Aldermere",
    "Bellwether",
    "Corvinus",
    "Dunmarrow",
    "Estherby",
    "Fairweather",
    "Glenhollow",
    "Hartsfeld",
    "Ivorwood",
    "Kestrelby",
];

pub fn client_id(index: usize) -> String {
    format!("C-{:04}", index + 1)
}

pub fn clients() -> Sheet {
    let mut sheet = Sheet::new(
        ITALIAN,
        &[
            "ID", "NAME", "VAT_NO", "COUNTRY", "CURRENCY", "STATUS", "CREATED", "NOTES", "XCUSTOM1",
        ],
    );
    for index in 0..CLIENTS {
        let (country, currency) = country(index);
        sheet.push(vec![
            text(client_id(index)),
            text(format!(
                "{} {} (synthetic)",
                COMPANY[index % 10],
                LINE[index / 10 % 5]
            )),
            vat(index),
            text(country),
            text(currency.code()),
            text(if index == 12 {
                "X9"
            } else if index % 6 == 5 {
                "S"
            } else {
                "A"
            }),
            text(dated(index, Locale::It)),
            note(index),
            text(format!("legacy-flag-{:04}", index + 1)),
        ]);
    }
    sheet
}

fn vat(index: usize) -> Cell {
    if index % 7 == 3 {
        Cell::Null
    } else if index % 11 == 5 {
        Cell::Empty
    } else {
        text(format!("SYN-0000-{:04}", index + 1))
    }
}

fn note(index: usize) -> Cell {
    match (index, index % 5) {
        (4, _) => text("Prima riga\nSeconda riga con \"virgolette\""),
        (_, 0) => text("Paga a 30 giorni \u{2013} tariffa 0,08 \u{20AC}/parola"),
        (_, 1) => text("Referente: l\u{2019}ufficio acquisti"),
        (_, 2) => Cell::Empty,
        (_, 3) => Cell::Null,
        _ => text(format!("Cliente sintetico n. {}", index + 1)),
    }
}

pub fn contacts() -> Sheet {
    let mut sheet = Sheet::new(
        ITALIAN,
        &["ID", "CLIENT_ID", "FULL_NAME", "EMAIL", "PHONE", "ROLE"],
    );
    for k in 0..CONTACTS {
        let name = if k == 6 {
            "\u{141}ukasz Aldermere".to_owned()
        } else {
            format!("{} {}", FIRST[k % 8], LAST[k * 3 % 10])
        };
        sheet.push(vec![
            text(format!("P-{:04}", k + 1)),
            text(client_id(k % CLIENTS)),
            text(name),
            if k % 9 == 8 {
                Cell::Null
            } else {
                text(format!(
                    "contact{:04}@c{:04}.example.invalid",
                    k + 1,
                    k % CLIENTS + 1
                ))
            },
            if k % 6 == 5 {
                Cell::Empty
            } else {
                text(format!("000-000-{:04}", k + 1))
            },
            text(if k == 20 {
                "Q9"
            } else {
                ["B", "T", "M"][k % 3]
            }),
        ]);
    }
    sheet
}
