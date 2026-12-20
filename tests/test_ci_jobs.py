"""The CI workflow defines the packaging, native and offline jobs of spec 5.5 (FR-104).

Nothing here runs a job: the workflow is read as text, the helper scripts are
syntax-checked, and every job stays PARTIAL until a CI run exists. PyYAML is not
required; a small reader of the block structure that ci.yml uses is enough, and
PyYAML additionally parses the file when it is installed.
"""

import copy
from pathlib import Path
import re
import shutil
import subprocess
import unittest


ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = ROOT / ".github" / "workflows"
WORKFLOW = WORKFLOWS / "ci.yml"
SCRIPTS = ROOT / "scripts" / "ci"

UBUNTU = "ubuntu-24.04"
WINDOWS = "windows-2022"
EXPECTED_RUNNERS = {
    "flatpak": {UBUNTU},
    "windows-installer": {WINDOWS},
    "packaged-gates": {WINDOWS},
    "native-perf": {UBUNTU, WINDOWS},
    "native-a11y": {UBUNTU, WINDOWS},
    "offline": {UBUNTU},
}
INSTALLER_STEPS = ["install", "session-check-it", "session-check-en", "uninstall", "data-dir-assert"]
LOCAL_CALL = re.compile(r"^    uses:\s*\./(\S+\.yml)\s*$", re.MULTILINE)
PINNED_ACTION = re.compile(r"uses:\s*[\w./-]+@[0-9a-f]{40}\b")
ANY_ACTION = re.compile(r"uses:\s*(\S+)")
STATUS_NOTE = "Evidence: PARTIAL ({job}) until a CI run exists."


def parse_jobs(text):
    """Map each job id to its runners, steps (name and body) and full text."""
    jobs, current, in_jobs = {}, None, False
    for line in text.splitlines():
        if re.match(r"^jobs:\s*$", line):
            in_jobs = True
            continue
        if in_jobs and re.match(r"^\S", line) and not line.startswith("#"):
            in_jobs = False
        if not in_jobs:
            continue
        job = re.match(r"^  ([A-Za-z0-9_-]+):\s*$", line)
        if job:
            current = jobs.setdefault(job[1], {"lines": []})
            continue
        if current is not None:
            current["lines"].append(line)
    for job in jobs.values():
        body = job["lines"]
        job["text"] = "\n".join(body)
        header = job["text"].split("\n    steps:")[0]
        job["runners"] = set(re.findall(r"(?:ubuntu|windows)-\d+(?:\.\d+)?", header))
        job["steps"] = parse_steps(body)
        inline_called_workflow(job)
    return jobs


def inline_called_workflow(job):
    """A job that calls a local reusable workflow has that workflow's jobs."""
    call = LOCAL_CALL.search(job["text"])
    if call is None:
        return
    called = parse_jobs((ROOT / call[1]).read_text(encoding="utf-8"))
    for inner in called.values():
        job["text"] += "\n" + inner["text"]
        job["runners"] |= inner["runners"]
        job["steps"] += inner["steps"]


def parse_steps(lines):
    steps, current, in_steps = [], None, False
    for line in lines:
        if line == "    steps:":
            in_steps = True
            continue
        if not in_steps:
            continue
        start = re.match(r"^      - name:\s*(.+?)\s*$", line)
        if start:
            current = {"name": start[1].strip("\"'"), "lines": []}
            steps.append(current)
        elif re.match(r"^      - ", line):
            current = {"name": None, "lines": [line]}
            steps.append(current)
        elif current is not None:
            current["lines"].append(line)
    for step in steps:
        step["text"] = "\n".join(step["lines"])
    return steps


def step_ids(job):
    """The identifier of a step is its id: value, else its name."""
    found = []
    for step in job["steps"]:
        ident = re.search(r"^\s+id:\s*(\S+)", step["text"], re.MULTILINE)
        found.append(ident[1] if ident else step["name"])
    return found


