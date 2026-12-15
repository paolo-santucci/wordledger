use wl_documents::VirtualPath;
use wl_documents::vpath::case_fold_duplicate;

#[test]
fn fr_tpl_14_vpath() {
    for accepted in ["a/b.typ", "main.typ", "1/2/3/4/5/6/7/a.png", "A_b-1.json"] {
        assert!(VirtualPath::new(accepted).is_ok(), "{accepted}");
    }
    let too_long = format!("{}.typ", "a".repeat(252));
    let rejected = [
        "",
        "/a.typ",
        "/a",
        "../a.typ",
        "../a",
        "a/../b.typ",
        "./a.typ",
        "a//b.typ",
        "a/",
        "a\\b.typ",
        "C:a.typ",
        "a b.typ",
        "é.typ",
        "1/2/3/4/5/6/7/8/a.typ",
        "p.wasm",
        "a",
        ".typ",
        too_long.as_str(),
    ];
    for path in rejected {
        assert!(VirtualPath::new(path).is_err(), "{path}");
    }
    assert!(VirtualPath::new(format!("{}.typ", "a".repeat(251))).is_ok());
    assert!(serde_json::from_str::<VirtualPath>("\"../a.typ\"").is_err());

    let paths = ["a/b.typ", "c.typ", "A/B.typ"].map(|path| VirtualPath::new(path).expect("valid"));
    assert_eq!(case_fold_duplicate(&paths), Some(&paths[2]));
    assert_eq!(case_fold_duplicate(&paths[..2]), None);
}
