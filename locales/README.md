# Localization

Italian is the default GUI language and English the second one; the choice is a
profile preference and never follows the OS locale. Stable machine-readable names
and error codes are not localized.

- `wordledger.pot`: template.
- `it/LC_MESSAGES/wordledger.po`, `en/LC_MESSAGES/wordledger.po`: catalogs,
  embedded in the GUI and read by `apps/gui/src/i18n`.

Each feature also owns one fragment in the same three places, so that features
do not share files: `it/LC_MESSAGES/fragments/<feature>.po`,
`en/LC_MESSAGES/fragments/<feature>.po` and `fragments/<feature>.pot`. The GUI
merges them with the files above under one text domain. A new fragment also goes
into the lists of `apps/gui/src/i18n`; the tests fail while one is missing.

To add a message, give it a new `msgctxt`, used by no other fragment, in all three files: `msgid` is the
English source, `msgstr` the text, `{name}` a placeholder. Both languages use the
plural rule `n != 1`. Check with `cargo test -p wordledger` and
`msgfmt --check -o /dev/null <file>`.

`python3 tests/check_catalogs.py` is the completeness gate (CI job `catalogs`): every
context in the shared catalog and each fragment must exist in Italian, English and
the template, unfuzzy, unobsolete, used by the GUI sources, with equal `{name}`
placeholders in every form and a non-empty Italian text. Italian texts equal to the
English source are listed for the review. The Italian pass over the dashboard, search,
calendar, time, knowledge, transfer, help and migration fragments follows the
project glossary; native Italian review: pending.

The Italian term for Job is "Lavoro" (plural "Lavori", UI canon amendment AM-17).
The gate rejects the two retired terms in any Italian text (rule `job-term`).

Formatting services are later work.
