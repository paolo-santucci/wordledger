//! The embedded gettext catalogs. A message is named by its `msgctxt`; the
//! `msgid` is the English source and the fallback of a missing translation.
//! The shared catalog and the feature fragments form one text domain.
//! The language is the owner's preference, never the one of the OS locale.

pub mod po;

use std::{collections::HashMap, sync::LazyLock};

use wl_backend_api::Language;

/// Registers the catalogs: the shared one, then one line per feature fragment.
/// Each path is a plain literal at the call site (the Flatpak staging reads
/// them), so adding a fragment is one more line here and nothing else.
macro_rules! fragments {
    (
        shared: ($shared_it:expr, $shared_en:expr $(,)?),
        $($name:literal => ($it:expr, $en:expr $(,)?),)+
    ) => {
        /// The features that own a fragment, so that each edits only its own files.
        const FRAGMENTS: [&str; [$($name),+].len()] = [$($name),+];
        /// The shared catalog, then the fragment of each of [`FRAGMENTS`] in order.
        const ITALIAN: [&str; 1 + FRAGMENTS.len()] = [$shared_it, $($it),+];
        const ENGLISH: [&str; 1 + FRAGMENTS.len()] = [$shared_en, $($en),+];
    };
}

fragments! {
    shared: (
        include_str!("../../../../locales/it/LC_MESSAGES/wordlegger.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/wordlegger.po"),
    ),
    "shell" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/shell.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/shell.po"),
    ),
    "clients" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/clients.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/clients.po"),
    ),
    "catalog" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/catalog.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/catalog.po"),
    ),
    "prices" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/prices.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/prices.po"),
    ),
    "projects" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/projects.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/projects.po"),
    ),
    "jobs" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/jobs.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/jobs.po"),
    ),
    "quotes" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/quotes.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/quotes.po"),
    ),
    "settings" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/settings.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/settings.po"),
    ),
    "invoices" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/invoices.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/invoices.po"),
    ),
    "credit_notes" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/credit_notes.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/credit_notes.po"),
    ),
    "payments" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/payments.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/payments.po"),
    ),
    "refunds" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/refunds.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/refunds.po"),
    ),
    "batch" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/batch.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/batch.po"),
    ),
    "accounts" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/accounts.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/accounts.po"),
    ),
    "rates" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/rates.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/rates.po"),
    ),
    "files" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/files.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/files.po"),
    ),
    "templates" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/templates.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/templates.po"),
    ),
    "documents" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/documents.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/documents.po"),
    ),
    "proposals" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/proposals.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/proposals.po"),
    ),
    "dashboard" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/dashboard.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/dashboard.po"),
    ),
    "search" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/search.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/search.po"),
    ),
    "calendar" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/calendar.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/calendar.po"),
    ),
    "time" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/time.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/time.po"),
    ),
    "knowledge" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/knowledge.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/knowledge.po"),
    ),
    "transfer" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/transfer.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/transfer.po"),
    ),
    "migration" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/migration.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/migration.po"),
    ),
    "help" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/help.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/help.po"),
    ),
    "grid" => (
        include_str!("../../../../locales/it/LC_MESSAGES/fragments/grid.po"),
        include_str!("../../../../locales/en/LC_MESSAGES/fragments/grid.po"),
    ),
}

pub struct Catalog {
    /// The forms of each context: one, or singular and plural.
    messages: HashMap<String, Vec<String>>,
}

pub fn catalog(language: Language) -> &'static Catalog {
    static IT: LazyLock<Catalog> = LazyLock::new(|| Catalog::new(&ITALIAN, &ENGLISH));
    static EN: LazyLock<Catalog> = LazyLock::new(|| Catalog::new(&ENGLISH, &ENGLISH));
    match language {
        Language::It => &IT,
        Language::En => &EN,
    }
}

impl Catalog {
    pub fn new(translated: &[&str], english: &[&str]) -> Self {
        let mut messages = HashMap::new();
        for entry in english.iter().copied().flat_map(entries) {
            if let Some(context) = entry.context {
                let forms = [Some(entry.id), entry.plural_id];
                messages.insert(context, forms.into_iter().flatten().collect());
            }
        }
        for entry in translated.iter().copied().flat_map(entries) {
            if let Some(context) = entry.context
                && !entry.translations.iter().any(String::is_empty)
            {
                messages.insert(context, entry.translations);
            }
        }
        Self { messages }
    }

    /// An unknown context is shown as it is, so that it gets noticed.
    pub fn tr<'a>(&'a self, context: &'a str) -> &'a str {
        self.form(context, 0)
    }

