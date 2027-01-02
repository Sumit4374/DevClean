import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import type { PlanItem, PlanProgress, PlanView, PlanStatus } from "./model";
import { Button, Modal, Space } from "./ui";
import { ConfirmationDetails, RecoveryProgress } from "./operations";
import { useWorkspace } from "./state";
import { Guidance, LocationActions } from "./guidance";

const messages: Record<PlanStatus, string> = {
  ready: "Validation complete",
  rejected: "No candidates passed validation",
  invalidated:
    "This plan is no longer current. Review your scan and protection settings.",
  cancelled: "Plan cancelled",
  expired: "Plan expired",
  unverifiable: "This observation can no longer be verified",
};

function Results({ view }: { view: PlanView }) {
  const { plan, status } = view;
  const [clock, setClock] = useState(() => Date.now());
  useEffect(() => {
    if (status !== "ready" && status !== "rejected") return;
    const timer = setInterval(() => setClock(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [status]);
  if (status !== "ready" && status !== "rejected")
    return (
      <p role="status">
        {messages[status]} {view.reason}
      </p>
    );
  const validated = plan.items.filter(
    (item) => item.result.status === "validated",
  );
  const rejected = plan.items.filter(
    (item) => item.result.status === "rejected",
  );
  return (
    <>
      <p role="status">
        {messages[status]} · <Space size={plan.estimate.recoverable} />{" "}
        estimated reclaimable
      </p>
      <p>
        Scan {plan.scanId} · Expires at{" "}
        {new Date(plan.expiresAt * 1000).toLocaleTimeString()}
      </p>
      {plan.warnings.map((warning) => (
        <p key={warning}>{warning}</p>
      ))}
      <Group
        title="Validated"
        items={validated}
        clock={clock}
        planId={plan.id}
      />
      <Group title="Rejected" items={rejected} clock={clock} planId={plan.id} />
    </>
  );
}

function Group({
  title,
  items,
  clock,
  planId,
}: {
  title: string;
  items: PlanItem[];
  clock: number;
  planId: string;
}) {
  const fixture = useWorkspace((s) => s.config.fixture);
  const candidates = useWorkspace((s) => s.index.candidates);
  if (!items.length) return null;
  return (
    <section className="mt-4">
      <h2>
        {title} ({items.length})
      </h2>
      {items.map((item) => (
        <div className="candidate break-words" key={item.candidateId}>
          <strong>{item.path ?? "Candidate " + item.candidateId}</strong>
          <p>
            Checked at {new Date(item.observedAt * 1000).toLocaleTimeString()} ·{" "}
            {Math.max(0, Math.floor(clock / 1000) - item.observedAt)}s ago
          </p>
          {item.risk && (
            <p>
              {item.risk} risk · {item.confidence} confidence
            </p>
          )}
          {item.result.status === "rejected" ? (
            <p>{item.result.reason}</p>
          ) : (
            <p>
              <Space size={item.estimate.observed} /> observed ·{" "}
              <Space size={item.estimate.recoverable} /> estimated reclaimable
            </p>
          )}
          {item.warnings.map((warning) => (
            <p key={warning}>{warning}</p>
          ))}
          {fixture && item.result.status === "validated" && item.restore && (
            <p>
              Restoration guidance · <code>{item.restore}</code>
            </p>
          )}
          {!fixture && item.result.status === "validated" && (
            <>
              {candidates.get(item.candidateId) && (
                <Guidance item={candidates.get(item.candidateId)!} validated />
              )}
              {!candidates.has(item.candidateId) && item.restore && (
                <p>
                  <code>{item.restore}</code>
                </p>
              )}
              <LocationActions planId={planId} item={item} />
            </>
          )}
        </div>
      ))}
    </section>
  );
}

export function PlanPreview({
  scanId,
  candidateIds,
  onClose,
}: {
  scanId: number;
  candidateIds: number[];
  onClose: () => void;
}) {
  const [attempt, setAttempt] = useState<number | null>(0);
  const fixture = useWorkspace((s) => s.config.fixture);
  const recovery = useWorkspace((s) => s.recovery);
  const [progress, setProgress] = useState<PlanProgress>();
  const [view, setView] = useState<PlanView>();
  const [error, setError] = useState("");
  const [cancelling, setCancelling] = useState(false);
  const [review, setReview] = useState(false);
  const cancelledId = useRef<string | null>(null);

  useEffect(() => {
    if (attempt === null) return;
    let disposed = false;
    let id: string | undefined;
    let unlisten: (() => void) | undefined;
    async function request() {
      unlisten = await api.planProgress((event) => {
        if (
          disposed ||
          event.scanId !== scanId ||
          event.planId === cancelledId.current ||
          (id && id !== event.planId)
        )
          return;
        id = event.planId;
        setProgress(event);
      });
      if (disposed) return unlisten();
      const result = await api.createPlan(scanId, candidateIds);
      id = result.plan.id;
      if (id === cancelledId.current) return;
      if (disposed) return api.cancelPlan(id);
      setView(result);
    }
    request().catch((reason) => {
      if (!disposed) setError(String(reason));
    });
    return () => {
      disposed = true;
      unlisten?.();
      if (id && id !== cancelledId.current)
        void api.cancelPlan(id).catch(() => {});
    };
  }, [scanId, candidateIds, attempt]);

  const id = view?.plan.id ?? progress?.planId;
  const current = view?.status === "ready" || view?.status === "rejected";
  useEffect(() => {
    if (!current || !id || error || cancelling) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    async function refresh() {
      try {
        const result = await api.planStatus(id!);
        if (disposed) return;
        setView((previous) =>
          previous && previous.status !== result.status
            ? { ...previous, ...result }
            : previous,
        );
        timer = setTimeout(refresh, 1000);
      } catch (reason) {
        if (!disposed) setError(String(reason));
      }
    }
    timer = setTimeout(refresh, 1000);
    return () => {
      disposed = true;
      clearTimeout(timer);
    };
  }, [id, current, error, cancelling]);

  async function cancel() {
    if (!id) return;
    setCancelling(true);
    try {
      const status = await api.cancelPlan(id);
      cancelledId.current = id;
      setAttempt(null);
      setView((previous) => previous && { ...previous, status });
      setError("");
    } catch (reason) {
      setError(String(reason));
    } finally {
      setCancelling(false);
    }
  }
  function revalidate() {
    setReview(false);
    setError("");
    setProgress(undefined);
    setView(undefined);
    setAttempt((value) => (value ?? 0) + 1);
  }
  const pending = attempt !== null && !view && !error;
  return (
    <Modal title="Dry-run preview" onClose={onClose}>
      <p>
        {fixture
          ? "Synthetic targets only. Quarantine does not free disk space."
          : "Read-only preview. Estimates describe observed artifacts. Review the contents and use your own tools for any cleanup."}
      </p>
      {recovery ? (
        <RecoveryProgress />
      ) : (
        <>
          {cancelling ? (
            <p role="status">Cancelling plan…</p>
          ) : error ? (
            <p role="alert">{error}</p>
          ) : view && current && review ? (
            <ConfirmationDetails view={view} onBack={() => setReview(false)} />
          ) : view ? (
            <Results view={view} />
          ) : (
            <p role="status">
              {pending
                ? "Validating " +
                  (progress?.completed ?? 0) +
                  " of " +
                  (progress?.total ?? candidateIds.length)
                : messages.cancelled}
            </p>
          )}
          <div className="mt-4 flex flex-wrap gap-2">
            {fixture && current && !error && !cancelling && !review && (
              <Button onClick={() => setReview(true)}>
                Review confirmation
              </Button>
            )}
            <Button disabled={pending || cancelling} onClick={revalidate}>
              Revalidate
            </Button>
            <Button
              disabled={!id || (!pending && !current) || cancelling}
              onClick={cancel}
            >
              Cancel plan
            </Button>
            <Button onClick={onClose}>Close preview</Button>
          </div>
        </>
      )}
    </Modal>
  );
}
