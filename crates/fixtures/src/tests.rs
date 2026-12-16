use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};
use wl_domain::{
    CurrencyTable, FixtureSize, Money, ProbeEntity, ProbeField, UnitPrice, extend, price_item,
};

use crate::rng::{SplitMix64, fnv1a64};
use crate::{Fixture, FixtureManifest, generate};

const SEED: u64 = 20_261_212;
const SIZES: [FixtureSize; 3] = [FixtureSize::Small, FixtureSize::Medium, FixtureSize::Large];

/// Each size is generated once per test run.
fn fixture(size: FixtureSize) -> &'static Fixture {
    static CACHE: [OnceLock<Fixture>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    CACHE[size as usize].get_or_init(|| generate(size, SEED).expect("generate"))
}

fn hex_digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn split_mix_matches_the_published_vectors_for_seed_zero() {
    let mut rng = SplitMix64::new(0);
    let drawn: Vec<u64> = (0..5).map(|_| rng.next_u64()).collect();
    assert_eq!(
        drawn,
        [
            0xE220_A839_7B1D_CDAF,
            0x6E78_9E6A_A1B9_65F4,
            0x06C4_5D18_8009_454F,
            0xF88B_B8A8_724C_81EC,
            0x1B39_896A_51A8_749B,
        ]
    );
}

#[test]
fn streams_are_keyed_by_the_fnv1a_hash_of_their_tag() {
    assert_eq!(fnv1a64(b""), 0xCBF2_9CE4_8422_2325);
    assert_eq!(fnv1a64(b"a"), 0xAF63_DC4C_8601_EC8C);
    let mut stream = SplitMix64::stream(7, "job");
    let mut direct = SplitMix64::new(7 ^ fnv1a64(b"job"));
    assert_eq!(stream.next_u64(), direct.next_u64());
}

#[test]
fn bounded_draws_stay_in_range() {
    let mut rng = SplitMix64::new(3);
    // The second bound rejects almost half of all draws.
    for bound in [1, (1 << 63) + 1, 7, u64::MAX] {
        for _ in 0..200 {
            assert!(rng.below(bound) < bound);
        }
    }
}

#[test]
fn row_counts_equal_the_size_table() {
    // Clients, jobs, billed groups; one invoice in ten is corrected once more.
    let table: [[usize; 3]; 3] = [
        [20, 200, 40],
        [500, 10_000, 2_000],
        [2_000, 100_000, 20_000],
    ];
    for (size, [clients, jobs, groups]) in SIZES.into_iter().zip(table) {
        let Fixture {
            batch,
            file_contents,
            manifest,
        } = fixture(size);
        let finance = &batch.business.finance;
        assert_eq!((batch.clients.len(), batch.jobs.len()), (clients, jobs));
        assert_eq!(finance.invoices.len(), groups + groups / 10, "{size:?}");
        let issued = finance.invoices.iter().filter(|row| row.issue.is_some());
        assert_eq!(batch.files.len(), issued.count() + jobs / 10);
        assert_eq!(file_contents.len(), batch.files.len());
        assert_eq!(manifest.counts.job, jobs as u64);
        assert_eq!(manifest.lineage_id, batch.lineage_id);
    }
}

#[test]
fn identifiers_and_codes_are_unique_and_codes_follow_generation_order() {
    let batch = &fixture(FixtureSize::Medium).batch;
    let finance = &batch.business.finance;
    let mut ids = BTreeSet::new();
    let all = (batch.clients.iter().map(|row| row.id))
        .chain(batch.jobs.iter().map(|row| row.id))
        .chain(finance.exchange_rates.iter().map(|row| row.id))
        .chain(finance.rate_snapshots.iter().map(|row| row.id))
        .chain(finance.numbering_sequences.iter().map(|row| row.id))
        .chain(finance.document_numbers.iter().map(|row| row.id))
        .chain(finance.invoices.iter().map(|row| row.id))
        .chain(finance.invoice_lines.iter().map(|row| row.id))
        .chain(finance.credit_notes.iter().map(|row| row.id))
        .chain(finance.credit_note_lines.iter().map(|row| row.id))
        .chain(finance.components.iter().map(|row| row.id))
        .chain(finance.payments.iter().map(|row| row.id))
        .chain(finance.refunds.iter().map(|row| row.id))
        .chain(finance.bank_fees.iter().map(|row| row.id))
        .chain(finance.settlements.iter().map(|row| row.id))
        .chain(finance.settlement_legs.iter().map(|row| row.id))
        .chain(batch.files.iter().map(|row| row.id));
    for id in all {
        assert!(ids.insert(id), "{id}");
    }
    assert_eq!(batch.clients[0].code.as_str(), "CL-000001");
    assert_eq!(batch.jobs[9_999].code.as_str(), "JB-010000");
    assert_eq!(finance.invoices[1].code.as_str(), "IV-000002");
    assert_eq!(finance.payments[2].code.as_str(), "PM-000003");
    assert_eq!(finance.credit_notes[0].code.as_str(), "CN-000001");
    assert_eq!(finance.refunds[0].code.as_str(), "RF-000001");
    assert_eq!(
        batch.clients[0].created_at.to_rfc3339().get(..5),
        Some("2025-")
    );
}

