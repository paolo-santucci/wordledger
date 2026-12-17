//! Prices: confirmation, canonical decimals, the "no price" result, stale
//! replies, kept drafts and keyboard operation.

use wl_backend_api::*;

use super::model::{Model, Names, PriceRow};
use super::worker::{Reply, Request, handle};
use crate::features::Feature;
use crate::features::catalog::harness::{Recorder, Screen};
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn price(n: u8, client: Option<u8>, archived: bool) -> PriceRow {
    PriceRow {
        price: PriceView {
            id: PriceId(id(n)),
            client: client.map(|n| ClientId(id(n))),
            service: ServiceId(id(10)),
            unit: UnitId(id(20)),
            currency: "EUR".to_owned(),
            unit_price: "0.085".to_owned(),
            archived_at: archived.then(|| UtcTimestamp::from_unix_millis(0).expect("a time")),
            revision: 3,
        },
        client_name: client.map(|_| "Aster".to_owned()),
    }
}

fn names() -> Names {
    Names {
        groups: Vec::new(),
        services: vec![ServiceView {
            id: ServiceId(id(10)),
            group: ServiceGroupId(id(30)),
            name: "Translation".to_owned(),
            service_type: "DTP".to_owned(),
            source_language: None,
            target_language: None,
            archived_at: None,
            revision: 0,
        }],
        units: vec![UnitView {
            id: UnitId(id(20)),
            kind: Coded {
                value: Some(UnitKind::Words),
                code: "words".to_owned(),
                needs_review: false,
            },
            name: "word".to_owned(),
            archived_at: None,
            revision: 0,
        }],
    }
}

/// The prices requests queued since the last call.
fn sent(screen: &mut Screen) -> Vec<(RequestTag, Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Prices(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

/// A screen whose list and names have been answered.
fn loaded(language: Language, rows: Vec<PriceRow>) -> (Screen, Model) {
    let (mut screen, mut model) = (Screen::new(language), Model::default());
    screen.settle(&mut model);
    for (tag, request) in sent(&mut screen) {
        let reply = match request {
            Request::List { .. } => Reply::Page(Page {
                rows: rows.clone(),
                next: None,
                total: None,
            }),
            Request::Names => Reply::Names(names()),
            _ => panic!("nothing else is loaded"),
        };
        model.apply(tag, Ok(reply));
    }
    screen.settle(&mut model);
    (screen, model)
}

fn writes(screen: &mut Screen) -> Vec<(RequestTag, Request)> {
    let all = sent(screen);
    all.into_iter()
        .filter(|(_, request)| matches!(request, Request::Write(_)))
        .collect()
}

/// Runs the queued write on the worker and says how it was authorised.
fn run(screen: &mut Screen, model: &mut Model) -> (String, String) {
    let mut queued = writes(screen);
    assert_eq!(queued.len(), 1, "one write at most");
    let (tag, request) = queued.remove(0);
    let backend = Recorder::default();
    model.apply(tag, handle(&backend, request));
    let mut recorded = backend.writes.take();
    let (write, execution) = recorded.remove(0);
    (write, format!("{execution:?}"))
}

fn owner() -> String {
    let execution = Some(Execution::Owner(UserConfirmed::by_owner()));
    format!("{execution:?}")
}

fn fill_new_price(screen: &mut Screen, model: &mut Model, price: &str) {
    screen.press(model, &screen.tr("prices.new"));
    let choose = screen.required("field.price.service");
    screen.press(model, &choose);
    screen.press(model, "Translation");
    let choose = screen.required("field.price.unit");
    screen.press(model, &choose);
    screen.press(model, "word");
    let field = screen.required("field.price.unit_price");
    screen.enter(model, &field, price);
}

#[test]
fn an_italian_rate_is_confirmed_in_c51_and_sent_canonical_by_the_owner() {
    let (mut screen, mut model) = loaded(Language::It, Vec::new());
    fill_new_price(&mut screen, &mut model, "0,0855");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    assert!(writes(&mut screen).is_empty(), "nothing before C51");
    let dialog = screen.settle(&mut model);
    assert_eq!(dialog.focused, screen.tr("policy.confirm.cancel"));
    screen.press(&mut model, &screen.tr("prices.confirm.create_accept"));
    let (write, execution) = run(&mut screen, &mut model);
    assert_eq!(write, "price 0.0855 EUR");
    assert_eq!(execution, owner());
}

#[test]
fn cancelling_c51_writes_nothing_and_keeps_the_draft() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    fill_new_price(&mut screen, &mut model, "0.09");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("policy.confirm.cancel"));
    assert!(writes(&mut screen).is_empty());
    assert!(model.is_dirty());
}

