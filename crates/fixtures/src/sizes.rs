use wl_domain::FixtureSize;

/// Rows to generate per table. The finance rows and files follow from these:
/// up to `invoices` groups of [`LINES_PER_INVOICE`] jobs are billed, with one
/// more invoice per corrected one, and there is one file per issued invoice and
/// per [`JOBS_PER_NOTE`] jobs.
pub struct Plan {
    pub clients: usize,
    pub jobs: usize,
    pub invoices: usize,
}

pub const LINES_PER_INVOICE: usize = 2;
pub const JOBS_PER_NOTE: usize = 10;

const JOBS_PER_UNKNOWN: usize = 1_000;
const MIN_UNKNOWNS: usize = 3;

/// The stored field an unrecognised value is planted in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Planted {
    JobStatus,
    JobCurrency,
}

const PLANTED: [Planted; 2] = [Planted::JobStatus, Planted::JobCurrency];

impl Plan {
    pub fn of(size: FixtureSize) -> Self {
        let (clients, jobs, invoices) = match size {
            FixtureSize::Small => (20, 200, 40),
            FixtureSize::Medium => (500, 10_000, 2_000),
            FixtureSize::Large => (2_000, 100_000, 20_000),
        };
        Self {
            clients,
            jobs,
            invoices,
        }
    }

    fn unknowns(&self) -> usize {
        (self.jobs / JOBS_PER_UNKNOWN).max(MIN_UNKNOWNS)
    }

    /// Which unknown value job `index` carries. The first job of each client
    /// carries none, so every client keeps a job that can be invoiced. Unknown
    /// values are evenly spaced, taking turns between the fields.
    pub fn planted_job(&self, index: usize) -> Option<Planted> {
        let step = (self.jobs - self.clients) / self.unknowns();
        let offset = index.checked_sub(self.clients)?;
        let slot = offset / step;
        let planted = PLANTED[slot % PLANTED.len()];
        (offset % step == 0 && slot < self.unknowns()).then_some(planted)
    }
}
