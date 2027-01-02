import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { ChevronRight, RefreshCw, Search, Server } from "lucide-react";
import { api } from "./api";
import {
  bytes,
  date,
  type EngineEndpoint,
  type EngineInventory,
  type EngineResource,
  type EngineSocket,
} from "./model";
import { client, useWorkspace } from "./state";
import { useDebounce } from "./use-debounce";
import { Button, Modal } from "./ui";

const engines = {
  docker: "Docker",
  dockerRootless: "Docker · Rootless",
  podman: "Podman",
  podmanRootless: "Podman · Rootless",
};
const availability = {
  present: "Socket available",
  missing: "Socket missing",
  inaccessible: "Permission denied",
  invalid: "Unsupported socket",
};
const tabs = {
  images: "Images",
  containers: "Containers",
  volumes: "Volumes",
  buildCache: "Build Cache",
} as const;
type Tab = keyof typeof tabs;
const sections = Object.keys(tabs) as Tab[];
const statusKey = ["engine-inventory-status"];
const pageSize = 60;

function useSize() {
  const units = useWorkspace((s) => s.config.settings.units);
  return (value: number | null) =>
    value == null ? "Unknown" : bytes(value, units);
}

function title(item: EngineResource) {
  return item.tags?.[0] ?? item.name;
}

function Details({
  item,
  tab,
  close,
}: {
  item: EngineResource;
  tab: Tab;
  close: () => void;
}) {
  const size = useSize();
  const fields: [string, string][] = [
    ["Identifier", item.id],
    [
      tab === "containers" ? "Writable layer" : "Reported size",
      size(item.size),
    ],
  ];
  if (tab === "images") {
    fields.push(
      [
        "Tags",
        item.tags == null ? "Unknown" : item.tags.join(", ") || "Untagged",
      ],
      ["Shared layers", size(item.sharedSize)],
      ["Unique size", size(item.uniqueSize)],
    );
  }
  if (tab === "containers") {
    fields.push(
      ["Image", item.image || "Unknown"],
      ["State", item.state || "Unknown"],
      ["Volumes", item.volumes?.join(", ") ?? "Unknown"],
    );
  }
  if (tab === "volumes") {
    fields.push(
      ["Driver", item.driver || "Unknown"],
      ["Containers", item.containers?.join(", ") ?? "Unknown"],
      ["Engine reclaimable estimate", size(item.reclaimable)],
    );
  }
  if (tab === "images" || tab === "volumes")
    fields.push(["Container references", String(item.references ?? "Unknown")]);
  if (tab !== "volumes")
    fields.push(["Created", item.created ? date(item.created) : "Unknown"]);
  if (tab === "buildCache")
    fields.push(["Last used", item.lastUsed ? date(item.lastUsed) : "Unknown"]);
  return (
    <Modal title={tabs[tab] + " · Details"} onClose={close}>
      <h2 className="wrap">{title(item)}</h2>
      {item.evidence.map((text, i) => (
        <p
          key={text}
          className={item.classes[i] === "Persistent data" ? "High" : ""}
        >
          {text}
        </p>
      ))}
      <dl className="grid grid-cols-[9rem_1fr] gap-3 mt-4 text-sm">
        {fields.map(([key, value]) => (
          <div key={key} className="contents">
            <dt className="muted">{key}</dt>
            <dd className="wrap">{value || "None"}</dd>
          </div>
        ))}
      </dl>
      <p className="mt-4">
        Usage describes references at refresh time. It cannot predict what space
        would be freed.
      </p>
    </Modal>
  );
}

