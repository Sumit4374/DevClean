export type EngineEndpoint =
  "docker" | "dockerRootless" | "podman" | "podmanRootless";
export interface EngineSocket {
  endpoint: EngineEndpoint;
  path: string;
  availability: "present" | "missing" | "inaccessible" | "invalid";
}
export interface InventoryStatus {
  endpoint: EngineEndpoint;
  update: ScanUpdate;
}
export interface EngineResource {
  id: string;
  name: string;
  size: number | null;
  created: number | null;
  sharedSize: number | null;
  uniqueSize: number | null;
  references: number | null;
  tags: string[] | null;
  image: string | null;
  state: string | null;
  volumes: string[] | null;
  containers: string[] | null;
  driver: string | null;
  lastUsed: number | null;
  reclaimable: number | null;
  classes: string[];
  evidence: string[];
}
export interface EngineSection {
  items: EngineResource[] | null;
  total: number | null;
  reclaimable: number | null;
}
export interface EngineInventory {
  version: string;
  refreshed: number;
  images: EngineSection;
  containers: EngineSection;
  volumes: EngineSection;
  buildCache: EngineSection;
  warnings: string[];
}
export interface Settings {
  theme: "dark" | "light" | "system";
  units: "binary" | "decimal";
  depth: number;
  concurrency: number;
  retention: number;
  exclusions: string[];
}
export interface Config {
  fixture?: boolean;
  generation: number;
  reapproval: string[];
  grants?: Record<string, { generation: number }>;
  environments?: Record<
    string,
    {
      location: EnvironmentLocation;
      addedRoot: boolean;
      grant: { generation: number };
    }
  >;
  settings: Settings;
  roots: string[];
  protected: string[];
  excluded: string[];
}
export interface Size {
  allocated: number;
  apparent: number;
}
export interface EnvironmentLocation {
  id: string;
  path: string;
  ecosystem: string;
  tool: string;
  category:
    | "Cache"
    | "Store"
    | "Environment"
    | "Toolchain"
    | "Browser"
    | "Sdk"
    | "Emulator"
    | "Distribution"
    | "Model";
  risk: Candidate["risk"];
  confidence: string;
  evidence: string;
  purpose: string;
  guidance: string;
  limitation: string;
  shared: boolean;
  blocked: string | null;
}
export interface Discovery {
  locations: EnvironmentLocation[];
  warnings: string[];
}
export interface ModelItem {
  name: string;
  path: string;
  category: string;
  format: string;
  revision: string | null;
  confidence: string;
  modified: number;
  logical: number | null;
  exclusive: Size | null;
  shared: Size;
  partial: boolean;
}
export interface ModelLibrary {
  exclusive: Size;
  shared: Size;
  unattributed: Size;
  items: ModelItem[];
  partial: boolean;
  warnings: string[];
}
export interface Inventory {
  location: EnvironmentLocation;
  models?: ModelLibrary;
  associatedProject?: string;
  nodeId: number | null;
  size: Size | null;
  evidence: Candidate["evidence"];
  risk: Candidate["risk"];
  warning: string | null;
  grant: { generation: number };
}
export type Category = "Dependencies" | "Build" | "Environment" | "Cache";
export interface Entry {
  id: number;
  parent: number | null;
  name: string;
  path: string;
  size: Size;
  direct: Size;
  modified: number;
  project: number | null;
  category: Category | null;
  directory: boolean;
  children: number;
  partial: boolean;
}
export interface ArtifactStorage {
  detected: Size;
  low: Size;
  review: Size;
  high: Size;
  protected: Size;
}
export interface Project {
  ecosystems: string[];
  artifacts?: ArtifactStorage;
  id: number;
  name: string;
  path: string;
  ecosystem: string;
  git: boolean;
  modified: number;
  size: Size;
  own: Size;
  reclaimable: Size;
  dependencies: Size;
  build: Size;
  protected: boolean;
  partial: boolean;
}
export interface Candidate {
  planIssue?: string | null;
  planReason?: string | null;
  planEligible?: Size;
  estimate: Size;
  evidence: {
    symlinks: number;
    hardLinks: number;
    shared: Size;
    sensitive: boolean;
    modelData?: boolean;
    incomplete: boolean;
    excluded: boolean;
    special: boolean;
  };
  protection: string[];
  id: number;
  path: string;
  project: number;
  ecosystem: string;
  category: Category;
  size: Size;
  rule: string;
  risk: "Low" | "Review" | "High" | "Protected";
  confidence: string;
  reason: string;
  restore: string;
  recovery: boolean;
}
export type PlanStatus =
  | "ready"
  | "rejected"
  | "cancelled"
  | "expired"
  | "invalidated"
  | "unverifiable";
export interface PlanProgress {
  planId: string;
  scanId: number;
  completed: number;
  total: number;
}
export interface PlanItem {
  observedAt: number;
  candidateId: number;
  path: string | null;
  risk: Candidate["risk"] | null;
  confidence: string | null;
  restore: string | null;
  warnings: string[];
  estimate: { observed: Size; recoverable: Size };
  result:
    | {
        status: "validated";
        evidence?: { project: { path: string; rule: string } };
      }
    | { status: "rejected"; failure: string; reason: string };
}
export interface PlanView {
  status: PlanStatus;
  reason?: string | null;
  plan: {
    id: string;
    scanId: number;
    createdAt: number;
    expiresAt: number;
    policyRevision: number;
    candidateIds: number[];
    items: PlanItem[];
    estimate: PlanItem["estimate"];
    warnings: string[];
  };
}
export type CleanupOperationStatus =
  | "created"
  | "awaitingConfirmation"
  | "validating"
  | "executing"
  | "cancelling"
  | "completed"
  | "partiallyCompleted"
  | "cancelled"
  | "failed"
  | "requiresReview";
