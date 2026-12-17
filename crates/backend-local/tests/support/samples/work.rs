//! Projects and jobs.

use super::*;

pub(super) fn projects(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ProjectList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_projects(&ProjectQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_projects(&ProjectQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::ProjectGet => {
            let id = world.project().id;
            both(
                external(move |b| b.project(id).map(drop)),
                external(|b| b.project(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ProjectCreate => {
            let client = world.client().id;
            let request = new_project(client, &world.name());
            both(
                external(move |b| {
                    b.create_project(&request, key("project").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_project(&new_project(client, ""), None).map(drop)),
                missing(FieldId::ProjectName),
            )
        }
        Op::ProjectUpdate => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = ProjectPatch {
                    name: Some("Synthetic renamed".into()),
                    ..ProjectPatch::default()
                };
                external(move |b| b.update_project(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectComplete => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let complete = |revision| {
                external(move |b| b.complete_project(id, revision, date_time()).map(drop))
            };
            both(
                complete(seen),
                complete(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectReopen => {
            let view = world.project();
            let completed = world
                .gui
                .complete_project(view.id, view.revision, date_time())
                .unwrap();
            let (id, seen) = (completed.id, completed.revision);
            let reopen = |revision| external(move |b| b.reopen_project(id, revision).map(drop));
            both(
                reopen(seen),
                reopen(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectCancel => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let cancel =
                |revision| external(move |b| confirmed(|ex| b.cancel_project(id, revision, ex)));
            both(
                cancel(seen),
                cancel(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a project operation"),
    }
}

pub(super) fn jobs(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let fresh = || world.job(world.client().id);
    let seen = |job: JobView| -> (JobId, i64) { (job.id, job.revision) };
    match op {
        Op::JobList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_jobs(&JobQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_jobs(&JobQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::JobGet => {
            let id = fresh().id;
            both(
                external(move |b| b.job(id).map(drop)),
                external(|b| b.job(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::JobCreate => {
            let client = world.client().id;
            let request = new_job(client, &world.name());
            both(
                external(move |b| b.create_job(&request, key("job").as_ref()).map(drop)),
                external(move |b| b.create_job(&new_job(client, ""), None).map(drop)),
                missing(FieldId::JobName),
            )
        }
        Op::JobUpdate => {
            let (id, seen) = seen(fresh());
            let update = |revision| {
                let patch = JobPatch {
                    name: Some("Synthetic renamed".into()),
                    ..JobPatch::default()
                };
                external(move |b| b.update_job(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobComplete => {
            let (id, seen) = seen(fresh());
            let complete =
                |revision| external(move |b| b.complete_job(id, revision, date_time()).map(drop));
            both(
                complete(seen),
                complete(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobReopen => {
            let (id, revision) = seen(fresh());
            let completed = world.gui.complete_job(id, revision, date_time()).unwrap();
            let (id, seen) = seen(completed);
            let reopen = |revision| external(move |b| b.reopen_job(id, revision).map(drop));
            both(
                reopen(seen),
                reopen(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobReassign => {
            let project = world.project();
            let (id, seen) = seen(world.job(project.client));
            let attach = |revision| {
                let to = Membership::Project(project.id);
                external(move |b| b.reassign_job(id, revision, to).map(drop))
            };
            both(
                attach(seen),
                attach(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobCancel => {
            let (id, seen) = seen(fresh());
            let cancel =
                |revision| external(move |b| confirmed(|ex| b.cancel_job(id, revision, ex)));
            both(
                cancel(seen),
                cancel(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a job operation"),
    }
}
