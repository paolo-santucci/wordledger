//! The template library calls, run off the drawing thread (V28, V30, V91, V117
//! to V120). Each request is one call of the library or one screenful of reads.

use wl_backend_api::{
    CancelToken, CheckReport, Checkout, ClientId, DefaultChoice, DefaultScope, DefaultView,
    DocumentType, DraftFile, FileChoice, HighlightSpan, ImportReport, Language, LegacyKind,
    LegacyMappingReport, LegacySourceId, LegacySourceView, LocalizedText, Page, ParamValues,
    ReloadReport, Resolution, TemplateAdmin, TemplateBackend, TemplateId, TemplateQuery,
    TemplateRow, TemplateVersionId, TemplateVersionView, TemplateView, UserChosenPath,
    VariableReference, VirtualPath,
};

use crate::messages::Failure;

/// One default to write: the global default of one document type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultWrite {
    pub doc_type: DocumentType,
    /// `None` removes the default.
    pub choice: Option<DefaultChoice>,
    /// The revision this window last saw; `None` while it has seen none.
    pub expected_revision: Option<i64>,
}

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    List(TemplateQuery),
    Get(TemplateId),
    /// The global default of every document type, as a document of this
    /// language would resolve it.
    Defaults(Language),
    /// What a document of a type would use: with the client default, and
    /// without it.
    Choose {
        doc_type: DocumentType,
        client: Option<ClientId>,
        language: Language,
    },
    Variables(DocumentType),
    Derive {
        from: TemplateVersionId,
        name: LocalizedText,
    },
    Customize {
        from: TemplateVersionId,
        params: ParamValues,
    },
    OpenFile {
        draft: TemplateVersionId,
        path: VirtualPath,
    },
    SaveFile {
        draft: TemplateVersionId,
        revision: i64,
        path: VirtualPath,
        text: String,
    },
    Highlight(String),
    Check(TemplateVersionId),
    Checkout {
        draft: TemplateVersionId,
        revision: i64,
    },
    Reload {
        draft: TemplateVersionId,
        revision: i64,
        choices: Vec<FileChoice>,
    },
    Promote {
        draft: TemplateVersionId,
        revision: i64,
    },
    Discard {
        draft: TemplateVersionId,
        revision: i64,
    },
    /// Each write is its own transaction: one that fails leaves the others.
    SaveDefaults(Vec<DefaultWrite>),
    Import(UserChosenPath),
    Export {
        version: TemplateVersionId,
        target: UserChosenPath,
    },
    CatalogueLegacy {
        rtf: UserChosenPath,
        kind: LegacyKind,
    },
    MapLegacy(LegacySourceId),
}

/// What the backend answered.
pub enum Reply {
    Templates(Page<TemplateRow>),
    Template(Box<TemplateView>),
    /// One answer per document type, in the order of `DocumentType::ALL`.
    Defaults(Vec<(DocumentType, Result<Resolution, Failure>)>),
    Chosen {
        effective: Resolution,
        global: Resolution,
    },
    Variables(VariableReference),
    /// A derived, customized, saved or promoted version.
    Version(Box<TemplateVersionView>),
    File(DraftFile),
    Highlighted(Vec<HighlightSpan>),
    Checked(CheckReport),
    CheckedOut(Checkout),
    Reloaded(ReloadReport),
    Discarded,
    DefaultsSaved(Vec<(DocumentType, Result<DefaultView, Failure>)>),
    Imported(ImportReport),
    Exported,
    LegacySource(LegacySourceView),
    LegacyMapped(LegacyMappingReport),
}

/// No view cancels a call yet, so each one gets a token nobody holds.
pub fn handle(
    backend: &(impl TemplateBackend + TemplateAdmin),
    request: Request,
) -> Result<Reply, Failure> {
    let never = CancelToken::default();
    Ok(match request {
        Request::List(query) => Reply::Templates(backend.template_list(&query)?),
        Request::Get(id) => Reply::Template(Box::new(backend.template_get(id)?)),
        Request::Defaults(language) => Reply::Defaults(defaults(backend, language)),
        Request::Choose {
            doc_type,
            client,
            language,
        } => Reply::Chosen {
            effective: backend.template_resolve(doc_type, client, language)?,
            global: backend.template_resolve(doc_type, None, language)?,
        },
        Request::Variables(doc_type) => Reply::Variables(backend.template_variables(doc_type)?),
        Request::Derive { from, name } => version(backend.template_derive(from, name)?),
        Request::Customize { from, params } => version(backend.template_customize(from, &params)?),
        Request::OpenFile { draft, path } => {
            Reply::File(backend.template_draft_file_get(draft, &path)?)
        }
        Request::SaveFile {
            draft,
            revision,
            path,
            text,
        } => version(backend.template_draft_file_put(draft, revision, &path, &text)?),
        Request::Highlight(text) => Reply::Highlighted(backend.template_highlight(&text)?),
        Request::Check(version) => Reply::Checked(backend.template_check(version, &never)?),
        Request::Checkout { draft, revision } => {
            Reply::CheckedOut(backend.template_checkout(draft, revision)?)
        }
        Request::Reload {
            draft,
            revision,
            choices,
        } => Reply::Reloaded(backend.template_reload(draft, revision, &choices)?),
        Request::Promote { draft, revision } => {
            version(backend.template_promote(draft, revision, &never)?)
        }
        Request::Discard { draft, revision } => {
            backend.template_discard_draft(draft, revision)?;
            Reply::Discarded
        }
        Request::SaveDefaults(writes) => Reply::DefaultsSaved(save_defaults(backend, writes)),
        Request::Import(zip) => Reply::Imported(backend.template_import(&zip, &never)?),
        Request::Export { version, target } => {
            backend.template_export(version, &target)?;
            Reply::Exported
        }
        Request::CatalogueLegacy { rtf, kind } => {
            Reply::LegacySource(backend.legacy_catalogue(&rtf, kind)?)
        }
        Request::MapLegacy(source) => Reply::LegacyMapped(backend.legacy_map(source)?),
    })
}

fn version(view: TemplateVersionView) -> Reply {
    Reply::Version(Box::new(view))
}

fn defaults(
    backend: &impl TemplateBackend,
    language: Language,
) -> Vec<(DocumentType, Result<Resolution, Failure>)> {
    let resolve = |doc_type: DocumentType| {
        let resolution = backend.template_resolve(doc_type, None, language);
        (doc_type, resolution.map_err(Failure::from))
    };
    DocumentType::ALL.into_iter().map(resolve).collect()
}

fn save_defaults(
    backend: &impl TemplateAdmin,
    writes: Vec<DefaultWrite>,
) -> Vec<(DocumentType, Result<DefaultView, Failure>)> {
    let write = |write: DefaultWrite| {
        let saved = backend.template_set_default(
            DefaultScope::Global,
            write.doc_type,
            write.choice,
            write.expected_revision,
        );
        (write.doc_type, saved.map_err(Failure::from))
    };
    writes.into_iter().map(write).collect()
}
