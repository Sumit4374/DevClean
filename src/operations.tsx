import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import {
  bytes,
  date,
  type CleanupOperation,
  type CleanupOperationItem,
  type OperationFailure,
  type PlanView,
} from "./model";
import { Button, Modal, ReadOnly, Space } from "./ui";
import { useWorkspace } from "./state";

// Only the isolated test desktop supplies actions. Native consent remains in Rust.
interface FixtureActions {
  confirm?: () => void;
  cancel: (id: string) => void;
  restore: (operationId: string, candidateId: number) => void;
}

const unavailable = "Moving and restoring files are unavailable in this build.";
const labels: Record<
  CleanupOperation["status"] | CleanupOperationItem["status"],
  string
> = {
  created: "Created",
  awaitingConfirmation: "Awaiting confirmation",
  validating: "Validating",
  executing: "Moving artifacts",
  cancelling: "Cancelling",
  completed: "Completed",
  partiallyCompleted: "Partially completed",
  cancelled: "Cancelled",
  failed: "Failed",
  requiresReview: "Manual review required",
  pending: "Pending",
  rejected: "Rejected",
  intentRecorded: "Move recorded",
  moved: "Moved to quarantine",
  restored: "Restored",
  uncertain: "Outcome uncertain",
};

function FailureText({ failure }: { failure: OperationFailure }) {
  const messages: Record<string, string> = {
    unsupported: "Only low-risk Cargo targets are supported in fixtures.",
    validation: "Validation failed",
    stalePlan: "The preview is no longer current.",
    policyChanged: "The protection policy changed.",
    outsideFixture: "Outside the approved fixture.",
    unavailableDestination: "Recovery storage is unavailable.",
    collision: "The destination is occupied. Existing files were preserved.",
    permissionDenied: "Access denied.",
    crossDevice: "The destination is on a different filesystem.",
    diskFull: "The filesystem reported insufficient space.",
    identityChanged: "The object or its parent changed.",
    interrupted:
      "Interrupted. Check both locations before taking further action.",
    filesystem: "Filesystem error",
  };
  return (
    <p>
      {messages[failure.kind] ?? failure.kind} {failure.detail}
    </p>
  );
}

export function ConfirmationDetails({
  view,
  onBack,
}: {
  view: PlanView;
  onBack: () => void;
}) {
  const index = useWorkspace((s) => s.index);
  const report = useWorkspace((s) => s.report);
  const { plan } = view;
  const fixture = useWorkspace((s) => s.config.fixture);
  const run = useWorkspace((s) => s.runFixture);
  const enabled =
    fixture &&
    view.status === "ready" &&
    plan.items.every(
      (item) =>
        item.result.status === "validated" &&
        item.result.evidence?.project.rule === "cargo.target" &&
        item.risk === "Low" &&
        item.confidence === "High",
    );
  return (
    <section className="mt-4">
      <h2>Review confirmation · {plan.items.length} selected</h2>
      <p>
        Scan {plan.scanId} · <Space size={plan.estimate.recoverable} />{" "}
        estimated for validated items
      </p>
      <p>
        {fixture
          ? "Native confirmation is required for the entire selection."
          : unavailable}{" "}
        Quarantine retains the data on the same filesystem. Restoration would
        require a verified object and a vacant original path.
      </p>
      {plan.items.map((item) => {
        const candidate =
          report?.id === plan.scanId
            ? index.candidates.get(item.candidateId)
            : undefined;
        const project =
          item.result.status === "validated"
            ? item.result.evidence?.project.path
            : undefined;
        const fallback =
          candidate && index.projects.get(candidate.project)?.path;
        return (
          <div className="candidate" key={item.candidateId}>
            <strong>{item.path ?? "Candidate " + item.candidateId}</strong>
            <p>
              {project ?? fallback ?? "Project unavailable"} ·{" "}
              {item.risk ?? "Unknown"} risk
            </p>
            {item.result.status === "rejected" ? (
              <p>{item.result.reason}</p>
            ) : (
              <p>
                <Space size={item.estimate.observed} /> observed ·{" "}
                {item.risk === "Low" &&
                item.result.evidence?.project.rule === "cargo.target"
                  ? "Fixture-only recovery"
                  : "Unsupported for recovery"}
              </p>
            )}
            {item.restore && (
              <p>
                Rebuild guidance · <code>{item.restore}</code>
              </p>
            )}
          </div>
        );
      })}
      <div className="flex flex-wrap gap-2">
        <Button onClick={onBack}>Back to preview</Button>
        <Button
          disabled={!enabled}
          onClick={() => run({ kind: "move", planId: plan.id })}
        >
          Confirm move
        </Button>
      </div>
    </section>
  );
}

