# Changelog

## Unreleased — Phase 4B

- Added guided artifact review, regeneration instructions, native folder handoff and explicit path copying to the read-only desktop.
- Added **Rescan and verify** and comparison of retained scans. Missing, changed, unchanged and uncertain observations are reported per path. Filesystem free-space measurements appear separately.
- Added tests for changed and recreated artifacts, partial scans, shared storage, stale previews, failed rescans and both desktop themes. See the [Phase 4B report](docs/phase-4b-report.md).

## Unreleased — Phase 4A

- Added an isolated desktop test for synthetic Cargo targets with native confirmation, quarantine, progress, cancellation and restoration. Regular builds remain read-only.
- Extended Cleanup History with project and recovery details, restored bytes, independent free-space measurements and intervention warnings for uncertain outcomes.
- Added fresh restoration checks, action-specific cancellation and journal reconciliation tests. The [Phase 4A report](docs/phase-4a-report.md) documents the reproduced source replacement race that blocks production use.

## Unreleased — Phase 3C

- Added AI Models for Ollama, Hugging Face, LM Studio, PyTorch, Keras and custom model folders. Discovery and scanning require separate user actions.
- Added revision, tag and shared blob accounting with explicit unknowns, partial observations and searchable model details. Model storage stays outside cleanup estimates.
- Added synthetic coverage and desktop captures in the [Phase 3C report](docs/phase-3c-report.md).

## Unreleased — Phase 3B

- Added a Containers view for local Docker and Podman sockets, including rootless variants. Each inventory refresh requires native approval.
- Added image, container, volume and build cache details where supported. Engine totals and reclaimable estimates remain separate from filesystem scans.
- Added bounded read-only requests, cancellation, partial results, resource filters and persistent-data warnings. See the [Phase 3B report](docs/phase-3b-report.md).

## Unreleased — Phase 3A

- Added Developer Environments with explicit discovery, native folder approval, search, category and ecosystem filters, scan-based totals and restoration guidance.
- Added global cache, store, environment, toolchain, SDK and emulator location rules. The [detection guide](docs/detection.md) lists the supported layouts and overrides.
- Integrated inventory with existing scan history and storage accounting. Nested selections reuse the parent traversal. Environment storage stays outside cleanup estimates.
- Added isolated discovery, approval, persistence, accounting and interface tests. See the [Phase 3A report](docs/phase-3a-report.md).

## Unreleased — Phase 2B

- Added a Rust unit-test prototype for confirmed, recoverable moves of synthetic Cargo targets and explicit restoration.
- Added SQLite v5 operation history and recovery records independent of scan retention. Interrupted intentions require manual review.
- Added confirmation details, read-only Cleanup History and per-item outcome displays. Moving and restoring files remain unavailable in the desktop app.

## 0.1.0-alpha.1 — Unreleased

### Phase 2A.2

- Added the read-only version label, clearer folder reapproval and cancellation messages, and compact desktop layouts.
- Aligned project estimates with plan eligibility and distinguished Explorer errors from empty folders.
- Added browser coverage for keyboard navigation, the minimum window size and project estimates.
- Prepared Linux packaging, tag-based candidate builds and the [alpha release notes](docs/alpha-release-notes.md).
- Corrected Debian prerelease ordering, included the MIT and Inter font licenses in Linux packages, and added a glibc baseline check for release builds.

### Phase 2A.1

- Added root grants, project marker verification, configuration conflict detection and SQLite v4.
- Added per-item observation times, specific rejection reasons, consistent plan transitions and compact status polling.
- Applied depth limits to planning and excluded DevClean application state. Separated plan eligibility from observed storage.
- Added Linux CI and regression coverage for stale snapshots, configuration conflicts and interrupted validation.

### Phase 2A

- Added backend-owned dry-run plans with progress, rejection reasons, cancellation, expiry and revalidation.
- Added subtree metadata fingerprints, read-only verification and SQLite v3 policy revisions. Older scans require a rescan for planning.

### Phase 1.5

- Fixed mixed-project detection, link handling, protection across scan boundaries and estimates for high-risk artifacts.
- Added backend scan sessions, acknowledged controls, filesystem identity checks and historical policy refresh.
- Migrated SQLite tree rows to typed columns and bounded directory pages. Added virtualized expansion, debounced search and persistent charts.
- Added regression tests and mixed-workspace benchmarks.

### Phase 1

- Initialized the Linux desktop project and local scanner library.
- Added manual scoped scanning, progress, cancellation, project discovery and storage accounting.
- Added dashboard, interactive explorer, project and artifact views, keyboard search and local settings.
- Added read-only review previews and retained scan history.
- Added filesystem, persistence, component and browser tests and an isolated scanner benchmark.
