"""Negative and positive self-tests for check_architecture (synthetic inputs only)."""

from pathlib import Path
import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
import unittest.mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_architecture as architecture  # noqa: E402


EXTERNAL = {
    "wl-application": ["serde_json"],
    "wl-domain": ["serde"],
    "wl-persistence": ["rusqlite"],
    "wl-authorization": ["rusqlite"],
}
# A literal copy of the spec list, so that dropping a ban from the check fails here.
OWNER_ONLY_NAMES = (
    "GuiBackend", "PolicyAdmin", "BusinessSettingsAdmin", "set_policy", "UserConfirmed",
    "FinanceSettingsAdmin", "save_export",
)
INLINE_TEST_MODULE = """
pub const TEXT: &str = "}";

#[cfg(test)]
mod tests {
    // }
    const BRACES: (char, &str) = ('}', r#"}"}"#);
    fn stamp() {
        let _ = std::time::SystemTime::now();
    }
}
"""
LATE_CALL = """
pub fn late() {
    let _ = std::time::SystemTime::now();
}
"""


def dependency(name, kind=None):
    return {"name": name, "kind": kind}


def document():
    """A cargo metadata document that satisfies every dependency rule."""
    direct = {
        name: [dependency(entry) for entry in sorted(edges) + EXTERNAL.get(name, [])]
        for name, edges in architecture.EXPECTED_INTERNAL.items()
    }
    third_party = {entry for names in EXTERNAL.values() for entry in names}
    nodes = [
        {"id": name, "deps": [edge(entry["name"]) for entry in entries]}
        for name, entries in direct.items()
    ]
    nodes += [{"id": name, "deps": []} for name in sorted(third_party)]
    packages = [{"id": name, "name": name, "dependencies": entries} for name, entries in direct.items()]
    packages += [{"id": name, "name": name, "dependencies": []} for name in sorted(third_party)]
    return {"packages": packages, "workspace_members": list(direct), "resolve": {"nodes": nodes}}


def edge(name, kind=None):
    return {"pkg": name, "dep_kinds": [{"kind": kind, "target": None}]}


def add_direct(metadata, member, name, kind=None):
    package = next(entry for entry in metadata["packages"] if entry["name"] == member)
    package["dependencies"].append(dependency(name, kind))


def add_resolved(metadata, parent, child, kind=None):
    nodes = metadata["resolve"]["nodes"]
    for name in (parent, child):
        if all(node["id"] != name for node in nodes):
            nodes.append({"id": name, "deps": []})
            metadata["packages"].append({"id": name, "name": name, "dependencies": []})
    next(node for node in nodes if node["id"] == parent)["deps"].append(edge(child, kind))


class MetadataRules(unittest.TestCase):
    def assert_single_error(self, metadata, *fragments):
        errors = architecture.check_metadata(metadata)
        self.assertEqual(len(errors), 1, errors)
        for fragment in fragments:
            self.assertIn(fragment, errors[0])

    def test_clean_document_passes(self):
        self.assertEqual(architecture.check_metadata(document()), [])

    def test_forbidden_internal_edge_fails(self):
        metadata = document()
        add_direct(metadata, "wl-application", "wl-persistence")
        self.assert_single_error(metadata, "wl-application", "wl-persistence")

    def test_direct_dependency_outside_allowlist_fails(self):
        metadata = document()
        add_direct(metadata, "wl-domain", "egui")
        self.assert_single_error(metadata, "wl-domain", "egui")

    def test_application_may_use_serde_json_but_no_other_unlisted_crate(self):
        metadata = document()
        self.assertEqual(architecture.check_metadata(metadata), [])
        add_direct(metadata, "wl-application", "serde")
        self.assert_single_error(metadata, "wl-application", "serde")

    def test_build_dependency_outside_allowlist_fails(self):
        metadata = document()
        add_direct(metadata, "wl-domain", "cc", "build")
        self.assert_single_error(metadata, "wl-domain", "cc")

    def test_dev_dependency_is_exempt(self):
        metadata = document()
        add_direct(metadata, "wl-domain", "proptest", "dev")
        add_resolved(metadata, "wl-domain", "tokio", "dev")
        self.assertEqual(architecture.check_metadata(metadata), [])

    def test_banned_crate_two_hops_away_fails(self):
        metadata = document()
        add_resolved(metadata, "serde", "helper")
        add_resolved(metadata, "helper", "rusqlite")
        errors = architecture.check_metadata(metadata)
        self.assertTrue(
            any("wl-domain" in error and "serde -> helper -> rusqlite" in error for error in errors),
            errors,
        )

    def test_unreviewed_member_fails(self):
        metadata = document()
        metadata["packages"].append({"id": "wl-surprise", "name": "wl-surprise", "dependencies": []})
        metadata["workspace_members"].append("wl-surprise")
        self.assert_single_error(metadata, "wl-surprise")

    def test_sqlite_outside_owners_fails(self):
        metadata = document()
        add_direct(metadata, "wl-platform", "rusqlite")
        errors = architecture.check_metadata(metadata)
        self.assertTrue(any("wl-platform: SQLite" in error for error in errors), errors)


