# 0004 — Object-bound approval and time-limited observations

This decision extends [0003](0003-cleanup-planning.md). The [Phase 2A review](../phase-2a-review.md) supplies the failure cases. The application remains read-only.

## Configuration and grants

SQLite v4 adds a configuration generation alongside the existing policy revision. A mutation starts an immediate transaction, checks the expected generation, applies one change to the current configuration and commits the new generation. Appearance updates carry one field. Scan settings carry depth, workers, retention and exclusions. Policy removal uses the exact stored path. Project updates resolve the project inside the transaction. A conflicting writer receives an error and the renderer reloads rather than retrying the action.

The policy revision advances for root grants, exclusions, protection and depth. Retention is read inside the scan-save transaction. A pruned snapshot invalidates its plans even when the policy revision is unchanged.

The native picker captures a directory's device, inode and statx mount ID. The grant carries the generation of the approval transaction. Directory size and timestamps can change during normal work and are excluded from grant equality. Scanning verifies the grant before traversal. Each candidate binds the grant and its own mutable identity. Reapproval, including removal and re-addition of the same directory, requires a fresh scan. A missing grant is never inferred from a legacy path.

The desktop supplies application paths at runtime. They are outside the user-editable policy sets. A root inside application state is refused. Scanning skips application-state paths and protects containing artifacts. Lexical checks cannot discover every alias.

## Classification and inspection

Version 1 of project evidence records the owning directory, its identity, known manifest and lockfile markers, marker types and metadata, rule, package manager and restoration guidance. The planner probes the finite marker list with descriptor-relative no-follow opens before and after the subtree walk. A nested Python cache also checks intervening directories for a nearer project. This verifies the recorded basis of a heuristic. It cannot establish build reproducibility or detect all local edits.

The configured depth counts directory edges from the approved root. A changed depth requires a fresh scan for planning. The validator has a separate 500,000-entry budget across the selection. A directory with more than 100,000 entries cannot produce a complete fingerprint. This is distinct from a legacy report missing evidence. Observed size, scan estimates, plan-eligible estimates and validated recovery are separate values.

## Lifecycle

The backend records a completion time for each item. It reconciles contradictory observations with earlier plans before sending item progress. Cancellation cannot undo an already observed contradiction. A complete positive result can invalidate prior evidence for the same candidate or project. A failed root check can affect all items bound to that grant. Incomplete or budget-limited observations mark earlier applicable plans unverifiable. A cancelled request publishes no plan.

Ready and rejected records can transition to terminal states. The common transition checks expiry first, then scan retention and policy revision, then the requested observation or cancellation. Terminal results are sticky. The registry retains the reason separately from immutable evidence. The UI polls compact status and displays observation ages. It hides estimates after invalidation, expiry, cancellation, unverifiable status or inspection failure.

A plan describes checks made over time. There is no atomic filesystem snapshot, continuing monitor or authority to execute an operation. The [security policy](../../SECURITY.md) describes the remaining limits.
