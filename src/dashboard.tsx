import { useState, lazy, Suspense, useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import {
  ArrowUpRight,
  HardDrive,
  FolderKanban,
  ChartPie,
  FolderOpen,
  ScanLine,
  Layers,
  Clock3,
  ChevronRight,
  ChartNoAxesCombined,
  type LucideIcon,
} from "lucide-react";
import { useWorkspace } from "./state";
import { Button, Choose, Space } from "./ui";
import { date, type Summary } from "./model";
const Treemap = lazy(() => import("./treemap"));

const colors = [
  "#41d5a3",
  "#679afc",
  "#a18af2",
  "#e9b663",
  "#ed8799",
  "#48c4cd",
  "#92b865",
  "#8d96a4",
];
function Metric({
  title,
  icon: Icon,
  tint,
  value,
  description,
}: {
  title: string;
  icon: LucideIcon;
  tint: string;
  value: React.ReactNode;
  description: string;
}) {
  return (
    <div className="panel metric">
      <div className="flex items-center gap-2.5">
        <div className={"metric-icon " + tint}>
          <Icon />
        </div>
        {title}
      </div>
      <strong>{value ?? "—"}</strong>
      <small>{description}</small>
    </div>
  );
}
function Ecosystems({ report }: { report: Summary | null }) {
  const navigate = useWorkspace((s) => s.navigate);
  const rows = useMemo(() => {
    const totals = new Map<string, { allocated: number; apparent: number }>();
    const other = { ...(report?.size ?? { allocated: 0, apparent: 0 }) };
    const account = (name: string, size: typeof other) => {
      const total = totals.get(name) ?? { allocated: 0, apparent: 0 };
      total.allocated += size.allocated;
      total.apparent += size.apparent;
      totals.set(name, total);
      other.allocated -= size.allocated;
      other.apparent -= size.apparent;
    };
    for (const p of report?.projects ?? []) {
      const name = p.ecosystems.length > 1 ? "Mixed" : p.ecosystems[0];
      account(name, p.own);
    }
    for (const item of report?.environments ?? []) {
      if (item.size) account(item.location.ecosystem, item.size);
    }
    if (other.allocated > 0 || other.apparent > 0) totals.set("Other", other);
    return [...totals].sort((a, b) => b[1].allocated - a[1].allocated);
  }, [report]);
  let start = 0;
  const segments = rows.map(([, n], i) => {
    const from = start;
    start += (100 * n.allocated) / Math.max(1, report!.size.allocated);
    return colors[i % colors.length] + " " + from + "% " + start + "%";
  });
  return (
    <section className="panel chart">
      <div className="panel-title">
        <ChartPie />
        Storage by ecosystem
      </div>
      <div className="chart-body">
        <div
          className="ring"
          style={
            start > 0
              ? { background: "conic-gradient(" + segments.join(",") + ")" }
              : undefined
          }
        >
          <div>{report ? <Space size={report.size} /> : <HardDrive />}</div>
        </div>
        {report && rows.length ? (
          <div className="flex-1 min-w-0">
            {rows.map(([name, n], i) => (
              <button
                className="legend"
                key={name}
                onClick={() =>
                  navigate(
                    name === "Other"
                      ? "Storage Explorer"
                      : report.environments?.some(
                            (item) =>
                              item.location.ecosystem === name &&
                              item.location.category === "Model",
                          )
                        ? "AI Models"
                        : report.environments?.some(
                              (item) => item.location.ecosystem === name,
                            )
                          ? "Developer Environments"
                          : "Projects",
                    null,
                    null,
                    name === "Other" ? "" : name,
                  )
                }
              >
                <i style={{ background: colors[i % colors.length] }} />
                {name}
                <span className="ml-auto">
                  <Space size={n} />
                </span>
              </button>
            ))}
          </div>
        ) : (
          <div>
            <b>{report ? "No allocated blocks" : "No storage data"}</b>
            <p>Scan your folders to see how space is used across ecosystems.</p>
          </div>
        )}
      </div>
    </section>
  );
}
export function Dashboard() {
  const historical = useWorkspace((s) => s.historical);
  const report = useWorkspace((s) => s.report);
  const config = useWorkspace((s) => s.config);
  const navigate = useWorkspace((s) => s.navigate);
  const scan = useWorkspace((s) => s.scan);
  const busy = useWorkspace((s) => s.busy);
  const [show, setShow] = useState(false);
  const roots = useQuery({
    queryKey: [
      "children",
      report?.id,
      null,
      { sort: "size", query: "", category: "" },
    ],
    queryFn: () => api.children(report!.id, null),
    enabled: !!report && !config.fixture,
  });
  const projects = useMemo(
    () =>
      [...(report?.projects ?? [])].sort(
        (a, b) => b.size.allocated - a.size.allocated,
      ),
    [report],
  );
  const ecosystemCount = useMemo(
    () =>
      new Set([
        ...projects.flatMap((p) => p.ecosystems),
        ...(report?.environments ?? [])
          .filter((i) => i.size)
          .map((i) => i.location.ecosystem),
      ]).size,
    [projects, report],
  );
  if (config.fixture && report)
    return (
      <div className="panel p-5">
        <h2>
          {historical ? "Historical fixture scan" : "Fixture scan"} {report.id}{" "}
          · {date(report.finished)}
        </h2>
        <p>
          {report.files} files · <Space size={report.size} /> scanned ·{" "}
          {report.candidates.length} candidates
        </p>
        <p>
          This is the last completed scan. Scan again to observe changes after a
          move or restoration.
        </p>
        <div className="flex gap-3 mt-4">
          <Button onClick={() => navigate("Cleanup Queue")}>
            Review candidates
          </Button>
          <Button onClick={() => navigate("Cleanup History")}>
            Recovery receipts
          </Button>
        </div>
      </div>
    );
  return (
    <>
      {!report && (
        <div className="hero">
          <div>
            <h2>
              {config.roots.length ? "Ready to scan" : "Welcome to DevClean"}
            </h2>
            <p>
              {config.roots.length
                ? "Scan your selected folders to discover projects and storage usage."
                : "Discover how much space your projects, dependencies and build artifacts use."}
            </p>
            <div className="flex gap-3 mt-5">
              {config.roots.length ? (
                <>
                  <Button
                    variant="primary"
                    disabled={busy}
                    onClick={() => scan()}
                  >
                    <ScanLine />
                    Start scan
                  </Button>
                  <Choose />
                </>
              ) : (
                <div className="flex gap-2 flex-wrap">
                  <Choose primary />
                  <Button onClick={() => navigate("Developer Environments")}>
                    Discover tools
                  </Button>
                </div>
              )}
            </div>
          </div>
        </div>
      )}
      {report && (
        <div className="flex items-center justify-between text-xs muted">
          <button
            className="flex gap-2 items-center"
            onClick={() => navigate("Scan History")}
          >
            <Clock3 size={15} />
            Scanned {date(report.finished)}
          </button>
          <Button variant="ghost" size="sm" onClick={() => setShow(!show)}>
            {show ? "Hide" : "Show"} scan details
          </Button>
        </div>
      )}
      {report && show && (
        <div className="panel p-4">
          <p>
            {report.files.toLocaleString()} files ·{" "}
            {report.directories.toLocaleString()} folders · {report.links} links
            skipped · {report.duplicates} hard links deduplicated
          </p>
          <p>
            Apparent size{" "}
            <Space
              size={{
                allocated: report.size.apparent,
                apparent: report.size.apparent,
              }}
            />
          </p>
          <div className="grid grid-cols-5 gap-3 my-4">
            {(["detected", "low", "review", "high", "protected"] as const).map(
              (key, i) => (
                <div key={key}>
                  <small>
                    {
                      [
                        "Detected artifacts",
                        "Low risk",
                        "Requires review",
                        "High risk",
                        "Protected",
                      ][i]
                    }
                  </small>
                  <Space size={report.artifacts[key]} />
                </div>
              ),
            )}
          </div>
          <p>
            Estimates include eligible low-risk and review-required items.
            Linked trees and missing evidence are excluded from planning.
          </p>
          {report.roots.map((path) => (
            <small key={path}>{path}</small>
          ))}
        </div>
      )}
      <div className="metrics">
        <Metric
          title="Total scanned"
          icon={HardDrive}
          tint="blue"
          value={report && <Space size={report.size} />}
          description={
            report
              ? report.files.toLocaleString() + " files scanned"
              : "Allocated disk space"
          }
        />
        <Metric
          title="Estimated reclaimable"
          icon={Layers}
          tint="green"
          value={
            report && <Space size={report.planEligible ?? report.reclaimable} />
          }
          description={
            report
              ? report.candidates.length +
                " detected artifacts · before validation"
              : "Potential savings"
          }
        />
        <Metric
          title="Detected projects"
          icon={FolderKanban}
          tint="purple"
          value={report?.projects.length}
          description={
            report ? ecosystemCount + " ecosystems" : "Across all ecosystems"
          }
        />
      </div>
      <div className="dash-grid">
        <Ecosystems report={report} />
        <section className="panel chart">
          <div className="panel-title">
            <ChartNoAxesCombined />
            Largest projects
            {report && (
              <Button
                variant="ghost"
                size="sm"
                className="ml-auto"
                onClick={() => navigate("Projects")}
              >
                View all
                <ArrowUpRight />
              </Button>
            )}
          </div>
          {projects.length ? (
            <div className="p-3">
              {projects.slice(0, 5).map((p) => (
                <button
                  className="row"
                  key={p.id}
                  onClick={() => navigate("Projects", null, p.id)}
                >
                  <FolderOpen />
                  <span className="flex-1 truncate text-left">
                    {p.name}
                    <small>{p.ecosystems.join(" · ")}</small>
                  </span>
                  <Space size={p.size} />
                  <ChevronRight />
                </button>
              ))}
            </div>
          ) : (
            <div className="empty chart-empty">
              <FolderOpen />
              <b>{report ? "No projects detected" : "No projects yet"}</b>
              <p>
                {report
                  ? "Try a folder with project manifests."
                  : "Your largest projects will appear here after a scan."}
              </p>
            </div>
          )}
        </section>
      </div>
      {report && roots.data && roots.data.allocated > 0 && (
        <section className="panel">
          <div className="panel-title">
            <FolderOpen />
            Storage map
            <Button
              className="ml-auto"
              variant="ghost"
              onClick={() => navigate("Storage Explorer")}
            >
              Explore
              <ArrowUpRight />
            </Button>
          </div>
          <div className="p-4">
            <Suspense fallback={<p>Loading map…</p>}>
              <Treemap
                items={roots.data.items}
                open={(id) => navigate("Storage Explorer", id)}
              />
            </Suspense>
          </div>
        </section>
      )}
      {roots.error && <p role="alert">{String(roots.error)}</p>}
      {report && (
        <section className="panel">
          <div className="panel-title">
            <FolderOpen />
            Largest folders and files
            <Button
              className="ml-auto"
              variant="ghost"
              onClick={() => navigate("Storage Explorer")}
            >
              Explore
              <ArrowUpRight />
            </Button>
          </div>
          <div className="p-3">
            {report.largest.map((n) => (
              <button
                className="row"
                key={n.id}
                onClick={() =>
                  navigate("Storage Explorer", n.directory ? n.id : n.parent)
                }
              >
                <span className="flex-1 truncate text-left">
                  {n.name}
                  <small>{n.path}</small>
                </span>
                <Space size={n.size} />
                <ChevronRight />
              </button>
            ))}
          </div>
        </section>
      )}
    </>
  );
}
