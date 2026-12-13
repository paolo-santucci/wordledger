//! The subset of the gettext `.po` format the catalogs use: comments,
//! `msgctxt`, `msgid`, `msgid_plural`, `msgstr`, `msgstr[n]`, multi-line
//! strings and C escapes. Anything else is an error.

use std::collections::HashSet;

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub context: Option<String>,
    pub id: String,
    pub plural_id: Option<String>,
    /// One `msgstr`, or `msgstr[0]`, `msgstr[1]`, ... of a plural.
    pub translations: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub reason: &'static str,
}

/// The entry being read.
#[derive(Default)]
struct Draft {
    start: usize,
    context: Option<String>,
    id: Option<String>,
    plural_id: Option<String>,
    translations: Vec<String>,
}

/// The string a continuation line extends.
#[derive(Clone, Copy)]
enum Field {
    Context,
    Id,
    PluralId,
    Translation,
}

#[derive(Default)]
struct Reader {
    entries: Vec<Entry>,
    seen: HashSet<(Option<String>, String)>,
    draft: Draft,
    field: Option<Field>,
}

pub fn parse(source: &str) -> Result<Vec<Entry>, ParseError> {
    let mut reader = Reader::default();
    for (index, line) in source.lines().enumerate() {
        reader.line(index + 1, line.trim())?;
    }
    reader.finish_entry()?;
    Ok(reader.entries)
}

impl Reader {
    fn line(&mut self, number: usize, line: &str) -> Result<(), ParseError> {
        let at = |reason| ParseError {
            line: number,
            reason,
        };
        if line.is_empty() || line.starts_with('#') {
            self.field = None;
            return Ok(());
        }
        if line.starts_with('"') {
            let text = quoted(line).map_err(at)?;
            let target = self.field.and_then(|field| self.draft.string(field));
            target
                .ok_or(at("a string without a keyword"))?
                .push_str(&text);
            return Ok(());
        }
        let (keyword, rest) = line
            .split_once(char::is_whitespace)
            .ok_or(at("a keyword without a string"))?;
        let text = quoted(rest.trim_start()).map_err(at)?;
        if matches!(keyword, "msgctxt" | "msgid") && !self.draft.translations.is_empty() {
            self.finish_entry()?;
        }
        if self.draft.start == 0 {
            self.draft.start = number;
        }
        self.field = Some(self.draft.set(keyword, text).map_err(at)?);
        Ok(())
    }

    fn finish_entry(&mut self) -> Result<(), ParseError> {
        let draft = std::mem::take(&mut self.draft);
        self.field = None;
        if draft.start == 0 {
            return Ok(());
        }
        let at = |reason| ParseError {
            line: draft.start,
            reason,
        };
        let id = draft.id.ok_or(at("an entry without msgid"))?;
        if draft.translations.is_empty() {
            return Err(at("an entry without msgstr"));
        }
        // A context names one message; without one the msgid does.
        let key = match &draft.context {
            Some(context) => (Some(context.clone()), String::new()),
            None => (None, id.clone()),
        };
        if !self.seen.insert(key) {
            return Err(at("a repeated entry"));
        }
        self.entries.push(Entry {
            context: draft.context,
            id,
            plural_id: draft.plural_id,
            translations: draft.translations,
        });
        Ok(())
    }
}

impl Draft {
    /// Stores the string of a keyword, refusing one that is out of order.
    fn set(&mut self, keyword: &str, text: String) -> Result<Field, &'static str> {
        let untranslated = self.translations.is_empty();
        let field = match keyword {
            "msgctxt" if self.context.is_none() && self.id.is_none() => {
                self.context = Some(text);
                Field::Context
            }
            "msgid" if self.id.is_none() => {
                self.id = Some(text);
                Field::Id
            }
            "msgid_plural" if self.id.is_some() && self.plural_id.is_none() && untranslated => {
                self.plural_id = Some(text);
                Field::PluralId
            }
            "msgstr" if self.id.is_some() && self.plural_id.is_none() && untranslated => {
                self.translations.push(text);
                Field::Translation
            }
            _ if self.plural_id.is_some()
                && keyword == format!("msgstr[{}]", self.translations.len()) =>
            {
                self.translations.push(text);
                Field::Translation
            }
            _ => return Err("an unknown or misplaced keyword"),
        };
        Ok(field)
    }

    fn string(&mut self, field: Field) -> Option<&mut String> {
        match field {
            Field::Context => self.context.as_mut(),
            Field::Id => self.id.as_mut(),
            Field::PluralId => self.plural_id.as_mut(),
            Field::Translation => self.translations.last_mut(),
        }
    }
}

