import { useState, useRef, useMemo, type ReactNode } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Search,
  ChevronRight,
  Folder,
  ShieldCheck,
  GitBranch,
  ArrowUpRight,
  Info,
} from "lucide-react";
import { api } from "./api";
import { PlanPreview } from "./cleanup";
import {
  Guidance,
  ProjectGuidance,
  Verification,
  VerifyActions,
} from "./guidance";
import { useWorkspace } from "./state";
import { useDebounce } from "./use-debounce";
import { useShallow } from "zustand/react/shallow";
import {
  blocked,
  date,
  eligibleTotal,
  total,
  type Candidate,
  type Project,
} from "./model";
import { Button, Empty, FolderActions, Modal, ReadOnly, Space } from "./ui";

function List<T extends { id: number }>({
  items,
  render,
}: {
  items: T[];
  render: (item: T) => ReactNode;
}) {
  const scroll = useRef<HTMLDivElement>(null);
  const list = useVirtualizer({
    count: items.length,
    getScrollElement: () => scroll.current,
    estimateSize: () => 70,
    overscan: 6,
  });
  if (!items.length) return <div className="empty muted">No matches</div>;
  return (
    <div className="panel list" ref={scroll}>
      <div className="relative" style={{ height: list.getTotalSize() }}>
        {list.getVirtualItems().map((row) => (
          <div
            className="absolute w-full px-2"
            key={items[row.index].id}
            style={{ top: row.start, height: row.size }}
          >
            {render(items[row.index])}
          </div>
        ))}
      </div>
    </div>
  );
}
function ProjectDetails({ project: p }: { project: Project }) {
  const { navigate, report, config, busy, update } = useWorkspace(
    useShallow((s) => ({
      navigate: s.navigate,
      report: s.report,
      config: s.config,
      busy: s.busy,
      update: s.update,
    })),
  );
  const candidates = useWorkspace((s) => s.index.byProject.get(p.id)) ?? [];
  const policy = (key: "protected" | "excluded") =>
    update(() =>
      api.policy(
        config.generation,
        report!.id,
        p.id,
        key,
        !config[key].includes(p.path),
      ),
    );

  return (
    <Modal title={p.name} onClose={() => navigate("Projects")}>
      <div className="flex items-center">
        <span className="flex-1">
          <b>{p.ecosystems.join(" · ")}</b>
          {p.git && (
            <span className="inline-flex gap-1 ml-3 muted">
              <GitBranch size={15} />
              Git repository
            </span>
          )}
          <small className="wrap">{p.path}</small>
        </span>
        <FolderActions id={p.id} path={p.path} />
      </div>
      <div className="grid grid-cols-2 gap-4 my-5">
        {[
          ["Total", p.size],
          ["Dependencies", p.dependencies],
          ["Build artifacts", p.build],
          ["Plan-eligible estimate", eligibleTotal(candidates)],
        ].map(([name, size]) => (
          <div key={String(name)}>
            <small>{String(name)}</small>
            <b>
              <Space size={size as Project["size"]} />
            </b>
          </div>
        ))}
      </div>
      <p>Last observed modification {date(p.modified)}</p>
      <div className="flex gap-2 my-4">
        <Button onClick={() => navigate("Storage Explorer", p.id)}>
          Explore folder
          <ArrowUpRight />
        </Button>
        <Button disabled={busy} onClick={() => policy("protected")}>
          <ShieldCheck />
          {config.protected.includes(p.path) ? "Unprotect" : "Protect"}
        </Button>
        <Button disabled={busy} onClick={() => policy("excluded")}>
          {config.excluded.includes(p.path) ? "Include" : "Exclude"}
        </Button>
      </div>
      <small>
        Protection blocks review selection. Exclusions apply to the next scan.
      </small>
      <h2 className="mt-5">Cleanup candidates</h2>
      <ProjectGuidance project={p} />
      {candidates.length ? (
        candidates.map((c) => <CandidateCard item={c} key={c.id} />)
      ) : (
        <p className="mt-3 muted">No recognized artifacts.</p>
      )}
    </Modal>
  );
}
function Filters({ ecosystems = [] }: { ecosystems?: string[] }) {
  const { query, ecosystem, sort } = useWorkspace(
    useShallow((s) => ({
      query: s.query,
      ecosystem: s.ecosystem,
      sort: s.sort,
    })),
  );
  return (
    <div className="flex gap-3">
      <div className="input flex-1">
        <Search />
        <input
          placeholder="Filter by name or path"
          value={query}
          onChange={(e) => useWorkspace.setState({ query: e.target.value })}
        />
      </div>
      {ecosystems.length > 0 && (
        <select
          aria-label="Ecosystem"
          value={ecosystem}
          onChange={(e) => useWorkspace.setState({ ecosystem: e.target.value })}
        >
          <option value="">All ecosystems</option>
          {ecosystems.map((eco) => (
            <option key={eco}>{eco}</option>
          ))}
        </select>
      )}
      <select
        aria-label="Sort order"
        value={sort}
        onChange={(e) => useWorkspace.setState({ sort: e.target.value })}
      >
        <option value="size">Largest first</option>
        <option value="small">Smallest first</option>
        <option value="name">Name</option>
      </select>
    </div>
  );
}
function useFiltered<T extends Project | Candidate>(items: T[]) {
  const { query, sort, ecosystem } = useWorkspace(
    useShallow((s) => ({
      query: s.query,
      sort: s.sort,
      ecosystem: s.ecosystem,
    })),
  );
  const search = useDebounce(query.toLowerCase());
  return useMemo(
    () =>
      items
        .filter(
          (item) =>
            (!ecosystem ||
              ("ecosystems" in item
                ? ecosystem === "Mixed"
                  ? item.ecosystems.length > 1
                  : item.ecosystems.includes(ecosystem)
                : item.ecosystem === ecosystem)) &&
            item.path.toLowerCase().includes(search),
        )
        .sort((a, b) =>
          sort === "name"
            ? a.path.localeCompare(b.path)
            : (a.size.allocated - b.size.allocated) *
              (sort === "size" ? -1 : 1),
        ),
    [items, search, sort, ecosystem],
  );
}
export function Projects() {
  const report = useWorkspace((s) => s.report);
  const navigate = useWorkspace((s) => s.navigate);
  const current = useWorkspace((s) =>
    s.project === null ? undefined : s.index.projects.get(s.project),
  );
  const ecosystems = useMemo(() => {
    const names = new Set(report?.projects.flatMap((p) => p.ecosystems));
    if (report?.projects.some((p) => p.ecosystems.length > 1))
      names.add("Mixed");
    return [...names].sort();
  }, [report]);
  const items = useFiltered(report?.projects ?? []);

  if (!report) return <Empty />;
  return (
    <>
      <Filters ecosystems={ecosystems} />
      <List
        items={items}
        render={(p) => (
          <div className="flex items-center h-full gap-2">
            <button
              className="row flex-1 min-w-0"
              onClick={() => navigate("Projects", null, p.id)}
            >
              <Folder />
              <span className="min-w-0 flex-1 text-left">
                <b>{p.name}</b>
                <small>{p.path}</small>
              </span>
              {p.protected && <ShieldCheck />}
              <span className="badge">{p.ecosystems.join(" · ")}</span>
              <Space size={p.size} />
              <ChevronRight />
            </button>
            <FolderActions path={p.path} id={p.id} />
          </div>
        )}
      />
      {current && <ProjectDetails project={current} />}
    </>
  );
}
function CandidateCard({ item: c }: { item: Candidate }) {
  const fixture = useWorkspace((s) => s.config.fixture);
  const select = useWorkspace((s) => s.select);
  const selected = useWorkspace((s) => s.selected.has(c.id));
  const locked =
    blocked(c) ||
    (!!fixture &&
      (c.rule !== "cargo.target" ||
        c.risk !== "Low" ||
        c.confidence !== "High"));
  return (
    <div className="candidate">
      <div className="flex items-center gap-3">
        <input
          type="checkbox"
          aria-label={"Select " + c.path}
          disabled={locked}
          checked={!locked && selected}
          onChange={() => select(c.id)}
        />
        <div className="flex-1 min-w-0">
          <b>{c.path.split("/").pop()}</b>
          <small className="wrap">{c.path}</small>
        </div>
        <span className={"badge " + (locked ? "Protected" : c.risk)}>
          {locked
            ? "Protected"
            : c.risk === "Review"
              ? "Requires review"
              : c.risk + " risk"}
        </span>
        <Space size={c.size} />
      </div>
      <p>{c.reason}</p>
      {c.protection.length > 0 && <p>{c.protection.join(" · ")}</p>}
      {c.evidence.symlinks > 0 && (
        <p>{c.evidence.symlinks} symbolic links skipped</p>
      )}
      {c.evidence.hardLinks > 0 && (
        <p>
          {c.evidence.hardLinks} hard links · <Space size={c.evidence.shared} />{" "}
          excluded from estimates
        </p>
      )}
      <p>
        Plan-eligible estimate <Space size={c.planEligible ?? c.estimate} />
      </p>
      {c.planReason && <p>{c.planReason}</p>}
      {fixture ? (
        <p>
          <b>Restore</b> {c.restore}
        </p>
      ) : (
        <Guidance item={c} />
      )}
      <small>
        {c.ecosystem} · {c.rule} · {c.confidence} confidence
      </small>
    </div>
  );
}
export function Artifacts({ page }: { page: string }) {
  const report = useWorkspace((s) => s.report);
  const navigate = useWorkspace((s) => s.navigate);
  const select = useWorkspace((s) => s.select);
  const selected = useWorkspace((s) => s.selected);
  const [detailId, setDetail] = useState<number | null>(null);
  const [preview, setPreview] = useState(false);
  const candidateIds = useMemo(
    () => (detailId === null ? [] : [detailId]),
    [detailId],
  );
  const busy = useWorkspace((s) => s.busy);
  const detail = useWorkspace((s) =>
    detailId === null ? undefined : s.index.candidates.get(detailId),
  );
  const artifacts = useMemo(
    () =>
      report?.candidates.filter((c) =>
        page === "Dependencies"
          ? ["Dependencies", "Environment"].includes(c.category)
          : page === "Build Artifacts"
            ? c.category === "Build"
            : c.category === "Cache",
      ) ?? [],
    [report, page],
  );
  const items = useFiltered(artifacts);
  if (!report) return <Empty />;
  return (
    <>
      <div className="flex items-center justify-between">
        <span className="muted">
          {items.length} artifacts · <Space size={total(items)} />
        </span>
        <Button onClick={() => navigate("Cleanup Queue")}>
          Review queue ({selected.size})<ArrowUpRight />
        </Button>
      </div>
      <Filters />
      <List
        items={items}
        render={(c) => (
          <div className="flex items-center h-full gap-2 px-3">
            <input
              type="checkbox"
              aria-label={"Select " + c.path}
              checked={selected.has(c.id) && !blocked(c)}
              disabled={blocked(c)}
              onChange={() => select(c.id)}
            />
            <button
              className="row min-w-0 flex-1"
              aria-label={"Review candidate " + c.path}
              onClick={() => setDetail(c.id)}
            >
              <span className="flex-1 min-w-0 text-left">
                <b>{c.path.split("/").pop()}</b>
                <small>{c.path}</small>
              </span>
              <span className="badge">{blocked(c) ? "Protected" : c.risk}</span>
              <Space size={c.size} />
              <Info />
            </button>
          </div>
        )}
      />
      {detail && preview ? (
        <PlanPreview
          scanId={report.id}
          candidateIds={candidateIds}
          onClose={() => setPreview(false)}
        />
      ) : (
        detail && (
          <Modal title="Artifact details" onClose={() => setDetail(null)}>
            <CandidateCard item={detail} />
            <Button
              disabled={busy || blocked(detail) || !!detail.planIssue}
              onClick={() => setPreview(true)}
            >
              Validate cleanup
            </Button>
          </Modal>
        )
      )}
    </>
  );
}
export function Queue() {
  const comparison = useWorkspace((s) => s.comparison);
  const historical = useWorkspace((s) => s.historical);
  const scan = useWorkspace((s) => s.scan);
  const busy = useWorkspace((s) => s.busy);
  const fixture = useWorkspace((s) => s.config.fixture);
  const recovery = useWorkspace((s) => s.recovery);
  const report = useWorkspace((s) => s.report);
  const selected = useWorkspace((s) => s.selected);
  const navigate = useWorkspace((s) => s.navigate);
  const items = useMemo(
    () =>
      report?.candidates.filter((c) => selected.has(c.id) && !blocked(c)) ?? [],
    [selected, report],
  );
  const estimate = useMemo(() => eligibleTotal(items), [items]);
  const [preview, setPreview] = useState(false);
  const candidateIds = useMemo(() => items.map((item) => item.id), [items]);
  if (!report) return <Empty />;
  if (comparison) return <Verification comparison={comparison} />;
  if (fixture && historical)
    return (
      <section className="panel p-5">
        <h2>Scan {report.id} predates the operation</h2>
        <p>Refresh the fixture before selecting targets again.</p>
        <Button disabled={busy || !!recovery} onClick={() => scan()}>
          Refresh fixture
        </Button>
      </section>
    );

  return (
    <>
      <div className="panel p-5">
        <div className="flex items-center justify-between">
          <div>
            <ReadOnly />
            <h2 className="mt-2">
              {items.length} selected · <Space size={total(items)} /> detected
            </h2>
            <p>
              Plan-eligible estimate <Space size={estimate} /> ·{" "}
              {fixture
                ? "Only synthetic Cargo targets can move to quarantine. No space is freed."
                : "DevClean cannot move or delete files in this build."}
            </p>
            {!items.length && <p>Select artifacts below to build a preview.</p>}
            {items.length > 128 && <p>Select up to 128 artifacts per plan.</p>}
          </div>
          <Button
            variant="primary"
            disabled={!items.length || items.length > 128 || !!recovery || busy}
            onClick={() => setPreview(true)}
          >
            {fixture ? "Dry-run preview" : "Validate cleanup"}
          </Button>
        </div>
      </div>
      {!fixture && items.length > 0 && items.length <= 128 && (
        <section className="panel p-4">
          <h2>After manual cleanup</h2>
          <p>
            Compare the selected paths from scan {report.id} with a newer scan.
            Keep this selection until verification.
          </p>
          {items.some((c) => c.planIssue) ? (
            <p>
              Remove blocked candidates from the selection before verifying.
            </p>
          ) : (
            <VerifyActions
              key={report.id + ":" + candidateIds.join(",")}
              selection={{ scanId: report.id, candidateIds }}
            />
          )}
        </section>
      )}
      {items.length > 0 && (
        <div className="panel p-4">
          {items.map((c) => (
            <CandidateCard item={c} key={c.id} />
          ))}
        </div>
      )}
      <h2>Available artifacts</h2>
      {fixture && (
        <div className="panel p-4">
          {report.candidates
            .filter((c) => !selected.has(c.id))
            .map((c) => (
              <CandidateCard item={c} key={c.id} />
            ))}
          {!report.candidates.length && (
            <p>
              No Cargo targets in this scan. Check Cleanup History for recovery
              receipts.
            </p>
          )}
        </div>
      )}
      {!fixture && (
        <div className="flex gap-3">
          {(["Dependencies", "Build Artifacts", "Tool Caches"] as const).map(
            (page) => (
              <Button key={page} onClick={() => navigate(page)}>
                {page}
                <ArrowUpRight />
              </Button>
            ),
          )}
        </div>
      )}
      {preview && items.length > 0 && (
        <PlanPreview
          key={report.id}
          scanId={report.id}
          candidateIds={candidateIds}
          onClose={() => setPreview(false)}
        />
      )}
    </>
  );
}
