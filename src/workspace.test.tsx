import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, fireEvent } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { App } from "./app";
import { api } from "./api";
import {
  initialConfig,
  bytes,
  type Summary,
  type EnvironmentLocation,
  type EngineInventory,
  type EngineResource,
  type PlanView,
  type CleanupOperation,
} from "./model";
import { OperationCard } from "./operations";
import { PlanPreview } from "./cleanup";
import { Guidance, ProjectGuidance } from "./guidance";
import { client, useWorkspace } from "./state";

const zero = { allocated: 0, apparent: 0 };
const size = { allocated: 2048, apparent: 1234 };
const summary: Summary = {
  id: 1,
  finished: 0,
  roots: ["/tmp/sample"],
  size,
  reclaimable: size,
  artifacts: {
    detected: size,
    low: zero,
    review: size,
    high: zero,
    protected: zero,
  },
  files: 2,
  directories: 2,
  skipped: 0,
  limited: 0,
  links: 0,
  duplicates: 0,
  projects: [],
  largest: [],
  warnings: [],
  candidates: [
    {
      id: 1,
      project: 0,
      path: "/tmp/sample/node_modules",
      ecosystem: "Node.js",
      category: "Dependencies",
      size,
      rule: "node.dependencies",
      risk: "Review",
      confidence: "High",
      reason: "Installed packages",
      restore: "npm ci",
      recovery: false,
      estimate: size,
      protection: [],
      evidence: {
        symlinks: 0,
        hardLinks: 0,
        shared: zero,
        sensitive: false,
        incomplete: false,
        excluded: false,
        special: false,
      },
    },
  ],
};
function preview(reject = false): PlanView {
  const candidate = summary.candidates[0];
  const estimate = { observed: size, recoverable: reject ? zero : size };
  return {
    status: reject ? "rejected" : "ready",
    plan: {
      id: "plan-1-1",
      scanId: 1,
      candidateIds: [1],
      policyRevision: 1,
      createdAt: 1,
      expiresAt: 301,
      estimate,
      warnings: [],
      items: [
        {
          candidateId: 1,
          observedAt: 1,
          path: candidate.path,
          risk: reject ? "High" : candidate.risk,
          confidence: candidate.confidence,
          restore: candidate.restore,
          warnings: [],
          estimate,
          result: reject
            ? {
                status: "rejected",
                failure: "highRisk",
                reason: "Manual review required",
              }
            : { status: "validated" },
        },
      ],
    },
  };
}
beforeEach(() => {
  vi.stubGlobal("matchMedia", () => ({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  }));
  vi.spyOn(api, "config").mockResolvedValue(initialConfig);
  vi.spyOn(api, "snapshot").mockResolvedValue(null);
  vi.spyOn(api, "progress").mockResolvedValue(() => {});
  vi.spyOn(api, "planProgress").mockResolvedValue(() => {});
  vi.spyOn(api, "createPlan").mockResolvedValue(preview());
  vi.spyOn(api, "planStatus").mockResolvedValue({ status: "ready" });
  vi.spyOn(api, "cancelPlan").mockResolvedValue("cancelled");
  vi.spyOn(api, "status").mockResolvedValue(null);
  vi.spyOn(api, "history").mockResolvedValue([{ ...summary, projects: 0 }]);
  vi.spyOn(api, "cleanupHistory").mockResolvedValue([]);
  vi.spyOn(api, "scan").mockImplementation(async () => {
    vi.mocked(api.snapshot).mockResolvedValue(summary);
    const start = {
      session: "scan-1",
      sequence: 0,
      phase: "running" as const,
      progress: null,
      snapshot: null,
      error: null,
    };
    vi.mocked(api.status).mockResolvedValue({
      ...start,
      sequence: 1,
      phase: "completed",
      snapshot: 1,
    });
    return start;
  });
  vi.spyOn(api, "children").mockResolvedValue({
    items: [],
    count: 0,
    allocated: 0,
    next: null,
  });
  render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  );
});
afterEach(() => {
  cleanup();
  client.clear();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  useWorkspace.setState(useWorkspace.getInitialState());
});
it("requires explicit model discovery and native approval before measuring a custom library", async () => {
  const discover = vi
    .spyOn(api, "discoverModels")
    .mockRejectedValueOnce("Discovery failed")
    .mockResolvedValue({ locations: [], warnings: [] });
  const choose = vi
    .spyOn(api, "chooseModelDirectory")
    .mockResolvedValue(initialConfig);
  fireEvent.click(await screen.findByRole("button", { name: "AI Models" }));
  expect(discover).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Discover libraries"));
  await screen.findByText("Discovery failed");
  fireEvent.click(screen.getByText("Discover libraries"));
  await screen.findByText("No model libraries found");
  fireEvent.change(screen.getByLabelText("Custom library type"), {
    target: { value: "lm" },
  });
  fireEvent.click(screen.getByText("Choose model folder"));
  expect(choose).toHaveBeenCalledWith(0, true);
  expect(api.scan).not.toHaveBeenCalled();
});

