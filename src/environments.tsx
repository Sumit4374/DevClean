import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { FolderSearch, Search, ScanLine, ChevronRight } from "lucide-react";
import { api } from "./api";
import {
  bytes,
  date,
  type EnvironmentLocation,
  type Inventory,
  type Size,
} from "./model";
import { useWorkspace } from "./state";
import { Button, Space } from "./ui";
import { useDebounce } from "./use-debounce";
import { ModelInventory } from "./models";

function Breakdown({ rows }: { rows: Inventory[] }) {
  const units = useWorkspace((s) => s.config.settings.units);
  const totals = useMemo(() => {
    const groups = new Map<string, Size>();
    for (const { location, size } of rows) {
      if (!size) continue;
      const sum = groups.get(location.ecosystem) ?? {
        allocated: 0,
        apparent: 0,
      };
      sum.allocated += size.allocated;
      sum.apparent += size.apparent;
      groups.set(location.ecosystem, sum);
    }
    return [...groups].sort((a, b) => b[1].allocated - a[1].allocated);
  }, [rows]);
  if (!totals.length) return null;
  const total = totals.reduce((n, [, size]) => n + size.allocated, 0);
  return (
    <section className="panel p-5">
      <div className="flex items-center justify-between">
        <h2>Environment storage by ecosystem</h2>
        <b>{bytes(total, units)} allocated</b>
      </div>
      <div className="mt-3 grid gap-2">
        {totals.map(([name, size]) => (
          <div
            key={name}
            className="grid grid-cols-[7rem_1fr_8rem_8rem] items-center gap-3 text-sm"
          >
            <b>{name}</b>
            <div className="h-2 rounded-full bg-[var(--hover)]">
              <div
                className="h-2 rounded-full bg-[var(--accent)]"
                style={{
                  width: (size.allocated / Math.max(1, total)) * 100 + "%",
                }}
              />
            </div>
            <span className="text-right">
              <Space size={size} />
            </span>
            <small className="text-right">
              {bytes(size.apparent, units)} apparent
            </small>
          </div>
        ))}
      </div>
    </section>
  );
}

function LocationRow({
  location,
  inventory,
  discovered,
  disabled,
}: {
  location: EnvironmentLocation;
  inventory?: Inventory;
  discovered: boolean;
  disabled: boolean;
}) {
  const config = useWorkspace((s) => s.config);
  const update = useWorkspace((s) => s.update);
  const navigate = useWorkspace((s) => s.navigate);
  const selected = config.environments?.[location.path];
  const renew = config.reapproval.includes(location.path);
  const observed = inventory?.size;
  const inScope = config.roots.some(
    (root) => location.path === root || location.path.startsWith(root + "/"),
  );
  const blocked = location.blocked;
  const risk =
    blocked || renew ? "Protected" : (inventory?.risk ?? location.risk);
  return (
    <article className="panel p-5">
      <div className="flex flex-wrap justify-between items-start gap-3">
        <div className="flex-1 min-w-0">
          <div className="flex items-center flex-wrap gap-2">
            <h2>{location.tool}</h2>
            <span className="badge">{risk} risk</span>
            {location.shared && <span className="badge">Shared</span>}
          </div>
          <small className="wrap mt-1">{location.path}</small>
          <p>
            {location.ecosystem} ·{" "}
            {location.category === "Sdk" ? "SDK" : location.category} ·{" "}
            {location.purpose}
          </p>
        </div>
        <div className="text-right">
          {observed ? (
            <>
              <b>
                <Space size={observed} /> allocated
              </b>
              <small>
                {bytes(observed.apparent, config.settings.units)} apparent
              </small>
            </>
          ) : (
            <span className="muted text-sm">
              {inventory ? "Not observed" : "Not scanned"}
            </span>
          )}
        </div>
      </div>
      {inventory?.warning && <p role="status">{inventory.warning}</p>}
      {inventory?.associatedProject && (
        <p className="wrap">Project · {inventory.associatedProject}</p>
      )}
      {inventory &&
        selected?.grant.generation !== inventory.grant.generation && (
          <p>Historical observation. Scan again to update this location.</p>
        )}
      {blocked && <p role="status">{location.blocked}</p>}
      {renew && (
        <p role="alert">
          Approval changed. Discover the folder again and renew approval.
        </p>
      )}
      {selected && !inventory && <p>Included in the next scan.</p>}
      {!selected && inScope && (
        <p>
          Already inside a scan root. Including it identifies the storage
          separately.
        </p>
      )}
      {selected && !selected.addedRoot && (
        <p>
          Included within an existing root. Removing this label keeps the parent
          scan scope.
        </p>
      )}
      <details className="mt-3">
        <summary className="cursor-pointer text-sm font-medium">
          Detection and restoration guidance
        </summary>
        <p className="mt-2">
          {location.evidence} · {location.confidence} confidence
        </p>
        <p>
          {location.guidance} {location.limitation}
        </p>
        {inventory && (
          <p>
            {inventory.evidence.symlinks} symbolic links skipped ·{" "}
            {inventory.evidence.hardLinks} hard-linked entries ·{" "}
            <Space size={inventory.evidence.shared} /> charged to shared links
          </p>
        )}
      </details>
      <div className="mt-4 flex flex-wrap gap-2">
        {selected && (
          <Button
            disabled={disabled}
            onClick={() =>
              update(() =>
                api.removeEnvironment(config.generation, location.id),
              )
            }
          >
            Remove from inventory
          </Button>
        )}
        {renew &&
          !discovered &&
          location.category === "Model" &&
          ["LM Studio", "Custom models"].includes(location.tool) && (
            <Button
              disabled={disabled}
              onClick={() =>
                update(() =>
                  api.chooseModelDirectory(
                    config.generation,
                    location.tool === "LM Studio",
                  ),
                )
              }
            >
              Choose folder again
            </Button>
          )}
        {discovered && (!selected || renew) && (
          <Button
            disabled={disabled || !!location.blocked}
            onClick={() =>
              update(() =>
                api.chooseEnvironment(config.generation, location.id),
              )
            }
          >
            {renew ? "Renew approval" : "Choose folder"}
          </Button>
        )}
        {inventory?.nodeId != null && (
          <Button
            onClick={() => navigate("Storage Explorer", inventory.nodeId)}
          >
            Explore <ChevronRight />
          </Button>
        )}
      </div>
    </article>
  );
}

