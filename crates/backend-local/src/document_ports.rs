//! The document ports that need no dataset: canonical JSON, template packages,
//! source analysis and the bundled templates.

use std::sync::Arc;

use wl_application::documents::facts::SnapshotCodec;
use wl_application::templates::{
    Bundle, BundleInput, ImportLimits, LegacyDraft, PackageFile, SourceAnalyzer, TemplateManifest,
    TemplatePackager, UnpackedPackage,
};
use wl_backend_api::{
    BackendError, DeserializeOwned, DocumentType, HighlightSpan, Language, LegacyConstruct,
    LegacyKind, LocalizedText, ParamValue, ParameterKind, ParameterView, Result, Serialize,
    VirtualPath,
};
use wl_documents::{highlight, manifest, package, rtf};

// Canonical JSON.

/// Compact JSON with the keys of every object in order: `serde_json` maps keep
/// their keys sorted.
pub struct JsonSnapshots;

fn value_of<V: Serialize + ?Sized>(value: &V) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| BackendError::InvalidValue)
}

fn bytes_of(value: &serde_json::Value) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| BackendError::InvalidValue)
}

fn remove_member(value: &mut serde_json::Value, member: &str) {
    match value {
        serde_json::Value::Object(map) => {
            map.remove(member);
            map.values_mut()
                .for_each(|item| remove_member(item, member));
        }
        serde_json::Value::Array(items) => {
            items
                .iter_mut()
                .for_each(|item| remove_member(item, member));
        }
        _ => {}
    }
}

impl SnapshotCodec for JsonSnapshots {
    fn encode<V: Serialize + ?Sized>(&self, value: &V) -> Result<Vec<u8>> {
        bytes_of(&value_of(value)?)
    }

    fn encode_without<V: Serialize + ?Sized>(&self, value: &V, member: &str) -> Result<Vec<u8>> {
        let mut value = value_of(value)?;
        remove_member(&mut value, member);
        bytes_of(&value)
    }

    fn decode<V: DeserializeOwned>(&self, json: &[u8]) -> Result<V> {
        serde_json::from_slice(json).map_err(|_| BackendError::InvalidValue)
    }
}

// Packages.

pub(crate) struct ZipPackager;

fn refused(error: package::PackageError) -> BackendError {
    match error {
        package::PackageError::TooLarge(_) => BackendError::ImportTooLarge,
        package::PackageError::UnsafeEntry(_) => BackendError::ImportUnsafeEntry,
        package::PackageError::Invalid(_) => BackendError::TemplateInvalid,
    }
}

fn path(found: &wl_documents::VirtualPath) -> VirtualPath {
    VirtualPath(found.as_str().to_owned())
}

fn packed(files: &[PackageFile]) -> Result<Vec<package::PackageFile>> {
    files
        .iter()
        .map(|file| {
            let path = wl_documents::VirtualPath::new(file.path.0.clone())
                .map_err(|_| BackendError::ImportUnsafeEntry)?;
            Ok(package::PackageFile {
                path,
                bytes: Arc::clone(&file.bytes),
            })
        })
        .collect()
}

fn text(found: manifest::Localized) -> LocalizedText {
    LocalizedText {
        it: found.it,
        en: found.en,
    }
}

fn param_value(value: &serde_json::Value) -> Result<ParamValue> {
    serde_json::from_value(value.clone()).map_err(|_| BackendError::TemplateInvalid)
}

fn parameter(found: manifest::Parameter) -> Result<ParameterView> {
    use manifest::ParameterKind as Manifest;
    let default = param_value(&found.default)?;
    let mut view = ParameterView {
        key: found.key,
        kind: ParameterKind::Colour,
        label: text(found.label),
        default,
        min: None,
        max: None,
        choices: Vec::new(),
        max_chars: None,
    };
    match found.kind {
        Manifest::Colour => {}
        Manifest::Decimal { min, max } => {
            view.kind = ParameterKind::Decimal;
            (view.min, view.max) = (min, max);
        }
        Manifest::Integer { min, max } => {
            view.kind = ParameterKind::Integer;
            view.min = min.map(|bound| bound.to_string());
            view.max = max.map(|bound| bound.to_string());
        }
        Manifest::Boolean => view.kind = ParameterKind::Boolean,
        Manifest::Choice { choices } => {
            view.kind = ParameterKind::Choice;
            view.choices = choices;
        }
        Manifest::Text { max_chars } => {
            view.kind = ParameterKind::Text;
            view.max_chars = Some(max_chars);
        }
    }
    Ok(view)
}

fn template_manifest(found: manifest::Manifest) -> Result<TemplateManifest> {
    let doc_type = DocumentType::ALL
        .into_iter()
        .find(|doc_type| doc_type.code() == found.doc_type)
        .ok_or(BackendError::TemplateInvalid)?;
    Ok(TemplateManifest {
        code: found.code,
        doc_type,
        schema_major: found.schema_major,
        languages: found
            .languages
            .into_iter()
            .map(|language| match language {
                manifest::Language::It => Language::It,
                manifest::Language::En => Language::En,
            })
            .collect(),
        name: text(found.name),
        description: found.description.map(text),
        main: path(&found.main),
        parameters: found
            .parameters
            .into_iter()
            .map(parameter)
            .collect::<Result<_>>()?,
    })
}

