# DevClean Phase 2B — Recoverable cleanup prototype

## Decision

**Fixture prototype complete. Production cleanup remains NO-GO.** The Rust unit tests can move a synthetic Cargo target to quarantine and restore it. The desktop supports dry-run previews, confirmation review and read-only operation history. It exposes no move, confirmation, operation cancellation or restoration command. The test executor is absent from normal builds.

The owner authorized only the fixture prototype. Enabling production execution requires independent review and explicit owner approval. The [Phase 2A review](phase-2a-review.md), [hardening report](phase-2a1-report.md) and [alpha report](alpha-release-report.md) document the starting point.

## Phase 2B.1 — Execution and recovery

The [test harness](../src-tauri/src/cleanup/executor.rs) creates a fresh temporary directory with a workspace, a private sibling quarantine and a separate database. The harness holds an advisory lock on the directory and uses one process-local mutex to serialize scans, planning, configuration changes, moves and restores. There is no input for an existing workspace or a user-selected recovery location. The temporary fixture is discarded by the test framework after the test.

The [operation model](../src-tauri/src/cleanup/operation.rs) records the operation and plan IDs, scan ID, ordered candidate IDs, policy revision, timestamps, project, original path, proposed destination, risk, validation evidence, warnings and per-item outcomes. A restoration has its own ID, selected candidate, source receipt, original destination, policy revision, timestamps and outcome.

### Authorization

1. The backend resolves the plan from the existing registry and checks expiration, cancellation, retention and policy revision. It accepts only low-risk `cargo.target` candidates directly under a synthetic project in its own workspace. Rejected, unsupported or changed items block the entire selection before confirmation.
2. Preparation repeats validation and records the operation. The harness issues a single-use confirmation tied to the operation ID, a SHA-256 digest of the recorded operation and an unpredictable in-memory nonce. The token expires after five minutes and disappears on restart. A later plan expiry or invalidation still blocks a move.
3. Confirmation consumes the token. The harness checks the recorded digest again. For each item it reloads the live policy and retained candidate, verifies the project and subtree, commits the intention and repeats validation before moving. No token or path comes from the renderer.
4. Cancellation stops later items. A move that has already started settles before its outcome is recorded. A batch can be partially completed. An earlier verified receipt remains available after a later failure.

### Why quarantine

A desktop trash request can hand off a pathname without returning the exact durable recovery locator and identity required by the prototype. The [quarantine backend](../src-tauri/src/cleanup/recovery.rs) uses one private directory on the same device and mount, with a unique name derived from the operation and candidate IDs. It opens the original parent and quarantine using checked directory descriptors and uses Linux `renameat2` with `RENAME_NOREPLACE`. It rejects an occupied destination and has no copy, deletion, shell or cross-device fallback.

After a rename it synchronizes both parent directories, verifies the source name is absent, checks the destination identity and walks the subtree again. Renaming a directory changes its own ctime. The [relocated fingerprint check](../src-tauri/src/cleanup/validate.rs) normalizes only that root ctime for comparison and checks the live identity separately. The receipt stores the post-move identity, location and verification time.

Restoration requires a separately selected receipt and a fresh confirmation. The harness verifies the current policy, original root grant, parent identity, project markers, receipt and subtree. The original location must be vacant. A collision, changed parent, unavailable quarantine or changed object fails closed. There is no automatic alternate destination. The operator must resolve the condition and request a fresh restore. Rebuild guidance remains display text.

### Durable journal and interruption

[Migration 005](../src-tauri/migrations/005.sql) adds `cleanup_operations`, `cleanup_items` and `restore_operations`. The [store](../src-tauri/src/storage.rs) applies earlier migrations and v5 in one immediate transaction, rechecking the schema after acquiring the write lock. Scan IDs are historical references. Pruning a scan leaves its operation and recovery records intact.

The [journal](../src-tauri/src/cleanup/journal.rs) writes the operation, item states and restoration records transactionally. Intent commits before the filesystem call. A later transaction records the actual outcome. This gap matters because SQLite and filesystem renames cannot commit atomically.

On fixture restart, unfinished work without an intention is cancelled. An intention without a verified outcome becomes **uncertain** and the operation requires manual review. No uncertain move or restoration is automatically repeated. The same reconciliation runs after a failed outcome write when the database is still writable. If the database cannot be updated, the last durable record remains the evidence for review.

The prototype preserves both proposed paths for review. It does not infer success from a pathname or adopt an unverified recovery object. The restart tests reopen the database and recreate the engine inside the same temporary fixture. They do not simulate a power loss or preserve a test fixture for later use.

### Storage accounting

