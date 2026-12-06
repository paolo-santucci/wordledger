# Bootstrap validation

The workspace prepares for a future protected local service: adapters use Backend, and only backend-local wires policy and persistence. In production the service will authenticate caller identities rather than trusting request-supplied interface names.

The current data directory is deliberately development-only. Policy enforcement protects the supported interfaces, not against other programs running with the same OS identity. No unrestricted filesystem, SQL, or policy modification tool is exposed by MCP.

Implemented demonstration: synthetic counter, revision checks, independent access modes, fail-closed missing policy, rollback-journal authorization guard, bundled SQLite WAL, standard egui renderer, simple bilingual labels, bounded worker request with virtual files and bundled fonts. The GUI currently performs short synchronous operations; move policy and database work off the UI thread before production. MCP offers one read tool, not the approved full catalogue. The worker produces an ordinary PDF from a fixed template; PDF/A-2u, preview, deadline enforcement, stronger worker isolation, snapshot issuance and backend orchestration are not implemented. No real financial operations, backup or migration are implemented.

## Gates

- Resolve dependency versions, generate and commit Cargo.lock, pin the Rust compiler, SDK/CRT and runtime. Check dependency licenses and vulnerabilities.
- Run formatting, Clippy, unit and process tests on Linux and native Windows CI. Add concurrent revocation/crash tests and real MCP protocol tests.
- Run cargo-xwin build and test in Ubuntu, then manually launch the GUI via Wine/Lavapipe.
- Validate a PDF produced by the worker. Implement the archival standard and independent validation later.
- Verify that packaged binaries use the correct private data locations and preserve permissions. Complete runtime dependencies and offline vendoring.
- Test installer and native Windows desktop on physical Windows 11 at final MVP acceptance.

All dependency pins and packaging IDs in this bootstrap are candidates, not a validated release baseline. No historical business data or proprietary reference material is distributed here.
