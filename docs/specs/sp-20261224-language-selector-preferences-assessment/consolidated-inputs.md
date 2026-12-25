# Consolidated inputs

## Orchestrator decisions [ASSUMED, --auto]

- Remove the selector from the status footer only.
- Startup, recovery and overlay screens cannot reach Preferences (canon V55, I18N-01): they keep a selector, converted to the same combo box.
- One shared language list and one shared combo helper for both places. No new language, no backend changes.
- The ratified design bible is not edited; the needed amendment is reported to the owner.

# GUI review: moving the language selector to Preferences (pre-implementation)

Scope: `apps/gui`, static review only (no builds run). Canon: `docs/canon/ui-design-bible.md`.

## Summary
The Preferences combo box already exists (`features/settings/preferences.rs`, `LANGUAGES`, `choice_row`) and shares one `Choice<Language>` with the radios, so "make it a combo" is done. The real work is removal of the radios, and one of the two sites cannot simply be removed: the startup/recovery/overlay screens have no route to Preferences.

## Critical

**C1. Preferences is unreachable from startup, recovery and overlay screens.**
- `app.rs:556-575` (`ui`): when `model.is_some()` or an overlay is open, only `ui.heading` + `show_language` + the screen are drawn. `show_ready` (shell, sidebar, Settings, Preferences) is reached only when `overlay == None` and `view(..)` is `None`.
- Overlays: `Restore` (V70), `Destination` (V124), `ManualRecovery`; startup screens: blocked upgrade, damaged, too new, foreign, unavailable, first run (V55).
- Removing `show_language` at `app.rs:564` strands a user with a damaged/blocked dataset in the default Italian, while the recovery text depends on language.
- Canon: V55 requires "Italian-default language selection" (bible l.3453, row l.3462); line 13107 says "The startup and recovery pages keep the product title and the language choice at the top". I18N-01 requires a persistent explicit GUI selector. Removing it there contradicts canon, not just taste.
- The write needs no dataset: `Command::SetLanguage` goes to the profile preference store (`persistence/profile.rs:316-326`), which is why it works today in those states.
- Fix options for the spec (owner decision): (a) keep the startup/overlay selector, drop only the footer one; (b) replace startup radios with the same combo, built on a shared `language_combo(ui, &Choice<Language>, texts)` helper extracted from `choice_row`. Recommend (b): one widget, one set of tests, canon intact. Reading the request literally ("main view") the footer is the target, not startup.

**C2. Footer-driven tests will fail and must be rewritten, not deleted.**
- `acceptance_m6_tests.rs:52-59` `change_the_language` does `window.press("app.language.italian|english")` (radio). Used by the keyboard/language-switch test near l.99 (`switch.app.language == other(language)`). Re-point to Preferences (open page, choose in combo `settings.preferences.language`). Keep the assertion that the switch applies only after the store acknowledges (FR-49).
- `features/settings/preferences_tests.rs:554-594` `fr_37_the_page_and_the_footer_share_one_language`, `fr_37_a_footer_choice_shows_on_the_page...` assert `disabled("Italiano", RadioButton)`, `checked("English")`, `click("English", RadioButton)`. The second test's premise is gone; the first loses its footer half. If C1 option (b) is taken, convert these to assert startup combo and page combo stay in sync.
- `fr_37_the_window_has_no_language_wait_of_its_own` (l.596) greps `app.rs` for `language_pending`/`language_failure`: still valid, keep.
- `app.rs:1069` `the_footer_selector_shows_the_language_the_sweep_draws_in` and the `adopt_language` doc (l.901-905) name the footer; rename. `adopt_language` itself stays (sweep needs `preferences.language.current` set).

## Important

**I1. Stale and wrong user text.** `locales/*/fragments/settings.po(t)` ctx `settings.preferences.language_note`: "chosen with the selector at the top of the window" (it: "in alto nella finestra"). It is already wrong (the selector is in the footer) and becomes false after the change. Rewrite it (or drop it with `show_formats`, `preferences.rs:129`) in the `.pot`, `it` and `en` fragments together; `tests/check_catalogs.py` enforces parity. `settings.preferences.language.explanation` and `settings.language.failed` stay.

**I2. Keep `app.language.italian/english` messages.** They are the combo option labels (`LANGUAGES`, `preferences.rs:35-38`, comment "as in the status footer"). They are pinned in `tests/fixtures/plan-b-baseline/catalog-identity.json` (l.852, 860, set `wordledger`). Removing or renaming them breaks the plan-b baseline (`test_plan_b_regression.py`). Only the doc comment needs updating. Adding a language adds a new key to that fixture: confirm whether the baseline permits additions.

**I3. Layout and sweep coverage shifts.**
- Footer (`app.rs:707-735`, C02, 28 pt, `layout_tests/audit.rs:13`): the right-aligned block loses the radios; the `align::right` closure keeps only "last verified". Check the 28 pt footer and `shell_tests.rs:1543` footer-top assertions at Min width, and that `ui.add_space(24.0)` before the removed element is not left dangling.
- Startup/overlay windows (`startup_view.rs` tests, `restore_view.rs`, `layout_tests/audit.rs` `PLAIN_INSET`) change only if C1 option (b).
- Sweep (`sweep/*`, `tests/test_ui_sweep.py`): sweeps are per language token via `language_token`; screenshots of footer and startup change; refresh references. Confirm the sweep has no scene that presses the radios (grep found none outside `acceptance_m6_tests`).
- a11y: `a11y_dump_m6.rs` and `acceptance_tests.rs:879` list `RadioButton` roles generically, no language-specific dependency found. The footer previously exposed radios in Tab order ("Tab runs sidebar, header, page, footer", bible l.13107); update that sentence.

