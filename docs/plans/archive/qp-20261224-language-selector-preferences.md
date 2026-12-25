> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [QP] Language selector: out of the status footer, one combo box everywhere

**Date**: 2026-12-24
**Author**: sp-architect
**Status**: archived
**Archived-date**: 2026-12-24
**Estimated effort**: ≤2h total
**Origin**: "Move the interface language selector from the main view (status footer) to the Preferences and make it a combo box, so more languages can be added easily later." Assessment: `docs/specs/sp-20261224-language-selector-preferences-assessment/consolidated-inputs.md` (orchestrator decisions [ASSUMED, --auto] at its top).

---

## 1. Goal

The ready window offers the interface language only on the Preferences page, and the startup, recovery and overlay pages (which cannot reach Preferences) offer it through the same C18 combo box, built from one language list, in place of the C16 radios.

---

## 2. Constraints

| ID | Constraint |
|----|-----------|
| C-01 | Scope is `apps/gui` plus the `settings` catalog fragments and the catalog checker. No backend, `wl-backend-api`, persistence or `Language` enum change; no new language. |
| C-02 | The startup/recovery/overlay pages keep a language control at the top (canon V55, AM-16 "startup and recovery pages keep … the language choice at the top", I18N-01). Only the footer control is removed. |
| C-03 | A choice is still acknowledged-then-applied (FR-49): `Choice<Language>::select` → `Command::SetLanguage` → `Preference::Language` answer. No second pending/failure state in `app.rs` (guard test `fr_37_the_window_has_no_language_wait_of_its_own` stays green). |
| C-04 | `app.language.italian` / `app.language.english` keep their msgid and English msgstr (pinned by `tests/fixtures/plan-b-baseline/catalog-identity.json`); they become the combo option labels only. |
| C-05 | `catalog-identity.json` is not edited. A context whose text changes is replaced by a new context, and the old one is listed in `REMOVED_CONTEXTS` (precedent: `help.topic.settings`). |
| C-06 | Italian and English strings stay equivalent; `.pot`, `it` and `en` fragments change together (`tests/check_catalogs.py`). |
| C-07 | `docs/canon/ui-design-bible.md` is not edited. The amendment it needs (AM-16 footer sentence, "Tab runs … footer", C02 prose) is reported to the owner, not applied. |
| C-08 | C18: the combo uses a stable salt and typed values, min width 144 (`CHOICE_WIDTH`). C16 stays in the canon and in other views (backup, pricing). |
| C-09 | Out of scope (YAGNI): a shared `ALL_LANGUAGES` for the ~12 test/sweep sites that hard-code `[It, En]`, sweep reference refresh, `language_from_token`. They change when a language is actually added. |

---

## 3. Contract

### 3.1 Shared types / signatures

**Contract file**: `apps/gui/src/features/settings/preferences.rs` (existing; T-01 makes these changes. Single-task plan: no source file is written ahead of T-01.)

```rust
/// The one list of interface languages, each named in itself. Adding a
/// language to the interface is one more row here (plus its catalog).
pub(crate) const LANGUAGES: [(Language, &str); 2] = [
    (Language::It, "app.language.italian"),
    (Language::En, "app.language.english"),
];

/// C18: the interface language as a combo box, shared by the Preferences row
/// and the top of the startup, recovery and overlay pages. Disabled while a
/// write is pending; returns the value asked for (the shown one when nothing
/// is chosen). The caller calls `choice.select(..)` and sends
/// `Command::SetLanguage`, exactly as today.
pub(crate) fn language_combo(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash,
    choice: &Choice<Language>,
    label: egui::Id,
    texts: &'static Catalog,
) -> Language;

/// Unchanged body; visibility widened from private to pub(crate) so that the
/// startup header shows a refused write the same way as the page.
pub(crate) fn show_failure(
    ui: &mut egui::Ui,
    context: &'static str,
    failure: Option<Failure>,
    texts: &'static Catalog,
);
```

Internals (not shared, listed so the extraction is unambiguous): the `ComboBox` body of `choice_row` moves into a private generic `fn combo<T: Copy + PartialEq>(ui, salt: impl Hash, choice: &Choice<T>, options: &[(T, &'static str)], label: egui::Id, texts) -> T`; `choice_row` and `language_combo` both call it. The Preferences row keeps salt `("settings", "preferences", "language")`; the startup header uses salt `"app-language"`.

Catalog contract (set `settings`):

