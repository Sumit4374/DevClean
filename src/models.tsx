import { useMemo, useState } from "react";
import { ChevronRight, Search } from "lucide-react";
import { bytes, date, type Inventory, type ModelItem } from "./model";
import { useWorkspace } from "./state";
import { Button, Modal } from "./ui";
import { useDebounce } from "./use-debounce";

type Entry = ModelItem & { ecosystem: string };
const pageSize = 50;

function Details({ item, close }: { item: Entry; close: () => void }) {
  const units = useWorkspace((s) => s.config.settings.units);
  const size = (value: number | null) =>
    value == null ? "Unknown" : bytes(value, units);
  const fields = [
    ["Library", item.ecosystem],
    ["Classification", item.category],
    ["Format", item.format],
    ["Tag or revision", item.revision ?? "Unknown"],
    ["Identification", item.confidence + " confidence"],
    ["Last modified", item.modified ? date(item.modified) : "Unknown"],
    ["Logical size", size(item.logical)],
    ["Exclusive allocation", size(item.exclusive?.allocated ?? null)],
    ["Exclusive apparent", size(item.exclusive?.apparent ?? null)],
    ["Shared allocation", size(item.shared.allocated)],
    ["Shared apparent", size(item.shared.apparent)],
  ];
  return (
    <Modal title="Model details" onClose={close}>
      <h2 className="wrap">{item.name}</h2>
      <p className="wrap">{item.path}</p>
      {item.partial && (
        <p className="High">
          Incomplete references or scan. Some measurements are unknown.
        </p>
      )}
      <dl className="grid grid-cols-[10rem_1fr] gap-3 mt-4 text-sm">
        {fields.map(([key, value]) => (
          <div key={key} className="contents">
            <dt className="muted">{key}</dt>
            <dd className="wrap">{value}</dd>
          </div>
        ))}
      </dl>
      <p className="mt-4">
        Shared references can appear in several records. Architecture, parameter
        count and quantization are unknown. Local weights and datasets may be
        irreplaceable.
      </p>
    </Modal>
  );
}

function Overview({ rows }: { rows: Inventory[] }) {
  const units = useWorkspace((s) => s.config.settings.units);
  const totals = useMemo(() => {
    const groups = new Map<string, { allocated: number; apparent: number }>();
    let allocated = 0,
      apparent = 0,
      exclusive = 0,
      shared = 0,
      unattributed = 0;
    for (const { location, size, models } of rows) {
      if (!size || !models) continue;
      const sum = groups.get(location.ecosystem) ?? {
        allocated: 0,
        apparent: 0,
      };
      sum.allocated += size.allocated;
      sum.apparent += size.apparent;
      groups.set(location.ecosystem, sum);
      allocated += size.allocated;
      apparent += size.apparent;
      exclusive += models.exclusive.allocated;
      shared += models.shared.allocated;
      unattributed += models.unattributed.allocated;
    }
    return {
      groups: [...groups].sort((a, b) => b[1].allocated - a[1].allocated),
      allocated,
      apparent,
      exclusive,
      shared,
      unattributed,
    };
  }, [rows]);
  if (!totals.groups.length) return null;
  return (
    <section className="panel p-5">
      <div className="flex flex-wrap gap-2 justify-between items-center">
        <h2>Model storage</h2>
        <b>
          {bytes(totals.allocated, units)} allocated ·{" "}
          {bytes(totals.apparent, units)} apparent
        </b>
      </div>
      <div className="grid grid-cols-3 gap-3 mt-4">
        {(["exclusive", "shared", "unattributed"] as const).map((key) => (
          <div key={key}>
            <small className="capitalize">{key} allocation</small>
            <b className="text-lg">{bytes(totals[key], units)}</b>
          </div>
        ))}
      </div>
      <div className="mt-4 grid gap-2">
        {totals.groups.map(([name, size]) => (
          <div
            key={name}
            className="grid grid-cols-[10rem_1fr_7rem_8rem] gap-3 items-center text-sm"
          >
            <b>{name}</b>
            <div className="h-2 rounded-full bg-[var(--hover)]">
              <div
                className="h-2 rounded-full bg-[var(--accent)]"
                style={{
                  width:
                    (size.allocated / Math.max(1, totals.allocated)) * 100 +
                    "%",
                }}
              />
            </div>
            <span className="text-right">{bytes(size.allocated, units)}</span>
            <small className="text-right">
              {bytes(size.apparent, units)} apparent
            </small>
          </div>
        ))}
      </div>
      <p className="mt-3">
        Each observed inode is charged once. Shared bytes can appear in multiple
        model sizes. Unattributed storage includes directories, metadata and
        unidentified files. These figures are outside cleanup estimates.
      </p>
    </section>
  );
}

