//! The embedded gettext catalogs. A message is named by its `msgctxt`; the
//! `msgid` is the English source and the fallback of a missing translation.
//! The language is the owner's preference, never the one of the OS locale.

pub mod po;

use std::{collections::HashMap, sync::LazyLock};

use wl_backend_api::Language;

const ITALIAN: &str = include_str!("../../../../locales/it/LC_MESSAGES/wordlegger.po");
const ENGLISH: &str = include_str!("../../../../locales/en/LC_MESSAGES/wordlegger.po");

pub struct Catalog {
    /// The forms of each context: one, or singular and plural.
    messages: HashMap<String, Vec<String>>,
}

pub fn catalog(language: Language) -> &'static Catalog {
    static IT: LazyLock<Catalog> = LazyLock::new(|| Catalog::new(ITALIAN, ENGLISH));
    static EN: LazyLock<Catalog> = LazyLock::new(|| Catalog::new(ENGLISH, ENGLISH));
    match language {
        Language::It => &IT,
        Language::En => &EN,
    }
}

impl Catalog {
    pub fn new(translated: &str, english: &str) -> Self {
        let mut messages = HashMap::new();
        for entry in entries(english) {
            if let Some(context) = entry.context {
                let forms = [Some(entry.id), entry.plural_id];
                messages.insert(context, forms.into_iter().flatten().collect());
            }
        }
        for entry in entries(translated) {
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
    use std::{fs, path::Path};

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
        let catalog = Catalog::new(&italian, &english);
        assert_eq!(catalog.tr("a.kept"), "Kept");
        assert_eq!(catalog.tr("a.empty"), "Empty");
        assert_eq!(catalog.tr("a.unknown"), "a.unknown");
    }

    #[test]
    fn a_malformed_catalog_falls_back_instead_of_panicking() {
        let catalog = Catalog::new("msgid \"", &entry("a.b", "Source", "Source"));
        assert_eq!(catalog.tr("a.b"), "Source");
    }

    #[test]
    fn arguments_replace_named_placeholders_once() {
        let english = entry("a.b", "{from} to {to}", "{from} to {to}");
        let catalog = Catalog::new(&english, &english);
        assert_eq!(
            catalog.tr_args("a.b", &[("to", "{from}"), ("from", "{to}")]),
            "{to} to {from}"
        );
    }

    #[test]
    fn plurals_use_the_first_form_only_for_one() {
        let source = "msgctxt \"a.runs\"\nmsgid \"{n} run\"\nmsgid_plural \"{n} runs\"\nmsgstr[0] \"{n} volta\"\nmsgstr[1] \"{n} volte\"\n";
        let catalog = Catalog::new(source, "");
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

    /// Everything that keeps the two catalogs from being equivalent and complete.
    fn defects(
        italian: &str,
        english: &str,
        template: &str,
        used: &BTreeSet<String>,
    ) -> Vec<String> {
        let mut found = Vec::new();
        let english = entries("en", english, &mut found);
        for (name, source) in [("it", italian), ("pot", template)] {
            let other = entries(name, source, &mut found);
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
        for context in used
            .iter()
            .filter(|context| !english.contains_key(*context))
        {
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
    fn template() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales/wordlegger.pot");
        fs::read_to_string(path).expect("the message template")
    }

    #[test]
    fn the_catalogs_are_equivalent_and_cover_the_code() {
        let mut used = BTreeSet::new();
        contexts_in(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut used,
        );
        assert!(used.len() > 50, "the source scan found only {used:?}");
        assert_eq!(
            defects(ITALIAN, ENGLISH, &template(), &used),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_seeded_defective_catalog_fails() {
        let english = entry("a.one", "One {name}", "One {name}") + &entry("a.two", "Two", "Two");
        let used = BTreeSet::from(["a.one".to_owned(), "a.absent".to_owned()]);
        let italian = entry("a.one", "One {name}", "Uno {nome}") + &entry("a.two", "Two", "");
        assert_eq!(
            defects(&italian, &english, &english, &used),
            [
                "it: a.one: placeholders differ",
                "it: a.two: empty msgstr",
                "used in code but in no catalog: a.absent",
            ]
        );
        let lacking = entry("a.one", "One {name}", "Uno {name}");
        assert_eq!(
            defects(&lacking, &english, &english, &BTreeSet::new()),
            ["it: missing a.two"]
        );
        assert!(!defects("msgid \"", &english, &english, &BTreeSet::new()).is_empty());
    }
}
