//! The built-in templates, compiled by the real worker process.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use wl_documents::VirtualPath;
use wl_documents::client::RenderClient;
use wl_documents::framing::sha256_hex;
use wl_documents::manifest::Manifest;
use wl_documents::protocol::{
    FileEntry, FileKind, Operation, PROTOCOL_VERSION, PdfStandard, RenderRequest, ResponseOutcome,
    WorkerLimits,
};

#[path = "../../../tests/support/executable.rs"]
mod executable;

const TYPES: [&str; 9] = [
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
const LANGUAGES: [&str; 2] = ["it", "en"];
const FILES: [&str; 4] = ["main.typ", "sample.json", "strings.json", "template.json"];
const DECIMAL_PATTERN: &str = r"^-?(0|[1-9][0-9]*)(\.[0-9]+)?$";
const LOGO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#1F4E79"/></svg>"##;

#[test]
fn fr_tpl_07_builtins_compile_in_both_languages() {
    for doc_type in TYPES {
        let template = Builtin::load(doc_type);
        template.assert_package();
        for language in LANGUAGES {
            let mut sample = template.sample.clone();
            sample["document"]["language"] = json!(language);
            template.assert_compiles(&sample, &template.defaults(), None);
        }
    }
}

/// Draft previews and sparse records leave every optional member out or null,
/// and customization changes every parameter.
#[test]
fn fr_tpl_07_builtins_compile_without_optional_members() {
    for doc_type in TYPES {
        let template = Builtin::load(doc_type);
        let schema = schema(doc_type);
        for language in LANGUAGES {
            let mut sparse = required_only(&template.sample, &schema);
            sparse["document"]["language"] = json!(language);
            sparse["document"]["draft"] = json!(true);
            assert_conforms(&sparse, &schema, doc_type);
            template.assert_compiles(&sparse, &template.defaults(), None);

            let mut branded = template.sample.clone();
            branded["document"]["language"] = json!(language);
            branded["issuer"]["logo"] = json!("logo.svg");
            let params = json!({
                "accent": "#A0522D", "margin_mm": "10", "show_logo": true,
                "layout": "compact", "footer": "Sintetico — synthetic",
            });
            template.assert_compiles(&branded, &params, Some(LOGO));
        }
    }
}

#[test]
fn fr_tpl_05_templates_do_not_compute() {
    for doc_type in TYPES {
        let source = Builtin::load(doc_type).main;
        assert_eq!(computations(&source), [""; 0], "{doc_type}");
    }
    // The scan itself must notice a recomputed amount.
    for line in [
        "#let t = line.amount.amount",
        "#(float(line.rate))",
        "#(totals.net + totals.tax_total)",
        "#calc.round(x)",
    ] {
        assert_eq!(computations(line), [line]);
    }
}

/// The job confirmation template of commit 22e3d4e and a document it issued,
/// generated from synthetic data before the Italian text changed (NFR-14).
const PREVIOUS: &str = "tests/fixtures/job_confirmation_22e3d4e";

#[test]
fn nfr_14_the_issued_job_confirmation_is_reprinted_byte_for_byte() {
    let previous = previous_job_confirmation();
    let stored = |name: &str| std::fs::read(previous_path(name)).expect("fixture");
    let snapshot: Value = serde_json::from_slice(&stored("data.json")).expect("snapshot");

    let reprinted = previous.render(&snapshot, &previous.defaults(), None);

    assert_eq!(reprinted, stored("issued.pdf"));
    assert_eq!(
        previous.manifest["name"]["it"],
        "Conferma d'incarico standard"
    );
}

#[test]
fn fr_31_new_job_confirmations_read_conferma_di_lavoro() {
    let current = Builtin::load("job_confirmation");
    assert_eq!(current.strings["it"]["title"], "Conferma di lavoro");
    assert_eq!(
        current.manifest["name"]["it"],
        "Conferma di lavoro standard"
    );
    assert_eq!(
        current.manifest["description"]["it"],
        "Modello integrato: conferma di lavoro, formato A4."
    );
    for text in [
        &current.strings["it"],
        &current.manifest["name"]["it"],
        &current.manifest["description"]["it"],
    ] {
        let text = text.to_string().to_lowercase();
        assert!(!text.contains("incarico"), "{text}");
        assert!(!text.contains("commessa"), "{text}");
    }

    let pdf = current.render(&current.sample, &current.defaults(), None);
    let title = b"Conferma di lavoro";
    assert!(pdf.windows(title.len()).any(|window| window == title));
}

/// A built-in has no declared version: its id derives from its content, so a
/// changed text is a new version and the stored one keeps its own files.
#[test]
fn nfr_14_the_changed_template_is_a_new_version_of_the_same_template() {
    let current = Builtin::load("job_confirmation");
    let previous = previous_job_confirmation();
    let manifest = |template: &Builtin| {
        let bytes = serde_json::to_vec(&template.manifest).expect("JSON");
        Manifest::parse(&bytes).expect("a valid manifest")
    };

    assert_eq!(manifest(&previous).code, manifest(&current).code);
    assert_ne!(previous.manifest, current.manifest);
    assert_ne!(previous.strings, current.strings);

    let mut declared = current.manifest.clone();
    declared["version"] = json!(2);
    let bytes = serde_json::to_vec(&declared).expect("JSON");
    assert!(Manifest::parse(&bytes).is_err());
}

#[test]
fn fr_29_only_the_italian_job_confirmation_text_changed() {
    let current = Builtin::load("job_confirmation");
    let previous = previous_job_confirmation();

    let mut strings = previous.strings.clone();
    strings["it"]["title"] = current.strings["it"]["title"].clone();
    assert_eq!(current.strings, strings);

    let mut manifest = previous.manifest.clone();
    for member in ["name", "description"] {
        manifest[member]["it"] = current.manifest[member]["it"].clone();
    }
    assert_eq!(current.manifest, manifest);

    assert_eq!(current.main, previous.main);
    assert_eq!(current.sample, previous.sample);
}

fn previous_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(PREVIOUS)
        .join(name)
}

