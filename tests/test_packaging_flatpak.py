"""Static checks of the Flatpak packaging inputs (FR-BUILD-03).

The Flatpak build itself runs only in the CI job `flatpak`; these checks read the
manifest, metainfo, icon and desktop entry without building anything.
"""

import copy
import json
from pathlib import Path
import shutil
import subprocess
import unittest
from xml.etree import ElementTree


ROOT = Path(__file__).resolve().parents[1]
FLATPAK = ROOT / "packaging" / "flatpak"
APP_ID = "io.github.paolosantucci.WordLedger"
MANIFEST = FLATPAK / f"{APP_ID}.json"
METAINFO = FLATPAK / f"{APP_ID}.metainfo.xml"
ICON = FLATPAK / f"{APP_ID}.svg"
DESKTOP = FLATPAK / f"{APP_ID}.desktop"
ALLOWED_FINISH_ARGS = [
    "--socket=wayland",
    "--socket=fallback-x11",
    "--device=dri",
    "--share=ipc",
]
EXECUTABLES = ("wordledger", "wordledger-cli", "wordledger-mcp", "wordledger-render-worker")
DEVELOPMENT_NAME = "WordLedger (development)"
NETWORK_COMMANDS = ("curl", "wget", "git clone", "pip install", "npm install")
SVG_NAMESPACE = "{http://www.w3.org/2000/svg}"


def finish_args_errors(manifest):
    if sorted(manifest.get("finish-args", [])) != sorted(ALLOWED_FINISH_ARGS):
        return [f"finish-args must equal {ALLOWED_FINISH_ARGS}, found {manifest.get('finish-args')}"]
    return []


def source_errors(manifest):
    errors = []
    for module in manifest.get("modules", []):
        for source in module.get("sources", []):
            kind = source.get("type")
            if kind == "dir":
                path = source.get("path", "")
                if "://" in path or path.startswith("/"):
                    errors.append(f"dir source must be a relative local path: {path}")
            elif kind in ("archive", "file"):
                if not source.get("sha256"):
                    errors.append(f"{kind} source without sha256: {source}")
                if kind == "file" and "url" in source:
                    errors.append(f"file source must be local: {source}")
            else:
                errors.append(f"source type {kind!r} is not allowed offline: {source}")
    return errors


def build_command_errors(manifest):
    errors = []
    for module in manifest.get("modules", []):
        if module.get("build-options", {}).get("build-args"):
            errors.append("build-args are not allowed (network access)")
        for command in module.get("build-commands", []):
            for word in NETWORK_COMMANDS:
                if word in command:
                    errors.append(f"build command reaches the network: {command}")
    return errors


CJK_LICENCE_INSTALL = (
    "install -Dm644 apps/gui/assets/fonts/NotoSansCJK-OFL.txt "
    f"/app/share/licenses/{APP_ID}/NotoSansCJK-OFL.txt"
)


def licence_errors(manifest):
    commands = [
        command for module in manifest.get("modules", [])
        for command in module.get("build-commands", [])
    ]
    if CJK_LICENCE_INSTALL not in commands:
        return [f"the CJK font licence is not installed: {CJK_LICENCE_INSTALL}"]
    return []


def load_manifest():
    return json.loads(MANIFEST.read_text(encoding="utf-8"))


def metainfo_root():
    return ElementTree.parse(METAINFO).getroot()


