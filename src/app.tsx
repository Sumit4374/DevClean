import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { motion, MotionConfig } from "motion/react";
import {
  LayoutDashboard,
  FolderTree,
  FolderKanban,
  Boxes,
  Layers,
  Database,
  Server,
  Container,
  BrainCircuit,
  ListChecks,
  History,
  Archive,
  Settings,
  Search,
  ScanLine,
  Pause,
  Play,
  X,
  Folder,
  ShieldCheck,
  Check,
  Sun,
  Moon,
  Monitor,
  type LucideIcon,
} from "lucide-react";
import { api } from "./api";
import { useWorkspace, type Page } from "./state";
import { version } from "../package.json";
import { useDebounce } from "./use-debounce";
import { useShallow } from "zustand/react/shallow";
import { bytes } from "./model";
import { Button, Modal, Space } from "./ui";
import { Dashboard } from "./dashboard";
import { Projects, Artifacts, Queue } from "./projects";
import { Explorer } from "./explorer";
import { Preferences, ScanHistory } from "./settings";
import { CleanupHistory } from "./operations";
import { Environments } from "./environments";
import { Containers } from "./containers";

const groups: [string, [Page, LucideIcon][]][] = [
  [
    "Overview",
    [
      ["Dashboard", LayoutDashboard],
      ["Storage Explorer", FolderTree],
      ["Projects", FolderKanban],
    ],
  ],
  [
    "Development",
    [
      ["Dependencies", Boxes],
      ["Build Artifacts", Layers],
      ["Tool Caches", Database],
      ["Developer Environments", Server],
      ["AI Models", BrainCircuit],
      ["Containers", Container],
    ],
  ],
  [
    "Management",
    [
      ["Cleanup Queue", ListChecks],
      ["Cleanup History", Archive],
      ["Scan History", History],
    ],
  ],
];
function Sidebar() {
  const fixture = useWorkspace((s) => s.config.fixture);
  const { page, navigate, selected } = useWorkspace(
    useShallow((s) => ({
      page: s.page,
      navigate: s.navigate,
      selected: s.selected.size,
    })),
  );
  return (
    <aside>
      <div className="brand">
        <img src="/logo.png" alt="" />
        DevClean
      </div>
      <nav aria-label="Workspace">
        {groups.map(([title, links]) => (
          <section key={title}>
            <h3>{title}</h3>
            {links
              .filter(
                ([name]) =>
                  !fixture ||
                  [
                    "Dashboard",
                    "Cleanup Queue",
                    "Cleanup History",
                    "Scan History",
                  ].includes(name),
              )
              .map(([name, Icon]) => (
                <button
                  key={name}
                  aria-current={page === name ? "page" : undefined}
                  onClick={() => navigate(name)}
                >
                  <Icon />
                  {name}
                  {name === "Cleanup Queue" && selected > 0 && (
                    <span className="count">{selected}</span>
                  )}
                </button>
              ))}
          </section>
        ))}
      </nav>
      <div className="mt-auto">
        {!fixture && (
          <button
            aria-current={page === "Settings" ? "page" : undefined}
            onClick={() => navigate("Settings")}
          >
            <Settings />
            Settings
          </button>
        )}
        <div className="foot">
          <ShieldCheck />
          {fixture ? "Fixture" : "Read-only"}
          <span>v{version}</span>
        </div>
      </div>
    </aside>
  );
}
function SearchModal() {
  const fixture = useWorkspace((s) => s.config.fixture);
  const report = useWorkspace((s) => s.report);
  const navigate = useWorkspace((s) => s.navigate);
  const [text, setText] = useState("");
  const query = text.trim();
  const delayed = useDebounce(query);
  const results = useQuery({
    queryKey: ["search", report?.id, delayed],
    queryFn: () => api.search(report!.id, delayed),
    enabled: !fixture && !!report && !!delayed,
  });
  const close = () => useWorkspace.setState({ search: false });
  const pages = [
    ...groups.flatMap(([, items]) => items),
    ["Settings", Settings] as const,
  ].filter(
    ([name]) =>
      (!fixture ||
        [
          "Dashboard",
          "Cleanup Queue",
          "Cleanup History",
          "Scan History",
        ].includes(name)) &&
      name.toLowerCase().includes(query.toLowerCase()),
  );
  return (
    <Modal title="Search DevClean" onClose={close}>
      <div className="input">
        <Search />
        <input
          autoFocus
          placeholder="Search pages, projects and folders"
          value={text}
          onChange={(e) => setText(e.target.value)}
          maxLength={80}
          onKeyDown={(e) => {
            if (e.key === "Enter" && pages.length === 1) navigate(pages[0][0]);
            else if (
              e.key === "Enter" &&
              query === delayed &&
              results.data?.length === 1
            ) {
              const item = results.data[0];
              navigate(
                "Storage Explorer",
                item.directory ? item.id : item.parent,
              );
            }
          }}
        />
      </div>
      <div className="mt-3">
        {pages.map(([page, Icon]) => (
          <button className="row" key={page} onClick={() => navigate(page)}>
            <Icon />
            {page}
          </button>
        ))}
        {query === delayed &&
          results.data?.map((n) => (
            <button
              className="row"
              key={n.id}
              onClick={() =>
                navigate("Storage Explorer", n.directory ? n.id : n.parent)
              }
            >
              <Folder />
              <span className="min-w-0 flex-1 text-left">
                <b>{n.name}</b>
                <small>{n.path}</small>
              </span>
              <Space size={n.size} />
            </button>
          ))}
        {results.error && <p role="alert">{String(results.error)}</p>}
        {query === delayed &&
          !pages.length &&
          !results.data?.length &&
          !results.isFetching && (
            <p className="muted p-3">
              {report ? "No matches" : "Scan folders to search your projects."}
            </p>
          )}
      </div>
    </Modal>
  );
}
function Topbar() {
  const { busy, scan, session, config, update, receive } = useWorkspace(
    useShallow((s) => ({
      busy: s.busy,
      scan: s.scan,
      session: s.session,
      config: s.config,
      update: s.update,
      receive: s.receive,
    })),
  );
  const paused = session?.phase === "paused" || session?.phase === "pausing";
  const controllable =
    session && ["running", "paused", "pausing"].includes(session.phase);
  const progress = session?.progress;
  const label = !busy
    ? "Ready"
    : !session
      ? "Preparing"
      : session.phase === "running"
        ? "Scanning"
        : session.phase[0].toUpperCase() + session.phase.slice(1);
  const sessionId = session?.session;
  useEffect(() => {
    if (!sessionId) return;
    const timer = setInterval(() => {
      void api
        .status()
        .then((status) => {
          if (status) void receive(status);
        })
        .catch((e) => useWorkspace.setState({ error: String(e) }));
    }, 800);
    return () => clearInterval(timer);
  }, [sessionId, receive]);
  const { theme } = config.settings;
  const Icon = theme === "system" ? Monitor : theme === "dark" ? Sun : Moon;
  const changeTheme = () =>
    update(() =>
      api.settings(config.generation, {
        kind: "theme",
        theme:
          theme === "dark" ? "light" : theme === "light" ? "system" : "dark",
      }),
    );
  const run = (promise: ReturnType<typeof api.pause>) =>
    promise
      .then(receive)
      .catch((e) => useWorkspace.setState({ error: String(e) }));
  return (
    <header>
      <button
        className="search"
        onClick={() => useWorkspace.setState({ search: true })}
      >
        <Search />
        <span className="truncate">Search projects and folders</span>
        <kbd>Ctrl K</kbd>
      </button>
      <div className="flex items-center gap-4">
        <span className="status" role="status">
          <i />
          {label}
        </span>
        <div className="divider" />
        <Button
          variant="icon"
          aria-label="Change theme"
          title={"Theme: " + theme}
          onClick={changeTheme}
          disabled={busy || config.fixture}
        >
          <Icon />
        </Button>
        {busy ? (
          <>
            <Button
              disabled={!controllable}
              onClick={() => run(api.pause(session!.session, !paused))}
            >
              {paused ? <Play /> : <Pause />}
              {paused ? "Resume" : "Pause"}
            </Button>
            <Button
              disabled={!controllable}
              onClick={() => run(api.cancel(session!.session))}
            >
              <X />
              Cancel
            </Button>
          </>
        ) : (
          <Button variant="primary" onClick={() => scan()}>
            <ScanLine />
            Scan
          </Button>
        )}
      </div>
      {busy && (
        <div className="progress">
          <span className="truncate">{progress?.path || label}</span>
          {progress && (
            <span className="whitespace-nowrap">
              {progress.files.toLocaleString()} files ·{" "}
              {progress.directories.toLocaleString()} folders ·{" "}
              {bytes(progress.allocated, config.settings.units)}
            </span>
          )}
        </div>
      )}
    </header>
  );
}
function CurrentPage() {
  const page = useWorkspace((s) => s.page);
  switch (page) {
    case "Dashboard":
      return <Dashboard />;
    case "Storage Explorer":
      return <Explorer />;
    case "Projects":
      return <Projects />;
    case "Developer Environments":
      return <Environments />;
    case "AI Models":
      return <Environments models />;
    case "Containers":
      return <Containers />;
    case "Cleanup Queue":
      return <Queue />;
    case "Cleanup History":
      return <CleanupHistory />;
    case "Scan History":
      return <ScanHistory />;
    case "Settings":
      return <Preferences />;
    default:
      return <Artifacts page={page} />;
  }
}
export function App() {
  const {
    load,
    page,
    config,
    search,
    error,
    message,
    report,
    navigate,
    receive,
  } = useWorkspace(
    useShallow((s) => ({
      load: s.load,
      page: s.page,
      config: s.config,
      search: s.search,
      error: s.error,
      message: s.message,
      report: s.report,
      navigate: s.navigate,
      receive: s.receive,
    })),
  );
  useEffect(() => {
    void load();
    const listener = api
      .progress(receive)
      .catch((e) => useWorkspace.setState({ error: String(e) }));
    const key = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        useWorkspace.setState({ search: true });
      }
    };
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("keydown", key);
      void listener.then((fn) => fn?.());
    };
  }, [load, receive]);
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    function apply() {
      document.documentElement.dataset.theme =
        config.settings.theme === "system"
          ? media.matches
            ? "dark"
            : "light"
          : config.settings.theme;
    }
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [config.settings.theme]);
  useEffect(() => {
    if (message) {
      const timer = setTimeout(
        () => useWorkspace.setState({ message: "" }),
        3000,
      );
      return () => clearTimeout(timer);
    }
  }, [message]);
  return (
    <MotionConfig reducedMotion="user">
      <div className="shell">
        <Sidebar />
        <div className="workspace">
          <Topbar />
          <main key={page} aria-label={page}>
            <motion.div
              className="content"
              initial={{ opacity: 0.5, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.16 }}
            >
              <div className="heading">
                <h1>{page}</h1>
                {page === "Dashboard" && !config.fixture && (
                  <Button variant="ghost" onClick={() => navigate("Settings")}>
                    <Folder />
                    {config.reapproval.length
                      ? "Review folder approvals"
                      : config.roots.length
                        ? config.roots.length +
                          " selected " +
                          (config.roots.length === 1 ? "folder" : "folders")
                        : "Scan folders"}
                  </Button>
                )}
              </div>
              {config.fixture && (
                <div className="notice">
                  Synthetic recovery fixture · Only generated Cargo targets can
                  move. Quarantine keeps the data on disk.
                </div>
              )}
              {report &&
                page !== "Settings" &&
                page !== "Scan History" &&
                page !== "Cleanup History" &&
                (report.skipped > 0 || report.limited > 0) && (
                  <details className="notice">
                    <summary>
                      Partial results · {report.skipped} skipped entries ·{" "}
                      {report.limited} depth limits
                    </summary>
                    <p>
                      Check permissions, exclusions, mount boundaries and
                      changes during the scan.
                    </p>
                    {report.warnings.map((path) => (
                      <small key={path}>{path}</small>
                    ))}
                  </details>
                )}
              {page !== "Settings" &&
                page !== "Cleanup History" &&
                config.reapproval.length > 0 && (
                  <p className="notice" role="alert">
                    {config.reapproval.some(
                      (path) => config.environments?.[path],
                    )
                      ? "Renew library approvals in AI Models or Developer Environments and other folder approvals in Settings before scanning."
                      : "Select the affected folders again in Settings before scanning."}
                  </p>
                )}
              <CurrentPage />
            </motion.div>
          </main>
        </div>
        {search && <SearchModal />}
        {(message || error) && (
          <div className="toast" role="alert">
            {error ? <X /> : <Check />}
            <span>{error || message}</span>
            <Button
              aria-label="Dismiss"
              variant="icon"
              onClick={() => useWorkspace.setState({ error: "", message: "" })}
            >
              <X />
            </Button>
          </div>
        )}
      </div>
    </MotionConfig>
  );
}
