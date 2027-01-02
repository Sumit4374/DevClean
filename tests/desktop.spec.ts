import { expect, test } from "@playwright/test";
import { initialConfig, type Summary, type Entry } from "../src/model";

const zero = { allocated: 0, apparent: 0 };
const size = { allocated: 4096, apparent: 3072 };
const path = "/tmp/sample";
const root: Entry = {
  id: 0,
  parent: null,
  path,
  name: "sample",
  size,
  direct: size,
  modified: 1,
  project: 0,
  category: null,
  directory: true,
  children: 1,
  partial: false,
};
const child: Entry = {
  ...root,
  id: 1,
  parent: 0,
  path: path + "/node_modules",
  name: "node_modules",
  children: 0,
  category: "Dependencies",
};
const snapshot: Summary = {
  id: 10,
  finished: 1,
  roots: [path],
  size,
  reclaimable: size,
  artifacts: {
    detected: size,
    low: zero,
    review: size,
    high: zero,
    protected: zero,
  },
  files: 12,
  directories: 2,
  skipped: 0,
  links: 0,
  duplicates: 0,
  limited: 0,
  warnings: [],
  largest: [child],
  projects: [
    {
      id: 0,
      name: "sample",
      path,
      ecosystem: "Node.js",
      ecosystems: ["Node.js", "Rust"],
      git: true,
      modified: 1,
      size,
      own: size,
      reclaimable: size,
      artifacts: {
        detected: size,
        low: zero,
        review: size,
        high: zero,
        protected: zero,
      },
      dependencies: size,
      build: { allocated: 0, apparent: 0 },
      protected: false,
      partial: false,
    },
  ],
  candidates: [
    {
      id: 1,
      project: 0,
      planEligible: zero,
      path: child.path,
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
async function start(page: import("@playwright/test").Page, wide = false) {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(
    ({ initialConfig, snapshot, root, child, wide }) => {
      const searchCalls: string[] = [];
      Object.assign(window, { searchCalls });
      if (wide) root.children = 3000;
      let started = false;
      const initial = {
        session: "scan-1",
        sequence: 0,
        phase: "running",
        progress: null,
        snapshot: null,
        error: null,
      };
      const candidate = snapshot.candidates[0];
      const estimate = {
        observed: candidate.size,
        recoverable: candidate.estimate,
      };
      let planSequence = 0;
      const preview = {
        status: "ready",
        plan: {
          id: "",
          scanId: snapshot.id,
          createdAt: 1,
          expiresAt: 301,
          candidateIds: [candidate.id],
          policyRevision: 1,
          warnings: [],
          estimate,
          items: [
            {
              candidateId: candidate.id,
              observedAt: 1,
              path: candidate.path,
              risk: candidate.risk,
              confidence: candidate.confidence,
              restore: candidate.restore,
              warnings: [],
              estimate,
              result: { status: "validated" },
            },
          ],
        },
      };
      Object.assign(window, {
        isTauri: true,
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          invoke: async (name: string, args: Record<string, unknown>) => {
            switch (name) {
              case "plugin:event|listen":
                return 1;
              case "plugin:event|unlisten":
                return;
              case "create_cleanup_plan":
                if (
                  JSON.stringify(args) !==
                  JSON.stringify({
                    request: {
                      scanId: snapshot.id,
                      candidateIds: [candidate.id],
                    },
                  })
                )
                  throw Error("Expected only scan and candidate IDs");
                preview.plan.id = "plan-1-" + ++planSequence;
                return preview;
              case "open_candidate":
                if (
                  JSON.stringify(args) !==
                  JSON.stringify({
                    planId: preview.plan.id,
                    candidateId: candidate.id,
                  })
                )
                  throw Error("Unexpected location request");
                return;
              case "get_cleanup_plan":
                if (args.id !== preview.plan.id) throw Error("Stale plan ID");
                return preview;
              case "cleanup_plan_status":
                if (args.id !== preview.plan.id) throw Error("Stale plan ID");
                return { status: "ready" };
              case "cancel_cleanup_plan":
                if (args.id !== preview.plan.id) throw Error("Stale plan ID");
                return "cancelled";
              case "configuration":
                return initialConfig;
              case "container_endpoints":
                return [
                  {
                    endpoint: "docker",
                    path: "/run/docker.sock",
                    availability: "present",
                  },
                  {
                    endpoint: "podman",
                    path: "/run/podman/podman.sock",
                    availability: "missing",
                  },
                ];
              case "discover_models":
                return { locations: [], warnings: [] };
              case "inventory_status":
                return null;
              case "container_inventory":
                return null;
              case "snapshot":
                return started ? snapshot : null;
              case "choose_folders":
                return { ...initialConfig, roots: snapshot.roots };
              case "start_scan":
                started = true;
                return initial;
              case "scan_status":
                return started
                  ? {
                      ...initial,
                      sequence: 1,
                      phase: "completed",
                      snapshot: 10,
                    }
                  : null;
              case "cleanup_history":
                return [];
              case "history":
                return [{ ...snapshot, projects: 1 }];
              case "search_nodes":
                searchCalls.push(String(args.query));
                return [];
              case "children":
                if (wide && args.parent === 0) {
                  const offset = Number(
                    (args.request as { offset?: number }).offset ?? 0,
                  );
                  return {
                    items: Array.from({ length: 200 }, (_, index) => ({
                      ...child,
                      id: offset + index + 1,
                      name: "package-" + (offset + index),
                      path: root.path + "/package-" + (offset + index),
                    })),
                    count: 3000,
                    allocated: 3000 * 4096,
                    next: offset + 200 < 3000 ? offset + 200 : null,
                  };
                }
                return {
                  items: args.parent === null ? [root] : [child],
                  count: 1,
                  allocated: 4096,
                  next: null,
                };
              case "ancestors":
                return [root];
              case "settings":
                return {
                  ...initialConfig,
                  generation: 1,
                  settings: {
                    ...initialConfig.settings,
                    ...(args.value as object),
                  },
                };
              default:
                throw Error(name);
            }
          },
        },
      });
    },
    { initialConfig, snapshot, root, child, wide },
  );
  await page.goto("/");
  await page.getByText("Choose folders").click();
  await page.getByText("Start scan").click();
  await expect(page.getByText("12 files scanned")).toBeVisible();
  return errors;
}
test("browse a scan and preview a candidate with the desktop IPC boundary mocked", async ({
  page,
}) => {
  const errors = await start(page);
  await page.getByRole("button", { name: "Projects", exact: true }).click();
  await page.getByLabel("Ecosystem").selectOption("Rust");
  await expect(page.getByText("Node.js · Rust")).toBeVisible();
  await page.getByText("sample", { exact: true }).click();
  const project = page.getByRole("dialog");
  await expect(
    project.getByText("Plan-eligible estimate", { exact: true }).locator(".."),
  ).toContainText("0 B");
  await page.keyboard.press("Escape");
  await expect(project).toHaveCount(0);
  await page.getByRole("button", { name: "Change theme" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page
    .getByRole("button", { name: "Storage Explorer", exact: true })
    .click();
  await expect(page.locator("canvas")).toBeVisible();
  await page.getByRole("button", { name: "Expand sample" }).click();
  await expect(
    page.getByRole("button", { name: "node_modules", exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Dependencies", exact: true }).click();
  await page.getByRole("checkbox").check();
  await page.getByText("Review queue (1)").click();
  await page.getByText("Validate cleanup").click();
  await expect(page.getByRole("dialog")).toContainText("npm ci");
  await expect(page.getByRole("dialog")).toContainText("Validated (1)");
  await expect(page.getByText("Open location")).toBeVisible();
  await expect(page.getByText("Copy path")).toBeVisible();
  await page.getByText("Open location").click();
  await expect(
    page.getByText("Folder sent to the file manager."),
  ).toBeVisible();
  await expect(page.getByRole("dialog")).toContainText(
    "/tmp/sample/node_modules",
  );
  await expect(page.getByRole("button", { name: "Confirm move" })).toHaveCount(
    0,
  );
  await page.getByText("Cancel plan").click();
  await expect(page.getByRole("dialog")).toContainText("Plan cancelled");
  await page.getByText("Revalidate").click();
  await expect(page.getByRole("dialog")).toContainText("Validated (1)");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("expanded rows stay virtualized, pagination is stable, and search preserves the canvas", async ({
  page,
}) => {
  const errors = await start(page, true);
  await page
    .getByRole("button", { name: "Storage Explorer", exact: true })
    .click();
  const canvas = page.locator("canvas");
  await canvas.waitFor();
  await canvas.evaluate((element) => (element.dataset.original = "true"));
  await page.keyboard.press("Control+k");
  await page
    .getByPlaceholder("Search pages, projects and folders")
    .pressSequentially("abcde", { delay: 20 });
  await expect(page.getByText("No matches")).toBeVisible();
  expect(await page.evaluate(() => Reflect.get(window, "searchCalls"))).toEqual(
    ["abcde"],
  );
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Expand sample" }).click();
  await expect(
    page.getByRole("button", { name: "package-0", exact: true }),
  ).toBeVisible();
  expect(await page.locator(".list .row").count()).toBeLessThan(40);
  await expect(canvas).toHaveAttribute("data-original", "true");
  const list = page.locator(".list");
  await list.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await page.getByRole("button", { name: "Load more" }).click();
  await expect(
    page.getByRole("button", { name: "package-200", exact: true }),
  ).toBeVisible();
  expect(await page.locator(".list .row").count()).toBeLessThan(40);
  await list.evaluate((el) => (el.scrollTop = 0));
  await expect(
    page.getByRole("button", { name: "package-0", exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Expand sample" }).click();
  await expect(
    page.getByRole("button", { name: "package-0", exact: true }),
  ).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("AI Models supports explicit discovery at the minimum desktop size", async ({
  page,
}) => {
  await page.setViewportSize({ width: 920, height: 620 });
  const errors = await start(page);
  await page.getByRole("button", { name: "AI Models", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Refresh all approved roots" }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "Discover libraries" }).click();
  await expect(page.getByText("No model libraries found")).toBeVisible();
  await expect(page.locator(".foot")).toBeInViewport({ ratio: 1 });
  expect(errors).toEqual([]);
});
test("container discovery keeps filesystem results independent and waits for manual refresh", async ({
  page,
}) => {
  await page.setViewportSize({ width: 920, height: 620 });
  const errors = await start(page);
  await page.getByRole("button", { name: "Containers", exact: true }).click();
  await expect(page.getByText("Socket available")).toBeVisible();
  const refresh = page.getByRole("button", { name: "Refresh inventory" });
  await expect(refresh).toBeEnabled();
  await page.getByText("Podman", { exact: true }).click();
  await expect(refresh).toBeDisabled();
  await expect(
    page.getByText("No accessible socket for this endpoint."),
  ).toBeVisible();
  await page.getByRole("button", { name: "Dashboard", exact: true }).click();
  await expect(page.getByText("12 files scanned")).toBeVisible();
  expect(errors).toEqual([]);
});
test("major screens remain accessible in both themes at the minimum window size", async ({
  page,
}) => {
  await page.setViewportSize({ width: 920, height: 620 });
  const errors = await start(page);
  const screens = [
    "Dashboard",
    "Storage Explorer",
    "Projects",
    "Dependencies",
    "Build Artifacts",
    "Tool Caches",
    "Developer Environments",
    "AI Models",
    "Containers",
    "Cleanup Queue",
    "Cleanup History",
    "Scan History",
    "Settings",
  ];
  for (const theme of ["dark", "light"]) {
    if (theme === "light")
      await page.getByRole("button", { name: "Change theme" }).click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
    for (const name of screens) {
      await page.getByRole("button", { name, exact: true }).click();
      const screen = page.getByRole("main", { name, exact: true });
      await expect(screen).toBeVisible();
      await expect(
        screen.locator("button", {
          hasText: /Confirm move|Confirm restoration/,
        }),
      ).toHaveCount(0);
    }
  }
  expect(errors).toEqual([]);
});

test("the minimum desktop window keeps the version visible and supports keyboard navigation", async ({
  page,
}) => {
  await page.setViewportSize({ width: 920, height: 620 });
  const errors = await start(page);
  const footer = page.locator(".foot");
  await expect(footer).toBeInViewport({ ratio: 1 });
  expect(await footer.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
    true,
  );
  await page.keyboard.press("Control+k");
  const search = page.getByPlaceholder("Search pages, projects and folders");
  await expect(search).toBeFocused();
  await search.fill("Settings");
  await search.press("Enter");
  await expect(
    page.getByRole("button", { name: "Settings", exact: true }),
  ).toHaveAttribute("aria-current", "page");
  await expect(search).toHaveCount(0);
  await page.keyboard.press("Control+k");
  await search.fill("Cleanup History");
  await search.press("Enter");
  await expect(page.getByText("No cleanup operations recorded.")).toBeVisible();
  await expect(footer).toBeInViewport({ ratio: 1 });
  expect(errors).toEqual([]);
});