export function ModelInventory({ rows }: { rows: Inventory[] }) {
  const units = useWorkspace((s) => s.config.settings.units);
  const ecosystem = useWorkspace((s) => s.ecosystem);
  const [query, setQuery] = useState("");
  const [format, setFormat] = useState("");
  const [sort, setSort] = useState("allocated");
  const [page, setPage] = useState(0);
  const [item, select] = useState<Entry | null>(null);
  const delayed = useDebounce(query.trim().toLowerCase());
  const entries = useMemo(
    () =>
      rows.flatMap(({ location, models }) =>
        (models?.items ?? []).map((item) => ({
          ...item,
          ecosystem: location.ecosystem,
        })),
      ),
    [rows],
  );
  const filtered = useMemo(
    () =>
      entries
        .filter(
          (entry) =>
            (!ecosystem || entry.ecosystem === ecosystem) &&
            (!format || entry.format === format) &&
            [entry.name, entry.path, entry.revision, entry.category].some((v) =>
              v?.toLowerCase().includes(delayed),
            ),
        )
        .sort((a, b) => {
          if (sort === "name") return a.name.localeCompare(b.name);
          if (sort === "logical") return (b.logical ?? -1) - (a.logical ?? -1);
          return (
            (b.exclusive ? b.exclusive.allocated + b.shared.allocated : -1) -
            (a.exclusive ? a.exclusive.allocated + a.shared.allocated : -1)
          );
        }),
    [entries, delayed, ecosystem, format, sort],
  );
  const start = page * pageSize;
  if (!rows.length) return null;
  return (
    <>
      <Overview rows={rows} />
      {rows.map(({ location, models, warning }) =>
        warning || models?.warnings.length ? (
          <div className="notice" role="status" key={location.id}>
            <b>{location.tool} · Partial observation</b>
            {warning && <p>{warning}</p>}
            {models?.warnings.map((msg) => (
              <p key={msg}>{msg}</p>
            ))}
          </div>
        ) : null,
      )}
      {!entries.length ? (
        <div className="panel empty">
          No identifiable model records in this scan.
        </div>
      ) : (
        <>
          <div className="flex flex-wrap gap-3">
            <div className="input flex-1">
              <Search />
              <input
                value={query}
                placeholder="Search models and revisions"
                onChange={(e) => {
                  setQuery(e.target.value);
                  setPage(0);
                }}
              />
            </div>
            <select
              aria-label="Model ecosystem"
              value={ecosystem}
              onChange={(e) => {
                useWorkspace.setState({ ecosystem: e.target.value });
                setPage(0);
              }}
            >
              <option value="">All ecosystems</option>
              {[...new Set(entries.map((entry) => entry.ecosystem))].map(
                (name) => (
                  <option key={name}>{name}</option>
                ),
              )}
            </select>
            <select
              aria-label="Model format"
              value={format}
              onChange={(e) => {
                setFormat(e.target.value);
                setPage(0);
              }}
            >
              <option value="">All formats</option>
              {[...new Set(entries.map((entry) => entry.format))]
                .sort()
                .map((name) => (
                  <option key={name}>{name}</option>
                ))}
            </select>
            <select
              aria-label="Sort models"
              value={sort}
              onChange={(e) => {
                setSort(e.target.value);
                setPage(0);
              }}
            >
              <option value="allocated">Allocated size</option>
              <option value="logical">Logical size</option>
              <option value="name">Name</option>
            </select>
          </div>
          <div className="panel p-2">
            {!filtered.length && (
              <div className="empty">No matching models</div>
            )}
            {filtered.slice(start, start + pageSize).map((entry) => (
              <button
                className="row text-left"
                key={entry.path + entry.category}
                onClick={() => select(entry)}
              >
                <span className="flex-1 min-w-0">
                  <b className="block truncate">{entry.name}</b>
                  <small>
                    {entry.ecosystem} · {entry.category}
                    {entry.revision && " · " + entry.revision}
                  </small>
                </span>
                <span className="badge">{entry.format}</span>
                {entry.shared.apparent > 0 && (
                  <span className="badge">Shared</span>
                )}
                {entry.partial && <span className="badge High">Partial</span>}
                <span className="text-right">
                  <b>
                    {!entry.exclusive
                      ? "Unknown"
                      : bytes(
                          entry.exclusive.allocated + entry.shared.allocated,
                          units,
                        )}
                  </b>
                  <small>
                    {entry.logical == null
                      ? "Unknown"
                      : bytes(entry.logical, units)}{" "}
                    logical
                  </small>
                </span>
                <ChevronRight />
              </button>
            ))}
            {filtered.length > pageSize && (
              <div className="flex items-center justify-between px-3 py-2">
                <small>
                  {start + 1}–{Math.min(start + pageSize, filtered.length)} of{" "}
                  {filtered.length}
                </small>
                <div className="flex gap-2">
                  <Button
                    disabled={page === 0}
                    onClick={() => setPage(page - 1)}
                  >
                    Previous
                  </Button>
                  <Button
                    disabled={start + pageSize >= filtered.length}
                    onClick={() => setPage(page + 1)}
                  >
                    Next
                  </Button>
                </div>
              </div>
            )}
          </div>
        </>
      )}
      {item && <Details item={item} close={() => select(null)} />}
    </>
  );
}
