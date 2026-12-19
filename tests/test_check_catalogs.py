"""Self-tests for tests/check_catalogs.py (synthetic catalogs only).

One seeded defect per rule; each must fail naming the file, the context and the rule.
"""

import contextlib
import io
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

import check_catalogs as checker  # noqa: E402


HEADER = 'msgid ""\nmsgstr ""\n"Plural-Forms: nplurals=2; plural=(n != 1);\\n"\n\n'
BARE_HEADER = 'msgid ""\nmsgstr ""\n\n'


def entry(context, msgid, msgstr, plural=None, flags=""):
    """One .po entry; a plural takes (msgid_plural, [forms])."""
    lines = [flags] if flags else []
    lines.append('msgctxt "%s"' % context)
    lines.append('msgid "%s"' % msgid)
    if plural is None:
        lines.append('msgstr "%s"' % msgstr)
    else:
        lines.append('msgid_plural "%s"' % plural)
        lines += ['msgstr[%d] "%s"' % (n, form) for n, form in enumerate(msgstr)]
    return "\n".join(lines) + "\n\n"


class Tree:
    """A temporary repository: locales for one fragment and the shared catalog."""

    def __init__(self, test):
        self.directory = tempfile.TemporaryDirectory()
        test.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.write("apps/gui/src/i18n/mod.rs", 'include_str!("../../../../locales/en/LC_MESSAGES/fragments/jobs.po");\n')

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def catalogs(self, template, english, italian, source=None, fragment="jobs"):
        base = "locales/%s"
        self.write("locales/fragments/%s.pot" % fragment, HEADER + template)
        self.write("locales/en/LC_MESSAGES/fragments/%s.po" % fragment, HEADER + english)
        self.write("locales/it/LC_MESSAGES/fragments/%s.po" % fragment, HEADER + italian)
        for language in ("en", "it"):
            self.write("locales/%s/LC_MESSAGES/wordlegger.po" % language, HEADER)
        self.write("locales/wordlegger.pot", HEADER)
        if source is not None:
            self.write("apps/gui/src/features/jobs/view.rs", source)

    def run(self):
        return checker.check(self.root)


def clean_tree(test, template=None, english=None, italian=None, source=None):
    tree = Tree(test)
    template = template if template is not None else entry("jobs.title", "Jobs", "")
    english = english if english is not None else entry("jobs.title", "Jobs", "Jobs")
    italian = italian if italian is not None else entry("jobs.title", "Jobs", "Commesse")
    if source is None:
        source = 'fn view(t: &Texts) { t.tr("jobs.title"); }\n'
    tree.catalogs(template, english, italian, source)
    return tree


