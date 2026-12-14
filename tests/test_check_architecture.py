"""Negative and positive self-tests for check_architecture (synthetic inputs only)."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_architecture as architecture  # noqa: E402


EXTERNAL = {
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
            self.write(package_list, "wordlegger wordlegger-cli\n")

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

    def test_diagnostics_in_a_package_list_fails(self):
        for package_list in architecture.PACKAGE_LISTS:
            with self.subTest(package_list=package_list):
                self.write(package_list, "wordlegger-diagnostics\n")
                self.assert_single_error(package_list, "wordlegger-diagnostics")
                self.write(package_list, "wordlegger\n")

    def test_missing_package_list_fails(self):
        (self.root / architecture.PACKAGE_LISTS[0]).unlink()
        self.assert_single_error(architecture.PACKAGE_LISTS[0], "missing")


class RepositoryTests(unittest.TestCase):
    def test_current_sources_pass(self):
        self.assertEqual(architecture.check_sources(architecture.ROOT), [])


if __name__ == "__main__":
    unittest.main()
