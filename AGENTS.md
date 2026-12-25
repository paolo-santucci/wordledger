---
docs-root: docs
---

# Development rules

Implement only approved requirements. Keep UI, CLI and MCP adapters free of SQL and financial formulas. Use typed backend requests, explicit capabilities, fail-closed policies, exact decimal arithmetic and transactional writes. Never expose arbitrary SQL or arbitrary filesystem access. Preserve source-independent data recovery. Use synthetic fixtures only; keep private references and credentials outside the repository. Do not invent completed tests: record commands, results and remaining blockers. Keep Italian and English UI strings equivalent. Preserve the future service boundary.

## Core Principle

Prefer explicit code at the call site over helper indirection when the code controls behavior, ownership, fallback selection, or synchronization.

Document public APIs and non-obvious safety contracts with rustdoc. Record design choices in `docs/`. Make internal code self-explanatory through names, types, and small coherent scopes rather than narrative comments.

## Modularity

Features belong in self-contained Rust modules that communicate through narrow interfaces. A domain module should not know about unrelated domains, the adapters or the storage layer. `wl-backend-local` is the composition root: it connects the crates and chooses the port implementations. Inside a crate, the crate root and top-level use cases orchestrate communication between modules.

`docs/ARCHITECTURE.md` defines the crate boundaries and the allowed dependencies, and `tests/check_architecture.py` enforces them. A new crate, internal edge or third-party dependency updates both in the same change.

**A new job gets a new module.** If a change introduces work the tree did not do before, identify who owns that work. If no existing module owns it, create a focused module with the smallest necessary `pub(crate)` or public interface instead of teaching whichever file first needed the feature.

Two symptoms indicate that a file has taken on another job rather than deepened its existing one:

- Its `use` list starts reaching into unrelated modules or external crates.
- Its major sections no longer share types, invariants, or dependencies.

Apply the second-caller test. If another caller would have to copy an algorithm or data-structure operation, that capability probably needs a module. Search for existing hand-written versions before concluding there is no second caller.

This does not conflict with the helper policy below. A module may own a self-contained algorithm or data structure without hiding behavior, ownership, or synchronization from its callers. Split the job when it appears and update any affected design record in the same change.

## Helper Policy

Do not introduce or retain helper functions whose main effect is to hide:

- fallback selection;
- lock acquisition or guard lifetime;
- ownership transfer or cloning;
- record, rate, template, or data-source selection;
- destruction or release ordering;
- early returns or error routing.

Prefer small local duplication when abstraction would hide those decisions. Do not wrap an API call in a function that adds no policy or behavior.

Helpers are appropriate for reusable math, layout geometry, format conversion, data-structure operations, self-contained algorithms, genuinely repeated code, or branching that would otherwise obscure the main control flow. Do not extract a private function used once unless it creates a meaningful abstraction or materially clarifies a complex operation.

## Ownership and Concurrency

- Keep lock-guard lifetime visible in the function using the protected resource. Acquire the guard where use starts and end its scope where use stops.
- Do not return guards or references tied to hidden guards unless the API explicitly models that lifetime.
- Do not conceal read/write lock transitions or synchronization policy behind convenience wrappers.
- Express sharing through Rust ownership and `Send`/`Sync` bounds. Any `unsafe impl Send` or `unsafe impl Sync` requires a documented invariant and targeted tests.
- Use owned containers and RAII in the core. Do not introduce manual allocation or release protocols where `Vec`, `Box`, `Arc`, or scoped borrows express the lifetime.
- Write safe Rust. Unavoidable `unsafe` operating-system and allocator calls stay in the two modules that already own them, `crates/platform/src/desktop/windows.rs` and `apps/render-worker/src/limits.rs`. Use explicit `unsafe` blocks, make each block's preconditions locally verifiable, and state them in a `// SAFETY:` comment.

## Error Handling and Contracts

Assume established internal contracts are valid unless defensive handling is part of the task.

- Do not repeat checks for invariants already established by the caller or parser stage.
- Check failures owned by the local subsystem, including malformed input, checked arithmetic, allocation failure, unsupported formats or versions, and missing required metadata.
- Collapse equivalent fallback paths into one visible path near the top of the function when practical.
- Return `Result` with a meaningful error type and propagate failure promptly with `?`. Do not continue processing after an invalid state is known.
- Do not use panics for malformed input or expected operational failure. Adapters translate failures to their documented result: a localized message in the GUI, a structured error line and nonzero exit in the CLI, a typed error in MCP. Never let a panic unwind across a foreign-function boundary.
- Validate external input once, at the highest boundary that owns the contract: typed backend requests, imported files, archives, and the render worker protocol. Around operating-system calls, validate raw pointers, lengths, and required outputs in the module that makes the call. Downstream functions should receive validated types, references, slices, or explicit `Option` values rather than repeat the checks.
- Treat integer conversion and size arithmetic as part of input validation. Use checked operations before allocating or slicing with sizes taken from untrusted input.

## Editing Style

- Prefer editing existing code over adding abstraction layers.
- Prefer fewer symbols and fewer cross-module entry points.
- Inline wrappers that only forward a call, guard against an already-impossible state, or hide a single fallback.
- Keep visibility as narrow as possible: private by default, then `pub(crate)`, and `pub` only for an intentional supported contract.
- Preserve the current public contracts (the `wl-backend-api` types, CLI commands and output, MCP tools, the render worker protocol, and stored or archived formats) unless the task explicitly changes one. Apply contract changes consistently to implementation, adapters, tests, and documentation.
- Use rustdoc for public APIs, safety requirements, and non-obvious invariants. Do not add narrative inline comments that restate the code.