/// The content of one quoted string that ends the line.
fn quoted(text: &str) -> Result<String, &'static str> {
    let mut characters = text.strip_prefix('"').ok_or("expected a string")?.chars();
    let mut content = String::new();
    while let Some(character) = characters.next() {
        match character {
            '"' if characters.as_str().is_empty() => return Ok(content),
            '"' => return Err("text after a string"),
            '\\' => content.push(match characters.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('"') => '"',
                Some('\\') => '\\',
                _ => return Err("an unsupported escape"),
            }),
            other => content.push(other),
        }
    }
    Err("an unterminated string")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(source: &str) -> Entry {
        let mut entries = parse(source).expect("a well-formed catalog");
        assert_eq!(entries.len(), 1, "{entries:?}");
        entries.remove(0)
    }

    #[test]
    fn reads_context_comments_and_the_header() {
        let source = "# note\nmsgid \"\"\nmsgstr \"\"\n\"Language: it\\n\"\n\n#: ref\nmsgctxt \"a.b\"\nmsgid \"Retry\"\nmsgstr \"Riprova\"\n";
        let entries = parse(source).expect("a well-formed catalog");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].context, None);
        assert_eq!(entries[0].translations, ["Language: it\n"]);
        assert_eq!(entries[1].context.as_deref(), Some("a.b"));
        assert_eq!(entries[1].id, "Retry");
        assert_eq!(entries[1].translations, ["Riprova"]);
    }

    #[test]
    fn reads_plural_forms() {
        let entry = only(
            "msgctxt \"a.runs\"\nmsgid \"{n} run\"\nmsgid_plural \"{n} runs\"\nmsgstr[0] \"{n} volta\"\nmsgstr[1] \"{n} volte\"\n",
        );
        assert_eq!(entry.plural_id.as_deref(), Some("{n} runs"));
        assert_eq!(entry.translations, ["{n} volta", "{n} volte"]);
    }

    #[test]
    fn joins_multi_line_strings_and_resolves_escapes() {
        let entry =
            only("msgid \"\"\n\"first \"\n\"second\"\nmsgstr \"a\\nb\\t\\\"c\\\"\\\\d\"\n\"e\"\n");
        assert_eq!(entry.id, "first second");
        assert_eq!(entry.translations, ["a\nb\t\"c\"\\de"]);
    }

    #[test]
    fn malformed_input_is_an_error_with_its_line() {
        for (source, line) in [
            ("msgid \"open\nmsgstr \"x\"\n", 1),
            ("msgid \"a\"\nmsgstr \"bad \\q\"\n", 2),
            ("msgid \"a\"\nmsgstr \"trailing\\\"\n", 2),
            ("msgid \"a\"\nmsgstr \"x\" y\n", 2),
            ("msgid \"a\" \"b\"\nmsgstr \"x\"\n", 1),
            ("\"orphan\"\n", 1),
            ("msgstr \"x\"\n", 1),
            ("msgid \"a\"\n", 1),
            ("msgctxt \"a.b\"\n", 1),
            ("msgid \"a\"\nmsgstr[1] \"x\"\n", 2),
            ("msgid \"a\"\nmsgid_plural \"b\"\nmsgstr \"x\"\n", 3),
            ("msgid \"a\"\nmsgstr \"x\"\nmsgstr \"y\"\n", 3),
            ("domain \"a\"\n", 1),
            ("msgid a\nmsgstr \"x\"\n", 1),
        ] {
            let error = parse(source).expect_err(source);
            assert_eq!(error.line, line, "{source:?}: {}", error.reason);
        }
    }

    #[test]
    fn a_repeated_context_is_an_error() {
        let entry = "msgctxt \"a.b\"\nmsgid \"a\"\nmsgstr \"x\"\n\n";
        assert!(parse(&entry.repeat(2)).is_err());
    }
}
