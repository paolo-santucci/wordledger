//! The money columns of the finance tables, each under the currency of the row
//! that holds it.

use std::collections::BTreeMap;

use wl_domain::{DomainError, FinCashRow, FinPostingRow, FinanceRows, RecordId};

type Add<'a> = dyn FnMut(&str, &str, i64) -> Result<(), DomainError> + 'a;

/// Currencies by record.
type Currencies<'a> = BTreeMap<RecordId, &'a str>;

fn of<'a>(currencies: &Currencies<'a>, id: Option<RecordId>) -> Result<&'a str, DomainError> {
    id.and_then(|id| currencies.get(&id).copied())
        .ok_or(DomainError::InvalidValue)
}

pub fn finance_totals(rows: &FinanceRows, add: &mut Add<'_>) -> Result<(), DomainError> {
    document_totals(rows, add)?;
    cash_totals("fin_payment", &rows.payments, add)?;
    cash_totals("fin_refund", &rows.refunds, add)?;
    for fee in &rows.bank_fees {
        add("fin_bank_fee.amount_minor", &fee.currency, fee.amount_minor)?;
        add(
            "fin_bank_fee.base_minor",
            &fee.base_currency,
            fee.base_minor,
        )?;
    }
    settlement_totals(rows, add)
}

fn document_totals(rows: &FinanceRows, add: &mut Add<'_>) -> Result<(), DomainError> {
    let mut documents = Currencies::new();
    for row in &rows.invoices {
        documents.insert(row.id, &row.currency);
        if let Some(issue) = &row.issue {
            posting_totals("fin_invoice", &row.currency, &issue.posting, add)?;
        }
    }
    for row in &rows.credit_notes {
        documents.insert(row.id, &row.currency);
        if let Some(issue) = &row.issue {
            posting_totals("fin_credit_note", &row.currency, &issue.posting, add)?;
            let reduction = issue.reduction_minor;
            add("fin_credit_note.reduction_minor", &row.currency, reduction)?;
            let refundable = issue.refundable_minor;
            add(
                "fin_credit_note.refundable_minor",
                &row.currency,
                refundable,
            )?;
        }
    }
    for line in &rows.invoice_lines {
        let currency = of(&documents, Some(line.invoice_id))?;
        add("fin_invoice_line.amount_minor", currency, line.amount_minor)?;
    }
    for line in &rows.credit_note_lines {
        let currency = of(&documents, Some(line.credit_note_id))?;
        add(
            "fin_credit_note_line.amount_minor",
            currency,
            line.amount_minor,
        )?;
    }
    for component in &rows.components {
        let owner = component.invoice_id.or(component.credit_note_id);
        let currency = of(&documents, owner)?;
        let columns = [
            ("fin_component.fixed_minor", component.fixed_minor),
            ("fin_component.basis_minor", component.basis_minor),
            ("fin_component.amount_minor", component.amount_minor),
        ];
        for (column, minor) in columns {
            if let Some(minor) = minor {
                add(column, currency, minor)?;
            }
        }
    }
    Ok(())
}

/// The columns an issued invoice and an issued credit note share.
fn posting_totals(
    table: &str,
    currency: &str,
    posting: &FinPostingRow,
    add: &mut Add<'_>,
) -> Result<(), DomainError> {
    let columns = [
        ("lines_total_minor", posting.lines_total_minor),
        ("net_minor", posting.net_minor),
        ("tax_basis_minor", posting.tax_basis_minor),
        ("tax_total_minor", posting.tax_total_minor),
        ("total_minor", posting.total_minor),
    ];
    for (column, minor) in columns {
        add(&format!("{table}.{column}"), currency, minor)?;
    }
    let column = format!("{table}.base_total_minor");
    add(&column, &posting.base_currency, posting.base_total_minor)
}

fn cash_totals(table: &str, rows: &[FinCashRow], add: &mut Add<'_>) -> Result<(), DomainError> {
    for row in rows {
        let columns = [
            ("gross_minor", &row.currency, row.gross_minor),
            ("observed_net_minor", &row.currency, row.observed_net_minor),
            ("base_gross_minor", &row.base_currency, row.base_gross_minor),
        ];
        for (column, currency, minor) in columns {
            if let Some(minor) = minor {
                add(&format!("{table}.{column}"), currency, minor)?;
            }
        }
    }
    Ok(())
}

fn settlement_totals(rows: &FinanceRows, add: &mut Add<'_>) -> Result<(), DomainError> {
    let mut bases = Currencies::new();
    for row in &rows.settlements {
        bases.insert(row.id, &row.base_currency);
        if let Some(minor) = row.difference_minor {
            add("fin_settlement.difference_minor", &row.base_currency, minor)?;
        }
    }
    for leg in &rows.settlement_legs {
        add(
            "fin_settlement_leg.amount_minor",
            &leg.currency,
            leg.amount_minor,
        )?;
        if let Some(minor) = leg.base_minor {
            let base = of(&bases, Some(leg.settlement_id))?;
            add("fin_settlement_leg.base_minor", base, minor)?;
        }
    }
    // The generator posts no reversal, so there is no share adjustment to add.
    Ok(())
}
