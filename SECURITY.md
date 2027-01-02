# Security policy

The v0.1.0-alpha.1 desktop app analyzes storage and validates previews only. The [release report](docs/alpha-release-report.md) records the tested environments and remaining checks. Candidate packages are unsigned. A checksum verifies file integrity against a trusted manifest. The local database may contain sensitive paths even after uninstalling the application.

Report vulnerabilities privately through the maintainer's GitHub private vulnerability reporting channel once the repository is published. Until then, contact the maintainer directly through a private channel. Include the affected version, impact and a minimal synthetic reproduction. Remove personal paths, credentials and real project files.

## Threat model

Treat the renderer, project names, manifests, directory entries, symlinks and concurrent filesystem changes as untrusted. The user grants scan roots through a native picker. Only local assets can execute. The app uses no shell, elevated privileges, telemetry, remote API or write/delete operation on scanned content. Local settings and results contain paths and sizes. The same OS account can read or change them. A compromised account or OS is outside this boundary.

Read directory entries and metadata only. Do not parse source files, inspect secrets, execute project code or follow links. Directory totals are observations over time. Races, access restrictions, exclusions, mount boundaries and depth limits can affect results. A preview is an estimate, never authorization. The [repository review](docs/phase-2a-review.md) covers Phase 2A. Execution requires an independent safety review.

On Linux the scanner opens roots with openat2 and rejects symlink traversal. It opens children relative to an anchored root descriptor with mount crossing disabled, compares inode identities, and checks directory modification timestamps. A renamed root can retain its original descriptor while its displayed path becomes stale. A later scan reopens the configured path. The desktop file manager resolves paths independently after an explicit open request.

The database contains unencrypted metadata, including paths and modification times. The app creates its data directory with owner-only permissions. Removing a root stops future scans of it. Existing history remains subject to retention. The clipboard and desktop file manager receive paths only through explicit user actions.

## Phase 1.5 boundaries

Rust validates absolute, normalized roots and rejects system and credential paths. Protection checks include ancestors outside the selected root and protected descendants inside an artifact. Excluded roots are rejected before traversal. A new exclusion pattern can cover small files that were never indexed individually. In that case the app blocks candidate selection until a rescan. Legacy reports remain readable with protected candidates and zero estimated recovery.

Symlink targets are never traversed. Hard-linked inodes contribute once to observed size. All charged hard-link bytes are excluded from the estimate because a link can survive outside the scan. Parallel traversal may attribute the inode to a different project on another run. Sensitive names, special entries and incomplete scans block artifact selection. Name matching cannot discover every secret, detect local edits or prove that generated output is replaceable.

Artifact identities include the approved root, a relative path, device, inode, object type, change time and size. The read-only verifier checks both endpoints through anchored descriptors. It cannot prove unchanged descendants, prevent inode reuse, detect every mount alias or close the gap between a check and a future operation. A historical snapshot is evidence only. Future destructive work requires independent review, fresh policy evaluation and a design that addresses concurrent changes throughout the entire operation.

The app stores one active session per process. It rejects stale controls and cancellation after the saving boundary. A blocking filesystem call can delay a pause or cancellation. SQLite serializes transactions across processes, but separate running instances can have different views until refreshed. No cleanup or shell command is available.

## Phase 2A planning boundaries

The renderer supplies a scan ID and candidate IDs. The backend resolves them from retained history and checks live scope, exclusions and protection. It rejects overlapping selections and unknown candidates. A plan has no authority over the filesystem. The only plan commands create, inspect and cancel previews. Restoration text is never executed.

The planner reopens the approved root and candidate without following links. It checks descendants with descriptor-relative openat2, rejects mount crossings and compares observed metadata with the scan fingerprint. It rejects symbolic links, multiply linked files, sensitive names, special entries, incomplete evidence, weak detection and high-risk artifacts. A prior snapshot without a fingerprint needs a rescan. Rejection contributes zero to the plan estimate.

The fingerprint covers names, object identity, mode, link count, size, allocated blocks and modification and change times. It excludes contents. A process can alter a file after its check, or rename a directory while an open descriptor still refers to it. Inode reuse, coarse timestamps, mount aliases and filesystem-specific metadata can obscure changes. Shared extents, snapshots and compression can distort recovery estimates. Reading directories may update access times under the host mount policy.

Plans expire in five minutes. The process checks retention and policy revision at publication and inspection. Subsequent validation can invalidate earlier plans. The registry has no continuous filesystem watcher. A validated preview is a time-limited observation. Any future execution design must independently address changes during the operation and pass a separate safety review with explicit owner approval.

## Phase 2A.1 boundaries

Folder approval records the device, inode, Linux mount ID and a grant generation. A replacement, missing identity or changed mount requires a new native selection. Reapproval invalidates historical bindings. Mount IDs and inodes can be reused. A local account with database write access remains outside the threat model.

The app protects its data, configuration, cache, logs and SQLite files independently of user rules. These are path-based protections. Filesystem aliases may obscure a relationship. Project manifests and lockfile metadata are checked around each subtree walk. Metadata cannot prove that a project can be rebuilt.

Each item has its own observation time. A change after the last check can escape detection. A contradictory observation can invalidate an older plan even when the new request is cancelled. Incomplete inspection can instead mark an observation unverifiable. No status conveys authority to modify files.

## Phase 2B fixture boundary

