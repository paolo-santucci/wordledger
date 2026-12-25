//! The migration views (V36, V67, V68, V69, V77, V99, V107): the source is read
//! before it is mapped, the mapping is checked before it is staged, a staged
//! run is signed off only against the report that is shown, and every line of
//! the report is a catalog text. The scripted mock stands behind the worker.

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::Model;
use super::worker::{Reply, Request, handle};
use crate::features::catalog::harness::{Frame, Screen};
use crate::i18n::po;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

const ITALIAN: &str = include_str!("../../../../../locales/it/LC_MESSAGES/fragments/migration.po");
const ENGLISH: &str = include_str!("../../../../../locales/en/LC_MESSAGES/fragments/migration.po");
const TEMPLATE: &str = include_str!("../../../../../locales/fragments/migration.pot");

const FIRST_HASH: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SECOND_HASH: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn inventory() -> Inventory {
    Inventory {
        files: vec![SourceFileInfo {
            name: "clienti.dat".to_owned(),
            sha256: "ab".repeat(32),
            len: 2048,
            encoding: SourceEncoding::Cp1252,
            rows: 12,
        }],
        unknown_files: vec!["extra.dat".to_owned()],
    }
}

fn mapping(needs_review: u64) -> MappingReport {
    MappingReport {
        tables: vec![
            TableMapping {
                source: "CLIENTI".to_owned(),
                disposition: TableDisposition::Mapped,
                rows: 12,
            },
            TableMapping {
                source: "BLOBS".to_owned(),
                disposition: TableDisposition::PreservedOpaque,
                rows: 3,
            },
            TableMapping {
                source: "MAILCFG".to_owned(),
                disposition: TableDisposition::Excluded(MigrationSkipReason::MailCredential),
                rows: 1,
            },
        ],
        problems: vec![RowProblem {
            row: 4,
            column: "EMAIL".to_owned(),
            code: ErrorCode("REQUIRED".to_owned()),
        }],
        needs_review,
    }
}

fn report(hash: &str, discrepancies: Vec<Discrepancy>) -> ReconciliationReport {
    ReconciliationReport {
        run: MigrationRunId(id(9)),
        report_sha256: hash.to_owned(),
        counts: vec![CountLine {
            table: "CLIENTI".to_owned(),
            source: 12,
            staged: 12,
        }],
        totals: vec![TotalLine {
            currency: "EUR".to_owned(),
            source_minor: 123_450,
            staged_minor: 123_450,
        }],
        discrepancies,
        skipped: vec![SkipLine {
            table: "MAILCFG".to_owned(),
            reason: MigrationSkipReason::MailCredential,
            count: 1,
        }],
        review: vec![ReviewLine {
            table: "FATTURE".to_owned(),
            reason: ReviewReason::MissingRate,
            count: 3,
        }],
    }
}

fn total_differs() -> Discrepancy {
    Discrepancy::Total {
        currency: "EUR".to_owned(),
        source_minor: 123_450,
        staged_minor: 123_449,
    }
}

fn activation() -> ActivationReport {
    ActivationReport {
        activated_at: UtcTimestamp::from_unix_millis(1_800_000_000_000).expect("a time"),
        retained_previous: Some("wordledger-before-import".to_owned()),
        pre_operation: None,
    }
}

/// The window over the module and the scripted mock behind its worker. A
/// staging is held, as a long one is, until the test answers it.
struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
    held: Vec<(RequestTag, Request)>,
}

