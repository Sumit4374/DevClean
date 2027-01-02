# DevClean Phase 4A — Recoverable cleanup integration

**Restricted desktop workflow verified. Production execution is NO-GO.** The test desktop moved a synthetic Cargo target into quarantine and restored it after two separate native approvals. An adversarial test demonstrated that a competing writer can substitute the source immediately before either rename. The wrong object can move before DevClean detects the substitution.

The ordinary Linux desktop remains read-only. Its cleanup commands create, inspect and cancel previews and read history. Only a separate, explicitly launched Rust unit test registers move and restoration handlers. No package was published.

## Native desktop verification

On Arch Linux with KDE Plasma Wayland, an isolated test window started with zero scans and zero operations. A temporary capture harness drove the React controls in WebKitGTK. The project owner selected **Yes** in both native dialogs. The harness checked for a committed recovery receipt before reopening the journal and for a recorded restoration before capturing the final screen.

| Step | Observed result |
| --- | --- |
| Start scan and select a target in Cleanup Queue | Two synthetic projects were available. The selection contained only `project-0/target`. |
| Dry-run preview and confirmation review | One validated low-risk Cargo target with 8 KiB of allocated storage. |
| Confirm move and approve the native prompt | A verified receipt recorded 8 KiB moved and retained. |
| Reopen journal and review restoration | The receipt still identified the original project and both paths. |
| Confirm restoration and approve the second prompt | The item was marked restored. The receipt showed 8 KiB restored, 0 B retained and 0 B observed free-space change. |

The screenshots are unedited WebKitGTK captures of the synthetic workspace from an intermediate development build. The temporary capture code automated clicks and wrote PNGs. The owner answered the native dialogs directly. The captures predate the final interruption handling and history controls. They show the application window.

[Dry-run preview](phase-4a-preview.png) · [Quarantine receipt](phase-4a-quarantine.png) · [Restoration review](phase-4a-restore-review.png) · [Final receipt](phase-4a-restored.png)

![Cleanup History after restoring the synthetic Cargo target](phase-4a-restored.png)

### Run the restricted desktop

From the repository root, with the existing Linux desktop prerequisites and locked dependencies installed, run the following in a graphical session. The test creates its own temporary workspace, sibling quarantine and SQLite journal. The XDG profile also stays separate.

```sh
pnpm build
profile=$(mktemp -d)
XDG_DATA_HOME="$profile/data" XDG_CONFIG_HOME="$profile/config" \
XDG_CACHE_HOME="$profile/cache" XDG_STATE_HOME="$profile/state" \
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib \
  --features custom-protocol cleanup::desktop_fixture::recovery_desktop \
  -- --ignored --exact --test-threads=1
```

Select **Start scan**, open **Cleanup Queue**, select a generated target and open **Dry-run preview**. Review the evidence, choose **Review confirmation** and **Confirm move**, then inspect the native paths before answering. In **Cleanup History**, reopen the journal, choose **Review restoration** and **Confirm restoration**, then inspect the second dialog. Each approval expires after 60 seconds. Closing the test discards the fixture.

## Architecture and eligibility

