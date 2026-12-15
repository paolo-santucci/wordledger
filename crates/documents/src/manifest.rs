//! The strict `template.json` of a template package and the typed values of
//! its parameters (SP-spec M5 5.4).

use std::cmp::Ordering;
use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::VirtualPath;
use crate::package::PackageError;

pub const FORMAT: u32 = 1;
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;
pub const MAX_PARAMETERS: usize = 50;
pub const MAX_TEXT_CHARS: u32 = 500;
const MAX_CHOICES: usize = 50;
const MAX_NAME_CHARS: usize = 200;
const MAX_DECIMAL_BYTES: usize = 32;
const DOC_TYPES: [&str; 9] = [
    "price_list",
    "quotation",
    "project_confirmation",
    "job_confirmation",
    "invoice",
    "credit_note",
    "payment_summary",
    "refund_summary",
    "account_statement",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    It,
    En,
}

/// A text in both supported languages.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Localized {
    pub it: String,
    pub en: String,
}

/// A validated `template.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub code: String,
    pub doc_type: String,
    pub schema_major: u32,
    pub languages: Vec<Language>,
    pub name: Localized,
    pub description: Option<Localized>,
    pub main: VirtualPath,
    pub paper: String,
    pub parameters: Vec<Parameter>,
    pub licence: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub key: String,
    pub label: Localized,
    pub default: Value,
    pub kind: ParameterKind,
}