#[test]
fn every_currency_appears_and_exactly_one_client_uses_kwd() {
    for size in SIZES {
        let mut by_currency = BTreeMap::<&str, usize>::new();
        for client in &fixture(size).batch.clients {
            *by_currency.entry(&client.default_currency).or_default() += 1;
        }
        let codes: Vec<_> = by_currency.keys().copied().collect();
        assert_eq!(codes, ["CHF", "EUR", "GBP", "JPY", "KWD", "USD"]);
        assert_eq!(by_currency["KWD"], 1);
    }
}

#[test]
fn unknown_values_are_present_in_the_expected_numbers() {
    for (size, expected) in SIZES.into_iter().zip([3, 10, 100]) {
        let Fixture {
            batch, manifest, ..
        } = fixture(size);
        let statuses = batch
            .jobs
            .iter()
            .filter(|job| job.status == "LEGACY_STATUS_7");
        let currencies = batch.jobs.iter().filter(|job| job.currency == "ZZQ");
        let found = [statuses.count(), currencies.count()];
        assert!(found.iter().all(|count| *count > 0), "{found:?}");
        assert_eq!(found.iter().sum::<usize>(), expected);
        assert_eq!(manifest.unknown_values, expected as u64);
    }
}

#[test]
fn line_sums_and_amounts_are_exact() {
    let batch = &fixture(FixtureSize::Medium).batch;
    let money = |code: &str, minor| {
        let currency = CurrencyTable::builtin().get(code).expect("currency");
        Money::from_minor(currency, minor)
    };
    let priced: BTreeMap<_, _> = (batch.business.job_details.iter())
        .map(|detail| (detail.job_id, &detail.pricing))
        .collect();
    for job in batch.jobs.iter().filter(|job| job.currency != "ZZQ") {
        // A priced job keeps its rate as text, an older one in minor units.
        let amount = match priced.get(&job.id) {
            Some(pricing) => {
                assert_eq!(job.unit_price_minor, 0);
                let currency = money(&job.currency, 0).currency();
                let rate = pricing.rate.as_deref().expect("rate");
                let price = UnitPrice::parse(currency, rate).expect("price");
                price_item(price, job.quantity).expect("amount")
            }
            None => {
                let price = money(&job.currency, job.unit_price_minor);
                extend(price, job.quantity).expect("amount")
            }
        };
        assert_eq!(job.amount_minor, amount.minor());
    }
    let finance = &batch.business.finance;
    let mut sums = BTreeMap::new();
    for line in &finance.invoice_lines {
        *sums.entry(line.invoice_id).or_insert(0) += line.amount_minor;
    }
    for invoice in &finance.invoices {
        let Some(issue) = &invoice.issue else {
            continue;
        };
        let posting = &issue.posting;
        assert_eq!(sums[&invoice.id], posting.lines_total_minor);
        assert_eq!(posting.base_currency, "EUR");
        assert_eq!(posting.fx_snapshot_id.is_none(), invoice.currency == "EUR");
        if invoice.currency == "EUR" {
            assert_eq!(posting.base_total_minor, posting.total_minor);
        }
    }
}

