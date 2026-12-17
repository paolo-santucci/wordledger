//! Deterministic synthetic fixture generator: pure rows, files and manifest,
//! with no I/O, no SQL and no floating point.
//!
//! The output depends only on the size and the seed. Any change to it must bump
//! [`GENERATOR_VERSION`] and `tests/fixtures/expected-manifests.json` together.

mod attachments;
mod billing;
mod catalogue;
mod crm;
mod finance_totals;
mod manifest;
mod parties;
mod rng;
mod settlement;
mod sizes;
pub mod to3000;
mod work;

#[cfg(test)]
mod tests;

use wl_domain::{BusinessRows, DomainError, FixtureBatch, FixtureSize};

pub use manifest::{FixtureManifest, GENERATOR_VERSION, KnownValue, ManifestCounts};

/// One synthetic dataset. `file_contents[i]` holds the bytes of `batch.files[i]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixture {
    pub batch: FixtureBatch,
    pub file_contents: Vec<Vec<u8>>,
    pub manifest: FixtureManifest,
}

/// Fails only if a generated value left the domain's exact ranges.
pub fn generate(size: FixtureSize, seed: u64) -> Result<Fixture, DomainError> {
    let plan = sizes::Plan::of(size);
    let mut stamps = rng::Stamps::new(seed)?;
    let lineage_id = rng::lineage_id(seed, size);
    let clients = parties::clients(&plan, seed, &mut stamps)?;
    let mut jobs = parties::jobs(&plan, seed, &clients, &mut stamps)?;
    let mut business = BusinessRows::default();
    let catalogue = catalogue::catalogue(&mut business, &mut stamps)?;
    let contacts = crm::parties(&mut business, &clients, &mut stamps)?;
    let work = work::Work {
        catalogue,
        clients: &clients,
        contacts,
    };
    work.generate(&mut business, &mut jobs, &mut stamps)?;
    business.finance = billing::finance(&plan, &clients, &jobs, &business, &mut stamps)?;
    let invoices = &business.finance.invoices;
    let (files, file_contents) = attachments::files(seed, invoices, &jobs, &mut stamps)?;
    business.issuer = Some(parties::issuer());
    // The legacy finance tables of earlier schemas receive no row.
    let batch = FixtureBatch {
        business,
        lineage_id,
        clients,
        jobs,
        invoices: Vec::new(),
        invoice_lines: Vec::new(),
        payments: Vec::new(),
        allocations: Vec::new(),
        files,
    };
    let manifest = FixtureManifest::describe(size, seed, &batch)?;
    Ok(Fixture {
        batch,
        file_contents,
        manifest,
    })
}
