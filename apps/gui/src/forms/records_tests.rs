//! FR-UX-04: records open at once, each with its own draft, base revision and
//! conflict state; replies, guards and dataset changes act on one record.

use wl_backend_api::{BackendError, FieldError, RecordId};

use super::records::{DraftId, MAX_OPEN, OpenRecords, OpenRefusal, Refusal, SaveOutcome};
use crate::worker::{RequestTag, Tags};

const VIEW: &str = "jobs_write";

type Records = OpenRecords<String>;

fn job(n: u8) -> Option<RecordId> {
    Some(RecordId::from_bytes([n; 16]))
}

fn open(records: &mut Records, n: u8) -> DraftId {
    let title = format!("J-{n}");
    let opened = records.open("job", job(n), title, Some(i64::from(n)), String::new());
    opened.expect("room for the record").id
}

fn edit(records: &mut Records, id: DraftId, text: &str) {
    let record = records.get_mut(id).expect("an open record");
    record.draft_mut().value_mut().push_str(text);
}

fn three(records: &mut Records) -> [DraftId; 3] {
    let ids = [1, 2, 3].map(|n| open(records, n));
    for id in ids {
        edit(records, id, "typed");
    }
    ids
}

fn save(records: &mut Records, tags: &mut Tags, id: DraftId) -> RequestTag {
    let sent = records.submit(id, tags, VIEW, |value| -> Result<_, Vec<FieldError>> {
        Ok(value.clone())
    });
    sent.expect("a write to send").0
}

#[test]
fn fr_ux_04_three_drafts() {
    let (mut records, mut tags) = (Records::new(), Tags::default());
    let [one, two, three] = three(&mut records);
    let tag = save(&mut records, &mut tags, two);

    let outcome = records.reply(tag, Err(BackendError::Conflict));

    assert_eq!(outcome, Some((two, SaveOutcome::Conflict)));
    assert!(records.get(two).expect("open").conflict().is_some());
    for other in [one, three] {
        let record = records.get(other).expect("open");
        assert!(record.conflict().is_none());
        assert!(record.draft().is_dirty());
    }
    assert!(records.get(two).expect("open").draft().is_dirty());
    let revisions = [one, two, three].map(|id| records.get(id).expect("open").base_revision());
    assert_eq!(revisions, [Some(1), Some(2), Some(3)]);
}

#[test]
fn fr_ux_04_conflict_is_resolved_for_its_record_only() {
    let (mut records, mut tags) = (Records::new(), Tags::default());
    let [one, two, _] = three(&mut records);
    let tag = save(&mut records, &mut tags, two);
    records.reply(tag, Err(BackendError::Conflict));
    // A save is not retried against the old revision.
    let retry = records.submit(
        two,
        &mut tags,
        VIEW,
        |value| -> Result<_, Vec<FieldError>> { Ok(value.clone()) },
    );
    assert_eq!(retry.err(), Some(Refusal::Conflict));

    records.dismiss_conflict(two);

    assert!(records.get(two).expect("open").conflict().is_none());
    assert!(records.get(two).expect("open").draft().is_dirty());
    assert!(records.get(one).expect("open").draft().is_dirty());
}

#[test]
fn fr_ux_04_routing() {
    let (mut records, mut tags) = (Records::new(), Tags::default());
    let [one, two, three] = three(&mut records);
    let tags_sent = [one, two, three].map(|id| save(&mut records, &mut tags, id));
    assert_eq!(tags_sent[1].draft, Some(two));

    // The replies arrive in reverse order; each reaches only its own record.
    let outcome = records.reply(tags_sent[1], Ok(()));
    assert_eq!(outcome, Some((two, SaveOutcome::Saved)));
    assert!(!records.get(two).expect("open").draft().is_dirty());
    for other in [one, three] {
        let record = records.get(other).expect("open");
        assert!(record.draft().is_dirty());
        assert!(record.draft().is_saving());
    }
    records.reply(tags_sent[2], Ok(()));
    assert!(records.get(one).expect("open").draft().is_saving());
}

