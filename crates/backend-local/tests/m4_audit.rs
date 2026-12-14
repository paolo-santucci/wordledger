//! FR-48 beyond the MC-01 and MC-03 oracles: the records that follow an
//! operation's primary one are audited too.

// The MC-01 script is included, not declared as a module, so that its tests keep
// the names their child processes are started with. They run in this target too.
include!("m4_mc01.rs");

/// The subject of every audit row of `operation`.
fn subjects(rows: &[Row], operation: OperationId) -> BTreeSet<&str> {
    rows.iter()
        .filter(|row| row["action"] == operation.code())
        .map(|row| row["subject_id"].as_str())
        .collect()
}

#[test]
fn fr_48_voiding_a_credit_note_audits_the_reduction_it_reverses() {
    isolated(
        "fr_48_voiding_a_credit_note_audits_the_reduction_it_reverses",
        |profile| {
            let gui = &profile.gui;
            let run = mc01(gui, &oracle());
            let id = run.credit.expect("the credit note");
            let note = gui.credit_note(id).unwrap();
            let reduction = note.reduction_settlement.expect("a reduction").id;
            // A refunded credit note is voided only once its refund is undone.
            let undo = Reversal {
                effective_on: day("2026-12-01"),
                reason: "Synthetic".into(),
            };
            for refund in &note.void_blockers {
                let settlement = SettlementId(refund.id);
                confirmed(|ex| gui.reverse_settlement(settlement, note.row.revision, &undo, ex));
            }
            let revision = gui.credit_note(id).unwrap().row.revision;
            let request = VoidDocument {
                voided_on: day("2026-12-01"),
                reason: "Synthetic".into(),
            };

            confirmed(|ex| gui.void_credit_note(id, revision, &request, ex));

            let rows = Stored::read(&profile.root).table("audit_event");
            let voided = subjects(&rows, OperationId::CreditNoteVoid);
            assert!(
                voided.contains(reduction.to_string().as_str()),
                "{voided:?}"
            );
        },
    );
}

#[test]
fn fr_48_reserved_jobs_and_a_default_sequence_are_audited() {
    isolated(
        "fr_48_reserved_jobs_and_a_default_sequence_are_audited",
        |profile| {
            let run = mc01(&profile.gui, &oracle());

            let stored = Stored::read(&profile.root);

            let rows = stored.table("audit_event");
            let reserved = subjects(&rows, OperationId::InvoiceCreateDraft);
            for job in ["J1", "J2", "J3", "J4"] {
                assert!(reserved.contains(run.id(job).as_str()), "{job}");
            }
            // The first issue of each kind creates the sequence it numbers from.
            let sequences = stored.table("fin_numbering_sequence");
            assert!(!sequences.is_empty());
            for sequence in sequences {
                let id = &sequence["id"];
                assert!(
                    rows.iter().any(|row| row["subject_id"] == *id),
                    "sequence {id}"
                );
            }
        },
    );
}

#[test]
fn fr_48_a_reversal_audits_the_settlements_whose_shares_it_adjusts() {
    isolated(
        "fr_48_a_reversal_audits_the_settlements_whose_shares_it_adjusts",
        |profile| {
            mc01(&profile.gui, &oracle());

            let stored = Stored::read(&profile.root);

            let rows = stored.table("audit_event");
            let reversed = subjects(&rows, OperationId::SettlementReverse);
            let legs = stored.table("fin_settlement_leg");
            let adjustments = stored.table("fin_share_adjustment");
            assert!(!adjustments.is_empty(), "the reversal adjusts later shares");
            for adjustment in adjustments {
                let leg = legs.iter().find(|leg| leg["id"] == adjustment["leg_id"]);
                let settlement = &leg.expect("the adjusted leg")["settlement_id"];
                assert!(reversed.contains(settlement.as_str()), "{settlement}");
            }
        },
    );
}
