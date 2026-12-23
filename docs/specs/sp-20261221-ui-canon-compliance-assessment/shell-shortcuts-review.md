# Shell, shortcuts and help review (Plan B pre-implementation)

Branch `ui/plan-b-canon-compliance`, HEAD 22e3d4e. Static review; nothing was run. Scope: `apps/gui/src/shell/`, `app.rs` (1002 lines), `main_view.rs`, `help/`, plus `widgets/form.rs` (commit bar, modal gate). Bible refs are to `docs/canon/ui-design-bible.md`: section 3.1 (shell), 3.3, 4.4 (keyboard map), C02-C04, C23, C31, C56. Plan A defects are assumed fixed.

## Summary

The shell is well factored: `Shell` owns routes, the V43 guard and features; `App` composes panels; modals gate keys through `form::modal_open`. Plan B shortcut work is mostly additive, but three structural problems will shape it. (1) Key handling is scattered over six files with no central registry, so the shortcuts list in help already disagrees with the code and with the bible. (2) Ctrl+N does not exist and the Feature trait has no "new record" hook. (3) Header and footer are ad-hoc (no 56pt header, no contextual action slot, language radios and a prototype "Home" page inside the shell). Test coverage of keys is good for Ctrl+S, Ctrl+W, Alt+Left, F1 and Esc in dialogs, and absent for Ctrl+N, Ctrl+F, header layout and footer at both viewports.

## Findings

### Critical