class AdapterClosureRules(unittest.TestCase):
    """GUI, CLI and MCP link no Typst compiler or WebAssembly engine (FR-12)."""

    ADAPTERS = ("wordledger", "wordledger-cli", "wordledger-mcp")

    def test_adapters_cover_every_graphical_and_external_executable(self):
        self.assertEqual(set(architecture.COMPILER_FREE_CRATES), set(self.ADAPTERS))

    def test_compiler_crate_in_an_adapter_closure_fails(self):
        for adapter in self.ADAPTERS:
            for crate in ("typst", "typst-render", "typst-pdf", "wasmi", "wasmi_core"):
                with self.subTest(adapter=adapter, crate=crate):
                    metadata = document()
                    add_resolved(metadata, "wl-backend-local", crate)
                    errors = architecture.check_metadata(metadata)
                    self.assertTrue(
                        any(error.startswith(f"{adapter}: banned transitive dependency {crate} ")
                            and f"{adapter} -> wl-backend-local -> {crate}" in error
                            for error in errors),
                        errors,
                    )

    def test_sample_gui_closure_containing_typst_fails(self):
        metadata = document()
        add_resolved(metadata, "wl-backend-local", "typst")
        errors = architecture.check_metadata(metadata)
        self.assertTrue(any(error.startswith("wordledger: ") and "typst" in error for error in errors))

    def test_parser_crates_are_not_a_compiler(self):
        for crate in ("typst-syntax", "typst-timing", "typst-utils"):
            with self.subTest(crate=crate):
                metadata = document()
                add_resolved(metadata, "wl-documents", crate)
                self.assertEqual(architecture.check_metadata(metadata), [])

    def test_crate_that_only_resembles_a_compiler_name_passes(self):
        metadata = document()
        add_resolved(metadata, "wl-backend-local", "typstry")
        add_resolved(metadata, "wl-backend-local", "wasm-bindgen")
        self.assertEqual(architecture.check_metadata(metadata), [])

    def test_the_worker_may_link_the_compiler(self):
        metadata = document()
        for crate in ("typst", "typst-render", "wasmi"):
            add_resolved(metadata, "wordledger-render-worker", crate)
        self.assertEqual(architecture.check_metadata(metadata), [])


class WorkerClosureRules(unittest.TestCase):
    """The render worker has no persistence or network edge (AD-09, NFR-M5-05)."""

    def test_persistence_or_network_crate_in_the_worker_closure_fails(self):
        for crate in ("rusqlite", "libsqlite3-sys", "tokio", "mio", "socket2", "hyper",
                      "reqwest", "ureq", "openssl", "rustls", "native-tls"):
            with self.subTest(crate=crate):
                metadata = document()
                add_resolved(metadata, "wl-documents", crate)
                errors = architecture.check_metadata(metadata)
                self.assertTrue(
                    any(error.startswith("wordledger-render-worker: banned transitive dependency "
                                         + crate) for error in errors),
                    errors,
                )

    def test_a_workspace_persistence_edge_from_the_worker_fails(self):
        metadata = document()
        add_direct(metadata, "wordledger-render-worker", "wl-persistence")
        errors = architecture.check_metadata(metadata)
        self.assertTrue(any("wordledger-render-worker: unexpected internal edges" in e for e in errors))

    def test_a_dev_dependency_of_the_worker_is_exempt(self):
        metadata = document()
        add_resolved(metadata, "wordledger-render-worker", "tokio", "dev")
        self.assertEqual(architecture.check_metadata(metadata), [])


def inventory_text(rows, heading=architecture.INVENTORY_CRATES_HEADING):
    lines = [heading, "", "| Crate | Version | Licence | Role |", "| --- | --- | --- | --- |"]
    rows = FIXTURE_ROWS + tuple(rows)
    lines += [f"| {name} | {version} | {licence} | worker |" for name, version, licence in rows]
    return "\n".join(lines) + "\n\n" + SECTIONS


ADDED_TABLE = "| Crate | Version | Licence | Role |\n| --- | --- | --- | --- |\n"
SECTIONS = (
    f"{architecture.INVENTORY_ADDED_HEADING}\n\n{ADDED_TABLE}\n"
    f"{architecture.INVENTORY_FONTS_HEADING}\n\n| Font | Files | Licence | Source |\n| --- | --- | --- | --- |\n"
    "| Libertinus Serif | LibertinusSerif-*.otf | OFL-1.1 | typst-assets 0.14.2 |\n\n"
    f"{architecture.INVENTORY_ASSETS_HEADING}\n\n| Asset | Where | Licence | Source |\n| --- | --- | --- | --- |\n"
    "| ICC profiles | typst-assets | CC0-1.0 | typst-assets 0.14.2 |\n"
)


# The synthetic third-party crates of document(), linked by the worker so that only the
# crate under test is a difference.
FIXTURE_ROWS = tuple(
    sorted({(entry, "1.0.0", "MIT") for names in EXTERNAL.values() for entry in names}))


