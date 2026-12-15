//! Highlight spans of Typst source for the editor (FR-23).

use typst_syntax::{LinkedNode, SyntaxNode, parse};

pub const MAX_HIGHLIGHT_BYTES: usize = 1024 * 1024;
/// The deepest syntax tree that is highlighted. Highlighting a node looks at
/// its ancestors, and no real template comes near this.
const MAX_DEPTH: usize = 256;
/// The most places at which the source could open a level of nesting. The
/// Typst parser recurses without a limit of its own.
const MAX_NESTING_POINTS: usize = 64 * 1024;
/// Keywords that nest an expression without any punctuation.
const NESTING_WORDS: [&str; 7] = ["and", "context", "in", "include", "not", "or", "return"];
const BASE_STACK: usize = 2 * 1024 * 1024;
/// More than one level of the parser needs, also without optimisation.
const STACK_PER_POINT: usize = 4 * 1024;

/// A highlighted byte range, on character boundaries. Spans may nest; a later
/// span lies inside or after an earlier one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    /// The Typst highlighting class, such as `comment` or `key`.
    pub tag: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HighlightError {
    TooLarge,
    /// The source nests, or could nest, too deeply to be analysed safely.
    TooComplex,
}

impl std::fmt::Display for HighlightError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::TooLarge => "source is too large to highlight",
            Self::TooComplex => "source is too deeply nested to highlight",
        })
    }
}

impl std::error::Error for HighlightError {}

pub fn highlight(text: &str) -> Result<Vec<Span>, HighlightError> {
    if text.len() > MAX_HIGHLIGHT_BYTES {
        return Err(HighlightError::TooLarge);
    }
    let points = nesting_points(text);
    if points > MAX_NESTING_POINTS {
        return Err(HighlightError::TooComplex);
    }
    // A stack of its own, sized for the worst this source can ask for: an
    // overflow would abort the whole process.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(BASE_STACK + points * STACK_PER_POINT)
            .spawn_scoped(scope, || spans_of(text))
            .ok()
            .and_then(|worker| worker.join().ok())
            .unwrap_or(Err(HighlightError::TooComplex))
    })
}

/// An upper bound of the nesting depth: punctuation, symbols and the keywords
/// that nest on their own.
fn nesting_points(text: &str) -> usize {
    let symbols = text
        .chars()
        .filter(|c| !c.is_alphanumeric() && !c.is_whitespace())
        .count();
    let words = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| NESTING_WORDS.contains(word))
        .count();
    symbols + words
}

fn spans_of(text: &str) -> Result<Vec<Span>, HighlightError> {
    let tree = parse(text);
    if is_deeper_than(&tree, MAX_DEPTH) {
        return Err(HighlightError::TooComplex);
    }
    let mut spans = Vec::new();
    collect(&LinkedNode::new(&tree), &mut spans);
    Ok(spans)
}

fn is_deeper_than(root: &SyntaxNode, limit: usize) -> bool {
    let mut pending = vec![(root, 1)];
    while let Some((node, depth)) = pending.pop() {
        if depth > limit {
            return true;
        }
        pending.extend(node.children().map(|child| (child, depth + 1)));
    }
    false
}

fn collect(node: &LinkedNode, spans: &mut Vec<Span>) {
    let range = node.range();
    if let Some(tag) = typst_syntax::highlight(node)
        && !range.is_empty()
    {
        let class = tag.css_class();
        spans.push(Span {
            // The size limit keeps every offset within `u32`.
            start: range.start as u32,
            end: range.end as u32,
            tag: class.strip_prefix("typ-").unwrap_or(class),
        });
    }
    for child in node.children() {
        collect(&child, spans);
    }
}