**I4. Canon text to amend.** Bible l.13107 (footer lists "the language choice"; startup keeps "the language choice at the top") and the C02/C16 prose must change with the code (owner-approved amendment process, see §14.5 for the `0.6 amendment` mechanism). V31 already lists "Interface language | C18 / finite choice", so no V31 change. C16 (radio) is still used elsewhere (backup_view, pricing_editor), so the component stays.

## Suggestion

**S1. Extract before adding.** `show_language` (app.rs:577-606) duplicates `choice_row` pending/failure/select logic. A shared helper removes the need for two UIs when a third language arrives. Two radios become unwieldy past two or three options; the combo scales.

**S2. `Choice::shown()` / `select()` are generic** and need no change for new languages.

## Every place a new `Language` variant touches
Rust enum: `crates/backend-api/src/admin.rs:179` (serde aliases `it`, `en`).
GUI:
- `i18n/mod.rs:152-159` `catalog()`: static `LazyLock` per language plus the `.po` embed (`ITALIAN`/`ENGLISH` statics; check `build.rs` for the embed list); `i18n/mod.rs:504` test loops.
- `features/settings/preferences.rs:35` `LANGUAGES` table (the only UI edit once the combo is shared), and an `app.language.<x>` message.
- `manual.rs:24-30` recovery guide match plus new `apps/gui/recovery/recovery.<x>.md`; `recovery_guide_tests.rs`.
- `sweep/plan.rs:331-341` `language_token`, `language_from_token` (hard-coded `[It, En]`), `file_name`, `tests/test_ui_sweep.py`.
- Test constants hard-coding both languages: `acceptance_tests.rs:27`, `layout_tests/bands_tests.rs:60`, `startup_view.rs:161,174`, `view_model.rs:549,689`, `layout_tests/routes_tests.rs:225`, `matrix_tests.rs` (one test fn per language), `harness_tests.rs`, `help/*_tests.rs`, `shell/keys_*_tests.rs`. Prefer one shared `ALL_LANGUAGES` derived from a single list.
- `help/topics.rs`: help texts exist per language (verify they are catalog-based).
Outside GUI (non-exhaustive but compile-breaking): `persistence/profile.rs:316-326` string codec (unknown code currently an error), `backend-local/{working_copy.rs:70, business/files.rs:90, backups.rs:213}`, `backend-api/values.rs:27`, `backend-local/document_ports.rs:155`, `application/documents/{display.rs:55-130, facts.rs:128}` (number/month formats; `documents::manifest::Language` is a separate enum). Locales: `locales/<code>/LC_MESSAGES/**`, `tests/check_catalogs.py:48` `LANGUAGES = ("it","en","pot")`.

## What was done well
- A single `Choice<T>` models stored-vs-pending state with in-flight guarding and invalidation on worker replacement; both controls share it, which is why removing one is cheap.
- Language write is acknowledged-then-applied (FR-49) with a failure row under the control; tests cover refused writes.
- A guard test (`fr_37_the_window_has_no_language_wait_of_its_own`) keeps duplicate state out of `app.rs`.

## Verdict
REQUEST CHANGES to the plan as framed: removing the startup radios (C1) is a canon-violating regression; remove the footer radios and decide the startup treatment first.

## Spec Inputs
- **Affected files:** `apps/gui/src/app.rs` (footer 707-735, `ui` 556-575, `show_language`, test 1069, `adopt_language` doc); `features/settings/preferences.rs` (extract helper, update `language_note` use at l.129); `features/settings/preferences_tests.rs` (554-594); `acceptance_m6_tests.rs` (52-59 and its user near 99); `locales/{wordledger.pot,fragments/settings.pot,it,en}` (`language_note`); `docs/canon/ui-design-bible.md` l.13107, C02/C16 text, V55; refreshed sweep images.
- **Patterns to follow:** `choice_row` + `context_of` + `LANGUAGES` table; `Choice<T>` ack-then-apply; catalog parity enforced by `tests/check_catalogs.py`; owner-approved canon amendments listed by ID in §14.5; Italian/English strings equivalent (AGENTS.md).
- **Integration constraints:** `SetLanguage` must stay available with no ready dataset; `app.language.*` keys pinned by `plan-b-baseline/catalog-identity.json`; no SQL/format logic in GUI; Preferences is only reachable from `show_ready`; footer height 28 pt and Min-width layout checks.
- **Blocking tech debt:** stale `language_note` text (says "top of window"); duplicated language UI logic in `show_language` vs `choice_row`; hard-coded `[It, En]` arrays in ~12 test/sweep sites; per-language `matrix_tests` functions; no single `ALL_LANGUAGES`.
- **Test coverage baseline:** language flow covered by `preferences_tests` (persist, refusal, load at start, share), `acceptance_m6_tests` (switch in both languages), `app.rs` adopt test, `worker.rs` tests (1457-1524), layout matrices at Min/Wide/x2 in both languages, plan-b catalog identity. Not run in this review; the author must run `cargo test -p wl-gui` scoped, `tests/check_catalogs.py` and `test_plan_b_regression.py`. No test covers language change from a startup/overlay screen beyond the radios, so C1 needs a new one.