def workflow_problems(text, scripts_dir=SCRIPTS):
    problems = []
    jobs = parse_jobs(text)
    for name, runners in EXPECTED_RUNNERS.items():
        job = jobs.get(name)
        if job is None:
            problems.append(f"job {name} is missing")
            continue
        if job["runners"] != runners:
            problems.append(f"job {name} runs on {sorted(job['runners'])}, not {sorted(runners)}")
        if "actions/upload-artifact@" not in job["text"]:
            problems.append(f"job {name} uploads no artefact")
        if re.search(r"verapdf", job["text"], re.IGNORECASE):
            problems.append(f"job {name} installs veraPDF")
        if STATUS_NOTE.format(job=name) not in text:
            problems.append(f"job {name} has no PARTIAL evidence note")
    installer = jobs.get("windows-installer")
    if installer is not None:
        ids = [ident for ident in step_ids(installer) if ident in INSTALLER_STEPS]
        if ids != INSTALLER_STEPS:
            problems.append(f"windows-installer steps are {ids}, not {INSTALLER_STEPS}")
    offline = jobs.get("offline")
    if offline is not None and not re.search(r"strace\b.*-e trace=network", offline["text"] + _script_text(offline, scripts_dir)):
        problems.append("job offline does not run strace -e trace=network")
    return problems + pin_problems(text)


def pin_problems(text):
    problems = []
    for line in text.splitlines():
        action = ANY_ACTION.search(line)
        if action and not PINNED_ACTION.search(line) and not action[1].startswith("./"):
            problems.append(f"action is not pinned by commit: {action[1]}")
    return problems


def _script_text(job, scripts_dir):
    """The text of every scripts/ci file that the job runs."""
    text = ""
    for name in sorted(set(re.findall(r"scripts/ci/([\w.-]+)", job["text"]))):
        path = scripts_dir / name
        if path.is_file():
            text += path.read_text(encoding="utf-8")
    return text


def without_job(text, name):
    kept, skipping = [], False
    for line in text.splitlines():
        job = re.match(r"^  ([A-Za-z0-9_-]+):\s*$", line)
        if job:
            skipping = job[1] == name
        elif re.match(r"^\S", line):
            skipping = False
        if not skipping:
            kept.append(line)
    return "\n".join(kept) + "\n"


