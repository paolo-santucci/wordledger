# Localization

Italian is the default GUI language and English the second one; the choice is a
profile preference and never follows the OS locale. Stable machine-readable names
and error codes are not localized.

- `wordlegger.pot`: template.
- `it/LC_MESSAGES/wordlegger.po`, `en/LC_MESSAGES/wordlegger.po`: catalogs,
  embedded in the GUI and read by `apps/gui/src/i18n`.

Each feature also owns one fragment in the same three places, so that features
do not share files: `it/LC_MESSAGES/fragments/<feature>.po`,
`en/LC_MESSAGES/fragments/<feature>.po` and `fragments/<feature>.pot`. The GUI
merges them with the files above under one text domain. A new fragment also goes
into the lists of `apps/gui/src/i18n`; the tests fail while one is missing.

To add a message, give it a new `msgctxt`, used by no other fragment, in all three files: `msgid` is the
English source, `msgstr` the text, `{name}` a placeholder. Both languages use the
plural rule `n != 1`. Check with `cargo test -p wordlegger` and
`msgfmt --check -o /dev/null <file>`.

Formatting services and native Italian review are later work.
