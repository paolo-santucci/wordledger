# Phase 0 validation

Phase 0 is the technical acceptance gate for the WordLegger walking skeleton. The development branch is `bootstrap/walking-skeleton`. All records used here are synthetic.

## Validation checklist

1. Reproduce the Ubuntu container toolchain, generate the lockfile, inspect Cargo dependency boundaries, and check advisories and licenses.
2. Run strict formatting, checks, Clippy, workspace tests, and debug and release builds on native Linux. Verify the four executable files.
3. Use a GUI-side fixture with isolated synthetic profiles for executable and process tests. Verify transactional SQLite authorization, CLI exit and output contracts, and MCP stdio negotiation and revocation.
4. Send a versioned request to the Typst subprocess; verify the PDF and content, then exercise malformed, oversized, and unauthorized inputs.
5. Cross-compile both Windows MSVC profiles, inspect PE imports, and run tests through Wine. Probe Lavapipe independently of compilation.
6. Confirm GUI startup, keyboard operation and screen-reader access, and walk through the bilingual counter and independent permission controls on both platforms.
7. Check CI syntax and available workflow results; assess the installer and Flatpak build and install layout. Record external or manual gates separately.

## Environment and initial evidence

- Ubuntu 24.04.5 LTS (Noble), x86-64, in the existing Linux container. `rustc +1.100.0 -Vv` reported Rust 1.100.0 and LLVM 23.1.5; `cargo +1.100.0 -V` reported Cargo 1.100.0. System Clang, LLD and LLVM are from Ubuntu's 18 series. The container has Mesa 25.2.8 and `/usr/share/vulkan/icd.d/lvp_icd.json`.
- `./scripts/setup-dev.sh --linux-only` passed twice using an isolated `WL_DEV_DIR`; the second Apt pass installed or upgraded nothing. `./scripts/doctor.sh linux` passed with that same environment.
- `rustup target add --toolchain 1.100.0 x86_64-pc-windows-msvc` and `cargo install cargo-xwin --version =0.23.1 --locked` passed without accessing the Microsoft SDK. `cargo-xwin --version` reported 0.23.1.
- With the setup script's `clang-cl` shim reproduced in the isolated development directory, `./scripts/doctor.sh windows` passed its dependency, Wine and Lavapipe checks. Those checks do not compile with the Microsoft SDK or prove that a WordLegger PE binary can run.
- Bootstrap commit `9c91562`: initial `cargo fmt --all -- --check` failed; `cargo check --workspace --all-targets --locked` passed after generating a lockfile, with two unused manifest dependency warnings. The original workflow's [run 47670925235](https://github.com/paolo-santucci/wordlegger/actions/runs/47670925235) was green on Linux and Windows, with advisory formatting. That run does not cover Phase 0 changes.
- The first `cargo build --workspace --release --locked` after updating MCP failed against the old adapter because rmcp removed types used by the bootstrap. The adapter now uses the current server and response types.
- `python3 tests/check_architecture.py` checked the production dependency graph from locked Cargo metadata. Test-only edges are excluded.
- `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json vulkaninfo --summary` passed and reported llvmpipe with device type `CPU`, driver Mesa 25.2.8, and Vulkan API 1.4.318. This is native Vulkan evidence, independent of Wine and the GUI.
- `cargo test --locked -p wordlegger-cli` passed five tests. The native executable cases covered help/version, JSON results, stdout/stderr separation, stable exit codes, revision conflicts, read-only and read-write behavior, revocation, and failure on missing or corrupt policy. The fifth case checked the test harness fallback for a Cargo executable path unavailable at runtime. `cargo clippy --locked -p wordlegger-cli --all-targets -- -D warnings` passed.
- Piping `{"schema_version":1,"label":"Phase zero synthetic PDF evidence"}` to `unshare --user --map-root-user --net target/debug/wordlegger-render-worker` produced a one-page, tagged PDF 1.7 with no network. `qpdf --check` found no syntax or stream encoding errors. Poppler's `pdftotext -layout` recovered the expected label from the page, and `pdftoppm -scale-to 160 -png -singlefile` rendered a 114×160 PNG on the CPU. `pdfinfo` identified the file but reported a diagnostic on the boolean `/MarkInfo/Suspects` entry; the structure and text checks used separate tools.
- `xvfb-run -a ./scripts/setup-dev.sh --wine-only` passed with Wine 9.0 in a fresh isolated Win64 prefix. A 32-bit `rundll32.exe` warning occurred during initialization; the Win64 registry files appeared and the runner smoke passed. The generated `wordlegger-wine` runner then preserved two separate output streams and exit code 7 for Wine's Windows `cmd`. A later Linux-only setup preserved the runner. This checks the Wine environment, not WordLegger on Wine.
- The SDK/CRT download and installation require explicit acceptance of the [Microsoft terms](https://go.microsoft.com/fwlink/?LinkId=2086102). The native Linux build does not use this SDK.
- Following recorded acceptance, `./scripts/doctor.sh windows` passed in the full development environment. The build used the Windows 11 SDK 10.0.26100 series and MSVC CRT 14.44.35220.0, identified from the downloaded SDK component names and the CRT version header. The xwin catalogue selected the `14.44.17.14` CRT package. LLVM/Clang, LLD and cargo-xwin 0.23.1 provided the cross-toolchain.

## Dependency review

| Component | Locked version |
|---|---|
| egui / eframe | 0.33.3 |
| wgpu | 27.0.1 |
| rusqlite / libsqlite3-sys | 0.43.0 / 0.40.0 |
| clap | 4.6.10 |
| rmcp | 3.12.1 |
| Tokio | 1.54.1 |
| Typst / typst-pdf / typst-assets | 0.14.2 |

`cargo audit --json` with cargo-audit 0.23.0 and RustSec database commit `7720381ba9643c278c87f0a39c94c5e129d1522d` found five initial advisories. Updating to `rusqlite` 0.43.0 with bundled `libsqlite3-sys` 0.40.0 removed RUSTSEC-2026-0459. Updating to `rmcp` 3.12.1 removed RUSTSEC-2026-0189 and RUSTSEC-2026-0462. Cargo's feature graph shows MCP uses the server and stdio transport; the HTTP transports are not enabled.

Two advisories remain in `quick-xml` 0.38.4 (RUSTSEC-2026-0194 and RUSTSEC-2026-0195), through `citationberg` and Typst. Both concern XML parser resource use. The worker accepts a bounded label for a fixed template; there is no user-supplied bibliography, XML, or template. Current `citationberg` still requires the affected release line. Keep arbitrary document and bibliography input out of the worker until that dependency path is addressed. The scan also reported nine unmaintained dependencies. The registry yank lookup timed out. A separate `cargo audit --no-yanked --json` completed the advisory scan and returned nonzero for the two findings.

`cargo metadata --locked --format-version 1` supplied dependency license declarations. Most are permissive (MIT, Apache-2.0, BSD, ISC, BSL, Zlib, and related licenses). Review distribution notices for MPL-2.0 `option-ext`, dual/multiple-license declarations, zlib, and bundled fonts. The GUI fonts include OFL-1.1 and Ubuntu Font License obligations; the Typst assets include their own font notices. Cargo metadata alone does not verify notice redistribution. The project has no selected source-code license.

## Final validation results

| Gate | Result | Evidence |
|---|---|---|
| Linux format, lint and type check | PASS | `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo check --workspace --all-targets --locked`. |
| Linux workspace tests | PASS | `cargo test --workspace --locked` and the Linux test wrapper, with 58 passing test entries on the final run. Coverage includes five CLI process cases, eight MCP stdio cases, and seven rendering subprocess or client cases. |
| Linux binaries and scripts | PASS | `cargo build --workspace --locked`; `cargo build --workspace --release --locked`; both `./scripts/build.sh linux` profiles; `./scripts/test.sh linux`; `./scripts/run.sh linux cli --version`. `file` identified all four executables in each profile as x86-64 ELF binaries. |
| Dependency boundaries | PASS | `python3 tests/check_architecture.py` checked all 15 workspace packages against locked Cargo metadata. |
| SQLite and authorization | PASS | `cargo test --locked -p wl-authorization -p wl-persistence -p wl-backend-local` plus the final workspace run. Covered all nine CLI/MCP mode pairs, policy revisions and history, invalid stores, process termination while holding a guard, bounded timeout, and a cross-process restriction waiting for an in-flight write. |
| Linux GUI and shared record | PASS | Xvfb launch with `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json WGPU_BACKEND=vulkan` opened a 560×520 window and reported `llvmpipe (Vulkan, Cpu)`. X11 input and screenshots confirmed Italian startup, English switching, counter updates and persistence across restarts. A language switch repainted while a separate SQLite process held the business write lock. In a separate run, the real CLI and MCP used the open GUI's profile; Escape cancelled an increase, confirmed changes took effect, and a CLI downgrade denied the next write while MCP remained independently configurable. |
| Keyboard-only interaction | PASS | X11 key injection under Xvfb verified visible Tab focus, English selection, counter increment and confirmation of a CLI read-only grant on Linux and under Wine. MCP remained disabled after the CLI grant. |
| Screen reader | PASS (control names); manual for speech audio | An isolated Linux session ran Orca 46.1 against a speech-dispatcher dummy module and logged its spoken output. Tab focus spoke `Italiano. selected radio button`, `English. not selected radio button`, `Incrementa push button`, `CLI combo box` and `MCP combo box`. Counter label updates were not announced because the skeleton has no live region; this is recorded as a subsequent accessibility improvement. The owner also ran a screen reader against the installed application on native Windows 11 and reported that the controls are announced correctly. That confirmation is manual and owner-reported; individual utterances and speech audio were not captured as logs. |
| Idle behavior | Linux and Windows 11 PASS; Wine FAIL | The native GUI used zero process CPU ticks over five idle seconds. On native Windows 11 the owner left the installed GUI idle and reported normal CPU usage with no spinning. That observation is manual and was not instrumented. Under Wine 9.0, the debug GUI used 280 ticks and the release GUI used 274 ticks with a window manager, about 55% of one core. See the diagnosis below. |
| MSVC debug/release and PE imports | PASS | `./scripts/build.sh windows` and `./scripts/build.sh windows --release` built all four executables in both profiles. `file` identified eight x86-64 PE32+ binaries. `llvm-readobj --coff-imports` showed `VCRUNTIME140.dll` and Windows Universal CRT imports in all eight. |
| WordLegger on Wine | PASS | After the owner recorded acceptance, `xvfb-run -a ./scripts/test.sh windows` ran all 58 test entries on Wine 9.0. This included the executable CLI and MCP tests, the process-level authorization tests, and the renderer subprocess tests. |
| Wine GUI and shared record | PASS | Xvfb showed a 560×520 window and the application logged `llvmpipe (Vulkan, Cpu)`. X11 input verified Italian startup, English switching and counter persistence on restart. Cancelling CLI access left it disabled; confirmed read-only and read-write modes took effect, and a restriction denied the next write. The live MCP process read the shared record while CLI access remained disabled. |
| Windows release smoke | PASS | With `WL_BUILD_PROFILE=release`, `./scripts/run.sh windows cli --version` printed `wordlegger-cli 0.1.0`. The release rendering worker generated a PDF that passed `qpdf --check`. On the debug build, `pdftotext -layout` recovered the expected synthetic label. |
| Current CI workflow | PASS | [Run 47718996855](https://github.com/paolo-santucci/wordlegger/actions/runs/47718996855) on commit `e9e781f` passed both native jobs: `Native (ubuntu-24.04)` and `Native (windows-2022)`. Formatting, check, strict Clippy, workspace tests, architecture boundaries, release builds, artifact verification and the Windows installer build succeeded. `actionlint` 1.7.7 and `shellcheck scripts/*.sh` also passed locally. The optional cargo-xwin job requires the repository variable `WORDLEGGER_MSVC_SDK_LICENSE_ACCEPTED` and was not part of this run. |
| Flatpak | PASS (local package) | After the container resolver mount recovered, `./scripts/package.sh flatpak` completed and exported all four executables. `flatpak build-bundle` produced a local bundle. The same exported commit was installed from the local repository into an isolated user installation with a private D-Bus session. The installed app opened with Lavapipe, its CLI printed the expected version, and its worker produced a PDF that passed `qpdf --check`. The installed permissions list showed display sockets, IPC and DRI, with no network or general filesystem access. |
| Inno Setup | PASS (local and CI artifact); clean Windows pending | Inno Setup 6.7.4 was downloaded from the official `jrsoftware/issrc` GitHub release and its SHA-256 digest checked. ISCC compiled `WordLegger-dev-0.1.0-x64.exe` under Wine. A silent `/CURRENTUSER` install placed all four executables under `%LocalAppData%\Programs\WordLeggerDev`, created the Start Menu shortcut and an HKCU uninstall entry. The installed CLI reported `wordlegger-cli 0.1.0`; the installed GUI opened with Lavapipe and switched language. Silent uninstall removed the application directory and shortcut. The installer built by the hosted `Native (windows-2022)` job (20,313,566 bytes) was downloaded and passed the same install, CLI, GUI and uninstall checks under Wine. The Setup executable is 32-bit x86 with an x64 payload, as Inno Setup 6 produces by default. The 64-bit Inno Setup 7.1.1 installer refused to install under Wine 9.0 even when Wine reported build 26100, so local validation used Inno Setup 6.7.4, the version the workflow invokes. The owner then installed the packaged application on native Windows 11, launched it and uninstalled it, and reported all three steps succeeded. The owner confirmed that the Visual C++ x64 runtime was already installed; behavior on a machine without it remains unconfirmed. Wine had also supplied its own CRT DLLs. |

Two storage issues surfaced during testing. The original structural policy check could leave grants active if policy history was missing, so authorization now denies malformed stores before an external operation runs. The concurrent initialization regression exposed an immediate SQLite lock failure while switching a new business database to WAL. A bounded retry fixed the upgrade race; the regression passed 40 consecutive executions.

Wine's idle load persisted with a window manager and was concentrated on the main thread. A Wine server trace showed a `QS_PAINT` wake flag repeatedly waking the wait loop while `get_message` returned `PENDING`. A standalone winit 0.30.13 window with `ControlFlow::Wait` and no renderer reproduced the load (303 CPU ticks over five seconds). The evidence points to the Wine/winit event loop. Native Windows idle behavior has not been measured.

Native Windows 11 desktop acceptance for the GUI, the screen reader and the installer was performed manually by the owner. The owner also reported the native-Windows PDF render check passed. The Visual C++ x64 runtime was already installed on that machine; behavior on a machine without it remains unverified. Native Windows CI covers current builds and automated tests whenever the branch is pushed.

## Manual GUI procedure

Use a new synthetic profile, for example `export WORDLEGGER_DEV_PROFILE=phase0-gui-manual`. Repeat the procedure with `linux` and `windows`, keeping all commands for each platform in that platform's environment:

1. Run `./scripts/run.sh linux gui` (or `./scripts/run.sh windows gui`). Verify the window paints, responds to input, and starts in Italian.
2. Tab through language, counter, and permission controls. Check focus visibility, activation by keyboard, and accessible names and values using the available screen reader. Choose English and verify the corresponding labels and notices.
3. Increment the counter and close the app. Reopen using the same profile: the changed counter must persist and the initial language must be Italian.
4. Change CLI from disabled to read-only. Cancel the confirmation and check that disabled remains active. Retry and confirm. Check that CLI reads pass, CLI writes are denied, and MCP remains disabled.
5. Confirm CLI read-write. Check `./scripts/run.sh linux cli demo show` (substitute `windows` where applicable) and use the returned revision with `demo increment --expected-revision REVISION`. Downgrade CLI without a confirmation step; once the GUI reports success, the next CLI write must be denied.
6. Enable MCP independently, leave a session open, and disable MCP in the GUI. Verify that the session ends and CLI behavior is unchanged.
7. Leave the app idle and check that it does not continuously render. On Linux, while the named profile is open, run the following in a terminal to hold a synthetic business write lock. While it is held, press the counter's increment button and immediately change the app language. Check that the UI remains responsive. Press Enter in the terminal to release the lock, then verify the app can increment again.

   ```bash
   db="${XDG_DATA_HOME:-$HOME/.local/share}/wordleggerdev/profiles/dev-phase0-gui-manual/business.sqlite"
   python3 - "$db" <<'PY'
   import sqlite3
   import sys
   from pathlib import Path

   path = Path(sys.argv[1]).resolve()
   with sqlite3.connect(path.as_uri() + "?mode=rw", uri=True) as db:
       db.execute("BEGIN IMMEDIATE")
       input("Synthetic write lock held. Press Enter to release: ")
       db.rollback()
   PY
   ```

## Readiness

Windows MSVC compilation and all workspace tests under Wine passed, and hosted CI passed both native jobs at `e9e781f`. Keyboard interaction, Orca control-name output, the Flatpak and the per-user installer passed locally; the CI-built installer also installed, ran and uninstalled under Wine. The owner reported that the native Windows 11 PDF render check passed and that the Visual C++ x64 runtime was already installed.

**Phase 0: GO with accepted limitations.** On 2026-12-07 the owner accepted the unresolved runtime prerequisite and dependency advisories for Phase 0, and stated that screen-reader support is not a priority. Behavior on machines without the Visual C++ runtime remains unverified; the advisories remain present, and arbitrary XML and bibliography input remain outside the worker's fixed-template scope. Dynamic counter and status labels are not announced by screen readers. Wine's idle CPU issue also remains documented. This decision does not establish release readiness or approve the MVP plan.

The CPU preview check used Poppler on a generated PDF. There is no in-app preview or Typst-render preview API. PDF/A-2u, advanced templates, financial issuance, full archival, the protected local service and SQLCipher are outside Phase 0.