1. **Ctrl+F means the wrong thing, and Ctrl+K is outside the bible.** `shell/search_box.rs:100-108` (`jumped`) consumes Ctrl+Shift+F and Ctrl+K and focuses the global entry. Plain Ctrl+F is not handled at all. Bible 4.4 line 223 and C23 (line 650): Ctrl+F is local search, Ctrl+Shift+F global. `features/search/mod.rs:13` records this as a CANON GAP ("the task also asks for Ctrl+K"). The task says shortcuts are "only as defined by the bible", so Ctrl+K must go. Ctrl+F needs a per-list local search (the list's own search/filter field). Lists have their own text filters (clients, jobs, invoices grid bars), but none exposes a focus request. Fix: add a default method `fn focus_local_search(&mut self, _: &mut Context) -> bool { false }` to `Feature` (`features/mod.rs:122`) or a `ctx.memory().request_focus(id)` on a stable per-view id; `Shell` calls it on Ctrl+F. On a route with no local search, Ctrl+F must do nothing (not fall through to global), per the "no action if no eligible entity" wording used for Ctrl+N.

2. **Ctrl+N is not implemented anywhere.** `rg "Key::N"` finds nothing outside tests. Each list has its own New button (for example `features/jobs/model.rs:614` `start_new`) and no shared entry point. Bible 4.4 line 221. Fix: add to `Feature` `fn new_record(&mut self, _: &mut Context) -> bool { false }` (default: not eligible), implemented by each list module by calling the same intent its New button emits. Consume the key once in `Shell::navigation` next to Ctrl+W, only when `!form::modal_open` and no editor is open (Ctrl+N inside an editor of the same kind would drop the draft; decide: open a second draft via the `RecordHost`, as the strip supports multiple records, or no-op). Test: per route, Ctrl+N opens the editor or sends nothing, and never sends a write.

3. **Shortcut keys in `Shell::navigation` ignore open modals.** `shell/mod.rs:106-117` consumes Alt+Left and Ctrl+W unconditionally. `form::commit_bar` (`widgets/form.rs:280-282`) gates Ctrl+S with `modal_open`, but navigation does not, and `navigation.rs:72` reads Escape with `key_pressed`, so Esc closes the drawer behind an open modal and also reaches the modal. Task text and FR-30 require shortcuts disabled behind modals. `Shell::leave` with the guard open probably swallows a second request (`guard.request`), but Ctrl+W/Alt+Left behind a C51 confirmation or the help dialog (egui `Modal`, not the shell guard) are not covered. Fix: compute `let blocked = form::modal_open(ui) || self.guard.is_open();` once and wrap every shortcut read in one helper (see finding 5). Add tests mirroring `acceptance_m6_tests.rs:445-575` (Ctrl+S behind modals) for Ctrl+N, Ctrl+F, Ctrl+W, Alt+Left and Esc-closes-drawer.

### Important

4. **The shortcuts list is hard-coded, partial and unlocalised.** `help/view.rs:14-19` holds four entries: F1, Ctrl+S, Ctrl+W, Alt+Left, with literal English key strings. It lacks Ctrl+N, Ctrl+F, Ctrl+Shift+F, Esc, Tab/arrows and navigation. Bible 4.4 line 234: "localize key display appropriately" (Strg on German-like locales; Italian keeps Ctrl). Fix: define one `const SHORTCUTS: &[Shortcut]` (key, modifiers, catalog context) in a new `shell/keys.rs`, used by both the readers and the help dialog, so the list cannot drift. Add a test that every listed shortcut has IT and EN text (pattern at `help_tests.rs:273`, `every_flow_is_listed_with_texts`). The task asks for "a shortcuts list per the bible": keep it in the F1 dialog (C56) unless the owner wants a separate view; do not add a Preferences section for it. Also add hints to New/Save tooltips (4.4 line 234).

5. **Key handling is scattered; no single place owns it.** Readers: `shell/mod.rs:106` (Alt+Left, Ctrl+W), `shell/search_box.rs:100`, `widgets/form.rs:280` (Ctrl+S, inside the widget), `help/mod.rs:125` (F1), `shell/navigation.rs:72` (Esc), `features/quotes/view_record.rs:258` (Esc, consume), `widgets/grid/view_bar.rs:441` (Esc). Different styles: `consume_key`, `key_pressed`. Adding three more shortcuts in the same style spreads the modal check further. Fix: one `shell/keys.rs` with `fn read(ui) -> Option<Shortcut>` that returns at most one shortcut per frame, applies the modal gate once, skips when a text edit has focus for non-modified keys, and is the only module calling `consume_key` for global keys. Keep Ctrl+S in `commit_bar` (it needs the dirty/saving state) but route its gate through the same helper.

6. **Esc semantics are inconsistent with bible 4.4 line 231.** "Clear search when appropriate, never discard a dirty draft silently." Today Esc in the global entry closes the results (`search_box.rs:130`, `search.close()`), but does not clear the text; in a list it does nothing except closing a grid bar popup. Decide and test per context: modal -> close (exists), popup/drawer -> close, focused search entry -> clear then blur, else nothing. Esc must not trigger Cancel in an editor with a dirty draft (check `form::editor` has no Esc binding; none found).

7. **Header is not the C03 header.** `Shell::header` (`shell/mod.rs:121-134`) is a `ui.horizontal` with a heading, a right-aligned search and 8pt gaps around a separator, drawn inside the scrolling content frame (`app.rs:665-668`). C03 and 3.1 ask for a 56pt route header (C01 geometry, line 438), contextual action (primary New) and global search, which "must not disappear during long forms". The contextual action is currently drawn by each feature below the header, so Ctrl+N has no visible partner. The header scrolls? `show_body` draws header, then `show_jobs`, then route, outside any ScrollArea, so it stays fixed; good, but at 900 wide, a 280pt entry plus label plus a long Italian title has no wrap or overflow rule. Fix: draw the header in a `TopBottomPanel::top` of fixed 56pt height, give it a slot for the contextual action supplied by `Feature` (`fn header_action(&self) -> Option<Action>`), shrink `ENTRY_WIDTH` (280) at content width < 960, and add a headless test at 900x640 and 1440x900 that every header widget rect lies inside the header rect with Italian text.

8. **Footer carries prototype and unrelated material.** `app.rs:680-711` (`show_status`) holds the language radio buttons (`show_language`, also reused at the top of startup pages `app.rs:547`), a plain "database" label and an RFC 3339 timestamp (`last_verified_at.to_rfc3339()`, machine format; bible C02 line 438 "compact profile/backup status footer", 28pt). The task moves language into Preferences, so `show_language` must be removed from the footer and the startup/overlay header must keep an equivalent (startup has no Preferences). Format the timestamp with the user's format region (`Preference::FormatRegion` exists, `app.rs:592`). Test the footer at both viewports with long Italian text; today `ui.horizontal_centered` with a right-aligned block has no overflow rule, so the left and right groups can overlap at 900.

9. **Home route is the "external access policy" screen (`main_view.rs`).** `Route::Home` (`routes.rs:9`, title `app.page.home`) shows `show_main`: policies for CLI and MCP, a limitation note and Retry (`main_view.rs:115`). Heading is a hard-coded interface label ("CLI", "MCP", `:72-77`, not translated, acceptable as proper nouns). Plan B says "remove prototype material". Home next to Dashboard (`Route::Dashboard`, V44) is likely the duplicate; the bible shell (section 3.2) has no "Home". Decision for the owner: move policy controls into Preferences or a "External access" row group and drop Home, or keep. Either way, keep the confirmation flow (`show_confirmation`, `main_view.rs:229`) and its tests; they are the fail-closed policy UI. Do not touch `PolicyView` semantics. Also `Route::Home` is `#[default]` (`routes.rs:9`) and is used by `Routes::default`, tests (`shell_tests.rs:1004`) and `help/topics.rs`; retargeting the default needs those updated.

10. **Preferences does not exist as a route, and app-level preference handling lives in `App`.** `Route::Settings` (`routes.rs`, `settings.title`) is a large module (business profile, numbering, folders, formats) in `features/settings`. Language state is in `App` (`language`, `language_pending`, `language_failure`, `app.rs:75-79`, `preference()` at `:578`); theme is not handled in the shell at all (see `preferences-i18n-lavoro-review.md`). A minimal Preferences view needs these three fields reachable from a `Feature`, but `Context` (`features/mod.rs`) only emits `Command`s. Fix: extract language state into a small `app_preferences.rs` struct owned by `App` and pass `&AppPreferences` plus intents through `Context`, instead of adding another `Preference` arm and field to `App`. Reuse the existing `Command::SetLanguage` path; do not add a second storage path.

11. **`app.rs` is 1002 lines with mixed responsibilities** (startup, overlays, worker spawn, job dispatch, shell composition, preferences, close guard). `show_ready`, `show_body`, `show_status` and the new header/footer panels belong in `shell/frame.rs`. Moving them first (a mechanical refactor with the tests unchanged) keeps the Plan B diff reviewable. `show_status` (~30 lines) and `show_feature` (~22) exceed the 20-line guide; split on extraction.

### Suggestion

12. **Footer reserved by hand.** `show_ready` (`app.rs:638-652`) splits the rect with `split_top_bottom_at_y` and `scope_builder` to keep Tab order (comment explains). Valid, but `TopBottomPanel::bottom` drawn last does the same in egui 0.3x and removes manual geometry; verify Tab order in a test before switching, or leave as is.
13. **Nav row and magic numbers.** `navigation.rs` carries local constants (`NAVIGATION_ROW`, `ICON_INSET`, 8.0/12.0 literal gaps in `brand`); `HEADER_GAP` 8.0 in `mod.rs`. Move to `widgets/metrics.rs` with the 56pt header height and 4pt/8pt scale from section 2.
14. **Drawer vs. rail below 1040.** `EXPANDED_NAVIGATION = 1040` (`metrics.rs:21`) matches bible 3.1; the 1040-1279 "user-collapsible" row has no collapse control (sidebar is fixed 216 above 1040). Not required by the task; note as a gap.
15. **Global key checks every frame call `input_mut` three times** (`navigation`, `jumped`, F1). Negligible; fold into finding 5.

## What was done well

- `form::modal_open` plus `set_shell_modal` (`widgets/form.rs:253-266`) is a sound pattern: it covers egui modals and the pending shell guard, and has real tests (`acceptance_m6_tests.rs:445-575`). Extend it rather than inventing another gate.
- The guard is typed (`Leave` enum, `Shell::leave`/`arrive`) and every exit (route, back, close, record, editor) goes through it, with 34 shell tests including Tab order, Enter-never-discards, Esc-keeps and strip behaviour.
- Navigation keeps accessible names clean (icons painted in padding, `widget_info` labels) and reachability of every module by Tab and Enter is tested at 900 wide (`acceptance_tests.rs:25`, `:1028`, `:2061`).

## Verdict (assessment only)

Plan B shell work is feasible without redesign. Resolve findings 1-3 first: they fix the shortcut contract the whole feature is judged by.

## Spec Inputs

**Affected components and files**
- `apps/gui/src/shell/mod.rs` (navigation(), header(), leave/arrive), `shell/search_box.rs` (jumped), `shell/navigation.rs` (Esc), new `shell/keys.rs`.
- `apps/gui/src/app.rs` (show_ready, show_body, show_status, show_language, preference), `main_view.rs` (Home/policies), `widgets/form.rs` (commit_bar, modal_open), `widgets/metrics.rs`.
- `apps/gui/src/help/view.rs` (SHORTCUTS), `help/mod.rs` (F1), `features/mod.rs` (Feature trait), every list module's New intent, `features/search/mod.rs:13` (CANON GAP note to resolve).
- Catalogs: `apps/gui/locales/it/LC_MESSAGES/wordledger.po` and `fragments/`, `wordledger.pot` (shortcut texts, header action labels).

**Patterns to follow**
- Typed intents (`Leave`, `Commit`, `DialogAction`); views only draw and report. Shortcut = typed intent into the same path as the button.
- Modal gate via `form::modal_open`; consume a key only when it will be acted on (comment at `form.rs:271`).
- Test through `acceptance_tests.rs` window helper (`window.key(Key, Modifiers)`) and `shell_tests.rs` frame helpers; assert on emitted `Command`s, not pixels.
- Catalog contexts, never literal text; IT and EN added together (AGENTS.md).

**Anti-patterns**
- A new `consume_key` call inside a view (as `quotes/view_record.rs:258`); a shortcut without modal gate; Ctrl+K or any key outside bible 4.4; a Ctrl+S that issues a document; hard-coded key text in help; adding more state fields to `App`; a second language storage path.

**Integration constraints**
- Preferences: `Command::SetLanguage`, `Preference::{Language, FormatRegion}`, `PreferenceAdmin` (`worker.rs:230,327,517`). Theme storage: confirm in the preferences review before the spec.
- `Feature` trait defaults keep existing modules compiling; new hooks need a default.
- `Route::Home` is the default route; changing it touches `Routes::default`, help topics and tests.
- Guard: `Shell::leave(Leave)` must stay the only way to change route; Ctrl+N opening an editor in another route must go through it.
- Policy UI (`main_view.rs`) is fail-closed with a confirmation; do not weaken when relocating.

**Tech debt that blocks the feature**
- No shared key registry (finding 5); no New/local-search hooks on `Feature` (1, 2); header/footer ad-hoc (7, 8); language state in `App` (10); `app.rs` size (11); canon grid arrow navigation absent (see `grid-lists-review.md` finding 5), which Esc/Enter/arrow rules depend on.

**Test coverage baseline**
- `shell_tests.rs`: 34 tests (guard, records strip, Tab/Enter to every module, Alt+Left, Ctrl+W, narrow menu). `help_tests.rs`: 7 (F1, Esc closes, flows). `acceptance_m6_tests.rs`: 17 (Ctrl+S behind modals, Ctrl+W, Tab trap). Unclipped-at-900x640 walks exist for M3 and M4 views (`acceptance_tests.rs:1028,2061`) and `widgets_tests.rs:399` runs 900x640 and 1440x900 for editors.
- Gaps: no test for Ctrl+N, Ctrl+F, Ctrl+Shift+F, Ctrl+K removal, Esc clearing search, shortcuts behind modals other than Ctrl+S, the shortcuts list content, header/footer at 1440x900, footer overflow with Italian text, Preferences. No 1440x900 walk of all views found in the files I read; the screenshot sweep script was not located (`rg screenshot` hit only unrelated crates). Nothing was executed in this review.
