//! The route-to-topic table, F1 and the guided creation flows (FR-85, FR-86;
//! test rows `fr_other_06_*`). The flows are compared with the direct forms:
//! the same module ends in the same state and sends the same requests.

use eframe::egui;
use wl_backend_api::{FieldId, Language, mock::MockBackend};

use super::flows::{Flow, Step};
use super::{Help, topics, view};
use crate::acceptance_tests::{LANGUAGES, Window};
use crate::features::clients::model::Intent as ClientIntent;
use crate::features::clients::worker::{Request as ClientRequest, handle};
use crate::features::quotes::model::Intent as QuoteIntent;
use crate::features::{Context, Feature};
use crate::i18n::catalog;
use crate::layout_tests::Size;
use crate::shell::keys::{self, Binding};
use crate::shell::{Route, Shell};
use crate::worker::Command;

#[test]
fn fr_other_06_help_topics() {
    for route in Route::ALL {
        let topic = topics::topic(route)
            .unwrap_or_else(|| panic!("{route:?} has no help topic in the route table"));
        assert_eq!(topic.route, route);
        for language in [Language::It, Language::En] {
            let texts = catalog(language);
            for context in [topic.title, topic.body] {
                assert_ne!(
                    texts.tr(context),
                    context,
                    "{route:?}: {context} is missing in {language:?}"
                );
            }
        }
    }
}

#[test]
fn fr_other_06_help_topics_are_distinct_and_all_used() {
    let mut bodies: Vec<_> = topics::bodies().collect();
    let all = bodies.len();
    bodies.sort_unstable();
    bodies.dedup();
    assert_eq!(bodies.len(), all, "two routes share one help text");
    assert_eq!(all, Route::ALL.len());
}

