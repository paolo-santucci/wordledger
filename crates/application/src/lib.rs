use std::path::PathBuf;
use wl_backend_api::{DemoRecord, Result};

/// Demonstration use cases. Future financial rules belong in the domain, not adapters.
pub struct DemoService {
    database: PathBuf,
}
impl DemoService {
    pub fn new(database: PathBuf) -> Self {
        Self { database }
    }
    pub fn read(&self) -> Result<DemoRecord> {
        wl_persistence::read_demo(&self.database)
    }
    pub fn increment(&self, expected: i64) -> Result<DemoRecord> {
        wl_persistence::increment(&self.database, expected)
    }
}