export type ItemExecutionStatus =
  | "pending"
  | "rejected"
  | "validating"
  | "intentRecorded"
  | "moved"
  | "restored"
  | "cancelled"
  | "failed"
  | "uncertain";
export interface OperationFailure {
  kind: string;
  detail?: string;
}
export interface RecoveryRecord {
  path: string;
  verifiedAt: number;
  restoredAt: number | null;
}
export interface CleanupOperationItem {
  candidateId: number;
  project: string | null;
  path: string | null;
  destination: string | null;
  risk: Candidate["risk"] | null;
  observedAt: number;
  estimate: PlanItem["estimate"];
  status: ItemExecutionStatus;
  failure: OperationFailure | null;
  warnings: string[];
  recovery: RecoveryRecord | null;
}
export interface RestoreOperation {
  id: string;
  operationId: string;
  candidateId: number;
  originalPath: string;
  recoveryPath: string;
  policyRevision: number;
  createdAt: number;
  completedAt: number | null;
  status: ItemExecutionStatus;
  failure: OperationFailure | null;
}
export interface CleanupOperation {
  id: string;
  planId: string;
  scanId: number;
  candidateIds: number[];
  policyRevision: number;
  createdAt: number;
  completedAt: number | null;
  status: CleanupOperationStatus;
  storage: {
    observed: Size;
    estimatedRecoverable: Size;
    moved: Size;
    retained: Size;
    restored?: Size;
    freeBefore: number | null;
    freeAfter: number | null;
  };
  warnings: string[];
  items: CleanupOperationItem[];
  restores?: RestoreOperation[];
}
export interface Selection {
  scanId: number;
  candidateIds: number[];
}
export interface Comparison {
  previousScan: number;
  currentScan: number;
  previous: Size;
  current: Size | null;
  reduction: Size | null;
  items: {
    path: string;
    previous: Size;
    current: Size | null;
    status: "missing" | "changed" | "unchanged" | "uncertain";
  }[];
  volumes: { root: string; previous: number; current: number }[];
}
export interface Summary {
  environments?: Inventory[];
  planEligible?: Size;
  artifacts: ArtifactStorage;
  id: number;
  finished: number;
  roots: string[];
  size: Size;
  reclaimable: Size;
  files: number;
  directories: number;
  skipped: number;
  limited: number;
  links: number;
  duplicates: number;
  projects: Project[];
  candidates: Candidate[];
  largest: Entry[];
  warnings: string[];
}
export interface History {
  id: number;
  finished: number;
  roots: string[];
  size: Size;
  reclaimable: Size;
  projects: number;
}
export interface Progress {
  files: number;
  directories: number;
  allocated: number;
  path: string;
}
export const initialConfig: Config = {
  generation: 0,
  reapproval: [],
  settings: {
    theme: "dark",
    units: "binary",
    depth: 64,
    concurrency: 4,
    retention: 20,
    exclusions: [],
  },
  roots: [],
  excluded: [],
  protected: [],
};
export function bytes(value: number, units: Settings["units"] = "binary") {
  const factor = units === "binary" ? 1024 : 1000;
  const suffix =
    units === "binary"
      ? ["B", "KiB", "MiB", "GiB", "TiB", "PiB"]
      : ["B", "KB", "MB", "GB", "TB", "PB"];
  const index =
    value > 0
      ? Math.min(
          Math.floor(Math.log(value) / Math.log(factor)),
          suffix.length - 1,
        )
      : 0;
  return (
    (value / factor ** index).toLocaleString(undefined, {
      maximumFractionDigits: index ? 2 : 0,
    }) +
    " " +
    suffix[index]
  );
}
export function date(time: number) {
  return new Date(time * 1000).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}
export function total(
  items: Candidate[],
  measure: (item: Candidate) => Size = (item) => item.size,
) {
  return items.reduce(
    (acc, item) => {
      const size = measure(item);
      return {
        allocated: acc.allocated + size.allocated,
        apparent: acc.apparent + size.apparent,
      };
    },
    { allocated: 0, apparent: 0 },
  );
}
export function eligibleTotal(items: Candidate[]) {
  return total(items, (item) => item.planEligible ?? item.estimate);
}
export function blocked(item: Candidate) {
  return item.risk === "Protected";
}
export interface ScanUpdate {
  session: string;
  sequence: number;
  phase:
    | "running"
    | "pausing"
    | "paused"
    | "cancelling"
    | "saving"
    | "cancelled"
    | "completed"
    | "failed";
  progress: Progress | null;
  snapshot: number | null;
  error: string | null;
}
export interface PageRequest {
  offset?: number;
  query?: string;
  category?: string;
  sort?: "size" | "name";
}
export interface DirectoryPage {
  items: Entry[];
  count: number;
  allocated: number;
  next: number | null;
}