#[test]
fn names_span_scripts() {
    let batch = &fixture(FixtureSize::Small).batch;
    let names: Vec<&str> = (batch.clients.iter().map(|row| row.display_name.as_str())).collect();
    let files: Vec<&str> = (batch.files.iter().map(|row| row.original_name.as_str())).collect();
    for texts in [names, files] {
        let joined = texts.join(" ");
        for sample in ['à', 'ü', 'Π', '東'] {
            assert!(joined.contains(sample), "{sample}: {joined}");
        }
    }
}

#[test]
fn file_rows_describe_their_contents() {
    let Fixture {
        batch,
        file_contents,
        ..
    } = fixture(FixtureSize::Small);
    for (row, bytes) in batch.files.iter().zip(file_contents) {
        assert_eq!(row.byte_len, bytes.len() as u64);
        assert_eq!(row.sha256, hex_digest(bytes));
    }
    let of_kind = |kind: &str| {
        (batch.files.iter())
            .filter(|row| row.media_type == kind)
            .count()
    };
    let finance = &batch.business.finance;
    let issued = finance.invoices.iter().filter(|row| row.issue.is_some());
    assert_eq!(of_kind("application/pdf"), issued.count());
    assert_eq!(of_kind("text/plain"), batch.jobs.len() / 10);
}

fn number_after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(marker)?;
    rest.split_ascii_whitespace().next()
}

#[test]
fn every_pdf_has_correct_cross_reference_offsets() {
    let Fixture {
        batch,
        file_contents,
        ..
    } = fixture(FixtureSize::Medium);
    let pdfs = (batch.files.iter().zip(file_contents))
        .filter(|(row, _)| row.media_type == "application/pdf");
    for (_, bytes) in pdfs {
        let text = std::str::from_utf8(bytes).expect("ascii");
        assert!(text.is_ascii() && text.starts_with("%PDF-1.4\n") && text.ends_with("%%EOF\n"));
        let start: usize = number_after(text, "startxref\n")
            .and_then(|value| value.parse().ok())
            .expect("startxref");
        let mut table = text[start..].lines();
        assert_eq!(table.next(), Some("xref"));
        assert_eq!(table.next(), Some("0 6"));
        assert_eq!(table.next(), Some("0000000000 65535 f "));
        for object in 1..6 {
            let entry = table.next().expect("entry");
            assert_eq!(entry.len(), 19, "{entry:?}");
            let offset: usize = entry[..10].parse().expect("offset");
            assert!(text[offset..].starts_with(&format!("{object} 0 obj\n")));
        }
        let length: usize = number_after(text, "/Length ")
            .and_then(|value| value.parse().ok())
            .expect("length");
        let (_, stream) = text.split_once("stream\n").expect("stream");
        assert!(stream[length..].starts_with("endstream"));
    }
}

#[test]
fn the_manifest_totals_and_digest_follow_the_rows() {
    let Fixture {
        batch, manifest, ..
    } = fixture(FixtureSize::Small);
    let json = String::from_utf8(manifest.to_bytes().expect("bytes")).expect("utf-8");
    let eur: i128 = (batch.business.finance.bank_fees.iter())
        .filter(|row| row.currency == "EUR")
        .map(|row| i128::from(row.amount_minor))
        .sum();
    let entry = format!(
        "\"column\": \"fin_bank_fee.amount_minor\",\n      \"currency\": \"EUR\",\n      \"sum_minor\": \"{eur}\""
    );
    assert!(json.contains(&entry), "{entry}");
    for column in [
        "job.amount_minor",
        "fin_invoice.total_minor",
        "fin_invoice.base_total_minor",
        "fin_invoice_line.amount_minor",
        "fin_payment.gross_minor",
        "fin_payment.observed_net_minor",
        "fin_settlement_leg.amount_minor",
        "fin_settlement_leg.base_minor",
    ] {
        assert!(json.contains(&format!("\"{column}\"")), "{column}");
    }
    let mut lines: Vec<String> = (batch.files.iter())
        .map(|row| format!("{} {}\n", row.sha256, row.byte_len))
        .collect();
    lines.sort();
    assert_eq!(manifest.files.digest, hex_digest(lines.concat().as_bytes()));
    assert_eq!(manifest.files.count, batch.files.len() as u64);
    assert!(!json.contains("audit_event"));
}

