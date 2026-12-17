//! Projects, jobs and special statuses, read and written as whole rows. No read
//! joins to live pricing: a job carries its own snapshot.

use rusqlite::{Row, params, params_from_iter, types::FromSql, types::Value};
use wl_application::{
    StatusOwner, StoredConversionSnapshot, StoredJob, StoredJobPricing, StoredMembershipChange,
    StoredPricing, StoredProject, StoredSpecialStatus, StoredUnitSnapshot, WorkTx,
    query::{Keyset, ListAfter, Listing},
};
use wl_backend_api::{
    ArchivedFilter, BackendError, CatalogQuery, ClientId, ContactId, JobDateField, JobId, JobQuery,
    JobSortKey, MembershipFilter, PriceId, ProjectId, ProjectQuery, QuoteId, QuoteItemId, Result,
    ServiceGroupId, ServiceId, SpecialStatusId, UnitId,
};
use wl_domain::{
    CivilDateTime, CodeSet, DomainError, HumanCode, JobStatus, RecordId, UtcTimestamp, WorkStatus,
};

use super::list_query::{self, Column, Filter, Order, Source};
use crate::{SqliteBusinessTx, error::sql};

const PROJECT: &str = "SELECT id, code, client_id, name, description, start_at, deadline_at,
    completed_at, cancelled_at, status, origin_quote_id, created_at, revision FROM project";

/// The columns of a job row, which `job_row` reads by name.
macro_rules! job_columns {
    () => {
        "id, code, client_id, project_id, contact_id, title, client_reference,
    po_number, service_group_id, service_id, currency, pricing_mode, rate, quantity, unit_id,
    unit_kind, unit_name, source_quantity, source_unit_id, source_unit_kind, source_unit_name,
    conversion_ratio, price_source, price_id, minimum_fee_minor, unit_price_minor, amount_minor,
    assigned_at, deadline_at, completed_at, cancelled_at, status, work_notes, instructions,
    origin_quote_id, origin_quote_item_id, created_at, revision"
    };
}

const JOB: &str = concat!("SELECT ", job_columns!(), " FROM job");

const JOB_SOURCE: Source = Source {
    table: "job",
    columns: job_columns!(),
    id: "id",
    tie: "rowid",
};

/// Where the search text of a job list looks.
const JOB_SEARCH: [&str; 4] = ["title", "code", "client_reference", "po_number"];

const SPECIAL_STATUS: &str = "SELECT id, name, colour, applies_to, archived_at, created_at,
    revision FROM special_status";