#[test]
fn a_failed_save_keeps_the_draft_and_a_stale_reply_changes_nothing() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    fill_new_price(&mut screen, &mut model, "0.09");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.create_accept"));
    let (tag, _) = writes(&mut screen).remove(0);
    let stale = RequestTag {
        seq: tag.seq - 1,
        ..tag
    };
    model.apply(stale, Ok(Reply::Written));
    assert!(model.is_saving() && model.is_dirty());
    model.apply(tag, Err(Failure::from(BackendError::Storage)));
    assert!(!model.is_saving() && model.is_dirty());
    let shown = screen.settle(&mut model);
    assert!(shown.shows("0.09"));
    assert!(
        shown.shows(
            Failure::from(BackendError::Storage).message(crate::i18n::catalog(Language::En))
        )
    );
}

#[test]
fn an_unreadable_rate_is_shown_beside_the_field_and_sends_nothing() {
    let (mut screen, mut model) = loaded(Language::It, Vec::new());
    fill_new_price(&mut screen, &mut model, "0.0855");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("field_reason.malformed")));
    assert!(writes(&mut screen).is_empty());
}

#[test]
fn editing_a_rate_changes_only_the_rate_after_confirmation() {
    let (mut screen, mut model) = loaded(Language::It, vec![price(1, None, false)]);
    screen.press(&mut model, "Translation");
    screen.press(&mut model, &screen.tr("prices.edit"));
    assert!(screen.settle(&mut model).shows("0,085"), "regional display");
    let field = screen.required("field.price.unit_price");
    screen.enter(&mut model, &field, "5");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.update_accept"));
    let (write, execution) = run(&mut screen, &mut model);
    assert!(
        write.starts_with("update price ") && write.contains('5'),
        "{write}"
    );
    assert_eq!(execution, owner());
}

#[test]
fn archive_and_unarchive_ask_first() {
    for (archived, button, accept, expected) in [
        (false, "prices.archive", "prices.archive", "archive price"),
        (
            true,
            "prices.unarchive",
            "prices.unarchive",
            "unarchive price",
        ),
    ] {
        let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, archived)]);
        screen.press(&mut model, "Translation");
        screen.press(&mut model, &screen.tr(button));
        assert!(writes(&mut screen).is_empty());
        assert_eq!(
            screen.settle(&mut model).focused,
            screen.tr("policy.confirm.cancel")
        );
        // The dialog's own button is the next one after Cancel.
        screen.press(&mut model, &screen.tr(accept));
        assert_eq!(run(&mut screen, &mut model), (expected.to_owned(), owner()));
    }
}

#[test]
fn general_prices_are_copied_to_a_client_after_a_preview() {
    let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, false)]);
    screen.press(&mut model, &screen.tr("prices.copy_all"));
    let (tag, request) = sent(&mut screen).pop().expect("a client search");
    assert!(matches!(request, Request::Clients { .. }));
    let choice = (ClientId(id(9)), "Aster".to_owned(), "CL-1".to_owned());
    let page = Page {
        rows: vec![choice],
        next: None,
        total: None,
    };
    model.apply(tag, Ok(Reply::Clients(page)));
    screen.press(&mut model, "Aster · CL-1");
    assert!(writes(&mut screen).is_empty(), "C51 first");
    screen.press(&mut model, &screen.tr("prices.confirm.copy_accept"));
    assert_eq!(run(&mut screen, &mut model), ("copy 1".to_owned(), owner()));
}

#[test]
fn a_rate_lookup_without_a_price_says_so_instead_of_showing_zero() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    screen.press(&mut model, &screen.tr("prices.lookup"));
    let choose = screen.required("field.price.service");
    screen.press(&mut model, &choose);
    screen.press(&mut model, "Translation");
    let choose = screen.required("field.price.unit");
    screen.press(&mut model, &choose);
    screen.press(&mut model, "word");
    screen.press(&mut model, &screen.tr("prices.lookup_run"));
    let (tag, request) = sent(&mut screen).pop().expect("a lookup");
    assert!(matches!(request, Request::Resolve(_)));
    let none = PriceResolution {
        source: ResolutionSource::None,
        price: None,
    };
    let stale = RequestTag {
        seq: tag.seq - 1,
        ..tag
    };
    model.apply(stale, Ok(Reply::Resolved(none.clone())));
    assert!(
        !screen
            .settle(&mut model)
            .shows(&screen.tr("pricing.no_price"))
    );
    model.apply(tag, Ok(Reply::Resolved(none)));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("pricing.no_price")));
    assert!(shown.shows(&screen.tr("shell.value.unavailable")));
    assert!(!shown.shows("0.00"));
    screen.press(&mut model, &screen.tr("shell.commit.cancel"));
    assert!(screen.settle(&mut model).shows(&screen.tr("prices.new")));
}