it("shows model observations independently of developer caches and pages large inventories", async () => {
  const location: EnvironmentLocation = {
    id: "model",
    path: "/tmp/sample",
    ecosystem: "Hugging Face",
    tool: "Hugging Face Hub",
    category: "Model",
    risk: "High",
    confidence: "High",
    evidence: "Hub",
    purpose: "Revisions",
    guidance: "Keep weights",
    limitation: "Local changes",
    blocked: null,
    shared: true,
  };
  const items = Array.from({ length: 65 }, (_, index) => ({
    name: "demo-" + index,
    path: "/tmp/sample/" + index,
    category: "Model revision",
    revision: "v" + index,
    format: index === 0 ? "Unknown" : "GGUF",
    confidence: "Medium",
    modified: 1700000000,
    logical: index === 0 ? null : size.apparent,
    exclusive: index === 0 ? null : zero,
    shared: size,
    partial: index === 0,
  }));
  const report = {
    ...summary,
    candidates: [],
    environments: [
      {
        location,
        size,
        grant: { generation: 1 },
        nodeId: 0,
        risk: "High" as const,
        warning: null,
        evidence: summary.candidates[0].evidence,
        models: {
          exclusive: zero,
          shared: size,
          unattributed: zero,
          items,
          partial: true,
          warnings: ["Missing blob"],
        },
      },
    ],
  };
  await screen.findByText("Welcome to DevClean");
  useWorkspace.getState().show(report);
  fireEvent.click(screen.getByRole("button", { name: "AI Models" }));
  await screen.findByText("Missing blob");
  expect(screen.getByText("2 KiB allocated · 1.21 KiB apparent")).toBeTruthy();
  expect(screen.queryByText("demo-64")).toBeNull();
  fireEvent.click(screen.getByText("Next"));
  expect(screen.getByText("demo-64")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Model format"), {
    target: { value: "Unknown" },
  });
  fireEvent.click(screen.getByText("demo-0"));
  expect(screen.getByText("Model details")).toBeTruthy();
  expect(
    screen.getByText(
      "Incomplete references or scan. Some measurements are unknown.",
    ),
  ).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  fireEvent.click(
    screen.getByRole("button", { name: "Developer Environments" }),
  );
  expect(screen.queryByText("Hugging Face Hub")).toBeNull();
});

it("checks local engine availability without connecting to missing or inaccessible sockets", async () => {
  vi.spyOn(api, "containerEndpoints").mockResolvedValue([
    { endpoint: "docker", path: "/run/docker.sock", availability: "missing" },
    {
      endpoint: "podmanRootless",
      path: "/run/user/1000/podman/podman.sock",
      availability: "inaccessible",
    },
  ]);
  vi.spyOn(api, "inventoryStatus").mockResolvedValue(null);
  vi.spyOn(api, "containerInventory").mockResolvedValue(null);
  const start = vi.spyOn(api, "startInventory");
  fireEvent.click(await screen.findByRole("button", { name: "Containers" }));
  await screen.findByText("Permission denied");
  fireEvent.click(screen.getByText("Podman · Rootless"));
  expect(screen.getByText("Refresh inventory")).toHaveProperty(
    "disabled",
    true,
  );
  expect(start).not.toHaveBeenCalled();
  expect(api.scan).not.toHaveBeenCalled();
});

