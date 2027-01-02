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
- Phase 3B — Implemented. Opt-in, read-only Docker and Podman inventory, including rootless sockets, engine-reported usage, shared layers and persistent volumes. See the [Phase 3B report](docs/phase-3b-report.md) for fixture coverage and outstanding live-engine verification.
- Phase 3C — Implemented. Read-only local AI library discovery, shared blob and revision accounting, custom folder approval and model details. See the [Phase 3C report](docs/phase-3c-report.md).
- Later milestones — Additional ecosystems, incremental indexing, historical analytics, exports and validated community rules.
- Phase 4A — Implemented in the isolated Rust test desktop. Native confirmation, Cargo target quarantine, recovery receipts and restoration were exercised on KDE Wayland. Production stays read-only. See the [Phase 4A report](docs/phase-4a-report.md).
- Phase 4B — Guided cleanup, artifact-specific instructions, native folder handoff, path copying and verification across saved scans. See the [Phase 4B report](docs/phase-4b-report.md).
- Future recovery research — Resolve source replacement during rename, verify interruption and recovery on isolated filesystems and review trusted authorization. Require a new safety review and explicit owner approval before any production execution.
- Distribution — Signed Linux packages, broader distribution testing and reproducible benchmarks.
- Phase 5 — Evaluate macOS, Windows, a CLI, scheduled scans, rule registry, duplicate analysis and restoration workflows.