function Accounting({
  storage,
  uncertain,
}: {
  storage: CleanupOperation["storage"];
  uncertain: boolean;
}) {
  const units = useWorkspace((s) => s.config.settings.units);
  const { freeBefore, freeAfter } = storage;
  const difference =
    freeBefore != null && freeAfter != null ? freeAfter - freeBefore : null;
  return (
    <>
      <div className="grid grid-cols-2 gap-3 my-4">
        <div>
          <small>Observed</small>
          <Space size={storage.observed} />
        </div>
        <div>
          <small>Estimated recoverable</small>
          <Space size={storage.estimatedRecoverable} />
        </div>
        <div>
          <small>Moved out of projects</small>
          <Space size={storage.moved} />
        </div>
        <div>
          <small>Retained in quarantine</small>
          {uncertain ? "Unknown" : <Space size={storage.retained} />}
        </div>
        <div>
          <small>Restored</small>
          <Space
            size={
              storage.restored ?? {
                allocated: storage.moved.allocated - storage.retained.allocated,
                apparent: storage.moved.apparent - storage.retained.apparent,
              }
            }
          />
        </div>
      </div>
      <p>
        Free-space change{" "}
        {difference === null
          ? "unavailable"
          : (difference > 0 ? "+" : difference < 0 ? "−" : "") +
            bytes(Math.abs(difference), units)}
      </p>
      <p>
        Other filesystem activity can affect this measurement. A move keeps the
        data on disk.
      </p>
    </>
  );
}

export function OperationCard({
  operation,
  actions,
}: {
  operation: CleanupOperation;
  actions?: FixtureActions;
}) {
  const [selected, setSelected] = useState<number>();
  const [confirmed, setConfirmed] = useState(false);
  const { items, status } = operation;
  const pending = status === "awaitingConfirmation";
  const active = ["created", "validating", "executing", "cancelling"].includes(
    status,
  );
  const uncertain =
    status === "requiresReview" ||
    items.some(
      (item) =>
        item.status === "uncertain" ||
        (item.status === "intentRecorded" && !actions),
    ) ||
    operation.restores?.some(
      (attempt) =>
        attempt.status === "uncertain" || attempt.completedAt == null,
    );
  const complete = items.filter(
    (item) =>
      !["pending", "validating", "intentRecorded"].includes(item.status),
  ).length;
  const recovery = items.find(
    (item) =>
      item.candidateId === selected &&
      item.status === "moved" &&
      item.recovery &&
      !item.recovery.restoredAt,
  );
  const recoverable =
    !uncertain &&
    !active &&
    !pending &&
    ["completed", "partiallyCompleted"].includes(status);
  return (
    <section className="panel p-5 break-words">
      <h2>
        {date(operation.createdAt)} · Scan {operation.scanId}
      </h2>
      <p role="status">
        {labels[status]} · {items.length} artifacts
      </p>
      {active && (
        <progress
          aria-label="Operation progress"
          value={complete}
          max={items.length}
          className="w-full"
        />
      )}
      {uncertain && (
        <p className="notice" role="alert">
          Outcome uncertain. Check the original and recovery paths before taking
          further action.
        </p>
      )}
      {operation.warnings.map((warning) => (
        <p key={warning}>{warning}</p>
      ))}
      <Accounting storage={operation.storage} uncertain={!!uncertain} />
      {items.map((item) => (
        <div key={item.candidateId} className="candidate">
          <strong>{item.path ?? "Candidate " + item.candidateId}</strong>
          <p>
            {item.project} · {item.risk ?? "Unknown"} risk ·{" "}
            <Space size={item.estimate.observed} /> observed
          </p>
          <p>
            {labels[item.status]} · Checked {date(item.observedAt)}
          </p>
          {item.destination && <p>Quarantine · {item.destination}</p>}
          {item.failure && <FailureText failure={item.failure} />}
          {item.warnings.map((warning) => (
            <p key={warning}>{warning}</p>
          ))}
          {item.recovery && (
            <p>
              Verified {date(item.recovery.verifiedAt)}
              {item.recovery.restoredAt &&
                " · Restored " + date(item.recovery.restoredAt)}
            </p>
          )}
          {item.status === "moved" && item.recovery && recoverable && (
            <Button onClick={() => setSelected(item.candidateId)}>
              Review restoration
            </Button>
          )}
        </div>
      ))}
      {operation.restores?.map((attempt) => (
        <div key={attempt.id} className="candidate">
          <p>
            Restoration · {date(attempt.createdAt)} · {labels[attempt.status]}
          </p>
          <p>{attempt.originalPath}</p>
          {attempt.failure && <FailureText failure={attempt.failure} />}
        </div>
      ))}
      {pending && actions?.confirm && (
        <label className="flex items-center">
          <input
            type="checkbox"
            className="!w-auto"
            checked={confirmed}
            onChange={(event) => setConfirmed(event.target.checked)}
          />
          I reviewed the selected paths and recovery limits.
        </label>
      )}
      {(pending || active) && (
        <div className="flex flex-wrap gap-2 mt-3">
          {pending && (
            <Button
              disabled={!actions?.confirm || !confirmed || uncertain}
              onClick={() => {
                setConfirmed(false);
                actions?.confirm?.();
              }}
            >
              Confirm move
            </Button>
          )}
          <Button
            disabled={!actions || status === "cancelling"}
            onClick={() => actions?.cancel(operation.id)}
          >
            Cancel operation
          </Button>
        </div>
      )}
      {recoverable && recovery && (
        <Modal
          title="Review restoration"
          onClose={() => setSelected(undefined)}
        >
          <p>From {recovery.recovery?.path}</p>
          <p>Restore to {recovery.path}</p>
          <p>
            The original location must be vacant. Changed objects or protected
            paths block restoration.
          </p>
          {!actions && <p>{unavailable}</p>}
          <Button
            className="mt-3"
            disabled={!actions}
            onClick={() => {
              actions?.restore(operation.id, recovery.candidateId);
              setSelected(undefined);
            }}
          >
            Confirm restoration
          </Button>
        </Modal>
      )}
    </section>
  );
}

