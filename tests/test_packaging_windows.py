"""The Windows installer is per-user, bilingual, marked and keeps business data."""

from pathlib import Path
import re
import tomllib
import unittest


ROOT = Path(__file__).resolve().parents[1]
INSTALLER = ROOT / "packaging" / "windows" / "wordlegger.iss"
CARGO_CONFIG = ROOT / ".cargo" / "config.toml"
WINDOWS_TARGET = "x86_64-pc-windows-msvc"
RELEASE_MARKER = "{#ReleaseStatus}"
DATA_DIRECTORY = re.compile(
    r"\{(?:userappdata|localappdata|commonappdata|userdocs)\}", re.IGNORECASE
)
REDISTRIBUTABLE = re.compile(r"vcredist|vc_redist", re.IGNORECASE)
CJK_LICENCE_ENTRY = (
    r'Source: "..\..\apps\gui\assets\fonts\NotoSansCJK-OFL.txt"; '
    r'DestDir: "{app}\licenses"; Flags: ignoreversion'
)


def sections(text):
    """Map each section name to its non-comment lines."""
    found, current = {"": []}, ""
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith(";"):
            continue
        header = re.fullmatch(r"\[(?P<name>[A-Za-z]+)\]", line)
        if header:
            current = header["name"].lower()
            found.setdefault(current, [])
        else:
            found[current].append(line)
    return found


def setup_value(parsed, key):
    for line in parsed.get("setup", []):
        name, _, value = line.partition("=")
        if name.strip().lower() == key.lower():
            return value.strip()
    return None


def installer_problems(text):
    parsed = sections(text)
    problems = []
    if setup_value(parsed, "PrivilegesRequired") != "lowest":
        problems.append("PrivilegesRequired is not lowest")
    languages = " ".join(parsed.get("languages", [])).lower()
    for language in ("italian", "english"):
        if not re.search(rf'name:\s*"{language[:2]}"|{language}', languages):
            problems.append(f"no {language} language")
    for name in ("uninstalldelete", "installdelete"):
        for line in parsed.get(name, []):
            if DATA_DIRECTORY.search(line):
                problems.append(f"[{name}] touches the data directory: {line}")
    if CJK_LICENCE_ENTRY not in parsed.get("files", []):
        problems.append("the CJK font licence is not installed")
    if REDISTRIBUTABLE.search(text):
        problems.append("a Visual C++ redistributable is referenced")
    marked = (setup_value(parsed, "OutputBaseFilename") or "") + (
        setup_value(parsed, "AppName") or ""
    )
    if RELEASE_MARKER not in marked:
        problems.append("neither AppName nor OutputBaseFilename carries the marker")
    return problems


class WindowsInstallerTests(unittest.TestCase):
    def test_fr_build_02_iss(self):
        self.assertEqual([], installer_problems(INSTALLER.read_text(encoding="utf-8")))

    def test_fr_15_iss_without_the_cjk_font_licence_is_rejected(self):
        text = INSTALLER.read_text(encoding="utf-8")
        seeded = "\n".join(l for l in text.splitlines() if "NotoSansCJK-OFL" not in l)
        self.assertIn("the CJK font licence is not installed", installer_problems(seeded))

    def test_fr_build_02_iss_requires_lowest_privileges(self):
        text = INSTALLER.read_text(encoding="utf-8")
        seeded = text.replace("PrivilegesRequired=lowest", "PrivilegesRequired=admin")
        self.assertNotEqual(text, seeded)
        self.assertIn("PrivilegesRequired is not lowest", installer_problems(seeded))

    def test_fr_build_02_iss_rejects_data_removal(self):
        seeded = (
            INSTALLER.read_text(encoding="utf-8")
            + '\n[UninstallDelete]\nType: filesandordirs; Name: "{userappdata}\\WordLegger"\n'
        )
        self.assertTrue(
            any("data directory" in problem for problem in installer_problems(seeded))
        )

    def test_fr_build_02_iss_rejects_redistributable(self):
        seeded = INSTALLER.read_text(encoding="utf-8") + '\n[Run]\nFilename: "VC_redist.x64.exe"\n'
        self.assertIn(
            "a Visual C++ redistributable is referenced", installer_problems(seeded)
        )

    def test_fr_build_02_iss_requires_marker(self):
        text = INSTALLER.read_text(encoding="utf-8")
        seeded = text.replace(RELEASE_MARKER, "")
        self.assertTrue(any("marker" in p for p in installer_problems(seeded)))

    def test_fr_build_02_cargo_links_the_c_runtime_statically(self):
        config = tomllib.loads(CARGO_CONFIG.read_text(encoding="utf-8"))
        flags = config["target"][WINDOWS_TARGET]["rustflags"]
        self.assertIn("target-feature=+crt-static", flags)
        self.assertIn("wl-check", config["alias"])


if __name__ == "__main__":
    unittest.main()
