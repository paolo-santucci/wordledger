//! The open records across the modules, as the strip and the guard need them:
//! one entry for each record, not one for each module.

use super::{Leave, Route, guard::Subject};
use crate::features::{Context, Feature, Features};
use crate::forms::records::{DraftId, RecordSummary};

/// Where the modules are reached. The window's `Features` is the one that
/// matters; a test puts a module of its own in its place.
pub trait Modules {
    fn module(&mut self, route: Route) -> Option<&mut dyn Feature>;
}

impl Modules for Features {
    fn module(&mut self, route: Route) -> Option<&mut dyn Feature> {
        self.get(route)
    }
}

/// An open record, with the module that keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub route: Route,
    pub summary: RecordSummary,
}

/// Every open record of every module, in module order.
pub fn open(modules: &mut impl Modules) -> Vec<Entry> {
    let mut entries = Vec::new();
    for route in Route::ALL {
        let Some(host) = modules.module(route).and_then(|module| module.records()) else {
            continue;
        };
        let found = host.summaries().into_iter();
        entries.extend(found.map(|summary| Entry { route, summary }));
    }
    entries
}

/// What a leave would lose: one record, or a module whose form is not a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guarded {
    pub route: Route,
    pub draft: Option<DraftId>,
    /// The name the question gives; none for a module without records.
    pub title: Option<String>,
}

/// The unsaved changes a leave would lose. Closing one record concerns that
/// record only; any other way out concerns every dirty record.
pub fn dirty(modules: &mut impl Modules, leave: Leave) -> Vec<Guarded> {
    let mut guarded = Vec::new();
    for route in Route::ALL {
        let Some(module) = modules.module(route) else {
            continue;
        };
        let records = module.records().map(|host| host.summaries());
        let mut named: Vec<Guarded> = records
            .into_iter()
            .flatten()
            .filter(|summary| summary.dirty)
            .filter(|summary| match leave {
                Leave::Record(_, id) => summary.id == id,
                _ => true,
            })
            .map(|summary| Guarded {
                route,
                draft: Some(summary.id),
                title: Some(summary.title),
            })
            .collect();
        if named.is_empty() && !matches!(leave, Leave::Record(..)) && module.is_dirty() {
            named.push(Guarded {
                route,
                draft: None,
                title: None,
            });
        }
        guarded.append(&mut named);
    }
    guarded
}

/// The V43 subject made of those records.
pub struct Dirty<'a, M: Modules> {
    modules: &'a mut M,
    items: &'a [Guarded],
}

impl<'a, M: Modules> Dirty<'a, M> {
    pub fn new(modules: &'a mut M, items: &'a [Guarded]) -> Self {
        Self { modules, items }
    }

    fn summary(&mut self, item: &Guarded) -> Option<RecordSummary> {
        let draft = item.draft?;
        let host = self.modules.module(item.route)?.records()?;
        host.summaries()
            .into_iter()
            .find(|summary| summary.id == draft)
    }
}

impl<M: Modules> Subject for Dirty<'_, M> {
    fn names(&mut self) -> Vec<String> {
        self.items
            .iter()
            .filter_map(|item| item.title.clone())
            .collect()
    }

    fn is_dirty(&mut self) -> bool {
        let items = self.items;
        items.iter().any(|item| match item.draft {
            Some(_) => self.summary(item).is_some_and(|summary| summary.dirty),
            None => self
                .modules
                .module(item.route)
                .is_some_and(|module| module.is_dirty()),
        })
    }

    fn is_saving(&mut self) -> bool {
        let items = self.items;
        items.iter().any(|item| match item.draft {
            Some(_) => self.summary(item).is_some_and(|summary| summary.saving),
            None => self
                .modules
                .module(item.route)
                .is_some_and(|module| module.is_saving()),
        })
    }

    fn save(&mut self, cx: &mut Context) {
        let items = self.items;
        for item in items {
            let Some(module) = self.modules.module(item.route) else {
                continue;
            };
            match item.draft {
                Some(draft) => {
                    if let Some(host) = module.records() {
                        host.save_record(draft, cx);
                    }
                }
                None => module.save(cx),
            }
        }
    }

    fn discard(&mut self) {
        let items = self.items;
        for item in items {
            let Some(module) = self.modules.module(item.route) else {
                continue;
            };
            match item.draft {
                Some(draft) => {
                    if let Some(host) = module.records() {
                        host.discard_record(draft);
                    }
                }
                None => module.discard(),
            }
        }
    }
}