## Coding Style

- Group many related arguments into a purpose-specific struct when that makes invariants clearer. Do not create a struct merely to reduce an argument count.
- Derive or implement `PartialEq` and `Eq` for semantic value comparison. Compare canonical byte slices for byte-exact formats; never compare arbitrary Rust struct memory because layout and padding are not a stable contract.
- Keep branching linear with early returns and `match` where they expose the state machine. Avoid more than three nested control-flow levels; refactor by responsibility when nesting grows beyond that.
- Aim for two or three decision points per function. When a function needs substantially more, split coherent policy or algorithms without hiding ownership or failure routing.
- Create the fewest data structures and write the least code that clearly enforces the business and format invariants.
- Reuse and extend existing APIs before creating parallel implementations. Avoid both copy-pasted algorithms and speculative generic abstractions.
- Keep each source file's cyclomatic complexity below 500. Split it by domain responsibility before reaching that limit.
- Model interfaces with modules, structs, enums, and traits. Keep implementation private, dependencies directed toward lower-level modules, and macros limited to cases where normal Rust cannot express the requirement clearly.
- Prefix intentionally unused parameters with `_` or use `_` patterns. Do not add statements solely to silence unused-variable diagnostics.
- Keep persistence queries behind the data-access crates: business SQL in `wl-persistence`, policy SQL in `wl-authorization`. No other crate may depend on SQLite. Do not place query text in GUI, CLI, MCP, application, migration, or rendering code.
- Use standard formatting traits and captured identifiers such as `format!("{value}")`. Do not cast values merely to satisfy a formatting choice.
- Use iterators when they improve clarity, but keep index-based loops when positions, neighboring elements, or bounds are clearer that way.
- Parallelize CPU-heavy independent work only after measurement shows that scheduling overhead is worthwhile. Partition mutable output into provably disjoint slices, avoid false sharing, and retain a portable sequential implementation.
- For fixed-width binary data, such as image pixels or fixed-size records, use fixed-size arrays and `chunks_exact` where practical so bounds and element counts stay explicit. Add explicit SIMD only after profiling and assembly inspection show a real benefit.

## Performance and Optimization

- Profile before optimizing and benchmark representative release builds.
- Inspect optimized assembly for hot code with `cargo rustc -p wl-domain --release --lib -- --emit=asm` or an equivalent targeted command.
- Evaluate portable release settings separately from local `target-cpu=native` experiments. Do not make distributed builds depend on the build host's instruction set.
- Preserve checked arithmetic. The release profile does not enable overflow checks, so integer arithmetic that can overflow must use checked operations. Performance work must not weaken malformed-input handling or change calculated, imported, or rendered results without an explicit contract change.

## Commands

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
cargo test -p PACKAGE --locked --test TEST_FILE TEST_NAME -- --exact
cargo test -p PACKAGE --locked MODULE::TEST_NAME -- --exact
python3 tests/check_architecture.py
python3 tests/check_traceability.py
for catalog in locales/*/LC_MESSAGES/*.po locales/*/LC_MESSAGES/fragments/*.po \
    locales/*.pot locales/fragments/*.pot; do msgfmt --check -o /dev/null "$catalog"; done
```

- Package names are in `docs/ARCHITECTURE.md`: the libraries are `wl-*`, such as `wl-domain`, and the desktop app is `wordledger`.
- Run `cargo fetch --locked` before an offline build.

## Validation

- After non-trivial code changes, run the narrowest relevant test first, then formatting, Clippy with warnings denied, and the workspace suite before reporting completion.
- Run `tests/check_architecture.py` whenever crates, dependencies, or module boundaries change, and `tests/check_traceability.py` whenever requirements, specifications, or their tests change.
- Run the `msgfmt` check whenever UI strings change.


## Development container


The development environment is the image `ghcr.io/paolo-santucci/wordledger`
(`container/`, guide `CONTAINER.md`), built by the rules in
`container/common/RULES.md`. When you work inside it:

- Run `wordledger-bootstrap` once per container (idempotent; it never needs
  root) and `wordledger-smoke-test` when the environment seems broken. Use
  `--project` to include the checkout, `--full` for what CI runs.
- In a Claude Code cloud session, start it as described in `CONTAINER.md`,
  section "Cloud".
- There is **no sudo**. Never try to obtain root, add packages at run time or
  disable SELinux; if a package or tool is missing, change
  `container/Containerfile` and say so.
- Never accept a licence on the user's behalf (`--accept-…` flags): ask.
- Never store tokens, keys or personal data in the repository, the image or
  logs.

When you change the container:

- Follow `container/common/RULES.md`: names, layout, required packages,
  what goes in the image and what in the bootstrap.
- **Never edit `container/common/`**: it is a submodule. Common changes go to
  `paolo-santucci/common-container`, then the submodule is updated.
- Keep `CONTAINER.md` in sync in the same commit (sections and tables listed
  in `RULES.md`, section 12) and `README.md`'s container section.
- Before committing: `shellcheck -x --source-path=container/common
  container/*.sh` (with the submodule checked out), `bash -n` on every
  changed script, and parse `.github/workflows/container.yml` as YAML.
- The `Container image` workflow is the proof: an image change is done when
  it is green on the pull request. Report the run; do not claim checks you
  did not run.
