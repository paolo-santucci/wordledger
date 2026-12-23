# Bootstrap scope

This bootstrap establishes the service-ready shape of WordLedger. The GUI, CLI and MCP adapters submit typed requests, with policy and persistence wired by the embedded backend. A future protected local service will authenticate caller identities at an IPC boundary.

The demonstration uses development-only synthetic data. Application-level access policy governs the supported interfaces. Processes running under the same OS identity may still access the database files directly.

See [Phase 0 validation](PHASE-0-VALIDATION.md) for the toolchain, command evidence, and pending acceptance gates. See [Architecture](ARCHITECTURE.md) for crate boundaries and the runtime behavior of the walking skeleton.

Business use cases, encrypted backup, data migration, PDF/A-2u, and the protected local service remain subsequent work. The native Windows desktop and installer acceptance tests use a physical Windows 11 machine at the end of MVP.
