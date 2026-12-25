//! Columns read through another table: a source that names a currency, a
//! service or a unit by id is given a column with what the id stands for.
//!
//! The id column stays as it is, so nothing of the source is replaced.

use std::collections::BTreeMap;

use crate::decode::{SourceTable, SourceValue};
use crate::mapping::{Lookup, Mapping, MappingError};
use crate::stage::{StageError, StageInput};

/// What joins the names of a record and of those above it.
const PATH_SEPARATOR: &str = " / ";
/// The deepest hierarchy followed; a loop in the source ends here.
const MAX_DEPTH: usize = 16;

struct Entry<'a> {
    name: &'a str,
    parent: Option<&'a str>,
}

/// Adds the columns the sheet's lookups name to their tables. An id the
/// referenced table does not have gives a null; a referenced table that is not
/// among the inputs is refused.
pub fn resolve_lookups(mapping: &Mapping, inputs: &mut [StageInput]) -> Result<(), StageError> {
    for position in 0..inputs.len() {
        let Some(table) = mapping.table(&inputs[position].table) else {
            continue;
        };
        for lookup in &table.lookups {
            let referenced = inputs
                .iter()
                .find(|input| input.table == lookup.table)
                .ok_or_else(|| StageError::UnknownTable {
                    table: lookup.table.clone(),
                })?;
            let key = mapping
                .table(&lookup.table)
                .and_then(|table| table.key.first())
                .ok_or_else(|| StageError::UnknownTable {
                    table: lookup.table.clone(),
                })?;
            let names = names(lookup, key, &referenced.data)?;
            let data = &inputs[position].data;
            let ids = index_of(data, &inputs[position].table, &lookup.column)?;
            if data.column_index(&lookup.name).is_some() {
                return Err(StageError::Mapping(MappingError::DuplicateTarget {
                    table: inputs[position].table.clone(),
                    targets: vec![lookup.name.clone()],
                }));
            }
            let found: Vec<SourceValue> = data
                .rows
                .iter()
                .map(|row| match &row.values[ids] {
                    SourceValue::Text(id) => path(&names, id),
                    SourceValue::Null | SourceValue::Empty => None,
                })
                .map(|name| name.map_or(SourceValue::Null, SourceValue::Text))
                .collect();
            let data = &mut inputs[position].data;
            data.header.push(lookup.name.clone());
            for (row, value) in data.rows.iter_mut().zip(found) {
                row.values.push(value);
            }
        }
    }
    Ok(())
}

fn index_of(data: &SourceTable, table: &str, column: &str) -> Result<usize, StageError> {
    data.column_index(column).ok_or_else(|| {
        StageError::Mapping(MappingError::UnknownColumn {
            table: table.to_owned(),
            column: column.to_owned(),
        })
    })
}

fn names<'a>(
    lookup: &Lookup,
    key: &str,
    data: &'a SourceTable,
) -> Result<BTreeMap<&'a str, Entry<'a>>, StageError> {
    let key = index_of(data, &lookup.table, key)?;
    let value = index_of(data, &lookup.table, &lookup.value)?;
    let parent = match &lookup.parent {
        Some(column) => Some(index_of(data, &lookup.table, column)?),
        None => None,
    };
    let text = |value: &'a SourceValue| match value {
        SourceValue::Text(text) => Some(text.trim()).filter(|text| !text.is_empty()),
        SourceValue::Null | SourceValue::Empty => None,
    };
    Ok(data
        .rows
        .iter()
        .filter_map(|row| {
            let entry = Entry {
                name: text(&row.values[value])?,
                parent: parent.and_then(|index| text(&row.values[index])),
            };
            Some((text(&row.values[key])?, entry))
        })
        .collect())
}

/// The name of the record, after the names of those above it.
fn path(names: &BTreeMap<&str, Entry<'_>>, id: &str) -> Option<String> {
    let mut entry = names.get(id.trim())?;
    let mut parts = vec![entry.name];
    while let Some(above) = entry.parent.and_then(|parent| names.get(parent)) {
        if parts.len() == MAX_DEPTH {
            break;
        }
        parts.push(above.name);
        entry = above;
    }
    parts.reverse();
    Some(parts.join(PATH_SEPARATOR))
}