class CiJobTests(unittest.TestCase):
    def setUp(self):
        self.text = WORKFLOW.read_text(encoding="utf-8")

    def test_fr_build_02_ci_jobs(self):
        self.assertEqual([], workflow_problems(self.text))

    def test_fr_build_02_ci_jobs_every_workflow_is_pinned(self):
        for path in sorted(WORKFLOWS.glob("*.yml")):
            self.assertEqual([], pin_problems(path.read_text(encoding="utf-8")), path.name)

    def test_fr_build_02_ci_jobs_runners(self):
        jobs = parse_jobs(self.text)
        for name, runners in EXPECTED_RUNNERS.items():
            self.assertEqual(runners, jobs[name]["runners"], name)

    def test_fr_build_02_ci_jobs_installer_step_order(self):
        installer = parse_jobs(self.text)["windows-installer"]
        order = [ident for ident in step_ids(installer) if ident in INSTALLER_STEPS]
        self.assertEqual(INSTALLER_STEPS, order)

    def test_fr_build_02_ci_jobs_offline_runs_strace_on_the_network(self):
        offline = parse_jobs(self.text)["offline"]
        combined = offline["text"] + _script_text(offline, SCRIPTS)
        self.assertRegex(combined, r"strace\b.*-e trace=network")

    def test_fr_build_02_ci_jobs_existing_jobs_are_kept(self):
        jobs = parse_jobs(self.text)
        for name in ("native", "cross-restore", "catalogs"):
            self.assertIn(name, jobs)

    def test_fr_build_02_ci_jobs_seeded_workflow_without_offline_fails(self):
        seeded = without_job(self.text, "offline")
        self.assertNotEqual(self.text, seeded)
        self.assertIn("job offline is missing", workflow_problems(seeded))

    def test_fr_build_02_ci_jobs_seeded_without_the_installer_order_fails(self):
        seeded = self.text.replace("id: uninstall", "id: removal")
        self.assertNotEqual(self.text, seeded)
        self.assertTrue(any("windows-installer steps" in p for p in workflow_problems(seeded)))

    def test_fr_build_02_ci_jobs_seeded_without_an_artefact_fails(self):
        seeded = without_job(self.text, "offline") + (
            "\n  offline:\n    runs-on: ubuntu-24.04\n    steps:\n"
            "      - name: Run\n        run: strace -f -e trace=network true\n"
        )
        self.assertIn("job offline uploads no artefact", workflow_problems(seeded))

    def test_fr_build_02_ci_jobs_seeded_verapdf_fails(self):
        seeded = self.text.replace("scripts/ci/offline.sh", "scripts/ci/offline.sh; apt-get install verapdf", 1)
        self.assertNotEqual(self.text, seeded)
        self.assertIn("job offline installs veraPDF", workflow_problems(seeded))

    def test_fr_build_02_ci_jobs_seeded_unpinned_action_fails(self):
        seeded = re.sub(r"actions/checkout@[0-9a-f]{40}", "actions/checkout@v4", self.text, count=1)
        self.assertNotEqual(self.text, seeded)
        self.assertTrue(any("not pinned" in p for p in workflow_problems(seeded)))

    def test_fr_build_02_ci_jobs_no_script_installs_verapdf(self):
        for path in (entry for entry in SCRIPTS.glob("*") if entry.is_file()):
            self.assertNotRegex(path.read_text(encoding="utf-8"), r"(?i)verapdf", path.name)

    def test_fr_build_02_ci_jobs_referenced_scripts_exist(self):
        every = "".join(path.read_text(encoding="utf-8") for path in WORKFLOWS.glob("*.yml"))
        referenced = set(re.findall(r"scripts/ci/([\w.-]+)", every))
        self.assertTrue(referenced)
        for name in referenced:
            self.assertTrue((SCRIPTS / name).is_file(), name)

    def test_fr_build_02_ci_jobs_bash_scripts_parse(self):
        for path in sorted(SCRIPTS.glob("*.sh")):
            result = subprocess.run(["bash", "-n", str(path)], capture_output=True, text=True)
            self.assertEqual(0, result.returncode, f"{path.name}: {result.stderr}")

    @unittest.skipUnless(shutil.which("shellcheck"), "shellcheck is not installed")
    def test_fr_build_02_ci_jobs_bash_scripts_pass_shellcheck(self):
        paths = [str(path) for path in sorted(SCRIPTS.glob("*.sh"))]
        result = subprocess.run(["shellcheck", *paths], capture_output=True, text=True)
        self.assertEqual(0, result.returncode, result.stdout)

    def test_fr_build_02_ci_jobs_yaml_parses_when_available(self):
        try:
            import yaml
        except ImportError:
            self.skipTest("PyYAML is not installed")
        document = yaml.safe_load(self.text)
        self.assertTrue(set(EXPECTED_RUNNERS) <= set(document["jobs"]))

    def test_fr_build_02_ci_jobs_workflow_has_no_tabs(self):
        self.assertNotIn("\t", self.text)

    def test_fr_build_02_ci_jobs_job_copy_is_independent(self):
        jobs = parse_jobs(self.text)
        self.assertIsNot(copy.deepcopy(jobs), jobs)


class OfflineCheckTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import importlib.util

        spec = importlib.util.spec_from_file_location("offline_check", SCRIPTS / "offline_check.py")
        cls.check = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.check)

    def remote(self, *lines):
        return self.check.remote_connects(list(lines))

    def test_fr_build_02_offline_check_accepts_local_sockets(self):
        self.assertEqual([], self.remote(
            '123 connect(3, {sa_family=AF_UNIX, sun_path="/run/user/1000/bus"}, 110) = 0',
            '123 connect(4, {sa_family=AF_INET, sin_port=htons(80), sin_addr=inet_addr("127.0.0.1")}, 16) = 0',
            '123 connect(5, {sa_family=AF_INET6, sin6_port=htons(80), inet_pton(AF_INET6, "::1", &sin6_addr)}, 28) = 0',
        ))

    def test_fr_build_02_offline_check_rejects_a_remote_connect(self):
        remote = self.remote(
            '123 connect(4, {sa_family=AF_INET, sin_port=htons(443), sin_addr=inet_addr("93.184.216.34")}, 16) = -1',
            '123 connect(5, {sa_family=AF_INET6, sin6_port=htons(443), inet_pton(AF_INET6, "2001:db8::1", &sin6_addr)}, 28) = -1',
        )
        self.assertEqual(2, len(remote))

    def test_fr_build_02_offline_check_ignores_other_calls(self):
        self.assertEqual([], self.remote('123 socket(AF_INET, SOCK_STREAM, IPPROTO_TCP) = 3'))


if __name__ == "__main__":
    unittest.main()
