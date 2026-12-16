//! `template.json` and typed parameter values (FR-16, FR-22).

#[path = "support/zips.rs"]
#[allow(dead_code)]
mod zips;

use std::path::Path;

use serde_json::{Value, json};
use wl_documents::manifest::{Manifest, ParameterKind};
use zips::MANIFEST;

fn parse(value: &Value) -> bool {
    Manifest::parse(&serde_json::to_vec(value).expect("JSON")).is_ok()
}

#[test]
fn fr_tpl_03_every_built_in_manifest_parses() {
    let builtin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/builtin");
    let mut count = 0;
    for entry in std::fs::read_dir(builtin).expect("built-ins") {
        let directory = entry.expect("entry").path();
        let bytes = std::fs::read(directory.join("template.json")).expect("manifest");
        let manifest = Manifest::parse(&bytes).expect("built-in manifest");
        let defaults = manifest.resolve_params(None).expect("defaults");
        assert_eq!(defaults.len(), manifest.parameters.len());
        count += 1;
    }
    assert_eq!(count, 9);
}

#[test]
fn fr_tpl_03_manifest_is_strict() {
    let valid: Value = serde_json::from_str(MANIFEST).expect("JSON");
    assert!(parse(&valid));
    let broken = [
        ("/format", json!(2)),
        ("/code", json!("Has Space")),
        ("/doc_type", json!("receipt")),
        ("/schema/type", json!("quotation")),
        ("/schema/major", json!(0)),
        ("/languages", json!([])),
        ("/languages", json!(["it", "it"])),
        ("/name/it", json!("")),
        ("/main", json!("../main.typ")),
        ("/main", json!("main.txt")),
        ("/parameters/0/default", json!("red")),
        ("/parameters/0/type", json!("font")),
        ("/parameters/0/key", json!("margin_mm")),
        ("/parameters/0/min", json!("1")),
        ("/parameters/1/default", json!(20)),
        ("/parameters/1/default", json!("9.5")),
        ("/parameters/1/default", json!("020")),
        ("/parameters/1/default", json!("20.0")),
        ("/parameters/1/min", json!("50")),
        ("/parameters/2/default", json!("1")),
        ("/parameters/2/default", json!(4)),
        ("/parameters/4/default", json!("wide")),
        ("/parameters/4/choices", json!([])),
        ("/parameters/5/max_chars", json!(501)),
        ("/parameters/5/default", json!("eleven char")),
    ];
    for (pointer, value) in broken {
        let mut manifest = valid.clone();
        match manifest.pointer_mut(pointer) {
            Some(member) => *member = value.clone(),
            None => {
                let (parent, key) = pointer.rsplit_once('/').expect("pointer");
                manifest.pointer_mut(parent).expect("parent")[key] = value.clone();
            }
        }
        assert!(!parse(&manifest), "{pointer} = {value}");
    }
    let mut unknown = valid.clone();
    unknown["surprise"] = json!(true);
    assert!(!parse(&unknown));
    let mut crowded = valid.clone();
    let parameters = (0..51)
        .map(|index| {
            let mut parameter = valid["parameters"][3].clone();
            parameter["key"] = json!(format!("p{index}"));
            parameter
        })
        .collect::<Vec<_>>();
    crowded["parameters"] = json!(parameters);
    assert!(!parse(&crowded));
}

#[test]
fn fr_tpl_08_parameter_values_are_typed_and_bounded() {
    let manifest = Manifest::parse(MANIFEST.as_bytes()).expect("manifest");
    assert!(matches!(
        manifest.parameters[1].kind,
        ParameterKind::Decimal { .. }
    ));
    let values = manifest
        .resolve_params(Some(br#"{"margin_mm":"10.5","copies":3}"#))
        .expect("overrides");
    assert_eq!(values["margin_mm"], "10.5");
    assert_eq!(values["copies"], 3);
    assert_eq!(values["layout"], "standard");
    for refused in [
        r##"{"accent":"#12345"}"##,
        r#"{"margin_mm":10}"#,
        r#"{"margin_mm":"40.01"}"#,
        r#"{"copies":0}"#,
        r#"{"copies":1.5}"#,
        r#"{"show_logo":"yes"}"#,
        r#"{"layout":"other"}"#,
        r#"{"unknown":1}"#,
        "[]",
    ] {
        let result = manifest.resolve_params(Some(refused.as_bytes()));
        assert!(result.is_err(), "{refused}");
    }
}