#[test]
fn a_conflict_compares_and_never_overwrites_silently() {
    let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, false)]);
    screen.press(&mut model, "Translation");
    screen.press(&mut model, &screen.tr("prices.edit"));
    let field = screen.required("field.price.unit_price");
    screen.enter(&mut model, &field, "5");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.update_accept"));
    let (tag, _) = writes(&mut screen).remove(0);
    model.apply(tag, Err(Failure::from(BackendError::Conflict)));
    screen.settle(&mut model);
    let (tag, request) = sent(&mut screen).pop().expect("the current record");
    assert!(matches!(request, Request::Current(_)));
    let mut current = price(1, None, false);
    current.price.unit_price = "0.099".to_owned();
    current.price.revision = 4;
    model.apply(tag, Ok(Reply::Current(current)));
    assert!(screen.settle(&mut model).shows("0.099"));
    screen.press(&mut model, &screen.tr("shell.conflict.keep"));
    assert!(model.is_dirty());
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.update_accept"));
    let (_, request) = writes(&mut screen).remove(0);
    assert!(format!("{request:?}").contains("Update"), "{request:?}");
    assert!(format!("{request:?}").contains(", 4,"), "{request:?}");
}

#[test]
fn a_stale_list_is_dropped_and_invalidation_keeps_the_draft() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    fill_new_price(&mut screen, &mut model, "1");
    model.invalidate();
    assert!(model.is_dirty());
    let late = RequestTag {
        view: "prices_list",
        seq: 1,
        draft: None,
    };
    let page = Page {
        rows: vec![price(1, None, false)],
        next: None,
        total: None,
    };
    model.apply(late, Ok(Reply::Page(page)));
    assert!(model.rows().is_empty());
}

#[test]
fn a_late_comparison_never_lands_on_another_record() {
    let rows = vec![price(1, None, false), price(2, Some(9), false)];
    let (mut screen, mut model) = loaded(Language::En, rows);
    screen.press(&mut model, "Translation");
    screen.press(&mut model, &screen.tr("prices.edit"));
    let field = screen.required("field.price.unit_price");
    screen.enter(&mut model, &field, "5");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.update_accept"));
    let (tag, _) = writes(&mut screen).remove(0);
    model.apply(tag, Err(Failure::from(BackendError::Conflict)));
    screen.settle(&mut model);
    let (tag, _) = sent(&mut screen).pop().expect("the current record");
    model.close_editor();
    screen.settle(&mut model);
    screen.press(&mut model, "Aster");
    screen.press(&mut model, &screen.tr("prices.edit"));
    model.apply(tag, Ok(Reply::Current(price(1, None, false))));
    let shown = screen.settle(&mut model);
    assert!(!shown.shows(&screen.tr("shell.conflict.title")));
}

#[test]
fn the_filters_single_copy_and_form_client_work_from_the_keyboard() {
    let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, false)]);
    for (button, scope, archived) in [
        (
            "prices.scope.general",
            PriceScope::General,
            ArchivedFilter::Active,
        ),
        (
            "catalog.filter.all",
            PriceScope::General,
            ArchivedFilter::All,
        ),
        ("prices.scope.all", PriceScope::All, ArchivedFilter::All),
    ] {
        screen.press(&mut model, &screen.tr(button));
        for (tag, request) in sent(&mut screen) {
            let reply = match request {
                Request::List {
                    scope: asked,
                    archived: filter,
                    ..
                } => {
                    assert_eq!((asked, filter), (scope, archived));
                    Reply::Page(Page {
                        rows: vec![price(1, None, false)],
                        next: None,
                        total: None,
                    })
                }
                Request::Names => Reply::Names(names()),
                _ => panic!("nothing else is loaded"),
            };
            model.apply(tag, Ok(reply));
        }
    }
    screen.press(&mut model, "Translation");
    screen.press(&mut model, &screen.tr("prices.copy"));
    assert!(matches!(
        sent(&mut screen).pop(),
        Some((_, Request::Clients { .. }))
    ));
    screen.press(&mut model, &screen.tr("policy.confirm.cancel"));

    screen.press(&mut model, &screen.tr("prices.new"));
    screen.press(&mut model, &screen.tr("prices.choose_client"));
    let (tag, _) = sent(&mut screen).pop().expect("a client search");
    let page = Page {
        rows: vec![(ClientId(id(9)), "Aster".to_owned(), "CL-1".to_owned())],
        next: None,
        total: None,
    };
    model.apply(tag, Ok(Reply::Clients(page)));
    screen.press(&mut model, "Aster · CL-1");
    assert!(model.is_dirty());
    screen.press(&mut model, &screen.tr("prices.clear_client"));
    assert!(!model.is_dirty());
}