impl Desk {
    fn new(language: Language) -> Self {
        Self {
            screen: Screen::new(language),
            model: Model::default(),
            backend: MockBackend::new(),
            held: Vec::new(),
        }
    }

    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Migration(tag, request) = command else {
                    panic!("only migration commands");
                };
                if matches!(request, Request::Stage(..)) {
                    self.held.push((tag, request));
                } else {
                    let result = handle(&self.backend, &self.backend, request);
                    self.model.apply(tag, result);
                }
            }
        }
    }

    fn catalog(&self) -> &'static crate::i18n::Catalog {
        crate::i18n::catalog(self.screen.language)
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn type_into(&mut self, label: &str, text: &str) {
        self.sync();
        self.screen.enter(&mut self.model, label, text);
        self.sync();
    }

    /// Whether Tab stops on the control; it never stops on a disabled one.
    fn can_name(&mut self, name: &str) -> bool {
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        (0..160).any(|_| {
            self.screen.frame(&mut self.model, vec![tab.clone()]);
            self.screen.settle(&mut self.model).focused == name
        })
    }

    fn can(&mut self, context: &'static str) -> bool {
        let name = self.screen.tr(context);
        self.can_name(&name)
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    fn asked(&self, method: &str) -> Vec<String> {
        let calls = self.backend.calls().into_iter();
        let calls = calls.filter(|call| call.method == method);
        calls.map(|call| call.arguments).collect()
    }

    fn plural(&self, context: &'static str, n: u64) -> String {
        self.catalog()
            .tr_plural(context, n, &[("n", &n.to_string())])
    }

    /// The source is named, read, and checked.
    fn checked(language: Language, needs_review: u64) -> Self {
        let mut desk = Self::new(language);
        let path = desk.screen.tr("migration.source.path");
        desk.type_into(&path, "/data/to3000/clienti.dat");
        desk.press("migration.source.add");
        desk.backend
            .queue("migration_inventory", Ok::<_, BackendError>(inventory()));
        desk.press("migration.inventory.read");
        desk.backend.queue(
            "migration_dry_run",
            Ok::<_, BackendError>(mapping(needs_review)),
        );
        desk.press("migration.check.run");
        desk
    }

    /// The dataset is staged and its report is shown.
    fn staged(language: Language, hash: &str, discrepancies: Vec<Discrepancy>) -> Self {
        let mut desk = Self::checked(language, 3);
        // The mock answers a run it does not know with NOT_FOUND before it
        // records the call, as the real backend does for an unknown run.
        desk.backend.know(id(9), 1);
        desk.press("migration.stage.run");
        desk.finish_stage(Ok(Reply::Staged(Box::new(report(hash, discrepancies)))));
        desk
    }

    fn finish_stage(&mut self, result: std::result::Result<Reply, Failure>) -> Frame {
        let (tag, _) = self.held.remove(0);
        self.model.apply(tag, result);
        self.sync()
    }

    fn confirm_label(&self) -> String {
        let phrase = self.screen.tr("migration.signoff.phrase");
        self.catalog()
            .tr_args("migration.signoff.confirm", &[("phrase", &phrase)])
    }

    fn confirm(&mut self) {
        let label = self.confirm_label();
        let phrase = self.screen.tr("migration.signoff.phrase");
        self.type_into(&label, &phrase);
    }
}

#[test]
fn fr_mig_02_gui_signoff() {
    for language in [Language::It, Language::En] {
        accept_is_off_until_a_reconciliation_exists(language);
        accept_sends_the_displayed_hash_once(language);
    }
    a_stale_report_shows_the_message_and_reloads_it();
    a_discrepancy_blocks_accept();
    reject_and_abandon_name_the_run_and_leave_the_dataset();
}

fn accept_is_off_until_a_reconciliation_exists(language: Language) {
    let mut desk = Desk::new(language);
    desk.sync();
    assert!(!desk.can("migration.signoff.accept"), "nothing to sign off");
    let mut desk = Desk::checked(language, 0);
    assert!(
        !desk.can("migration.signoff.accept"),
        "a dry run is not a reconciliation"
    );
    assert!(desk.asked("migration_signoff").is_empty());
}