#[test]
fn known_values_cover_every_probe_field_in_sorted_order() {
    let manifest = &fixture(FixtureSize::Small).manifest;
    // Invoice and payment probes read the legacy tables, which stay empty.
    let probed = ProbeField::ALL
        .into_iter()
        .filter(|field| matches!(field.entity(), ProbeEntity::Client | ProbeEntity::Job));
    for field in probed {
        assert!(
            manifest.known_values.iter().any(|v| v.probe.field == field),
            "{field:?}"
        );
    }
    let keys: Vec<_> = (manifest.known_values.iter())
        .map(|value| {
            let entity = format!("{:?}", value.probe.field.entity());
            let field = value.probe.field.name();
            (entity.to_lowercase(), value.probe.code.clone(), field)
        })
        .collect();
    assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn the_manifest_reads_back_from_its_bytes() {
    let manifest = &fixture(FixtureSize::Small).manifest;
    let bytes = manifest.to_bytes().expect("bytes");
    assert_eq!(FixtureManifest::parse(&bytes).ok().as_ref(), Some(manifest));
}

#[test]
fn manifest_bytes_are_pinned_per_size_and_repeatable() {
    let expected: BTreeMap<String, String> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/expected-manifests.json"
    ))
    .expect("expected manifests");
    let mut actual = BTreeMap::new();
    for (size, name) in SIZES.into_iter().zip(["small", "medium", "large"]) {
        let bytes = fixture(size).manifest.to_bytes().expect("bytes");
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]) && !bytes.contains(&b'\r'));
        assert!(bytes.ends_with(b"}\n"));
        actual.insert(name.to_owned(), hex_digest(&bytes));
    }
    assert_eq!(actual, expected);
}

#[test]
fn nfr08_fixture_manifest_v4_is_byte_identical() {
    assert_eq!(crate::GENERATOR_VERSION, 4);
    let first = fixture(FixtureSize::Small);
    let again = generate(FixtureSize::Small, SEED).expect("again");
    assert_eq!(
        again.manifest.to_bytes().expect("bytes"),
        first.manifest.to_bytes().expect("bytes")
    );
    assert_eq!(first.manifest.counts.doc_issuer, 1);
    let issuer = first.batch.business.issuer.as_ref().expect("an issuer");
    assert!(issuer.legal_name.contains("Synthetic"), "{issuer:?}");
    manifest_bytes_are_pinned_per_size_and_repeatable();
}

#[test]
fn a_second_run_is_identical_and_another_seed_differs() {
    let first = fixture(FixtureSize::Small);
    assert_eq!(&generate(FixtureSize::Small, SEED).expect("again"), first);
    let other = generate(FixtureSize::Small, 1).expect("seed 1");
    assert_ne!(other.batch.lineage_id, first.batch.lineage_id);
    assert_ne!(
        other.manifest.to_bytes().expect("bytes"),
        first.manifest.to_bytes().expect("bytes")
    );
}

/// The legacy finance tables, and what only later operations write.
const NOT_GENERATED: [&str; 24] = [
    "invoice",
    "invoice_line",
    "payment",
    "allocation",
    "fin_batch_item",
    "fin_batch_run",
    "fin_cash_reversal",
    "fin_reversal",
    "fin_share_adjustment",
    // The documents, files and templates of schema 6.
    "doc_facts",
    "doc_issue_journal",
    "doc_rendition",
    "fs_entry",
    "fs_entry_version",
    "fs_folder_template",
    "fs_incident",
    "fs_operation",
    "fs_operation_step",
    "fs_record_folder",
    "tpl_default",
    "tpl_legacy_source",
    "tpl_template",
    "tpl_version",
    "tpl_version_file",
];

#[test]
fn every_table_of_the_manifest_has_rows() {
    for size in SIZES {
        let counts = serde_json::to_value(fixture(size).manifest.counts).expect("counts");
        let empty: Vec<&String> = (counts.as_object().expect("object").iter())
            .filter(|(table, rows)| {
                rows.as_str() == Some("0") && !NOT_GENERATED.contains(&table.as_str())
            })
            .map(|(table, _)| table)
            .collect();
        assert!(empty.is_empty(), "{size:?}: {empty:?}");
    }
}

