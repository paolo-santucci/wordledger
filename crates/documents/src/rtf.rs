//! Assisted recreation of a legacy RTF source as Typst (FR-34).
//!
//! The mapping is deliberately small and never claims to be lossless: what it
//! does not reproduce is listed with its byte offset, and the caller keeps the
//! source bytes. Text reaches Typst only inside string literals, so nothing in
//! the source can become markup or code.

use std::fmt::{self, Write as _};

pub const MAX_RTF_BYTES: usize = 20 * 1024 * 1024;
const MAX_DEPTH: usize = 256;
/// Each list of the report holds at most this many constructs and one notice.
const MAX_LISTED: usize = 1000;
const MAX_WORD_BYTES: usize = 32;
const SIGNATURE: &[u8] = b"{\\rtf";
const HEADER: &str = "// Recreated from a legacy RTF source. Review it before use.\n\
                      #set page(paper: \"a4\")\n\n";
/// Groups whose content is not body text.
const DESTINATIONS: [&str; 17] = [
    "colortbl",
    "filetbl",
    "fonttbl",
    "footer",
    "footerf",
    "footerl",
    "footerr",
    "footnote",
    "header",
    "headerf",
    "headerl",
    "headerr",
    "info",
    "listtable",
    "object",
    "pict",
    "stylesheet",
];
/// Windows-1252 from 0x80 to 0x9F; unassigned bytes are replaced.
const CP1252: [char; 32] = [
    '€', '�', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '�', 'Ž', '�', '�', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '�', 'ž', 'Ÿ',
];

/// A construct of the source, at its byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Construct {
    pub offset: u64,
    pub construct: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtfDraft {
    /// The Typst source.
    pub source: String,
    pub mapped: Vec<Construct>,
    pub unmapped: Vec<Construct>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtfError {
    TooLarge,
    NotRtf,
    TooDeep,
    Truncated,
}

impl fmt::Display for RtfError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooLarge => "the RTF source is too large",
            Self::NotRtf => "not an RTF source",
            Self::TooDeep => "the RTF groups are nested too deeply",
            Self::Truncated => "the RTF source is truncated",
        })
    }
}

impl std::error::Error for RtfError {}

pub fn map_rtf(rtf: &[u8]) -> Result<RtfDraft, RtfError> {
    if rtf.len() > MAX_RTF_BYTES {
        return Err(RtfError::TooLarge);
    }
    if !rtf.starts_with(SIGNATURE) {
        return Err(RtfError::NotRtf);
    }
    let mut lexer = Lexer { bytes: rtf, at: 0 };
    let mut mapper = Mapper::default();
    while let Some((offset, token)) = lexer.next_token()? {
        match token {
            Token::Open => mapper.open()?,
            Token::Close => {
                if mapper.close() {
                    return Ok(mapper.finish());
                }
            }
            token => mapper.content(offset, token),
        }
    }
    Err(RtfError::Truncated)
}

enum Token<'a> {
    Open,
    Close,
    Word(&'a str, Option<i32>),
    Symbol(u8),
    Hex(u8),
    Binary,
    Byte(u8),
}

struct Lexer<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// The next token and where it starts. Line ends carry no meaning.
    fn next_token(&mut self) -> Result<Option<(usize, Token<'a>)>, RtfError> {
        while matches!(self.peek(), Some(b'\r' | b'\n')) {
            self.at += 1;
        }
        let offset = self.at;
        let Some(byte) = self.peek() else {
            return Ok(None);
        };
        self.at += 1;
        let token = match byte {
            b'{' => Token::Open,
            b'}' => Token::Close,
            b'\\' => self.control()?,
            byte => Token::Byte(byte),
        };
        Ok(Some((offset, token)))
    }

    /// What follows a backslash.
    fn control(&mut self) -> Result<Token<'a>, RtfError> {
        let first = self.peek().ok_or(RtfError::Truncated)?;
        if first.is_ascii_alphabetic() {
            return self.word();
        }
        self.at += 1;
        if first != b'\'' {
            return Ok(Token::Symbol(first));
        }
        let digits = self.bytes.get(self.at..self.at + 2);
        let digits = digits.ok_or(RtfError::Truncated)?;
        let value = std::str::from_utf8(digits)
            .ok()
            .and_then(|text| u8::from_str_radix(text, 16).ok());
        Ok(match value {
            Some(value) => {
                self.at += 2;
                Token::Hex(value)
            }
            None => Token::Symbol(first),
        })
    }

    fn take_while(&mut self, matches: fn(&u8) -> bool) -> &'a str {
        let bytes = self.bytes;
        let rest = &bytes[self.at..];
        let len = rest.iter().position(|byte| !matches(byte));
        let len = len.unwrap_or(rest.len());
        self.at += len;
        // Callers accept ASCII bytes only.
        std::str::from_utf8(&rest[..len]).unwrap_or_default()
    }

    fn word(&mut self) -> Result<Token<'a>, RtfError> {
        let name = self.take_while(u8::is_ascii_alphabetic);
        let name = &name[..name.len().min(MAX_WORD_BYTES)];
        let negative = self.peek() == Some(b'-');
        if negative {
            self.at += 1;
        }
        let digits = self.take_while(u8::is_ascii_digit);
        let value = (!digits.is_empty()).then(|| {
            let magnitude = digits.parse::<i32>().unwrap_or(i32::MAX);
            if negative { -magnitude } else { magnitude }
        });
        if self.peek() == Some(b' ') {
            self.at += 1;
        }
        if name != "bin" {
            return Ok(Token::Word(name, value));
        }
        let len = usize::try_from(value.unwrap_or(0)).unwrap_or(0);
        if len > self.bytes.len() - self.at {
            return Err(RtfError::Truncated);
        }
        self.at += len;
        Ok(Token::Binary)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Align {
    #[default]
    Start,
    Left,
    Center,
    Right,
    Justify,
}

