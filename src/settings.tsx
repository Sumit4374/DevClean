import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { ChevronRight, Folder, X } from "lucide-react";
import { api } from "./api";
import { useWorkspace } from "./state";
import { date, type Settings } from "./model";
import { Button, Choose, Empty, Space } from "./ui";

export function Preferences() {
  const config = useWorkspace((s) => s.config);
  return <PreferencesForm key={config.generation} config={config} />;
}
function PreferencesForm({ config }: { config: import("./model").Config }) {
  const busy = useWorkspace((s) => s.busy);
  const navigate = useWorkspace((s) => s.navigate);
  const update = useWorkspace((s) => s.update);
  const [draft, setDraft] = useState(config.settings);
  const [patterns, setPatterns] = useState(
    config.settings.exclusions.join("\n"),
  );
  const save = (value: Parameters<typeof api.settings>[1]) =>
    update(() => api.settings(config.generation, value));
  const numbers = [
    ["depth", "Scan depth", 128],
    ["concurrency", "Workers", 8],
    ["retention", "Snapshots to retain", 100],
  ] as const;
  return (
    <>
      <div className="panel p-5">
        <div className="flex items-center justify-between">
          <h2>Scan folders</h2>
          <Choose />
        </div>
        {config.roots.map((path) => (
          <div className="row" key={path}>
            <Folder />
            <span className="flex-1 wrap">
              {path}
              {config.environments?.[path] && (
                <small>
                  {config.environments[path].location.tool} ·{" "}
                  {config.environments[path].location.category === "Model"
                    ? "AI Models"
                    : "Developer environment"}
                </small>
              )}
            </span>
            {config.reapproval.includes(path) &&
              !config.environments?.[path] && (
                <span role="alert">
                  Choose this folder again to renew approval.
                </span>
              )}
            <Button
              variant="icon"
              disabled={busy}
              aria-label={"Remove " + path}
              onClick={() => update(() => api.remove(config.generation, path))}
            >
              <X />
            </Button>
          </div>
        ))}
        {config.reapproval.some(
          (path) => config.environments?.[path]?.location.category === "Model",
        ) && (
          <Button onClick={() => navigate("AI Models")}>
            Renew model library approvals
          </Button>
        )}
        {config.reapproval.some(
          (path) =>
            config.environments?.[path] &&
            config.environments[path].location.category !== "Model",
        ) && (
          <Button onClick={() => navigate("Developer Environments")}>
            Renew environment approvals
          </Button>
        )}
        {!config.roots.length && (
          <p>Choose one or more folders to scan manually.</p>
        )}
      </div>
      <div className="panel p-5">
        <h2>Appearance</h2>
        <div className="grid grid-cols-2 gap-4 mt-3">
          <label>
            Theme
            <select
              disabled={busy}
              value={config.settings.theme}
              onChange={(e) =>
                save({
                  kind: "theme",
                  theme: e.target.value as Settings["theme"],
                })
              }
            >
              <option value="dark">Dark</option>
              <option value="light">Light</option>
              <option value="system">System</option>
            </select>
          </label>
          <label>
            Storage units
            <select
              disabled={busy}
              value={config.settings.units}
              onChange={(e) =>
                save({
                  kind: "units",
                  units: e.target.value as Settings["units"],
                })
              }
            >
              <option value="binary">Binary (GiB)</option>
              <option value="decimal">Decimal (GB)</option>
            </select>
          </label>
        </div>
      </div>
      <form
        className="panel p-5"
        onSubmit={(event) => {
          event.preventDefault();
          void save({
            kind: "scan",
            depth: draft.depth,
            concurrency: draft.concurrency,
            retention: draft.retention,
            exclusions: patterns
              .split("\n")
              .map((p) => p.trim())
              .filter(Boolean),
          });
        }}
      >
        <h2>Scanning and history</h2>
        <p>
          Scan depth limits discovery and validation from each selected folder.
          Changing it requires a new scan.
        </p>
        <div className="grid grid-cols-3 gap-4 my-4">
          {numbers.map(([key, label, max]) => (
            <label key={key}>
              {label}
              <input
                type="number"
                min="1"
                max={max}
                required
                value={draft[key]}
                onChange={(e) =>
                  setDraft({ ...draft, [key]: Number(e.target.value) })
                }
              />
            </label>
          ))}
        </div>
        <label>
          Excluded paths and patterns
          <textarea
            rows={3}
            placeholder="**/vendor&#10;tmp"
            value={patterns}
            onChange={(e) => setPatterns(e.target.value)}
          />
        </label>
        <p>
          One relative glob per line. Depth limits omit deeper folders. Reducing
          retention removes older snapshots.
        </p>
        <Button
          type="submit"
          variant="primary"
          className="mt-4"
          disabled={busy}
        >
          Save settings
        </Button>
      </form>
      {(["protected", "excluded"] as const).map((key) => (
        <section className="panel p-5" key={key}>
          <h2>
            {key === "protected" ? "Protected projects" : "Excluded projects"}
          </h2>
          {config[key].length ? (
            config[key].map((path) => (
              <div className="row" key={path}>
                <span className="flex-1 wrap">{path}</span>
                <Button
                  variant="icon"
                  disabled={busy}
                  aria-label={"Remove " + path}
                  onClick={() =>
                    update(() => api.removePolicy(config.generation, key, path))
                  }
                >
                  <X />
                </Button>
              </div>
            ))
          ) : (
            <p>Manage projects from their detail view.</p>
          )}
        </section>
      ))}
    </>
  );
}
export function ScanHistory() {
  const show = useWorkspace((s) => s.show);
  const busy = useWorkspace((s) => s.busy);
  const history = useQuery({ queryKey: ["history"], queryFn: api.history });
  if (history.error) return <p role="alert">{String(history.error)}</p>;
  if (!history.data) return <p>Loading history…</p>;
  if (!history.data.length) return <Empty />;
  return (
    <div className="panel p-3">
      {history.data.map((s) => (
        <button
          className="row"
          key={s.id}
          disabled={busy}
          onClick={() =>
            api
              .snapshot(s.id)
              .then((value) => {
                if (value) show(value);
                else {
                  void history.refetch();
                  useWorkspace.setState({
                    message: "This scan is no longer available.",
                  });
                }
              })
              .catch((e) => useWorkspace.setState({ error: String(e) }))
          }
        >
          <div className="min-w-0 flex-1 text-left">
            <b>{date(s.finished)}</b>
            <small>{s.roots.join(" · ")}</small>
          </div>
          <span className="muted">{s.projects} projects</span>
          <Space size={s.size} />
          <ChevronRight />
        </button>
      ))}
    </div>
  );
}
