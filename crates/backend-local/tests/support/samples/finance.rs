//! Invoices, credit notes, cash, settlements, reports, rates, batches and numbering.

use super::*;

pub(super) fn invoices(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::FinanceToday => Sample {
            success: external(|b| b.finance_today().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::InvoiceList => paged(|b, p| b.list_invoices(&InvoiceQuery::default(), p).map(drop)),
        Op::InvoiceBillableJobs => {
            paged(|b, p| b.billable_jobs(&BillableQuery::default(), p).map(drop))
        }
        Op::InvoiceGet => found(world.issued().id, |b, id| b.invoice(id).map(drop)),
        Op::InvoiceCalculate => found(world.draft().id, |b, id| {
            b.calculate_invoice(&CalculateInvoice::Draft(id)).map(drop)
        }),
        Op::InvoiceCreateDraft => {
            let request = world.new_draft();
            let orphan = NewInvoiceDraft {
                client: unknown(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    b.create_invoice_draft(&request, key("invoice").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_invoice_draft(&orphan, None).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::InvoiceUpdateDraft => {
            let draft = world.draft();
            let id = draft.id;
            revised(draft.revision, move |b, revision| {
                let patch = InvoiceDraftPatch {
                    notes: Patch::Set("Synthetic".into()),
                    ..InvoiceDraftPatch::default()
                };
                b.update_invoice_draft(id, revision, &patch).map(drop)
            })
        }
        Op::InvoiceDiscardDraft => {
            // The success removes its draft, so the stale request names another.
            let (draft, kept) = (world.draft(), world.draft());
            both(
                external(move |b| b.discard_invoice_draft(draft.id, draft.revision).map(drop)),
                external(move |b| {
                    b.discard_invoice_draft(kept.id, kept.revision + NEVER_READ)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::InvoiceIssue => {
            let draft = world.draft();
            let id = draft.id;
            revised(draft.revision, move |b, revision| {
                let key = key("issue");
                confirmed(|ex| {
                    b.issue_invoice(
                        id,
                        revision,
                        &issue_request(),
                        key.as_ref(),
                        ex,
                        &wl_backend_api::CancelToken::default(),
                    )
                })
            })
        }
        Op::InvoiceVoid => {
            let issued = world.issued();
            let id = issued.id;
            revised(issued.revision, move |b, revision| {
                confirmed(|ex| b.void_invoice(id, revision, &void_request(), ex))
            })
        }
        Op::InvoiceCorrect => {
            let voided = world.voided();
            let id = voided.id;
            revised(voided.revision, move |b, revision| {
                b.correct_invoice(id, revision, key("correct").as_ref())
                    .map(drop)
            })
        }
        _ => unreachable!("{op:?} is not an invoice operation"),
    }
}

pub(super) fn credit_notes(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let ids = |view: CreditNoteView| (CreditNoteId(view.row.id.id), view.row.revision);
    match op {
        Op::CreditNoteList => paged(|b, p| {
            b.list_credit_notes(&CreditNoteQuery::default(), p)
                .map(drop)
        }),
        Op::CreditNoteGet => {
            let (id, _) = ids(world.credit_draft());
            found(id, |b, id| b.credit_note(id).map(drop))
        }
        Op::CreditNoteCreateDraft => {
            let request = new_credit(world.issued().id);
            both(
                external(move |b| {
                    b.create_credit_note_draft(&request, key("credit").as_ref())
                        .map(drop)
                }),
                external(|b| {
                    b.create_credit_note_draft(&new_credit(unknown()), None)
                        .map(drop)
                }),
                BackendError::NotFound,
            )
        }
        Op::CreditNoteUpdateDraft => {
            let (id, seen) = ids(world.credit_draft());
            revised(seen, move |b, revision| {
                let patch = CreditNotePatch {
                    notes: Patch::Set("Synthetic".into()),
                    ..CreditNotePatch::default()
                };
                b.update_credit_note_draft(id, revision, &patch).map(drop)
            })
        }
        Op::CreditNoteDiscardDraft => {
            let (id, seen) = ids(world.credit_draft());
            let (kept, unread) = ids(world.credit_draft());
            both(
                external(move |b| b.discard_credit_note_draft(id, seen).map(drop)),
                external(move |b| {
                    b.discard_credit_note_draft(kept, unread + NEVER_READ)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::CreditNoteIssue => {
            let (id, seen) = ids(world.credit_draft());
            revised(seen, move |b, revision| {
                let request = IssueCreditNote {
                    document: crate::profile::issuing::options(),
                    issue_on: date(),
                };
                let key = key("credit-issue");
                confirmed(|ex| {
                    b.issue_credit_note(
                        id,
                        revision,
                        &request,
                        key.as_ref(),
                        ex,
                        &wl_backend_api::CancelToken::default(),
                    )
                })
            })
        }
        Op::CreditNoteVoid => {
            let (id, seen) = ids(world.issued_credit_of(world.issued().id));
            revised(seen, move |b, revision| {
                confirmed(|ex| b.void_credit_note(id, revision, &void_request(), ex))
            })
        }
        _ => unreachable!("{op:?} is not a credit note operation"),
    }
}

/// A payment or refund to record, and one for a client that is not there.
fn recorded(
    client: ClientId,
    run: impl Fn(&dyn External, &NewCashMovement) -> Result<()> + Copy + 'static,
) -> Sample {
    both(
        external(move |b| run(b, &movement(client, Vec::new()))),
        external(move |b| run(b, &movement(unknown(), Vec::new()))),
        BackendError::NotFound,
    )
}

pub(super) fn cash(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::PaymentList => paged(|b, p| b.list_payments(&CashQuery::default(), p).map(drop)),
        Op::RefundList => paged(|b, p| b.list_refunds(&CashQuery::default(), p).map(drop)),
        Op::PaymentGet => {
            let (_, view) = world.open_payment();
            found(PaymentId(view.row.id.id), |b, id| b.payment(id).map(drop))
        }
        Op::RefundGet => {
            let (_, view) = world.open_refund();
            found(RefundId(view.row.id.id), |b, id| b.refund(id).map(drop))
        }
        Op::PaymentRecord => recorded(world.client().id, |b, request| {
            let key = key("payment");
            confirmed(|ex| b.record_payment(request, key.as_ref(), ex))
        }),
        Op::RefundRecord => recorded(world.refundable().0, |b, request| {
            let key = key("refund");
            confirmed(|ex| b.record_refund(request, key.as_ref(), ex))
        }),
        Op::PaymentAllocate => {
            let (invoice, view) = world.open_payment();
            let (invoice, id) = (invoice.id, PaymentId(view.row.id.id));
            revised(view.row.revision, move |b, revision| {
                let allocations = [to_invoice(invoice)];
                let key = key("allocate");
                confirmed(|ex| b.allocate_payment(id, revision, &allocations, key.as_ref(), ex))
            })
        }
        Op::RefundAllocate => {
            let (credit, view) = world.open_refund();
            let id = RefundId(view.row.id.id);
            revised(view.row.revision, move |b, revision| {
                let allocations = [allocation(DocumentTarget::CreditNote(credit))];
                let key = key("allocate-refund");
                confirmed(|ex| b.allocate_refund(id, revision, &allocations, key.as_ref(), ex))
            })
        }
        Op::PaymentReverse => {
            let (_, view) = world.open_payment();
            let id = PaymentId(view.row.id.id);
            revised(view.row.revision, move |b, revision| {
                confirmed(|ex| b.reverse_payment(id, revision, &reversal(), ex))
            })
        }
        Op::RefundReverse => {
            let (_, view) = world.open_refund();
            let id = RefundId(view.row.id.id);
            revised(view.row.revision, move |b, revision| {
                confirmed(|ex| b.reverse_refund(id, revision, &reversal(), ex))
            })
        }
        _ => unreachable!("{op:?} is not a cash operation"),
    }
}

pub(super) fn settlements(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let paid = || {
        let (invoice, payment) = world.paid();
        let settlement = payment.settlements[0].id.unwrap();
        (invoice.revision, settlement)
    };
    match op {
        Op::SettlementGet => found(paid().1, |b, id| b.settlement(id).map(drop)),
        Op::SettlementSimulate => found(paid().1, |b, settlement| {
            let proposal = SettlementProposal::Reverse {
                settlement,
                effective_on: date(),
            };
            b.simulate_settlement(&proposal).map(drop)
        }),
        Op::SettlementReverse => {
            let (seen, id) = paid();
            revised(seen, move |b, revision| {
                confirmed(|ex| b.reverse_settlement(id, revision, &reversal(), ex))
            })
        }
        Op::AdjustmentRecord => {
            let invoice = world.issued().id;
            both(
                external(move |b| {
                    let key = key("adjustment");
                    confirmed(|ex| b.record_adjustment(&adjustment(invoice), key.as_ref(), ex))
                }),
                external(|b| confirmed(|ex| b.record_adjustment(&adjustment(unknown()), None, ex))),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a settlement operation"),
    }
}

fn period(from: CivilDate, to: CivilDate) -> SummaryQuery {
    SummaryQuery {
        from,
        to,
        client: None,
    }
}

fn export_of(from: CivilDate, to: CivilDate) -> ExportRequest {
    ExportRequest {
        report: ReportKind::Summary(period(from, to)),
        format: ExportFormat::Csv,
    }
}

/// The day before [`date`]: a period ending there ends before it starts.
fn too_early() -> CivilDate {
    CivilDate::parse("2001-02-02").unwrap()
}

fn date_order() -> BackendError {
    BackendError::Validation(FieldError {
        field: FieldId::SummaryTo,
        reason: FieldReason::DateOrder,
    })
}

pub(super) fn reports(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let account = |client| AccountQuery {
        client,
        as_of: None,
    };
    match op {
        Op::AccountGet => {
            let client = world.paid().0.client;
            both(
                external(move |b| {
                    let query = AccountQuery {
                        client,
                        as_of: None,
                    };
                    b.client_account(&query).map(drop)
                }),
                external(|b| {
                    let query = AccountQuery {
                        client: unknown(),
                        as_of: None,
                    };
                    b.client_account(&query).map(drop)
                }),
                BackendError::NotFound,
            )
        }
        Op::AccountActivity => {
            let query = account(world.paid().0.client);
            let refused = query.clone();
            let (page, error) = page_of_none();
            both(
                external(move |b| {
                    b.account_activity(&query, &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.account_activity(&refused, &page).map(drop)),
                error,
            )
        }
        Op::FinanceSummary => both(
            external(|b| b.financial_summary(&period(date(), date())).map(drop)),
            external(|b| b.financial_summary(&period(date(), too_early())).map(drop)),
            date_order(),
        ),
        Op::FinanceRealizedFx => paged(|b, p| b.realized_fx(&period(date(), date()), p).map(drop)),
        Op::FinanceValuation => {
            let valuation = |currency: &str| ValuationQuery {
                as_of: date(),
                client: None,
                overrides: vec![RateOverride {
                    currency: currency.into(),
                    rate: "0.9".into(),
                }],
            };
            let (foreign, base) = (valuation("USD"), valuation("EUR"));
            both(
                external(move |b| b.valuation(&foreign).map(drop)),
                external(move |b| b.valuation(&base).map(drop)),
                BackendError::Rule(RuleViolation::RateNotAllowed),
            )
        }
        Op::FinanceExport => both(
            external(|b| b.export_report(&export_of(date(), date())).map(drop)),
            external(|b| b.export_report(&export_of(date(), too_early())).map(drop)),
            date_order(),
        ),
        Op::FinanceSaveExport => {
            let folder = tempfile::tempdir().unwrap();
            both(
                owner(move |b| {
                    let destination = folder.path().join("summary.csv");
                    b.save_export(&export_of(date(), date()), &destination)
                        .map(drop)
                }),
                owner(|b| {
                    let relative = Path::new("summary.csv");
                    b.save_export(&export_of(date(), date()), relative)
                        .map(drop)
                }),
                BackendError::DestinationRejected(PathRejection::NotAbsolute),
            )
        }
        _ => unreachable!("{op:?} is not a report operation"),
    }
}

pub(super) fn rates(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::FxRateList => paged(|b, p| b.list_rates(&RateQuery::default(), p).map(drop)),
        Op::FxRateSuggest => Sample {
            success: external(|b| {
                let key = RateKey {
                    currency: "USD".into(),
                    on: date(),
                };
                b.suggest_rate(&key).map(drop)
            }),
            refusal: Refusal::AccessOnly,
        },
        Op::FxRateAdd => {
            let request = world.new_rate();
            let base = NewExchangeRate {
                currency: "EUR".into(),
                ..world.new_rate()
            };
            both(
                external(move |b| confirmed(|ex| b.add_rate(&request, key("rate").as_ref(), ex))),
                external(move |b| confirmed(|ex| b.add_rate(&base, None, ex))),
                BackendError::Rule(RuleViolation::RateNotAllowed),
            )
        }
        Op::FxRateSupersede => {
            let view = world.rate();
            let request = NewExchangeRate {
                currency: view.currency,
                rate: "0.95".into(),
                rate_on: view.rate_on,
                note: None,
            };
            let id = view.id;
            revised(view.revision, move |b, revision| {
                confirmed(|ex| b.supersede_rate(id, revision, &request, ex))
            })
        }
        _ => unreachable!("{op:?} is not a rate operation"),
    }
}

fn no_jobs() -> InvoiceBatchRequest {
    InvoiceBatchRequest {
        selection: BatchSelection::default(),
        components: Vec::new(),
    }
}

fn no_payments() -> PaymentBatchRequest {
    PaymentBatchRequest { items: Vec::new() }
}

fn batch_key() -> IdempotencyKey {
    key("batch").unwrap()
}

/// One completed job to invoice.
fn one_job(world: &World) -> InvoiceBatchRequest {
    let client = world.client().id;
    let mut request = no_jobs();
    request.selection.jobs = vec![world.billable_job(client)];
    request
}

/// One payment of an issued invoice.
fn one_payment(world: &World) -> PaymentBatchRequest {
    let invoice = world.issued();
    let movement = NewCashMovementDraft {
        client: invoice.client,
        currency: "EUR".into(),
        date: date(),
        amounts: Some(CashAmounts::Gross("12.50".into())),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        allocations: vec![to_invoice(invoice.id)],
    };
    PaymentBatchRequest {
        items: vec![PaymentBatchItem::New {
            movement: Box::new(movement),
        }],
    }
}

pub(super) fn batches(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let empty = BackendError::Rule(RuleViolation::BatchEmpty);
    match op {
        // A preview of nothing is an empty preview; only a commit refuses it.
        Op::BatchInvoicePreview => {
            let request = one_job(world);
            let mut orphan = no_jobs();
            orphan.selection.jobs = vec![unknown()];
            both(
                external(move |b| b.preview_invoice_batch(&request).map(drop)),
                external(move |b| b.preview_invoice_batch(&orphan).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::BatchPaymentPreview => {
            let request = one_payment(world);
            let large = PaymentBatchRequest {
                items: vec![request.items[0].clone(); 501],
            };
            both(
                external(move |b| b.preview_payment_batch(&request).map(drop)),
                external(move |b| b.preview_payment_batch(&large).map(drop)),
                BackendError::Rule(RuleViolation::BatchTooLarge),
            )
        }
        Op::BatchInvoiceCommit => {
            let request = one_job(world);
            both(
                external(move |b| {
                    let key = batch_key();
                    confirmed(|ex| b.commit_invoice_batch(&request, &key, ex))
                }),
                external(|b| {
                    let key = batch_key();
                    confirmed(|ex| b.commit_invoice_batch(&no_jobs(), &key, ex))
                }),
                empty,
            )
        }
        Op::BatchPaymentCommit => {
            let request = one_payment(world);
            both(
                external(move |b| {
                    let key = batch_key();
                    confirmed(|ex| b.commit_payment_batch(&request, &key, ex))
                }),
                external(|b| {
                    let key = batch_key();
                    confirmed(|ex| b.commit_payment_batch(&no_payments(), &key, ex))
                }),
                empty,
            )
        }
        Op::BatchGet => {
            let request = one_job(world);
            let key = batch_key();
            let report = done(|ex| world.gui.commit_invoice_batch(&request, &key, ex));
            found(report.id, |b, id| b.batch(id).map(drop))
        }
        _ => unreachable!("{op:?} is not a batch operation"),
    }
}

pub(super) fn numbering(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::NumberingList => Sample {
            success: external(|b| b.list_numbering().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::NumberingDefine => {
            world.issued();
            let input = world.new_sequence();
            let long = NumberingInput {
                prefix: "p".repeat(25),
                ..world.new_sequence()
            };
            both(
                owner(move |b| b.define_numbering(&input).map(drop)),
                owner(move |b| b.define_numbering(&long).map(drop)),
                BackendError::Rule(RuleViolation::SequenceFormat),
            )
        }
        Op::NumberingUpdate => {
            let (input, id, seen) = world.sequence();
            let stale = input.clone();
            both(
                owner(move |b| b.update_numbering(id, seen, &input).map(drop)),
                owner(move |b| b.update_numbering(id, seen + NEVER_READ, &stale).map(drop)),
                BackendError::Conflict,
            )
        }
        Op::NumberingArchive => {
            let (_, id, seen) = world.sequence();
            both(
                owner(move |b| b.archive_numbering(id, seen).map(drop)),
                owner(move |b| b.archive_numbering(id, seen + NEVER_READ).map(drop)),
                BackendError::Conflict,
            )
        }
        Op::NumberingSetNext => {
            let (_, id, seen) = world.sequence();
            let year = world.gui.finance_today().unwrap().to_string()[..4].to_owned();
            let period = year.clone();
            both(
                owner(move |b| b.set_next_number(id, seen, &period, 7).map(drop)),
                owner(move |b| b.set_next_number(id, seen + NEVER_READ, &year, 7).map(drop)),
                BackendError::Conflict,
            )
        }
        Op::SettingsGetBaseCurrency => Sample {
            success: owner(|b| b.base_currency().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::SettingsSetBaseCurrency => {
            // Its success is run first: a posted record locks the currency.
            let seen = world.gui.workflow().unwrap().revision;
            both(
                owner(move |b| b.set_base_currency("EUR", seen).map(drop)),
                owner(move |b| b.set_base_currency("EUR", seen + NEVER_READ).map(drop)),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a numbering operation"),
    }
}