| Context | Status | en msgid = msgstr | it msgstr |
|---|---|---|---|
| `settings.preferences.language_note` | removed; add to `REMOVED_CONTEXTS` | — | — |
| `settings.preferences.language_place` | new | "The interface language is chosen in Preferences, or at the top of the startup and recovery pages. It is stored now and applies in full after the application is restarted." | "La lingua dell'interfaccia si sceglie in Preferenze, oppure in alto nelle pagine di avvio e di recupero. Viene salvata subito e si applica per intero dopo il riavvio dell'applicazione." |
| `settings.preferences.language` | reused as the visible label of the startup combo | unchanged | unchanged |

### 3.2 File boundaries

| Task | Owns (create/modify) | Reads (no modify) |
|------|---------------------|-------------------|
| T-01 | `apps/gui/src/features/settings/preferences.rs`, `apps/gui/src/features/settings/preferences_tests.rs`, `apps/gui/src/app.rs`, `apps/gui/src/acceptance_m6_tests.rs`, `locales/fragments/settings.pot`, `locales/it/LC_MESSAGES/fragments/settings.po`, `locales/en/LC_MESSAGES/fragments/settings.po`, `tests/check_catalogs.py` (`REMOVED_CONTEXTS`), `tests/test_check_catalogs.py` (l.325 pin of `REMOVED_CONTEXTS`) | `docs/canon/ui-design-bible.md` (C02, C16, C18, C55, V55, AM-16), `tests/fixtures/plan-b-baseline/catalog-identity.json`, `apps/gui/src/acceptance_tests.rs`, `apps/gui/src/startup_view.rs`, `apps/gui/src/shell/shell_tests.rs`, `apps/gui/src/layout_tests/audit.rs` |

---

## 4. Tasks

<!-- Single task: every change meets in `Choice<Language>`, `preferences.rs` and `app.rs`;
     the catalog change is consumed by the same file. No zero-overlap split exists. -->

### T-01 — Remove the footer radios; one C18 language combo for Preferences and the startup header

**Agent**: egui-engineer
**Owns**: see §3.2 T-01
**Reads**: see §3.2 T-01
**Contract refs**: §3.1 `LANGUAGES`, `language_combo`, `show_failure`, catalog contract
**Tech context**: Rust egui/eframe widget (immediate-mode, accesskit-driven tests) + gettext catalog fragments

**Failing test first**:
```
// File: apps/gui/src/features/settings/preferences_tests.rs
// (replace fr_37_the_page_and_the_footer_share_one_language and
//  fr_37_a_footer_choice_shows_on_the_page_and_a_refusal_keeps_both)

// Test name: fr_37_the_ready_window_chooses_the_language_on_the_preferences_page_only
// Setup: Window::new(); receive(ready(None)); leave(Leave::To(Route::Home)); settle()
// Act/Assert 1: no accesskit node with role RadioButton named "Italiano" or "English";
//   no ComboBox named "Lingua dell'interfaccia" (the footer has no language control).
// Act: open Preferences as Window::preferences() does; choose("Lingua dell'interfaccia", "English")
// Assert: language_commands() == [Language::En]; disabled("Lingua dell'interfaccia", ComboBox);
//   app.language == Language::It; then receive Preference::Language(En, Ok(()))
//   → app.language == En, selected("Interface language") == "English", no further commands.

// Test name: fr_37_a_startup_choice_shows_on_the_page_and_a_refusal_keeps_it
// Setup: Window::new() and settle() without the ready event (the startup page is drawn,
//   app.rs `ui` non-ready branch).
// Assert: a ComboBox named "Lingua dell'interfaccia" exists; no RadioButton named "English".
// Act: choose("Lingua dell'interfaccia", "English"); receive Preference::Language(En, Err(refusal()))
// Assert: language_commands() == [Language::En]; selected("Lingua dell'interfaccia") == "Italiano";
//   shows("Impossibile salvare la lingua").
// Act: choose(.., "English") again; receive Preference::Language(En, Ok(())); receive(ready(None));
//   open Preferences.
// Assert: selected("Interface language") == "English" (one Choice<Language> behind both combos).

// Test name: fr_37_the_settings_note_names_preferences_as_the_place_of_the_language
// Setup: ready Italian window on Route::Settings.
// Assert: shows("La lingua dell'interfaccia si sceglie in Preferenze");
//   !shows("in alto nella finestra").

// File: apps/gui/src/acceptance_m6_tests.rs
// change_the_language(window): go(Route::Settings); press("settings.preferences.open");
//   open the combo named tr("settings.preferences.language") and pick the option
//   tr(<app.language.* of other(window.language)>) with the harness's combo interaction.
// Assert (unchanged, in fr_ux_01_keyboard_workflows): world.log == ["set_language"];
//   app.language == other(language). Fails today: the radios are no longer pressed from
//   the footer path once the footer is gone; must pass through Preferences.
```

