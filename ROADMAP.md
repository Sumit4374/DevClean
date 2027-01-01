# Roadmap

- Phase 0 — Complete. Linux prerequisites, architecture, Tauri shell, threat model, domain types and reproducible toolchain.
- Phase 1 — Implemented. Native folder selection, bounded traversal, progress, cancellation, project detection, storage explorer, local settings, history and cleanup previews. Follow-up validation includes native chooser behavior, mount boundaries and UI latency across desktop environments.
- Phase 1.5 — Complete. Independent ecosystem detection, Rust path policy, evidence-based estimates, filesystem identity, acknowledged scan sessions, snapshot reconciliation, SQLite v2, paged browsing and virtualized trees. See the [phase report](docs/phase-report.md).
- Phase 2A — Complete. Read-only cleanup plans use backend candidate resolution, live policy, subtree metadata verification, bounded validation, cancellation and expiry. SQLite v3 tracks policy revisions. See [cleanup planning](docs/decisions/0003-cleanup-planning.md).
- Phase 2A.1 — Read-only alpha candidate. SQLite v4, object-bound root approval, conflict-safe settings, project-context checks and per-item observation times. See the [hardening report](docs/phase-2a1-report.md).
- Phase 2A.2 — Read-only Linux alpha preparation. See the [release checks and remaining blockers](docs/alpha-release-report.md) for v0.1.0-alpha.1.
- Phase 2B.1 — Fixture-only recovery prototype. Rust unit tests exercise same-filesystem quarantine, confirmation, restoration and SQLite v5 journaling.
- Phase 2B.2 — Read-only desktop confirmation review and Cleanup History. Fixture controllers exercise progress, cancellation and restoration UI.
- Phase 2B.3 — Production execution remains blocked. See the [readiness report](docs/phase-2b-report.md) for outstanding filesystem, authorization and durability checks. An independent safety review and explicit owner approval are required before enablement.
- Phase 3A — Implemented. Explicit developer environment discovery, native approval, shared storage accounting and read-only inventory for Node.js, Python, JVM, Rust, Go and mobile tools. See the [Phase 3A report](docs/phase-3a-report.md).
- Phase 3B — Planned. Evaluate opt-in, read-only Docker and Podman inventory with clear permission boundaries and shared-layer accounting.
- Later milestones — Local AI model inventory, additional ecosystems, incremental indexing, historical analytics, exports and validated community rules.
- Phase 4 — Signed Linux packages, broader distribution testing and reproducible benchmarks.
- Phase 5 — Evaluate macOS, Windows, a CLI, scheduled scans, rule registry, duplicate analysis and restoration workflows.
