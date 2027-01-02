import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Config,
  EngineEndpoint,
  EngineSocket,
  EngineInventory,
  InventoryStatus,
  Discovery,
  Settings,
  Summary,
  History,
  Entry,
  ScanUpdate,
  DirectoryPage,
  PageRequest,
  PlanProgress,
  PlanStatus,
  PlanView,
  CleanupOperation,
  Comparison,
  Selection,
} from "./model";

function call<T>(name: string, args?: Record<string, unknown>) {
  if (!isTauri())
    return Promise.reject(
      "Open DevClean in the desktop app to access your folders.",
    );
  return invoke<T>(name, args);
}
export const api = {
  config: () => call<Config>("configuration"),
  settings: (
    generation: number,
    value:
      | { kind: "theme"; theme: Settings["theme"] }
      | { kind: "units"; units: Settings["units"] }
      | ({ kind: "scan" } & Pick<
          Settings,
          "depth" | "concurrency" | "retention" | "exclusions"
        >),
  ) => call<Config>("settings", { generation, value }),
  choose: (generation: number) =>
    call<Config>("choose_folders", { generation }),
  discoverEnvironments: () => call<Discovery>("discover_environments"),
  discoverModels: () => call<Discovery>("discover_models"),
  chooseModelDirectory: (generation: number, lmStudio: boolean) =>
    call<Config>("choose_model_directory", { generation, lmStudio }),
  containerEndpoints: () => call<EngineSocket[]>("container_endpoints"),
  startInventory: (endpoint: EngineEndpoint) =>
    call<ScanUpdate>("start_inventory", { endpoint }),
  inventoryStatus: () => call<InventoryStatus | null>("inventory_status"),
  cancelInventory: (session: string) =>
    call<ScanUpdate>("cancel_inventory", { session }),
  containerInventory: (endpoint: EngineEndpoint) =>
    call<EngineInventory | null>("container_inventory", { endpoint }),
  chooseEnvironment: (generation: number, id: string) =>
    call<Config>("choose_environment", { generation, id }),
  removeEnvironment: (generation: number, id: string) =>
    call<Config>("remove_environment", { generation, id }),
  remove: (generation: number, path: string) =>
    call<Config>("remove_folder", { generation, path }),
  policy: (
    generation: number,
    scan: number,
    id: number,
    policy: "protected" | "excluded",
    enabled: boolean,
  ) =>
    call<Config>("project_policy", { generation, scan, id, policy, enabled }),
  removePolicy: (generation: number, policy: string, path: string) =>
    call<Config>("remove_policy", { generation, policy, path }),
  scan: () => call<ScanUpdate>("start_scan"),
  status: () => call<ScanUpdate | null>("scan_status"),
  pause: (session: string, paused: boolean) =>
    call<ScanUpdate>("pause_scan", { session, paused }),
  cancel: (session: string) => call<ScanUpdate>("cancel_scan", { session }),
  snapshot: (scan: number | null) => call<Summary | null>("snapshot", { scan }),
  history: () => call<History[]>("history"),
  cleanupHistory: () => call<CleanupOperation[]>("cleanup_history"),
  fixtureOperation: (
    request:
      | { kind: "move"; planId: string }
      | { kind: "restore"; operationId: string; candidateId: number },
  ) => call<CleanupOperation>("fixture_operation", { request }),
  fixtureProgress: (update: (op: CleanupOperation) => void) =>
    listen<CleanupOperation>("fixture-progress", (e) => update(e.payload)),
  cancelFixture: (id: string) => call<void>("cancel_fixture_operation", { id }),
  reopenFixture: () => call<void>("reopen_fixture"),
  children: (scan: number, parent: number | null, request: PageRequest = {}) =>
    call<DirectoryPage>("children", { scan, parent, request }),
  ancestors: (scan: number, id: number) =>
    call<Entry[]>("ancestors", { scan, id }),
  search: (scan: number, query: string) =>
    call<Entry[]>("search_nodes", { scan, query }),
  open: (scan: number, id: number) => call<void>("open_folder", { scan, id }),
  openCandidate: (planId: string, candidateId: number) =>
    call<void>("open_candidate", { planId, candidateId }),
  compare: (request: Selection, currentScan: number) =>
    call<Comparison>("compare_cleanup", { request, currentScan }),
  createPlan: (scanId: number, candidateIds: number[]) =>
    call<PlanView>("create_cleanup_plan", {
      request: { scanId, candidateIds },
    }),
  getPlan: (id: string) => call<PlanView>("get_cleanup_plan", { id }),
  planStatus: (id: string) =>
    call<Pick<PlanView, "status" | "reason">>("cleanup_plan_status", { id }),
  cancelPlan: (id: string) => call<PlanStatus>("cancel_cleanup_plan", { id }),
  planProgress: (update: (value: PlanProgress) => void) =>
    listen<PlanProgress>("cleanup-plan-progress", (e) => update(e.payload)),
  progress: (onScanUpdate: (value: ScanUpdate) => void) =>
    listen<ScanUpdate>("scan-progress", (e) => onScanUpdate(e.payload)),
};