/// The columns of one row, the id first.
type Columns = Vec<(&'static str, Value)>;

fn get<T: FromSql>(row: &Row<'_>, column: &str) -> Result<T> {
    row.get(column).map_err(sql)
}

/// A value that does not parse means the dataset was not written by us.
fn parsed<T>(
    row: &Row<'_>,
    column: &str,
    parse: impl FnOnce(&str) -> std::result::Result<T, DomainError>,
) -> Result<T> {
    parse(&get::<String>(row, column)?).map_err(|_| BackendError::DatasetDamaged)
}

fn optional<T>(
    row: &Row<'_>,
    column: &str,
    parse: impl FnOnce(&str) -> std::result::Result<T, DomainError>,
) -> Result<Option<T>> {
    get::<Option<String>>(row, column)?
        .map(|text| parse(&text).map_err(|_| BackendError::DatasetDamaged))
        .transpose()
}

fn project_row(row: &Row<'_>) -> Result<StoredProject> {
    Ok(StoredProject {
        id: ProjectId(parsed(row, "id", RecordId::parse)?),
        code: parsed(row, "code", HumanCode::parse)?,
        client: ClientId(parsed(row, "client_id", RecordId::parse)?),
        name: get(row, "name")?,
        description: get(row, "description")?,
        start_at: optional(row, "start_at", CivilDateTime::parse)?,
        deadline_at: optional(row, "deadline_at", CivilDateTime::parse)?,
        completed_at: optional(row, "completed_at", CivilDateTime::parse)?,
        cancelled_at: optional(row, "cancelled_at", UtcTimestamp::parse_rfc3339)?,
        status: get(row, "status")?,
        origin_quote: optional(row, "origin_quote_id", RecordId::parse)?.map(QuoteId),
        created_at: parsed(row, "created_at", UtcTimestamp::parse_rfc3339)?,
        revision: get(row, "revision")?,
    })
}

fn project_columns(project: &StoredProject) -> Columns {
    vec![
        ("id", project.id.0.to_string().into()),
        ("code", project.code.as_str().to_owned().into()),
        ("client_id", project.client.0.to_string().into()),
        ("name", project.name.clone().into()),
        ("description", project.description.clone().into()),
        ("start_at", project.start_at.map(|at| at.to_string()).into()),
        (
            "deadline_at",
            project.deadline_at.map(|at| at.to_string()).into(),
        ),
        (
            "completed_at",
            project.completed_at.map(|at| at.to_string()).into(),
        ),
        (
            "cancelled_at",
            project.cancelled_at.map(UtcTimestamp::to_rfc3339).into(),
        ),
        ("status", project.status.clone().into()),
        (
            "origin_quote_id",
            project.origin_quote.map(|quote| quote.0.to_string()).into(),
        ),
        ("created_at", project.created_at.to_rfc3339().into()),
        ("revision", project.revision.into()),
    ]
}

/// The unit snapshot held by the columns `<prefix>unit_{id,kind,name}`.
fn unit_snapshot(row: &Row<'_>, prefix: &str) -> Result<Option<StoredUnitSnapshot>> {
    let Some(id) = optional(row, &format!("{prefix}unit_id"), RecordId::parse)? else {
        return Ok(None);
    };
    Ok(Some(StoredUnitSnapshot {
        id: UnitId(id),
        kind: get(row, &format!("{prefix}unit_kind"))?,
        name: get(row, &format!("{prefix}unit_name"))?,
    }))
}

fn conversion_snapshot(row: &Row<'_>) -> Result<Option<StoredConversionSnapshot>> {
    let Some(source_unit) = unit_snapshot(row, "source_")? else {
        return Ok(None);
    };
    Ok(Some(StoredConversionSnapshot {
        source_quantity: get(row, "source_quantity")?,
        source_unit,
        ratio: get(row, "conversion_ratio")?,
    }))
}

fn pricing_row(row: &Row<'_>) -> Result<StoredJobPricing> {
    let Some(mode) = get::<Option<String>>(row, "pricing_mode")? else {
        return Ok(StoredJobPricing::Legacy {
            quantity: get(row, "quantity")?,
            unit_price_minor: get(row, "unit_price_minor")?,
            amount_minor: get(row, "amount_minor")?,
        });
    };
    Ok(StoredJobPricing::Snapshot(Box::new(StoredPricing {
        mode,
        rate: get(row, "rate")?,
        quantity: get(row, "quantity")?,
        unit: unit_snapshot(row, "")?,
        conversion: conversion_snapshot(row)?,
        price_source: get(row, "price_source")?,
        price: optional(row, "price_id", RecordId::parse)?.map(PriceId),
        minimum_fee_minor: get(row, "minimum_fee_minor")?,
        amount_minor: get(row, "amount_minor")?,
    })))
}

/// Every price column, so that an update leaves nothing of the previous price.
fn pricing_columns(pricing: &StoredJobPricing) -> Columns {
    let (snapshot, quantity, unit_price_minor, amount_minor) = match pricing {
        StoredJobPricing::Legacy {
            quantity,
            unit_price_minor,
            amount_minor,
        } => (None, quantity, *unit_price_minor, *amount_minor),
        StoredJobPricing::Snapshot(price) => (Some(price), &price.quantity, 0, price.amount_minor),
    };
    let unit = snapshot.and_then(|price| price.unit.as_ref());
    let conversion = snapshot.and_then(|price| price.conversion.as_ref());
    let source = conversion.map(|conversion| &conversion.source_unit);
    vec![
        (
            "pricing_mode",
            snapshot.map(|price| price.mode.clone()).into(),
        ),
        ("rate", snapshot.and_then(|price| price.rate.clone()).into()),
        ("quantity", quantity.clone().into()),
        ("unit_id", unit.map(|unit| unit.id.0.to_string()).into()),
        ("unit_kind", unit.map(|unit| unit.kind.clone()).into()),
        ("unit_name", unit.map(|unit| unit.name.clone()).into()),
        (
            "source_quantity",
            conversion.map(|from| from.source_quantity.clone()).into(),
        ),
        (
            "source_unit_id",
            source.map(|unit| unit.id.0.to_string()).into(),
        ),
        (
            "source_unit_kind",
            source.map(|unit| unit.kind.clone()).into(),
        ),
        (
            "source_unit_name",
            source.map(|unit| unit.name.clone()).into(),
        ),
        (
            "conversion_ratio",
            conversion.map(|from| from.ratio.clone()).into(),
        ),
        (
            "price_source",
            snapshot.map(|price| price.price_source.clone()).into(),
        ),
        (
            "price_id",
            snapshot
                .and_then(|price| price.price)
                .map(|price| price.0.to_string())
                .into(),
        ),
        (
            "minimum_fee_minor",
            snapshot.and_then(|price| price.minimum_fee_minor).into(),
        ),
        ("unit_price_minor", unit_price_minor.into()),
        ("amount_minor", amount_minor.into()),
    ]
}

fn job_row(row: &Row<'_>) -> Result<StoredJob> {
    Ok(StoredJob {
        id: JobId(parsed(row, "id", RecordId::parse)?),
        code: parsed(row, "code", HumanCode::parse)?,
        client: ClientId(parsed(row, "client_id", RecordId::parse)?),
        project: optional(row, "project_id", RecordId::parse)?.map(ProjectId),
        contact: optional(row, "contact_id", RecordId::parse)?.map(ContactId),
        name: get(row, "title")?,
        client_reference: get(row, "client_reference")?,
        po_number: get(row, "po_number")?,
        service_group: optional(row, "service_group_id", RecordId::parse)?.map(ServiceGroupId),
        service: optional(row, "service_id", RecordId::parse)?.map(ServiceId),
        currency: get(row, "currency")?,
        pricing: pricing_row(row)?,
        assigned_at: optional(row, "assigned_at", CivilDateTime::parse)?,
        deadline_at: optional(row, "deadline_at", CivilDateTime::parse)?,
        completed_at: optional(row, "completed_at", CivilDateTime::parse)?,
        cancelled_at: optional(row, "cancelled_at", UtcTimestamp::parse_rfc3339)?,
        status: get(row, "status")?,
        work_notes: get(row, "work_notes")?,
        instructions: get(row, "instructions")?,
        origin_quote: optional(row, "origin_quote_id", RecordId::parse)?.map(QuoteId),
        origin_quote_item: optional(row, "origin_quote_item_id", RecordId::parse)?.map(QuoteItemId),
        created_at: parsed(row, "created_at", UtcTimestamp::parse_rfc3339)?,
        revision: get(row, "revision")?,
    })
}

fn job_columns(job: &StoredJob) -> Columns {
    let mut columns: Columns = vec![
        ("id", job.id.0.to_string().into()),
        ("code", job.code.as_str().to_owned().into()),
        ("client_id", job.client.0.to_string().into()),
        ("project_id", job.project.map(|id| id.0.to_string()).into()),
        ("contact_id", job.contact.map(|id| id.0.to_string()).into()),
        ("title", job.name.clone().into()),
        ("client_reference", job.client_reference.clone().into()),
        ("po_number", job.po_number.clone().into()),
        (
            "service_group_id",
            job.service_group.map(|id| id.0.to_string()).into(),
        ),
        ("service_id", job.service.map(|id| id.0.to_string()).into()),
        ("currency", job.currency.clone().into()),
        (
            "assigned_at",
            job.assigned_at.map(|at| at.to_string()).into(),
        ),
        (
            "deadline_at",
            job.deadline_at.map(|at| at.to_string()).into(),
        ),
        (
            "completed_at",
            job.completed_at.map(|at| at.to_string()).into(),
        ),
        (
            "cancelled_at",
            job.cancelled_at.map(UtcTimestamp::to_rfc3339).into(),
        ),
        ("status", job.status.clone().into()),
        ("work_notes", job.work_notes.clone().into()),
        ("instructions", job.instructions.clone().into()),
        (
            "origin_quote_id",
            job.origin_quote.map(|id| id.0.to_string()).into(),
        ),
        (
            "origin_quote_item_id",
            job.origin_quote_item.map(|id| id.0.to_string()).into(),
        ),
        ("created_at", job.created_at.to_rfc3339().into()),
        ("revision", job.revision.into()),
    ];
    columns.extend(pricing_columns(&job.pricing));
    columns
}

fn special_status_row(row: &Row<'_>) -> Result<StoredSpecialStatus> {
    Ok(StoredSpecialStatus {
        id: SpecialStatusId(parsed(row, "id", RecordId::parse)?),
        name: get(row, "name")?,
        colour: get(row, "colour")?,
        applies_to: get(row, "applies_to")?,
        archived_at: optional(row, "archived_at", UtcTimestamp::parse_rfc3339)?,
        created_at: parsed(row, "created_at", UtcTimestamp::parse_rfc3339)?,
        revision: get(row, "revision")?,
    })
}

fn special_status_columns(status: &StoredSpecialStatus) -> Columns {
    vec![
        ("id", status.id.0.to_string().into()),
        ("name", status.name.clone().into()),
        ("colour", status.colour.clone().into()),
        ("applies_to", status.applies_to.clone().into()),
        (
            "archived_at",
            status.archived_at.map(UtcTimestamp::to_rfc3339).into(),
        ),
        ("created_at", status.created_at.to_rfc3339().into()),
        ("revision", status.revision.into()),
    ]
}

/// The position to list after. The empty one precedes every row.
fn position(after: Option<&Keyset>) -> (String, String) {
    after.map_or_else(Default::default, |last| {
        (last.key.clone(), last.id.to_string())
    })
}

/// The table holding the special statuses of `owner`, its owner column and the
/// owner id.
fn assignment(owner: StatusOwner) -> (&'static str, &'static str, String) {
    match owner {
        StatusOwner::Project(id) => ("project_special_status", "project_id", id.0.to_string()),
        StatusOwner::Job(id) => ("job_special_status", "job_id", id.0.to_string()),
    }
}

impl SqliteBusinessTx<'_> {
    /// The rows of `query`, each read by `read`.
    fn work_rows<T>(
        &self,
        query: &str,
        parameters: impl rusqlite::Params,
        read: impl Fn(&Row<'_>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut statement = self.connection().prepare(query).map_err(sql)?;
        let mut rows = statement.query(parameters).map_err(sql)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            found.push(read(row)?);
        }
        Ok(found)
    }

    fn work_row<T>(
        &self,
        select: &str,
        id: RecordId,
        read: impl Fn(&Row<'_>) -> Result<T>,
    ) -> Result<Option<T>> {
        let query = format!("{select} WHERE id=?1");
        let mut found = self.work_rows(&query, params![id.to_string()], read)?;
        Ok(found.pop())
    }

    fn count(&self, query: &str) -> Result<u64> {
        let rows: i64 = self
            .connection()
            .query_row(query, [], |row| row.get(0))
            .map_err(sql)?;
        u64::try_from(rows).map_err(|_| BackendError::DatasetDamaged)
    }

    /// Table and column names come from this module only; values are bound.
    fn insert_work_row(&self, table: &str, columns: Columns) -> Result<()> {
        let (names, values): (Vec<_>, Vec<_>) = columns.into_iter().unzip();
        let placeholders = vec!["?"; names.len()].join(",");
        let statement = format!(
            "INSERT INTO {table}({}) VALUES ({placeholders})",
            names.join(",")
        );
        self.connection()
            .execute(&statement, params_from_iter(values))
            .map_err(sql)?;
        Ok(())
    }

    /// Writes every column of the row whose id is the first one.
    fn update_work_row(&self, table: &str, columns: Columns) -> Result<()> {
        let (names, values): (Vec<_>, Vec<_>) = columns.into_iter().unzip();
        let assignments: Vec<_> = (1..)
            .zip(&names)
            .map(|(number, name)| format!("{name}=?{number}"))
            .collect();
        let statement = format!("UPDATE {table} SET {} WHERE id=?1", assignments.join(","));
        let written = self
            .connection()
            .execute(&statement, params_from_iter(values))
            .map_err(sql)?;
        if written == 0 {
            return Err(BackendError::NotFound);
        }
        Ok(())
    }
}

impl WorkTx for SqliteBusinessTx<'_> {
    fn project(&mut self, id: ProjectId) -> Result<Option<StoredProject>> {
        self.work_row(PROJECT, id.0, project_row)
    }

    fn list_projects(
        &mut self,
        query: &ProjectQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredProject>> {
        let (key, id) = position(after);
        let select = format!(
            "{PROJECT} WHERE (created_at, id) > (?1, ?2)
                AND (?3 IS NULL OR client_id = ?3)
                AND (?4 IS NULL OR status = ?4)
                ORDER BY created_at, id LIMIT ?5"
        );
        let client = query.client.map(|client| client.0.to_string());
        let status = query.status.map(CodeSet::code);
        self.work_rows(
            &select,
            params![key, id, client, status, limit],
            project_row,
        )
    }

    fn insert_project(&mut self, project: &StoredProject) -> Result<()> {
        self.insert_work_row("project", project_columns(project))
    }

    fn update_project(&mut self, project: &StoredProject) -> Result<()> {
        self.update_work_row("project", project_columns(project))
    }

    fn count_projects(&mut self) -> Result<u64> {
        self.count("SELECT count(*) FROM project")
    }

    fn job(&mut self, id: JobId) -> Result<Option<StoredJob>> {
        self.work_row(JOB, id.0, job_row)
    }

    fn list_jobs(
        &mut self,
        query: &JobQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>> {
        let (key, id) = position(after);
        let select = format!(
            "{JOB} WHERE (created_at, id) > (?1, ?2)
                AND (?3 IS NULL OR client_id = ?3)
                AND (?4 IS NULL OR status = ?4)
                AND (?5 IS NULL OR project_id = ?5)
                AND (?6 = 0 OR project_id IS NULL)
                ORDER BY created_at, id LIMIT ?7"
        );
        let client = query.client.map(|client| client.0.to_string());
        let status = query.status.map(job_status_code);
        let (project, independent) = match query.membership {
            Some(MembershipFilter::Project(project)) => (Some(project.0.to_string()), false),
            Some(MembershipFilter::Independent) => (None, true),
            None => (None, false),
        };
        self.work_rows(
            &select,
            params![key, id, client, status, project, independent, limit],
            job_row,
        )
    }

    fn list_jobs_sorted(
        &mut self,
        query: &JobQuery,
        after: Option<&ListAfter>,
        limit: u16,
    ) -> Result<Listing<StoredJob>> {
        let order = Order {
            group: query.sort.group.map(job_sort_column),
            key: job_sort_column(query.sort.key),
            direction: query.sort.direction,
        };
        list_query::list(
            self.connection(),
            &JOB_SOURCE,
            &job_filter(query),
            &order,
            after,
            limit,
            job_row,
        )
    }

    fn insert_job(&mut self, job: &StoredJob) -> Result<()> {
        self.insert_work_row("job", job_columns(job))
    }

    fn update_job(&mut self, job: &StoredJob) -> Result<()> {
        self.update_work_row("job", job_columns(job))
    }

    fn count_jobs(&mut self) -> Result<u64> {
        self.count("SELECT count(*) FROM job")
    }

    fn insert_membership_change(&mut self, change: &StoredMembershipChange) -> Result<()> {
        self.insert_work_row(
            "job_membership_change",
            vec![
                ("id", change.id.to_string().into()),
                ("job_id", change.job.0.to_string().into()),
                (
                    "from_project_id",
                    change.from.map(|id| id.0.to_string()).into(),
                ),
                ("to_project_id", change.to.map(|id| id.0.to_string()).into()),
                ("changed_at", change.changed_at.to_rfc3339().into()),
                ("audit_seq", change.audit_seq.0.into()),
            ],
        )
    }

    fn special_status(&mut self, id: SpecialStatusId) -> Result<Option<StoredSpecialStatus>> {
        self.work_row(SPECIAL_STATUS, id.0, special_status_row)
    }

    fn list_special_statuses(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredSpecialStatus>> {
        let (key, id) = position(after);
        let archived = match query.archived {
            ArchivedFilter::Active => Some(false),
            ArchivedFilter::Archived => Some(true),
            ArchivedFilter::All => None,
        };
        let select = format!(
            "{SPECIAL_STATUS} WHERE (name, id) > (?1, ?2)
                AND (?3 IS NULL OR (archived_at IS NOT NULL) = ?3)
                ORDER BY name, id LIMIT ?4"
        );
        self.work_rows(
            &select,
            params![key, id, archived, limit],
            special_status_row,
        )
    }

    fn insert_special_status(&mut self, status: &StoredSpecialStatus) -> Result<()> {
        self.insert_work_row("special_status", special_status_columns(status))
    }

    fn update_special_status(&mut self, status: &StoredSpecialStatus) -> Result<()> {
        self.update_work_row("special_status", special_status_columns(status))
    }

    fn special_statuses_of(&mut self, owner: StatusOwner) -> Result<Vec<SpecialStatusId>> {
        let (table, column, owner) = assignment(owner);
        let select = format!(
            "SELECT special_status_id FROM {table} WHERE {column}=?1 ORDER BY special_status_id"
        );
        self.work_rows(&select, params![owner], |row| {
            parsed(row, "special_status_id", RecordId::parse).map(SpecialStatusId)
        })
    }

    fn replace_special_statuses(
        &mut self,
        owner: StatusOwner,
        statuses: &[SpecialStatusId],
    ) -> Result<()> {
        let (table, column, owner) = assignment(owner);
        self.atomically(|database| {
            database
                .execute(
                    &format!("DELETE FROM {table} WHERE {column}=?1"),
                    params![owner],
                )
                .map_err(sql)?;
            let insert =
                format!("INSERT INTO {table}({column}, special_status_id) VALUES (?1, ?2)");
            for status in statuses {
                database
                    .execute(&insert, params![owner, status.0.to_string()])
                    .map_err(sql)?;
            }
            Ok(())
        })
    }
}

/// Jobs keep the schema-3 codes, where `delivered` means completed.
/// The expression a job list sorts by. A missing date is the empty text, which
/// precedes every date; names compare in ASCII lower case.
fn job_sort_column(key: JobSortKey) -> Column {
    match key {
        JobSortKey::Code => Column::text("code"),
        JobSortKey::Name => Column::text("lower(title)"),
        JobSortKey::Client => {
            Column::text("(SELECT lower(display_name) FROM client WHERE client.id = job.client_id)")
        }
        JobSortKey::Status => Column::text("status"),
        JobSortKey::AssignedAt => Column::text("COALESCE(assigned_at, '')"),
        JobSortKey::DeadlineAt => Column::text("COALESCE(deadline_at, '')"),
        JobSortKey::Amount => Column::integer("amount_minor"),
    }
}

fn job_date_column(field: JobDateField) -> &'static str {
    match field {
        JobDateField::DeadlineAt => "deadline_at",
        JobDateField::AssignedAt => "assigned_at",
        JobDateField::CompletedAt => "completed_at",
    }
}

/// The conditions of a job query other than its sort, with the values bound.
fn job_filter(query: &JobQuery) -> Filter {
    let mut filter = Filter::default();
    if let Some(client) = query.client {
        filter.equals("client_id", client.0.to_string());
    }
    if let Some(status) = query.status {
        filter.equals("status", job_status_code(status).to_owned());
    }
    match query.membership {
        Some(MembershipFilter::Project(project)) => {
            filter.equals("project_id", project.0.to_string());
        }
        Some(MembershipFilter::Independent) => filter.fixed("project_id IS NULL"),
        None => {}
    }
    if let Some(text) = &query.search {
        filter.search(&JOB_SEARCH, text);
    }
    if let Some(range) = &query.date {
        filter.date_range(
            job_date_column(range.field),
            range.from.map(|date| date.to_string()),
            range.to.map(|date| date.to_string()),
        );
    }
    filter
}

fn job_status_code(status: WorkStatus) -> &'static str {
    match status {
        WorkStatus::Open => JobStatus::Open,
        WorkStatus::Completed => JobStatus::Delivered,
        WorkStatus::Cancelled => JobStatus::Cancelled,
    }
    .code()
}

#[cfg(test)]
mod tests {
    use rusqlite::params;
    use wl_application::{
        AuditActor, AuditSeq, BusinessStore, BusinessTx, CodeSeries, StatusOwner,
        StoredConversionSnapshot, StoredJob, StoredJobPricing, StoredMembershipChange,
        StoredPricing, StoredProject, StoredSpecialStatus, StoredUnitSnapshot, WorkTx,
        query::Keyset,
    };
    use wl_backend_api::{
        ArchivedFilter, CatalogQuery, ClientId, ContactId, JobId, JobQuery, MembershipFilter,
        PriceId, ProjectId, ProjectQuery, QuoteId, QuoteItemId, Result, ServiceGroupId, ServiceId,
        SpecialStatusId, UnitId,
    };
    use wl_domain::{CivilDateTime, HumanCode, UtcTimestamp, WorkStatus};

    use crate::repo::testing::{id, now, store};
    use crate::{SqliteBusinessStore, SqliteBusinessTx};

    fn civil(text: &str) -> Option<CivilDateTime> {
        Some(CivilDateTime::parse(text).unwrap())
    }

    fn at(second: u8) -> UtcTimestamp {
        UtcTimestamp::parse_rfc3339(&format!("2026-12-12T10:00:{second:02}.000Z")).unwrap()
    }

    fn code(tx: &mut SqliteBusinessTx<'_>, series: CodeSeries) -> Result<HumanCode> {
        tx.allocate_code(series, now(), AuditActor::Gui)
    }

    /// The rows projects and jobs refer to.
    fn insert_parents(tx: &mut SqliteBusinessTx<'_>) -> Result<()> {
        let client = code(tx, CodeSeries::Client)?;
        let quote = code(tx, CodeSeries::Quote)?;
        let [
            client_id,
            contact,
            group,
            service,
            unit,
            price,
            quote_id,
            item,
        ] = [10, 11, 13, 14, 15, 16, 17, 18].map(|byte| id(byte).to_string());
        let when = now().to_rfc3339();
        let database = tx.connection();
        database
            .execute(
                "INSERT INTO client(id, code, display_name, default_currency, created_at)
                    VALUES (?1, ?2, 'Synthetic', 'EUR', ?3)",
                params![client_id, client.as_str(), when],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO contact(id, client_id, name, created_at)
                    VALUES (?1, ?2, 'Contact', ?3)",
                params![contact, client_id, when],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO service_group(id, name, created_at) VALUES (?1, 'Group', ?2)",
                params![group, when],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO service(id, group_id, name, service_type, created_at)
                    VALUES (?1, ?2, 'Service', 'translation', ?3)",
                params![service, group, when],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO unit(id, kind, name, created_at) VALUES (?1, 'words', 'word', ?2)",
                params![unit, when],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO price(id, service_id, unit_id, currency, unit_price, created_at)
                    VALUES (?1, ?2, ?3, 'EUR', '0.12', ?4)",
                params![price, service, unit, when],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO quote(id, code, client_id, title, currency, status, total_minor,
                    created_at) VALUES (?1, ?2, ?3, 'Quote', 'EUR', 'accepted', 0, ?4)",
                params![quote_id, quote.as_str(), client_id, when],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO quote_item(id, quote_id, position, name, pricing_mode, quantity,
                    price_source, amount_minor) VALUES (?1, ?2, 1, 'Item', 'free', '1', 'none', 0)",
                params![item, quote_id],
            )
            .unwrap();
        Ok(())
    }

    fn prepared() -> (tempfile::TempDir, SqliteBusinessStore) {
        let (root, store) = store();
        store.write(insert_parents).unwrap();
        (root, store)
    }

    fn project(tx: &mut SqliteBusinessTx<'_>, byte: u8) -> Result<StoredProject> {
        Ok(StoredProject {
            id: ProjectId(id(byte)),
            code: code(tx, CodeSeries::Project)?,
            client: ClientId(id(10)),
            name: "Project \u{1F4D8} \u{05D0}".into(),
            description: Some("first\r\nsecond".into()),
            start_at: civil("2026-12-01T09:00"),
            deadline_at: civil("2026-12-24T18:30"),
            completed_at: civil("2026-12-20T12:00"),
            cancelled_at: Some(at(5)),
            status: "from-the-future".into(),
            origin_quote: Some(QuoteId(id(17))),
            created_at: now(),
            revision: 3,
        })
    }

    fn snapshot() -> StoredPricing {
        StoredPricing {
            mode: "per_unit".into(),
            rate: Some("0.1200".into()),
            quantity: "1234.5".into(),
            unit: Some(StoredUnitSnapshot {
                id: UnitId(id(15)),
                kind: "words".into(),
                name: "word".into(),
            }),
            conversion: Some(StoredConversionSnapshot {
                source_quantity: "5.0".into(),
                source_unit: StoredUnitSnapshot {
                    id: UnitId(id(15)),
                    kind: "pages".into(),
                    name: "page".into(),
                },
                ratio: "246.9".into(),
            }),
            price_source: "client".into(),
            price: Some(PriceId(id(16))),
            minimum_fee_minor: Some(2_000),
            amount_minor: 14_814,
        }
    }

    /// A job with every column set.
    fn job(tx: &mut SqliteBusinessTx<'_>, byte: u8) -> Result<StoredJob> {
        Ok(StoredJob {
            id: JobId(id(byte)),
            code: code(tx, CodeSeries::Job)?,
            client: ClientId(id(10)),
            project: None,
            contact: Some(ContactId(id(11))),
            name: "Job".into(),
            client_reference: Some("REF-1".into()),
            po_number: Some("PO-2".into()),
            service_group: Some(ServiceGroupId(id(13))),
            service: Some(ServiceId(id(14))),
            currency: "EUR".into(),
            pricing: StoredJobPricing::Snapshot(Box::new(snapshot())),
            assigned_at: civil("2026-12-01T09:00"),
            deadline_at: civil("2026-12-24T18:30"),
            completed_at: civil("2026-12-20T12:00"),
            cancelled_at: Some(at(5)),
            status: "delivered".into(),
            work_notes: Some("notes\r\n\u{1F4DD}".into()),
            instructions: Some("instructions".into()),
            origin_quote: Some(QuoteId(id(17))),
            origin_quote_item: Some(QuoteItemId(id(18))),
            created_at: now(),
            revision: 7,
        })
    }

    /// The same job with nothing optional.
    fn bare(mut job: StoredJob) -> StoredJob {
        job.contact = None;
        job.client_reference = None;
        job.po_number = None;
        job.service_group = None;
        job.service = None;
        job.assigned_at = None;
        job.deadline_at = None;
        job.completed_at = None;
        job.cancelled_at = None;
        job.work_notes = None;
        job.instructions = None;
        job.origin_quote = None;
        job.origin_quote_item = None;
        job
    }

    fn special_status(byte: u8, name: &str) -> StoredSpecialStatus {
        StoredSpecialStatus {
            id: SpecialStatusId(id(byte)),
            name: name.into(),
            colour: "amber".into(),
            applies_to: "both".into(),
            archived_at: None,
            created_at: now(),
            revision: 0,
        }
    }

    #[test]
    fn a_project_round_trips_through_insert_and_update() {
        let (_root, store) = prepared();

        store
            .write(|tx| {
                let mut stored = project(tx, 30)?;
                tx.insert_project(&stored)?;
                assert_eq!(tx.project(stored.id)?, Some(stored.clone()));

                stored.name = "Renamed".into();
                stored.description = None;
                stored.start_at = None;
                stored.deadline_at = None;
                stored.completed_at = None;
                stored.cancelled_at = None;
                stored.origin_quote = None;
                stored.status = "open".into();
                stored.revision = 4;
                tx.update_project(&stored)?;
                assert_eq!(tx.project(stored.id)?, Some(stored.clone()));
                assert_eq!(tx.project(ProjectId(id(99)))?, None);
                let absent = StoredProject {
                    id: ProjectId(id(99)),
                    ..stored
                };
                assert_eq!(
                    tx.update_project(&absent),
                    Err(wl_backend_api::BackendError::NotFound)
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_job_round_trips_every_column_and_stays_bare_when_updated_so() {
        let (_root, store) = prepared();

        store
            .write(|tx| {
                let parent = project(tx, 30)?;
                tx.insert_project(&parent)?;
                let mut stored = job(tx, 40)?;
                stored.project = Some(parent.id);
                tx.insert_job(&stored)?;
                assert_eq!(tx.job(stored.id)?, Some(stored.clone()));

                let mut stored = bare(stored);
                stored.project = None;
                stored.status = "from-the-future".into();
                stored.pricing = StoredJobPricing::Snapshot(Box::new(StoredPricing {
                    mode: "free".into(),
                    rate: None,
                    unit: None,
                    conversion: None,
                    price: None,
                    minimum_fee_minor: None,
                    price_source: "none".into(),
                    amount_minor: 0,
                    ..snapshot()
                }));
                stored.revision = 8;
                tx.update_job(&stored)?;
                assert_eq!(tx.job(stored.id)?, Some(stored));
                assert_eq!(tx.job(JobId(id(99)))?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_job_without_pricing_mode_reads_and_writes_as_legacy() {
        let (_root, store) = prepared();

        store
            .write(|tx| {
                let number = code(tx, CodeSeries::Job)?;
                tx.connection()
                    .execute(
                        "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                            unit_price_minor, amount_minor, created_at)
                            VALUES (?1, ?2, ?3, 'Old', 'open', 'EUR', '2.50', 400, 1000, ?4)",
                        params![
                            id(41).to_string(),
                            number.as_str(),
                            id(10).to_string(),
                            now().to_rfc3339()
                        ],
                    )
                    .unwrap();
                let legacy = StoredJobPricing::Legacy {
                    quantity: "2.50".into(),
                    unit_price_minor: 400,
                    amount_minor: 1000,
                };
                let mut read = tx.job(JobId(id(41)))?.unwrap();
                assert_eq!(read.pricing, legacy);
                assert_eq!((read.project, read.revision), (None, 0));

                read.work_notes = Some("added".into());
                read.revision = 1;
                tx.update_job(&read)?;
                assert_eq!(tx.job(read.id)?, Some(read));
                Ok(())
            })
            .unwrap();
    }

    fn ids<T>(rows: Vec<T>, id_of: impl Fn(&T) -> wl_domain::RecordId) -> Vec<wl_domain::RecordId> {
        rows.iter().map(id_of).collect()
    }

    fn after(created_at: UtcTimestamp, byte: u8) -> Keyset {
        Keyset {
            key: created_at.to_rfc3339(),
            id: id(byte),
        }
    }

    /// Thirty jobs whose sort keys repeat, so every order has ties to break.
    fn seed_sortable_jobs(tx: &mut SqliteBusinessTx<'_>) -> Result<()> {
        for byte in 40..70_u8 {
            let mut stored = bare(job(tx, byte)?);
            let n = u32::from(byte);
            stored.name = ["Delta", "alpha", "Charlie", "bravo", "Echo"][(n % 5) as usize].into();
            stored.status = ["open", "delivered", "cancelled"][(n % 3) as usize].into();
            stored.pricing = StoredJobPricing::Legacy {
                quantity: "1".into(),
                unit_price_minor: 0,
                amount_minor: i64::from(n * 7 % 4) * 100,
            };
            stored.deadline_at =
                [None, civil("2026-03-01T08:00"), civil("2026-03-01T09:30")][(n % 3) as usize];
            stored.assigned_at = [civil("2026-02-01T08:00"), None][(n % 2) as usize];
            stored.created_at = at(u8::try_from(n % 50).unwrap());
            tx.insert_job(&stored)?;
        }
        Ok(())
    }

    #[test]
    fn jobs_that_tie_on_every_sort_key_page_in_creation_order() {
        use wl_application::query::ListAfter;

        let (_root, store) = prepared();
        // Ids out of order, one creation instant, no deadline: only insertion
        // order tells the jobs apart.
        let bytes = [90_u8, 41, 77, 42, 60];
        store
            .write(|tx| {
                for byte in bytes {
                    let mut stored = bare(job(tx, byte)?);
                    stored.created_at = at(1);
                    tx.insert_job(&stored)?;
                }
                let query = JobQuery::default();
                let mut walked = Vec::new();
                let mut after: Option<ListAfter> = None;
                loop {
                    let page = tx.list_jobs_sorted(&query, after.as_ref(), 2)?;
                    let Some(last) = page.rows.last() else { break };
                    after = Some(ListAfter {
                        id: last.id,
                        position: Some(last.position.clone()),
                    });
                    walked.extend(page.rows.iter().map(|listed| listed.id));
                }
                assert_eq!(walked, bytes.map(id));
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_sorted_list_pages_to_the_unpaged_order_for_every_key_direction_and_group() {
        use wl_application::query::ListAfter;
        use wl_backend_api::{Direction, JobSortKey, SortSpec};

        let keys = [
            JobSortKey::Code,
            JobSortKey::Name,
            JobSortKey::Client,
            JobSortKey::Status,
            JobSortKey::AssignedAt,
            JobSortKey::DeadlineAt,
            JobSortKey::Amount,
        ];
        let (_root, store) = prepared();
        store
            .write(|tx| {
                seed_sortable_jobs(tx)?;
                let mut order_of = |sort: SortSpec<JobSortKey>, page: u16, by_row: bool| {
                    let query = JobQuery {
                        sort,
                        ..JobQuery::default()
                    };
                    let mut found = Vec::new();
                    let mut after: Option<ListAfter> = None;
                    loop {
                        let listing = tx.list_jobs_sorted(&query, after.as_ref(), page)?;
                        assert_eq!(listing.total, 30);
                        let last = listing.rows.last().map(|listed| ListAfter {
                            id: listed.id,
                            position: (!by_row).then(|| listed.position.clone()),
                        });
                        let full = listing.rows.len() == usize::from(page);
                        found.extend(listing.rows.into_iter().map(|listed| listed.id));
                        match last {
                            Some(last) if full => after = Some(last),
                            _ => return Ok::<_, wl_backend_api::BackendError>(found),
                        }
                    }
                };
                for key in keys {
                    for direction in [Direction::Asc, Direction::Desc] {
                        for group in [None, Some(JobSortKey::Status)] {
                            let sort = SortSpec {
                                group,
                                key,
                                direction,
                            };
                            let unpaged = order_of(sort, 100, false)?;
                            let mut distinct = unpaged.clone();
                            distinct.sort();
                            distinct.dedup();
                            assert_eq!(distinct.len(), 30, "{sort:?}");
                            for (page, by_row) in [(1, false), (4, true), (7, false), (11, true)] {
                                assert_eq!(
                                    order_of(sort, page, by_row)?,
                                    unpaged,
                                    "{sort:?} {page}"
                                );
                            }
                        }
                    }
                }
                // Amount descending, the id ascending within an amount: the oracle is
                // this module's own vector, not the list.
                let query = JobQuery {
                    sort: SortSpec {
                        group: None,
                        key: JobSortKey::Amount,
                        direction: Direction::Desc,
                    },
                    ..JobQuery::default()
                };
                let mut expected: Vec<(std::cmp::Reverse<u32>, wl_domain::RecordId)> = (40..70_u8)
                    .map(|byte| (std::cmp::Reverse(u32::from(byte) * 7 % 4), id(byte)))
                    .collect();
                expected.sort_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.to_string().cmp(&b.1.to_string()))
                });
                let listed: Vec<_> = tx
                    .list_jobs_sorted(&query, None, 100)?
                    .rows
                    .into_iter()
                    .map(|row| row.id)
                    .collect();
                let expected: Vec<_> = expected.into_iter().map(|row| row.1).collect();
                assert_eq!(listed, expected);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn projects_are_listed_in_creation_order_with_filters_and_a_keyset() {
        let (_root, store) = prepared();

        store
            .write(|tx| {
                for (byte, second, status) in
                    [(33, 2, "open"), (32, 1, "completed"), (31, 1, "open")]
                {
                    let mut stored = project(tx, byte)?;
                    stored.created_at = at(second);
                    stored.status = status.into();
                    tx.insert_project(&stored)?;
                }
                let mut list = |query: ProjectQuery, from: Option<Keyset>, limit| {
                    let rows = tx.list_projects(&query, from.as_ref(), limit)?;
                    Ok::<_, wl_backend_api::BackendError>(ids(rows, |row| row.id.0))
                };
                let all = ProjectQuery::default();
                assert_eq!(list(all.clone(), None, 10)?, [id(31), id(32), id(33)]);
                assert_eq!(list(all.clone(), None, 2)?, [id(31), id(32)]);
                assert_eq!(list(all, Some(after(at(1), 32)), 10)?, [id(33)]);
                let open = ProjectQuery {
                    client: Some(ClientId(id(10))),
                    status: Some(WorkStatus::Open),
                };
                assert_eq!(list(open, None, 10)?, [id(31), id(33)]);
                let other = ProjectQuery {
                    client: Some(ClientId(id(99))),
                    status: None,
                };
                assert!(list(other, None, 10)?.is_empty());
                assert_eq!(tx.count_projects()?, 3);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn jobs_are_listed_by_client_membership_and_status() {
        let (_root, store) = prepared();

        store
            .write(|tx| {
                assert_eq!((tx.count_projects()?, tx.count_jobs()?), (0, 0));
                let parent = project(tx, 30)?;
                tx.insert_project(&parent)?;
                for (byte, second, status, member) in [
                    (43, 2, "open", false),
                    (42, 1, "delivered", true),
                    (41, 1, "open", true),
                ] {
                    let mut stored = bare(job(tx, byte)?);
                    stored.created_at = at(second);
                    stored.status = status.into();
                    stored.project = member.then_some(parent.id);
                    tx.insert_job(&stored)?;
                }
                let mut list = |query: JobQuery, from: Option<Keyset>, limit| {
                    let rows = tx.list_jobs(&query, from.as_ref(), limit)?;
                    Ok::<_, wl_backend_api::BackendError>(ids(rows, |row| row.id.0))
                };
                let all = JobQuery::default;
                assert_eq!(list(all(), None, 10)?, [id(41), id(42), id(43)]);
                assert_eq!(list(all(), None, 1)?, [id(41)]);
                assert_eq!(list(all(), Some(after(at(1), 41)), 10)?, [id(42), id(43)]);
                let membership = |membership| JobQuery {
                    membership: Some(membership),
                    ..all()
                };
                let inside = membership(MembershipFilter::Project(parent.id));
                assert_eq!(list(inside, None, 10)?, [id(41), id(42)]);
                let outside = membership(MembershipFilter::Independent);
                assert_eq!(list(outside, None, 10)?, [id(43)]);
                let status = |status| JobQuery {
                    client: Some(ClientId(id(10))),
                    status: Some(status),
                    ..all()
                };
                assert_eq!(list(status(WorkStatus::Completed), None, 10)?, [id(42)]);
                assert_eq!(list(status(WorkStatus::Open), None, 10)?, [id(41), id(43)]);
                assert!(list(status(WorkStatus::Cancelled), None, 10)?.is_empty());
                let other = JobQuery {
                    client: Some(ClientId(id(99))),
                    ..all()
                };
                assert!(list(other, None, 10)?.is_empty());
                assert_eq!((tx.count_projects()?, tx.count_jobs()?), (1, 3));
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn special_statuses_round_trip_and_are_listed_by_name() {
        let (_root, store) = store();

        store
            .write(|tx| {
                tx.insert_special_status(&special_status(52, "Waiting"))?;
                let mut held = special_status(51, "On hold");
                tx.insert_special_status(&held)?;
                assert_eq!(tx.special_status(held.id)?, Some(held.clone()));

                held.name = "Zzz".into();
                held.colour = "from-the-future".into();
                held.applies_to = "jobs".into();
                held.archived_at = Some(at(3));
                held.revision = 1;
                tx.update_special_status(&held)?;
                assert_eq!(tx.special_status(held.id)?, Some(held.clone()));
                assert_eq!(tx.special_status(SpecialStatusId(id(99)))?, None);

                let mut list = |archived, from: Option<Keyset>| {
                    let query = CatalogQuery { archived };
                    let rows = tx.list_special_statuses(&query, from.as_ref(), 10)?;
                    Ok::<_, wl_backend_api::BackendError>(ids(rows, |row| row.id.0))
                };
                assert_eq!(list(ArchivedFilter::Active, None)?, [id(52)]);
                assert_eq!(list(ArchivedFilter::Archived, None)?, [id(51)]);
                assert_eq!(list(ArchivedFilter::All, None)?, [id(52), id(51)]);
                let waiting = Keyset {
                    key: "Waiting".into(),
                    id: id(52),
                };
                assert_eq!(list(ArchivedFilter::All, Some(waiting))?, [id(51)]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn replacing_special_statuses_changes_only_that_owner() {
        let (_root, store) = prepared();

        store
            .write(|tx| {
                let parent = project(tx, 30)?;
                tx.insert_project(&parent)?;
                let stored = job(tx, 40)?;
                tx.insert_job(&stored)?;
                let [held, waiting] = [51, 52].map(|byte| SpecialStatusId(id(byte)));
                tx.insert_special_status(&special_status(51, "On hold"))?;
                tx.insert_special_status(&special_status(52, "Waiting"))?;
                let (of_project, of_job) =
                    (StatusOwner::Project(parent.id), StatusOwner::Job(stored.id));

                tx.replace_special_statuses(of_project, &[waiting])?;
                tx.replace_special_statuses(of_job, &[waiting, held])?;
                assert_eq!(tx.special_statuses_of(of_project)?, [waiting]);
                assert_eq!(tx.special_statuses_of(of_job)?, [held, waiting]);

                let unknown = SpecialStatusId(id(99));
                assert!(
                    tx.replace_special_statuses(of_job, &[held, unknown])
                        .is_err()
                );
                assert_eq!(tx.special_statuses_of(of_job)?, [held, waiting]);

                tx.replace_special_statuses(of_job, &[])?;
                assert!(tx.special_statuses_of(of_job)?.is_empty());
                assert_eq!(tx.special_statuses_of(of_project)?, [waiting]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_membership_change_is_recorded_as_given() {
        let (_root, store) = prepared();

        store
            .write(|tx| {
                let parent = project(tx, 30)?;
                tx.insert_project(&parent)?;
                let stored = job(tx, 40)?;
                tx.insert_job(&stored)?;

                tx.insert_membership_change(&StoredMembershipChange {
                    id: id(60),
                    job: stored.id,
                    from: None,
                    to: Some(parent.id),
                    changed_at: at(9),
                    audit_seq: AuditSeq(12),
                })?;

                let row: (String, String, Option<String>, String, String, i64) = tx
                    .connection()
                    .query_row(
                        "SELECT id, job_id, from_project_id, to_project_id, changed_at, audit_seq
                            FROM job_membership_change",
                        [],
                        |row| {
                            Ok((
                                row.get(0)?,
                                row.get(1)?,
                                row.get(2)?,
                                row.get(3)?,
                                row.get(4)?,
                                row.get(5)?,
                            ))
                        },
                    )
                    .unwrap();
                assert_eq!(
                    row,
                    (
                        id(60).to_string(),
                        id(40).to_string(),
                        None,
                        id(30).to_string(),
                        at(9).to_rfc3339(),
                        12
                    )
                );
                Ok(())
            })
            .unwrap();
    }
}
