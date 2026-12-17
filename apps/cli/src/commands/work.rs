use wl_backend_api::{
    BusinessBackend, CatalogQuery, CivilDateTime, ClientId, JobId, JobPatch, JobQuery, Membership,
    MembershipFilter, NewJob, NewProject, ProjectId, ProjectPatch, ProjectQuery, RecordId,
    WorkStatus,
};

use crate::args::{
    ArchivableList, ConfirmedRevised, Create, Paging, Revised, Target, Update, record_id,
};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Workflow {
    Show(Show) => WorkflowGet,
});

subcommands!(SpecialStatuses {
    List(ArchivableList) => SpecialStatusList,
});

subcommands!(Projects {
    List(ProjectList) => ProjectList,
    Show(Target) => ProjectGet,
    Create(Create) => ProjectCreate,
    Update(Update) => ProjectUpdate,
    /// The input is the completion date and time, as a JSON string.
    Complete(Update) => ProjectComplete,
    Reopen(Revised) => ProjectReopen,
    Cancel(ConfirmedRevised) => ProjectCancel,
});

subcommands!(Jobs {
    List(JobList) => JobList,
    Show(Target) => JobGet,
    Create(Create) => JobCreate,
    Update(Update) => JobUpdate,
    /// The input is the completion date and time, as a JSON string.
    Complete(Update) => JobComplete,
    Reopen(Revised) => JobReopen,
    /// Move a job into a project, or out of any.
    Reassign(Reassign) => JobReassign,
    Cancel(ConfirmedRevised) => JobCancel,
});

fn work_status(text: &str) -> Result<WorkStatus, serde_json::Error> {
    serde_json::from_value(text.into())
}

#[derive(Debug, clap::Args)]
pub struct Show {}

#[derive(Debug, clap::Args)]
pub struct ProjectList {
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
    /// open, completed or cancelled.
    #[arg(long, value_parser = work_status)]
    status: Option<WorkStatus>,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct JobList {
    #[arg(long, value_parser = record_id)]
    client: Option<RecordId>,
    #[arg(long, value_parser = record_id, conflicts_with = "independent")]
    project: Option<RecordId>,
    /// Only the jobs without a project.
    #[arg(long)]
    independent: bool,
    /// open, completed or cancelled.
    #[arg(long, value_parser = work_status)]
    status: Option<WorkStatus>,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Reassign {
    #[command(flatten)]
    record: Revised,
    #[command(flatten)]
    to: Destination,
}

#[derive(Debug, clap::Args)]
#[group(required = true, multiple = false)]
pub struct Destination {
    #[arg(long, value_parser = record_id)]
    project: Option<RecordId>,
    #[arg(long)]
    independent: bool,
}

pub fn workflow<B: BusinessBackend>(backend: &B, action: Workflow) -> Result<Reply, Failure> {
    match action {
        Workflow::Show(Show {}) => Reply::of(&backend.workflow()?),
    }
}

pub fn special_statuses<B: BusinessBackend>(
    backend: &B,
    action: SpecialStatuses,
) -> Result<Reply, Failure> {
    match action {
        SpecialStatuses::List(list) => {
            let query = CatalogQuery {
                archived: list.archived.filter(),
            };
            Reply::of(&backend.list_special_statuses(&query, &list.page.request())?)
        }
    }
}

pub fn projects<B: BusinessBackend>(backend: &B, action: Projects) -> Result<Reply, Failure> {
    match action {
        Projects::List(list) => {
            let query = ProjectQuery {
                client: list.client.map(ClientId),
                status: list.status,
            };
            Reply::of(&backend.list_projects(&query, &list.page.request())?)
        }
        Projects::Show(target) => Reply::of(&backend.project(ProjectId(target.id))?),
        Projects::Create(create) => {
            let request: NewProject = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            Reply::of(&backend.create_project(&request, key.as_ref())?)
        }
        Projects::Update(update) => {
            let patch: ProjectPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = ProjectId(record.target.id);
            Reply::of(&backend.update_project(id, record.expected_revision, &patch)?)
        }
        Projects::Complete(update) => {
            let at: CivilDateTime = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = ProjectId(record.target.id);
            Reply::of(&backend.complete_project(id, record.expected_revision, at)?)
        }
        Projects::Reopen(record) => {
            let id = ProjectId(record.target.id);
            Reply::of(&backend.reopen_project(id, record.expected_revision)?)
        }
        Projects::Cancel(confirmed) => {
            let record = confirmed.record;
            let id = ProjectId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.cancel_project(id, record.expected_revision, execution)?)
        }
    }
}

pub fn jobs<B: BusinessBackend>(backend: &B, action: Jobs) -> Result<Reply, Failure> {
    match action {
        Jobs::List(list) => {
            let independent = list.independent.then_some(MembershipFilter::Independent);
            let membership = list
                .project
                .map(|id| MembershipFilter::Project(ProjectId(id)))
                .or(independent);
            let query = JobQuery {
                client: list.client.map(ClientId),
                membership,
                status: list.status,
                ..Default::default()
            };
            Reply::of(&backend.list_jobs(&query, &list.page.request())?)
        }
        Jobs::Show(target) => Reply::of(&backend.job(JobId(target.id))?),
        Jobs::Create(create) => {
            let request: NewJob = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            Reply::of(&backend.create_job(&request, key.as_ref())?)
        }
        Jobs::Update(update) => {
            let patch: JobPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = JobId(record.target.id);
            Reply::of(&backend.update_job(id, record.expected_revision, &patch)?)
        }
        Jobs::Complete(update) => {
            let at: CivilDateTime = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = JobId(record.target.id);
            Reply::of(&backend.complete_job(id, record.expected_revision, at)?)
        }
        Jobs::Reopen(record) => {
            let id = JobId(record.target.id);
            Reply::of(&backend.reopen_job(id, record.expected_revision)?)
        }
        Jobs::Reassign(reassign) => {
            // Without a project the group guarantees `--independent`.
            debug_assert!(reassign.to.project.is_some() || reassign.to.independent);
            let to = reassign.to.project.map_or(Membership::Independent, |id| {
                Membership::Project(ProjectId(id))
            });
            let record = reassign.record;
            let id = JobId(record.target.id);
            Reply::of(&backend.reassign_job(id, record.expected_revision, to)?)
        }
        Jobs::Cancel(confirmed) => {
            let record = confirmed.record;
            let id = JobId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.cancel_job(id, record.expected_revision, execution)?)
        }
    }
}
