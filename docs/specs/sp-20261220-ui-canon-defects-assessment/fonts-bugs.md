# Item (3): CJK user data renders as empty boxes

Analysis of main 97633ff, 2026-12-20. Static analysis only; no tests or scanners were run, nothing was downloaded, no source file was modified. Sizes of external fonts are from model knowledge and marked "approx., unverified".

## Root cause (confirmed by code reading and the prior audit screenshots)

- `apps/gui/src/widgets/palette.rs:108-156` `fonts()` builds every family from Inter plus `egui::FontDefinitions::default()` (Hack, Ubuntu-Light, NotoEmoji, emoji-icon-font, from `epaint_default_fonts 0.33.3`). None covers Han, Kana or Hangul. epaint does not use system fonts, so the replacement glyph is drawn.
- Bible 2.3 (`docs/canon/ui-design-bible.md`, about line 133) asks for "Noto Sans fallback families for broad Unicode coverage" plus script-specific fallbacks. The comment at palette.rs:101 ("egui's bundled fonts stay as the fallback for symbols and scripts") is wrong for CJK. The inventory repeats the claim under "Fonts bundled in the desktop app".
- Affected: Proportional, `medium`, `semibold`, Monospace. The `icons` family (Lucide only) holds no user text and needs no change.

## Font choice (owner decision)

All candidates except the last are SIL OFL 1.1. Regular weight only is enough: CJK text in medium or semibold falls back to Regular (weight difference accepted).

| Candidate | Coverage | Size (approx., unverified) | Note |
| --- | --- | --- | --- |
| NotoSansCJKsc-Regular.otf (static, CFF) | Han, Kana, Hangul | 16 MB | Recommended: one face covers all of CJK |
| NotoSansCJK-Regular.ttc (Debian/Ubuntu `fonts-noto-cjk`) | same, all regional variants | 19 MB | usable through `FontData::index`; carries unneeded faces |
| NotoSansSC-Regular (region subset) | Han SC, Kana partly; no Hangul | 8-10 MB | leaves Korean as boxes |
| Droid Sans Fallback | broad CJK | 4 MB | Apache-2.0, not OFL; outside the request |

- Do not use the variable `NotoSans*[wght].ttf` files: epaint parses with `ab_glyph`, and the default instance of a variable CJK font can be Thin (unverified for egui 0.33.3; a static Regular avoids the question).
- Han unification: an SC-first face draws Japanese text with Chinese glyph shapes. Acceptable for legibility; record the choice.
- Size impact: the existing fonts in `apps/gui/assets/fonts` total about 1.25 MB; `target/release/wordlegger` on this machine is 36 MB (dated Dec 14, possibly stale). `include_bytes!` of a 16 MB face adds about 16 MB (+45%) to the binary, less in the installer (lzma2) and Flatpak, and permanently to git history (current pack 24.65 MiB). No size budget was found by a text search of `docs/specs`, `docs/*.md` and `docs/traceability`.
- Subsetting to cut size is not recommended (it recreates tofu for rare name characters) and `fontTools` is not installed. If subsetting, check the OFL Reserved Font Name terms first (unverified for Noto CJK).

## Obtaining the file offline: not possible

- No CJK font is present. Checked: all `*.ttf/*.otf/*.ttc/*.woff*/*.fon` on the container filesystem (511 files), `fc-list`, Wine fonts, the Flatpak Platform and SDK runtimes 25.08, typst-assets 0.14.2 and epaint_default_fonts 0.33.3.
- Installed font packages: `fonts-dejavu-core`, `fonts-dejavu-mono`, `fonts-wine`; no `fonts-noto-cjk` in the apt cache.
- The only CJK-tagged hit is a partial Korean webfont subset (`NanumBarunGothic-*.ttf.woff2`) in rustdoc static files: not usable (WOFF2, partial, different family).
- Consequence: the owner must supply the file (with its OFL text) or authorise a download. Changing `container/Containerfile` to add `fonts-noto-cjk` is also a download at image build and needs CI proof plus `CONTAINER.md` sync; it does not by itself put the asset in the repo. This is the blocker for item (3).

## Implementation shape

- Add `apps/gui/assets/fonts/<face>` and its licence text; insert with `FontData::from_static`.
- Push it **last** in Proportional, medium, semibold and Monospace, after egui's fallbacks, so Latin, symbol and emoji rendering is unchanged.
- The file must be git-tracked: `scripts/package.sh` stages `git ls-files apps/*`, and `tests/test_package_sources.py` fails on an `include_bytes!` target that is not staged. Do not use Git LFS (the Flatpak stage and checkout would get pointer files; inference).
- Runtime system-font loading is the alternative. It needs a font-discovery crate (`ALLOWED_EXTERNAL["wordlegger"]` is `{"eframe","wgpu"}`) or hand-written path probing, is not deterministic, and the Flatpak runtime has no CJK font. Not recommended.

