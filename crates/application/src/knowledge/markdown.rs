//! Markdown into typed blocks (FR-70). The reader never sees raw Markdown or
//! HTML: raw HTML becomes text and a link is only a target to show, never
//! opened. Anything the block set has no place for flows into the nearest
//! block as text.

use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
use wl_backend_api::{ArticleBlock, Inline, Result};

use super::MarkdownParser;

/// The parser the backend composes: CommonMark through `pulldown-cmark`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CmarkParser;

impl MarkdownParser for CmarkParser {
    fn parse(&self, source: &str) -> Result<Vec<ArticleBlock>> {
        Ok(parse_document(source))
    }
}

fn parse_document(source: &str) -> Vec<ArticleBlock> {
    let mut builder = Builder::default();
    let mut events = Parser::new(source).into_offset_iter();
    while let Some((event, range)) = events.next() {
        if matches!(event, Event::Start(Tag::HtmlBlock)) {
            for (inner, _) in events.by_ref() {
                if matches!(inner, Event::End(TagEnd::HtmlBlock)) {
                    break;
                }
            }
            builder.blocks.extend(html_block_as_text(&source[range]));
        } else {
            builder.event(event);
        }
    }
    builder.finish()
}

/// An HTML block read again with its markup escaped, so that its text and the
/// Markdown around it (a link on the same line) stay text and inline blocks.
fn html_block_as_text(block: &str) -> Vec<ArticleBlock> {
    let mut builder = Builder::default();
    for event in Parser::new(&escape_line_starts(block)) {
        builder.event(event);
    }
    builder.finish()
}

fn escape_line_starts(block: &str) -> String {
    let mut escaped = String::with_capacity(block.len() + 8);
    for line in block.split_inclusive('\n') {
        let indent = line.len() - line.trim_start_matches(' ').len();
        escaped.push_str(&line[..indent]);
        if line[indent..].starts_with('<') {
            escaped.push('\\');
        }
        escaped.push_str(&line[indent..]);
    }
    escaped
}

enum Container {
    Strong,
    Emphasis,
    Link(String),
}

struct Open {
    container: Container,
    text: String,
}

#[derive(Default)]
struct Builder {
    blocks: Vec<ArticleBlock>,
    inlines: Vec<Inline>,
    open: Vec<Open>,
    heading: Option<u8>,
    code: Option<String>,
    quote_depth: usize,
    quote: Vec<Inline>,
    list_depth: usize,
    list_ordered: bool,
    items: Vec<Vec<Inline>>,
}

impl Builder {
    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            Event::Html(text) | Event::InlineHtml(text) => self.text(&text),
            Event::Code(text) => self.inlines.push(Inline::Code(text.into_string())),
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => self.text("\n"),
            Event::Rule if self.list_depth == 0 => self.blocks.push(ArticleBlock::Rule),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Heading { level, .. } => self.heading = Some(level_number(level)),
            Tag::CodeBlock(_) => self.code = Some(String::new()),
            Tag::BlockQuote(_) => self.quote_depth += 1,
            Tag::List(first) => {
                self.flush_item();
                if self.list_depth == 0 {
                    self.list_ordered = first.is_some();
                }
                self.list_depth += 1;
            }
            Tag::Item => self.flush_item(),
            Tag::Strong => self.open_container(Container::Strong),
            Tag::Emphasis => self.open_container(Container::Emphasis),
            Tag::Link { dest_url, .. } => {
                self.open_container(Container::Link(dest_url.into_string()));
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.end_paragraph(),
            TagEnd::Heading(_) => self.end_heading(),
            TagEnd::CodeBlock => self.end_code(),
            TagEnd::BlockQuote(_) => {
                self.quote_depth -= 1;
                if self.quote_depth == 0 {
                    let quote = std::mem::take(&mut self.quote);
                    self.blocks.push(ArticleBlock::Quote(quote));
                }
            }
            TagEnd::Item => self.flush_item(),
            TagEnd::List(_) => {
                self.flush_item();
                self.list_depth -= 1;
                if self.list_depth == 0 {
                    let items = std::mem::take(&mut self.items);
                    self.blocks.push(ArticleBlock::List {
                        ordered: self.list_ordered,
                        items,
                    });
                }
            }
            TagEnd::Strong | TagEnd::Emphasis | TagEnd::Link => self.close_container(),
            _ => {}
        }
    }

    fn text(&mut self, text: &str) {
        if let Some(code) = self.code.as_mut() {
            code.push_str(text);
        } else if let Some(open) = self.open.last_mut() {
            open.text.push_str(text);
        } else if let Some(Inline::Text(last)) = self.inlines.last_mut() {
            last.push_str(text);
        } else {
            self.inlines.push(Inline::Text(text.to_owned()));
        }
    }

    fn open_container(&mut self, container: Container) {
        self.open.push(Open {
            container,
            text: String::new(),
        });
    }

    fn close_container(&mut self) {
        let Some(Open { container, text }) = self.open.pop() else {
            return;
        };
        if let Some(parent) = self.open.last_mut() {
            parent.text.push_str(&text);
            return;
        }
        self.inlines.push(match container {
            Container::Strong => Inline::Strong(text),
            Container::Emphasis => Inline::Emphasis(text),
            Container::Link(target) => Inline::Link { text, target },
        });
    }

    fn end_paragraph(&mut self) {
        if self.list_depth > 0 {
            self.flush_item();
        } else if self.quote_depth > 0 {
            if !self.quote.is_empty() {
                self.quote.push(Inline::Text("\n".to_owned()));
            }
            let text = std::mem::take(&mut self.inlines);
            self.quote.extend(text);
        } else {
            let text = std::mem::take(&mut self.inlines);
            self.blocks.push(ArticleBlock::Paragraph(text));
        }
    }

    fn end_heading(&mut self) {
        let Some(level) = self.heading.take() else {
            return;
        };
        let text = inline_text(&std::mem::take(&mut self.inlines));
        self.blocks.push(ArticleBlock::Heading { level, text });
    }

    /// A code block inside a list or a quote is kept as code inside its text.
    fn end_code(&mut self) {
        let Some(text) = self.code.take() else {
            return;
        };
        if self.list_depth > 0 || self.quote_depth > 0 {
            self.inlines
                .push(Inline::Code(text.trim_end_matches('\n').to_owned()));
        } else {
            self.blocks.push(ArticleBlock::Code { text });
        }
    }

    fn flush_item(&mut self) {
        if self.list_depth > 0 && !self.inlines.is_empty() {
            let item = std::mem::take(&mut self.inlines);
            self.items.push(item);
        }
    }

    /// Text that no block closed (an HTML fragment) becomes a paragraph.
    fn finish(mut self) -> Vec<ArticleBlock> {
        if !self.inlines.is_empty() {
            let text = std::mem::take(&mut self.inlines);
            self.blocks.push(ArticleBlock::Paragraph(text));
        }
        self.blocks
    }
}