class CatalogGateTest(unittest.TestCase):
    def rules(self, tree):
        return {(finding.rule, finding.context) for finding in tree.run().findings}

    def test_fr_i18n_05_clean_catalogs_pass(self):
        result = clean_tree(self).run()
        self.assertEqual(result.findings, [])
        self.assertEqual(result.counts["contexts"], 1)

    def test_fr_i18n_05_message_missing_in_a_language_fails_naming_it(self):
        tree = clean_tree(
            self,
            template=entry("jobs.title", "Jobs", "") + entry("a.b", "Only", ""),
            english=entry("jobs.title", "Jobs", "Jobs") + entry("a.b", "Only", "Only"),
            source='t.tr("jobs.title"); t.tr("a.b");\n',
        )
        findings = tree.run().findings
        missing = [f for f in findings if f.rule == "missing"]
        self.assertEqual({(f.context, f.language) for f in missing}, {("a.b", "it")})
        self.assertIn("a.b", str(missing[0]))
        self.assertIn("it/LC_MESSAGES/fragments/jobs.po", str(missing[0]))

    def test_fr_i18n_05_message_only_in_english_is_named(self):
        tree = clean_tree(
            self,
            english=entry("jobs.title", "Jobs", "Jobs") + entry("a.b", "Only", "Only"),
            source='t.tr("jobs.title"); t.tr("a.b");\n',
        )
        missing = [f for f in tree.run().findings if f.rule == "missing"]
        self.assertEqual({(f.context, f.language) for f in missing}, {("a.b", "it"), ("a.b", "pot")})

    def test_fr_i18n_05_missing_placeholder_fails(self):
        tree = clean_tree(
            self,
            template=entry("jobs.count", "{count} jobs", ""),
            english=entry("jobs.count", "{count} jobs", "{count} jobs"),
            italian=entry("jobs.count", "{count} jobs", "commesse"),
            source='t.tr_args("jobs.count");\n',
        )
        self.assertIn(("placeholder-mismatch", "jobs.count"), self.rules(tree))

    def test_fr_i18n_05_extra_placeholder_fails(self):
        tree = clean_tree(
            self,
            template=entry("jobs.count", "{count} jobs", ""),
            english=entry("jobs.count", "{count} jobs", "{count} jobs"),
            italian=entry("jobs.count", "{count} jobs", "{count} {nome}"),
            source='t.tr_args("jobs.count");\n',
        )
        self.assertIn(("placeholder-mismatch", "jobs.count"), self.rules(tree))

    def test_fr_i18n_05_fuzzy_flag_fails(self):
        tree = clean_tree(
            self, italian=entry("jobs.title", "Jobs", "Commesse", flags="#, fuzzy")
        )
        self.assertIn(("fuzzy", "jobs.title"), self.rules(tree))

    def test_fr_i18n_05_fuzzy_among_other_flags_fails(self):
        tree = clean_tree(
            self, english=entry("jobs.title", "Jobs", "Jobs", flags="#, c-format, fuzzy")
        )
        self.assertIn(("fuzzy", "jobs.title"), self.rules(tree))

    def test_fr_i18n_05_obsolete_entry_fails(self):
        obsolete = '#~ msgctxt "jobs.old"\n#~ msgid "Old"\n#~ msgstr "Vecchio"\n\n'
        tree = clean_tree(
            self, italian=entry("jobs.title", "Jobs", "Commesse") + obsolete
        )
        findings = [f for f in tree.run().findings if f.rule == "obsolete"]
        self.assertEqual(len(findings), 1)
        self.assertEqual(findings[0].context, "jobs.old")

    def test_fr_i18n_05_orphan_entry_unused_in_code_fails(self):
        tree = clean_tree(
            self,
            template=entry("jobs.title", "Jobs", "") + entry("jobs.dead", "Dead", ""),
            english=entry("jobs.title", "Jobs", "Jobs") + entry("jobs.dead", "Dead", "Dead"),
            italian=entry("jobs.title", "Jobs", "Commesse") + entry("jobs.dead", "Dead", "Morto"),
        )
        self.assertIn(("orphan", "jobs.dead"), self.rules(tree))

    def test_fr_i18n_05_empty_italian_msgstr_fails(self):
        tree = clean_tree(self, italian=entry("jobs.title", "Jobs", ""))
        self.assertIn(("empty-italian", "jobs.title"), self.rules(tree))

    def test_fr_i18n_05_empty_template_msgstr_is_normal(self):
        self.assertEqual(clean_tree(self).run().findings, [])

    def test_fr_i18n_05_empty_english_msgstr_fails(self):
        tree = clean_tree(self, english=entry("jobs.title", "Jobs", ""))
        self.assertIn(("empty-english", "jobs.title"), self.rules(tree))

    def test_fr_i18n_05_plural_with_the_required_forms_passes(self):
        tree = clean_tree(
            self,
            template=entry("jobs.n", "{n} job", ["", ""], plural="{n} jobs"),
            english=entry("jobs.n", "{n} job", ["{n} job", "{n} jobs"], plural="{n} jobs"),
            italian=entry("jobs.n", "{n} job", ["{n} commessa", "{n} commesse"], plural="{n} jobs"),
            source='t.tr_plural("jobs.n", 2, &[]);\n',
        )
        self.assertEqual(tree.run().findings, [])

    def test_fr_i18n_05_plural_with_one_form_fails(self):
        tree = clean_tree(
            self,
            template=entry("jobs.n", "{n} job", ["", ""], plural="{n} jobs"),
            english=entry("jobs.n", "{n} job", ["{n} job", "{n} jobs"], plural="{n} jobs"),
            italian=entry("jobs.n", "{n} job", ["{n} commesse"], plural="{n} jobs"),
            source='t.tr_plural("jobs.n", 2, &[]);\n',
        )
        self.assertIn(("plural-forms", "jobs.n"), self.rules(tree))

    def test_fr_i18n_05_placeholder_mismatch_inside_a_plural_form_fails(self):
        tree = clean_tree(
            self,
            template=entry("jobs.n", "{n} job", ["", ""], plural="{n} jobs"),
            english=entry("jobs.n", "{n} job", ["{n} job", "{n} jobs"], plural="{n} jobs"),
            italian=entry("jobs.n", "{n} job", ["{n} commessa", "commesse"], plural="{n} jobs"),
            source='t.tr_plural("jobs.n", 2, &[]);\n',
        )
        self.assertIn(("placeholder-mismatch", "jobs.n"), self.rules(tree))

    def test_fr_i18n_05_plural_msgid_placeholders_must_match(self):
        tree = clean_tree(
            self,
            template=entry("jobs.n", "{n} job", ["", ""], plural="{count} jobs"),
            english=entry("jobs.n", "{n} job", ["{n} job", "{n} jobs"], plural="{count} jobs"),
            italian=entry("jobs.n", "{n} job", ["{n} commessa", "{n} commesse"], plural="{count} jobs"),
            source='t.tr_plural("jobs.n", 2, &[]);\n',
        )
        self.assertIn(("placeholder-mismatch", "jobs.n"), self.rules(tree))

    def test_fr_i18n_05_context_used_in_code_but_absent_from_the_template_fails(self):
        tree = clean_tree(self, source='t.tr("jobs.title"); t.tr("jobs.view.title");\n')
        findings = [f for f in tree.run().findings if f.rule == "untemplated"]
        self.assertEqual([f.context for f in findings], ["jobs.view.title"])
        self.assertIn("view.rs", str(findings[0]))

    def test_fr_i18n_05_test_code_does_not_count_as_use(self):
        tree = clean_tree(self)
        tree.write("apps/gui/src/features/jobs/view_tests.rs", 't.tr("jobs.ghost");\n')
        tree.write(
            "apps/gui/src/features/jobs/mod.rs",
            't.tr("jobs.title");\n#[cfg(test)]\nmod tests { fn f() { t.tr("jobs.ghost2"); } }\n',
        )
        self.assertEqual(tree.run().findings, [])

    def test_fr_i18n_05_a_test_only_item_does_not_hide_later_production_use(self):
        tree = clean_tree(self)
        tree.write(
            "apps/gui/src/features/jobs/mod.rs",
            '#[cfg(test)]\nfn helper() {}\nfn view() { t.tr("jobs.title"); }\n',
        )
        tree.write("apps/gui/src/features/jobs/view.rs", "fn view() {}\n")
        self.assertEqual(tree.run().findings, [])

    def test_fr_i18n_05_test_only_path_attribute_literal_is_not_a_context(self):
        tree = clean_tree(self)
        tree.write(
            "apps/gui/src/features/jobs/mod.rs",
            'fn view() { t.tr("jobs.title"); }\n#[cfg(test)]\n#[path = "harness_tests.rs"]\nmod harness_tests;\n',
        )
        self.assertEqual(tree.run().findings, [])

    def test_fr_i18n_05_dynamic_prefix_counts_as_using_its_contexts(self):
        tree = clean_tree(
            self,
            template=entry("jobs.title", "Jobs", "") + entry("field.job.name", "Name", ""),
            english=entry("jobs.title", "Jobs", "Jobs") + entry("field.job.name", "Name", "Name"),
            italian=entry("jobs.title", "Jobs", "Commesse") + entry("field.job.name", "Name", "Nome"),
            source='t.tr("jobs.title"); format!("field.{}", f.code());\n',
        )
        self.assertEqual(tree.run().findings, [])

    def test_fr_i18n_05_context_in_two_fragments_fails(self):
        tree = clean_tree(self)
        tree.catalogs(
            entry("jobs.title", "Jobs", ""),
            entry("jobs.title", "Jobs", "Jobs"),
            entry("jobs.title", "Jobs", "Commesse"),
            fragment="clients",
        )
        self.assertIn(("duplicate", "jobs.title"), self.rules(tree))

    def test_fr_i18n_05_fragment_missing_from_the_registration_fails(self):
        tree = clean_tree(self)
        tree.catalogs(
            entry("clients.title", "Clients", ""),
            entry("clients.title", "Clients", "Clients"),
            entry("clients.title", "Clients", "Clienti"),
            source='t.tr("jobs.title"); t.tr("clients.title");\n',
            fragment="clients",
        )
        findings = [f for f in tree.run().findings if f.rule == "unregistered-fragment"]
        self.assertEqual([f.context for f in findings], ["clients"])

    def test_fr_i18n_05_fragment_missing_in_a_language_directory_fails(self):
        tree = clean_tree(self)
        (tree.root / "locales/it/LC_MESSAGES/fragments/jobs.po").unlink()
        self.assertIn(("missing-file", "jobs"), self.rules(tree))

    def test_fr_i18n_05_italian_identical_to_english_is_listed_not_failed(self):
        tree = clean_tree(self, italian=entry("jobs.title", "Jobs", "Jobs"))
        result = tree.run()
        self.assertEqual(result.findings, [])
        self.assertEqual([(n.context) for n in result.review_notes], ["jobs.title"])

    def test_fr_i18n_05_unparsable_catalog_fails(self):
        tree = clean_tree(self)
        tree.write("locales/it/LC_MESSAGES/fragments/jobs.po", HEADER + 'msgid "broken\n')
        self.assertIn("parse-error", {f.rule for f in tree.run().findings})

    def test_fr_i18n_05_multiline_strings_and_escapes_are_read(self):
        text = 'msgctxt "a.b"\nmsgid ""\n"Hello "\n"{name}\\n"\nmsgstr "x"\n'
        parsed = checker.parse_po(text, "x.po")
        self.assertEqual(parsed.errors, [])
        self.assertEqual(parsed.entries[0].msgid, "Hello {name}\n")

    def test_fr_i18n_05_placeholder_set_ignores_order_and_repeats(self):
        self.assertEqual(checker.placeholders("{b} {a} {b}"), frozenset({"a", "b"}))

    def test_fr_i18n_05_main_exits_non_zero_and_writes_the_report(self):
        tree = clean_tree(self, italian=entry("jobs.title", "Jobs", ""))
        report = tree.root / "catalog-report.txt"
        with contextlib.redirect_stdout(io.StringIO()):
            code = checker.main(["--root", str(tree.root), "--report", str(report)])
        self.assertEqual(code, 1)
        self.assertIn("empty-italian", report.read_text(encoding="utf-8"))

    def test_fr_i18n_05_main_exits_zero_and_prints_the_counts(self):
        tree = clean_tree(self)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = checker.main(["--root", str(tree.root)])
        self.assertEqual(code, 0)
        self.assertIn("contexts: 1", out.getvalue())


class RealTreeTest(unittest.TestCase):
    def test_fr_i18n_05_real_catalogs_pass_the_gate(self):
        result = checker.check(checker.REPOSITORY)
        self.assertEqual([str(f) for f in result.findings], [])
        self.assertGreater(result.counts["contexts"], 50)


if __name__ == "__main__":
    unittest.main()