    /// Replaces each `{name}` of the message with its argument.
    pub fn tr_args(&self, context: &str, args: &[(&str, &str)]) -> String {
        fill(self.tr(context), args)
    }

    /// Italian and English both use the singular for exactly one.
    pub fn tr_plural(&self, context: &str, n: u64, args: &[(&str, &str)]) -> String {
        fill(self.form(context, usize::from(n != 1)), args)
    }

    fn form<'a>(&'a self, context: &'a str, index: usize) -> &'a str {
        let forms = self.messages.get(context);
        forms
            .and_then(|forms| forms.get(index).or_else(|| forms.first()))
            .map_or(context, String::as_str)
    }
}

/// A catalog that cannot be read counts as empty; the parity test rejects it.
fn entries(source: &str) -> Vec<po::Entry> {
    po::parse(source).unwrap_or_else(|error| {
        eprintln!("Catalog line {}: {}", error.line, error.reason);
        Vec::new()
    })
}

/// One pass, so that braces inside an argument are left alone.
fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut text = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let (before, placeholder) = rest.split_at(open);
        text.push_str(before);
        let argument = args.iter().find_map(|(name, value)| {
            let tail = placeholder[1..].strip_prefix(name)?.strip_prefix('}')?;
            Some((value, tail))
        });
        match argument {
            Some((value, tail)) => {
                text.push_str(value);
                rest = tail;
            }
            None => {
                text.push('{');
                rest = &placeholder[1..];
            }
        }
    }
    text.push_str(rest);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    fn entry(context: &str, id: &str, translation: &str) -> String {
        format!("msgctxt \"{context}\"\nmsgid \"{id}\"\nmsgstr \"{translation}\"\n\n")
    }

    #[test]
    fn italian_is_the_default_language() {
        assert_eq!(catalog(Language::default()).tr("action.retry"), "Riprova");
        assert_eq!(catalog(Language::En).tr("action.retry"), "Retry");
    }

    #[test]
    fn a_missing_translation_falls_back_to_the_english_source() {
        let english = entry("a.kept", "Kept", "Kept") + &entry("a.empty", "Empty", "Empty");
        let italian = entry("a.empty", "Empty", "");
        let catalog = Catalog::new(&[&italian], &[&english]);
        assert_eq!(catalog.tr("a.kept"), "Kept");
        assert_eq!(catalog.tr("a.empty"), "Empty");
        assert_eq!(catalog.tr("a.unknown"), "a.unknown");
    }

    #[test]
    fn a_malformed_catalog_falls_back_instead_of_panicking() {
        let catalog = Catalog::new(&["msgid \""], &[&entry("a.b", "Source", "Source")]);
        assert_eq!(catalog.tr("a.b"), "Source");
    }

    #[test]
    fn arguments_replace_named_placeholders_once() {
        let english = entry("a.b", "{from} to {to}", "{from} to {to}");
        let catalog = Catalog::new(&[&english], &[&english]);
        assert_eq!(
            catalog.tr_args("a.b", &[("to", "{from}"), ("from", "{to}")]),
            "{to} to {from}"
        );
    }

    #[test]
    fn plurals_use_the_first_form_only_for_one() {
        let source = "msgctxt \"a.runs\"\nmsgid \"{n} run\"\nmsgid_plural \"{n} runs\"\nmsgstr[0] \"{n} volta\"\nmsgstr[1] \"{n} volte\"\n";
        let catalog = Catalog::new(&[source], &[]);
        let text = |n: u64| catalog.tr_plural("a.runs", n, &[("n", &n.to_string())]);
        assert_eq!(
            [text(0), text(1), text(2)],
            ["0 volte", "1 volta", "2 volte"]
        );
    }

    fn placeholders(text: &str) -> BTreeSet<&str> {
        text.split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}'))
            .map(|(name, _)| name)
            .collect()
    }

    fn entries(name: &str, source: &str, found: &mut Vec<String>) -> BTreeMap<String, po::Entry> {
        let parsed = po::parse(source).unwrap_or_else(|error| {
            found.push(format!("{name}:{}: {}", error.line, error.reason));
            Vec::new()
        });
        let mut entries = BTreeMap::new();
        for entry in parsed {
            match entry.context.clone() {
                Some(context) => {
                    entries.insert(context, entry);
                }
                None if entry.id.is_empty() => {}
                None => found.push(format!("{name}: no msgctxt for {:?}", entry.id)),
            }
        }
        entries
    }

    fn translation_defects(name: &str, context: &str, entry: &po::Entry) -> Vec<String> {
        let mut found = Vec::new();
        let forms = if entry.plural_id.is_some() { 2 } else { 1 };
        if entry.translations.len() != forms {
            found.push(format!("{name}: {context}: wrong number of msgstr"));
        }
        let expected = placeholders(&entry.id);
        let plural = entry.plural_id.as_deref();
        if plural.is_some_and(|plural| placeholders(plural) != expected) {
            found.push(format!("{name}: {context}: plural placeholders differ"));
        }
        for translation in &entry.translations {
            if translation.is_empty() {
                found.push(format!("{name}: {context}: empty msgstr"));
            } else if placeholders(translation) != expected {
                found.push(format!("{name}: {context}: placeholders differ"));
            }
        }
        found
    }

    /// The three files of one feature.
    #[derive(Clone, Copy)]
    struct Set<'a> {
        italian: &'a str,
        english: &'a str,
        template: &'a str,
    }

    /// What keeps one set from being equivalent and complete.
    fn set_defects(set: Set, found: &mut Vec<String>) -> BTreeSet<String> {
        let english = entries("en", set.english, found);
        for (name, source) in [("it", set.italian), ("pot", set.template)] {
            let other = entries(name, source, found);
            for context in english
                .keys()
                .filter(|context| !other.contains_key(*context))
            {
                found.push(format!("{name}: missing {context}"));
            }
            for (context, entry) in &other {
                match english.get(context) {
                    None => found.push(format!("en: missing {context}")),
                    Some(source)
                        if (&source.id, &source.plural_id) != (&entry.id, &entry.plural_id) =>
                    {
                        found.push(format!("{name}: {context}: msgid differs"));
                    }
                    Some(_) => {}
                }
                if name == "it" {
                    found.extend(translation_defects(name, context, entry));
                }
            }
        }
        for (context, entry) in &english {
            found.extend(translation_defects("en", context, entry));
        }
        english.into_keys().collect()
    }

    /// Everything that keeps the catalogs from being equivalent and complete.
    fn defects(sets: &[Set], used: &BTreeSet<String>) -> Vec<String> {
        let mut found = Vec::new();
        let mut known = BTreeSet::new();
        for set in sets {
            for context in set_defects(*set, &mut found) {
                if !known.insert(context.clone()) {
                    found.push(format!("in more than one fragment: {context}"));
                }
            }
        }
        for context in used.difference(&known) {
            found.push(format!("used in code but in no catalog: {context}"));
        }
        found
    }

    /// Dotted lower-case names, the only shape a context has.
    fn is_context(text: &str) -> bool {
        text.contains('.')
            && text.split('.').all(|part| {
                part.starts_with(|first: char| first.is_ascii_lowercase())
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            })
    }

    /// Every context written in production code, however it reaches `tr`.
    fn contexts_in(directory: &Path, found: &mut BTreeSet<String>) {
        for item in fs::read_dir(directory).expect("a source directory") {
            let path = item.expect("a source entry").path();
            if path.is_dir() {
                contexts_in(&path, found);
                continue;
            }
            if path.to_string_lossy().ends_with("_tests.rs") {
                continue;
            }
            let source = fs::read_to_string(&path).expect("a source file");
            let production = source.split("#[cfg(test)]").next().unwrap_or_default();
            let literals = production.split('"').filter(|text| is_context(text));
            found.extend(literals.map(str::to_owned));
        }
    }

    /// Read at run time: the package stages only what the build compiles in.
    fn template(name: &str) -> String {
        let path = locales().join(name);
        fs::read_to_string(path).expect("a message template")
    }

    fn locales() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales")
    }

    fn file_stems(directory: &str) -> BTreeSet<String> {
        fs::read_dir(locales().join(directory))
            .expect("a fragment directory")
            .map(|item| item.expect("a fragment").path())
            .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
            .collect()
    }

    /// The `.pot` stems of `directory` that are not in `registered`.
    fn unregistered_templates(directory: &Path, registered: &[&str]) -> Vec<String> {
        let mut found = Vec::new();
        for item in fs::read_dir(directory).expect("a template directory") {
            let path = item.expect("a template").path();
            let stem = path.file_stem().and_then(|stem| stem.to_str());
            let is_template = path.extension().is_some_and(|ext| ext == "pot");
            match stem {
                Some(stem) if is_template && !registered.contains(&stem) => {
                    found.push(stem.to_owned());
                }
                _ => {}
            }
        }
        found.sort();
        found
    }

    #[test]
    fn fr_i18n_02_fragments_registered() {
        let on_disk = locales().join("fragments");
        assert_eq!(
            unregistered_templates(&on_disk, &FRAGMENTS),
            Vec::<String>::new()
        );
        assert_eq!(file_stems("fragments").len(), FRAGMENTS.len());

        let scratch = std::env::temp_dir().join(format!("wl-i18n-02-{}", std::process::id()));
        fs::create_dir_all(&scratch).expect("a scratch directory");
        fs::write(scratch.join("shell.pot"), "").expect("a registered template");
        fs::write(scratch.join("stray_feature.pot"), "").expect("an extra template");
        let found = unregistered_templates(&scratch, &FRAGMENTS);
        fs::remove_dir_all(&scratch).expect("scratch cleanup");
        assert_eq!(found, ["stray_feature"]);
    }

    #[test]
    fn fr_other_06_registered() {
        use crate::shell::Route;
        const NEW: [&str; 7] = [
            "dashboard",
            "search",
            "calendar",
            "time",
            "knowledge",
            "transfer",
            "help",
        ];
        for name in NEW {
            assert!(FRAGMENTS.contains(&name), "{name} is not registered");
        }
        let routes = [
            Route::Dashboard,
            Route::Search,
            Route::Calendar,
            Route::Time,
            Route::Knowledge,
            Route::Transfer,
        ];
        for route in routes {
            for language in [Language::It, Language::En] {
                let title = catalog(language).tr(route.title());
                assert_ne!(
                    title,
                    route.title(),
                    "{route:?} has no title in {language:?}"
                );
            }
        }
    }

    #[test]
    fn every_fragment_on_disk_is_loaded() {
        let loaded: BTreeSet<String> = FRAGMENTS.iter().map(|name| (*name).to_owned()).collect();
        for directory in [
            "it/LC_MESSAGES/fragments",
            "en/LC_MESSAGES/fragments",
            "fragments",
        ] {
            assert_eq!(file_stems(directory), loaded, "{directory}");
        }
        assert_eq!(
            (ITALIAN.len(), ENGLISH.len()),
            (1 + FRAGMENTS.len(), 1 + FRAGMENTS.len())
        );
    }

    #[test]
    fn the_catalogs_are_equivalent_and_cover_the_code() {
        let mut used = BTreeSet::new();
        contexts_in(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut used,
        );
        assert!(used.len() > 50, "the source scan found only {used:?}");
        let mut templates = vec![template("wordlegger.pot")];
        templates.extend(
            FRAGMENTS
                .iter()
                .map(|name| template(&format!("fragments/{name}.pot"))),
        );
        let sets: Vec<Set> = ITALIAN
            .iter()
            .zip(&ENGLISH)
            .zip(&templates)
            .map(|((italian, english), template)| Set {
                italian,
                english,
                template,
            })
            .collect();
        assert_eq!(defects(&sets, &used), Vec::<String>::new());
    }

    fn set<'a>(italian: &'a str, english: &'a str) -> Set<'a> {
        Set {
            italian,
            english,
            template: english,
        }
    }

    #[test]
    fn fragments_are_merged_into_one_catalog() {
        let first = entry("a.one", "One", "Uno");
        let second = entry("b.two", "Two", "Due");
        let catalog = Catalog::new(&[&first, &second], &[]);
        assert_eq!((catalog.tr("a.one"), catalog.tr("b.two")), ("Uno", "Due"));
    }

    #[test]
    fn a_message_in_two_fragments_fails() {
        let one = entry("a.one", "One", "One");
        assert_eq!(
            defects(&[set(&one, &one), set(&one, &one)], &BTreeSet::new()),
            ["in more than one fragment: a.one"]
        );
    }

    #[test]
    fn a_seeded_defective_catalog_fails() {
        let english = entry("a.one", "One {name}", "One {name}") + &entry("a.two", "Two", "Two");
        let used = BTreeSet::from(["a.one".to_owned(), "a.absent".to_owned()]);
        let italian = entry("a.one", "One {name}", "Uno {nome}") + &entry("a.two", "Two", "");
        assert_eq!(
            defects(&[set(&italian, &english)], &used),
            [
                "it: a.one: placeholders differ",
                "it: a.two: empty msgstr",
                "used in code but in no catalog: a.absent",
            ]
        );
        let lacking = entry("a.one", "One {name}", "Uno {name}");
        let none = BTreeSet::new();
        assert_eq!(
            defects(&[set(&lacking, &english)], &none),
            ["it: missing a.two"]
        );
        assert_eq!(
            defects(&[set(&english, &lacking)], &none),
            ["en: missing a.two"]
        );
        assert!(!defects(&[set("msgid \"", &english)], &none).is_empty());
    }
}