impl TemplatePackager for ZipPackager {
    fn unpack(&self, zip: &[u8], limits: ImportLimits) -> Result<UnpackedPackage> {
        let limits = package::ImportLimits {
            max_archive_bytes: limits.max_archive_bytes,
            max_entries: limits.max_entries,
            max_file_bytes: limits.max_file_bytes,
            max_total_bytes: limits.max_total_bytes,
        };
        let found = package::unpack(zip, &limits).map_err(refused)?;
        Ok(UnpackedPackage {
            manifest: template_manifest(found.manifest)?,
            files: found
                .files
                .into_iter()
                .map(|file| PackageFile {
                    path: path(&file.path),
                    bytes: file.bytes,
                })
                .collect(),
        })
    }

    fn manifest(&self, template_json: &[u8]) -> Result<TemplateManifest> {
        template_manifest(manifest::Manifest::parse(template_json).map_err(refused)?)
    }

    fn pack(&self, files: &[PackageFile]) -> Result<Vec<u8>> {
        package::pack(&packed(files)?).map_err(refused)
    }

    fn bundle(&self, input: &BundleInput) -> Result<Bundle> {
        let bundle = package::bundle(&package::BundleInput {
            files: packed(&input.files)?,
            main: wl_documents::VirtualPath::new(input.main.0.clone())
                .map_err(|_| BackendError::TemplateInvalid)?,
            data_json: Arc::clone(&input.data_json),
            original_pdf: input.original_pdf.clone(),
            compiler: input.compiler.clone(),
            fonts_sha256: input.fonts_sha256.clone(),
            pdf_a: input.pdf_a,
            timestamp_unix: input.timestamp.unix_millis().div_euclid(1000),
        })
        .map_err(refused)?;
        Ok(Bundle {
            bytes: bundle.bytes,
            omitted: bundle.omitted,
        })
    }
}

// Source analysis.

pub(crate) struct TypstAnalyzer;

fn constructs(found: Vec<rtf::Construct>) -> Vec<LegacyConstruct> {
    found
        .into_iter()
        .map(|construct| LegacyConstruct {
            offset: construct.offset,
            construct: construct.construct,
        })
        .collect()
}

impl SourceAnalyzer for TypstAnalyzer {
    fn highlight(&self, source: &str) -> Result<Vec<HighlightSpan>> {
        let spans = highlight::highlight(source).map_err(|error| match error {
            highlight::HighlightError::TooLarge | highlight::HighlightError::TooComplex => {
                BackendError::InvalidValue
            }
        })?;
        Ok(spans
            .into_iter()
            .map(|span| HighlightSpan {
                start: span.start,
                end: span.end,
                tag: span.tag.to_owned(),
            })
            .collect())
    }

    fn map_rtf(&self, source: &[u8], _: LegacyKind) -> Result<LegacyDraft> {
        let draft = rtf::map_rtf(source).map_err(|_| BackendError::TemplateInvalid)?;
        Ok(LegacyDraft {
            source: draft.source,
            mapped: constructs(draft.mapped),
            unmapped: constructs(draft.unmapped),
        })
    }
}

// The bundled templates.

// Each include is a plain literal: the Flatpak source-coverage check cannot
// follow a path built with `concat!`.
const BUILTINS: [[(&str, &[u8]); 4]; 9] = [
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/price_list/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/price_list/sample.json").as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/price_list/strings.json").as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/price_list/template.json").as_slice(),
        ),
    ],
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/quotation/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/quotation/sample.json").as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/quotation/strings.json").as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/quotation/template.json").as_slice(),
        ),
    ],
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/project_confirmation/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/project_confirmation/sample.json")
                .as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/project_confirmation/strings.json")
                .as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/project_confirmation/template.json")
                .as_slice(),
        ),
    ],
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/job_confirmation/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/job_confirmation/sample.json").as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/job_confirmation/strings.json").as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/job_confirmation/template.json").as_slice(),
        ),
    ],
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/invoice/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/invoice/sample.json").as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/invoice/strings.json").as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/invoice/template.json").as_slice(),
        ),
    ],
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/credit_note/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/credit_note/sample.json").as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/credit_note/strings.json").as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/credit_note/template.json").as_slice(),
        ),
    ],
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/payment_summary/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/payment_summary/sample.json").as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/payment_summary/strings.json").as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/payment_summary/template.json").as_slice(),
        ),
    ],
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/refund_summary/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/refund_summary/sample.json").as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/refund_summary/strings.json").as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/refund_summary/template.json").as_slice(),
        ),
    ],
    [
        (
            "main.typ",
            include_bytes!("../../../templates/builtin/account_statement/main.typ").as_slice(),
        ),
        (
            "sample.json",
            include_bytes!("../../../templates/builtin/account_statement/sample.json").as_slice(),
        ),
        (
            "strings.json",
            include_bytes!("../../../templates/builtin/account_statement/strings.json").as_slice(),
        ),
        (
            "template.json",
            include_bytes!("../../../templates/builtin/account_statement/template.json").as_slice(),
        ),
    ],
];

/// The files of each bundled template.
pub(crate) fn builtins() -> Vec<Vec<PackageFile>> {
    BUILTINS
        .iter()
        .map(|files| {
            files
                .iter()
                .map(|(name, bytes)| PackageFile {
                    path: VirtualPath((*name).to_owned()),
                    bytes: Arc::from(*bytes),
                })
                .collect()
        })
        .collect()
}
