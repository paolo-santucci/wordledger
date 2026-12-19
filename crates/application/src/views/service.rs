//! Save, rename, delete and list saved views (FR-25, FR-33, FR-60).
//!
//! The service owns what makes a view valid: the name rule on the folded name,
//! the definition checked against the module's catalogue, the revision check and
//! one audit row per write. Persistence only stores. A view whose stored
//! definition no longer fits the catalogue still loads: the columns it lost are
//! dropped and named in `dropped_columns`, and the stored row is left as it is.

use wl_backend_api::{
    BackendError, ColumnState, ModuleId, OperationId, Result, SaveView, SavedView, ViewDefinition,
    ViewId, ViewKind, ViewProblem, validate_view_name,
};
use wl_domain::{Clock, IdSource};

use super::{ColumnCatalog, NewView, StoredView, ViewContent, ViewStore};
use crate::{AuditAction, AuditActor, AuditEntry, AuditSubject};

/// A definition is at most 64 KiB of canonical JSON.
const MAX_DEFINITION_BYTES: usize = 64 * 1024;
const AUDIT_SUBJECT: &str = "ui_saved_view";

pub struct ViewService<'a> {
    pub store: &'a dyn ViewStore,
    pub catalogs: &'a [Box<dyn ColumnCatalog>],
    pub clock: &'a dyn Clock,
    pub ids: &'a dyn IdSource,
    pub actor: AuditActor,
}

impl ViewService<'_> {
    /// The views of a module and kind by folded name. A stored view whose
    /// definition cannot be read at all (a version this build does not know) is
    /// left out; it stays in the dataset.
    pub fn list(&self, module: &ModuleId, kind: ViewKind) -> Result<Vec<SavedView>> {
        let mut views = Vec::new();
        for stored in self.store.list(module, kind)? {
            match self.load(&stored) {
                Ok(view) => views.push(view),
                Err(BackendError::ViewDefinitionInvalid(_)) => {}
                Err(other) => return Err(other),
            }
        }
        Ok(views)
    }

    /// Creates a view, or replaces the one `request.id` names.
    pub fn save(&self, request: &SaveView) -> Result<SavedView> {
        request.validate()?;
        let catalog = self.catalog(&request.module)?;
        let content = content_of(&request.name, &request.definition)?;
        check_definition(catalog, request.kind, &request.definition)?;
        let stored = match (request.id, request.expected_revision) {
            (None, None) => self.create(request, content)?,
            (Some(id), Some(revision)) => self.replace_view(request, id, revision, &content)?,
            _ => return Err(BackendError::InvalidValue),
        };
        self.load(&stored)
    }

    pub fn rename(&self, id: ViewId, name: &str, expected_revision: i64) -> Result<SavedView> {
        validate_view_name(name)?;
        let current = self.store.get(id)?;
        let content = ViewContent {
            name: name.trim().to_owned(),
            name_fold: fold_name(name),
            ..current.content
        };
        let audit = self.audit(OperationId::ViewRename, id);
        let stored = self.store.replace(id, expected_revision, &content, audit)?;
        self.load(&stored)
    }

    pub fn delete(&self, id: ViewId, expected_revision: i64) -> Result<()> {
        let audit = self.audit(OperationId::ViewDelete, id);
        self.store.delete(id, expected_revision, audit)
    }

    fn create(&self, request: &SaveView, content: ViewContent) -> Result<StoredView> {
        let id = ViewId(self.ids.next_id());
        let new = NewView {
            id,
            module: request.module.clone(),
            kind: request.kind,
            created_at: self.clock.now(),
            content,
        };
        self.store
            .insert(&new, self.audit(OperationId::ViewSave, id))
    }

    fn replace_view(
        &self,
        request: &SaveView,
        id: ViewId,
        expected_revision: i64,
        content: &ViewContent,
    ) -> Result<StoredView> {
        let current = self.store.get(id)?;
        if current.module != request.module || current.kind != request.kind {
            return Err(BackendError::InvalidValue);
        }
        let audit = self.audit(OperationId::ViewSave, id);
        self.store.replace(id, expected_revision, content, audit)
    }

    fn catalog(&self, module: &ModuleId) -> Result<&dyn ColumnCatalog> {
        self.catalogs
            .iter()
            .map(|catalog| &**catalog)
            .find(|catalog| catalog.module() == module)
            .ok_or(BackendError::InvalidValue)
    }

    fn audit(&self, operation: OperationId, id: ViewId) -> AuditEntry {
        AuditEntry {
            subject: Some(AuditSubject {
                kind: AUDIT_SUBJECT,
                id: id.0,
            }),
            ..AuditEntry::succeeded(
                self.clock.now(),
                self.actor,
                AuditAction::Business(operation),
            )
        }
    }

    /// Reads a stored view against today's catalogue. A module with no
    /// catalogue any more keeps no columns.
    fn load(&self, stored: &StoredView) -> Result<SavedView> {
        let mut definition: ViewDefinition = serde_json::from_str(&stored.content.definition)
            .map_err(|_| BackendError::ViewDefinitionInvalid(ViewProblem::UnsupportedVersion))?;
        if definition.v != ViewDefinition::VERSION {
            return Err(BackendError::ViewDefinitionInvalid(
                ViewProblem::UnsupportedVersion,
            ));
        }
        let catalog = self.catalog(&stored.module).ok();
        let known = |id: &wl_backend_api::ColumnId| catalog.is_some_and(|c| c.column(id).is_some());
        let mut dropped = Vec::new();
        definition.columns.retain(|column: &ColumnState| {
            let keep = known(&column.id);
            if !keep {
                dropped.push(column.id.as_str().to_owned());
            }
            keep
        });
        if let Some(group) = definition.group_by.take_if(|group| !known(group))
            && !dropped.iter().any(|name| name == group.as_str())
        {
            dropped.push(group.as_str().to_owned());
        }
        Ok(SavedView {
            id: stored.id,
            revision: stored.revision,
            module: stored.module.clone(),
            kind: stored.kind,
            name: stored.content.name.clone(),
            definition,
            dropped_columns: dropped,
        })
    }
}