fn accept_sends_the_displayed_hash_once(language: Language) {
    let mut desk = Desk::staged(language, FIRST_HASH, Vec::new());
    let frame = desk.sync();
    assert!(
        frame.shows(FIRST_HASH),
        "the hash is shown: {:?}",
        frame.texts
    );
    assert!(
        !desk.can("migration.signoff.accept"),
        "the typed confirmation comes first"
    );
    desk.confirm();
    assert!(desk.can("migration.signoff.accept"));
    assert!(desk.asked("migration_signoff").is_empty());

    desk.backend
        .queue("migration_signoff", Ok::<_, BackendError>(activation()));
    let frame = desk.press("migration.signoff.accept");
    let sent = desk.asked("migration_signoff");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains(FIRST_HASH), "{sent:?}");
    assert!(sent[0].contains("Accept"), "{sent:?}");
    assert!(sent[0].contains("UserConfirmed"), "{sent:?}");
    assert!(
        desk.shows(&frame, "migration.done.activated"),
        "{:?}",
        frame.texts
    );
    let prior = desk.catalog().tr_args(
        "migration.done.previous",
        &[("name", "wordledger-before-import")],
    );
    assert!(
        frame.shows(&prior),
        "the retained dataset is named: {:?}",
        frame.texts
    );
    assert!(
        !desk.can("migration.signoff.accept"),
        "a decided run is not decided twice"
    );
    assert_eq!(desk.asked("migration_signoff").len(), 1);
}

fn a_stale_report_shows_the_message_and_reloads_it() {
    let mut desk = Desk::staged(Language::En, FIRST_HASH, Vec::new());
    desk.confirm();
    desk.backend.queue(
        "migration_signoff",
        Err::<ActivationReport, _>(BackendError::MigrationReportStale),
    );
    desk.backend.queue(
        "migration_report",
        Ok::<_, BackendError>(report(SECOND_HASH, Vec::new())),
    );
    let frame = desk.press("migration.signoff.accept");
    let message = desk
        .catalog()
        .tr("failure.migration_report_stale")
        .to_owned();
    assert!(frame.shows(&message), "{:?}", frame.texts);
    assert_eq!(
        desk.asked("migration_report").len(),
        1,
        "the report is read again"
    );
    assert!(
        frame.shows(SECOND_HASH),
        "the new report is shown: {:?}",
        frame.texts
    );
    assert!(!frame.shows(FIRST_HASH), "the old report is gone");
    assert!(
        !desk.can("migration.signoff.accept"),
        "the owner confirms the new report again"
    );

    desk.confirm();
    desk.backend
        .queue("migration_signoff", Ok::<_, BackendError>(activation()));
    desk.press("migration.signoff.accept");
    let sent = desk.asked("migration_signoff");
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(sent[1].contains(SECOND_HASH), "{sent:?}");
}

fn a_discrepancy_blocks_accept() {
    let mut desk = Desk::staged(Language::En, FIRST_HASH, vec![total_differs()]);
    desk.confirm();
    let frame = desk.sync();
    let line = desk.catalog().tr_args(
        "migration.discrepancy.total",
        &[
            ("currency", "EUR"),
            ("source", "123450"),
            ("staged", "123449"),
        ],
    );
    assert!(frame.shows(&line), "{:?}", frame.texts);
    assert!(
        !desk.can("migration.signoff.accept"),
        "Accept is blocked while a discrepancy exists"
    );
    assert!(desk.can("migration.signoff.reject"));
}

fn reject_and_abandon_name_the_run_and_leave_the_dataset() {
    let mut desk = Desk::staged(Language::En, FIRST_HASH, vec![total_differs()]);
    desk.backend
        .queue("migration_signoff", Ok::<_, BackendError>(activation()));
    let frame = desk.press("migration.signoff.reject");
    let sent = desk.asked("migration_signoff");
    assert!(
        sent[0].contains("Reject") && sent[0].contains(FIRST_HASH),
        "{sent:?}"
    );
    assert!(
        desk.shows(&frame, "migration.done.rejected"),
        "{:?}",
        frame.texts
    );
    assert!(
        desk.can("migration.inventory.read"),
        "a new migration may start"
    );

    let mut desk = Desk::staged(Language::En, FIRST_HASH, Vec::new());
    desk.backend
        .queue("migration_abandon", Ok::<_, BackendError>(()));
    let frame = desk.press("migration.signoff.abandon");
    assert_eq!(desk.asked("migration_abandon").len(), 1);
    assert!(
        desk.shows(&frame, "migration.done.abandoned"),
        "{:?}",
        frame.texts
    );
}