it("refreshes a single engine and keeps shared storage separate from filesystem totals", async () => {
  const image: EngineResource = {
    id: "sha256:a",
    name: "sha256:a",
    size: 200,
    created: null,
    sharedSize: 100,
    uniqueSize: 100,
    references: 0,
    tags: ["example:latest"],
    image: null,
    state: null,
    volumes: null,
    containers: null,
    driver: null,
    lastUsed: null,
    reclaimable: null,
    classes: ["Unreferenced", "Shared"],
    evidence: ["No references", "Shared layers"],
  };
  const report: EngineInventory = {
    version: "5.1",
    refreshed: 1700000000,
    warnings: ["Missing mount names"],
    images: {
      total: 300,
      reclaimable: null,
      items: [
        image,
        {
          ...image,
          id: "b",
          name: "b",
          size: null,
          tags: [],
          classes: ["Unknown"],
        },
      ],
    },
    containers: { total: null, reclaimable: null, items: [] },
    volumes: {
      total: null,
      reclaimable: null,
      items: [
        {
          ...image,
          id: "backup",
          name: "backup",
          tags: null,
          classes: ["Persistent data"],
        },
      ],
    },
    buildCache: { total: null, reclaimable: null, items: null },
  };
  const update = {
    session: "inventory-1",
    phase: "running" as const,
    sequence: 0,
    error: null,
    snapshot: null,
    progress: null,
  };
  vi.spyOn(api, "containerEndpoints").mockResolvedValue([
    {
      endpoint: "podman",
      path: "/run/podman/podman.sock",
      availability: "present",
    },
  ]);
  const status = vi.spyOn(api, "inventoryStatus").mockResolvedValue(null);
  const inventory = vi.spyOn(api, "containerInventory").mockResolvedValue(null);
  const start = vi.spyOn(api, "startInventory").mockImplementation(async () => {
    status.mockResolvedValue({
      endpoint: "podman",
      update: { ...update, phase: "completed", sequence: 1 },
    });
    inventory.mockResolvedValue(report);
    return update;
  });
  fireEvent.click(await screen.findByRole("button", { name: "Containers" }));
  await screen.findByText("Refresh inventory to inspect this engine.");
  expect(start).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Refresh inventory"));
  await screen.findByText("example:latest");
  expect(start).toHaveBeenCalledWith("podman");
  expect(screen.getByText("300 B")).toBeTruthy();
  expect(screen.getByText("Partial inventory")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Resource classification"), {
    target: { value: "Shared" },
  });
  expect(screen.queryByText("Untagged")).toBeNull();
  fireEvent.click(screen.getByText("example:latest"));
  expect(screen.getByText("Unique size")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  fireEvent.click(screen.getByText("Volumes · 1"));
  expect(screen.getByText(/irreplaceable files/)).toBeTruthy();
  fireEvent.click(screen.getByText("Build Cache · —"));
  expect(
    screen.getByText("Build Cache inventory unavailable for this engine."),
  ).toBeTruthy();
  expect(useWorkspace.getState().report).toBeNull();
  expect(api.scan).not.toHaveBeenCalled();
});

it("probes developer locations only on request and supports empty results and retry", async () => {
  const discover = vi
    .spyOn(api, "discoverEnvironments")
    .mockRejectedValueOnce("Discovery unavailable")
    .mockResolvedValue({ locations: [], warnings: [] });
  fireEvent.click(
    await screen.findByRole("button", { name: "Developer Environments" }),
  );
  expect(discover).not.toHaveBeenCalled();
  const button = screen.getByRole("button", { name: "Discover locations" });
  fireEvent.click(button);
  await screen.findByText("Discovery unavailable");
  fireEvent.click(button);
  await screen.findByText("No developer locations found");
  expect(discover).toHaveBeenCalledTimes(2);
  expect(api.scan).not.toHaveBeenCalled();
});