#[test]
fn fr_ux_04_routing_discards_the_reply_of_a_closed_record() {
    let (mut records, mut tags) = (Records::new(), Tags::default());
    let [one, two, three] = three(&mut records);
    let tag = save(&mut records, &mut tags, two);
    assert!(records.close(two));

    assert_eq!(records.reply(tag, Ok(())), None);
    assert_eq!(records.len(), 2);
    assert!([one, three].into_iter().all(|id| {
        records
            .get(id)
            .is_some_and(|record| record.draft().is_dirty())
    }));
}

#[test]
fn fr_ux_04_routing_discards_a_reply_that_is_not_the_one_awaited() {
    let (mut records, mut tags) = (Records::new(), Tags::default());
    let id = open(&mut records, 1);
    edit(&mut records, id, "x");
    let tag = save(&mut records, &mut tags, id);
    let older = RequestTag {
        seq: tag.seq - 1,
        ..tag
    };

    assert_eq!(records.reply(older, Ok(())), None);
    assert!(records.get(id).expect("open").draft().is_saving());
}

#[test]
fn fr_ux_04_epoch() {
    let (mut records, mut tags) = (Records::new(), Tags::default());
    let [one, two, three] = three(&mut records);
    let tag = save(&mut records, &mut tags, two);

    let failed = records.dataset_changed();

    assert_eq!(failed, vec![(two, SaveOutcome::DatasetChanged)]);
    assert_eq!(
        records.get(two).expect("open").outcome(),
        Some(SaveOutcome::DatasetChanged)
    );
    assert_eq!(records.len(), 3);
    for id in [one, two, three] {
        let record = records.get(id).expect("kept");
        assert!(record.draft().is_dirty());
        assert_eq!(record.draft().value(), "typed");
        assert!(record.is_marked());
        assert!(!record.draft().is_saving());
    }
    // The answer of the old dataset changes nothing, and nothing is saved into
    // the new one.
    assert_eq!(records.reply(tag, Ok(())), None);
    assert!(records.get(two).expect("open").draft().is_dirty());
    let again = records.submit(
        two,
        &mut tags,
        VIEW,
        |value| -> Result<_, Vec<FieldError>> { Ok(value.clone()) },
    );
    assert_eq!(again.err(), Some(Refusal::DatasetChanged));
}

#[test]
fn fr_ux_04_the_thirteenth_record_closes_the_oldest_clean_one() {
    let mut records = Records::new();
    let ids: Vec<DraftId> = (0..MAX_OPEN as u8).map(|n| open(&mut records, n)).collect();
    // The oldest is clean; the second is dirty.
    edit(&mut records, ids[1], "typed");

    let opened = records.open("job", job(99), "J-99", Some(1), String::new());

    let opened = opened.expect("a clean record makes room");
    assert_eq!(opened.closed, Some(ids[0]));
    assert_eq!(records.len(), MAX_OPEN);
    assert!(records.get(ids[0]).is_none());
    assert!(records.get(ids[1]).is_some());
}

#[test]
fn fr_ux_04_twelve_dirty_records_refuse_a_thirteenth_and_lose_nothing() {
    let mut records = Records::new();
    for n in 0..MAX_OPEN as u8 {
        let id = open(&mut records, n);
        edit(&mut records, id, "typed");
    }

    let refused = records.open("job", job(99), "J-99", Some(1), String::new());

    assert_eq!(refused.err(), Some(OpenRefusal::Full));
    assert_eq!(records.len(), MAX_OPEN);
    assert!(records.iter().all(|record| record.draft().is_dirty()));
}

#[test]
fn fr_ux_04_opening_an_open_record_shows_it_again() {
    let mut records = Records::new();
    let first = open(&mut records, 7);
    let second = open(&mut records, 7);
    assert_eq!(first, second);
    assert_eq!(records.len(), 1);
}