class FlatpakManifestTest(unittest.TestCase):
    def test_fr_build_03_manifest(self):
        manifest = load_manifest()
        self.assertEqual(manifest["app-id"], APP_ID)
        self.assertEqual(finish_args_errors(manifest), [])
        self.assertEqual(source_errors(manifest), [])
        self.assertEqual(build_command_errors(manifest), [])

    def test_fr_build_03_manifest_builds_offline_from_vendored_crates(self):
        text = "\n".join(
            command
            for module in load_manifest()["modules"]
            for command in module["build-commands"]
        )
        self.assertIn("cargo build --offline --locked", text)
        self.assertIn("vendored-sources", text)

    def test_fr_build_03_manifest_installs_executables_metainfo_icon_and_desktop(self):
        text = "\n".join(
            command
            for module in load_manifest()["modules"]
            for command in module["build-commands"]
        )
        for name in EXECUTABLES:
            self.assertIn(f"/app/bin/{name}", text)
        self.assertIn(f"/app/share/metainfo/{APP_ID}.metainfo.xml", text)
        self.assertIn(f"/app/share/icons/hicolor/scalable/apps/{APP_ID}.svg", text)
        self.assertIn(f"/app/share/applications/{APP_ID}.desktop", text)

    def test_fr_15_manifest_installs_the_cjk_font_licence(self):
        self.assertEqual(licence_errors(load_manifest()), [])

    def test_fr_15_a_manifest_without_the_cjk_font_licence_is_rejected(self):
        manifest = load_manifest()
        for module in manifest["modules"]:
            module["build-commands"] = [
                c for c in module["build-commands"] if "NotoSansCJK-OFL" not in c
            ]
        self.assertNotEqual(licence_errors(manifest), [])

    def test_fr_build_03_network_share_is_rejected(self):
        manifest = load_manifest()
        manifest["finish-args"] = manifest["finish-args"] + ["--share=network"]
        self.assertNotEqual(finish_args_errors(manifest), [])

    def test_fr_build_03_filesystem_access_is_rejected(self):
        manifest = load_manifest()
        manifest["finish-args"] = manifest["finish-args"] + ["--filesystem=home"]
        self.assertNotEqual(finish_args_errors(manifest), [])

    def test_fr_build_03_a_missing_allowed_entry_is_rejected(self):
        manifest = load_manifest()
        manifest["finish-args"] = manifest["finish-args"][:-1]
        self.assertNotEqual(finish_args_errors(manifest), [])

    def test_fr_build_03_git_and_unchecked_url_sources_are_rejected(self):
        manifest = load_manifest()
        for source in (
            {"type": "git", "url": "https://example.invalid/x.git"},
            {"type": "archive", "url": "https://example.invalid/x.tar.gz"},
            {"type": "file", "url": "https://example.invalid/x"},
            {"type": "dir", "path": "https://example.invalid/x"},
        ):
            seeded = copy.deepcopy(manifest)
            seeded["modules"][0]["sources"].append(source)
            self.assertNotEqual(source_errors(seeded), [], source)

    def test_fr_build_03_archive_with_sha256_is_accepted(self):
        manifest = load_manifest()
        manifest["modules"][0]["sources"].append(
            {"type": "archive", "path": "vendor.tar.zst", "sha256": "0" * 64}
        )
        self.assertEqual(source_errors(manifest), [])

    def test_fr_build_03_network_build_command_is_rejected(self):
        manifest = load_manifest()
        manifest["modules"][0]["build-commands"].append("curl -O https://example.invalid/x")
        self.assertNotEqual(build_command_errors(manifest), [])


class FlatpakMetainfoTest(unittest.TestCase):
    def test_fr_build_03_metainfo_identity(self):
        root = metainfo_root()
        self.assertEqual(root.tag, "component")
        self.assertEqual(root.attrib.get("type"), "desktop-application")
        self.assertEqual(root.findtext("id"), APP_ID)
        name = root.findtext("name")
        self.assertTrue(name)
        self.assertNotEqual(name, DEVELOPMENT_NAME)
        self.assertTrue(root.findtext("summary"))
        self.assertEqual(root.find("launchable").text, f"{APP_ID}.desktop")

    def test_fr_build_03_metainfo_release_status_marker_placeholder(self):
        values = {
            value.attrib.get("key"): value.text
            for value in metainfo_root().findall("custom/value")
        }
        self.assertIn("release-status", values)
        self.assertTrue(values["release-status"])

    def test_fr_build_03_metainfo_declares_its_licences(self):
        root = metainfo_root()
        self.assertEqual(root.find("project_license").text, "AGPL-3.0-or-later")
        self.assertEqual(root.find("metadata_license").text, "CC0-1.0")

    def test_fr_build_03_metainfo_declares_no_network_dependency(self):
        text = METAINFO.read_text(encoding="utf-8")
        self.assertNotIn("http://", text.replace("http://www.w3.org", ""))

    def test_fr_build_03_appstreamcli_validate(self):
        tool = shutil.which("appstreamcli")
        if tool is None:
            self.skipTest("not run: appstreamcli is not installed")
        result = subprocess.run(
            [tool, "validate", "--no-net", str(METAINFO)],
            capture_output=True, text=True, check=False,
        )
        print(f"appstreamcli validate exit {result.returncode}\n{result.stdout}{result.stderr}")
        errors = [line for line in result.stdout.splitlines() if line.startswith("E:")]
        licence_only = all("license" in line.lower() for line in errors)
        self.assertTrue(
            result.returncode == 0 or licence_only,
            f"appstreamcli reported errors beyond the open licence decision: {errors}",
        )


class FlatpakIconAndDesktopTest(unittest.TestCase):
    def test_fr_build_03_icon_is_valid_svg(self):
        self.assertTrue(ICON.is_file())
        root = ElementTree.parse(ICON).getroot()
        self.assertEqual(root.tag, f"{SVG_NAMESPACE}svg")
        self.assertTrue(root.attrib.get("viewBox"))

    def test_fr_build_03_icon_has_no_script_or_external_reference(self):
        text = ICON.read_text(encoding="utf-8").lower()
        for forbidden in ("<script", "<image", "http://", "https://", "xlink:href", "onload"):
            if forbidden == "http://":
                text = text.replace("http://www.w3.org/2000/svg", "")
            self.assertNotIn(forbidden, text)

    def test_fr_build_03_desktop_entry_uses_the_icon(self):
        entries = dict(
            line.split("=", 1)
            for line in DESKTOP.read_text(encoding="utf-8").splitlines()
            if "=" in line
        )
        self.assertEqual(entries["Icon"], APP_ID)
        self.assertEqual(entries["Exec"], "wordledger")
        self.assertNotEqual(entries["Name"], DEVELOPMENT_NAME)


if __name__ == "__main__":
    unittest.main()