fn content_of(name: &str, definition: &ViewDefinition) -> Result<ViewContent> {
    let text = serde_json::to_string(definition).map_err(|_| BackendError::InvalidValue)?;
    if text.len() > MAX_DEFINITION_BYTES {
        return Err(BackendError::ViewDefinitionInvalid(ViewProblem::TooLarge));
    }
    Ok(ViewContent {
        name: name.trim().to_owned(),
        name_fold: fold_name(name),
        definition: text,
        definition_version: definition.v,
    })
}

fn refuse(problem: ViewProblem) -> BackendError {
    BackendError::ViewDefinitionInvalid(problem)
}

/// What the kind allows, then what the catalogue knows. A filter holds the
/// compound filter alone and a dashboard the widget order alone: anything of a
/// grid on them names a column or a sort the kind does not have.
fn check_definition(
    catalog: &dyn ColumnCatalog,
    kind: ViewKind,
    definition: &ViewDefinition,
) -> Result<()> {
    let grid = kind == ViewKind::View;
    if !grid && (!definition.columns.is_empty() || definition.group_by.is_some()) {
        return Err(refuse(ViewProblem::UnknownColumn));
    }
    if !grid && definition.sort.is_some() {
        return Err(refuse(ViewProblem::UnknownSortKey));
    }
    if kind != ViewKind::Dashboard && !definition.widgets.is_empty() {
        return Err(refuse(ViewProblem::UnknownColumn));
    }
    catalog.check_filter(&definition.filter).map_err(refuse)?;
    if let Some(sort) = &definition.sort {
        catalog.check_sort(sort).map_err(refuse)?;
    }
    let groups = definition.group_by.iter();
    let named = definition
        .columns
        .iter()
        .map(|column| &column.id)
        .chain(groups);
    if named.into_iter().any(|id| catalog.column(id).is_none()) {
        return Err(refuse(ViewProblem::UnknownColumn));
    }
    let too_narrow = definition.columns.iter().any(|column| {
        catalog
            .column(&column.id)
            .is_some_and(|spec| column.width < spec.min_width)
    });
    if too_narrow {
        return Err(refuse(ViewProblem::ColumnWidth));
    }
    Ok(())
}

/// The name as compared: trimmed, lower case, and without the accents of the
/// Latin alphabets, so `Fattura`, `FATTURA` and `Fàttura` are one name.
pub fn fold_name(name: &str) -> String {
    name.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(unaccented)
        .collect()
}

fn unaccented(c: char) -> char {
    const GROUPS: [(&str, char); 18] = [
        ("àáâãäåāăą", 'a'),
        ("çćĉċč", 'c'),
        ("ďđ", 'd'),
        ("èéêëēĕėęě", 'e'),
        ("ĝğġģ", 'g'),
        ("ĥħ", 'h'),
        ("ìíîïĩīĭįı", 'i'),
        ("ĵ", 'j'),
        ("ķ", 'k'),
        ("ĺļľŀł", 'l'),
        ("ñńņň", 'n'),
        ("òóôõöøōŏő", 'o'),
        ("ŕŗř", 'r'),
        ("śŝşš", 's'),
        ("ţťŧ", 't'),
        ("ùúûüũūŭůűų", 'u'),
        ("ýÿŷ", 'y'),
        ("źżž", 'z'),
    ];
    GROUPS
        .iter()
        .find(|(accented, _)| accented.contains(c))
        .map_or(c, |(_, plain)| *plain)
}

#[cfg(test)]
mod tests {
    use super::fold_name;

    /// EC-23: names that differ in case or accents are one name.
    #[test]
    fn fr_ux_02_names_differing_in_case_or_accents_fold_equal() {
        let folded = fold_name("Fattura");
        for same in ["fattura", "FATTURA", " Fàttura ", "Fáttúrá", "FÀTTURA"] {
            assert_eq!(fold_name(same), folded, "{same}");
        }
        assert_eq!(fold_name("e\u{301}"), "e");
        assert_ne!(fold_name("Fatture"), folded);
    }
}