**Then implement**:
Extract the C18 combo body of `choice_row` into the shared helper of §3.1 and use it for the Preferences row and for `App::show_language`, which keeps its place at the top of the non-ready branch of `App::ui` but draws the `settings.preferences.language` label and the combo instead of the radios, with the failure through `show_failure`. Remove `self.show_language(ui)` and the dangling `ui.add_space(24.0)` after "last verified" from `show_status`; update the doc comments that name the footer (`show_status`, `show_language`, `LANGUAGES`, the module doc of `preferences.rs`, `adopt_language`) and rename `the_footer_selector_shows_the_language_the_sweep_draws_in` to `the_preferences_combo_shows_the_language_the_sweep_draws_in`. Replace `settings.preferences.language_note` by `settings.preferences.language_place` per the §3.1 catalog contract in `.pot`/`it`/`en`, and add the old context to `REMOVED_CONTEXTS` and its pin in `test_check_catalogs.py`.

**Done when**:
- [x] Failing test exists
- [x] Test passes
- [x] No files outside "Owns" modified
- [x] Types match §3.1 exactly
- [x] `fr_37_the_window_has_no_language_wait_of_its_own`, `startup_view` layout tests (`every_startup_action_is_inside_the_window`, `the_startup_scene_has_no_layout_violation`), `shell_tests` footer assertions at Min width and `layout_tests` audits still pass
- [x] UI compliance — every token, component anatomy, interactive state, motion value, and accessibility minimum touched by this task traces to `${docs-root}/canon/ui-design-bible.md`, or is recorded as a `<!-- CANON GAP: ... -->`. (Advisory if the canon file is absent.) Here: C18 `ComboBox/disabled-while-pending`, C18 min width 144 and stable salt, combo labelled by its visible C55/startup label; the footer (C02) keeps backup health, database kind and last verified only. Record `<!-- CANON GAP: AM-16 still lists the language choice in the status footer and "Tab runs … footer" through it; owner amendment pending (C-07) -->` next to `show_status`.

---

## 5. Execution Order

```
┌─────────┐
│  T-01   │   ← single task (no parallel tasks, no integration task)
└─────────┘
```

---

## 6. Verification

Run from the repository root, in this order:

1. Format — `cargo fmt --all -- --check`
2. Lint — `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. Type-check — `cargo check --workspace --all-targets --locked`
4. Scoped tests — `cargo test --locked -p wordledger preferences` · `cargo test --locked -p wordledger fr_ux_01_keyboard_workflows` · `cargo test --locked -p wordledger startup_view` · `cargo test --locked -p wordledger the_preferences_combo_shows_the_language_the_sweep_draws_in` · `python3 tests/check_catalogs.py --identity` · `python3 -m unittest tests/test_check_catalogs.py` · `python3 -m unittest tests.test_plan_b_regression.Catalogs`
5. Full suite — `cargo test --locked -p wordledger`, then `python3 scripts/ci/test_shards.py core` (CI shard runner; add `heavy-a` / `heavy-b` if time allows, or report them as pending)

Note: the GUI package is `wordledger` (`apps/gui/Cargo.toml`), not `wl-gui` as the assessment wrote.

---

## 7. Preflight Checklist

- [x] §3.1 contract is complete — no TBDs
- [x] §3.1 contract file path is specified and file exists (or will be created by T-01) — `preferences.rs` exists; T-01 adds the helper
- [x] §3.2 file boundaries have zero overlap between parallel tasks — single task
- [x] Each task references its contract types explicitly
- [x] Failing tests are specified precisely enough for an agent to write them without guessing
- [x] Integration task exists if ≥2 parallel tasks are defined — n/a, one task

---

## 8. Plan Changes

- 2026-12-24 | — | note | Spec gap: `docs/canon/spec/` does not exist, so this user-visible change (language control leaves the footer; startup radios become a combo) has no spec slice to carry a delta. §9 omitted; the owner should record it when the spec canon is bootstrapped.
- 2026-12-24 | — | note | UI canon amendment needed (not applied, C-07): AM-16 footer sentence and "Tab runs sidebar, header, page, footer", V55 "Interface language" now a C18 combo. Report to the owner.
- 2026-12-24 | T-01 | deviation | Two `fr_i18n_01_*` tests clicked the startup radios and now drive the combo (file in Owns). The startup test sends a `Loaded` event with `language: Some(En)` instead of `ready(None)`, which resets Italian.
- 2026-12-24 | — | verification | fmt, clippy -D warnings, check, `-p wordledger` (1465 passed, 2 ignored), `test_shards.py core` (3825 passed), catalog checks: pass. heavy-a / heavy-b not run.