#[test]
fn fr_mig_02_gui_source_is_read_then_mapped_then_staged_in_order() {
    let mut desk = Desk::new(Language::En);
    desk.sync();
    assert!(!desk.can("migration.inventory.read"), "no file chosen");
    let path = desk.screen.tr("migration.source.path");
    desk.type_into(&path, "/data/to3000/clienti.dat");
    desk.press("migration.source.add");
    assert!(desk.can("migration.inventory.read"));
    assert!(!desk.can("migration.check.run"), "no inventory yet");
    assert!(!desk.can("migration.stage.run"), "no dry run yet");
    assert!(
        desk.asked("migration_inventory").is_empty(),
        "nothing is read before the press"
    );

    desk.backend
        .queue("migration_inventory", Ok::<_, BackendError>(inventory()));
    let frame = desk.press("migration.inventory.read");
    let sent = desk.asked("migration_inventory");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(
        sent[0].contains("Chosen"),
        "a chosen file, never its bytes: {sent:?}"
    );
    assert!(
        frame.shows("clienti.dat") && frame.shows("extra.dat"),
        "{:?}",
        frame.texts
    );
    assert!(desk.can("migration.check.run"));
    assert!(!desk.can("migration.stage.run"), "no dry run yet");

    desk.backend
        .queue("migration_dry_run", Ok::<_, BackendError>(mapping(0)));
    let frame = desk.press("migration.check.run");
    assert!(
        frame.shows("CLIENTI") && frame.shows("EMAIL"),
        "{:?}",
        frame.texts
    );
    assert!(desk.can("migration.stage.run"));
    assert!(
        desk.asked("migration_stage").is_empty(),
        "staging waits for its press"
    );

    let path = desk.screen.tr("migration.source.path");
    desk.type_into(&path, "/data/to3000/fatture.dat");
    desk.press("migration.source.add");
    assert!(
        !desk.can("migration.stage.run"),
        "the checks were of other files"
    );
}

#[test]
fn fr_mig_02_gui_stage_shows_its_stage_and_cancels_once() {
    let mut desk = Desk::checked(Language::En, 0);
    desk.press("migration.stage.run");
    let (_, Request::Stage(stage)) = &desk.held[0] else {
        panic!("the staging is held");
    };
    let (cancel, cells) = (stage.cancel.clone(), stage.stages.clone());
    let first_key = stage.key.clone();
    cells.stage(OperationStage::Migrating);
    let frame = desk.sync();
    assert!(
        desk.shows(&frame, "migration.stage.running"),
        "{:?}",
        frame.texts
    );
    assert!(
        frame.shows(&desk.screen.tr("stage.migrating")),
        "{:?}",
        frame.texts
    );
    assert!(!desk.can("migration.stage.run"), "one staging at a time");

    let frame = desk.press("migration.stage.cancel");
    assert!(cancel.is_cancelled());
    assert!(
        desk.shows(&frame, "migration.stage.cancelling"),
        "{:?}",
        frame.texts
    );
    assert!(
        !desk.can("migration.stage.cancel"),
        "the token is emitted once"
    );
    assert_eq!(desk.held.len(), 1, "the cancel is not a second request");

    let frame = desk.finish_stage(Err(Failure::Backend(BackendError::Cancelled)));
    assert!(
        desk.shows(&frame, "migration.stage.cancelled"),
        "{:?}",
        frame.texts
    );
    desk.press("migration.stage.run");
    let (_, Request::Stage(again)) = &desk.held[0] else {
        panic!("the retry is held");
    };
    assert_eq!(again.key, first_key, "a retry is the same run");
}

