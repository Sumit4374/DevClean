import { useQuery, useQueries } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  useEffect,
  useRef,
  useState,
  lazy,
  Suspense,
  useMemo,
  useCallback,
} from "react";
import {
  Folder,
  ChevronRight,
  File,
  Search,
  ChevronDown,
  Map as MapIcon,
  Home,
  Ellipsis,
} from "lucide-react";
import { api } from "./api";
import { useWorkspace, client } from "./state";
import { useDebounce } from "./use-debounce";
import { Button, Empty, FolderActions, Space } from "./ui";
import {
  blocked,
  type Entry,
  type PageRequest,
  type DirectoryPage,
} from "./model";
const Treemap = lazy(() => import("./treemap"));
function Directory({
  item,
  level,
  expanded,
  toggle,
}: {
  item: Entry;
  level: number;
  expanded: boolean;
  toggle: () => void;
}) {
  const navigate = useWorkspace((s) => s.navigate);
  const select = useWorkspace((s) => s.select);
  const selected = useWorkspace((s) => s.selected.has(item.id));
  const project = useWorkspace((s) =>
    item.project === null ? undefined : s.index.projects.get(item.project),
  );
  const candidate = useWorkspace((s) => s.index.candidates.get(item.id));
  const total = useWorkspace((s) => s.report!.size.allocated);
  const [menu, setMenu] = useState(false);
  const Icon = item.directory ? Folder : File;
  return (
    <>
      <div
        className="row"
        style={{ paddingLeft: Math.min(180, 12 + level * 16) }}
      >
        {item.children > 0 ? (
          <Button
            variant="icon"
            aria-expanded={expanded}
            aria-label={"Expand " + item.name}
            onClick={toggle}
          >
            {expanded ? <ChevronDown /> : <ChevronRight />}
          </Button>
        ) : (
          <span className="w-8 shrink-0" />
        )}
        <Icon />
        <button
          className="flex-1 min-w-0 truncate text-left"
          title={item.path}
          onContextMenu={(event) => {
            event.preventDefault();
            setMenu(true);
          }}
          onClick={() =>
            item.directory
              ? navigate("Storage Explorer", item.id)
              : setMenu(!menu)
          }
        >
          {item.name}
          {item.partial && " · Partial"}
        </button>
        {candidate && <span className="badge">{item.category}</span>}
        {project && (
          <Button
            size="sm"
            variant="ghost"
            onClick={() => navigate("Projects", null, project.id)}
          >
            {project.name}
          </Button>
        )}
        <div className="bar">
          <div
            style={{
              width: (100 * item.size.allocated) / Math.max(1, total) + "%",
            }}
          />
        </div>
        <Space size={item.size} />
        <Button
          aria-label={"Actions for " + item.name}
          variant="icon"
          onClick={() => setMenu(!menu)}
        >
          <Ellipsis />
        </Button>
      </div>
      {menu && (
        <div className="flex items-center gap-3 p-3">
          <span className="flex-1 wrap muted">{item.path}</span>
          {item.directory && <FolderActions id={item.id} path={item.path} />}
          {candidate && (
            <Button
              onClick={() => select(item.id)}
              disabled={blocked(candidate)}
            >
              {selected ? "Remove from queue" : "Add to queue"}
            </Button>
          )}
        </div>
      )}
    </>
  );
}
type Row =
  | { key: string; level: number; item: Entry }
  | { key: string; level: number; parent: number | null; offset: number };
