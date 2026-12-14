//! What the owner types for a payment or a refund, its allocations and a
//! reversal, and how it is read. The backend applies every rule.

use wl_backend_api::{
    AllocationInput, CashAmounts, ClientId, DocumentTarget, FeeInput, FieldError, FieldId,
    FieldReason, Language, NewCashMovement, RateInput, Reversal,
};

use crate::forms::flow::{Dated, refused};
use crate::forms::input::Input;

fn given(text: &str) -> Option<String> {
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// One invoice or credit note to settle, with both amounts as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationRow {
    pub document: DocumentTarget,
    pub name: String,
    /// The document currency.
    pub currency: String,
    pub document_amount: String,
    pub cash_amount: String,
    pub effective_on: String,
}

impl AllocationRow {
    pub fn new(document: DocumentTarget, name: String, currency: String) -> Self {
        Self {
            document,
            name,
            currency,
            document_amount: String::new(),
            cash_amount: String::new(),
            effective_on: String::new(),
        }
    }

    /// Whether the cash amount is typed too: in another currency, or a refund
    /// of which only the net is known.
    pub fn confirms_cash(&self, cash_currency: &str, net_only: bool) -> bool {
        let refund = matches!(self.document, DocumentTarget::CreditNote(_));
        self.is_cross(cash_currency) || (refund && net_only)
    }

    /// Two currencies take two amounts; one currency takes one.
    pub fn is_cross(&self, cash_currency: &str) -> bool {
        let cash = cash_currency.trim();
        !cash.is_empty() && !cash.eq_ignore_ascii_case(&self.currency)
    }
}

/// Every amount is one the owner typed; none is suggested or derived.
fn allocation_inputs(
    rows: &[AllocationRow],
    cash_currency: &str,
    net_only: bool,
    input: &mut Input,
    errors: &mut Vec<FieldError>,
) -> Vec<AllocationInput> {
    let mut read = Vec::new();
    for row in rows {
        let cross = row.confirms_cash(cash_currency, net_only);
        let required = [
            (
                &row.document_amount,
                FieldId::AllocationDocumentAmount,
                true,
            ),
            (&row.cash_amount, FieldId::AllocationCashAmount, cross),
        ];
        for (text, field, needed) in required {
            if needed && text.trim().is_empty() {
                errors.push(refused(field, FieldReason::Required));
            }
        }
        let document = input.decimal(FieldId::AllocationDocumentAmount, &row.document_amount);
        let cash = cross
            .then(|| input.decimal(FieldId::AllocationCashAmount, &row.cash_amount))
            .flatten();
        let effective_on = input.date(FieldId::AllocationEffectiveOn, &row.effective_on);
        if let Some(document_amount) = document {
            read.push(AllocationInput {
                document: row.document,
                document_amount,
                cash_amount: cash,
                effective_on,
            });
        }
    }
    read
}

/// The allocation of a movement already recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllocationEntries {
    pub rows: Vec<AllocationRow>,
    /// Only the net of the movement is known.
    pub net_only: bool,
}

impl AllocationEntries {
    pub fn inputs(
        &self,
        cash_currency: &str,
        language: Language,
    ) -> Result<Vec<AllocationInput>, Vec<FieldError>> {
        let mut input = Input::new(language);
        let mut errors = Vec::new();
        if self.rows.is_empty() {
            errors.push(refused(FieldId::CashAllocations, FieldReason::Required));
        }
        let read = allocation_inputs(
            &self.rows,
            cash_currency,
            self.net_only,
            &mut input,
            &mut errors,
        );
        if let Err(unreadable) = input.finish(()) {
            errors.extend(unreadable);
        }
        if errors.is_empty() {
            Ok(read)
        } else {
            Err(errors)
        }
    }
}

/// A payment or a refund: the gross or only the observed net, its bank fee
/// and the documents it settles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entries {
    pub client: Option<ClientId>,
    pub on: String,
    pub currency: String,
    pub net_only: bool,
    pub amount: String,
    pub rate: String,
    pub rate_on: String,
    pub method: String,
    pub reference: String,
    pub notes: String,
    /// An empty amount is no fee. An empty currency or date is that of the
    /// receipt.
    pub fee_amount: String,
    pub fee_currency: String,
    pub fee_on: String,
    pub fee_rate: String,
    pub fee_rate_on: String,
    pub allocations: Vec<AllocationRow>,
}

