//! Opaque tables, the tables that must be skipped, and the two edge files.

use super::csv::{Cell, Layout, Sheet, text};
use super::parties::ITALIAN;
use super::work::ISO;

const COMMA_CRLF: Layout = Layout {
    delimiter: ',',
    eol: "\r\n",
};

pub fn custom_fields() -> Sheet {
    let mut sheet = Sheet::new(COMMA_CRLF, &["ID", "ENTITY", "ENTITY_KEY", "NAME", "VALUE"]);
    for i in 0..15 {
        let (entity, key) = if i % 2 == 0 {
            ("CCLIENT", format!("C-{:04}", i + 1))
        } else {
            ("CJOB", format!("J-{:04}", i + 1))
        };
        sheet.push(vec![
            text(format!("CF-{:03}", i + 1)),
            text(entity),
            text(key),
            text(["Settore", "Priorit\u{E0}", "Codice interno"][i % 3]),
            match i {
                3 => text("\u{65E5}\u{672C}\u{8A9E}\u{306E}\u{5099}\u{8003} (synthetic)"),
                4 => Cell::Null,
                5 => Cell::Empty,
                _ => text(format!("valore sintetico {}", i + 1)),
            },
        ]);
    }
    sheet
}

pub fn saved_filters() -> Sheet {
    let mut sheet = Sheet::new(ISO, &["ID", "NAME", "QUERY", "OWNER"]);
    let queries = [
        "STATUS = 'A'",
        "STATUS IN ('A','S')",
        "COUNTRY = 'IT' AND STATUS = 'A'",
        "CURRENCY <> 'EUR'",
        "CREATED >= '2024-01-01'",
        "NOTES IS NULL",
    ];
    for (i, query) in queries.iter().enumerate() {
        sheet.push(vec![
            text(format!("SF-{:03}", i + 1)),
            text(format!("Filtro sintetico {}", i + 1)),
            text(*query),
            text("owner-sintetico"),
        ]);
    }
    sheet
}

pub fn knowledge() -> Sheet {
    let mut sheet = Sheet::new(ITALIAN, &["ID", "TITLE", "BODY"]);
    for i in 0..8 {
        sheet.push(vec![
            text(format!("KB-{:03}", i + 1)),
            text(format!("Procedura n. {}", i + 1)),
            text(format!(
                "Riga uno\nRiga due \u{2013} costo 12,00 \u{20AC} (nota {})",
                i + 1
            )),
        ]);
    }
    sheet
}

/// Credential table: every value is an obvious placeholder.
pub fn mail_accounts() -> Sheet {
    let mut sheet = Sheet::new(ITALIAN, &["ID", "HOST", "USER", "PASSWORD", "PORT"]);
    for i in 1..=3 {
        sheet.push(vec![
            text(format!("MA-{i:03}")),
            text("mail.example.invalid"),
            text(format!("synthetic-user-{i}")),
            text(format!("NOT-A-SECRET-SYNTHETIC-{i}")),
            text("587"),
        ]);
    }
    sheet
}

/// Access-policy table: the import must never carry it over.
pub fn access_policy() -> Sheet {
    let mut sheet = Sheet::new(ISO, &["ID", "ROLE", "RULE", "PIN"]);
    for (i, (role, rule)) in [("reader", "deny export"), ("writer", "allow edit")]
        .iter()
        .enumerate()
    {
        sheet.push(vec![
            text(format!("AP-{:03}", i + 1)),
            text(*role),
            text(*rule),
            text(format!("NOT-A-SECRET-POLICY-{}", i + 1)),
        ]);
    }
    sheet
}

/// A client-like file in UTF-16LE with no BOM (EC-52).
pub fn no_bom_sheet() -> Sheet {
    let mut sheet = Sheet::new(ITALIAN, &["ID", "NAME"]);
    sheet.push(vec![
        text("C-9001"),
        text("Client\u{E9} senza BOM (synthetic)"),
    ]);
    sheet
}

/// A CP1252 file that holds bytes the code page leaves undefined (EC-52).
pub fn undefined_bytes_sheet() -> Sheet {
    let mut sheet = Sheet::new(ITALIAN, &["ID", "NAME"]);
    sheet.push(vec![
        text("C-9002"),
        text("Byte \u{81} e \u{8D} indefiniti (synthetic)"),
    ]);
    sheet
}
