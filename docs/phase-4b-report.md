# DevClean Phase 4B — Guided cleanup and production readiness

**Guided cleanup is implemented. The source build is ready for owner review. Public binary publication remains on hold pending native compatibility and package checks. Automatic cleanup remains NO-GO.**

The Linux desktop now helps users review artifacts, inspect a validated folder, copy a path and verify changes after manual maintenance. Only the user decides whether to change files. The regular desktop exposes no cleanup execution. The [Phase 4A test harness](phase-4a-report.md) remains isolated.

## Guided workflow

The [user guide](guided-cleanup.md) covers the full workflow. Artifact rows open a review with classification, risk, confidence, protection and rebuild information. Users can validate a single candidate or select up to 128 in Cleanup Queue. The preview groups validated and rejected items, displays checked times and hides estimates and actions when the backend invalidates the plan. It expires after five minutes.

High-confidence candidates receive specific review guidance after validation. The interface distinguishes installed dependencies, generated outputs, caches and persistent data. It advises keeping sensitive, protected, ambiguous or shared content. Node.js guidance uses the detected package manager. Python environments require special care. Rust, Maven and Gradle guidance covers reproducibility and custom outputs. Project context covers Go, Android and Flutter without inventing new artifact rules. Commands are display text.

**Open location** sends the plan and candidate IDs. Rust checks the retained plan, resolves the candidate, repeats the bounded descriptor-relative inspection and rechecks plan status. GIO receives the resulting directory through the default directory handler. A subsequent path replacement can affect what the manager opens. **Copy path** writes the displayed path through the webview clipboard on a click. A read-only field supports manual copying if the clipboard is unavailable.

## Verification methodology

**Rescan and verify** uses the existing scan session and saves a new snapshot. The renderer requests the comparison only after successful completion. Failed and cancelled rescans preserve the original selection. **Compare saved scans** supports historical review without another filesystem walk.

- The scanner stores a digest of the scope and policy, partial and shared evidence, and available bytes per approved root. These optional fields use the existing v5 summary JSON. Older reports remain readable. A legacy baseline without these fields requires a new scan.
- Rust reads both retained snapshots in one SQLite transaction. The roots, grant identities, protections, exclusions, depth and inventory selections must match the current scope. The comparison rejects unknown, overlapping and ineligible baseline IDs. Candidate IDs are local to a scan.
- The comparison matches exact paths. A single bounded query retrieves corresponding nodes in the newer scan, including directories that lost their classification. Object identity, project evidence, metadata fingerprint and observed size distinguish unchanged and changed candidates. A recreated directory can be changed even at the same size.
- Missing means the later directory inventory did not observe the candidate. This cannot prove deletion. A replacement small file may fall below the index threshold. Incomplete coverage or ambiguous link evidence can make an absence uncertain. Uncertain items suppress the aggregate reduction. Shared storage receives no recovery credit.
- The reduction is the positive difference between the two selected totals. Filesystem free space uses available blocks multiplied by fragment size. Each selected device contributes at most one measurement. These counters include unrelated activity and cannot attribute changes to cleanup.

## Native desktop evidence

An isolated Arch Linux KDE Plasma Wayland run used the regular Tauri handlers with an instrumented temporary copy for fixture setup, UI clicks and WebKitGTK captures. The harness seeded one synthetic Cargo project in a private workspace and confirmed empty history before starting a scan. A temporary GIO directory handler received the exact validated target path. The harness refused to launch any other directory handler.

The external test harness moved the generated directory outside the approved root on the same filesystem. The application then rescanned. The first scan reported three files and four directories. The second reported one file and two directories. The final capture showed **8 MiB less observed artifact storage** and **556 KiB less filesystem free space**. The first run showed a separate 440 KiB decrease in available space. These independent observations illustrate why a smaller scan cannot establish a space gain.

[Cleanup Queue](phase-4b-queue.png) · [Validated preview](phase-4b-preview.png) · [Folder handoff](phase-4b-handoff.png) · [Verification](phase-4b-verification.png) · [Light theme](phase-4b-light.png)

![Verification of the synthetic Cargo target showing separate storage and free-space measurements](phase-4b-verification.png)

## Automated checks

