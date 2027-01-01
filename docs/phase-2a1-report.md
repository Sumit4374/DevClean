# DevClean Phase 2A.1 — Correctness fixes and release hardening

**Decision — ready for a read-only Linux source alpha. Phase 2B remains NO-GO.** The implementation resolves the reproducible classification, configuration, grant, depth, evidence and lifecycle defects in the [Phase 2A review](phase-2a-review.md). It makes the timing of individual observations visible. It cannot guarantee that a directory remains unchanged after inspection. No execution API, trash operation, release publication or push was introduced.

## Findings and resolutions

| Review finding | Resolution and verification |
| --- | --- |
| P0.1 — Stale classification | Each candidate retains its owning project identity, versioned rule, marker names and metadata, selected package manager and restoration guidance. The planner probes known markers before and after the walk. Missing manifests, changed lockfiles, a newly added package manager and a new intervening project invalidate the old assessment. [Evidence model](../src-tauri/src/model.rs) · [Validation](../src-tauri/src/cleanup/validate.rs#L49-L153) · [Tests](../src-tauri/tests/cleanup.rs#L587-L655) |
| P0.2 — Lost updates | The database checks the expected generation in an immediate transaction before applying a scoped change. Appearance updates modify only one preference. Project policy resolves the project within the transaction. Removal uses an exact stored path. A second connection with stale settings receives a conflict. The renderer loads the latest settings and reconciles selections without replaying the action. Retention is read inside the scan-save transaction. [Storage](../src-tauri/src/storage.rs#L170-L284) · [Frontend](../src/state.ts#L121-L177) · [Competing writers](../src-tauri/tests/cleanup.rs#L656-L692) |
| P0.3 — Time-dependent observations | Each item carries an observation timestamp. The preview displays local time and age, scan ID, observed size and estimated recovery. A change between item checks can still leave an earlier observation in a ready plan. The regression reproduces this window and verifies that the next contradictory validation invalidates the plan. This is an explicit limit of read-only observation. [Preview](../src/cleanup.tsx#L15-L95) · [Race test](../src-tauri/tests/cleanup.rs#L832-L858) |
| P0.4 — Root replacement | Picker approval captures device, inode, mount ID and grant generation. A replacement fails scanning until the folder is selected again. Removing and re-adding the same path makes the prior grant stale. Ordinary changes to the root directory's timestamps do not revoke its approval. [Root identity](../src-tauri/src/identity.rs#L45-L79) · [Reapproval test](../src-tauri/tests/cleanup.rs#L693-L723) |
| P1.1 — Lost negative evidence | Reconciliation happens before each progress callback. Cancellation cannot discard a change already observed. Incomplete, unreadable or budget-limited observations can mark prior evidence unverifiable. Ordinary cancellation of an unchanged request leaves earlier observations intact. [Registry](../src-tauri/src/cleanup/mod.rs#L216-L254) · [Tests](../src-tauri/tests/cleanup.rs#L724-L765) |
| P1.2 — Depth mismatch | Depth counts directory edges from the approved root for discovery and validation. An older scan with a different depth requires a new scan. A separate plan budget limits the number of inspected entries. [Depth test](../src-tauri/tests/cleanup.rs#L766-L792) |
| P1.3 — Missing evidence | Typed reasons distinguish legacy scans, directory limits, validation budgets, incomplete reads, unsupported entries and changed project evidence. A wide directory keeps its observed storage and contributes zero to plan eligibility. A limit message explains the ceiling without asking for an identical rescan. [Policy](../src-tauri/src/policy.rs#L202-L253) · [Reasons](../src-tauri/src/cleanup/model.rs#L68-L140) |
| P1.4 — Cancellation precedence | Inspection, publication and cancellation use a common transition. Terminal states are sticky. Expiry takes precedence over a missing snapshot or changed policy, followed by contradictory observations or cancellation. The reason is retained alongside the immutable plan. [Transitions](../src-tauri/src/cleanup/mod.rs#L24-L66) · [Retention test](../src-tauri/tests/cleanup.rs#L911-L935) |
| Application state | Desktop data, configuration, cache and log paths and the database and its sidecars receive independent protection. The scanner skips those paths. An enclosing candidate cannot qualify for recovery. The test places synthetic state inside a build artifact with no user protection configured. [Desktop](../src-tauri/src/desktop.rs#L314-L337) · [Test](../src-tauri/tests/cleanup.rs#L793-L831) |
| P2.1 and P3 — Polling and feedback | The UI polls a compact status and reason response. Full plan retrieval remains available for inspection. The queue separates detected storage from plan-eligible estimates. The preview labels the results as read-only observations. [IPC](../src/api.ts) · [Queue](../src/projects.tsx#L358-L435) |

## Migration and upgrade

[Migration 004](../src-tauri/migrations/004.sql) adds a configuration generation initialized to zero and sets SQLite user version 4. The policy revision remains independent. Every accepted configuration change advances the generation. Only relevant scope and protection changes advance the policy revision. The migration is transactional and preserves the previous history and settings.

Existing paths do not become grants automatically. Open **Settings**, choose each previously selected folder again and run a fresh scan. Older snapshots remain browsable. A snapshot without current classification, grant or subtree evidence cannot produce a validated plan. Tests exercised v1 history, v2 missing fingerprints, v3 legacy roots and fresh v4 initialization. [Migration test](../src-tauri/tests/cleanup.rs#L871-L910)

## Verification

Rust tests used temporary workspaces and separate SQLite files. The test suite exercises the earlier audit cases plus newly nested ownership, grant renewal, cancellation after pruning and the exact directory boundary. Frontend tests cover stale settings, folder reapproval, observation age and hiding unverifiable estimates. Tests for prior phases remain enabled.

| Check | Result |
| --- | --- |
| Rust desktop and scanner-only configurations | 54 passed in each configuration. Five unit tests, 29 cleanup integration tests and 20 scanner and Phase 1.5 tests |
| Rust formatting and Clippy | Passed with warnings denied for all targets |
| Vitest | 15 passed |
| Playwright | 2 passed using mocked Tauri IPC |
| ESLint | Zero errors. Two existing TanStack Virtual compatibility warnings in the explorer and project list |
| Prettier, TypeScript and production Vite build | Passed |
| Tauri desktop build | Passed with `pnpm tauri build --debug --no-bundle` |

The built binary started on KDE Wayland with isolated XDG directories, initialized schema v4 and ran zero automatic scans. A separate temporary harness used the current desktop commands and built WebKit UI with a preapproved synthetic root. It verified preview timestamps, cancellation and revalidation. The fixture file retained its original bytes. Native folder selection of the intended fixture remains unverified. GTK reported a missing optional appmenu module. No live mount crossing was performed.

## Performance

Repeated the [audit fixture and timing procedure](phase-2a-review.md#performance-measurements) on Arch Linux with an Intel i5-13420H, Rust 1.101, four scanner workers and warm tmpfs metadata. The fixture contained 100,200 files, 1,201 directories and 125 candidates across 25 mixed Rust, Node.js, Python and JVM projects. The planner selected up to 100 eligible artifacts. The scan comparison uses 21 alternating pairs. Planning uses ten measured runs per selection after warm-up.

| Measurement | Phase 2A | Phase 2A.1 |
| --- | ---: | ---: |
| Median scan | 35.245 ms | 37.708 ms |
| Median paired fingerprinting overhead | 3.926 ms | 2.314 ms |
| Median plan for 1 item | 2.044 ms | 2.873 ms |
| Median plan for 10 items | 15.676 ms | 19.478 ms |
| Median plan for 100 items | 149.061 ms | 179.285 ms |
| Serialized summary | 149,487 bytes | 347,907 bytes |
| SQLite after 20 snapshots | 6,909,952 bytes | 10,854,400 bytes |
| Full 100-item plan JSON | 95,382 bytes | 242,117 bytes |
| Ready-state polling response | 95,382 bytes | 32 bytes |
| Peak mixed-run RSS | 13,776 KiB | 15,200 KiB |

The extra project evidence increases snapshot and full-plan size. The 100-item plan took about 20% longer in this run. Compact polling avoids retransmitting the larger plan. The fingerprint-free control deliberately lacks planning evidence, so the comparison checked observed and detected storage and candidate counts. The paired differences ranged from −4.172 to 11.347 ms. The measurements do not establish a fingerprint speedup. Results are synthetic and exclude cold disks, network filesystems and native IPC transport.

Median cancellation latency was 0.216 ms for scanning and 0.122 ms for planning across ten trials each. These are cooperative local observations. A blocking syscall can delay cancellation.

A separate wide-directory fixture with 100,000 empty files validated in 173.32 ms. At 100,001 files the scan retained observed storage, returned zero eligible bytes and rejected the candidate with `DirectoryLimit` in 0.091 ms. These were single runs.

## Release preparation

- Version 0.1.0 is consistent across the frontend, Rust crate, Tauri configuration and interface. The release remains unpublished. Both lockfiles are retained. Source setup, upgrade instructions, prerequisites and contribution checks are updated.
- The existing screenshots show the earlier dashboard layout. The README labels them accordingly because the old estimate included artifacts excluded by current eligibility rules.
- The new [Linux CI workflow](../.github/workflows/ci.yml) checks the frontend, browser tests, both Rust configurations and the desktop build. Local equivalents passed. GitHub-hosted execution has yet to be verified.
- Linux 5.8 is the minimum for the mount ID used by root grants. The desktop needs GTK 3, WebKitGTK 4.1, libsoup 3, a graphical session and an XDG portal with a working picker. [Linux statx](https://man7.org/linux/man-pages/man2/statx.2.html) · [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)
- The project targets Debian and AppImage bundles. Before distributing packages, build on a compatible Linux baseline and verify installation, startup, portal access and upgrades on clean target systems. The local build verified the unbundled desktop binary. Package installation and signing remain outstanding. [Debian packaging](https://v2.tauri.app/distribute/debian/) · [AppImage packaging](https://v2.tauri.app/distribute/appimage/)

## Files modified

- Rust runtime under `src-tauri/src` includes `cleanup/mod.rs`, `cleanup/model.rs`, `cleanup/validate.rs`, `desktop.rs`, `detection.rs`, `fingerprint.rs`, `identity.rs`, `model.rs`, `policy.rs`, `scanner.rs` and `storage.rs`. Added `src-tauri/migrations/004.sql`.
- Frontend changes under `src` include `api.ts`, `app.tsx`, `cleanup.tsx`, `dashboard.tsx`, `model.ts`, `projects.tsx`, `settings.tsx`, `state.ts` and `ui.tsx`.
- Tests and benchmarks include `src-tauri/tests/cleanup.rs`, `phase15.rs`, `scanner.rs`, `src-tauri/examples/scan_benchmark.rs`, `src/workspace.test.tsx` and `tests/desktop.spec.ts`.
- Release and documentation changes include `.github/workflows/ci.yml`, `AGENTS.md`, `CHANGELOG.md`, `CONTRIBUTING.md`, `README.md`, `ROADMAP.md`, `SECURITY.md`, `docs/phase-report.md`, decisions 0003 and 0004, and this report.

## Remaining limits and Phase 2B prerequisites

The planner observes metadata over time. It cannot see every concurrent modification, distinguish all inode or mount reuse, prove contents are replaceable or guarantee physical recovery. A plan can grow stale between checks. Lexical application-state protection cannot identify every alias. The renderer can request policy changes and the native folder launcher resolves paths independently. The registry is process-local and has no continuous filesystem watcher.

Phase 2B requires a separate safety review and explicit owner approval. Before considering execution, demonstrate trusted confirmation, object-bound operations under concurrent mutation, safe recovery and conflict handling, durable audit records, crash reconciliation and per-item verification. Test real mount boundaries, aliases, permission failures and directory replacement in an isolated environment. The [architecture decision](decisions/0004-observations-and-approval.md) documents the current read-only boundary.
