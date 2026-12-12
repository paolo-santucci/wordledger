use wl_domain::FixtureSize;

/// Rows to generate per table. Invoice lines, allocations and files follow from
/// these: [`LINES_PER_INVOICE`], one extra allocation per
/// [`PAYMENTS_PER_SPLIT`] payments, one file per invoice and per
/// [`JOBS_PER_NOTE`] jobs.
pub struct Plan {
    pub clients: usize,
    pub jobs: usize,
    pub invoices: usize,
    pub payments: usize,
}

pub const LINES_PER_INVOICE: usize = 4;
pub const PAYMENTS_PER_SPLIT: usize = 5;
pub const JOBS_PER_NOTE: usize = 10;

const JOBS_PER_UNKNOWN: usize = 1_000;
const MIN_UNKNOWNS: usize = 3;

/// The stored field an unrecognised value is planted in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Planted {
    JobStatus,
    JobCurrency,
    PaymentFeeKind,
}

const PLANTED: [Planted; 3] = [
    Planted::JobStatus,
    Planted::JobCurrency,
    Planted::PaymentFeeKind,
];

impl Plan {
    pub fn of(size: FixtureSize) -> Self {
        let (clients, jobs, invoices, payments) = match size {
            FixtureSize::Small => (20, 200, 40, 30),
            FixtureSize::Medium => (500, 10_000, 2_000, 1_500),
            FixtureSize::Large => (2_000, 100_000, 20_000, 15_000),
        };
        Self {
            clients,
            jobs,
            invoices,
            payments,
        }
    }

    fn unknowns(&self) -> usize {
        (self.jobs / JOBS_PER_UNKNOWN).max(MIN_UNKNOWNS)
    }

    /// Which unknown value job `index` carries. The first job of each client
    /// carries none, so every client keeps a job that can be invoiced.
    pub fn planted_job(&self, index: usize) -> Option<Planted> {
        self.planted(index, self.clients, self.jobs)
            .filter(|planted| *planted != Planted::PaymentFeeKind)
    }

    /// The first payment always keeps its known fee kind.
    pub fn planted_payment(&self, index: usize) -> bool {
        self.planted(index, 1, self.payments) == Some(Planted::PaymentFeeKind)
    }

    /// Unknown values are evenly spaced, taking turns between the fields.
    fn planted(&self, index: usize, first: usize, rows: usize) -> Option<Planted> {
        let step = (rows - first) / self.unknowns();
        let offset = index.checked_sub(first)?;
        let slot = offset / step;
        let planted = PLANTED[slot % PLANTED.len()];
        (offset % step == 0 && slot < self.unknowns()).then_some(planted)
    }
}