impl Dated for Entries {
    fn on_mut(&mut self) -> &mut String {
        &mut self.on
    }
}

impl Entries {
    /// A rate without its own date is that of the received date.
    pub fn movement(&self, language: Language) -> Result<NewCashMovement, Vec<FieldError>> {
        let required = [
            (self.client.is_none(), FieldId::CashClient),
            (self.on.trim().is_empty(), FieldId::CashDate),
            (self.currency.trim().is_empty(), FieldId::CashCurrency),
            (self.amount.trim().is_empty(), FieldId::CashAmounts),
        ];
        let mut errors: Vec<FieldError> = required
            .into_iter()
            .filter(|(missing, _)| *missing)
            .map(|(_, field)| refused(field, FieldReason::Required))
            .collect();
        let mut input = Input::new(language);
        let date = input.date(FieldId::CashDate, &self.on);
        let amount = input.decimal(FieldId::CashAmounts, &self.amount);
        let rate = input.decimal(FieldId::CashRate, &self.rate);
        let rate_on = input.date(FieldId::CashRate, &self.rate_on);
        // A net-only receipt has no known split into gross and fee.
        let fee = (!self.net_only)
            .then(|| input.decimal(FieldId::CashFee, &self.fee_amount))
            .flatten();
        let (fee_on, fee_rate, fee_rate_on) = if fee.is_some() {
            (
                input.date(FieldId::CashFee, &self.fee_on),
                input.decimal(FieldId::CashFee, &self.fee_rate),
                input.date(FieldId::CashFee, &self.fee_rate_on),
            )
        } else {
            (None, None, None)
        };
        let allocations = allocation_inputs(
            &self.allocations,
            &self.currency,
            self.net_only,
            &mut input,
            &mut errors,
        );
        if let Err(unreadable) = input.finish(()) {
            errors.extend(unreadable);
        }
        let (Some(client), Some(date), Some(amount)) = (self.client, date, amount) else {
            return Err(errors);
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        let currency = self.currency.trim().to_uppercase();
        let fee = fee.map(|amount| {
            let fee_on = fee_on.unwrap_or(date);
            FeeInput {
                currency: given(&self.fee_currency)
                    .map_or_else(|| currency.clone(), |code| code.to_uppercase()),
                amount,
                rate: fee_rate.map(|rate| RateInput {
                    rate,
                    rate_on: fee_rate_on.unwrap_or(fee_on),
                    catalogue_rate: None,
                }),
                fee_on,
            }
        });
        Ok(NewCashMovement {
            client,
            currency,
            date,
            amounts: if self.net_only {
                CashAmounts::NetOnly(amount)
            } else {
                CashAmounts::Gross(amount)
            },
            rate: rate.map(|rate| RateInput {
                rate,
                rate_on: rate_on.unwrap_or(date),
                catalogue_rate: None,
            }),
            fee,
            method: given(&self.method),
            reference: given(&self.reference),
            notes: given(&self.notes),
            allocations,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReversalEntries {
    pub on: String,
    pub reason: String,
}

impl Dated for ReversalEntries {
    fn on_mut(&mut self) -> &mut String {
        &mut self.on
    }
}

impl ReversalEntries {
    pub fn reversal(&self, language: Language) -> Result<Reversal, Vec<FieldError>> {
        let mut input = Input::new(language);
        let on = input.date(FieldId::ReversalEffectiveOn, &self.on);
        input.finish(())?;
        let reason = given(&self.reason);
        let mut errors = Vec::new();
        if on.is_none() {
            errors.push(refused(FieldId::ReversalEffectiveOn, FieldReason::Required));
        }
        if reason.is_none() {
            errors.push(refused(FieldId::ReversalReason, FieldReason::Required));
        }
        match (on, reason) {
            (Some(effective_on), Some(reason)) => Ok(Reversal {
                effective_on,
                reason,
            }),
            _ => Err(errors),
        }
    }
}