fn level_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// The text of the blocks in reading order: block texts joined by "\n", inline
/// text concatenated, link targets and markup dropped. Pure; never fails.
pub fn plain_text(blocks: &[ArticleBlock]) -> String {
    let texts: Vec<String> = blocks.iter().filter_map(block_text).collect();
    texts.join("\n")
}

/// `None` for a block that holds no text.
fn block_text(block: &ArticleBlock) -> Option<String> {
    match block {
        ArticleBlock::Heading { text, .. } => Some(text.clone()),
        ArticleBlock::Paragraph(inlines) | ArticleBlock::Quote(inlines) => {
            Some(inline_text(inlines))
        }
        ArticleBlock::List { items, .. } => {
            let items: Vec<String> = items.iter().map(|item| inline_text(item)).collect();
            Some(items.join("\n"))
        }
        ArticleBlock::Code { text } => Some(text.trim_end_matches('\n').to_owned()),
        ArticleBlock::Rule => None,
    }
}

fn inline_text(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text(text)
            | Inline::Strong(text)
            | Inline::Emphasis(text)
            | Inline::Code(text)
            | Inline::Link { text, .. } => text.as_str(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(source: &str) -> Vec<ArticleBlock> {
        CmarkParser.parse(source).unwrap()
    }

    #[test]
    fn fr_other_03_markdown() {
        let blocks = parse("# T\n\n<script>x</script> [l](javascript:alert(1))");
        assert_eq!(
            blocks,
            vec![
                ArticleBlock::Heading {
                    level: 1,
                    text: "T".into()
                },
                ArticleBlock::Paragraph(vec![
                    Inline::Text("<script>x</script> ".into()),
                    Inline::Link {
                        text: "l".into(),
                        target: "javascript:alert(1)".into()
                    },
                ]),
            ]
        );
    }

    #[test]
    fn inline_html_in_a_paragraph_is_text() {
        let blocks = parse("a <b>bold</b> c");
        assert_eq!(
            blocks,
            vec![ArticleBlock::Paragraph(vec![Inline::Text(
                "a <b>bold</b> c".into()
            )])]
        );
    }

    #[test]
    fn a_multi_line_html_block_is_text_not_markup() {
        let blocks = parse("<div>\n<img src=x onerror=y>\n</div>\n");
        let ArticleBlock::Paragraph(text) = &blocks[0] else {
            panic!("expected a paragraph, got {blocks:?}");
        };
        let joined = inline_text(text);
        assert!(joined.contains("<div>") && joined.contains("<img src=x onerror=y>"));
        assert_eq!(blocks.len(), 1);
    }

    #[test]
    fn plain_text_keeps_the_words_in_order_without_targets_or_markup() {
        let blocks = parse(
            "# Alpha *beta*\n\n- gamma\n- **delta**\n\n> epsilon\n\n```\nzeta\n```\n\n---\n\n\
             | eta | theta |\n|-----|-------|\n| iota | kappa |\n\n\
             lambda [mu](https://target.example/nu) `xi`\n",
        );
        let text = super::plain_text(&blocks);
        let words: Vec<&str> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        assert_eq!(
            words.join(" "),
            "Alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu xi"
        );
        assert!(text.starts_with("Alpha beta\ngamma\ndelta\nepsilon\nzeta\n"));
        assert!(!text.contains(['#', '*', '[', '`']), "{text:?}");
        assert_eq!(super::plain_text(&[]), "");
    }

    #[test]
    fn lists_quotes_code_and_rules_become_blocks() {
        let blocks =
            parse("- one\n- two **b**\n\n1. first\n\n> quoted\n\n```\ncode <b>\n```\n\n---\n");
        assert_eq!(
            blocks,
            vec![
                ArticleBlock::List {
                    ordered: false,
                    items: vec![
                        vec![Inline::Text("one".into())],
                        vec![Inline::Text("two ".into()), Inline::Strong("b".into())],
                    ],
                },
                ArticleBlock::List {
                    ordered: true,
                    items: vec![vec![Inline::Text("first".into())]],
                },
                ArticleBlock::Quote(vec![Inline::Text("quoted".into())]),
                ArticleBlock::Code {
                    text: "code <b>\n".into()
                },
                ArticleBlock::Rule,
            ]
        );
    }
}