def inventoried_document():
    metadata = document()
    for name, version, licence in FIXTURE_ROWS:
        add_resolved(metadata, "wordledger-render-worker", name)
        next(entry for entry in metadata["packages"] if entry["name"] == name).update(
            version=version, license=licence)
    add_resolved(metadata, "wordledger-render-worker", "typst")
    package = next(entry for entry in metadata["packages"] if entry["name"] == "typst")
    package.update(version="0.14.2", license="Apache-2.0", source="registry+x")
    return metadata


class LicenceInventoryRules(unittest.TestCase):
    ROWS = (("typst", "0.14.2", "Apache-2.0"),)

    def errors(self, rows=ROWS, metadata=None, text=None):
        return architecture.check_licence_inventory(
            metadata or inventoried_document(), text if text is not None else inventory_text(rows))

    def test_complete_inventory_passes(self):
        self.assertEqual(self.errors(), [])

    def test_crate_missing_from_the_inventory_fails(self):
        errors = self.errors(rows=())
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("typst 0.14.2", errors[0])

    def test_licence_that_differs_from_cargo_metadata_fails(self):
        errors = self.errors(rows=(("typst", "0.14.2", "MIT"),))
        self.assertTrue(any("typst" in e and "Apache-2.0" in e and "MIT" in e for e in errors), errors)

    def test_crate_without_a_declared_licence_fails(self):
        metadata = inventoried_document()
        next(entry for entry in metadata["packages"] if entry["name"] == "typst")["license"] = None
        errors = self.errors(metadata=metadata)
        self.assertTrue(any("typst" in e and "declares no licence" in e for e in errors), errors)

    def test_crate_the_worker_no_longer_links_fails(self):
        errors = self.errors(rows=self.ROWS + (("gone", "1.0.0", "MIT"),))
        self.assertTrue(any("gone" in e and "no longer" in e for e in errors), errors)

    def test_workspace_members_are_not_inventoried(self):
        errors = self.errors(rows=self.ROWS + (("wl-documents", "0.1.0", "AGPL-3.0-or-later"),))
        self.assertTrue(any("wl-documents" in e and "no longer" in e for e in errors), errors)

    def test_missing_font_or_asset_section_fails(self):
        for heading in (architecture.INVENTORY_FONTS_HEADING, architecture.INVENTORY_ASSETS_HEADING):
            with self.subTest(heading=heading):
                text = inventory_text(self.ROWS).replace(heading, "## Other")
                errors = self.errors(text=text)
                self.assertTrue(any(heading in e for e in errors), errors)

    def test_font_row_without_a_licence_fails(self):
        text = inventory_text(self.ROWS).replace("| OFL-1.1 |", "| - |")
        errors = self.errors(text=text)
        self.assertTrue(any("Libertinus" in e and "licence" in e for e in errors), errors)

    def added_document(self):
        metadata = inventoried_document()
        add_resolved(metadata, "wl-application", "pulldown-cmark")
        package = next(entry for entry in metadata["packages"] if entry["name"] == "pulldown-cmark")
        package.update(version="0.13.6", license="MIT", source="registry+x")
        return metadata

    def with_added_row(self, row):
        text = inventory_text(self.ROWS)
        marker = architecture.INVENTORY_ADDED_HEADING + "\n\n" + ADDED_TABLE
        return text.replace(marker, marker + row + "\n", 1)

    def test_an_m6_crate_outside_the_worker_must_be_inventoried(self):
        errors = self.errors(metadata=self.added_document())
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("pulldown-cmark 0.13.6", errors[0])

    def test_an_inventoried_m6_crate_passes(self):
        text = self.with_added_row("| pulldown-cmark | 0.13.6 | MIT | direct |")
        self.assertEqual(self.errors(metadata=self.added_document(), text=text), [])

    def test_an_m6_crate_with_a_different_licence_fails(self):
        text = self.with_added_row("| pulldown-cmark | 0.13.6 | Apache-2.0 | direct |")
        errors = self.errors(metadata=self.added_document(), text=text)
        self.assertTrue(any("pulldown-cmark" in e and "MIT" in e and "Apache-2.0" in e for e in errors), errors)

    def test_a_stale_m6_row_fails(self):
        text = self.with_added_row("| gone | 1.0.0 | MIT | direct |")
        errors = self.errors(text=text)
        self.assertTrue(any("gone" in e and "no longer" in e for e in errors), errors)

    def test_the_added_section_is_required(self):
        text = inventory_text(self.ROWS).replace(architecture.INVENTORY_ADDED_HEADING, "## Other")
        errors = self.errors(text=text)
        self.assertTrue(any(architecture.INVENTORY_ADDED_HEADING in e for e in errors), errors)

    def test_current_inventory_is_complete(self):
        text = (architecture.ROOT / architecture.INVENTORY).read_text(encoding="utf-8")
        self.assertEqual(
            architecture.check_licence_inventory(architecture.read_metadata(architecture.ROOT), text), [])


SAMPLE_SOURCE = """
pub const EXEMPT: &[(OperationId, Exemption)] = &[
    (OperationId::DocumentOpen, exempt(ExemptionReason::DesktopAction)),
    (OperationId::FileOpen, exempt(ExemptionReason::DesktopAction)),
];
"""