export function Environments({ models = false }: { models?: boolean }) {
  const config = useWorkspace((s) => s.config);
  const report = useWorkspace((s) => s.report);
  const busy = useWorkspace((s) => s.busy);
  const scan = useWorkspace((s) => s.scan);
  const update = useWorkspace((s) => s.update);
  const ecosystem = useWorkspace((s) => s.ecosystem);
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("");
  const delayed = useDebounce(query.trim().toLowerCase());
  const discovery = useQuery({
    queryKey: [models ? "model-discovery" : "environment-discovery"],
    queryFn: models ? api.discoverModels : api.discoverEnvironments,
    enabled: false,
  });
  const measured = useMemo(
    () =>
      (report?.environments ?? []).filter(
        (item) => (item.location.category === "Model") === models,
      ),
    [report, models],
  );
  const rows = useMemo(() => {
    const locations = new Map<string, EnvironmentLocation>();
    const observed = new Map<string, Inventory>();
    for (const item of measured) {
      observed.set(item.location.id, item);
      locations.set(item.location.id, item.location);
    }
    for (const item of Object.values(config.environments ?? {}))
      if ((item.location.category === "Model") === models)
        locations.set(item.location.id, item.location);
    for (const item of discovery.data?.locations ?? [])
      locations.set(item.id, item);
    return [...locations.values()]
      .sort(
        (a, b) =>
          a.ecosystem.localeCompare(b.ecosystem) ||
          a.tool.localeCompare(b.tool),
      )
      .map((location) => {
        const inventory = observed.get(location.id);
        const selected = config.environments?.[location.path];
        // Keep the explanation attached to the scan that measured these bytes.
        if (
          inventory &&
          inventory.grant.generation !== selected?.grant.generation
        )
          return {
            location: { ...inventory.location, blocked: location.blocked },
            inventory,
          };
        return { location, inventory };
      });
  }, [config.environments, measured, discovery.data, models]);
  const ecosystems = [...new Set(rows.map((row) => row.location.ecosystem))];
  const filtered = rows.filter(
    ({ location: l }) =>
      (!ecosystem || l.ecosystem === ecosystem) &&
      (!category || l.category === category) &&
      [l.path, l.tool, l.ecosystem, l.purpose].some((value) =>
        value.toLowerCase().includes(delayed),
      ),
  );
  const detected = new Set(discovery.data?.locations.map((item) => item.id));
  const count = Object.values(config.environments ?? {}).filter(
    (item) => (item.location.category === "Model") === models,
  ).length;
  const [lmStudio, setLmStudio] = useState(false);
  const [showLocations, setShowLocations] = useState(false);
  return (
    <>
      <div className="panel p-5">
        <div className="flex flex-wrap justify-between items-center gap-3">
          <h2>
            {count} included · {config.roots.length} scan roots
          </h2>
          <div className="flex flex-wrap gap-2">
            <Button
              disabled={busy || discovery.isFetching}
              onClick={() => {
                setShowLocations(true);
                void discovery.refetch();
              }}
            >
              <FolderSearch />
              {discovery.isFetching
                ? "Discovering…"
                : models
                  ? "Discover libraries"
                  : "Discover locations"}
            </Button>
            <Button
              variant="primary"
              disabled={
                !count ||
                busy ||
                discovery.isFetching ||
                !!config.reapproval.length
              }
              onClick={() => scan()}
            >
              <ScanLine />
              {models
                ? "Refresh all approved roots"
                : "Scan all approved roots"}
            </Button>
          </div>
        </div>
        {models && (
          <div className="flex flex-wrap gap-3 items-center mt-3">
            <select
              aria-label="Custom library type"
              value={lmStudio ? "lm" : "custom"}
              onChange={(e) => setLmStudio(e.target.value === "lm")}
            >
              <option value="custom">Custom models</option>
              <option value="lm">LM Studio</option>
            </select>
            <Button
              disabled={busy || discovery.isFetching}
              onClick={() => {
                setShowLocations(true);
                void update(() =>
                  api.chooseModelDirectory(config.generation, lmStudio),
                );
              }}
            >
              Choose model folder
            </Button>
            {rows.length > 0 && measured.length > 0 && (
              <Button onClick={() => setShowLocations(!showLocations)}>
                {showLocations ? "Hide libraries" : "Show libraries"} ·{" "}
                {rows.length}
              </Button>
            )}
          </div>
        )}
        <p>
          Discovery checks known directory names and tool settings. Choose a
          location in the native folder picker before scanning. Sizes come from
          the selected scan.
        </p>
        {report && (
          <small className="mt-2">
            {models && measured.length ? "Last observation · " : ""}Scan{" "}
            {report.id} · {date(report.finished)}
          </small>
        )}
      </div>
      {discovery.error && <p role="alert">{String(discovery.error)}</p>}
      {discovery.data?.warnings.map((warning, index) => (
        <p key={index} className="notice">
          {warning}
        </p>
      ))}
      {models ? (
        <ModelInventory rows={measured} />
      ) : (
        <Breakdown rows={measured} />
      )}
      {rows.length > 0 && !models && (
        <div className="flex flex-wrap gap-3">
          <div className="input flex-1">
            <Search />
            <input
              placeholder="Search tools and locations"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>
          <select
            aria-label="Environment ecosystem"
            value={ecosystem}
            onChange={(e) =>
              useWorkspace.setState({ ecosystem: e.target.value })
            }
          >
            <option value="">All ecosystems</option>
            {ecosystems.map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
          <select
            aria-label="Storage category"
            value={category}
            onChange={(e) => setCategory(e.target.value)}
          >
            <option value="">All categories</option>
            {[...new Set(rows.map((row) => row.location.category))].map(
              (kind) => (
                <option key={kind} value={kind}>
                  {kind === "Sdk" ? "SDK" : kind}
                </option>
              ),
            )}
          </select>
        </div>
      )}
      {(!models || showLocations || !measured.length) &&
        (models ? rows : filtered).map(({ location, inventory }) => (
          <LocationRow
            key={location.id}
            location={location}
            inventory={inventory}
            discovered={detected.has(location.id)}
            disabled={busy || discovery.isFetching}
          />
        ))}
      {!(models ? rows : filtered).length &&
        !discovery.isFetching &&
        !discovery.error && (
          <div className="panel empty">
            {rows.length
              ? "No matching locations"
              : discovery.data
                ? models
                  ? "No model libraries found"
                  : "No developer locations found"
                : models
                  ? "Discover local libraries or choose a custom model folder."
                  : "Discover caches, stores and installed tools to choose what to scan."}
          </div>
        )}
    </>
  );
}