fn previous_job_confirmation() -> Builtin {
    Builtin::load_from("job_confirmation", &previous_path(""))
}

/// The lines of a source that compute with values of the snapshot.
fn computations(source: &str) -> Vec<&str> {
    const CONVERSIONS: [&str; 8] = [
        "calc.",
        "float(",
        "int(",
        "decimal(",
        ".sum(",
        ".fold(",
        "eval(",
        ".amount.amount",
    ];
    const OPERATORS: [&str; 6] = [" + ", " - ", " * ", " / ", "+=", "-="];
    const FIGURES: [&str; 8] = [
        "amount", "rate", "quantity", "percent", "totals", "balances", "fee", "price",
    ];
    source
        .lines()
        .filter(|line| {
            // The one conversion: the page margin parameter into a length.
            let line = line.replace("float(params.margin_mm) * 1mm", "");
            CONVERSIONS.iter().any(|text| line.contains(text))
                || (OPERATORS.iter().any(|text| line.contains(text))
                    && FIGURES.iter().any(|text| line.contains(text)))
        })
        .collect()
}

struct Builtin {
    doc_type: &'static str,
    main: String,
    manifest: Value,
    strings: Value,
    sample: Value,
}

impl Builtin {
    fn load(doc_type: &'static str) -> Self {
        Self::load_from(doc_type, &directory(doc_type))
    }

    fn load_from(doc_type: &'static str, source: &Path) -> Self {
        let read = |name: &str| read_text(&source.join(name));
        let parse = |name: &str| -> Value {
            serde_json::from_str(&read(name))
                .unwrap_or_else(|error| panic!("{doc_type}/{name}: {error}"))
        };
        Self {
            doc_type,
            main: read("main.typ"),
            manifest: parse("template.json"),
            strings: parse("strings.json"),
            sample: parse("sample.json"),
        }
    }