function Resources({ tab, items }: { tab: Tab; items: EngineResource[] }) {
  const size = useSize();
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState("");
  const [sort, setSort] = useState("largest");
  const [page, setPage] = useState(0);
  const [selected, select] = useState<EngineResource | null>(null);
  const query = useDebounce(search.trim().toLowerCase());
  const classes = useMemo(
    () => [...new Set(items.flatMap((item) => item.classes))].sort(),
    [items],
  );
  const rows = useMemo(() => {
    return items
      .filter(
        (item) =>
          (!filter || item.classes.includes(filter)) &&
          (!query ||
            [
              item.name,
              item.id,
              item.image,
              item.driver,
              item.state,
              ...(item.tags ?? []),
              ...(item.volumes ?? []),
              ...(item.containers ?? []),
            ].some((value) => value?.toLowerCase().includes(query))),
      )
      .sort((a, b) => {
        if (sort === "name") return title(a).localeCompare(title(b));
        if (a.size == null || b.size == null)
          return Number(a.size == null) - Number(b.size == null);
        return sort === "largest" ? b.size - a.size : a.size - b.size;
      });
  }, [query, items, sort, filter]);
  const offset = page * pageSize;
  return (
    <>
      <div className="flex flex-wrap gap-3">
        <div className="input flex-1">
          <Search />
          <input
            placeholder={"Search " + tabs[tab].toLowerCase()}
            value={search}
            onChange={(e) => {
              setSearch(e.target.value);
              setPage(0);
            }}
          />
        </div>
        <select
          aria-label="Resource classification"
          value={filter}
          onChange={(e) => {
            setFilter(e.target.value);
            setPage(0);
          }}
        >
          <option value="">All classifications</option>
          {classes.map((name) => (
            <option key={name}>{name}</option>
          ))}
        </select>
        <select
          aria-label="Sort resources"
          value={sort}
          onChange={(e) => {
            setSort(e.target.value);
            setPage(0);
          }}
        >
          <option value="largest">Largest first</option>
          <option value="smallest">Smallest first</option>
          <option value="name">Name</option>
        </select>
      </div>
      <div className="panel p-2">
        {!rows.length && <div className="empty">No matching resources</div>}
        {rows.slice(offset, offset + pageSize).map((item, index) => (
          <button
            key={item.id + index}
            className="row text-left"
            onClick={() => select(item)}
          >
            <span className="flex-1 min-w-0">
              <b className="block truncate">{title(item)}</b>
              <small className="truncate">
                {tab === "images"
                  ? item.tags == null
                    ? "Tags unknown"
                    : item.tags.length
                      ? "Tagged"
                      : "Untagged"
                  : tab === "containers"
                    ? (item.state ?? "State unknown")
                    : tab === "volumes"
                      ? (item.driver ?? "Driver unknown")
                      : item.lastUsed
                        ? "Last used " + date(item.lastUsed)
                        : "Last used unknown"}
                {tab === "volumes" ? "" : " · " + item.id}
              </small>
            </span>
            <span className="flex flex-wrap gap-1">
              {item.classes.map((label) => (
                <span
                  className={
                    "badge " + (label === "Persistent data" ? "High" : "")
                  }
                  key={label}
                >
                  {label}
                </span>
              ))}
            </span>
            <span className="tabular-nums text-right min-w-20">
              {size(item.size)}
            </span>
            <ChevronRight />
          </button>
        ))}
        {rows.length > pageSize && (
          <div className="flex items-center justify-between px-3 py-2">
            <small>
              {offset + 1}–{Math.min(offset + pageSize, rows.length)} of{" "}
              {rows.length}
            </small>
            <div className="flex gap-2">
              <Button disabled={!page} onClick={() => setPage(page - 1)}>
                Previous
              </Button>
              <Button
                disabled={offset + pageSize >= rows.length}
                onClick={() => setPage(page + 1)}
              >
                Next
              </Button>
            </div>
          </div>
        )}
      </div>
      {selected && (
        <Details item={selected} tab={tab} close={() => select(null)} />
      )}
    </>
  );
}

function Report({
  report,
  endpoint,
}: {
  report: EngineInventory;
  endpoint: EngineEndpoint;
}) {
  const size = useSize();
  const [tab, setTab] = useState<Tab>("images");
  const items = report[tab].items;
  return (
    <>
      <div className="panel p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2>
            {engines[endpoint]} · {report.version || "Unknown version"}
          </h2>
          <small>Last successful refresh · {date(report.refreshed)}</small>
        </div>
        <p>
          Engine sizes can overlap across layers and caches. Physical disk use
          is unknown. These figures stay separate from filesystem scans and
          reclaimable estimates are approximate.
        </p>
        <div
          className="grid grid-cols-4 gap-2 mt-4"
          role="group"
          aria-label="Resource type"
        >
          {sections.map((key) => (
            <button
              key={key}
              className={"engine-tab " + (tab === key ? "selected" : "")}
              aria-pressed={tab === key}
              onClick={() => setTab(key)}
            >
              <b>
                {tabs[key]} · {report[key].items?.length ?? "—"}
              </b>
              <strong className="block mt-2">{size(report[key].total)}</strong>
              <small>Engine total</small>
              <small className="mt-2">
                {size(report[key].reclaimable)} reclaimable
              </small>
            </button>
          ))}
        </div>
      </div>
      {report.warnings.length > 0 && (
        <div className="notice" role="status">
          <b>Partial inventory</b>
          {report.warnings.map((w) => (
            <p key={w}>{w}</p>
          ))}
        </div>
      )}
      {tab === "volumes" && (
        <div className="notice High">
          Persistent data · Even unattached volumes can contain databases,
          backups and other irreplaceable files.
        </div>
      )}
      {tab === "images" && (
        <small>
          Image sizes include shared layers. Open an image to inspect its shared
          and unique bytes.
        </small>
      )}
      {tab === "containers" && (
        <small>
          Sizes describe writable layers only. Images and mounted volumes are
          separate.
        </small>
      )}
      {items == null ? (
        <div className="panel empty">
          {tabs[tab]} inventory unavailable for this engine.
        </div>
      ) : !items.length ? (
        <div className="panel empty">
          No {tabs[tab].toLowerCase()} reported.
        </div>
      ) : (
        <Resources key={tab} items={items} tab={tab} />
      )}
    </>
  );
}