/// What a group inherits and restores.
#[derive(Debug, Clone, Copy)]
struct Group {
    style: Style,
    align: Align,
    skipped: bool,
    /// How many characters follow a \u for readers without Unicode.
    fallback: u32,
}

impl Default for Group {
    fn default() -> Self {
        Self {
            style: Style::default(),
            align: Align::default(),
            skipped: false,
            fallback: 1,
        }
    }
}

#[derive(Default)]
struct Mapper {
    current: Group,
    outer: Vec<Group>,
    source: String,
    paragraph: String,
    paragraph_align: Align,
    run: String,
    run_style: Style,
    mapped: Vec<Construct>,
    unmapped: Vec<Construct>,
    /// Set after \*: the next word names a destination to leave out.
    optional_destination: bool,
    fallback_left: u32,
    high_surrogate: Option<u32>,
    foreign_code_page: bool,
}

impl Mapper {
    fn open(&mut self) -> Result<(), RtfError> {
        if self.outer.len() >= MAX_DEPTH {
            return Err(RtfError::TooDeep);
        }
        self.outer.push(self.current);
        self.fallback_left = 0;
        Ok(())
    }

    /// Returns whether the document group itself was closed.
    fn close(&mut self) -> bool {
        self.fallback_left = 0;
        self.optional_destination = false;
        match self.outer.pop() {
            Some(group) => self.current = group,
            None => return true,
        }
        self.outer.is_empty()
    }

    fn content(&mut self, offset: usize, token: Token) {
        if self.current.skipped {
            return;
        }
        if self.fallback_left > 0 {
            self.fallback_left -= 1;
            return;
        }
        match token {
            Token::Word(name, _) if self.optional_destination => {
                self.skip(offset, format!("\\*\\{name}"));
            }
            Token::Word(name, value) => self.word(offset, name, value),
            Token::Symbol(symbol) => self.symbol(offset, symbol),
            Token::Hex(byte) => self.encoded(offset, byte),
            Token::Byte(byte) if byte.is_ascii() => self.ascii(byte),
            Token::Byte(byte) => self.encoded(offset, byte),
            Token::Binary => list(&mut self.unmapped, offset, "\\bin".to_owned()),
            Token::Open | Token::Close => {}
        }
    }

    fn skip(&mut self, offset: usize, construct: String) {
        self.optional_destination = false;
        self.current.skipped = true;
        list(&mut self.unmapped, offset, construct);
    }

    fn word(&mut self, offset: usize, name: &str, value: Option<i32>) {
        if DESTINATIONS.contains(&name) {
            return self.skip(offset, format!("\\{name}"));
        }
        match name {
            "rtf" | "ansi" => {}
            "uc" => self.current.fallback = value.and_then(|v| v.try_into().ok()).unwrap_or(1),
            "ansicpg" if value == Some(1252) => {}
            "ansicpg" | "mac" | "pc" | "pca" => {
                self.foreign_code_page = true;
                let number = value.map(|value| value.to_string()).unwrap_or_default();
                list(&mut self.unmapped, offset, format!("\\{name}{number}"));
            }
            _ => {
                let report = if self.apply(name, value) {
                    &mut self.mapped
                } else {
                    &mut self.unmapped
                };
                list(report, offset, format!("\\{name}"));
            }
        }
    }

    /// Reproduces a supported control word; `false` for any other.
    fn apply(&mut self, name: &str, value: Option<i32>) -> bool {
        let on = value != Some(0);
        match name {
            "b" => self.current.style.bold = on,
            "i" => self.current.style.italic = on,
            "ul" => self.current.style.underline = on,
            "ulnone" => self.current.style.underline = false,
            "plain" => self.current.style = Style::default(),
            "pard" => self.current.align = Align::Start,
            "ql" => self.current.align = Align::Left,
            "qc" => self.current.align = Align::Center,
            "qr" => self.current.align = Align::Right,
            "qj" => self.current.align = Align::Justify,
            "par" => self.end_paragraph(),
            "line" => self.inline("#linebreak()"),
            "tab" => self.inline("#h(2em)"),
            "u" => self.unicode(value.unwrap_or(0)),
            "emdash" => self.text('—'),
            "endash" => self.text('–'),
            "lquote" => self.text('‘'),
            "rquote" => self.text('’'),
            "ldblquote" => self.text('“'),
            "rdblquote" => self.text('”'),
            "bullet" => self.text('•'),
            _ => return false,
        }
        true
    }

