# DevClean milestone report

## Phase 0

The repository began empty. The Arch Linux workstation had Rust 1.101, Node 26.15.1, pnpm 12.29.0, GTK 3.24, WebKitGTK 2.54 and libsoup 3.8. No system packages were needed. The sandbox required explicit registry, display and local server access. The initial Tauri development build passed after adding the application icon. The custom-protocol build also requires the Vite output.

Created the root build configuration, pnpm and Cargo lockfiles, Tauri shell, window capability, domain types, MIT license, engineering guide, roadmap, architecture record and threat model. The library supports a desktop-free build. Linux openat2 makes the current scanner platform-specific. GTK and an XDG portal are required for the desktop.

## Phase 1

Implemented native scope selection, configurable traversal, pause and cancellation, progress, accounting, built-in ecosystem rules, artifact previews, historical snapshots and local settings. The React interface includes keyboard search, theme controls, project details, a directory tree and storage maps. No deletion command exists.

- Rust changes live in `src-tauri/src`, with a migration in `src-tauri/migrations`, integration tests in `src-tauri/tests` and a benchmark in `src-tauri/examples`.
- UI sources live in `src`, with image assets in `public`, Playwright coverage in `tests` and native screenshots in `docs`.
- The scanner uses Rustix, Rayon, Tokio, globset, Serde, rusqlite and tracing. The desktop uses Tauri 2, GIO and the dialog plugin. The interface uses React, Vite, strict TypeScript, Tailwind, Base UI primitives, Lucide, Motion, ECharts, Zustand and TanStack Query and Virtual. Development tools include Vitest, React Testing Library, Playwright, ESLint and Prettier.
- Pinned TypeScript 6 for ESLint compatibility. Re-resolved the pnpm lockfile with older compatible Inter, Lucide and Motion versions after pnpm flagged newly published packages. Used local caches and no privileged operations.

### Checks