#[test]
fn jobs_are_both_priced_and_of_the_older_shape_and_references_agree() {
    let batch = &fixture(FixtureSize::Small).batch;
    let business = &batch.business;
    assert!(!business.job_details.is_empty());
    assert!(business.job_details.len() < batch.jobs.len());
    let jobs: BTreeMap<_, _> = batch.jobs.iter().map(|job| (job.id, job)).collect();
    for detail in &business.job_details {
        let job = jobs[&detail.job_id];
        if let Some(project_id) = detail.project_id {
            let project = business.projects.iter().find(|row| row.id == project_id);
            assert_eq!(project.expect("project").client_id, job.client_id);
        }
        if let Some(item_id) = detail.origin_quote_item_id {
            let item = business.quote_items.iter().find(|row| row.id == item_id);
            let item = item.expect("item");
            assert_eq!(
                (&item.pricing, item.amount_minor),
                (&detail.pricing, job.amount_minor)
            );
        }
    }
    for quote in &business.quotes {
        let items = business.quote_items.iter();
        let total: i64 = items
            .filter(|item| item.quote_id == quote.id)
            .map(|item| item.amount_minor)
            .sum();
        assert_eq!(quote.total_minor, total);
    }
}

// Generator version 3: finance rows only, following the M4 invariants.

mod finance {
    use std::collections::{BTreeMap, BTreeSet};

    use wl_domain::{FinInvoiceRow, FixtureSize, RecordId};

    use super::{SIZES, fixture};

    fn void(row: &FinInvoiceRow) -> bool {
        row.issue
            .as_ref()
            .is_some_and(|issue| issue.voided.is_some())
    }

    #[test]
    fn fr_fin_01_no_legacy_finance_row_is_generated() {
        for size in SIZES {
            let batch = &fixture(size).batch;
            assert!(batch.invoices.is_empty() && batch.invoice_lines.is_empty());
            assert!(batch.payments.is_empty() && batch.allocations.is_empty());
            assert!(!batch.business.finance.invoices.is_empty());
        }
    }

    #[test]
    fn fr_fin_01_each_job_is_actively_billed_at_most_once_and_only_when_completed() {
        for size in SIZES {
            let batch = &fixture(size).batch;
            let finance = &batch.business.finance;
            let jobs: BTreeMap<RecordId, &str> = (batch.jobs.iter())
                .map(|job| (job.id, job.status.as_str()))
                .collect();
            let active: BTreeSet<_> = (finance.invoices.iter())
                .filter(|invoice| !void(invoice))
                .map(|invoice| invoice.id)
                .collect();
            let mut billed = BTreeSet::new();
            for row in &finance.job_billing {
                assert!(billed.insert(row.job_id), "{}", row.job_id);
                assert!(active.contains(&row.invoice_id));
            }
            let lines = finance.invoice_lines.iter();
            let active_lines = lines.filter(|line| active.contains(&line.invoice_id));
            assert_eq!(active_lines.count(), finance.job_billing.len());
            for line in &finance.invoice_lines {
                assert_eq!(jobs[&line.job_id], "delivered");
            }
        }
    }

    #[test]
    fn fr_fin_02_voided_invoices_are_rebilled_on_a_later_correction() {
        for size in SIZES {
            let finance = &fixture(size).batch.business.finance;
            let mut seen = BTreeMap::new();
            let mut corrections = 0;
            for invoice in &finance.invoices {
                if let Some(corrected) = invoice.corrects_invoice_id {
                    assert!(void(seen[&corrected]), "corrects a void, earlier invoice");
                    corrections += 1;
                }
                seen.insert(invoice.id, invoice);
            }
            assert!(corrections > 0);
            assert!(finance.invoices.iter().any(|row| row.issue.is_none()));
        }
    }

    #[test]
    fn fr_fin_05_credits_refunds_and_one_net_only_receipt_are_planted() {
        for size in SIZES {
            let finance = &fixture(size).batch.business.finance;
            assert!(!finance.credit_notes.is_empty() && !finance.refunds.is_empty());
            let kinds: BTreeSet<&str> = (finance.settlements.iter())
                .map(|row| row.kind.as_str())
                .collect();
            let expected = [
                "credit_reduction",
                "payment_allocation",
                "refund_allocation",
            ];
            assert_eq!(kinds, BTreeSet::from(expected));
            let net_only = (finance.payments.iter())
                .filter(|row| row.completeness == "net_only")
                .count();
            assert_eq!(net_only, 1);
            assert!(!finance.bank_fees.is_empty());
        }
    }