it("requires folder approval and a separate scan before showing environment storage", async () => {
  const location: EnvironmentLocation = {
    id: "store-id",
    path: "/tmp/sample",
    tool: "pnpm",
    ecosystem: "Node.js",
    category: "Store",
    shared: true,
    risk: "Review",
    confidence: "High",
    purpose: "Dependencies",
    evidence: "Found files",
    guidance: "Verify dependencies",
    limitation: "Local packages",
    blocked: null,
  };
  const grant = { generation: 1 };
  vi.spyOn(api, "discoverEnvironments").mockResolvedValue({
    locations: [
      location,
      {
        ...location,
        id: "blocked",
        path: "/tmp/other",
        tool: "pip",
        ecosystem: "Python",
        category: "Cache",
        blocked: "Protected folder",
      },
    ],
    warnings: ["One location was skipped"],
  });
  const choose = vi.spyOn(api, "chooseEnvironment").mockResolvedValue({
    ...initialConfig,
    generation: 1,
    roots: [location.path],
    environments: { [location.path]: { location, addedRoot: true, grant } },
  });
  fireEvent.click(
    await screen.findByRole("button", { name: "Developer Environments" }),
  );
  fireEvent.click(screen.getByText("Discover locations"));
  await screen.findByText("Protected folder");
  expect(screen.getAllByText("Not scanned")).toHaveLength(2);
  expect(
    screen.getAllByRole("button", { name: "Choose folder" })[1],
  ).toHaveProperty("disabled", true);
  fireEvent.change(screen.getByLabelText("Environment ecosystem"), {
    target: { value: "Node.js" },
  });
  expect(screen.queryByText("pip")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Choose folder" }));
  await screen.findByText("Included in the next scan.");
  expect(choose).toHaveBeenCalledWith(0, location.id);
  expect(api.scan).not.toHaveBeenCalled();
  vi.mocked(api.scan).mockImplementationOnce(async () => {
    const start = {
      session: "environment-scan",
      sequence: 0,
      phase: "running" as const,
      progress: null,
      snapshot: null,
      error: null,
    };
    vi.mocked(api.status).mockResolvedValue({
      ...start,
      sequence: 1,
      phase: "completed",
      snapshot: 1,
    });
    vi.mocked(api.snapshot).mockResolvedValue({
      ...summary,
      candidates: [],
      environments: [
        {
          location,
          grant,
          size,
          nodeId: 0,
          risk: "Review",
          warning: null,
          evidence: summary.candidates[0].evidence,
        },
      ],
    });
    return start;
  });
  fireEvent.click(screen.getByText("Scan all approved roots"));
  await screen.findByText("Environment storage by ecosystem");
  expect(
    screen.getAllByText(bytes(size.apparent, "binary") + " apparent"),
  ).toHaveLength(2);
  expect(screen.getByText("Explore")).toBeTruthy();
});

it("refreshes protected selections after a configuration conflict without retrying the mutation", async () => {
  await screen.findByText("Welcome to DevClean");
  useWorkspace.getState().show(summary);
  useWorkspace.getState().select(1);
  vi.mocked(api.config).mockResolvedValue({
    ...initialConfig,
    generation: 2,
    roots: summary.roots,
    protected: summary.roots,
  });
  vi.mocked(api.snapshot).mockResolvedValue({
    ...summary,
    candidates: summary.candidates.map((c) => ({
      ...c,
      risk: "Protected",
      estimate: zero,
    })),
  });
  const save = vi
    .spyOn(api, "settings")
    .mockRejectedValue(
      "Settings changed elsewhere. Reload your settings before trying again.",
    );
  fireEvent.click(screen.getByRole("button", { name: "Change theme" }));
  await screen.findByText(/latest settings are loaded/);
  expect(save).toHaveBeenCalledWith(0, { kind: "theme", theme: "light" });
  expect(save).toHaveBeenCalledTimes(1);
  expect(useWorkspace.getState().config.generation).toBe(2);
  expect(useWorkspace.getState().selected.size).toBe(0);
});
it("shows stale folder approval and passes the current generation to the native picker", async () => {
  await screen.findByText("Welcome to DevClean");
  const config = {
    ...initialConfig,
    generation: 7,
    roots: summary.roots,
    reapproval: summary.roots,
  };
  useWorkspace.setState({ config, page: "Settings" });
  const choose = vi
    .spyOn(api, "choose")
    .mockResolvedValue({ ...config, generation: 8, reapproval: [] });
  await screen.findByText(/renew approval/);
  fireEvent.click(screen.getByText("Choose folders"));
  await screen.findByText("Scan folders", { selector: "h2" });
  expect(choose).toHaveBeenCalledWith(7);
  expect(screen.queryByText(/renew approval/)).toBeNull();
});
it("shows observation age and the backend reason for an unverifiable observation", async () => {
  const view = preview();
  view.plan.items[0].observedAt = Math.floor(Date.now() / 1000) - 5;
  vi.mocked(api.createPlan).mockResolvedValue(view);
  vi.mocked(api.planStatus).mockResolvedValue({
    status: "unverifiable",
    reason: "The scan did not cover the entire subtree.",
  });
  render(<PlanPreview scanId={1} candidateIds={[1]} onClose={() => {}} />);
  await screen.findByText(/Checked at .* · [56]s ago/);
  await screen.findByText(
    /did not cover the entire subtree/,
    {},
    { timeout: 2500 },
  );
  expect(screen.getByRole("dialog").textContent).not.toContain(
    "estimated reclaimable",
  );
});
it("limits recommendations to validated evidence and explains ecosystem risks", async () => {
  await screen.findByText("Welcome to DevClean");
  const item = summary.candidates[0];
  const cards = render(<Guidance item={item} validated />);
  expect(screen.getByText(/local patches/)).toBeTruthy();
  cards.rerender(
    <Guidance
      item={{ ...item, rule: "cargo.target", risk: "Protected" }}
      validated
    />,
  );
  expect(screen.getByText(/Keep this artifact/)).toBeTruthy();
  expect(screen.queryByText(/Cargo can rebuild/)).toBeNull();
  cards.rerender(
    <Guidance
      item={{ ...item, rule: "cargo.target", confidence: "Medium" }}
      validated
    />,
  );
  expect(screen.queryByText(/Cargo can rebuild/)).toBeNull();
  cards.rerender(
    <Guidance item={{ ...item, rule: "python.venv", risk: "High" }} />,
  );
  expect(screen.getByText(/installed environment/)).toBeTruthy();
  cards.rerender(
    <ProjectGuidance project={{ ecosystems: ["Go", "Gradle", "Flutter"] }} />,
  );
  expect(screen.getByText(/Go builds/)).toBeTruthy();
  expect(screen.getByText(/Android projects/)).toBeTruthy();
  expect(screen.getByText(/flutter pub get/)).toBeTruthy();
});

it("opens only by plan and candidate ID and copies the displayed path on explicit request", async () => {
  await screen.findByText("Welcome to DevClean");
  const open = vi.spyOn(api, "openCandidate").mockResolvedValue();
  const writeText = vi.fn().mockResolvedValue(undefined);
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  render(<PlanPreview scanId={1} candidateIds={[1]} onClose={() => {}} />);
  fireEvent.click(await screen.findByText("Open location"));
  expect(open).toHaveBeenCalledWith("plan-1-1", 1);
  expect(writeText).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Copy path"));
  await screen.findByText("Path copied.");
  expect(writeText).toHaveBeenCalledWith(summary.candidates[0].path);
  writeText.mockRejectedValueOnce("Access denied");
  fireEvent.click(screen.getByText("Copy path"));
  expect(
    ((await screen.findByLabelText("Candidate path")) as HTMLInputElement)
      .value,
  ).toBe(summary.candidates[0].path);
});

it("keeps a verification selection on cancellation and failure and compares only a completed rescan", async () => {
  await screen.findByText("Welcome to DevClean");
  useWorkspace.getState().show(summary);
  useWorkspace.setState({
    config: { ...initialConfig, roots: summary.roots },
    page: "Cleanup Queue",
  });
  useWorkspace.getState().select(1);
  const compare = vi.spyOn(api, "compare").mockResolvedValue({
    previousScan: 1,
    currentScan: 2,
    previous: size,
    current: zero,
    reduction: size,
    items: [
      {
        path: summary.candidates[0].path,
        previous: size,
        current: zero,
        status: "missing",
      },
    ],
    volumes: [{ root: summary.roots[0], previous: 4096, current: 3072 }],
  });
  const started = {
    session: "verify",
    sequence: 0,
    phase: "running" as const,
    snapshot: null,
    error: null,
    progress: null,
  };
  vi.mocked(api.scan).mockResolvedValue(started);
  for (const phase of ["cancelled", "failed"] as const) {
    vi.mocked(api.status).mockResolvedValue({
      ...started,
      phase,
      sequence: 1,
      error: phase === "failed" ? "Scan failed" : null,
    });
    fireEvent.click(await screen.findByText("Rescan and verify"));
    await screen.findByText(
      phase === "failed" ? "Scan failed" : /Scan cancelled/,
    );
    expect(compare).not.toHaveBeenCalled();
    expect(useWorkspace.getState().selected.has(1)).toBe(true);
    expect(useWorkspace.getState().verification).toBeNull();
  }
  vi.mocked(api.status).mockResolvedValue({
    ...started,
    phase: "completed",
    sequence: 1,
    snapshot: 2,
  });
  vi.mocked(api.snapshot).mockResolvedValue({
    ...summary,
    id: 2,
    candidates: [],
  });
  fireEvent.click(screen.getByText("Rescan and verify"));
  await screen.findByText(/Verification · Scan 1 to 2/);
  expect(compare).toHaveBeenCalledWith({ scanId: 1, candidateIds: [1] }, 2);
  expect(screen.getByText(/Observed storage reduction/).textContent).toContain(
    "2 KiB",
  );
  expect(screen.getByText(/−1 KiB/)).toBeTruthy();
});

it("opens without scanning and handles a cancelled folder picker", async () => {
  vi.spyOn(api, "choose").mockResolvedValue(initialConfig);
  await screen.findByText("Welcome to DevClean");
  expect(api.scan).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Scan"));
  await screen.findByText("Ready");
  expect(api.choose).toHaveBeenCalled();
  expect(api.scan).not.toHaveBeenCalled();
});
it("opens keyboard search and navigates to settings", async () => {
  fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  const input = await screen.findByPlaceholderText(
    "Search pages, projects and folders",
  );
  fireEvent.change(input, { target: { value: "settings" } });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(await screen.findByText("Scanning and history")).toBeTruthy();
});
it("previews a selection and removes it when protection changes", async () => {
  vi.spyOn(api, "choose").mockResolvedValue({
    ...initialConfig,
    roots: summary.roots,
  });
  fireEvent.click(screen.getByText("Scan"));
  await screen.findByText("2 files scanned");
  useWorkspace.getState().select(1);
  fireEvent.click(screen.getByText("Cleanup Queue"));
  fireEvent.click(await screen.findByText("Validate cleanup"));
  await screen.findByText("npm ci", { selector: "code" });
  expect(api.createPlan).toHaveBeenCalledWith(1, [1]);
  expect(screen.getByRole("dialog").textContent).toContain("Validated (1)");
  vi.mocked(api.snapshot).mockResolvedValue({
    ...summary,
    candidates: summary.candidates.map((c) => ({
      ...c,
      risk: "Protected",
      estimate: zero,
    })),
  });
  await useWorkspace
    .getState()
    .update(async () => ({ ...initialConfig, protected: summary.roots }));
  expect(useWorkspace.getState().selected.size).toBe(0);
});
it("formats storage units and zero without a fabricated value", () => {
  expect(bytes(0)).toBe("0 B");
  expect(bytes(1024)).toBe("1 KiB");
  expect(bytes(1000, "decimal")).toBe("1 KB");
});

it("evicts cached history and selects the latest snapshot when the active scan is pruned", async () => {
  await screen.findByText("Welcome to DevClean");
  const latest = { ...summary, id: 2 };
  const store = useWorkspace.getState();
  store.show(summary);
  store.select(1);
  for (const key of ["children", "trail", "search"])
    client.setQueryData([key, 1, 0], ["old"]);
  client.setQueryData(["children", 2, 0], ["retained"]);
  vi.mocked(api.history).mockResolvedValue([{ ...latest, projects: 0 }]);
  vi.mocked(api.snapshot).mockResolvedValue(latest);
  await store.update(async () => ({
    ...initialConfig,
    settings: { ...initialConfig.settings, retention: 1 },
  }));
  expect(useWorkspace.getState().report?.id).toBe(2);
  expect(useWorkspace.getState().selected.size).toBe(0);
  for (const key of ["children", "trail", "search"])
    expect(client.getQueryData([key, 1, 0])).toBeUndefined();
  expect(client.getQueryData(["children", 2, 0])).toEqual(["retained"]);
});
it("ignores stale sessions and out-of-order progress, and waits for acknowledged controls", async () => {
  await screen.findByText("Welcome to DevClean");
  const current = {
    session: "new",
    sequence: 3,
    phase: "running" as const,
    progress: null,
    snapshot: null,
    error: null,
  };
  useWorkspace.setState({ session: current, busy: true });
  const store = useWorkspace.getState();
  await store.receive({
    ...current,
    session: "old",
    sequence: 99,
    phase: "completed",
    snapshot: 2,
  });
  await store.receive({ ...current, sequence: 2, phase: "paused" });
  expect(useWorkspace.getState().session).toEqual(current);
  vi.spyOn(api, "pause").mockRejectedValue("Rejected");
  fireEvent.click(await screen.findByText("Pause"));
  expect(await screen.findByText("Rejected")).toBeTruthy();
  expect(useWorkspace.getState().session?.phase).toBe("running");
  vi.mocked(api.pause).mockResolvedValue({
    ...current,
    sequence: 4,
    phase: "pausing",
  });
  fireEvent.click(screen.getByText("Pause"));
  await screen.findByText("Pausing", { selector: ".status" });
  expect(api.pause).toHaveBeenCalledWith("new", true);
  await store.receive({ ...current, sequence: 5, phase: "paused" });
  expect(
    await screen.findByText("Paused", { selector: ".status" }),
  ).toBeTruthy();
  await store.receive({ ...current, sequence: 6, phase: "cancelled" });
  expect(useWorkspace.getState().busy).toBe(false);
});
it("keeps high-risk storage out of the dashboard and preview estimates", async () => {
  vi.mocked(api.createPlan).mockResolvedValue(preview(true));
  await screen.findByText("Welcome to DevClean");
  const report = {
    ...summary,
    reclaimable: zero,
    artifacts: { ...summary.artifacts, review: zero, high: size },
    candidates: summary.candidates.map((c) => ({
      ...c,
      risk: "High" as const,
      estimate: zero,
    })),
  };
  useWorkspace.getState().show(report);
  fireEvent.click(await screen.findByText("Show scan details"));
  expect(screen.getByText("High risk").parentElement?.textContent).toContain(
    "2 KiB",
  );
  expect(
    screen.getByText("Estimated reclaimable").parentElement?.textContent,
  ).toContain("0 B");
  useWorkspace.getState().select(1);
  fireEvent.click(screen.getByText("Cleanup Queue"));
  fireEvent.click(await screen.findByText("Validate cleanup"));
  await screen.findByText("Manual review required");
  expect(screen.getByRole("dialog").textContent).toContain(
    "0 B estimated reclaimable",
  );
});

function operation(): CleanupOperation {
  return {
    id: "cleanup-1",
    planId: "plan-1",
    scanId: 10,
    policyRevision: 1,
    createdAt: 1,
    completedAt: null,
    candidateIds: [2],
    status: "awaitingConfirmation",
    warnings: [],
    storage: {
      observed: size,
      estimatedRecoverable: size,
      moved: zero,
      retained: zero,
      freeBefore: null,
      freeAfter: null,
    },
    items: [
      {
        candidateId: 2,
        project: "/tmp/fixture/atlas",
        path: "/tmp/fixture/atlas/target",
        destination: "/tmp/fixture/quarantine/cleanup-1-2",
        risk: "Low",
        observedAt: 1,
        estimate: { observed: size, recoverable: size },
        status: "pending",
        warnings: [],
        failure: null,
        recovery: null,
      },
    ],
  };
}

it("blocks restoration and hides retained bytes while a restore intent is unresolved", async () => {
  const op = operation();
  op.status = "completed";
  op.completedAt = 2;
  op.items[0].status = "moved";
  op.items[0].recovery = {
    path: "/tmp/fixture/quarantine",
    verifiedAt: 2,
    restoredAt: null,
  };
  op.restores = [
    {
      id: "restore-1",
      operationId: op.id,
      candidateId: 2,
      originalPath: "/tmp/fixture/atlas/target",
      recoveryPath: "/tmp/fixture/quarantine",
      policyRevision: 1,
      createdAt: 3,
      completedAt: null,
      status: "intentRecorded",
      failure: null,
    },
  ];
  await screen.findByText("Welcome to DevClean");
  render(
    <OperationCard
      operation={op}
      actions={{ confirm: vi.fn(), cancel: vi.fn(), restore: vi.fn() }}
    />,
  );
  expect(screen.getByText(/Outcome uncertain/)).toBeTruthy();
  expect(screen.getByText("Unknown")).toBeTruthy();
  expect(screen.queryByText("Review restoration")).toBeNull();
});

it("keeps fixture commands behind the test configuration and requests native approval by plan ID", async () => {
  const request = vi
    .spyOn(api, "fixtureOperation")
    .mockResolvedValue(operation());
  vi.spyOn(api, "fixtureProgress").mockResolvedValue(() => {});
  await screen.findByText("Welcome to DevClean");
  await useWorkspace.getState().runFixture({ kind: "move", planId: "plan-1" });
  expect(request).not.toHaveBeenCalled();
  const view = preview();
  const item = view.plan.items[0];
  item.risk = "Low";
  item.confidence = "High";
  item.result = {
    status: "validated",
    evidence: { project: { path: "/tmp/fixture", rule: "cargo.target" } },
  };
  vi.mocked(api.createPlan).mockResolvedValue(view);
  useWorkspace.setState({ config: { ...initialConfig, fixture: true } });
  render(<PlanPreview scanId={1} candidateIds={[1]} onClose={() => {}} />);
  fireEvent.click(await screen.findByText("Review confirmation"));
  expect(request).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Confirm move"));
  await screen.findByText("Reopen journal");
  expect(request).toHaveBeenCalledWith({ kind: "move", planId: view.plan.id });
  expect(request).toHaveBeenCalledTimes(1);
});

it("requires explicit confirmation and a fixture controller before a move", async () => {
  await screen.findByText("Welcome to DevClean");
  const op = operation();
  const actions = { confirm: vi.fn(), cancel: vi.fn(), restore: vi.fn() };
  const screenView = render(<OperationCard operation={op} />);
  expect(
    screen
      .getByRole("button", { name: "Confirm move" })
      .hasAttribute("disabled"),
  ).toBe(true);
  screenView.rerender(<OperationCard operation={op} actions={actions} />);
  fireEvent.click(screen.getByRole("button", { name: "Confirm move" }));
  expect(actions.confirm).not.toHaveBeenCalled();
  fireEvent.click(
    screen.getByRole("checkbox", { name: /reviewed the selected paths/ }),
  );
  fireEvent.click(screen.getByRole("button", { name: "Confirm move" }));
  expect(actions.confirm).toHaveBeenCalledTimes(1);
  screenView.rerender(
    <OperationCard
      operation={{ ...op, status: "executing" }}
      actions={actions}
    />,
  );
  expect(screen.getByRole("progressbar").getAttribute("value")).toBe("0");
  fireEvent.click(screen.getByRole("button", { name: "Cancel operation" }));
  expect(actions.cancel).toHaveBeenCalledWith(op.id);
});

it("shows retained bytes and requests restoration for the selected receipt only", async () => {
  await screen.findByText("Welcome to DevClean");
  const op = operation();
  op.status = "completed";
  op.storage = {
    ...op.storage,
    moved: size,
    retained: size,
    freeBefore: 4096,
    freeAfter: 4096,
  };
  op.items[0].status = "moved";
  op.items[0].recovery = {
    path: op.items[0].destination!,
    verifiedAt: 2,
    restoredAt: null,
  };
  const actions = { confirm: vi.fn(), cancel: vi.fn(), restore: vi.fn() };
  render(<OperationCard operation={op} actions={actions} />);
  expect(
    screen.getByText("Retained in quarantine").parentElement?.textContent,
  ).toContain("2 KiB");
  expect(screen.getByText("Free-space change 0 B")).toBeTruthy();
  fireEvent.click(screen.getByText("Review restoration"));
  expect(screen.getByRole("dialog").textContent).toContain(op.items[0].path);
  expect(actions.restore).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Confirm restoration"));
  expect(actions.restore).toHaveBeenCalledWith(op.id, 2);
});

it("surfaces uncertain receipts in read-only history without offering restoration", async () => {
  const op = operation();
  op.status = "requiresReview";
  op.items[0].status = "uncertain";
  op.items[0].failure = { kind: "interrupted" };
  vi.mocked(api.cleanupHistory).mockResolvedValue([op]);
  fireEvent.click(screen.getByText("Cleanup History"));
  expect(await screen.findByText(/Outcome uncertain. Check/)).toBeTruthy();
  expect(screen.getByText(/Interrupted. Check/)).toBeTruthy();
  expect(screen.queryByText("Review restoration")).toBeNull();
});
it("shows progress, acknowledges cancellation and revalidates a changed artifact", async () => {
  vi.mocked(api.planProgress).mockImplementationOnce(async (update) => {
    update({ planId: "plan-1-1", scanId: 2, completed: 2, total: 2 });
    update({ planId: "plan-1-1", scanId: 1, completed: 0, total: 1 });
    return () => {};
  });
  vi.mocked(api.createPlan).mockImplementationOnce(() => new Promise(() => {}));
  const changed = preview(true);
  changed.plan.id = "plan-1-2";
  changed.plan.items[0].result = {
    status: "rejected",
    failure: "descendantChanged",
    reason: "Descendant metadata changed",
  };
  vi.mocked(api.createPlan).mockResolvedValueOnce(changed);
  render(<PlanPreview scanId={1} candidateIds={[1]} onClose={() => {}} />);
  await screen.findByText("Validating 0 of 1");
  fireEvent.click(screen.getByText("Cancel plan"));
  await screen.findByText("Plan cancelled");
  expect(api.cancelPlan).toHaveBeenCalledWith("plan-1-1");
  expect(api.cancelPlan).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByText("Revalidate"));
  await screen.findByText("Descendant metadata changed");
  expect(api.createPlan).toHaveBeenCalledTimes(2);
});
it.each(["expired", "invalidated"] as const)(
  "hides estimates when the backend reports %s",
  async (status) => {
    vi.mocked(api.planStatus).mockResolvedValue({ status });
    render(<PlanPreview scanId={1} candidateIds={[1]} onClose={() => {}} />);
    await screen.findByText("Validated (1)");
    await screen.findByText(
      status === "expired" ? "Plan expired" : /no longer current/,
      {},
      { timeout: 2500 },
    );
    expect(screen.getByRole("dialog").textContent).not.toContain(
      "estimated reclaimable",
    );
  },
);
it("hides the old estimate on inspection failure and retries with a new plan", async () => {
  vi.mocked(api.planStatus).mockRejectedValueOnce("Unknown cleanup plan");
  const next = preview();
  next.plan.id = "plan-1-2";
  vi.mocked(api.createPlan)
    .mockResolvedValueOnce(preview())
    .mockResolvedValueOnce(next);
  render(<PlanPreview scanId={1} candidateIds={[1]} onClose={() => {}} />);
  await screen.findByText("Validated (1)");
  await screen.findByText("Unknown cleanup plan", {}, { timeout: 2500 });
  expect(screen.getByRole("dialog").textContent).not.toContain(
    "estimated reclaimable",
  );
  fireEvent.click(screen.getByText("Revalidate"));
  await screen.findByText("Validated (1)");
  expect(api.createPlan).toHaveBeenCalledTimes(2);
});
it("debounces global search and sends only the last query", async () => {
  await screen.findByText("Welcome to DevClean");
  useWorkspace.getState().show(summary);
  const search = vi.spyOn(api, "search").mockResolvedValue([]);
  fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  const input = await screen.findByPlaceholderText(
    "Search pages, projects and folders",
  );
  for (const value of ["a", "ab", "abc"])
    fireEvent.change(input, { target: { value } });
  await screen.findByText("No matches");
  expect(search).toHaveBeenCalledTimes(1);
  expect(search).toHaveBeenCalledWith(1, "abc");
});