- `pnpm install --ignore-scripts --strict-peer-dependencies`, `pnpm build` and `pnpm tauri build --debug --no-bundle` succeeded. A separate Cargo build with `--features custom-protocol` embedded the production UI.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test --locked` passed, using the manifest under `src-tauri`. Ten Rust tests passed. They cover scope validation, symlinks, hard links, permissions, races, storage accounting, protection, nesting, cancellation and persistence.
- Prettier passed. ESLint reported zero errors and two React Compiler compatibility warnings for TanStack Virtual. The project does not enable React Compiler. Four Vitest tests and one Playwright test passed. The browser test mocks IPC.
- `pnpm audit --prod` returned zero advisories. OSV returned no matches for the 418 locked Rust packages queried. These checks are dependency lookups, not a security audit.
- The native Arch desktop build ran through X11 with isolated XDG directories. A seeded folder selection and a real click on Scan produced five projects, 18 folders and 11 files. Both the app and an independent metadata walk counted 84,955,136 allocated bytes and 84,935,946 apparent bytes. The allocated total also matched GNU du. Native folder selection itself remains unverified.

### Benchmark

The optimized scanner example ran on an Intel i5-13420H with four workers, using tmpfs and immediately created fixtures. One run scanned 100,000 files and 1,001 directories in 26.62 ms. Allocated and apparent totals matched the fixture's independent metadata sums. A second scan received a cancellation request after 5 ms and returned 152.6 µs later. Peak process RSS was 13,964 KiB and whole-process CPU use was 111.06% including fixture creation and teardown. These are single-run measurements, excluding the GUI and database. UI latency and cold disk performance are unmeasured.

### Limitations and follow-up

A false positive under an unrelated nested directory led to stricter direct-child detection. A missing-settings error on an older configuration led to default field handling. The scanner uses full metadata walks. Concurrent changes, inaccessible paths, mount boundaries and shared extents can affect results. Built-in detection is heuristic. Native portal integration, UI latency and mount behavior need additional verification.

Next, validate the remaining desktop paths and design Phase 2's protected planning and revalidation model. Keep destructive execution gated on owner approval, independent review and isolated safety tests.


## Phase 1.5 — Reliability and architecture hardening

### Findings and implementation

- Confirmed with temporary workspaces that symlinks and hard links caused false protection, mixed manifests hid artifacts, and high-risk output increased estimates. A protected ancestor outside the selected root and a protected descendant inside target were both missed. The UI's path check also missed that descendant.
- Confirmed that changing retention left cached children and the active report in memory. A late cancel request returned success even after the scanner had crossed its commit boundary.
- Confirmed in headless Chrome that expanding 3,000 children mounted all 3,001 rows and that typing five characters dispatched five searches and replaced the chart.
- Added distinct observations and centralized policy, independent detection, artifact risk totals and root-relative identity checks in the Rust core. Added explicit session transitions and acknowledgements, snapshot refresh, typed SQLite rows and compact history. The frontend uses indexed entities, a virtualized tree, bounded pages and a stable chart instance.
- Files changed include the Rust scanner, model, detection, policy, identity, session, storage and desktop modules, migration 002, Cargo feature declarations, the React views, Zustand store and IPC types. Added core regression fixtures, browser and component tests, a mixed benchmark, and [architecture record 0002](decisions/0002-scan-reliability.md). No new dependencies were introduced.

### Verification

The Linux desktop build passed with `pnpm tauri build --debug --no-bundle` and `cargo build --features custom-protocol`. Rust formatting and Clippy with warnings treated as errors passed. Both the desktop and scanner-only Rust tests passed, with 21 tests each. `pnpm test` passed eight tests and `pnpm e2e` passed two headless Chrome tests. Strict TypeScript, Vite and Prettier passed. ESLint reported zero errors and two TanStack Virtual compatibility warnings for React Compiler, which is disabled.

An isolated desktop smoke test opened the native app with a temporary version 1 database. Synthetic X11 clicks were ignored, so a temporary copy of the desktop harness invoked the Scan button in the WebKit view. The actual IPC, scanner and SQLite transaction produced one mixed project with four artifacts. Allocated space was 64 KiB and estimated recovery was 16 KiB. The harness migrated the database to version 2. It used a preconfigured folder. The native chooser and real mount crossings remain unverified.

### Measurements

Single runs on Arch Linux, Intel i5-13420H, four scanner workers, release-mode Rust, fresh temporary fixtures on tmpfs. The example performs an independent metadata walk first, so the measurements reflect warm metadata. Process RSS includes fixture creation, verification and persistence. IPC figures are serialized JSON sizes before transport.

| Fixture | Scan | SQLite save | Database | Peak RSS | Cancellation |
| --- | ---: | ---: | ---: | ---: | ---: |
| 100,000 files, 1,001 directories | 38.58 ms | 2.06 ms | 589,824 bytes | 14,092 KiB | 207 µs |
| 100,600 files, 1,301 directories, 100 mixed projects | 57.78 ms | 2.20 ms | 602,112 bytes | 13,848 KiB | 221 µs |

The mixed scan matched 411,648,000 allocated and 36,958,340 apparent bytes. Its report serialized to 353,759 bytes. The first directory page contained 100 entries and 27,521 bytes. The history read took 18.76 µs. Whole-process CPU use was 107.76% including setup and teardown.

A separate 10,000-project fixture measured 6,823,936 database bytes in Phase 1 and 5,267,456 after the typed-row migration. The unpaged child response was 2,617,789 bytes. The first 200-row page was 51,841 bytes. A history read took 7.12 ms before and 1.11 ms after. The full summary grew from 3.63 MB to 3.88 MB with added project evidence. Large summary transfers remain a limitation.

Chrome measured the time from expansion to the first visible child plus two animation frames with mocked IPC. For 3,000 synthetic children, this went from 1,733 ms to 38.6 ms. Mounted rows went from 3,001 to 18. Live JavaScript heap after forced collection went from 60.1 MB to 7.46 MB. The new test loads the first 200 entries and exposes the rest through pagination. Five keystrokes generated one search request. The chart survived unrelated renders. These are local observations, not cold-disk or native browser performance guarantees.

### Remaining limitations

The identity model does not prove descendant integrity. Hard-link attribution can vary between parallel readers. Historical data is sensitive, and old snapshots require a rescan to regain estimates. Full report JSON, offset pagination and substring search still have scaling limits. The application remains read-only. Phase 2A adds planning. Phase 2B requires separate review and owner approval.

## Phase 2A — Read-only cleanup planning

### Implementation

The Cleanup Queue submits a scan ID and up to 128 candidate IDs. Rust resolves each selection from retained history, reapplies current policy, deduplicates IDs and rejects unknown or overlapping entries. The preview shows progress, validated and rejected items, reasons, risk, confidence, recovery estimates, expiration and restoration guidance. Revalidate requests a fresh plan. Cancel plan acknowledges cancellation. Restoration guidance is plain text.

A same-size file edit can leave the candidate directory identity intact. The scanner now records a deterministic metadata fingerprint for each candidate subtree, including small files omitted from the explorer. The planner checks the approved root and candidate, walks descendants through anchored descriptors, recalculates storage and compares the result with the snapshot. Only validated candidates contribute to recovery. Older snapshots require a new scan.

The process keeps 16 immutable plans with separate status and a five-minute lifetime. One validator runs at a time. Publication and inspection check retention and the SQLite v3 policy revision. A later validation can invalidate prior plans when a candidate or its root changes. The [architecture decision](decisions/0003-cleanup-planning.md) explains the bounds and trade-offs.

### Files changed

- Rust core under src-tauri/src includes cleanup/mod.rs, cleanup/model.rs, cleanup/validate.rs, fingerprint.rs, scanner.rs, identity.rs, detection.rs, model.rs, storage.rs and lib.rs. Desktop IPC lives in desktop.rs. Migration 003.sql adds policy revisions. Cargo.toml and Cargo.lock make the existing SHA-256 dependency direct.
- The renderer changes include src/cleanup.tsx, projects.tsx, api.ts and model.ts. Regression coverage includes src-tauri/tests/cleanup.rs, Rust module tests, src/workspace.test.tsx and tests/desktop.spec.ts.
- Updated AGENTS.md, ROADMAP.md, SECURITY.md, README.md, CHANGELOG.md, this report and architecture decision 0003.

### Verification

| Check | Result |
| --- | --- |
| Rust desktop and scanner-only suites | 36 passed in each configuration |
| Rust formatting and Clippy with warnings denied | Passed |
| Vitest | 11 passed |
| Playwright with mocked Tauri IPC | 2 passed |
| Prettier, TypeScript and Vite | Passed |
| ESLint | Zero errors and two existing TanStack Virtual compatibility warnings |
| Tauri debug build with bundled web assets | Passed |

Temporary fixtures covered unknown and repeated IDs, forged inputs, overlaps, stale snapshots, root replacement, renamed paths, same-size descendant edits, protection and exclusions, sensitive names, symlinks, hard links, a FIFO, incomplete evidence, validation limits, policy changes, retention, expiry, concurrent requests, cancellation and partial results. The mount error test verified rejection of EXDEV. A live mount crossing remains unverified.

A temporary desktop harness drove the actual WebKit controls against a synthetic mixed workspace. The database migrated from v1 to v3. The preview validated a Cargo target with an 8 KiB estimate. The fixture file retained its original bytes. A separate startup check of the final application binary with isolated XDG directories confirmed schema v3 and zero automatic scans.

### Remaining risks and Phase 2B gate

No unresolved correctness failure surfaced in the tested cases. The planner rejects linked trees, including some legitimate package installations. Fingerprinting adds work to scans and a preview requires another walk. A blocking filesystem call can delay cancellation. Metadata can miss edits, and files may change immediately after validation. Inode reuse, mount aliases, shared extents and concurrent renames remain relevant. See the [security policy](../SECURITY.md).

Before considering execution, independently review protection and identity checks under concurrent changes. Test mount aliases and directory replacement in isolated environments. Specify explicit confirmation, recovery, audit and verification for partial failures. Require separate owner approval for Phase 2B. Phase 2A ends with read-only previews.

## Phase 2A.1 — Correctness and release hardening

The [Phase 2A review](phase-2a-review.md) identified stale classification, lost configuration updates, time-dependent observations and path-only folder approvals. Phase 2A.1 adds project checks, object-bound grants, SQLite v4 generations, scoped settings changes, consistent depth limits and per-item observation times. The registry retains contradictions across cancellation and distinguishes unverifiable evidence from confirmed changes.

See the [implementation and verification report](phase-2a1-report.md) and [architecture decision 0004](decisions/0004-observations-and-approval.md). The Linux source build is a read-only alpha candidate. Phase 2B remains gated on a separate safety review and explicit approval.
