import { create } from "zustand";
import { QueryClient } from "@tanstack/react-query";
import { api } from "./api";
import {
  blocked,
  initialConfig,
  type Config,
  type ScanUpdate,
  type Summary,
  type Project,
  type Candidate,
} from "./model";

export type Page =
  | "Dashboard"
  | "Storage Explorer"
  | "Projects"
  | "Dependencies"
  | "Build Artifacts"
  | "Tool Caches"
  | "Developer Environments"
  | "AI Models"
  | "Containers"
  | "Cleanup Queue"
  | "Cleanup History"
  | "Scan History"
  | "Settings";
export const client = new QueryClient({
  defaultOptions: { queries: { staleTime: Infinity, retry: false } },
});
function index(report: Summary | null) {
  const projects = new Map<number, Project>();
  const candidates = new Map<number, Candidate>();
  const byProject = new Map<number, Candidate[]>();
  for (const project of report?.projects ?? [])
    projects.set(project.id, project);
  for (const item of report?.candidates ?? []) {
    candidates.set(item.id, item);
    const group = byProject.get(item.project);
    if (group) group.push(item);
    else byProject.set(item.project, [item]);
  }
  return { projects, candidates, byProject };
}
function reportState(report: Summary | null) {
  return {
    report,
    index: index(report),
    selected: new Set<number>(),
    folder: null,
    project: null,
    query: "",
    ecosystem: "",
  };
}
function terminal(update: ScanUpdate) {
  return ["cancelled", "failed", "completed"].includes(update.phase);
}
async function refreshHistory() {
  const history = await api.history();
  const ids = new Set(history.map((h) => h.id));
  client.setQueryData(["history"], history);
  client.removeQueries({
    predicate: ({ queryKey }) =>
      ["children", "trail", "search"].includes(String(queryKey[0])) &&
      typeof queryKey[1] === "number" &&
      !ids.has(queryKey[1]),
  });
  return ids;
}
interface Workspace {
  page: Page;
  config: Config;
  report: Summary | null;
  index: ReturnType<typeof index>;
  selected: Set<number>;
  project: number | null;
  folder: number | null;
  search: boolean;
  query: string;
  ecosystem: string;
  sort: string;
  busy: boolean;
  session: ScanUpdate | null;
  message: string;
  error: string;
  navigate: (
    page: Page,
    folder?: number | null,
    project?: number | null,
    ecosystem?: string,
  ) => void;
  load: () => Promise<void>;
  update: (action: () => Promise<Config>) => Promise<void>;
  scan: () => Promise<void>;
  receive: (update: ScanUpdate) => Promise<void>;
  select: (id: number) => void;
  show: (report: Summary) => void;
}
export const useWorkspace = create<Workspace>((set, get) => ({
  page: "Dashboard",
  config: initialConfig,
  ...reportState(null),
  search: false,
  busy: false,
  session: null,
  message: "",
  error: "",
  sort: "size",
  navigate: (page, folder = null, project = null, ecosystem = "") =>
    set({ page, folder, project, ecosystem, query: "", search: false }),
  load: async () => {
    try {
      const [config, report, status] = await Promise.all([
        api.config(),
        api.snapshot(null),
        api.status(),
      ]);
      set({ config, ...reportState(report) });
      if (status && !terminal(status)) set({ busy: true, session: status });
    } catch (error) {
      set({ error: String(error) });
    }
  },
  update: async (action) => {
    const previous = get().report;
    const before = get().config;
    let changed = false;
    try {
      let conflict = false;
      const config = await action().catch((error) => {
        if (!String(error).includes("Settings changed elsewhere")) throw error;
        conflict = true;
        return api.config();
      });
      if (config.generation < get().config.generation) return;
      changed = true;
      set({
        config,
        error: conflict
          ? "Settings changed elsewhere. The latest settings are loaded. Review them before retrying."
          : "",
      });
      if (!previous) return;
      const changedPolicy =
        conflict ||
        before.settings.depth !== config.settings.depth ||
        JSON.stringify(before.grants) !== JSON.stringify(config.grants) ||
        JSON.stringify(before.environments) !==
          JSON.stringify(config.environments) ||
        before.reapproval.join("\0") !== config.reapproval.join("\0") ||
        before.roots.join("\0") !== config.roots.join("\0") ||
        before.protected.join("\0") !== config.protected.join("\0") ||
        before.excluded.join("\0") !== config.excluded.join("\0") ||
        before.settings.exclusions.join("\0") !==
          config.settings.exclusions.join("\0");
      if (
        !changedPolicy &&
        before.settings.retention === config.settings.retention
      )
        return;
      const ids = await refreshHistory();
      const report = await api.snapshot(
        ids.has(previous.id) ? previous.id : null,
      );
      if (get().report !== previous || get().config !== config) return;
      if (!report || report.id !== previous.id) {
        set({
          ...reportState(report),
          message: "History changed. Showing the latest available scan.",
        });
      } else {
        const next = index(report);
        const selected = new Set(
          [...get().selected].filter((id) => {
            const item = next.candidates.get(id);
            return item && !blocked(item);
          }),
        );
        set({ report, index: next, selected });
      }
    } catch (error) {
      if (changed && previous && get().report === previous) {
        // The old report may have been pruned. Never keep an unverified selection.
        set(reportState(null));
        client.clear();
      }
      set({ error: String(error) });
    }
  },
  scan: async () => {
    if (get().busy) return;
    set({ busy: true, session: null, error: "", message: "" });
    try {
      if (!get().config.roots.length) {
        const config = await api.choose(get().config.generation);
        set({ config });
        if (!config.roots.length) {
          set({ busy: false });
          return;
        }
      }
      const started = await api.scan();
      set({ session: started });
      const status = await api.status();
      if (status) await get().receive(status);
    } catch (error) {
      if (
        String(error).includes("approval required") ||
        String(error).includes("Settings changed elsewhere")
      ) {
        await get().update(api.config);
        if (get().config.reapproval.length) get().navigate("Settings");
      }
      set({ busy: !!get().session, error: String(error) });
    }
  },
  receive: async (update) => {
    const current = get().session;
    if (
      !current ||
      current.session !== update.session ||
      update.sequence <= current.sequence ||
      terminal(current)
    )
      return;
    set({ session: update });
    if (!terminal(update)) return;
    try {
      if (update.phase === "completed") {
        const report = await api.snapshot(update.snapshot);
        if (!report) throw Error("Scan results are no longer available");
        const page = get().page;
        get().show(report);
        if (page === "Developer Environments" || page === "AI Models")
          set({ page });
        await refreshHistory();
      } else if (update.phase === "cancelled")
        set({
          message: get().report
            ? "Scan cancelled. Previous results are still available."
            : "Scan cancelled.",
        });
      else {
        if (update.error?.includes("approval required")) {
          await get().update(api.config);
          get().navigate("Settings");
        }
        set({ error: update.error ?? "Scan failed" });
      }
    } catch (error) {
      set({ error: String(error) });
    } finally {
      set({ busy: false, session: null });
    }
  },
  show: (report) =>
    set({ ...reportState(report), page: "Dashboard", search: false }),
  select: (id) =>
    set((state) => {
      const item = state.index.candidates.get(id);
      if (!item || blocked(item)) return state;
      const selected = new Set(state.selected);
      if (selected.has(id)) selected.delete(id);
      else selected.add(id);
      return { selected };
    }),
}));