    #[test]
    fn fr_fin_07_legal_numbers_are_consecutive_per_sequence_and_period() {
        for size in SIZES {
            let finance = &fixture(size).batch.business.finance;
            let mut last = BTreeMap::<_, i64>::new();
            for number in &finance.document_numbers {
                let key = (number.sequence_id, number.period_key.clone());
                let previous = last.entry(key).or_default();
                assert_eq!(number.value, Some(*previous + 1), "{}", number.number);
                *previous += 1;
            }
            let counters: BTreeMap<_, i64> = (finance.numbering_counters.iter())
                .map(|row| {
                    let key = (Some(row.sequence_id), Some(row.period_key.clone()));
                    (key, row.next_value - 1)
                })
                .collect();
            assert_eq!(counters, last);
            let shown: BTreeSet<_> = (finance.document_numbers.iter())
                .map(|row| (&row.document_kind, &row.number))
                .collect();
            assert_eq!(shown.len(), finance.document_numbers.len());
        }
    }

    #[test]
    fn fr_fin_09_ledgers_conserve_amounts_and_positions() {
        for size in SIZES {
            let finance = &fixture(size).batch.business.finance;
            // Per record: legs, amount and base taken from it.
            let mut ledgers = BTreeMap::<RecordId, (u32, i64, Option<i64>)>::new();
            for leg in &finance.settlement_legs {
                let owners = [
                    leg.invoice_id,
                    leg.credit_note_id,
                    leg.payment_id,
                    leg.refund_id,
                ];
                let owner = owners.into_iter().flatten().next().expect("one owner");
                let entry = ledgers.entry(owner).or_insert((0, 0, Some(0)));
                entry.0 += 1;
                entry.1 += leg.amount_minor;
                entry.2 = entry.2.zip(leg.base_minor).map(|(sum, base)| sum + base);
                assert_eq!(leg.seq, entry.0);
            }
            let seq = |id| ledgers.get(&id).map_or(0, |entry| entry.0);
            let mut partial = 0;
            for row in &finance.invoices {
                assert_eq!(row.ledger_seq, seq(row.id));
                let Some(issue) = &row.issue else {
                    assert_eq!(seq(row.id), 0);
                    continue;
                };
                let posting = &issue.posting;
                let (_, amount, base) = ledgers.get(&row.id).copied().unwrap_or((0, 0, Some(0)));
                assert!(amount <= posting.total_minor);
                partial += usize::from(amount > 0 && amount < posting.total_minor);
                if amount == posting.total_minor {
                    assert_eq!(base, Some(posting.base_total_minor));
                }
            }
            assert!(partial > 0);
            for row in finance.payments.iter().chain(&finance.refunds) {
                assert_eq!(row.ledger_seq, seq(row.id));
                let total = row.gross_minor.or(row.observed_net_minor).expect("amount");
                assert!(ledgers.get(&row.id).is_none_or(|entry| entry.1 <= total));
            }
            for row in &finance.credit_notes {
                assert_eq!(row.ledger_seq, seq(row.id));
            }
            let cross = finance
                .settlements
                .iter()
                .any(|row| row.implied_rate.is_some());
            let gains = finance.settlements.iter().any(|row| {
                row.difference_kind == "realized_fx" && row.difference_minor.is_some_and(|v| v != 0)
            });
            assert!(cross && gains);
        }
    }

    #[test]
    fn fr_fin_01_the_manifest_counts_the_finance_rows() {
        let fixture = fixture(FixtureSize::Small);
        let finance = &fixture.batch.business.finance;
        let counts = fixture.manifest.counts;
        assert_eq!(counts.fin_invoice, finance.invoices.len() as u64);
        assert_eq!(
            counts.fin_settlement_leg,
            finance.settlement_legs.len() as u64
        );
        assert_eq!(counts.invoice, 0);
        let json = String::from_utf8(fixture.manifest.to_bytes().expect("bytes")).expect("utf-8");
        assert!(json.contains("\"column\": \"fin_invoice.total_minor\""));
    }
}