#[test]
fn fr_mig_02_gui_a_changed_source_withdraws_the_checks() {
    let mut desk = Desk::checked(Language::En, 0);
    desk.press("migration.stage.run");
    let frame = desk.finish_stage(Err(Failure::Backend(BackendError::MigrationSourceChanged)));
    let message = desk
        .catalog()
        .tr("failure.migration_source_changed")
        .to_owned();
    assert!(frame.shows(&message), "{:?}", frame.texts);
    assert!(!desk.can("migration.stage.run"));
    assert!(!desk.can("migration.check.run"));
    assert!(
        desk.can("migration.inventory.read"),
        "the source is read again"
    );
}

#[test]
fn fr_mig_02_gui_labels() {
    needs_review_has_a_text_label_and_a_name();
    every_report_label_has_both_languages_and_the_same_placeholders();
    the_report_is_shown_in_words_in_both_languages();
}

fn needs_review_has_a_text_label_and_a_name() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::checked(language, 3);
        let frame = desk.sync();
        let text = desk.plural("migration.review.cells", 3);
        assert!(frame.shows(&text), "{language:?}: {:?}", frame.texts);
        assert!(frame.shows("⚠"), "a mark beside the colour");
        let mut clean = Desk::checked(language, 0);
        let frame = clean.sync();
        assert!(
            clean.shows(&frame, "migration.review.none"),
            "{:?}",
            frame.texts
        );
    }
}

fn placeholders(text: &str) -> Vec<String> {
    let mut found: Vec<String> = text
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name.to_owned())
        .collect();
    found.sort();
    found
}

type Shape = Vec<(String, Vec<Vec<String>>)>;

fn shapes(source: &str) -> Shape {
    let entries = po::parse(source).expect("a catalog");
    let mut shapes: Shape = entries
        .into_iter()
        .filter_map(|entry| {
            let forms = entry.translations.iter().map(|form| placeholders(form));
            Some((entry.context?, forms.collect()))
        })
        .collect();
    shapes.sort();
    shapes
}

fn every_report_label_has_both_languages_and_the_same_placeholders() {
    let (italian, english) = (shapes(ITALIAN), shapes(ENGLISH));
    assert!(
        italian.len() > 30,
        "the fragment holds the labels of the views"
    );
    assert_eq!(italian, english, "the same contexts and placeholders");
    let contexts = |shape: &Shape| {
        shape
            .iter()
            .map(|(context, _)| context.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(contexts(&shapes(TEMPLATE)), contexts(&italian));
    for entry in po::parse(ITALIAN).expect("a catalog") {
        assert!(
            entry.translations.iter().all(|form| !form.is_empty()),
            "{:?} has an Italian text",
            entry.context
        );
    }
}

fn the_report_is_shown_in_words_in_both_languages() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::staged(language, FIRST_HASH, vec![total_differs()]);
        let frame = desk.sync();
        for context in ["migration.reconcile.heading", "migration.skipped.heading"] {
            assert!(desk.shows(&frame, context), "{language:?}: {context}");
        }
        let heading = desk.plural("migration.discrepancies.heading", 1);
        assert!(frame.shows(&heading), "{language:?}: {:?}", frame.texts);
        let skipped = desk.catalog().tr_args(
            "migration.skipped.line",
            &[
                ("table", "MAILCFG"),
                (
                    "reason",
                    desk.catalog().tr("migration.skip.mail_credential"),
                ),
                ("count", "1"),
            ],
        );
        assert!(frame.shows(&skipped), "{language:?}: {:?}", frame.texts);
        let doubt = desk.catalog().tr_plural(
            "migration.doubt.line",
            3,
            &[
                ("table", "FATTURE"),
                ("reason", desk.catalog().tr("migration.doubt.missing_rate")),
                ("n", "3"),
            ],
        );
        assert!(frame.shows(&doubt), "{language:?}: {:?}", frame.texts);
        assert!(
            !frame.texts.iter().any(|text| text.contains("migration.")),
            "no catalog context reaches the screen: {:?}",
            frame
                .texts
                .iter()
                .filter(|t| t.contains("migration."))
                .collect::<Vec<_>>()
        );
    }
}