#[test]
fn fr_other_06_f1_opens_the_jobs_topic() {
    for language in LANGUAGES {
        let mut window = Window::open(language, 1.0, Size::Min);
        window.go(Route::Jobs);
        assert!(!window.app.help.is_open());
        window.key(egui::Key::F1, egui::Modifiers::NONE);
        assert!(window.app.help.is_open(), "{language:?}");
        let topic = topics::topic(Route::Jobs).expect("the jobs topic");
        let body = catalog(language).tr(topic.body);
        assert!(
            window.texts().iter().any(|text| text == body),
            "{language:?}: the jobs text is not shown"
        );
        window.key(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(!window.app.help.is_open(), "Escape closes the help");
    }
}

/// What a module shows and sends once a form is open.
#[derive(Debug, PartialEq)]
struct Observed {
    route: Route,
    client_form: bool,
    contact_form: bool,
    service_form: bool,
    quote_form: bool,
    job_form: bool,
    invoice_form: bool,
    sent: Vec<String>,
}

struct Rig {
    shell: Shell,
    commands: Vec<Command>,
    backend: MockBackend,
}

impl Rig {
    fn new() -> Self {
        Self {
            shell: Shell::default(),
            commands: Vec::new(),
            backend: MockBackend::new(),
        }
    }

    fn context(&mut self) -> (&mut crate::features::Features, Context<'_>) {
        let cx = Context::new(Language::En, &mut self.shell.tags, &mut self.commands);
        (&mut self.shell.features, cx)
    }

    /// Answers the queued client requests from the mock backend.
    fn pump_clients(&mut self) {
        loop {
            let queued = std::mem::take(&mut self.commands);
            let mut asked = false;
            for command in queued {
                if let Command::Clients(tag, request) = command {
                    asked = true;
                    let reply = handle(&self.backend, request);
                    let (features, mut cx) = self.context();
                    features.clients.apply(tag, reply);
                    features.clients.load(&mut cx);
                }
            }
            if !asked {
                return;
            }
        }
    }

    /// A client whose record is open, as after saving the new-client form.
    fn open_a_client(&mut self) {
        self.shell.routes.go(Route::Clients);
        let (features, mut cx) = self.context();
        features.clients.act(
            ClientIntent::NewClient(wl_backend_api::PartyKind::Client),
            &mut cx,
        );
        let editor = features.clients.editor.as_mut().expect("the client form");
        *editor.draft.value_mut().text_mut(FieldId::ClientName) = "Aster".to_owned();
        features.clients.save(&mut cx);
        self.pump_clients();
        assert!(self.shell.features.clients.client().is_some());
    }

    /// Saves the form of the current module as it stands and records what
    /// was sent.
    fn save_current(&mut self) -> Vec<String> {
        self.commands.clear();
        let route = self.shell.routes.current();
        let (features, mut cx) = self.context();
        if let Some(feature) = features.get(route) {
            feature.save(&mut cx);
        }
        self.commands.iter().map(label).collect()
    }

    fn observe(&mut self) -> Observed {
        let sent = self.save_current();
        let features = &self.shell.features;
        let contact = features.clients.editor.as_ref().map(|editor| editor.target);
        Observed {
            route: self.shell.routes.current(),
            client_form: contact.is_some_and(|target| {
                matches!(target, crate::features::clients::model::Target::NewClient)
            }),
            contact_form: contact.is_some_and(|target| {
                matches!(
                    target,
                    crate::features::clients::model::Target::NewContact { .. }
                )
            }),
            service_form: features.catalog.edit.open.is_some()
                && features.catalog.tab == crate::features::catalog::model::Tab::Services,
            quote_form: features.quotes.edit.open.is_some(),
            job_form: features.jobs.active_form().is_some(),
            invoice_form: features.invoices.editor.is_some(),
            sent,
        }
    }

    /// The form a user reaches by the module's own button.
    fn direct(&mut self, flow: Flow) {
        use crate::features::{catalog, clients, invoices, jobs, quotes};
        let route = match flow {
            Flow::Client | Flow::Contact => Route::Clients,
            Flow::Service => Route::Catalog,
            Flow::Quote => Route::Quotes,
            Flow::Job => Route::Jobs,
            Flow::Invoice => Route::Invoices,
        };
        self.shell.routes.go(route);
        let (features, mut cx) = self.context();
        match flow {
            Flow::Client => features.clients.act(
                clients::model::Intent::NewClient(wl_backend_api::PartyKind::Client),
                &mut cx,
            ),
            Flow::Contact => features
                .clients
                .act(clients::model::Intent::NewContact, &mut cx),
            Flow::Service => {
                features.catalog.act(
                    catalog::model::Intent::Tab(catalog::model::Tab::Services),
                    &mut cx,
                );
                features.catalog.act(catalog::model::Intent::New, &mut cx);
            }
            Flow::Quote => features.quotes.act(quotes::model::Intent::New, &mut cx),
            Flow::Job => features.jobs.act(jobs::model::Intent::New, &mut cx),
            Flow::Invoice => features.invoices.act(invoices::model::Intent::New, &mut cx),
        }
    }

    /// The flow, entered as the window does it, frame after frame.
    fn guided(&mut self, flow: Flow) -> Help {
        let mut help = Help::default();
        help.start(flow);
        help.enter(&mut self.shell, Language::En, &mut self.commands);
        help
    }
}

fn label(command: &Command) -> String {
    match command {
        Command::Clients(_, ClientRequest::Create(_)) => "clients:create".to_owned(),
        Command::Clients(_, ClientRequest::CreateContact(_)) => "clients:create_contact".to_owned(),
        Command::Clients(..) => "clients:read".to_owned(),
        Command::Catalog(_, request) => format!("catalog:{request:?}"),
        Command::Quotes(_, request) => format!("quotes:{request:?}"),
        Command::Jobs(_, request) => format!("jobs:{request:?}"),
        Command::Invoices(_, request) => format!("invoices:{request:?}"),
        _ => "other".to_owned(),
    }
}

#[test]
fn fr_other_06_guided() {
    for flow in Flow::ALL {
        let mut direct = Rig::new();
        let mut guided = Rig::new();
        if flow == Flow::Contact {
            direct.open_a_client();
            guided.open_a_client();
            guided.shell.routes.go(Route::Home);
        }
        direct.direct(flow);
        let mut help = guided.guided(flow);
        if flow == Flow::Contact {
            // The first step waits for a client; the second opens the form.
            assert!(help.advance(&mut guided.shell), "{flow:?}");
            help.enter(&mut guided.shell, Language::En, &mut guided.commands);
        }
        let wanted = direct.observe();
        let found = guided.observe();
        assert_eq!(found, wanted, "{flow:?} differs from its direct form");
        let opened = [
            found.client_form,
            found.contact_form,
            found.service_form,
            found.quote_form,
            found.job_form,
            found.invoice_form,
        ];
        assert_eq!(
            opened.iter().filter(|open| **open).count(),
            1,
            "{flow:?}: {found:?}"
        );
    }
}

#[test]
fn fr_other_06_guided_contact_waits_for_a_client() {
    let mut rig = Rig::new();
    let mut help = rig.guided(Flow::Contact);
    assert_eq!(rig.shell.routes.current(), Route::Clients);
    assert_eq!(help.step(), Some(Step::ChooseClient));
    assert!(!help.advance(&mut rig.shell), "no client is open yet");
    assert!(rig.shell.features.clients.editor.is_none());
}

#[test]
fn fr_other_06_every_flow_is_listed_with_texts() {
    assert_eq!(Flow::ALL.len(), 6);
    for flow in Flow::ALL {
        assert!(!flow.steps().is_empty());
        for language in [Language::It, Language::En] {
            let texts = catalog(language);
            assert_ne!(texts.tr(flow.label()), flow.label(), "{flow:?}");
            for step in flow.steps() {
                assert_ne!(texts.tr(step.label()), step.label(), "{step:?}");
            }
        }
    }
}

#[test]
fn fr_other_06_guided_invalid_input_stays_on_the_form() {
    // The quote form refuses an empty save with its own message; the flow adds none.
    let mut rig = Rig::new();
    let _help = rig.guided(Flow::Quote);
    rig.commands.clear();
    let (features, mut cx) = rig.context();
    features.quotes.act(
        QuoteIntent::Editor(crate::features::catalog::editing::EditIntent::Save),
        &mut cx,
    );
    assert!(rig.shell.features.quotes.edit.open.is_some());
}

/// The texts of the V93 shortcuts list drawn from `bindings`.
fn listed(bindings: &[Binding], language: Language) -> Vec<String> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            view::shortcuts(ui, bindings, catalog(language));
        });
    });
    let tree = output.platform_output.accesskit_update.expect("a tree");
    tree.nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::Label)
        .filter_map(|(_, node)| node.value().map(str::to_owned))
        .collect()
}