    /// Manifest, strings and sample agree with the type and with each other.
    fn assert_package(&self) {
        let doc_type = self.doc_type;
        let files: BTreeSet<String> = std::fs::read_dir(directory(doc_type))
            .expect("template directory")
            .map(|entry| entry.expect("template entry").file_name())
            .map(|name| name.into_string().expect("UTF-8 name"))
            .collect();
        assert_eq!(files.iter().collect::<Vec<_>>(), FILES, "{doc_type}");

        let manifest = &self.manifest;
        assert_eq!(manifest["format"], 1, "{doc_type}");
        assert_eq!(manifest["doc_type"], doc_type);
        assert_eq!(manifest["schema"], json!({ "type": doc_type, "major": 1 }));
        assert_eq!(manifest["languages"], json!(LANGUAGES), "{doc_type}");
        assert_eq!(manifest["main"], "main.typ", "{doc_type}");
        assert_eq!(manifest["paper"], "a4", "{doc_type}");
        assert_eq!(manifest["licence"], "CC0-1.0", "{doc_type}");
        for parameter in manifest["parameters"].as_array().expect("parameters") {
            assert_bilingual(&parameter["label"], doc_type);
        }
        assert_bilingual(&manifest["name"], doc_type);
        assert_bilingual(&manifest["description"], doc_type);

        let keys = |language: &str| leaves(&self.strings[language]);
        assert_eq!(keys("it"), keys("en"), "{doc_type}");
        assert!(!keys("it").is_empty(), "{doc_type}");
        assert_conforms(&self.sample, &schema(doc_type), doc_type);
    }

    /// `params.json` as built from the manifest alone.
    fn defaults(&self) -> Value {
        let parameters = self.manifest["parameters"].as_array().expect("parameters");
        parameters
            .iter()
            .map(|parameter| {
                let key = parameter["key"].as_str().expect("parameter key");
                (key.to_owned(), parameter["default"].clone())
            })
            .collect::<Map<_, _>>()
            .into()
    }

    fn assert_compiles(&self, data: &Value, params: &Value, logo: Option<&[u8]>) {
        self.render(data, params, logo);
    }

    /// The PDF the worker prints, refusing any warning.
    fn render(&self, data: &Value, params: &Value, logo: Option<&[u8]>) -> Vec<u8> {
        let bytes = |value: &Value| serde_json::to_vec(value).expect("JSON");
        let mut files = vec![
            ("main.typ", FileKind::Source, self.main.clone().into_bytes()),
            ("data.json", FileKind::Data, bytes(data)),
            ("params.json", FileKind::Data, bytes(params)),
            ("strings.json", FileKind::Data, bytes(&self.strings)),
        ];
        files.extend(logo.map(|logo| ("logo.svg", FileKind::Asset, logo.to_vec())));
        let request = RenderRequest {
            protocol: PROTOCOL_VERSION,
            request_id: "builtin-1".to_owned(),
            operation: Operation::Pdf {
                standard: PdfStandard::A2u,
                ident: sha256_hex(&bytes(data)),
                timestamp_unix: 1_797_206_400,
            },
            main: path("main.typ"),
            files: files
                .iter()
                .map(|(name, kind, blob)| FileEntry {
                    path: path(name),
                    kind: *kind,
                    len: blob.len() as u64,
                    sha256: sha256_hex(blob),
                })
                .collect(),
            today: "2026-12-14".to_owned(),
            limits: WorkerLimits::default(),
        };
        let blobs: Vec<_> = files.into_iter().map(|(_, _, blob)| blob).collect();
        let binary = executable::built_executable(env!("CARGO_BIN_EXE_wordledger-render-worker"));
        let output = RenderClient::new(binary)
            .render(&request, &blobs, &|| false)
            .expect("the worker must answer");

        let response = output.response;
        let context = (self.doc_type, &data["document"]["language"]);
        assert!(
            matches!(response.outcome, ResponseOutcome::Pdf { .. }),
            "{context:?}: {:?} {:?}",
            response.outcome,
            response.warnings
        );
        assert_eq!(response.warnings, [], "{context:?}");
        assert!(output.blobs[0].starts_with(b"%PDF-"), "{context:?}");
        output.blobs[0].clone()
    }
}