    fn symbol(&mut self, offset: usize, symbol: u8) {
        match symbol {
            b'\\' | b'{' | b'}' => self.text(char::from(symbol)),
            b'~' => self.text('\u{a0}'),
            b'-' => self.text('\u{ad}'),
            b'_' => self.text('\u{2011}'),
            b'\r' | b'\n' => self.end_paragraph(),
            b'*' => self.optional_destination = true,
            _ => {
                let symbol = char::from(symbol).escape_default();
                list(&mut self.unmapped, offset, format!("\\{symbol}"));
            }
        }
    }

    fn ascii(&mut self, byte: u8) {
        match byte {
            b'\t' => self.inline("#h(2em)"),
            byte if byte.is_ascii_control() => {}
            byte => self.text(char::from(byte)),
        }
    }

    /// A byte of the document's code page, of which only 1252 is known.
    fn encoded(&mut self, offset: usize, byte: u8) {
        let character = match byte {
            0x00..=0x7F => return self.ascii(byte),
            _ if self.foreign_code_page => {
                list(&mut self.unmapped, offset, format!("\\'{byte:02x}"));
                char::REPLACEMENT_CHARACTER
            }
            0x80..=0x9F => CP1252[usize::from(byte - 0x80)],
            _ => char::from(byte),
        };
        self.text(character);
    }

    /// \uN is a signed UTF-16 code unit.
    fn unicode(&mut self, value: i32) {
        self.fallback_left = self.current.fallback;
        let unit = if value < 0 {
            value.saturating_add(0x1_0000)
        } else {
            value
        };
        let unit = u32::try_from(unit).unwrap_or(0xFFFD);
        let high = self.high_surrogate.take();
        let scalar = match (high, unit) {
            (_, 0xD800..=0xDBFF) => {
                self.high_surrogate = Some(unit);
                return;
            }
            (Some(high), 0xDC00..=0xDFFF) => 0x1_0000 + ((high - 0xD800) << 10) + (unit - 0xDC00),
            _ => unit,
        };
        self.text(char::from_u32(scalar).unwrap_or(char::REPLACEMENT_CHARACTER));
    }

    fn text(&mut self, character: char) {
        if self.run_style != self.current.style {
            self.end_run();
            self.run_style = self.current.style;
        }
        self.paragraph_align = self.current.align;
        self.run.push(character);
    }

    fn inline(&mut self, code: &str) {
        self.end_run();
        self.paragraph_align = self.current.align;
        self.paragraph.push_str(code);
    }

    fn end_run(&mut self) {
        if self.run.is_empty() {
            return;
        }
        let mut wrapped = literal(&self.run);
        self.run.clear();
        let Style {
            bold,
            italic,
            underline,
        } = self.run_style;
        for (applies, function) in [(underline, "underline"), (italic, "emph"), (bold, "strong")] {
            if applies {
                wrapped = format!("#{function}[{wrapped}]");
            }
        }
        self.paragraph.push_str(&wrapped);
    }

    fn end_paragraph(&mut self) {
        self.end_run();
        if self.paragraph.is_empty() {
            self.source.push_str("#v(1.2em)\n\n");
            return;
        }
        let body = std::mem::take(&mut self.paragraph);
        let open = match self.paragraph_align {
            Align::Start => None,
            Align::Left => Some("#align(left)["),
            Align::Center => Some("#align(center)["),
            Align::Right => Some("#align(right)["),
            Align::Justify => Some("#par(justify: true)["),
        };
        match open {
            Some(open) => {
                self.source.push_str(open);
                self.source.push_str(&body);
                self.source.push(']');
            }
            None => self.source.push_str(&body),
        }
        self.source.push_str("\n\n");
    }

    fn finish(mut self) -> RtfDraft {
        self.end_run();
        if !self.paragraph.is_empty() {
            self.end_paragraph();
        }
        RtfDraft {
            source: format!("{HEADER}{}", self.source),
            mapped: self.mapped,
            unmapped: self.unmapped,
        }
    }
}

fn list(report: &mut Vec<Construct>, offset: usize, construct: String) {
    let construct = match report.len() {
        0..MAX_LISTED => construct,
        MAX_LISTED => "further constructs are not listed".to_owned(),
        _ => return,
    };
    report.push(Construct {
        offset: offset as u64,
        construct,
    });
}

/// `text` as a Typst string expression.
fn literal(text: &str) -> String {
    let mut literal = String::from("#\"");
    for character in text.chars() {
        match character {
            '\\' | '"' => literal.extend(['\\', character]),
            character if character.is_control() => {
                // Writing to a String does not fail.
                let _ = write!(literal, "\\u{{{:x}}}", u32::from(character));
            }
            character => literal.push(character),
        }
    }
    literal.push('"');
    literal
}
