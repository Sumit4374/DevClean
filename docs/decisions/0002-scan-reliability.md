# 0002 — Scan reliability and snapshot boundaries

## Evidence and decisions

The Phase 1 scanner treated a link as a sensitive entry and classified a project by the first matching marker. Reproductions with pnpm and Python layouts showed that this obscured artifacts. A protected directory outside a selected root and a protected descendant inside an artifact were both missed. The renderer also computed a different risk from the scanner's when settings changed.

The scanner now collects evidence per subtree and records the observed artifact identity. Rust applies path policy to this evidence when creating and loading reports. User protection covers both directions of containment. Directory-level exclusions suppress traversal. Small files are not all retained, so changed exclusion patterns conservatively block all candidates in the affected snapshot until a rescan. The renderer consumes the resulting risk and estimate. Links affect the estimate and review level independently of sensitive names.

The scanner identifies every matching ecosystem per project. It preserves a single project ID and an exclusive ownership total. The dashboard groups multi-ecosystem projects under Mixed so a source file contributes only once. An artifact can have one owner and one rule. Nested projects are recognized before generic output candidates when the directory has its own manifest.

## Identity and lifecycle

A candidate binding holds the selected root and root-relative path, with device, inode, object kind, ctime and size for both endpoints. Reopening the path through openat2 with no symlinks and no mount crossing provides a read-only check. It cannot establish the safety of future destructive operations. A changed root is flagged even if the anchored directory descriptor remained valid.

Each scan has a unique process-generated identifier and monotonically increasing sequence. A second start fails while the current scan is active. Pause requests enter Pausing until outstanding directory readers reach a checkpoint. Resume releases those readers. Cancellation wakes paused readers and becomes Cancelled when the worker returns. Saving is a commit boundary. Only a successful transaction yields Completed and a snapshot ID. Failure is terminal and carries an error.

The frontend accepts only increasing revisions for the current session. It checks status after start and polls during the scan so a missed event cannot strand the UI. This costs a small IPC request every 800 ms during active work. The backend keeps the last session for recovery, with no persistence of transient jobs across process restarts.

## Storage and rendering

The first indexing experiment duplicated the original JSON and increased database size. Schema v2 migrates directory rows to typed columns in a transaction. Two indexes support ordered browsing, and compact history metadata avoids decoding every report. The migration requires temporary space for both sets of rows. Old snapshots retain descriptive storage data. Their missing evidence requires protective defaults.

Directory pages contain up to 200 rows. Sorting and filtering precede pagination. An explicit Load more row avoids transferring a whole directory on expansion. A single virtual list covers all expanded levels, with project and candidate lookups by ID. The treemap uses loaded rows and represents the remaining allocation as Other. Search is debounced by 180 ms. When retention changes, the renderer evicts deleted snapshot keys and loads the newest surviving report if the current one expired.

The summary still carries the complete project and candidate collections. A very large workspace can therefore generate a large initial response. Offset queries and substring search can still walk many entries. The current design prioritizes preserving project filters and historical reports without a second general-purpose indexing service.