fn directory(doc_type: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../templates/builtin")
        .join(doc_type)
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

fn path(name: &str) -> VirtualPath {
    VirtualPath::new(name).expect("virtual path")
}

fn assert_bilingual(text: &Value, doc_type: &str) {
    for language in LANGUAGES {
        let text = text[language].as_str().unwrap_or_default();
        assert!(!text.trim().is_empty(), "{doc_type}: missing {language}");
    }
}

/// The key paths of a catalogue; every leaf must be a non-empty text.
fn leaves(catalogue: &Value) -> BTreeSet<String> {
    let entries = catalogue.as_object().expect("a catalogue object");
    entries
        .iter()
        .flat_map(|(key, value)| match value {
            Value::Object(_) => leaves(value)
                .into_iter()
                .map(|leaf| format!("{key}.{leaf}"))
                .collect(),
            _ => {
                let text = value.as_str().unwrap_or_default();
                assert!(!text.is_empty(), "empty string at {key}");
                vec![key.clone()]
            }
        })
        .collect()
}

fn schema(doc_type: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../templates/schema")
        .join(format!("{doc_type}.v1.json"));
    let text = std::fs::read_to_string(path).expect("committed schema");
    serde_json::from_str(&text).expect("schema JSON")
}

/// Checks a value against the subset of JSON Schema the committed files use.
fn assert_conforms(value: &Value, schema: &Value, at: &str) {
    let branch = branch(value, schema);
    let rules = branch.as_object().expect("schema object");
    for (keyword, rule) in rules {
        match keyword.as_str() {
            "$schema" | "title" | "description" => {}
            "type" => assert!(is_of_type(value, rule), "{at}: not a {rule}"),
            "const" => assert_eq!(value, rule, "{at}"),
            "minimum" => assert!(value.as_u64() >= rule.as_u64(), "{at}: below {rule}"),
            "format" => assert_eq!(rule, "date", "{at}"),
            "pattern" => {
                assert_eq!(rule, DECIMAL_PATTERN, "{at}");
                assert!(is_decimal(value), "{at}: not a canonical decimal");
            }
            "required" => {
                for name in rule.as_array().expect("required") {
                    let name = name.as_str().expect("name");
                    assert!(value.get(name).is_some(), "{at}: {name} is missing");
                }
            }
            "additionalProperties" => {
                for name in value.as_object().expect("object").keys() {
                    assert!(branch["properties"].get(name).is_some(), "{at}: {name}");
                }
            }
            "properties" => {
                for (name, member) in value.as_object().expect("object") {
                    assert_conforms(member, &rule[name], &format!("{at}.{name}"));
                }
            }
            "items" => {
                for item in value.as_array().expect("array") {
                    assert_conforms(item, rule, &format!("{at}[]"));
                }
            }
            "anyOf" => {}
            other => panic!("{at}: unknown schema keyword {other}"),
        }
    }
}

/// `anyOf` is always `null` or one other schema.
fn branch<'a>(value: &Value, schema: &'a Value) -> &'a Value {
    match schema["anyOf"].as_array() {
        Some(branches) => &branches[usize::from(!value.is_null())],
        None => schema,
    }
}

fn is_of_type(value: &Value, name: &Value) -> bool {
    match name.as_str().expect("type name") {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "integer" => value.is_u64(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        other => panic!("unknown type {other}"),
    }
}

fn is_decimal(value: &Value) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let Some(text) = value.as_str() else {
        return false;
    };
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    digits(whole) && digits(fraction) && (whole == "0" || !whole.starts_with('0'))
}

/// The value with every member its schema does not require removed.
fn required_only(value: &Value, schema: &Value) -> Value {
    let schema = branch(value, schema);
    match value {
        Value::Object(members) => members
            .iter()
            .filter(|(name, _)| {
                let required = schema["required"].as_array().expect("required");
                required.iter().any(|r| r == name.as_str())
            })
            .map(|(name, member)| {
                let member = required_only(member, &schema["properties"][name]);
                (name.clone(), member)
            })
            .collect::<Map<_, _>>()
            .into(),
        Value::Array(items) => items
            .iter()
            .map(|item| required_only(item, &schema["items"]))
            .collect(),
        other => other.clone(),
    }
}
