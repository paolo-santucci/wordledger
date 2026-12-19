//! Saved views: the definition contract and the registry rows (FR-25, FR-33, FR-60).

use wl_backend_api::{
    BackendError, CapabilityClass, ColumnId, ColumnState, Exposure, ModuleId, OperationId,
    RevisionRule, SaveView, ViewDefinition, ViewKind, ViewProblem,
};

fn column(id: &str, order: u16, visible: bool) -> ColumnState {
    ColumnState {
        id: ColumnId::new(id).expect("a column id"),
        width: 120,
        visible,
        order,
    }
}

fn definition() -> ViewDefinition {
    ViewDefinition {
        v: 1,
        filter: "{}".into(),
        sort: None,
        columns: vec![column("code", 0, true), column("name", 1, true)],
        group_by: None,
        widgets: Vec::new(),
    }
}

fn save(name: &str, definition: ViewDefinition) -> SaveView {
    SaveView {
        id: None,
        expected_revision: None,
        module: ModuleId::new("jobs").expect("a module"),
        kind: ViewKind::View,
        name: name.into(),
        definition,
    }
}

fn invalid(problem: ViewProblem) -> Result<(), BackendError> {
    Err(BackendError::ViewDefinitionInvalid(problem))
}

#[test]
fn fr_ux_02_view_definition() {
    assert_eq!(save("My jobs", definition()).validate(), Ok(()));

    let mut unknown_version = definition();
    unknown_version.v = 2;
    assert_eq!(
        save("My jobs", unknown_version).validate(),
        invalid(ViewProblem::UnsupportedVersion)
    );
    assert_eq!(
        BackendError::ViewDefinitionInvalid(ViewProblem::UnsupportedVersion).code(),
        "VIEW_DEFINITION_INVALID"
    );
    assert_eq!(
        BackendError::ViewDefinitionInvalid(ViewProblem::UnsupportedVersion).reason_code(),
        Some("UNSUPPORTED_VERSION")
    );

    // 1..=80 characters, counted as characters and not as bytes.
    assert_eq!(save(&"a".repeat(80), definition()).validate(), Ok(()));
    assert_eq!(save(&"\u{e8}".repeat(80), definition()).validate(), Ok(()));
    for name in [String::new(), "   ".into(), "a".repeat(81)] {
        assert_eq!(
            save(&name, definition()).validate(),
            invalid(ViewProblem::Name),
            "{name:?}"
        );
    }
}

#[test]
fn fr_ux_02_view_definition_shape_limits() {
    let mut many = definition();
    many.columns = (0..65).map(|n| column(&format!("c{n}"), n, true)).collect();
    assert_eq!(
        save("v", many).validate(),
        invalid(ViewProblem::TooManyColumns)
    );
    let mut sixty_four = definition();
    sixty_four.columns = (0..64).map(|n| column(&format!("c{n}"), n, true)).collect();
    assert_eq!(save("v", sixty_four).validate(), Ok(()));

    let mut hidden = definition();
    hidden.columns.iter_mut().for_each(|c| c.visible = false);
    assert_eq!(
        save("v", hidden).validate(),
        invalid(ViewProblem::NoVisibleColumn)
    );

    let mut twice = definition();
    twice.columns.push(column("code", 2, true));
    assert_eq!(
        save("v", twice).validate(),
        invalid(ViewProblem::DuplicateColumn)
    );

    assert!(ColumnId::new("").is_none());
    assert!(ColumnId::new("Has Space").is_none());
    assert!(ModuleId::new(&"m".repeat(65)).is_none());
}

#[test]
fn fr_ux_02_view_definition_round_trips_as_versioned_json() {
    let json = serde_json::to_value(definition()).expect("serialises");
    assert_eq!(json["v"], 1);
    assert_eq!(json["columns"][0]["id"], "code");
    let back: ViewDefinition = serde_json::from_value(json.clone()).expect("reads back");
    assert_eq!(back, definition());
    let mut extra = json;
    extra["extra"] = true.into();
    assert!(serde_json::from_value::<ViewDefinition>(extra).is_err());
    // The optional parts may be absent.
    let minimal: ViewDefinition =
        serde_json::from_str(r#"{"v":1,"filter":"{}","columns":[]}"#).expect("minimal");
    assert!(minimal.sort.is_none() && minimal.widgets.is_empty());
}

#[test]
fn fr_ux_02_view_operations_are_gui_only() {
    let rows = [
        (
            OperationId::ViewList,
            "view.list",
            CapabilityClass::Read,
            RevisionRule::None,
        ),
        (
            OperationId::ViewSave,
            "view.save",
            CapabilityClass::Write,
            RevisionRule::Expected,
        ),
        (
            OperationId::ViewRename,
            "view.rename",
            CapabilityClass::Write,
            RevisionRule::Expected,
        ),
        (
            OperationId::ViewDelete,
            "view.delete",
            CapabilityClass::Write,
            RevisionRule::Expected,
        ),
    ];
    for (op, code, class, revision) in rows {
        let spec = op.spec();
        assert_eq!(spec.code, code);
        assert_eq!(spec.capability, class);
        assert_eq!(
            (spec.cli, spec.mcp),
            (Exposure::Hidden, Exposure::Hidden),
            "{code}"
        );
        assert!(
            spec.cli_fields.is_empty() && spec.mcp_fields.is_empty(),
            "{code}"
        );
        assert_eq!(spec.revision, revision, "{code}");
        assert!(!spec.keyed, "{code}");
    }
}

#[test]
fn fr_ux_02_new_error_codes_are_stable() {
    assert_eq!(BackendError::CursorMismatch.code(), "CURSOR_MISMATCH");
    assert_eq!(BackendError::ViewNameTaken.code(), "VIEW_NAME_TAKEN");
    assert_eq!(
        BackendError::SearchQueryInvalid.code(),
        "SEARCH_QUERY_INVALID"
    );
    assert_eq!(BackendError::CursorMismatch.to_string(), "CURSOR_MISMATCH");
}