| Check | Result |
| --- | --- |
| Rust tests with desktop features | 112 passed |
| Rust tests without desktop features | 112 passed |
| Rust tests with custom protocol | 112 passed. The interactive Phase 4A recovery test remained explicitly ignored. |
| Rust formatting and Clippy | Passed. All targets, warnings denied, in all three configurations. |
| Frontend tests, TypeScript and Prettier | 29 tests passed. Type and formatting checks passed. |
| ESLint | Zero errors. Two existing TanStack Virtual compatibility warnings in Explorer and Projects. |
| Playwright | Six passed with mocked IPC. All 13 major screens opened in both themes at 920 × 620. Pagination and virtualization used a 3,000-entry directory. |
| Frontend and Tauri | Production frontend, debug and optimized desktop builds passed. Local builds used `--ci --no-bundle --no-sign`. |
| Optimized desktop | Launched on KDE Wayland with isolated XDG data. SQLite schema 5 contained zero scans and zero operations at startup. The binary contained preview, comparison, history and folder handoff command names. The fixture commands were absent. |

The Rust suites included project scanning, settings, exclusion changes, environment inventory, synthetic container responses, model libraries and previous regression cases. New cases covered changed descendants, expired and cancelled handoffs, removed and recreated directories, lost classification, partial scans, shared storage, pruned snapshots and policy changes. Frontend tests covered explicit clipboard writes, fallback selection, protected and uncertain advice, cancelled and failed rescans and successful comparison. Browser tests used simulated desktop IPC. The native run exercised real scanning, GIO dispatch and comparison.

## Outstanding compatibility checks

The native run used seeded approvals and an isolated directory receiver. The actual folder chooser, installed file manager and system clipboard need owner verification. The live Docker and Podman services were outside the test scope. GTK reported a missing optional appmenu module. The desktop still launched. Hosted CI, distribution packages and other Linux desktop environments remain unverified for this revision.

### Owner checklist

Use the optimized build with a disposable profile. The following creates a synthetic project and prints the path to select.

```sh
profile=$(mktemp -d)
project="$profile/workspace/sample"
mkdir -p "$project/target/debug"
printf '[package]\nname = "sample"\nversion = "0.1.0"\n' > "$project/Cargo.toml"
printf 'Signature: 8a477f597d28d172789f06886806bc55\n' > "$project/target/CACHEDIR.TAG"
dd if=/dev/zero of="$project/target/debug/object" bs=1M count=8 status=none
printf '%s\n' "$profile/workspace"
XDG_CONFIG_HOME="$profile/config" XDG_DATA_HOME="$profile/data" \
XDG_CACHE_HOME="$profile/cache" XDG_STATE_HOME="$profile/state" \
src-tauri/target/release/devclean
```

1. Confirm startup is idle. In **Settings**, choose the printed workspace through the native chooser. Cancel once, then select it and verify the displayed path. Keep retention at two or more.
2. Start a scan. Open **Build Artifacts**, review the Cargo target and add it to Cleanup Queue. Choose **Validate cleanup**. Confirm the estimate, separate risk and confidence, and regeneration instructions.
3. Click **Open location**. Verify the installed manager displays the synthetic target. Click **Copy path** and paste into a local text editor. Check the exact path. If access is denied, check the manual selection fallback.
4. Close the preview. In the file manager, move only the synthetic target beside the workspace under the temporary profile. Choose **Rescan and verify**. Check the missing item, previous and current storage, and independent free-space difference.
5. Switch themes. Restart using the same profile and check both saved snapshots. Reopen the first, select the target and compare with the second. Verify that no automatic scan starts.
6. Repeat with a protected project and confirm selection is blocked. For a stale preview, leave it open for five minutes and check that the estimate and handoff actions disappear. Record the Linux distribution, desktop, file manager and any errors.

## Safety gate

The [Phase 4A source substitution test](../src-tauri/src/cleanup/operation_tests.rs:684) moved a replacement object before detecting the mismatch. Both quarantine and restoration remain compiled only in Rust unit tests. Advisory locks cannot exclude external writers. Future automatic cleanup needs a reviewed way to bind the move to the observed object or exclude competing changes, isolated tests for real mount and durability failures, independent review and explicit owner approval.

No release tag or public package was created.

## Files

- Added [verification.rs](../src-tauri/src/cleanup/verification.rs), [guidance.tsx](../src/guidance.tsx), [guided-cleanup.md](guided-cleanup.md), this report and the five linked captures.
- Updated `src-tauri/src/cleanup/mod.rs`, `desktop.rs`, `model.rs`, `policy.rs`, `scanner.rs`, `storage.rs`, `src-tauri/tauri.conf.json` and `src-tauri/tests/cleanup.rs`.
- Updated `src/api.ts`, `model.ts`, `state.ts`, `cleanup.tsx`, `projects.tsx`, `app.tsx`, `dashboard.tsx`, `environments.tsx`, `ui.tsx`, `workspace.test.tsx` and `tests/desktop.spec.ts`.
- Updated `README.md`, `ROADMAP.md`, `CHANGELOG.md`, `SECURITY.md`, `AGENTS.md` and `docs/detection.md`. The existing Phase 4A working-tree changes were preserved.