- [Test boundary](../src-tauri/src/cleanup/mod.rs) and [desktop harness](../src-tauri/src/cleanup/desktop_fixture.rs) keep the executor and recovery code under `cfg(test)`. The interactive test also requires desktop and custom-protocol features. Its separate Tauri builder exposes no root picker or arbitrary path parameter. The [normal builder](../src-tauri/src/desktop.rs) has no execution handler.
- [Fixture engine](../src-tauri/src/cleanup/executor.rs) seeds two direct Cargo projects for the desktop. Each target contains a cache tag and generated object under `debug`. The engine records the seeded identities. Only those exact `cargo.target` directories with low risk, high confidence, complete evidence and matching layout qualify. A rejected item blocks consent for the batch.
- [Policy](../src-tauri/src/policy.rs), [identity](../src-tauri/src/identity.rs) and [validation](../src-tauri/src/cleanup/validate.rs) check current grants, root and project identity, marker evidence, path containment, exclusions, protection, depth, mount boundaries and the metadata fingerprint. The planner checks overlap, snapshot retention, revision and expiry. Linked, sensitive, incomplete and changed candidates fail validation. The quarantine sits outside the only approved scan root.
- Shared caches, containers, developer environments, toolchains, source files, credentials, models, datasets and checkpoints are outside the allowed fixture layout. A project newly classified as inventory blocks restoration. Model-weight evidence blocks a move. The scanner and planner retain their existing broader read-only coverage.
- The renderer submits a plan ID for a move or an operation and candidate ID for restoration. Rust resolves the records and prepares a native warning with exact paths. The backend binds a random nonce to the operation digest and a monotonic 60-second deadline. It consumes consent once and checks expiry before each rename. The renderer receives no token. Preview approval and restoration approval are separate.
- [Recovery endpoints](../src-tauri/src/cleanup/recovery.rs) require the original project, private quarantine and matching mount identities. They use descriptor-relative lookup with symlink and mount traversal restrictions. A no-replace rename protects existing destinations. There is no copy fallback or alternative restore location. Both parents are synchronized and the relocated object is checked before recording success.

## Operation lifecycle and recovery

| Stage | Behavior |
| --- | --- |
| Pending validation and validated | The queue requests a fresh plan. The preview groups validated and rejected items with reasons, timestamps and estimates. Validation grants no authority. |
| Awaiting confirmation | Rust checks the complete selection again. A declined prompt cancels the request. Changed records or expired approval block execution. |
| Executing | The [v5 journal](../src-tauri/src/cleanup/journal.rs) commits each intention before the syscall. The engine checks identity and policy again after that commit. Progress reports individual outcomes. Cancellation stops at a safe boundary and preserves earlier receipts. |
| Completed, partially completed, failed or cancelled | Independent ordinary failures can leave other items eligible to proceed. An uncertain outcome stops the batch. The operation and individual results are recorded separately. |
| Recovery available | Cleanup History shows project, date, original path, quarantine location, size, receipt and failure details. Restoration requires a fresh check of the receipt, current policy and vacant original path, followed by separate consent. |
| Restored | The terminal restore timestamp, receipt and updated totals commit together. Each attempt has its own ID so a stale cancellation cannot cancel a later attempt. |
| Outcome uncertain | An interrupted intention or unverifiable result requires manual review. Reconciliation observes both names when possible. It never replays the move. An unfinished restore blocks retries and the interface reports unknown retained bytes. |

History and receipts survive scan pruning. The automated restart test reopens the same temporary database with a fresh engine, restores a target after the original scan is pruned and checks the result after another restart. The native **Reopen journal** action reopens the connection and invalidates in-memory plans. These checks cover engine restart and journal reopening. A new test process creates a new fixture. Cross-process recovery of a persistent workspace remains unverified.

[Operation records](../src-tauri/src/cleanup/operation.rs) keep observed and estimated storage separate from moved, retained and restored bytes. The free-space difference uses available filesystem blocks sampled around the move batch. Other activity can change it. A same-filesystem move retains the data and releases no space by itself. Permanent disposal is outside this phase.

## Verification

| Check | Result |
| --- | --- |
| Rust tests with default desktop features | 107 passed, zero failures |
| Rust tests with `--no-default-features` | 107 passed, zero failures |
| [Recovery tests](../src-tauri/src/cleanup/operation_tests.rs) | 28 passed within each suite |
| Rust formatting and Clippy | Passed. Clippy used all targets and denied warnings for core, desktop and desktop with custom protocol. |
| Frontend unit tests, TypeScript and Prettier | 26 tests passed. Type and formatting checks passed. |
| ESLint | Zero errors. Two existing React Compiler warnings about TanStack Virtual in Explorer and Projects. |
| Playwright | Five passed with mocked desktop IPC. The separate native run exercised real dialogs and the test backend. |
| Production frontend and Tauri builds | Passed. Both debug and optimized desktop binaries built with `--ci --no-bundle --no-sign`. |
| Optimized desktop smoke check | Launched with isolated XDG data on KDE Wayland. SQLite schema 5 contained zero scans and zero operations. GTK reported a missing optional appmenu module. |
| Production boundary | The registered commands support previews and history. A binary string check found `cleanup_history` and `create_cleanup_plan` and no fixture command names. The compile-time guards and separate handler lists establish the boundary. |