The move and restoration code compiles only in Rust unit tests. The harness creates a private temporary directory with a synthetic workspace, a sibling quarantine and its own SQLite database. Only direct, low-risk Cargo targets in that workspace can qualify. The desktop exposes a read-only history query. It has no effectful cleanup commands or renderer-controlled execution switch.

Confirmation is bound to the recorded operation, evidence, policy and a single-use in-memory nonce. Restoration needs a separately selected receipt and fresh confirmation. The journal stores paths and metadata independently of scan retention. It never stores the nonce. A committed intention without a verified result requires manual review. Restart never repeats a move.

## Phase 3A discovery boundary

The explicit discovery command checks an allowlist of environment variables, known directories and a few fixed marker names. It can inspect metadata outside approved roots. It does not enumerate their contents, read configuration files or invoke tools. Directory probes reject symlink traversal. System and credential paths, application storage and excluded paths cannot be included.

The renderer supplies a discovery ID and configuration generation. Rust resolves the latest observation in memory, requires an exact native folder choice and checks device, inode, mount and policy again in the settings transaction. Paths and grants from saved inventory provide historical evidence only. Replaced locations require rediscovery and approval. Removing a label under an approved parent preserves the parent scope.

The regular scanner owns traversal, link accounting and depth limits. Inventory cannot enter a cleanup plan. Current selections also protect intersecting candidates in older reports. A directory match cannot prove tool ownership, safe regeneration or the absence of user data. See the [Phase 3A report](docs/phase-3a-report.md).

The test backend uses descriptor-relative no-replace renames. The fixture owns the workspace and serializes its own writers. A directory lock cannot exclude external programs. Linux still resolves the source name at rename time, so replacement between validation and rename can move a different object. Post-move verification can detect some failures after the fact. Production execution remains disabled pending a separate review and owner approval. See the [Phase 2B report](docs/phase-2b-report.md).

## Phase 3B container inventory

Engine socket access can grant extensive control over the host. DevClean probes four fixed local Unix socket paths without connecting. Each refresh requires a native confirmation. The backend checks socket type, owner and access, rejects symlinks and holds a descriptor for the approved socket. The renderer supplies an endpoint ID only. No remote address, CLI or arbitrary request is accepted.

On systemd hosts, DevClean checks the corresponding loaded socket and service units through local D-Bus calls with auto-start disabled. It refuses a known inactive socket-activated service. An engine can still stop between a status check and connection. Nonstandard service managers and socket proxies can obscure activation or forwarding. Approve only trusted local sockets.

The engine adapters issue bounded HTTP GET requests for version and storage summaries. The engine can include unrelated metadata in its response. DevClean discards unrequested fields and retains only inventory details in memory. It never requests container inspection, environment variables, credentials or logs. Container records stay outside filesystem scans, cleanup plans and SQLite. See the [Phase 3B report](docs/phase-3b-report.md).

## Phase 3C model libraries

Model discovery probes directory metadata and allowlisted cache settings. The native picker authorizes a specific library. The scanner checks grants, exclusions and protection before collecting model observations. The standard Ollama service path under `/usr` remains protected.

The only model file contents read are bounded, regular Ollama manifests in approved libraries. Descriptor-relative opens reject links and mount crossings. File identity and size are checked around the read. Only layer and configuration digest references are used. Hugging Face links are interpreted as text and matched against observed sibling blobs. No model weights, checkpoints, token files or configuration contents are loaded.

Model metadata, including names, paths, tags and revisions, can appear in local SQLite history. Shared attribution describes the observed scope. It cannot establish whether an item is unused or safe to remove. Model libraries and detected weight evidence protect intersecting cleanup candidates. See the [Phase 3C report](docs/phase-3c-report.md).

## Phase 4A interactive recovery test

The separate Rust unit-test application owns its temporary projects, quarantine and journal. Its request accepts a plan ID or a receipt identified by operation and candidate IDs. Rust constructs the native dialog from validated records. A Yes response authorizes one exact action for at most 60 seconds. The renderer receives no token and supplies no destination. Normal desktop builds have no execution handler.

Only seeded, high-confidence, low-risk Cargo targets qualify. The test checks the current policy, root and project identity, metadata fingerprint, mount and vacant destination again after committing the intent. It uses no-replace renames in both directions. A recorded intention without a verified result requires manual review. Recovery never automatically retries it.

**Production enablement is blocked.** A competing writer can replace the source name after its last check. The test reproduced a wrong-object move in both directions. A parent descriptor, process mutex and advisory lock cannot exclude that writer. Detection after the rename leaves an uncertain outcome. A metadata fingerprint cannot prove content equality or regenerability. See the [Phase 4A report](docs/phase-4a-report.md) for the independent review, remaining durability checks and approval requirements.

## Phase 4B guided cleanup

The production desktop offers manual guidance and read-only verification. The candidate handoff accepts a preview ID and candidate ID. Rust resolves the current record and repeats the subtree, root, project and policy checks before asking GIO to open a directory. The file manager receives the path and can resolve it later. A concurrent replacement can change what it displays. Verify the folder and contents before taking any action.

Copy path writes the displayed path to the clipboard on request. Clipboard managers may retain it. Commands appear as text. DevClean cannot verify that custom data is reproducible. Shared dependencies, protected paths, installed tools, model libraries and uncertain artifacts require preservation.

Comparisons require retained snapshots with matching scope, approvals, exclusions and protection settings. A missing directory means the scan did not observe it. Partial or shared evidence can make a total unavailable. Filesystem counters reflect all activity on the device. See the [Phase 4B report](docs/phase-4b-report.md).
