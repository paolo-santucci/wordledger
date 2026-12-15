//! Compiler messages and missing glyphs as protocol diagnostics.

use std::collections::BTreeSet;

use typst::diag::{Severity as TypstSeverity, SourceDiagnostic};
use typst::layout::{Frame, FrameItem, PagedDocument};
use typst::{World, WorldExt};
use wl_documents::protocol::{Denial, Diagnostic, FailureClass, MAX_MESSAGE_CHARS, Severity};

use crate::world::{PACKAGE_DENIED, PLUGIN_DENIED, RequestWorld};

/// What Typst says when the world or its own path check refuses a path.
const PATH_REFUSALS: [&str; 2] = ["access denied", "outside of project"];

pub fn failure_class(errors: &[SourceDiagnostic]) -> FailureClass {
    errors
        .iter()
        .find_map(|error| denial(&error.message))
        .map_or(FailureClass::Compile, FailureClass::Denied)
}

fn denial(message: &str) -> Option<Denial> {
    if message.contains(PLUGIN_DENIED) {
        Some(Denial::Plugin)
    } else if message.contains(PACKAGE_DENIED) {
        Some(Denial::Package)
    } else if PATH_REFUSALS.iter().any(|text| message.contains(text)) {
        Some(Denial::Path)
    } else {
        None
    }
}

/// Positions are given only inside the request's own files. Hints and traces
/// are dropped.
pub fn diagnostic(world: &RequestWorld, source: &SourceDiagnostic) -> Diagnostic {
    let severity = match source.severity {
        TypstSeverity::Error => Severity::Error,
        TypstSeverity::Warning => Severity::Warning,
    };
    let mut result = plain(severity, &source.message);
    let Some(id) = source.span.id() else {
        return result;
    };
    result.path = world.request_path(id).cloned();
    let position = world.source(id).ok().and_then(|file| {
        let start = world.range(source.span)?.start;
        file.lines().byte_to_line_column(start)
    });
    if let Some((line, column)) = position {
        result.line = u32::try_from(line + 1).ok();
        result.column = u32::try_from(column + 1).ok();
    }
    result
}

pub fn plain(severity: Severity, message: &str) -> Diagnostic {
    Diagnostic {
        severity,
        path: None,
        line: None,
        column: None,
        message: message.chars().take(MAX_MESSAGE_CHARS).collect(),
        missing_glyph: None,
    }
}

/// One warning per character that no available font can draw.
pub fn missing_glyphs(document: &PagedDocument) -> Vec<Diagnostic> {
    let mut missing = BTreeSet::new();
    for page in &document.pages {
        collect_missing(&page.frame, &mut missing);
    }
    missing
        .into_iter()
        .map(|character| {
            let message = format!("no font has a glyph for U+{:04X}", u32::from(character));
            Diagnostic {
                missing_glyph: Some(character),
                ..plain(Severity::Warning, &message)
            }
        })
        .collect()
}

fn collect_missing(frame: &Frame, missing: &mut BTreeSet<char>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => collect_missing(&group.frame, missing),
            FrameItem::Text(run) => {
                // Glyph 0 is the "not defined" box of a font.
                let undefined = run.glyphs.iter().filter(|glyph| glyph.id == 0);
                for glyph in undefined {
                    let text = run.text.get(glyph.range()).unwrap_or_default();
                    missing.extend(
                        text.chars()
                            .filter(|c| !c.is_whitespace() && !c.is_control()),
                    );
                }
            }
            _ => {}
        }
    }
}
