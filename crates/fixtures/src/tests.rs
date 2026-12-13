use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};
use wl_domain::{
    CurrencyTable, FixtureSize, Money, ProbeField, Rate, UnitPrice, convert, cumulative_share,
    extend, price_item,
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
    let table: [[usize; 7]; 3] = [
        [20, 200, 40, 160, 30, 36, 60],
        [500, 10_000, 2_000, 8_000, 1_500, 1_800, 3_000],
        [2_000, 100_000, 20_000, 80_000, 15_000, 18_000, 30_000],
    ];
    for (size, expected) in SIZES.into_iter().zip(table) {
        let Fixture {
            batch,
            file_contents,
            manifest,
        } = fixture(size);
        let actual = [
            batch.clients.len(),
            batch.jobs.len(),
            batch.invoices.len(),
            batch.invoice_lines.len(),
            batch.payments.len(),
            batch.allocations.len(),
            batch.files.len(),
        ];
        assert_eq!(actual, expected, "{size:?}");
        assert_eq!(file_contents.len(), batch.files.len());
        assert_eq!(manifest.counts.job, expected[1] as u64);
        assert_eq!(manifest.lineage_id, batch.lineage_id);
    }
}

#[test]
fn identifiers_and_codes_are_unique_and_codes_follow_generation_order() {
    let batch = &fixture(FixtureSize::Medium).batch;
    let mut ids = BTreeSet::new();
    let all = (batch.clients.iter().map(|row| row.id))
        .chain(batch.jobs.iter().map(|row| row.id))
        .chain(batch.invoices.iter().map(|row| row.id))
        .chain(batch.invoice_lines.iter().map(|row| row.id))
        .chain(batch.payments.iter().map(|row| row.id))
        .chain(batch.allocations.iter().map(|row| row.id))
        .chain(batch.files.iter().map(|row| row.id));
    for id in all {
        assert!(ids.insert(id), "{id}");
    }
    assert_eq!(batch.clients[0].code.as_str(), "CL-000001");
    assert_eq!(batch.jobs[9_999].code.as_str(), "JB-010000");
    assert_eq!(batch.invoices[1].code.as_str(), "IV-000002");
    assert_eq!(batch.payments[2].code.as_str(), "PM-000003");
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
        let fees = (batch.payments.iter())
            .filter(|payment| payment.fee_kind.as_deref() == Some("wire_legacy"));
        let found = [statuses.count(), currencies.count(), fees.count()];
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
    let mut sums = BTreeMap::new();
    for line in &batch.invoice_lines {
        *sums.entry(line.invoice_id).or_insert(0) += line.amount_minor;
    }
    for invoice in &batch.invoices {
        assert_eq!(sums[&invoice.id], invoice.total_minor);
        assert_eq!(invoice.base_currency, "EUR");
        assert_eq!(invoice.fx_rate.is_none(), invoice.currency == "EUR");
        let total = money(&invoice.currency, invoice.total_minor);
        let rate = invoice.fx_rate.unwrap_or(Rate::parse("1").expect("rate"));
        let base = convert(total, rate, money("EUR", 0).currency()).expect("base");
        assert_eq!(invoice.base_total_minor, base.minor());
    }
}

#[test]
fn allocations_stay_within_their_payment_and_invoice() {
    for size in SIZES {
        let batch = &fixture(size).batch;
        let invoices: BTreeMap<_, _> = batch.invoices.iter().map(|row| (row.id, row)).collect();
        let payments: BTreeMap<_, _> = batch.payments.iter().map(|row| (row.id, row)).collect();
        let mut per_payment = BTreeMap::new();
        let mut per_invoice = BTreeMap::new();
        for allocation in &batch.allocations {
            let invoice = invoices[&allocation.invoice_id];
            let payment = payments[&allocation.payment_id];
            assert_eq!(allocation.currency, payment.currency);
            assert_eq!(allocation.currency, invoice.currency);
            assert_eq!(payment.client_id, invoice.client_id);
            assert!(allocation.amount_minor > 0);
            *per_payment.entry(payment.id).or_insert(0) += allocation.amount_minor;
            let sums = per_invoice.entry(invoice.id).or_insert((0, 0));
            sums.0 += allocation.amount_minor;
            sums.1 += allocation.base_amount_minor;
        }
        for (id, sum) in per_payment {
            assert!(sum <= payments[&id].amount_minor);
        }
        for (id, (sum, base)) in per_invoice {
            assert!(sum <= invoices[&id].total_minor);
            assert!(base <= invoices[&id].base_total_minor);
        }
    }
}

#[test]
fn a_cross_currency_invoice_is_partially_allocated_by_cumulative_share() {
    for size in SIZES {
        let batch = &fixture(size).batch;
        let partial = batch.invoices.iter().find(|invoice| {
            let parts: Vec<_> = (batch.allocations.iter())
                .filter(|row| row.invoice_id == invoice.id)
                .collect();
            let paid: i64 = parts.iter().map(|row| row.amount_minor).sum();
            invoice.currency != invoice.base_currency
                && parts.len() > 1
                && paid < invoice.total_minor
        });
        let invoice = partial.expect("a partially allocated cross-currency invoice");
        let eur = CurrencyTable::builtin().get("EUR").expect("currency");
        let base_total = Money::from_minor(eur, invoice.base_total_minor);
        let mut paid = 0;
        let mut assigned = Money::from_minor(eur, 0);
        for row in batch
            .allocations
            .iter()
            .filter(|r| r.invoice_id == invoice.id)
        {
            paid += row.amount_minor;
            let share =
                cumulative_share(base_total, paid, invoice.total_minor, assigned).expect("share");
            assert_eq!(row.base_amount_minor, share.minor());
            assigned = assigned.checked_add(share).expect("sum");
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
    assert_eq!(of_kind("application/pdf"), batch.invoices.len());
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
    let eur: i128 = (batch.payments.iter())
        .filter(|row| row.currency == "EUR")
        .filter_map(|row| row.fee_minor.map(i128::from))
        .sum();
    let entry = format!(
        "\"column\": \"payment.fee_minor\",\n      \"currency\": \"EUR\",\n      \"sum_minor\": \"{eur}\""
    );
    assert!(json.contains(&entry), "{entry}");
    for column in [
        "job.amount_minor",
        "invoice.total_minor",
        "invoice.base_total_minor",
        "invoice_line.amount_minor",
        "payment.amount_minor",
        "allocation.amount_minor",
        "allocation.base_amount_minor",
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
    for field in ProbeField::ALL {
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

#[test]
fn every_table_of_the_manifest_has_rows() {
    for size in SIZES {
        let counts = serde_json::to_value(fixture(size).manifest.counts).expect("counts");
        let empty: Vec<&String> = (counts.as_object().expect("object").iter())
            .filter(|(_, rows)| rows.as_str() == Some("0"))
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
