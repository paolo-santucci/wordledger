//! The files of the previous program the owner named, the inventory read from
//! them and the dry run that maps them. What was read or checked holds only for
//! the very files it was read from: naming another file withdraws it.

use std::path::PathBuf;

use wl_backend_api::{Inventory, MappingReport};

use super::worker::{Reply, Request};
use crate::features::Context;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

pub(super) const INVENTORY: &str = "migration_inventory";
pub(super) const DRY_RUN: &str = "migration_dry_run";

/// What a read or a check found, with the files it concerns.
struct Found<T> {
    paths: Vec<String>,
    value: T,
}

/// A read or a check whose answer is still to come.
type Asked = Option<(RequestTag, Vec<String>)>;

#[derive(Default)]
pub struct Source {
    pub paths: Vec<String>,
    /// The path being typed.
    pub entry: String,
    inventory: Option<Found<Inventory>>,
    mapping: Option<Found<MappingReport>>,
    reading: Asked,
    checking: Asked,
    failure: Option<Failure>,
}

impl Source {
    /// Whether a path can be added: it is not empty and not there yet.
    pub fn can_add(&self) -> bool {
        let path = self.entry.trim();
        !path.is_empty() && !self.paths.iter().any(|known| known == path)
    }

    pub fn add(&mut self) {
        if self.can_add() {
            self.paths.push(self.entry.trim().to_owned());
            self.entry.clear();
            self.failure = None;
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.paths.len() {
            self.paths.remove(index);
            self.failure = None;
        }
    }

    /// The inventory of these very files.
    pub fn inventory(&self) -> Option<&Inventory> {
        let found = self.inventory.as_ref()?;
        (found.paths == self.paths).then_some(&found.value)
    }

    /// The dry run of these very files.
    pub fn mapping(&self) -> Option<&MappingReport> {
        let found = self.mapping.as_ref()?;
        (found.paths == self.paths).then_some(&found.value)
    }

    pub fn is_busy(&self) -> bool {
        self.reading.is_some() || self.checking.is_some()
    }

    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    pub fn is_checking(&self) -> bool {
        self.checking.is_some()
    }

    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }

    pub fn can_read(&self) -> bool {
        !self.paths.is_empty() && !self.is_busy()
    }

    pub fn can_check(&self) -> bool {
        self.inventory().is_some() && !self.is_busy()
    }

    /// The files changed under the owner: nothing read from them still holds.
    pub fn withdraw(&mut self) {
        self.inventory = None;
        self.mapping = None;
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.paths.iter().map(PathBuf::from).collect()
    }

    pub fn read(&mut self, cx: &mut Context) {
        if !self.can_read() {
            return;
        }
        self.withdraw();
        self.failure = None;
        let tag = cx.tags.next(INVENTORY);
        self.reading = Some((tag, self.paths.clone()));
        cx.send(Command::Migration(tag, Request::Inventory(self.paths())));
    }

    pub fn check(&mut self, cx: &mut Context) {
        if !self.can_check() {
            return;
        }
        self.mapping = None;
        self.failure = None;
        let tag = cx.tags.next(DRY_RUN);
        self.checking = Some((tag, self.paths.clone()));
        cx.send(Command::Migration(tag, Request::DryRun(self.paths())));
    }

    /// The reply of the read or of the check; one of them asked for it by this tag.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if let Some((_, paths)) = self.reading.take_if(|(asked, _)| *asked == tag) {
            match result {
                Ok(Reply::Inventory(value)) => {
                    self.inventory = Some(Found {
                        paths,
                        value: *value,
                    });
                }
                Ok(_) => self.failure = Some(Failure::BackendUnavailable),
                Err(failure) => self.failure = Some(failure),
            }
        } else if let Some((_, paths)) = self.checking.take_if(|(asked, _)| *asked == tag) {
            match result {
                Ok(Reply::Mapping(value)) => {
                    self.mapping = Some(Found {
                        paths,
                        value: *value,
                    });
                }
                Ok(_) => self.failure = Some(Failure::BackendUnavailable),
                Err(failure) => self.failure = Some(failure),
            }
        }
    }
}