class ConformanceSampleRules(unittest.TestCase):
    """An operation has a sample or a typed exemption, never a placeholder."""

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def write(self, text):
        path = self.root / architecture.SAMPLE_SOURCE
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def test_typed_exemptions_pass(self):
        self.write(SAMPLE_SOURCE)
        self.assertEqual(architecture.check_conformance_samples(self.root), [])

    def test_an_empty_exemption_table_passes(self):
        self.write("pub const EXEMPT: &[(OperationId, Exemption)] = &[\n];\n")
        self.assertEqual(architecture.check_conformance_samples(self.root), [])

    def test_a_pending_list_is_reported(self):
        self.write(SAMPLE_SOURCE + "macro_rules! m5_pending { () => {}; }\n")
        errors = architecture.check_conformance_samples(self.root)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("placeholder", errors[0])

    def test_a_panicking_placeholder_arm_is_reported(self):
        self.write(SAMPLE_SOURCE + 'panic!("{} has no sample yet", op.code());\n')
        errors = architecture.check_conformance_samples(self.root)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("placeholder", errors[0])

    def test_an_exemption_without_its_reason_is_reported(self):
        self.write(SAMPLE_SOURCE.replace(
            "    (OperationId::FileOpen, exempt(ExemptionReason::DesktopAction)),\n",
            "    OperationId::FileOpen,\n"))
        errors = architecture.check_conformance_samples(self.root)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("OperationId::FileOpen", errors[0])

    def test_an_entry_wrapped_over_lines_passes(self):
        self.write(SAMPLE_SOURCE.replace(
            "    (OperationId::FileOpen, exempt(ExemptionReason::DesktopAction)),\n",
            "    (\n        OperationId::FileOpen,\n        exempt(ExemptionReason::DesktopAction),\n    ),\n"))
        self.assertEqual(architecture.check_conformance_samples(self.root), [])

    def test_a_source_without_the_table_fails_closed(self):
        self.write("fn sample() {}\n")
        errors = architecture.check_conformance_samples(self.root)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("cannot find the typed exemption table", errors[0])

    def test_a_missing_source_fails_closed(self):
        errors = architecture.check_conformance_samples(self.root)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("missing", errors[0])

    def test_the_repository_source_passes(self):
        self.assertEqual(architecture.check_conformance_samples(architecture.ROOT), [])


class TargetFiltering(unittest.TestCase):
    """Runs cargo on a synthetic workspace with path dependencies only."""

    def test_dependency_for_another_platform_is_still_checked(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory) / "workspace"
            write_crate(Path(directory) / "egui", "egui")
            write_crate(
                workspace, "wl-domain",
                "[workspace]\n[target.'cfg(target_os = \"macos\")'.dependencies]\n"
                'egui = { path = "../egui" }\n',
            )
            subprocess.run(
                ["cargo", "generate-lockfile", "--offline", "--quiet"],
                cwd=workspace, check=True,
            )

            metadata = architecture.read_metadata(workspace)

        self.assertNotIn("egui", [package["name"] for package in metadata["packages"]])
        errors = architecture.check_metadata(metadata)
        self.assertTrue(
            any("wl-domain" in error and "allowlist: ['egui']" in error for error in errors),
            errors,
        )


def write_crate(root, name, extra=""):
    (root / "src").mkdir(parents=True)
    (root / "src/lib.rs").write_text("", encoding="utf-8")
    (root / "Cargo.toml").write_text(
        f'[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2024"\n{extra}',
        encoding="utf-8",
    )