The journal distinguishes observed storage, estimated recoverable storage, verified bytes moved out of projects and bytes retained in quarantine. A verified restoration reduces retained bytes and preserves historical moved bytes. Free space is sampled independently with `fstatvfs` before and after the batch. The difference can reflect concurrent activity. A same-filesystem rename is never reported as physical space reclaimed.

## Phase 2B.2 — Desktop and fixture UI

The [Cleanup Queue](../src/projects.tsx) still uses the backend [dry-run preview](../src/cleanup.tsx). Review confirmation displays paths, project context, risk, estimates, rejected reasons and restoration limits. The move button stays disabled. The new [Cleanup History](../src/operations.tsx) page displays the latest 50 operations separately from scan history. It shows per-item states, receipts, restore attempts, accounting and manual-review warnings.

The only new [desktop command](../src-tauri/src/desktop.rs) is `cleanup_history`. The frontend [API](../src/api.ts) requests it without paths or operation inputs. The operation card accepts fixture callbacks in component tests for explicit confirmation, progress, cancellation and selected restoration. The shipped UI supplies no such callbacks. Browser tests use mocked IPC. There is no end-to-end renderer-to-executor transport.

## Phase 2B.3 — Verification

All filesystem-changing tests used temporary synthetic workspaces. The [Rust regression tests](../src-tauri/src/cleanup/operation_tests.rs) cover successful move and restoration, one-use confirmation, changed evidence, stale plans, policy changes, root and parent replacement, unavailable recovery storage, collisions, permission restrictions, links, protected descendants, mixed risk and partial batches. They check that unrelated fixture files remain intact.

A SQLite trigger failed an intention write before the rename. The source stayed in place. A second trigger failed the receipt write after a real rename. The journal marked the item uncertain, preserved the destination and blocked restoration. Separate tests exercised restart reconciliation, scan pruning, cancellation and migration from v4.

| Check | Result |
| --- | --- |
| Rust with desktop features | 71 passed |
| Rust without default features | 71 passed |
| Rust formatting and Clippy in both configurations | Passed with warnings denied |
| Vitest | 18 passed, including fixture confirmation, restoration and uncertain history |
| Playwright | 3 passed with mocked IPC, including disabled confirmation and keyboard access at 920 × 620 |
| ESLint | Zero errors, two existing TanStack Virtual warnings |
| Prettier, TypeScript and production frontend build | Passed |
| Tauri debug and release builds | Passed with bundled frontend and no distribution packaging |
| Native startup | Arch Linux, KDE Plasma Wayland, isolated XDG directories. Schema 5, zero scans and zero operations. GTK reported a missing optional appmenu module. |

The checks used the existing lockfiles, Node and pnpm workspace, and local Cargo cache. The native smoke test covered startup only. No real-project cleanup, privileged operations, live mount creation or publication took place.

## Production readiness

The prototype relies on exclusive control of synthetic fixtures. A normal project has other writers. An editor, build task or second process can replace a name between the final check and a rename. A descriptor pins a parent directory but does not atomically bind the source name to the observed object. Post-move checks may detect a substitution only after the wrong object has moved. The advisory lock cannot exclude unrelated processes.

Before any production enablement, require an independently reviewed way to exclude competing mutations or bind the move to the precise observed object. Review trusted confirmation and policy changes outside the renderer. Test real mount aliases, cross-device boundaries, filesystem-specific rename behavior, disk-full conditions, power loss, recovery directory durability, multi-instance coordination and conflicting restores on isolated systems. The current permission test changes mode on a fixture directory. The interruption tests simulate database failures and engine restart. They do not establish those platform guarantees.

The fingerprint covers metadata. It cannot prove content equality, reproducibility or future recoverability. The v5 schema upgrades prior databases. Earlier v4-only builds reject a v5 database, so use a separate profile for downgrade testing. **Keep production moves and restoration disabled until the safety review and owner approval.**

## Files changed

- Rust domain, validation and fixture engine under `src-tauri/src/cleanup/` in `mod.rs`, `model.rs`, `operation.rs`, `journal.rs`, `validate.rs`, `executor.rs`, `recovery.rs` and `operation_tests.rs`.
- `src-tauri/migrations/005.sql`, `src-tauri/src/storage.rs`, `src-tauri/src/policy.rs`, `src-tauri/src/desktop.rs` and `src-tauri/Cargo.toml`. The existing rustix dependency gains a test-only random-byte feature.
- `src/operations.tsx`, `src/cleanup.tsx`, `src/projects.tsx`, `src/api.ts`, `src/model.ts`, `src/state.ts`, `src/app.tsx`, `src/style.css`, `src/workspace.test.tsx` and `tests/desktop.spec.ts`.
- `AGENTS.md`, `ROADMAP.md`, `SECURITY.md`, `CHANGELOG.md` and this report. The existing alpha release preparation remains in the working tree.