/// The type of a parameter with its bounds, which are inclusive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParameterKind {
    Colour,
    /// Canonical decimal text.
    Decimal {
        min: Option<String>,
        max: Option<String>,
    },
    Integer {
        min: Option<i64>,
        max: Option<i64>,
    },
    Boolean,
    Choice {
        choices: Vec<String>,
    },
    Text {
        max_chars: u32,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    format: u32,
    code: String,
    doc_type: String,
    schema: RawSchema,
    languages: Vec<Language>,
    name: Localized,
    description: Option<Localized>,
    main: VirtualPath,
    paper: String,
    parameters: Vec<RawParameter>,
    licence: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSchema {
    #[serde(rename = "type")]
    doc_type: String,
    major: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawParameter {
    key: String,
    #[serde(rename = "type")]
    kind: String,
    label: Localized,
    default: Value,
    min: Option<Value>,
    max: Option<Value>,
    choices: Option<Vec<String>>,
    max_chars: Option<u32>,
}

fn ensure(holds: bool, reason: &'static str) -> Result<(), PackageError> {
    holds.then_some(()).ok_or(PackageError::Invalid(reason))
}

impl Manifest {
    pub fn parse(template_json: &[u8]) -> Result<Self, PackageError> {
        ensure(
            template_json.len() <= MAX_MANIFEST_BYTES,
            "template.json is too large",
        )?;
        let raw: RawManifest = serde_json::from_slice(template_json)
            .map_err(|_| PackageError::Invalid("template.json does not match the manifest"))?;
        raw.check_identity()?;
        let parameters = parameters(raw.parameters)?;
        Ok(Self {
            code: raw.code,
            doc_type: raw.doc_type,
            schema_major: raw.schema.major,
            languages: raw.languages,
            name: raw.name,
            description: raw.description,
            main: raw.main,
            paper: raw.paper,
            parameters,
            licence: raw.licence,
        })
    }

    /// The content of `params.json`: the defaults, replaced by the members of
    /// `overrides` once each is declared and valid.
    pub fn resolve_params(
        &self,
        overrides: Option<&[u8]>,
    ) -> Result<Map<String, Value>, PackageError> {
        let mut values: Map<String, Value> = self
            .parameters
            .iter()
            .map(|parameter| (parameter.key.clone(), parameter.default.clone()))
            .collect();
        let Some(bytes) = overrides else {
            return Ok(values);
        };
        let overrides: Map<String, Value> = serde_json::from_slice(bytes)
            .map_err(|_| PackageError::Invalid("parameters are not a JSON object"))?;
        for (key, value) in overrides {
            let parameter = self.parameters.iter().find(|item| item.key == key);
            ensure(
                parameter.is_some_and(|parameter| parameter.kind.accepts(&value)),
                "a parameter value is undeclared or out of range",
            )?;
            values.insert(key, value);
        }
        Ok(values)
    }
}

impl RawManifest {
    fn check_identity(&self) -> Result<(), PackageError> {
        ensure(self.format == FORMAT, "unsupported manifest format")?;
        ensure(is_identifier(&self.code, b'-'), "invalid template code")?;
        ensure(
            DOC_TYPES.contains(&self.doc_type.as_str()),
            "unknown document type",
        )?;
        ensure(
            self.schema.doc_type == self.doc_type && self.schema.major >= 1,
            "schema does not match the document type",
        )?;
        let distinct: HashSet<_> = self.languages.iter().collect();
        ensure(
            !distinct.is_empty() && distinct.len() == self.languages.len(),
            "languages must be listed once each",
        )?;
        check_localized(&self.name)?;
        if let Some(description) = &self.description {
            check_localized(description)?;
        }
        ensure(
            self.main.as_str().ends_with(".typ"),
            "main is not a Typst source",
        )?;
        ensure(is_identifier(&self.paper, b'-'), "invalid paper name")?;
        ensure(is_short_text(&self.licence), "invalid licence")
    }
}

fn parameters(raw: Vec<RawParameter>) -> Result<Vec<Parameter>, PackageError> {
    ensure(raw.len() <= MAX_PARAMETERS, "too many parameters")?;
    let mut keys = HashSet::new();
    raw.into_iter()
        .map(|raw| {
            ensure(is_identifier(&raw.key, b'_'), "invalid parameter key")?;
            ensure(keys.insert(raw.key.clone()), "duplicate parameter key")?;
            check_localized(&raw.label)?;
            let kind = raw.parameter_kind()?;
            ensure(
                kind.accepts(&raw.default),
                "a default does not satisfy its parameter",
            )?;
            Ok(Parameter {
                key: raw.key,
                label: raw.label,
                default: raw.default,
                kind,
            })
        })
        .collect()
}

impl RawParameter {
    fn parameter_kind(&self) -> Result<ParameterKind, PackageError> {
        let bounded = matches!(self.kind.as_str(), "decimal" | "integer");
        ensure(
            (bounded || (self.min.is_none() && self.max.is_none()))
                && (self.kind == "choice") == self.choices.is_some()
                && (self.kind == "text" || self.max_chars.is_none()),
            "a parameter member does not belong to its type",
        )?;
        Ok(match self.kind.as_str() {
            "colour" => ParameterKind::Colour,
            "boolean" => ParameterKind::Boolean,
            "decimal" => self.decimal_kind()?,
            "integer" => self.integer_kind()?,
            "choice" => self.choice_kind()?,
            "text" => self.text_kind()?,
            _ => return Err(PackageError::Invalid("unknown parameter type")),
        })
    }

    fn decimal_kind(&self) -> Result<ParameterKind, PackageError> {
        let bound = |value: &Option<Value>| match value {
            None => Ok(None),
            Some(value) => value
                .as_str()
                .filter(|text| is_canonical_decimal(text))
                .map(|text| Some(text.to_owned()))
                .ok_or(PackageError::Invalid("a bound is not a canonical decimal")),
        };
        let (min, max) = (bound(&self.min)?, bound(&self.max)?);
        if let (Some(min), Some(max)) = (&min, &max) {
            ensure(compare_decimals(min, max).is_le(), "bounds are reversed")?;
        }
        Ok(ParameterKind::Decimal { min, max })
    }

    fn integer_kind(&self) -> Result<ParameterKind, PackageError> {
        let bound = |value: &Option<Value>| match value {
            None => Ok(None),
            Some(value) => value
                .as_i64()
                .map(Some)
                .ok_or(PackageError::Invalid("a bound is not an integer")),
        };
        let (min, max) = (bound(&self.min)?, bound(&self.max)?);
        if let (Some(min), Some(max)) = (min, max) {
            ensure(min <= max, "bounds are reversed")?;
        }
        Ok(ParameterKind::Integer { min, max })
    }

    fn choice_kind(&self) -> Result<ParameterKind, PackageError> {
        let choices = self.choices.clone().unwrap_or_default();
        let distinct: HashSet<_> = choices.iter().collect();
        ensure(
            (1..=MAX_CHOICES).contains(&choices.len())
                && distinct.len() == choices.len()
                && choices.iter().all(|choice| is_short_text(choice)),
            "invalid choices",
        )?;
        Ok(ParameterKind::Choice { choices })
    }

    fn text_kind(&self) -> Result<ParameterKind, PackageError> {
        let max_chars = self.max_chars.unwrap_or(MAX_TEXT_CHARS);
        ensure(max_chars <= MAX_TEXT_CHARS, "text parameter is too long")?;
        Ok(ParameterKind::Text { max_chars })
    }
}

impl ParameterKind {
    /// Whether `value` has the type of the parameter and lies within it.
    pub fn accepts(&self, value: &Value) -> bool {
        match self {
            Self::Colour => value.as_str().is_some_and(is_colour),
            Self::Boolean => value.is_boolean(),
            Self::Decimal { min, max } => value.as_str().is_some_and(|text| {
                is_canonical_decimal(text)
                    && min
                        .as_ref()
                        .is_none_or(|min| compare_decimals(min, text).is_le())
                    && max
                        .as_ref()
                        .is_none_or(|max| compare_decimals(text, max).is_le())
            }),
            Self::Integer { min, max } => value.as_i64().is_some_and(|number| {
                min.is_none_or(|min| min <= number) && max.is_none_or(|max| number <= max)
            }),
            Self::Choice { choices } => value
                .as_str()
                .is_some_and(|text| choices.iter().any(|choice| choice == text)),
            Self::Text { max_chars } => value
                .as_str()
                .is_some_and(|text| text.chars().count() <= *max_chars as usize),
        }
    }
}

fn check_localized(text: &Localized) -> Result<(), PackageError> {
    ensure(
        is_short_text(&text.it) && is_short_text(&text.en),
        "an Italian or English text is empty or too long",
    )
}

fn is_short_text(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= MAX_NAME_CHARS
}

/// 1 to 64 lowercase letters, digits and `separator`.
fn is_identifier(text: &str, separator: u8) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == separator)
}

fn is_colour(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// No leading zero, no trailing fraction zero and no negative zero.
fn is_canonical_decimal(text: &str) -> bool {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    text.len() <= MAX_DECIMAL_BYTES
        && digits(whole)
        && (whole == "0" || !whole.starts_with('0'))
        && fraction.is_none_or(|part| digits(part) && !part.ends_with('0'))
        && text != "-0"
}

/// The order of two canonical decimals, without converting them.
fn compare_decimals(left: &str, right: &str) -> Ordering {
    fn magnitude(text: &str) -> (usize, &str, &str) {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        (whole.len(), whole, fraction)
    }
    match (left.strip_prefix('-'), right.strip_prefix('-')) {
        (None, None) => magnitude(left).cmp(&magnitude(right)),
        (Some(left), Some(right)) => magnitude(right).cmp(&magnitude(left)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
    }
}