function treeRows(
  pages: Map<number | null, DirectoryPage>,
  expanded: Set<number>,
  root: number | null,
) {
  const rows: Row[] = [];
  function append(parent: number | null, level: number) {
    const page = pages.get(parent);
    if (!page) return;
    for (const item of page.items) {
      rows.push({ key: String(item.id), level, item });
      if (expanded.has(item.id)) append(item.id, level + 1);
    }
    if (page.next !== null)
      rows.push({ key: "more-" + parent, level, parent, offset: page.next });
  }
  append(root, 0);
  return rows;
}
export function Explorer() {
  const report = useWorkspace((s) => s.report);
  const folder = useWorkspace((s) => s.folder);
  return report ? (
    <Tree key={report.id + ":" + folder} scan={report.id} folder={folder} />
  ) : (
    <Empty />
  );
}
function Tree({ scan, folder }: { scan: number; folder: number | null }) {
  const navigate = useWorkspace((s) => s.navigate);
  const [filter, setFilter] = useState("");
  const [search, setSearch] = useState("");
  const query = useDebounce(search.trim());
  const [sort, setSort] = useState<"size" | "name">("size");
  const [map, setMap] = useState(true);
  const [expanded, setExpanded] = useState(new Set<number>());
  const [loading, setLoading] = useState(new Set<number | null>());
  const scroll = useRef<HTMLDivElement>(null);
  const request = useCallback(
    (parent: number | null): PageRequest =>
      parent === folder ? { query, category: filter, sort } : { sort },
    [query, filter, sort, folder],
  );
  const key = useCallback(
    (parent: number | null) =>
      ["children", scan, parent, request(parent)] as const,
    [scan, request],
  );
  const parents = useMemo(() => [folder, ...expanded], [folder, expanded]);
  const results = useQueries({
    queries: parents.map((parent) => ({
      queryKey: key(parent),
      queryFn: () => api.children(scan, parent, request(parent)),
    })),
    combine: (items) => ({
      pages: items.map((r) => r.data),
      error: items.find((r) => r.error)?.error,
      pending: items[0].isPending,
    }),
  });
  const entries = results.pages[0];
  const rows = useMemo(() => {
    const pages = new Map<number | null, DirectoryPage>();
    parents.forEach((parent, i) => {
      const page = results.pages[i];
      if (page) pages.set(parent, page);
    });
    return treeRows(pages, expanded, folder);
  }, [parents, results.pages, expanded, folder]);
  const trail = useQuery({
    queryKey: ["trail", scan, folder],
    queryFn: () => api.ancestors(scan, folder!),
    enabled: folder !== null,
  });
  const list = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroll.current,
    estimateSize: () => 50,
    overscan: 6,
    getItemKey: (i) => rows[i].key,
  });
  useEffect(() => {
    scroll.current?.scrollTo(0, 0);
  }, [query, sort, filter]);
  const go = useCallback(
    (id: number | null) => navigate("Storage Explorer", id),
    [navigate],
  );
  function toggle(id: number) {
    setExpanded((old) => {
      const next = new Set(old);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }
  async function more(parent: number | null, offset: number) {
    setLoading((old) => new Set(old).add(parent));
    try {
      const page = await api.children(scan, parent, {
        ...request(parent),
        offset,
      });
      client.setQueryData<DirectoryPage>(key(parent), (old) =>
        old && old.next === offset
          ? { ...page, items: [...old.items, ...page.items] }
          : old,
      );
    } catch (error) {
      useWorkspace.setState({ error: String(error) });
    } finally {
      setLoading((old) => {
        const next = new Set(old);
        next.delete(parent);
        return next;
      });
    }
  }
  const current = trail.data?.at(-1);
  return (
    <>
      <div className="flex items-center gap-2 overflow-auto">
        <Button variant="ghost" onClick={() => go(null)}>
          <Home />
          Roots
        </Button>
        {trail.data?.map((n) => (
          <div key={n.id} className="flex items-center">
            <ChevronRight size={14} />
            <Button variant="ghost" onClick={() => go(n.id)}>
              {n.name}
            </Button>
          </div>
        ))}
        <Button
          className="ml-auto"
          variant="outline"
          onClick={() => setMap(!map)}
        >
          <MapIcon />
          {map ? "Hide" : "Show"} treemap
        </Button>
      </div>
      {current && (
        <div className="flex items-center gap-3">
          <span className="muted flex-1 wrap">{current.path}</span>
          <Space size={current.size} />
          <FolderActions id={current.id} path={current.path} />
        </div>
      )}
      {(results.error || trail.error) && (
        <p role="alert">{String(results.error || trail.error)}</p>
      )}
      {map && entries && entries.allocated > 0 && (
        <Suspense fallback={<p>Loading map…</p>}>
          <Treemap
            items={entries.items}
            allocated={entries.allocated}
            open={go}
          />
        </Suspense>
      )}
      <div className="flex gap-3">
        <div className="input flex-1">
          <Search />
          <input
            maxLength={64}
            placeholder="Filter this folder"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
        <select
          aria-label="Category"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        >
          <option value="">All categories</option>
          {[
            "Files",
            "Folders",
            "Dependencies",
            "Build",
            "Environment",
            "Cache",
          ].map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
        <select
          aria-label="Sort"
          value={sort}
          onChange={(e) => setSort(e.target.value as "name" | "size")}
        >
          <option value="size">Largest first</option>
          <option value="name">Name</option>
        </select>
      </div>
      <div className="panel list" ref={scroll}>
        {current && (
          <div className="px-4 py-3 muted">
            Direct storage, including small files{" "}
            <Space size={current.direct} />
          </div>
        )}
        {rows.length === 0 && !results.error && !trail.error && (
          <div className="empty muted">
            {results.pending
              ? "Loading…"
              : "No matching folders or large files"}
          </div>
        )}
        <div style={{ height: list.getTotalSize() }} className="relative">
          {list.getVirtualItems().map((row) => {
            const entry = rows[row.index];
            return (
              <div
                className="absolute w-full"
                ref={list.measureElement}
                data-index={row.index}
                key={row.key}
                style={{ top: row.start }}
              >
                {"item" in entry ? (
                  <Directory
                    item={entry.item}
                    level={entry.level}
                    expanded={expanded.has(entry.item.id)}
                    toggle={() => toggle(entry.item.id)}
                  />
                ) : (
                  <Button
                    className="ml-4"
                    disabled={loading.has(entry.parent)}
                    onClick={() => more(entry.parent, entry.offset)}
                  >
                    Load more
                  </Button>
                )}
              </div>
            );
          })}
        </div>
      </div>
    </>
  );
}