export function RecoveryProgress() {
  const op = useWorkspace((s) => s.recovery);
  const [cancelling, setCancelling] = useState(false);
  if (!op || op === "starting")
    return <p role="status">Preparing operation…</p>;
  const restore = op.restores?.find((attempt) => attempt.completedAt == null);
  const completed = op.items.filter((item) =>
    ["moved", "failed", "uncertain", "cancelled"].includes(item.status),
  ).length;
  return (
    <section className="panel p-4">
      <p role="status">
        {restore
          ? "Restoration · " +
            (restore.status === "pending"
              ? labels.awaitingConfirmation
              : labels[restore.status])
          : labels[op.status]}
      </p>
      {!restore && (
        <progress
          aria-label="Operation progress"
          value={completed}
          max={op.items.length}
          className="w-full"
        />
      )}
      {op.items.map((item) => (
        <p key={item.candidateId}>
          {item.path} · {labels[item.status]}
        </p>
      ))}
      <Button
        disabled={cancelling}
        onClick={async () => {
          setCancelling(true);
          try {
            await api.cancelFixture(restore?.id ?? op.id);
          } catch (e) {
            useWorkspace.setState({ error: String(e) });
          }
        }}
      >
        {cancelling ? "Cancelling…" : "Cancel operation"}
      </Button>
    </section>
  );
}

export function CleanupHistory() {
  const fixture = useWorkspace((s) => s.config.fixture);
  const recovery = useWorkspace((s) => s.recovery);
  const run = useWorkspace((s) => s.runFixture);
  const busy = useWorkspace((s) => s.busy);
  const history = useQuery({
    queryKey: ["cleanup-history"],
    queryFn: api.cleanupHistory,
    staleTime: 0,
  });
  return (
    <>
      <div className="panel p-5">
        <ReadOnly />
        <p>
          {fixture
            ? "Recovery receipts belong to this temporary workspace. Closing the test discards the fixture."
            : unavailable}{" "}
          Cleanup history is kept separately from scan history.
        </p>
        {fixture && (
          <Button
            disabled={!!recovery || busy}
            onClick={async () => {
              try {
                await api.reopenFixture();
                await history.refetch();
                useWorkspace.setState({ message: "Fixture journal reopened." });
              } catch (error) {
                useWorkspace.setState({ error: String(error) });
              }
            }}
          >
            Reopen journal
          </Button>
        )}
      </div>
      {recovery && <RecoveryProgress />}
      {history.isPending && <p role="status">Loading cleanup history…</p>}
      {history.isError && <p role="alert">{String(history.error)}</p>}
      {history.data?.length === 0 && (
        <div className="panel empty">No cleanup operations recorded.</div>
      )}
      {history.data?.map((op) => (
        <OperationCard
          key={op.id}
          operation={op}
          actions={
            fixture &&
            !busy &&
            !recovery &&
            !history.isError &&
            !history.isFetching
              ? {
                  cancel: (id) => void api.cancelFixture(id),
                  restore: (operationId, candidateId) =>
                    void run({ kind: "restore", operationId, candidateId }),
                }
              : undefined
          }
        />
      ))}
    </>
  );
}
