//! Quotes.

use super::*;

pub(super) fn quotes(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::QuoteList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_quotes(&QuoteQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_quotes(&QuoteQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::QuoteGet => {
            let id = world.quote().id;
            both(
                external(move |b| b.quote(id).map(drop)),
                external(|b| b.quote(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::QuoteCreate => {
            let client = world.client().id;
            let request = new_quote(client, &world.name());
            both(
                external(move |b| b.create_quote(&request, key("quote").as_ref()).map(drop)),
                external(move |b| b.create_quote(&new_quote(client, ""), None).map(drop)),
                missing(FieldId::QuoteTitle),
            )
        }
        Op::QuoteUpdate => {
            let view = world.quote();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = QuotePatch {
                    title: Some("Synthetic renamed".into()),
                    ..QuotePatch::default()
                };
                external(move |b| b.update_quote(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::QuoteDecide => {
            let view = world.quote();
            let (id, seen) = (view.id, view.revision);
            let decide = |revision| {
                external(move |b| {
                    b.decide_quote(id, revision, QuoteDecision::Accept)
                        .map(drop)
                })
            };
            both(
                decide(seen),
                decide(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::QuoteClone => {
            let id = world.quote().id;
            both(
                external(move |b| b.clone_quote(id, key("clone").as_ref()).map(drop)),
                external(|b| b.clone_quote(unknown(), None).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::QuoteConvert => {
            let accepted = world.accepted_quote();
            let open = world.quote();
            let convert = |view: QuoteView| {
                external(move |b| {
                    let target = ConversionTarget::Independent;
                    b.convert_quote(view.id, view.revision, target, key("convert").as_ref())
                        .map(drop)
                })
            };
            both(
                convert(accepted),
                convert(open),
                BackendError::Rule(RuleViolation::QuoteNotAccepted),
            )
        }
        _ => unreachable!("{op:?} is not a quote operation"),
    }
}