function EndpointList({
  sockets,
  selected,
  choose,
}: {
  sockets: EngineSocket[];
  selected?: EngineEndpoint;
  choose: (endpoint: EngineEndpoint) => void;
}) {
  return (
    <div className="grid grid-cols-2 gap-2 my-4">
      {sockets.map((socket) => (
        <button
          className={
            "engine-tab " + (socket.endpoint === selected ? "selected" : "")
          }
          key={socket.endpoint}
          aria-pressed={socket.endpoint === selected}
          onClick={() => choose(socket.endpoint)}
        >
          <span className="flex flex-wrap justify-between gap-1">
            <b>{engines[socket.endpoint]}</b>
            <span className="muted">{availability[socket.availability]}</span>
          </span>
          <small className="wrap">{socket.path}</small>
        </button>
      ))}
    </div>
  );
}

export function Containers() {
  const [selected, choose] = useState<EngineEndpoint>();
  const [error, setError] = useState("");
  const [starting, setStarting] = useState(false);
  const sockets = useQuery({
    queryKey: ["engine-sockets"],
    queryFn: api.containerEndpoints,
    staleTime: 0,
  });
  const status = useQuery({
    queryKey: statusKey,
    queryFn: api.inventoryStatus,
    staleTime: 0,
    refetchInterval: (query) => {
      const phase = query.state.data?.update.phase;
      return phase && ["running", "cancelling", "saving"].includes(phase)
        ? 400
        : false;
    },
  });
  const job = status.data;
  const busy =
    starting ||
    (!!job && ["running", "cancelling", "saving"].includes(job.update.phase));
  const endpoint =
    selected ??
    job?.endpoint ??
    sockets.data?.find((s) => s.availability === "present")?.endpoint ??
    sockets.data?.[0]?.endpoint;
  const socket = sockets.data?.find((s) => s.endpoint === endpoint);
  const current = job?.endpoint === endpoint ? job?.update : undefined;
  const report = useQuery({
    queryKey: [
      "container-inventory",
      endpoint,
      current?.phase === "completed" ? current.session : null,
    ],
    queryFn: () => api.containerInventory(endpoint!),
    enabled: !!endpoint,
    staleTime: 0,
  });

  async function refresh() {
    if (!endpoint || busy) return;
    setError("");
    setStarting(true);
    try {
      const update = await api.startInventory(endpoint);
      client.setQueryData(statusKey, { endpoint, update });
    } catch (err) {
      setError(String(err));
    } finally {
      setStarting(false);
    }
  }
  async function cancel() {
    if (!job) return;
    try {
      const update = await api.cancelInventory(job.update.session);
      client.setQueryData(statusKey, { endpoint: job.endpoint, update });
    } catch (err) {
      setError(String(err));
    }
  }
  return (
    <>
      <section className="panel p-5">
        <div className="flex flex-wrap justify-between items-center gap-2">
          <h2>Local engines</h2>
          <div className="flex gap-2">
            <Button
              disabled={busy || sockets.isFetching}
              onClick={() => void sockets.refetch()}
            >
              <Server />
              Check sockets
            </Button>
            {busy && job?.update.phase === "running" ? (
              <Button onClick={cancel}>Cancel refresh</Button>
            ) : (
              <Button
                variant="primary"
                disabled={busy || socket?.availability !== "present"}
                onClick={refresh}
              >
                <RefreshCw />
                Refresh inventory
              </Button>
            )}
          </div>
        </div>
        <p>
          Socket checks use local metadata. Each refresh requires approval to
          connect. Engine access can grant broad privileges.
        </p>
        {sockets.data && (
          <EndpointList
            sockets={sockets.data}
            selected={endpoint}
            choose={(value) => {
              choose(value);
              setError("");
            }}
          />
        )}
        {busy && (
          <p role="status">
            {job
              ? "Refreshing " +
                engines[job.endpoint] +
                " · " +
                (job.update.phase === "cancelling"
                  ? "Cancelling…"
                  : "Waiting for approval or engine response…")
              : "Starting refresh…"}
          </p>
        )}
        {!busy && current?.phase === "cancelled" && (
          <p role="status">
            Refresh cancelled. Previous inventory is preserved.
          </p>
        )}
        {(error ||
          sockets.error ||
          status.error ||
          report.error ||
          current?.error) && (
          <p role="alert" className="High">
            {String(
              error ||
                sockets.error ||
                status.error ||
                report.error ||
                current?.error,
            )}
          </p>
        )}
      </section>
      {report.data && endpoint ? (
        <Report
          key={endpoint + report.data.refreshed}
          report={report.data}
          endpoint={endpoint}
        />
      ) : (
        !busy && (
          <div className="panel empty">
            {sockets.isPending || report.isLoading
              ? "Checking local engines…"
              : socket?.availability === "present"
                ? "Refresh inventory to inspect this engine."
                : "No accessible socket for this endpoint."}
          </div>
        )
      )}
    </>
  );
}