class SourceRules(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        for package_list in architecture.PACKAGE_LISTS:
            self.write(package_list, "wordledger wordledger-cli\n")

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def assert_clean(self):
        self.assertEqual(architecture.check_sources(self.root), [])

    def assert_single_error(self, *fragments):
        errors = architecture.check_sources(self.root)
        self.assertEqual(len(errors), 1, errors)
        for fragment in fragments:
            self.assertIn(fragment, errors[0])

    def test_clock_call_outside_platform_fails(self):
        self.write("apps/gui/src/main.rs", LATE_CALL)
        self.assert_single_error("apps/gui/src/main.rs:3", "SystemTime::now")

    def test_clock_call_in_platform_passes(self):
        self.write("crates/platform/src/lib.rs", LATE_CALL)
        self.assert_clean()

    def test_clock_call_in_test_directories_passes(self):
        for directory in ("tests", "benches", "examples"):
            self.write(f"crates/domain/{directory}/case.rs", LATE_CALL)
        self.assert_clean()

    def test_clock_call_in_out_of_line_test_module_passes(self):
        self.write("crates/backend-local/src/lib.rs", "#[cfg(test)]\nmod process_tests;\n")
        self.write("crates/backend-local/src/process_tests.rs", LATE_CALL)
        self.assert_clean()

    def test_clock_call_in_inline_test_module_passes(self):
        self.write("crates/persistence/src/lib.rs", INLINE_TEST_MODULE)
        self.assert_clean()

    def test_clock_call_after_inline_test_module_fails(self):
        self.write("crates/persistence/src/lib.rs", INLINE_TEST_MODULE + LATE_CALL)
        self.assert_single_error("crates/persistence/src/lib.rs", "SystemTime::now")

    def test_comments_and_literals_are_not_code(self):
        self.write(
            "crates/domain/src/lib.rs",
            '/* f64 /* nested */ SystemTime::now */\n// f32\nconst NAME: &str = "f64";\n'
            "fn borrow<'a>(value: &'a str) -> &'a str { value }\n",
        )
        self.assert_clean()

    def test_float_in_money_crates_fails(self):
        for crate in ("domain", "application", "fixtures", "persistence", "backup"):
            with self.subTest(crate=crate):
                path = f"crates/{crate}/src/lib.rs"
                self.write(path, "pub fn rate() -> f64 { 0.0 }\n")
                self.assert_single_error(path, "f64")
                self.write(path, "")

    def test_float_literal_suffix_fails(self):
        self.write("crates/domain/src/lib.rs", "pub const RATE: Rate = 1.5f32;\n")
        self.assert_single_error("f32")

    def test_float_in_backend_api_fails(self):
        path = "crates/backend-api/src/values.rs"
        self.write(path, "pub fn rate() -> f64 { 0.0 }\n")
        self.assert_single_error(path, "f64")

    def test_owner_only_name_in_an_external_adapter_fails(self):
        for adapter in ("cli", "mcp"):
            for name in OWNER_ONLY_NAMES:
                with self.subTest(adapter=adapter, name=name):
                    path = f"apps/{adapter}/src/main.rs"
                    self.write(path, f"use wl_backend_api::{name};\n")
                    self.assert_single_error(f"{path}:1", name)
                    self.write(path, "")

    def test_owner_only_name_in_adapter_test_code_passes(self):
        for adapter in ("cli", "mcp"):
            for name in OWNER_ONLY_NAMES:
                with self.subTest(adapter=adapter, name=name):
                    inline = f"#[cfg(test)]\nmod tests {{\n    use wl_backend_api::{name};\n}}\n"
                    self.write(f"apps/{adapter}/src/main.rs", inline)
                    self.write(f"apps/{adapter}/tests/process.rs", f"use wl_backend_api::{name};\n")
                    self.assert_clean()

    def test_owner_only_name_outside_external_adapters_passes(self):
        self.write("apps/gui/src/main.rs", "use wl_backend_local::GuiBackend;\n")
        self.assert_clean()

    def test_save_export_call_in_an_external_adapter_fails(self):
        self.write("apps/cli/src/main.rs", "fn run() {\n    backend.save_export(&r, path);\n}\n")
        self.assert_single_error("apps/cli/src/main.rs:2", "save_export")

    def test_finance_settings_in_the_gui_passes(self):
        self.write(
            "apps/gui/src/main.rs",
            "use wl_backend_api::FinanceSettingsAdmin;\nfn run() { backend.save_export(&r, p); }\n",
        )
        self.assert_clean()

    def test_owner_only_name_in_comments_literals_or_longer_names_passes(self):
        self.write(
            "apps/cli/src/main.rs",
            '// GuiBackend\nconst HELP: &str = "set_policy";\nfn reset_policy_view() {}\n',
        )
        self.assert_clean()

    def test_float_outside_money_crates_passes(self):
        self.write("apps/gui/src/main.rs", "const WIDTH: f32 = 320.0;\n")
        self.assert_clean()

    def test_database_clock_outside_authorization_ddl_fails(self):
        self.write("crates/persistence/src/store.rs", 'const SQL: &str = "SELECT CURRENT_TIMESTAMP";\n')
        self.assert_single_error("crates/persistence/src/store.rs", "CURRENT_TIMESTAMP")

    def test_database_clock_in_migration_fails(self):
        self.write(
            "crates/persistence/migrations/0001.sql",
            "-- CURRENT_TIMESTAMP\nCREATE TABLE t(at TEXT DEFAULT current_timestamp);\n",
        )
        self.assert_single_error("0001.sql:2", "current_timestamp")

    def test_authorization_ddl_default_is_the_only_exception(self):
        path = "crates/authorization/src/lib.rs"
        self.write(path, 'const DDL: &str = "at TEXT DEFAULT CURRENT_TIMESTAMP";\n')
        self.assert_clean()
        self.write(path, 'const SQL: &str = "UPDATE t SET at = CURRENT_TIMESTAMP";\n')
        self.assert_single_error(path, "CURRENT_TIMESTAMP")

    def test_fr_i18n_02_a_sentence_in_domain_code_fails_with_file_and_line(self):
        path = "crates/domain/src/lib.rs"
        self.write(path, 'fn a() {}\nconst MESSAGE: &str = "Invoice not found";\n')
        self.assert_single_error(f"{path}:2:", "Invoice not found")

    def test_fr_i18n_02_a_sentence_in_persistence_code_fails(self):
        path = "crates/persistence/src/repo.rs"
        self.write(path, 'fn a() -> String { "Cannot open the file".into() }\n')
        self.assert_single_error(f"{path}:1:", "Cannot open the file")

    def test_fr_i18n_02_sql_text_is_not_a_sentence(self):
        self.write("crates/persistence/src/repo.rs", 'const Q: &str = "SELECT id FROM job";\n')
        self.assert_clean()

    def test_fr_i18n_02_identifiers_and_single_words_are_not_sentences(self):
        self.write("crates/domain/src/lib.rs", 'const A: &str = "Invoice";\nconst B: &str = "job.created";\n')
        self.assert_clean()

    def test_fr_i18n_02_an_allowlisted_literal_with_a_reason_passes(self):
        path = "crates/domain/src/lib.rs"
        self.write(path, 'const A: &str = "Technical text here";\n')
        allowed = {"crates/domain/src/": "wire format, never shown"}
        with unittest.mock.patch.object(architecture, "SENTENCE_ALLOWLIST", allowed):
            self.assert_clean()

    def test_fr_i18n_02_an_allowlist_entry_without_a_reason_fails(self):
        path = "crates/domain/src/lib.rs"
        self.write(path, 'const A: &str = "Technical text here";\n')
        with unittest.mock.patch.object(architecture, "SENTENCE_ALLOWLIST", {"crates/domain/src/": " "}):
            errors = architecture.check_sources(self.root)
        self.assertEqual(len(errors), 2, errors)
        self.assertTrue(any("has no reason" in error for error in errors), errors)
        self.assertTrue(any("Technical text here" in error for error in errors), errors)

    def test_fr_i18n_02_every_real_allowlist_entry_states_a_reason(self):
        self.assertEqual(architecture.check_sentence_allowlist(), [])

    def test_fr_i18n_02_a_sentence_inside_cfg_test_passes(self):
        self.write(
            "crates/domain/src/lib.rs",
            '#[cfg(test)]\nmod tests {\n    const A: &str = "Invoice not found";\n}\n',
        )
        self.assert_clean()

    def test_fr_i18n_02_a_sentence_in_a_comment_passes(self):
        self.write("crates/domain/src/lib.rs", '// "Invoice not found"\nfn a() {}\n')
        self.assert_clean()

    def test_fr_i18n_02_a_sentence_in_another_crate_passes(self):
        self.write("crates/application/src/lib.rs", 'const A: &str = "Invoice not found";\n')
        self.assert_clean()

    def test_diagnostics_in_a_package_list_fails(self):
        for package_list in architecture.PACKAGE_LISTS:
            with self.subTest(package_list=package_list):
                self.write(package_list, "wordledger-diagnostics\n")
                self.assert_single_error(package_list, "wordledger-diagnostics")
                self.write(package_list, "wordledger\n")

    def test_missing_package_list_fails(self):
        (self.root / architecture.PACKAGE_LISTS[0]).unlink()
        self.assert_single_error(architecture.PACKAGE_LISTS[0], "missing")

# A literal copy of the spec list (AD-46), so that dropping a ban from the check fails here.
NETWORK_CRATE_NAMES = (
    "reqwest", "hyper", "h2", "rustls", "native-tls", "openssl", "ureq", "socket2",
)


class FrArch05DependencyRules(unittest.TestCase):
    """AD-46: the M6 crate edges, their allowlists and the network-crate ban (FR-20)."""

    def errors(self, metadata):
        return architecture.check_metadata(metadata)

    def test_fr_arch_05_the_network_ban_is_the_spec_list(self):
        self.assertEqual(set(architecture.NETWORK_CRATES), set(NETWORK_CRATE_NAMES))

    def test_fr_arch_05_a_network_crate_in_any_product_closure_fails_naming_the_crate(self):
        for crate in NETWORK_CRATE_NAMES:
            for member in ("wl-application", "wl-backend-local", "wl-tabular", "wl-migration"):
                with self.subTest(crate=crate, member=member):
                    metadata = document()
                    add_resolved(metadata, member, crate)
                    errors = self.errors(metadata)
                    self.assertTrue(
                        any(f"banned transitive dependency {crate} " in error
                            and error.startswith(f"{member}: ") for error in errors),
                        errors,
                    )

    def test_fr_arch_05_a_direct_reqwest_dependency_fails_naming_the_crate(self):
        metadata = document()
        add_direct(metadata, "wl-migration", "reqwest")
        add_resolved(metadata, "wl-migration", "reqwest")
        errors = self.errors(metadata)
        self.assertTrue(any("wl-migration" in e and "reqwest" in e for e in errors), errors)

    def test_fr_arch_05_tokio_outside_the_mcp_closure_fails(self):
        for member in ("wl-backend-local", "wl-persistence", "wl-tabular"):
            with self.subTest(member=member):
                metadata = document()
                add_resolved(metadata, member, "tokio")
                errors = self.errors(metadata)
                self.assertTrue(
                    any(e.startswith(f"{member}: banned transitive dependency tokio") for e in errors),
                    errors,
                )
                self.assertTrue(
                    any(e.startswith("wordledger-cli: banned transitive dependency tokio") for e in errors),
                    errors,
                )
                self.assertFalse(any(e.startswith("wordledger-mcp:") for e in errors), errors)

    def test_fr_arch_05_tokio_in_the_mcp_closure_alone_passes(self):
        metadata = document()
        add_direct(metadata, "wordledger-mcp", "tokio")
        add_resolved(metadata, "wordledger-mcp", "tokio")
        self.assertEqual(self.errors(metadata), [])

    def test_fr_arch_05_a_third_internal_crate_in_an_adapter_fails(self):
        for adapter in ("wordledger", "wordledger-cli", "wordledger-mcp", "wordledger-diagnostics"):
            for crate in ("wl-tabular", "wl-migration", "wl-persistence"):
                with self.subTest(adapter=adapter, crate=crate):
                    metadata = document()
                    add_direct(metadata, adapter, crate)
                    errors = self.errors(metadata)
                    self.assertTrue(
                        any(f"{adapter}: unexpected internal edges" in e and crate in e for e in errors),
                        errors,
                    )

    def test_fr_arch_05_the_ad46_edges_are_pinned(self):
        edges = architecture.EXPECTED_INTERNAL
        self.assertEqual(edges["wl-tabular"], set())
        self.assertEqual(
            edges["wl-migration"], {"wl-domain", "wl-backend-api", "wl-application", "wl-tabular"})
        self.assertIn("wl-tabular", edges["wl-persistence"])
        self.assertTrue({"wl-migration", "wl-tabular"} <= edges["wl-backend-local"])

    def test_fr_arch_05_a_missing_or_extra_ad46_edge_fails(self):
        metadata = document()
        add_direct(metadata, "wl-tabular", "wl-domain")
        self.assertTrue(any("wl-tabular: unexpected internal edges" in e for e in self.errors(metadata)))
        metadata = document()
        add_direct(metadata, "wl-application", "wl-tabular")
        self.assertTrue(any("wl-application: unexpected internal edges" in e for e in self.errors(metadata)))

    def test_fr_arch_05_tokio_own_dependencies_are_not_walked_from_the_mcp_closure(self):
        metadata = document()
        add_direct(metadata, "wordledger-mcp", "tokio")
        add_resolved(metadata, "wordledger-mcp", "tokio")
        add_resolved(metadata, "tokio", "socket2")
        errors = self.errors(metadata)
        self.assertFalse(any(e.startswith("wordledger-mcp:") for e in errors), errors)

    def test_fr_arch_05_a_network_crate_beside_tokio_in_the_mcp_closure_fails(self):
        metadata = document()
        add_resolved(metadata, "wordledger-mcp", "tokio")
        add_resolved(metadata, "wordledger-mcp", "hyper")
        errors = self.errors(metadata)
        self.assertTrue(any(e.startswith("wordledger-mcp: banned transitive dependency hyper") for e in errors), errors)

    def test_fr_arch_05_tabular_may_use_only_csv_zip_and_quick_xml(self):
        for crate in ("csv", "zip", "quick-xml"):
            with self.subTest(crate=crate):
                metadata = document()
                add_direct(metadata, "wl-tabular", crate)
                self.assertEqual(self.errors(metadata), [])

    def test_fr_arch_05_tabular_depending_on_serde_json_fails(self):
        metadata = document()
        add_direct(metadata, "wl-tabular", "serde_json")
        errors = self.errors(metadata)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("wl-tabular", errors[0])
        self.assertIn("serde_json", errors[0])

    def test_fr_arch_05_tabular_stays_off_sqlite(self):
        metadata = document()
        add_direct(metadata, "wl-tabular", "rusqlite")
        errors = self.errors(metadata)
        self.assertTrue(any("wl-tabular: SQLite" in e for e in errors), errors)

    def test_fr_arch_05_migration_may_use_serde_serde_json_and_sha2_only(self):
        for crate in ("serde", "serde_json", "sha2"):
            with self.subTest(crate=crate):
                metadata = document()
                add_direct(metadata, "wl-migration", crate)
                self.assertEqual(self.errors(metadata), [])
        metadata = document()
        add_direct(metadata, "wl-migration", "csv")
        self.assertTrue(any("wl-migration" in e and "csv" in e for e in self.errors(metadata)))

    def test_fr_arch_05_application_may_use_pulldown_cmark(self):
        metadata = document()
        add_direct(metadata, "wl-application", "pulldown-cmark")
        self.assertEqual(self.errors(metadata), [])

    def test_fr_arch_05_the_real_tree_passes(self):
        metadata = architecture.read_metadata(architecture.ROOT)
        self.assertEqual(architecture.check_metadata(metadata), [])

    def test_fr_arch_05_the_real_tree_has_the_new_crates(self):
        metadata = architecture.read_metadata(architecture.ROOT)
        members = {p["name"] for p in metadata["packages"] if p["id"] in metadata["workspace_members"]}
        self.assertIn("wl-tabular", members)


OFFLINE_SESSIONS = ("m6_proposals", "m6_views")
SESSION_PACKAGE = "wl-backend-local"


def offline_prefix():
    """The command prefix that removes the network, or None when the host forbids it."""
    for prefix in (["unshare", "-n"], ["unshare", "-rn"]):
        try:
            probe = subprocess.run(prefix + ["true"], capture_output=True, check=False)
        except FileNotFoundError:
            return None  # no unshare at all, as on Windows
        if probe.returncode == 0:
            return prefix
    return None


def session_executable(name):
    """Build the named test binary of the local backend and return its path."""
    output = subprocess.run(
        ["cargo", "test", "--locked", "--no-run", "-p", SESSION_PACKAGE, "--test", name,
         "--message-format=json"],
        cwd=architecture.ROOT, capture_output=True, encoding="utf-8", check=True,
    ).stdout
    for line in output.splitlines():
        if not line.startswith("{"):
            continue
        message = json.loads(line)
        if message.get("reason") == "compiler-artifact" and message.get("executable") \
                and message["target"]["name"] == name:
            return message["executable"]
    raise AssertionError(f"no test executable for {name}")


class FrArch05OfflineSession(unittest.TestCase):
    """The M6 workflows run through the local backend with no network (NFR-M6-16, OQ-42)."""

    def test_fr_arch_05_offline_session(self):
        prefix = offline_prefix()
        if prefix is None:
            message = "not run: unshare unavailable"
            print(message, file=sys.stderr)
            self.skipTest(message)
        interfaces = subprocess.run(
            prefix + ["cat", "/proc/net/dev"], capture_output=True, encoding="utf-8", check=True)
        names = [line.split(":")[0].strip() for line in interfaces.stdout.splitlines() if ":" in line]
        self.assertEqual(names, ["lo"], "the session must see only the loopback interface")
        for name in OFFLINE_SESSIONS:
            with self.subTest(session=name):
                executable = session_executable(name)
                result = subprocess.run(
                    prefix + [executable, "--test-threads=1"],
                    cwd=architecture.ROOT, capture_output=True, encoding="utf-8", check=False,
                )
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertRegex(result.stdout, r"test result: ok\. [1-9]\d* passed")


CJK_FONT = "apps/gui/assets/fonts/NotoSansCJKsc-Regular.otf"
CJK_LICENCE = "apps/gui/assets/fonts/NotoSansCJK-OFL.txt"
CJK_URL = "https://github.com/notofonts/noto-cjk/releases/download/Sans2.004/08_NotoSansCJKsc.zip"


class DesktopFontInventoryRules(unittest.TestCase):
    FONT_BYTES = b"synthetic font"

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        for relative, data in ((CJK_FONT, self.FONT_BYTES), (CJK_LICENCE, b"OFL")):
            (self.root / relative).parent.mkdir(parents=True, exist_ok=True)
            (self.root / relative).write_bytes(data)

    def inventory(self, licence="OFL-1.1", url=CJK_URL, digest=None):
        digest = digest or hashlib.sha256(self.FONT_BYTES).hexdigest()
        return (
            f"{architecture.INVENTORY_DESKTOP_FONTS_HEADING}\n\n"
            "| Font | Files | Licence | Source |\n| --- | --- | --- | --- |\n"
            f"| Noto Sans CJK SC | {CJK_FONT} | {licence} | {url}, font SHA-256 `{digest}` |\n"
        )

    def errors(self, text):
        return architecture.check_desktop_fonts(self.root, text)

    def assert_error(self, text, fragment):
        errors = self.errors(text)
        self.assertTrue(any(fragment in error for error in errors), errors)

    def test_complete_row_and_files_pass(self):
        self.assertEqual(self.errors(self.inventory()), [])

    def test_a_missing_font_row_fails(self):
        text = self.inventory().replace("NotoSansCJKsc-Regular.otf", "Other.otf")
        self.assert_error(text, "is not inventoried")

    def test_another_licence_fails(self):
        self.assert_error(self.inventory(licence="-"), "OFL-1.1")

    def test_a_source_without_the_release_url_fails(self):
        self.assert_error(self.inventory(url="a mirror"), "release asset URL")

    def test_a_digest_that_differs_from_the_font_fails(self):
        self.assert_error(self.inventory(digest="0" * 64), "SHA-256")

    def test_a_missing_licence_file_fails(self):
        (self.root / CJK_LICENCE).unlink()
        self.assert_error(self.inventory(), CJK_LICENCE)

    def test_a_missing_font_file_fails(self):
        (self.root / CJK_FONT).unlink()
        self.assert_error(self.inventory(), CJK_FONT)

    def test_the_repository_inventory_matches_the_committed_font(self):
        text = (architecture.ROOT / architecture.INVENTORY).read_text(encoding="utf-8")
        self.assertEqual(architecture.check_desktop_fonts(architecture.ROOT, text), [])


class ReadmeKnownIssueTests(unittest.TestCase):
    def test_fr_16_cjk_in_pdfs_and_previews_is_a_known_issue(self):
        text = (architecture.ROOT / "README.md").read_text(encoding="utf-8")
        _, found, rest = text.partition("\n## Known issues\n")
        self.assertTrue(found, "README.md has no 'Known issues' section")
        statements = rest.split("\n## ")[0].splitlines()
        self.assertTrue(
            any(all(word in line for word in ("CJK", "PDF", "preview")) for line in statements),
            statements,
        )


class RepositoryTests(unittest.TestCase):
    def test_current_sources_pass(self):
        self.assertEqual(architecture.check_sources(architecture.ROOT), [])

    def test_current_dependencies_pass(self):
        metadata = architecture.read_metadata(architecture.ROOT)
        self.assertEqual(architecture.check_metadata(metadata), [])


if __name__ == "__main__":
    unittest.main()