The tests cover changed identities and descendants, source symlink replacement in both directions, expired and duplicate approval, stale plans, collisions, permissions, partial failure, cancellation, protected inventory, model evidence and database failure before and after a rename. They also cover an unresolved restore, a backwards clock, conflicting work and retention. The successful recovery test checks the generated object's bytes and the unrelated source file.

A changed mount ID was simulated by altering the grant. Disk-full and cross-device cases injected `ENOSPC` and `EXDEV`. The permission test changed fixture permissions. A second independently opened descriptor failed to acquire the same advisory lock in one process. These results leave real mount changes, full filesystems and competing desktop processes unverified.

## Independent review and production blockers

A separate reviewer inspected the safety-critical Rust and UI code statically. The review identified gaps in restoration policy, terminal receipt persistence, retry blocking after database failure and cancellation state. Follow-up changes added inventory protection, atomic restoration completion, unresolved-attempt checks and a reset before fresh validation. The reviewer performed no execution tests. The final cancellation fix has a regression test that starts a new operation after cancelling a batch.

The [source substitution regression](../src-tauri/src/cleanup/operation_tests.rs:684) uses a deterministic hook at the rename boundary. It moves the verified synthetic source aside, creates a replacement at the same name and invokes the actual no-replace rename. In both directions the substitute reached the destination. The engine marked the outcome uncertain and refused restoration after restart. The original remained at the test's holding path.

This is a confirmed production blocker. The parent descriptor anchors lookup. Linux still resolves the source name during rename. No-replace protects the destination only. A mutex and advisory lock coordinate cooperating users of the fixture. External writers can change names and descendants. A metadata fingerprint can detect many changes but cannot prove byte equality, that a build is reproducible or that a tree will stay unchanged.

### Recommended Phase 4B

1. Establish a reviewed mechanism that binds the move to the verified object or excludes competing mutation throughout the operation. Require adversarial evidence for both directions. Retain the production block if the mechanism cannot meet that requirement.
2. Verify real mount aliases, cross-device boundaries and filesystem-specific rename behavior in isolated environments. Exercise real disk exhaustion, interrupted synchronization, power loss and recovery directory durability.
3. Test persistent recovery across process restarts, independent instances, policy changes during confirmation and competing restores. Review journal integrity, retained receipt access beyond the latest 50 operations and the downgrade restriction for v4-only builds.
4. Review native consent and scope authorization against an untrusted renderer. Require independent review of the final implementation and explicit owner approval before any production enablement. Keep the initial scope limited to reviewed Cargo artifacts.

## Files

- Added `src-tauri/src/cleanup/desktop_fixture.rs`, this report and the four linked PNG captures.
- Updated `src-tauri/src/cleanup/` modules `mod.rs`, `executor.rs`, `recovery.rs`, `journal.rs`, `operation.rs` and `operation_tests.rs`. Rust formatting also touched `src-tauri/src/policy.rs`.
- Updated `src/api.ts`, `src/model.ts`, `src/state.ts`, `src/app.tsx`, `src/dashboard.tsx`, `src/projects.tsx`, `src/cleanup.tsx`, `src/operations.tsx`, `src/ui.tsx` and `src/workspace.test.tsx`.
- Updated `AGENTS.md`, `README.md`, `ROADMAP.md`, `CHANGELOG.md` and `SECURITY.md`.