#[test]
fn fr_25_the_shortcuts_list_is_one_row_for_each_binding() {
    for language in LANGUAGES {
        // The heading, then the keys and the action of each row.
        assert_eq!(listed(&keys::REGISTRY, language).len(), 1 + 2 * 11);
    }
}

#[test]
fn fr_25_a_new_binding_is_listed_with_no_other_edit() {
    let mut bindings = keys::REGISTRY.to_vec();
    bindings.push(Binding {
        keys_text: "help.title",
        action_text: "help.close",
        ..keys::REGISTRY[0]
    });
    let shown = listed(&bindings, Language::En);
    assert_eq!(shown.len(), 1 + 2 * 12);
    let added = catalog(Language::En).tr("help.close");
    assert!(shown.iter().any(|text| text == added), "{shown:?}");
}

#[test]
fn fr_25_the_help_dialog_fits_the_minimum_window() {
    for language in LANGUAGES {
        let mut window = Window::open(language, 1.0, Size::Min);
        window.go(Route::Jobs);
        window.key(egui::Key::F1, egui::Modifiers::NONE);
        let close = window.tr("help.close");
        assert_eq!(window.focused(), close, "{language:?}");
        let id = window.ctx.memory(|memory| memory.focused()).expect("Close");
        let shown = window.ctx.read_response(id).expect("Close is drawn");
        assert!(
            shown.rect.bottom() <= 640.0,
            "{language:?}: {:?}",
            shown.rect
        );
    }
}
