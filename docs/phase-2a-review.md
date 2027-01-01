# DevClean Phase 2A reliability and security review

**Decision — NO-GO for Phase 2B execution.** The read-only planner is useful for reviewing storage. Its evidence does not establish that a tree remains safe to move, that the user approved the current object, or that a later operation could be reversed.

Reviewed the working tree based on `028609c`, including the local Phase 2A files, on 2027-01-01. The audit used the current source, the [engineering guide](../AGENTS.md), [security model](../SECURITY.md), [milestone report](phase-report.md), [detection rules](detection.md) and architecture records [0001](decisions/0001-desktop.md), [0002](decisions/0002-scan-reliability.md) and [0003](decisions/0003-cleanup-planning.md). Source links below point to the reviewed lines. Only this report and read-only regression tests were added or extended. No cleanup operation was run.

## Executive summary

- The backend correctly resolves selection IDs, rejects overlaps and unsafe entries, checks current policy, and counts only validated items. There is no cleanup execution command. These are meaningful safeguards for a preview.
- Two confirmed defects can give a misleading assessment of what is recoverable. A stale snapshot can validate a directory after the project marker disappears. A stale settings write can silently undo an intervening protection change.
- A concurrent edit after the first candidate was checked left a two-item plan ready. This is a demonstrated limit of the observation model. New validation can also leave older plans ready after an incomplete scan or cancellation.
- A fresh scan can accept a replacement directory at a previously selected path. The root choice binds a path. Object identity starts at scan time. The distinction matters for any future consent model.
- Both Rust configurations, frontend tests, the native build and the browser suite passed. A Wayland harness verified the preview with a preconfigured temporary root. The native picker returned a different path and the harness skipped scanning. Real mount crossings remain unverified.

**Priorities** — P0 blocks execution. P1 is an important reliability improvement. P2 is a future optimization. P3 is optional. A confirmed observation can be an expected limitation of read-only planning and still block execution. Potential concerns are identified separately.

## Confirmed findings in priority order

The reproductions use independent temporary workspaces with a database beside the scan root. Unless stated otherwise, the fixture contains `workspace/a` and `workspace/b`, each with `Cargo.toml` and `target/debug/blob` containing the eight bytes `original`. Save the configuration and report with `Store`, obtain candidate IDs from the returned summary and call `Planner::create`. Inspect stored status using `Planner::get`. Filesystem changes in race probes are simulated external changes to disposable fixtures. DevClean itself only reads scanned content.

### P0.1 — A historical classification survives loss of its project marker

**Confirmed correctness defect.** Scan the fixture, then rename `a/Cargo.toml` to `a/manual.txt`. Request the old candidate for `a/target`. It returned `Ready` with rule `cargo.target`. A fresh scan found no candidate in project A. The prior plan also remained ready.

The scanner obtains classification and restoration evidence from the project directory. The planner rechecks only the candidate binding and subtree. The workspace root and target were unchanged. A nested project's manifest or lockfile can disappear or change without affecting either. A stale npm recommendation can likewise reflect an obsolete package manager. The latter is an inference from the same code path.