## Inventory and packaging obligations

- Add a row to "## Fonts bundled in the desktop app" in `docs/traceability/licence-inventory.md` (font, version, files, OFL-1.1, exact source URL/release) and ship the licence text next to the file.
- Do not add it under "## Fonts": that section states the set the render worker gives the compiler.
- Flatpak (`packaging/flatpak/*.json`) installs no licence files to `/app/share/licenses`, and `wordlegger.iss` `[Files]` lists only the four executables. OFL 1.1 condition 2 requires the notice and licence with each redistributed copy; machine-readable font metadata inside a binary can satisfy it (Inter carries name IDs 0, 13, 14). Verify the new face does too, or install the licence files in both packages.

## Related latent bugs

| ID | Severity | Finding |
| --- | --- | --- |
| F-1 | Medium | Generated PDFs and document previews also lose CJK: the worker loads only `typst_assets::fonts()` (`apps/render-worker/src/world.rs:61-63`), which has no CJK face. `report.rs:69-79` emits "no font has a glyph for U+...". Trigger: issue a quote for a CJK client name. A GUI font does not fix this; fixing it conflicts with AD-09/FR-13 as written and changes `fonts_sha256`. Raise with the owner; not in item (3) scope as worded. |
| F-2 | Low | Arabic, Hebrew, Thai, Devanagari and others remain uncovered or wrong. egui 0.33 does no bidi or complex shaping (inference), so adding faces does not fully fix them. Canon asks to test RTL and complex scripts in user data. State the limit. |
| F-3 | Low | Inventory gap: the fonts egui embeds through `default_fonts` (Ubuntu-Light under Ubuntu Font Licence 1.0, NotoEmoji OFL-1.1, Hack, emoji-icon-font MIT) are shipped but not listed, and GUI crates are not inventoried. |
| F-4 | Low | Licence texts for Inter and Lucide are not installed by either package (see above). Lucide's ISC/MIT notice must travel with copies; verify the subset's name table carries it (no name IDs 0/13/14 were printed for it). |

## Test coverage gaps

- `palette.rs` test `the_three_weights_are_bundled_with_a_fallback` only asserts `chain.len() > 1`; it passes with no CJK coverage and skips Monospace.
- No glyph-coverage test for user data. Add one like `widgets/icon.rs:100` (`fonts_mut(|f| f.has_glyph(..))` after a context pass) for each of the four families with synthetic samples: Han, Hiragana, Katakana, Hangul, full-width punctuation, plus a Latin sample asserting Inter stays first.
- `check_licence_inventory` (`tests/check_architecture.py:267-270`) checks only "## Fonts" and "## Assets" for a non-empty licence. The desktop-app section is unchecked, and nothing compares `include_bytes!` font files with inventory rows.
- No packaging test asserts licence files are installed.

## Constraints

- AGENTS.md: no unrequested scope; synthetic fixtures only; record real commands and results; IT/EN equivalence (only if strings are added).
- `check_architecture.py`: no new GUI dependency without updating `ALLOWED_EXTERNAL`; inventory sections must still parse.
- AD-09: the GUI face must not reach the render worker.
- Canon 2.3: Inter stays primary; Noto Sans fallback family; "package only required font assets".
- Not verified: glyph atlas behaviour with many distinct CJK glyphs, startup cost of a 16 MB face, and rendering of CFF outlines in this egui build. Check with a manual run after the file is supplied.

## Spec Inputs

**Root cause:** `palette.rs` `fonts()` bundles no face with CJK coverage, and egui does not fall back to system fonts (confirmed).

**Affected files:** `apps/gui/src/widgets/palette.rs` (and its tests); new font and licence in `apps/gui/assets/fonts/`; `docs/traceability/licence-inventory.md`; possibly `packaging/flatpak/io.github.paolosantucci.WordLegger.json` and `packaging/windows/wordlegger.iss` for licence files.

**Related latent bugs:** F-1 PDF/preview CJK loss (owner decision, AD-09); F-2 RTL and complex scripts; F-3 uninventoried egui fonts; F-4 licence texts not distributed.

**Constraints:** OFL-1.1 static Regular face, appended last in four families, git-tracked, inventoried under the desktop-app section, no new GUI dependency, font must be supplied or its download authorised by the owner (blocker).
