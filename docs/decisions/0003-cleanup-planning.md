# 0003 — Read-only cleanup planning

Phase 2A.1 extends this decision with object-bound approvals, project evidence, configuration generations and observation timestamps. See [0004](0004-observations-and-approval.md).

## Authority and lifetime

A queue selection contains a scan ID and up to 128 candidate IDs. Rust loads the retained summary, policy revision and configuration in a single SQLite transaction. It deduplicates selections in request order and rejects unknown IDs and both sides of a path overlap. Each candidate receives an independent result. Only validated items contribute to the recovery estimate.

One validator runs per process on a blocking worker. It emits progress with the backend plan ID and checks for cancellation between entries. A cancelled in-flight request cannot publish a ready plan. A new request during validation receives a busy error. The renderer subscribes before submitting and polls the backend while the preview is current.

The registry keeps the last 16 immutable plans in memory. Status is stored separately. The five-minute lifetime starts at creation and uses both wall and monotonic time. Inspection and publication check the policy revision and snapshot retention. A subsequent validation can invalidate earlier observations for a changed candidate or root. Restarting the application discards the registry.

SQLite v3 adds a single revision counter. Changes to roots, protection, exclusions, exclusion patterns or depth advance it in the configuration transaction. Display preferences leave it unchanged. A retention change invalidates plans whose scans were pruned.

## Evidence and cost

A directory's identity may stay unchanged when a descendant is edited in place. The scanner now hashes metadata for every observed entry, including small files omitted from the explorer. It sorts fixed-size SHA-256 digests before combining them into directory and subtree fingerprints. The snapshot stores one digest per candidate. Older snapshots remain browsable and require a rescan for planning.

Validation reopens the binding under the approved root. It checks names, types, mount boundaries and descriptor identities while traversing each subtree. It recomputes storage, compares fingerprints and reopens the binding at the end. Regular files use O_PATH. The walk reads no file contents and opens no symlink target. A single plan has a budget of 500,000 entries, a limit of 100,000 entries per directory and a maximum descent of 128 levels. Missing evidence or a limit failure excludes the affected item.

This adds hashing and sorting to scans and a second metadata walk to each preview. Validation rejects links even when the scanner can present a useful estimate for a linked dependency tree. Medium confidence and review risk warrant warnings. Weak confidence and high risk receive zero planned recovery.

## Safety boundary

A fingerprint records observations made over time. It cannot rule out concurrent mutation, inode reuse or aliases. A matching fingerprint conveys no permission to change files. The application exposes no cleanup execution. See the [security policy](../../SECURITY.md).