**Fix** — Bind the project directory, rule version, marker names, types and relevant metadata to the observation. Recheck the classification and restoration prerequisites against the live project. Reject changed or missing evidence and invalidate earlier plans. Require a fresh scan for legacy records lacking these fields. Add tests for missing manifests, changed lockfiles and a new nested project. [Detection rules, lines 67–120](../src-tauri/src/detection.rs#L67-L120) · [Scanner classification, lines 530–559](../src-tauri/src/scanner.rs#L530-L559) · [Validation, lines 48–85](../src-tauri/src/cleanup/validate.rs#L48-L85)

### P0.2 — A stale configuration write can remove protection

**Confirmed lost update across SQLite connections.** Open two stores on the same temporary database. Read configuration B. Through A, protect `workspace/a` and save. Planning A's target returned `Rejected`. Change only the theme in the stale copy B and save it. The protected list became empty and planning returned `Ready`.

The transaction correctly increments the policy revision when replacing the configuration. It compares the incoming full configuration with the current one but has no expected revision from the caller. The desktop reads configuration before entering this transaction. Its mutex is local to one process. The test used two stores and exercised the persistence boundary. It did not require two native windows. The renderer also sends complete settings objects, so a stale settings form can overwrite newer exclusion patterns.

**Fix** — Apply narrow mutations inside a single write transaction with an expected configuration generation. Reject stale updates and reload the latest settings. Keep the policy revision for plan invalidation. Use stable keys for removals. Read retention inside the scan-save transaction. Test two connections, concurrent protection edits, stale settings forms and pruning during save. [Desktop mutation, lines 24–34](../src-tauri/src/desktop.rs#L24-L34) · [Settings and protection IPC, lines 142–209](../src-tauri/src/desktop.rs#L142-L209) · [Storage, lines 104–138](../src-tauri/src/storage.rs#L104-L138) · [Settings form, lines 87–100](../src/settings.tsx#L87-L100)

### P0.3 — A ready plan can contain an item that changed before publication

**Demonstrated race and documented design limit.** Select A and B in that order. At the first completed-item progress callback, signal another thread to overwrite A's blob with the eight bytes `modified`. Wait for its acknowledgement before allowing B to proceed. The plan returned `Ready` with two validated items. A fresh validation of A returned `DescendantChanged` and invalidated the earlier plan.

Each walk checks endpoints and descendants at different instants. Publication checks retention and policy revision. It does not revisit earlier items. A development server can also change a file after the walk has inspected that file but before the directory is closed. The controlled test established the inter-item window. The smaller intra-item window follows from the code and was not independently timed.

**Fix** — Display the observation time and avoid implying that a batch is an atomic snapshot. For future execution, require fresh per-item checks under a supported isolation mechanism. A second pass alone leaves another race. Reject execution if concurrent writers cannot be excluded or the selected object cannot be tied to the exact operation. Test edits during enumeration, after a file's final stat, between items and immediately before the proposed commit. [Plan loop and publication, lines 105–129 and 164–214](../src-tauri/src/cleanup/mod.rs#L105-L129) · [Walk, lines 130–172](../src-tauri/src/cleanup/validate.rs#L130-L172)

### P0.4 — Root authorization survives replacement of the selected object

**Confirmed behavior and consent gap.** Scan A and B. Rename the entire temporary workspace to a sibling. Create a different workspace at the original path with a new project A. The old binding was rejected. A fresh scan of the same configured path and subsequent plan returned `Ready` with a different root identity. No new picker selection was required.

The native picker opens the path and persists the string. The scanner captures the root identity later. Both revalidation checks correctly reject mismatches against the old scan. This implements path-based scanning. It does not prove approval of a replacement object. There is also no independent trusted confirmation for a renderer invoking policy changes.

**Fix** — On selection, record the root's object and mount identity and a grant generation. Require renewed native approval on replacement, ambiguous identity, aliasing or scope expansion. Preserve an explicit distinction between stable object identity and mutable change timestamps. Bind future confirmation to the actual selected objects, policy generation and operation. Test replacement between selection and scan, removal and re-addition, and same-inode aliases. [Picker, lines 111–139](../src-tauri/src/desktop.rs#L111-L139) · [Configuration, lines 38–45](../src-tauri/src/model.rs#L38-L45) · [Scanner, lines 324–363](../src-tauri/src/scanner.rs#L324-L363) · [Binding, lines 76–108](../src-tauri/src/identity.rs#L76-L108)

### P1.1 — Incomplete or cancelled revalidation can leave an older plan ready

**Confirmed lifecycle defect.** First create a ready plan for A. Add a non-UTF-8 filename under `a/target/debug` with byte sequence `bad-ff` where the last byte is hexadecimal FF. Save a fresh scan and plan its A candidate. It returned `Incomplete`. The earlier plan still reported `Ready`. As a control, adding a synthetic `.env` instead produced `Sensitive` and invalidated the earlier plan.

In a separate fixture, change A's blob and request A and B from the old scan. Cancel at progress count one. Creation returned `Validation cancelled` and the original plan remained ready, even though A's failed observation had already been collected. A cancelled request correctly publishes no new plan. The problem is that it also discards the observed change.

The invalidation list omits `Incomplete`, and publication is the only place where earlier records are reconciled. The opposite problem is also possible. A budget exhaustion on an unchanged item can invalidate an earlier plan without evidence of a change.

**Fix** — Separate negative evidence from confirmation of a change. Mark overlapping observations stale or unverifiable as soon as contradictory evidence arrives, even if the new request is cancelled. Use distinct reasons for budget exhaustion and changed objects. Test the two cases above and cancellation between the last progress event and publication. [Change classification, lines 119–133](../src-tauri/src/cleanup/model.rs#L119-L133) · [Publication, lines 107–129](../src-tauri/src/cleanup/mod.rs#L107-L129) · [Comparison, lines 305–347](../src-tauri/src/cleanup/mod.rs#L305-L347)

### P1.2 — Current scan depth and historical planning scope diverge

**Confirmed inconsistency.** Scan the fixture with the default depth of 64. Set depth to 1, then request a new plan using the old scan. The planner returned `Ready`. A fresh scan at depth 1 found zero candidates. The persisted revision changes, but the new request adopts that revision and the walk uses its own hard limit of 128 relative to the candidate.

**Fix** — Define whether depth limits discovery alone or also constrains inspection. If it is a scope limit, enforce it from the approved root and reject historical candidates outside it. Otherwise expose the separate limits and explain the additional traversal. Include depth in frontend reconciliation if it affects eligibility. [Scanner, lines 251–257](../src-tauri/src/scanner.rs#L251-L257) · [Validation, lines 88–98](../src-tauri/src/cleanup/validate.rs#L88-L98) · [Revision, lines 112–121](../src-tauri/src/storage.rs#L112-L121) · [Frontend, lines 130–140](../src/state.ts#L130-L140)

### P1.3 — A wide directory can produce a positive estimate and a permanent rescan loop

**Confirmed feedback defect.** Create 100,001 empty files in one `target/debug` directory. The scan remained complete and showed a positive apparent estimate. The fingerprint was absent. Planning returned `MissingEvidence` and recommended a rescan. Repeating the same layout cannot resolve the limit. At 100,000 files the plan validated.

**Fix** — Record a typed reason for unavailable evidence. Distinguish a legacy snapshot from a size limit. Show the ceiling and exclude the item from plan-eligible totals before selection. Keep observed storage visible. Test the exact boundary and propagation through parent hashes. [Hash limit, lines 5–6 and 38–47](../src-tauri/src/fingerprint.rs#L38-L47) · [Scanner, lines 487–501](../src-tauri/src/scanner.rs#L487-L501) · [Estimate, lines 171–186](../src-tauri/src/policy.rs#L171-L186) · [Rejection message, lines 90–96](../src-tauri/src/cleanup/model.rs#L90-L96)

### P1.4 — A policy change can be masked by cancellation

**Confirmed status inconsistency.** Create a ready plan, protect its project, then call cancel before inspection. The registry returned `Cancelled`. Inspection first would have recorded `Invalidated`. Cancellation checks elapsed time but skips the revision and retention query. Both states prevent use of the preview.

**Fix** — Centralize transitions and define precedence for expiry, invalidation and cancellation. Keep the reason for invalidation in the result. Test pruning and policy changes immediately before cancellation. [Registry, lines 29–42 and 223–258](../src-tauri/src/cleanup/mod.rs#L223-L258)

### P2.1 — Repeated queries transfer more data than needed

**Confirmed design cost.** The 100-item plan serialized to 95,382 bytes. While the dialog remains active the renderer retrieves and replaces the complete view roughly once per second. The planner also decodes the full summary for a single selection. The measured local cost was small for this fixture. Large workspaces and repeated requests increase allocation and IPC traffic.

**Fix** — Add a small status response or versioned notification with a polling fallback. Avoid cloning and rendering unchanged payloads. Profile an indexed candidate lookup against the current full-summary approach before introducing more tables. [Frontend polling, lines 128–149](../src/cleanup.tsx#L128-L149) · [Registry inspection, lines 223–232](../src-tauri/src/cleanup/mod.rs#L223-L232) · [Summary loading, lines 198–226](../src-tauri/src/storage.rs#L198-L226)

### P3 — Improve the review vocabulary

Expose the age of each observation, the scan ID and a short explanation of why review-required or linked trees have different estimates. Use a distinct label for snapshot estimates and validated estimates in history. The historical total is saved at scan time and can differ from current policy. [History, lines 333–365](../src-tauri/src/storage.rs#L333-L365) · [Queue, lines 358–432](../src/projects.tsx#L358-L432)

## Current implementation and safeguards

### Selection, filesystem evidence and policy

| Area | Assessment |
| --- | --- |
| IPC and candidate ownership | The request accepts only a positive safe-integer scan ID and 1–128 unsigned safe-integer IDs. Unexpected fields fail deserialization. Duplicates are removed in first-seen order. Unknown IDs receive individual rejections. Both ends of a component-wise path overlap are rejected. A mixed plan can be ready with rejected items. Only validated sizes enter its total. [Request](../src-tauri/src/cleanup/model.rs#L8-L54) · [Resolution](../src-tauri/src/cleanup/mod.rs#L90-L104) · [Overlap](../src-tauri/src/cleanup/mod.rs#L261-L304) |
| Scope and identity | A binding contains the configured root, a strict relative path and root and object metadata. Empty, absolute, parent, dot and NUL-containing relative paths fail. Reopening uses Linux `openat2` with `BENEATH`, `NO_XDEV` and `NO_SYMLINKS` below the root. Root lookup permits reaching an approved mount but rejects symlinks. Device, inode, type, ctime and size are compared. A moved project or missing candidate normally fails lookup. [Identity](../src-tauri/src/identity.rs#L45-L130) · [Root open](../src-tauri/src/scanner.rs#L64-L72) |
| Protection and exclusions | Explicit protection intersects both ancestors and descendants, including ancestors above the root. Exclusion globs apply to relative paths and basenames. New nonempty patterns block older summaries until rescan. The planner rejects blocked items and checks descendants again. The policy is lexical. Protected paths are review restrictions. Excluded paths also reduce discovery. [Policy](../src-tauri/src/policy.rs#L83-L170) · [Validation](../src-tauri/src/cleanup/validate.rs#L48-L72) |
| Sensitive names | Exact names and selected prefixes and suffixes are checked. A synthetic `.ssh` directory under an approved parent was indexed and its storage counted. The scanner suppresses candidate discovery there. It does not skip all sensitive directories during enumeration. The planner rejects sensitive descendants. This is a privacy limitation. An arbitrary secret name or a case variant can escape the heuristic. [Names](../src-tauri/src/policy.rs#L8-L31) · [Enumeration](../src-tauri/src/scanner.rs#L189-L226) · [Suppression](../src-tauri/src/scanner.rs#L531-L536) |
| Links and special objects | Scanning records symlink metadata without traversing targets. Hard-linked objects are deduplicated by device and inode and charged shared bytes are removed from estimates. Planning rejects any symlink, multiply linked file or special entry, including a link pointing inside the approved root. This conservatively excludes many pnpm trees. [Scanner](../src-tauri/src/scanner.rs#L211-L280) · [Planner](../src-tauri/src/cleanup/validate.rs#L130-L157) |
| Missing evidence and I/O | Incomplete, excluded, unreadable, sensitive, low-confidence and high-risk selections cannot contribute to recovery. Missing v2 fingerprints fail closed. Non-UTF-8 names cause partial scans. Failed enumeration or descriptor checks stop validation. A regular file opened with `O_PATH` may be unreadable for content recovery. [Validation](../src-tauri/src/cleanup/validate.rs#L32-L85) · [Migration](../src-tauri/migrations/003.sql#L1-L3) · [Legacy test](../src-tauri/tests/cleanup.rs#L499-L541) |
| Storage | Apparent length and allocated blocks are recomputed and compared with the scan. Counts are estimates. Reflinks, open handles, snapshots, compression and shared extents can change actual space released. A trash operation on the same filesystem generally retains the allocation. [Accounting](../src-tauri/src/scanner.rs#L107-L112) · [Validation](../src-tauri/src/cleanup/validate.rs#L72-L85) |

### What the fingerprint establishes

The scanner and planner hash the same metadata representation. An entry includes a length-prefixed UTF-8 name, device, inode, mode, link count, size, block count, ctime and mtime including nanoseconds. Each directory contributes its own metadata using an empty name. Sorted entry hashes form a directory digest. A second domain tag and sorted child digests form the subtree digest. The scanner folds the tree from leaves upward and includes small files omitted from the explorer. Missing child evidence propagates upward. [Fingerprint implementation](../src-tauri/src/fingerprint.rs#L8-L88) · [Aggregation](../src-tauri/src/scanner.rs#L467-L499)

Matching digests support equality of the recorded metadata observations under the same encoding. Sorting makes enumeration order irrelevant. The parent includes named child metadata and a separate set of child subtree digests. Child digests are not explicitly paired with names. The child directory's own identity ordinarily connects the two. A future format should bind each child digest to the exact parent entry and version the format in the snapshot.

The digest excludes contents, ownership fields, ACLs, extended attributes, mount IDs, inode generation and access time. It cannot establish content equality, provenance, rebuildability, or the absence of concurrent writes. A same-size edit usually changes ctime and was detected in the existing regression test. A coarse timestamp, reused inode, cached metadata or alias can obscure a change. Neither walk obtains an atomic snapshot. Hashes also provide no authentication against a writer that can replace the local database. [Edit regression](../src-tauri/tests/cleanup.rs#L142-L157) · [Threat model](../SECURITY.md)

### Synchronization and lifecycle

- **Scanning.** The desktop takes the session lock before reading configuration. A second start is rejected. Settings changes are blocked while the scan is active in the same process. Worker checkpoints acknowledge pause and cancellation. The saving boundary prevents late cancellation. The UI checks session ID and increasing sequence, polls while active and refreshes history on completion. A paused scanner does not suspend a separate planner. [Desktop](../src-tauri/src/desktop.rs#L23-L43) · [Scan execution](../src-tauri/src/desktop.rs#L230-L279) · [Session](../src-tauri/src/session.rs#L83-L169) · [Frontend](../src/state.ts#L170-L217)
- **Planning.** A process-local gate rejects concurrent creation. The source transaction reads a retained snapshot, policy revision and configuration. The database mutex is released for the walk. Publication and inspection check the revision and scan existence. The process can scan and plan simultaneously. No lock-order cycle was found among the reviewed paths. The process mutex cannot serialize separate application instances. [Source transaction](../src-tauri/src/storage.rs#L191-L209) · [Registry](../src-tauri/src/cleanup/mod.rs#L84-L130)
- **Plan lifetime.** The registry retains 16 records and evicts the oldest on the seventeenth creation. Returned views are copies. Status changes separately from the plan. The five-minute timer uses wall and monotonic time and is evaluated on access. Terminal states cannot return to ready. Inspection does not inspect disk again. Cancelling an active request sets a flag checked at item and entry boundaries. A blocked syscall can delay completion. [Registry](../src-tauri/src/cleanup/mod.rs#L21-L56) · [Cancellation](../src-tauri/src/cleanup/mod.rs#L223-L258) · [Expiry test](../src-tauri/src/cleanup/mod.rs#L349-L376)
- **Persistence and crash behavior.** SQLite transactions group scan rows, history and retention. Configuration and policy revisions commit together. An interrupted write should roll back under SQLite's normal journal guarantees. A crash loses in-memory plans and active progress. The audit did not inject power loss, disk exhaustion or corruption. No filesystem cleanup journal exists. [Storage](../src-tauri/src/storage.rs#L55-L95) · [Save transaction](../src-tauri/src/storage.rs#L136-L190)
- **Renderer.** The preview subscribes before creation, filters progress and hides estimates on terminal states or inspection errors. Closing requests cancellation. The queue only supplies IDs. React renders restoration guidance as text. The initial progress event is matched by scan ID before a plan ID is known. A delayed event from another request for that scan could bind the wrong pending ID. This is a potential race. Use a backend-issued handle before work begins. [API](../src/api.ts#L50-L60) · [Preview](../src/cleanup.tsx#L93-L171)

### Destructive operation review

The registered Tauri handlers expose scan, history, settings, navigation and read-only plan operations. There is no cleanup, trash, arbitrary filesystem or shell execution handler. The window capability grants event listening and unlistening. The desktop creates local application data and writes SQLite. Retention deletes database rows. Removing a root or policy edits configuration. The explicit open-folder action launches a desktop URI handler. The clipboard action writes a path. These are separate from modifying scanned files. [Handler list](../src-tauri/src/desktop.rs#L281-L325) · [Capabilities](../src-tauri/capabilities/main.json#L1-L5) · [Folder actions](../src/ui.tsx#L96-L123)

A forged plan payload cannot prescribe paths or estimates. The wider IPC surface can change settings, remove protections by index or disable a project's protection. A renderer authorized to call those controls can alter the policy before planning. A revision then reflects the changed policy. This is an authority limitation for Phase 2B. A trusted confirmation boundary must cover policy relaxation as well as the operation. [Policy controls](../src-tauri/src/desktop.rs#L143-L209)

## Remaining risks and missing adversarial tests

These are code-review concerns unless a reproduction above establishes otherwise.

| Priority | Risk and proposed test |
| --- | --- |
| P0 | A directory descriptor remains valid after a rename. A child can be moved outside the original tree while an anchored reader still holds it. Exercise concurrent directory exchange, rename out and back, and replacement by a link between enumeration, stat and open. Verify that no future action targets a replacement. [Walk](../src-tauri/src/cleanup/validate.rs#L130-L172) |
| P0 | `statat` can observe metadata at a mount point before the constrained open. A different device is rejected and `NO_XDEV` should reject nested bind mounts. Root aliases and overlapping subtrees reached through separate mounts can evade path-based overlap checks. Test real same-device and different-device mounts in a disposable, authorized environment. The current EXDEV unit test checks mapping only. [Scanner](../src-tauri/src/scanner.rs#L202-L217) · [Planner](../src-tauri/src/cleanup/validate.rs#L130-L155) · [EXDEV test](../src-tauri/src/cleanup/validate.rs#L176-L184) |
| P0 | The database and app data directory are not explicitly excluded from selected scope. An approved parent could include the application's own state. Test a synthetic app-data subtree and separate aliases. Protect application state independently of user rules. [Desktop setup](../src-tauri/src/desktop.rs#L287-L300) · [System paths](../src-tauri/src/policy.rs#L8-L11) |
| P1 | GIO resolves a pathname after the checked descriptor has been dropped. A renamed path can lead the file manager elsewhere. This is a separate navigation risk. Test with a mocked launcher and a synthetic path swap. [Open folder](../src-tauri/src/desktop.rs#L212-L229) |
| P1 | A pending scan can be paused during aggregation. Worker counters cover readers, while root reopening and classification have separate checkpoints. Test pause at the final worker boundary, concurrent planning and saving, and failed SQLite writes. [Scanner](../src-tauri/src/scanner.rs#L450-L512) · [Session](../src-tauri/src/session.rs#L157-L198) |
| P1 | The planner bounds entry count and recursion but not elapsed I/O time. A blocked directory read can monopolize the only validator. Test permission changes, descriptor exhaustion, interrupted reads and cancellation during a slow read. Add a bounded request queue and explicit busy feedback. [Limits](../src-tauri/src/cleanup/mod.rs#L21-L23) · [Traversal](../src-tauri/src/cleanup/validate.rs#L88-L118) |
| P1 | The scanner caps indexed nodes at 250,000, distinct linked inodes at 500,000 and workers at eight. Small files can greatly exceed the node cap. Parallel listings can accumulate before the aggregate cap is checked. Long path strings and marker sets add memory. Stress test deep and wide trees under a memory budget. [Limits](../src-tauri/src/scanner.rs#L22-L46) · [Batching](../src-tauri/src/scanner.rs#L394-L447) |
| P2 | Repeated IPC calls can queue blocking jobs before the planning gate. Decoding a large summary and cloning views can contend with scan commits. Measure 128-item previews, large histories and repeated requests across two windows. Bound in-flight work before dispatch. [Desktop](../src-tauri/src/desktop.rs#L45-L78) · [Registry](../src-tauri/src/cleanup/mod.rs#L90-L105) |
| P2 | Add a controllable clock for wall-clock jumps, monotonic expiry and suspended devices. Test retained plans after a failed inspection and a late progress event for a previous plan on the same scan. [Expiry](../src-tauri/src/cleanup/mod.rs#L29-L42) · [Event handling](../src/cleanup.tsx#L93-L126) |

## Verification and test quality

The existing suite covers real temporary fixtures, mixed ecosystems, link accounting, root replacement, partial scans, snapshot pruning, stale commands, selection validation and policy changes. The browser suite mocks native IPC. The original expiration test forces an elapsed deadline. It does not exercise a full five-minute wait. Several earlier race tests use callbacks at deterministic boundaries. This is good for repeatability but leaves narrower syscall races uncovered.

Added six Rust tests for cancellation at final progress, independent copies and registry eviction, pruning during validation, internal pnpm-style symlinks, migration of a v2 snapshot without fingerprints, and invalid UTF-8 entries. Added a component test for hiding stale estimates after an inspection error and revalidating with a new ID. Existing tests remained enabled. Confirmed defects are documented as reproductions rather than encoded as desired behavior. [Rust additions](../src-tauri/tests/cleanup.rs#L411-L551) · [Frontend addition](../src/workspace.test.tsx#L330-L346)

| Check | Result |
| --- | --- |
| Rust desktop tests | 42 passed, including 18 cleanup integration tests |
| Rust scanner-only tests | 42 passed with `--no-default-features` |
| Rust formatting and Clippy | Passed with `--all-targets -- -D warnings` for Clippy |
| Vitest | 12 passed |
| Playwright | 2 passed with mocked native IPC |
| ESLint | Zero errors. Two existing React Compiler compatibility warnings for TanStack Virtual in `explorer.tsx` and `projects.tsx` |
| Prettier, TypeScript and Vite | Passed |
| Tauri debug build | Passed with bundled frontend and `--no-bundle` |

The checks used the repository's lockfiles and local Cargo cache. Rust builds used a temporary target directory. The following commands can be run from the repository root with the local toolchain and dependencies present.

```sh
pnpm lint
pnpm test
pnpm build
pnpm exec prettier --check .
pnpm e2e --reporter=line
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --offline --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --offline --locked
cargo test --manifest-path src-tauri/Cargo.toml --offline --locked --no-default-features
pnpm tauri build --debug --no-bundle
```

### Native Wayland validation

The session reported KDE and Wayland. The test forced `GDK_BACKEND=wayland` and removed `DISPLAY` from the child environment. A temporary Tauri harness included the unmodified desktop command module and the built frontend, with isolated XDG data, configuration, cache and state directories. It clicked the real WebKit controls inside its own window. A document-title callback recorded successful preview, cancellation and revalidation. The SQLite database contained one scan of the preconfigured temporary root, and the synthetic file retained its original 1,024 bytes. The harness used a separate startup wrapper. The production binary was built independently.

A second run invoked **Choose folders** through Settings using the real dialog plugin. The picker returned a path other than the exact synthetic root. The harness stopped before scanning and the isolated database contained zero scans. Selection of the intended directory through the native chooser remains unverified. No unrelated project was scanned. GTK reported a missing `appmenu-gtk-module` during startup. The preview still worked.

No privileged operations, mount creation or system changes were used. Real mount behavior requires a separate isolated test environment.

## Performance measurements

Arch Linux, Intel Core i5-13420H, Rust 1.101.0, release-mode scanner-only builds, four workers and fresh temporary fixtures on tmpfs. These are warm metadata measurements. They exclude cold disks, real-world project churn, network filesystems and native IPC transport. The benchmark harnesses were temporary. The recipe below specifies the fixtures and timing boundaries.

### Mixed development workspace

Create 25 sibling projects `proj-000` through `proj-024`. In each, write two bytes `{}` to `Cargo.toml`, `package.json`, `package-lock.json`, `pyproject.toml`, `pom.xml`, `build.gradle`, `target/.rustc_info.json` and `.venv/pyvenv.cfg`. Under each of `target/debug`, `node_modules`, `__pycache__` and `build/classes`, create ten folders `pkg-0` through `pkg-9`. Each contains 100 files `asset-0` through `asset-99` of 1,024 zero bytes. The result was 100,200 files, 1,201 directories, 125 candidates and a 149,487-byte summary. The Python environments were high risk and excluded from the 100-item planning set.

| Scan measurement | Samples | Minimum | Median | Maximum |
| --- | ---: | ---: | ---: | ---: |
| Control without fingerprint work | 21 | 28.279 ms | 32.431 ms | 37.365 ms |
| Current scanner | 21 | 31.910 ms | 35.245 ms | 41.720 ms |
| Paired difference | 21 | −3.028 ms | 3.926 ms | 10.547 ms |

The median paired difference was about 12% of the control median. The ratio of the two independent medians gives an 8.7% increase. The difference reflects run-to-run variation and the use of paired samples. Some pairs ran faster with fingerprinting. The measurement includes hashing, sorting and fingerprint bookkeeping. It does not isolate SHA-256 alone.

To reproduce, compile the ordinary library and a second scanner in a temporary Rust example. Use the same scanner and session source via `#[path]`, with the original model, identity, policy and detection logic. Supply a benchmark-only fingerprint module with zero-sized `DirectoryHash` and `TreeHash` types, no-op `add` methods and `finish` returning `None`. The control is for scan timing alone. Warm both variants once and verify equal storage and candidate counts. Alternate which runs first for 21 pairs. Time each `scanner::scan` with a fresh control and a no-op progress callback. Subtract the matched control from each production timing before sorting.

### Planning and persistence

Save a real report, then save 20 further scans at default retention. For each selection size take the first eligible candidates from the newest summary. Discard the first plan and time the next ten. Measure complete `Planner::create`, the interval between zero and final progress, and `Planner::get` plus JSON serialization. All measured plans validated.

| Selection | Create median | Create range | Validation median | Inspect and serialize median | JSON bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 item | 2.044 ms | 1.991–2.497 ms | 1.347 ms | 0.010 ms | 1,520 |
| 10 items | 15.676 ms | 15.414–16.209 ms | 14.828 ms | 0.023 ms | 10,017 |
| 100 items | 149.061 ms | 147.863–152.903 ms | 148.067 ms | 0.111 ms | 95,382 |

| Scans written | Retained | SQLite main file bytes |
| ---: | ---: | ---: |
| 1 | 1 | 376,832 |
| 2 | 2 | 724,992 |
| 5 | 5 | 1,748,992 |
| 10 | 10 | 3,469,312 |
| 20 | 20 | 6,909,952 |
| 21 | 20 | 7,254,016 |

The twenty-first save inserts before pruning. The database grew despite retention, so a snapshot count is not a disk-space ceiling. This measurement excludes temporary journal files. Peak process RSS was 13,776 KiB. The entire mixed run used 4.177 seconds of user CPU and 6.017 seconds of system CPU over 4.708 seconds of wall time. These figures include fixture creation, all repeated scans, persistence, planning, cancellation and temporary fixture teardown. They exclude compilation and the desktop. Measure with Python `resource.getrusage(resource.RUSAGE_CHILDREN)` around a single invocation of the compiled example.

### Cancellation and directory limits

For ten trials each, signal the worker at initial scan or plan progress, wait 5 ms and request cancellation. Measure from the request to the worker returning its cancellation error. The 100-item plan used the mixed fixture above.

| Operation | Minimum | Median | Maximum |
| --- | ---: | ---: | ---: |
| Scan | 0.128 ms | 0.155 ms | 0.294 ms |
| Planning | 0.023 ms | 0.025 ms | 0.031 ms |

These are cooperative cancellation observations with fast local I/O. They are not an upper bound for blocked syscalls.

For each wide-directory case, create a fresh root with `Cargo.toml` containing `[package]` and empty `target/debug/object-N` files starting at zero. Run one release scan, save it and plan the target. Peak process RSS across both cases was 14,476 KiB.

| Files in one directory | Scan | Planning | Outcome |
| ---: | ---: | ---: | --- |
| 100,000 | 131.03 ms | 184.54 ms | Ready |
| 100,001 | 112.43 ms | 0.086 ms | Missing evidence |

Only three directory nodes were indexed in both cases. The higher count skipped completion of the fingerprint and the planner rejected it before traversal. The two scan timings are single observations.

### Frontend responsiveness

Use the [existing browser fixture](../tests/desktop.spec.ts#L104-L246) with 3,000 virtualized children, a 1,320 × 860 viewport and headless Chrome against the production Vite preview. In the page, record `performance.now()` before clicking the button, wait for the target text and two further animation frames, then record elapsed time. Repeat 12 times, discarding the first two. Collapse the tree or close the preview between trials.

| Interaction | Minimum | Median | Maximum |
| --- | ---: | ---: | ---: |
| Expand sample until `package-0` appears | 36.0 ms | 39.2 ms | 41.5 ms |
| Open dry-run preview until `Validated (1)` appears | 50.6 ms | 57.0 ms | 59.4 ms |

The preview used a mocked single-item response. The browser numbers do not include actual planning, Wayland input latency or native WebKit rendering. The repository's [scanner benchmark](../src-tauri/examples/scan_benchmark.rs) also provides an independent storage check and a separate mixed layout.

## Proposed Phase 2B architecture

This is a design for later review. A plan remains an observation and grants no execution permission. The initial supported set should be small, with a recoverable route for every item. There should be no permanent-delete fallback.

1. **Trusted confirmation.** A native confirmation surface should display the exact approved root, selected paths, risk, latest evidence, recovery destination, estimated storage and limits. Explain that moving to trash usually leaves the same disk space allocated. Require a fresh, single-use confirmation bound to an operation ID, item identities, policy generation and expiry. A renderer-supplied boolean or old plan ID is insufficient.
2. **Coordinate work.** Serialize operations against scanning, policy changes, retention and other instances through a documented lock protocol. Keep SQLite write transactions short. Reject a second operation and allow cancellation before each item. A lock used only by DevClean cannot exclude compilers, editors or other processes.
3. **Revalidate at the operation boundary.** Reopen approved roots, verify mount and object identity, check project markers, current protections and the complete candidate tree. Reject new evidence, inaccessible entries, changed size or unknown recovery conditions. Keep descriptors alive where useful. Linux pathname operations can still race after a successful check. A pathname-based trash API must not be treated as an atomic compare-and-move primitive. Require a supported mechanism that excludes competing mutations or binds the operation to the observed object. Decline when this cannot be established.
4. **Choose a recoverable backend.** Prefer native trash only where the backend supports the required identity, recovery and verification guarantees. A successful URI handoff alone is insufficient. A separately reviewed alternative is owner-private, same-filesystem quarantine with a unique destination and collision protection. It must address source-name replacement, permissions, mount aliases, quota and durability. Cross-device copy followed by removal, silent fallback to permanent deletion and untracked trash entries are outside the proposed initial scope.
5. **Journal before acting.** Persist a local operation record and per-item intent before any filesystem change. Include a versioned evidence reference, policy generation, original location, expected object, proposed recovery locator, timestamps and status. Protect paths as sensitive data. Keep recovery records independent of scan retention. A database commit cannot be atomic with a filesystem change. Record the committed outcome and verification separately.
6. **Handle interruption and partial results.** Use explicit item states for pending, validating, skipped, prepared, committed, verified, failed, cancelled and uncertain. A cancellation request stops the next item. Once a commit starts, allow that item to settle and report its actual outcome. After a crash, inspect both locations and the recovery receipt. An ambiguous result requires manual review. Never retry an uncertain move automatically. Preserve successful item receipts if later items fail.
7. **Restore without overwriting.** Require an explicit restore request and fresh authorization for the destination. Verify the recovery locator and expected object. An occupied destination, missing parent, changed root or expired trash entry needs a clear explanation and a user-approved resolution. Keep recovery available independently of restoration commands. Display rebuild guidance as text and never run project scripts.
8. **Verify and report.** Check the original location, the recovery destination and object identity. Reconcile the explorer and invalidate overlapping plans. Report per-item outcomes, actual recovery availability, observed moved bytes and separately measured free-space change. Use a fresh scan and filesystem free-space measurements with caveats for concurrent activity. A reduction in visible project storage does not establish physical reclamation.

### Decline conditions and readiness gates

Decline if scope or identity is uncertain, protection or evidence changed, a link or mount alias is unresolved, access is incomplete, the project may contain irreplaceable files, the recovery destination is unavailable, or the backend cannot verify a recoverable outcome. The same applies when a journal cannot be written durably, concurrent activity cannot be controlled, or the user has not confirmed the precise operation.

Before requesting owner approval, resolve P0.1–P0.4, reconcile stale results and cancellation, and demonstrate a safe recovery model under adversarial rename, mount, permission, disk-full, crash and restoration-conflict tests. Obtain an independent review of the trusted confirmation and filesystem operation boundaries. If the platform cannot meet these conditions, retain the read-only workflow.

**Final decision — NO-GO for Phase 2B execution.** Phase 2A can remain available for review with the documented limitations. This audit authorizes no execution work.
