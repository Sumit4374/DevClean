import { useState } from "react";
import { api } from "./api";
import {
  bytes,
  date,
  type Candidate,
  type Comparison,
  type PlanItem,
  type Project,
  type Selection,
} from "./model";
import { useWorkspace } from "./state";
import { Button, Space } from "./ui";

const advice: Record<string, string> = {
  "cargo.target":
    "Cargo can rebuild compiler outputs. Check for custom binaries, release bundles and generated data. If the directory contains only disposable output, consider Cargo’s project clean action after stopping builds.",
  "node.dependencies":
    "These are installed dependencies. Check for local patches, workspace links and a single trusted lockfile. Use the project's package manager to reinstall only after confirming that no local work will be lost.",
  "node.cache":
    "Check the framework’s cache settings. Preserve custom assets, generated content and deployment files. Prefer the framework’s documented cache refresh.",
  "python.cache":
    "Python bytecode and test caches can regenerate. Check for custom files and keep source, fixtures and test data. Use the same interpreter and test configuration.",
  "python.venv":
    "Keep this installed environment. It may contain local packages, editable installs and unrecorded changes. Reproduce it separately with the original interpreter and a verified dependency list.",
  "maven.target":
    "Check generated sources, packaged releases and custom build steps. Use the project's Maven clean task only for reproducible build outputs. Keep the shared Maven repository.",
  "gradle.build":
    "Check custom outputs, signed packages and generated sources. Use the matching module’s Gradle clean task only for reproducible build outputs. Keep shared caches and signing keys.",
  "gradle.cache":
    "Keep project state and custom configuration. Consult the project’s Gradle maintenance instructions before changing any cache.",
  "flutter.build":
    "Verify the output location and preserve signed builds, custom assets and generated sources. Review the Flutter project’s build instructions before using its clean action.",
  "project.output":
    "Keep this folder until you can distinguish generated output from hand-written files and persistent data.",
  "cmake.build":
    "Verify the build directory and original configuration. Preserve custom files and use the project’s documented rebuild process.",
};

export function ProjectGuidance({
  project,
}: {
  project: Pick<Project, "ecosystems">;
}) {
  const ecosystems = project.ecosystems;
  return (
    <>
      {ecosystems.includes("Go") && (
        <p>
          Go builds can regenerate binaries with the original Go version, build
          tags and target. Check for custom binaries and preserve source,
          go.mod, go.sum and shared module and build caches. DevClean has no
          Go-specific cleanup candidate rule.
        </p>
      )}
      {ecosystems.includes("Gradle") && (
        <p>
          For Android projects, use the module’s documented Gradle tasks.
          Rebuild the original variant with the same SDK and signing setup.
          Preserve keystores, local configuration, SDKs and emulator data.
        </p>
      )}
      {ecosystems.includes("Flutter") && (
        <p>
          For Flutter apps, check the generated output and build configuration.
          Restore dependencies with flutter pub get and rebuild for the original
          target and flavor. Preserve assets, signing keys and the shared
          package cache.
        </p>
      )}
    </>
  );
}

export function Guidance({
  item,
  validated = false,
}: {
  item: Candidate;
  validated?: boolean;
}) {
  const blocked =
    item.risk === "Protected" ||
    item.risk === "High" ||
    !!item.planIssue ||
    item.evidence.incomplete ||
    item.evidence.hardLinks > 0 ||
    item.evidence.symlinks > 0;
  const uncertain = item.confidence !== "High";
  return (
    <>
      {blocked ? (
        <p>
          Keep this artifact.{" "}
          {item.planReason ??
            "Its contents or protection rules prevent a cleanup recommendation."}
        </p>
      ) : uncertain ? (
        <p>
          Keep this artifact until you verify its purpose. Detection confidence
          is {item.confidence.toLowerCase()}.
        </p>
      ) : (
        <p>
          {validated
            ? "Review the contents before taking any manual action."
            : "Validate this candidate before deciding what to do."}
        </p>
      )}
      {!blocked && !uncertain && validated && (
        <p>
          {advice[item.rule] ??
            "Check the project’s own instructions and keep any persistent data."}
        </p>
      )}
      {(item.rule === "python.venv" ||
        item.rule === "project.output" ||
        (uncertain &&
          !blocked &&
          [
            "python.cache",
            "node.cache",
            "gradle.cache",
            "flutter.build",
          ].includes(item.rule))) && <p>{advice[item.rule]}</p>}
      {item.risk !== "Protected" && (
        <details className="mt-2">
          <summary>View regeneration instructions</summary>
          <p>
            <code>{item.restore}</code>
          </p>
          <p>
            Use the original toolchain and project settings. Commands are
            examples for manual use. DevClean does not run them.
          </p>
        </details>
      )}
    </>
  );
}

export function LocationActions({
  planId,
  item,
}: {
  planId: string;
  item: PlanItem;
}) {
  const [message, setMessage] = useState("");
  const [manual, setManual] = useState(false);
  const [opening, setOpening] = useState(false);
  if (item.result.status !== "validated" || !item.path) return null;
  const path = item.path;
  async function copy() {
    try {
      await navigator.clipboard.writeText(path);
      setManual(false);
      setMessage("Path copied.");
    } catch {
      setManual(true);
      setMessage(
        "Clipboard access unavailable. Select the path and press Ctrl+C.",
      );
    }
  }
  async function open() {
    setOpening(true);
    setMessage("");
    try {
      await api.openCandidate(planId, item.candidateId);
      setMessage("Folder sent to the file manager.");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setOpening(false);
    }
  }
  return (
    <div className="mt-3">
      <div className="flex flex-wrap gap-2">
        <Button disabled={opening} onClick={open}>
          Open location
        </Button>
        <Button onClick={copy}>Copy path</Button>
      </div>
      {message && <p role="status">{message}</p>}
      {manual && (
        <input
          aria-label="Candidate path"
          readOnly
          value={path}
          onFocus={(e) => e.target.select()}
        />
      )}
    </div>
  );
}

export function Verification({ comparison }: { comparison: Comparison }) {
  const units = useWorkspace((s) => s.config.settings.units);
  return (
    <section className="panel p-5 break-words">
      <h2>
        Verification · Scan {comparison.previousScan} to{" "}
        {comparison.currentScan}
      </h2>
      <p>
        Previous artifact storage <Space size={comparison.previous} /> · Current
        observed storage{" "}
        {comparison.current ? <Space size={comparison.current} /> : "unknown"}
      </p>
      <p>
        Observed storage reduction{" "}
        {comparison.reduction ? (
          <Space size={comparison.reduction} />
        ) : (
          "unknown"
        )}
      </p>
      <p>
        Other activity may explain these changes. A missing artifact was absent
        from the observed directory inventory.
      </p>
      {comparison.items.map((item) => (
        <div key={item.path} className="candidate">
          <b>{item.path}</b>
          <p>
            {item.status === "uncertain"
              ? "Uncertain · incomplete or shared evidence"
              : item.status === "missing"
                ? "Missing"
                : item.status === "changed"
                  ? "Changed"
                  : "Unchanged"}{" "}
            · <Space size={item.previous} /> →{" "}
            {item.current ? <Space size={item.current} /> : "Unknown"}
          </p>
        </div>
      ))}
      <h2 className="mt-4">Filesystem free-space change</h2>
      {comparison.volumes.length === 0 && <p>Unavailable for these scans.</p>}
      {comparison.volumes.map((volume) => {
        const delta = volume.current - volume.previous;
        return (
          <p key={volume.root}>
            {volume.root} · {delta > 0 ? "+" : delta < 0 ? "−" : ""}
            {bytes(Math.abs(delta), units)}
          </p>
        );
      })}
      <p>Free space reflects all activity on the filesystem.</p>
      <Button onClick={() => useWorkspace.setState({ comparison: null })}>
        Close verification
      </Button>
    </section>
  );
}

export function VerifyActions({ selection }: { selection: Selection }) {
  const scan = useWorkspace((s) => s.scan);
  const busy = useWorkspace((s) => s.busy);
  const retention = useWorkspace((s) => s.config.settings.retention);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [history, setHistory] =
    useState<Awaited<ReturnType<typeof api.history>>>();
  async function compare(id: number) {
    setLoading(true);
    setError("");
    try {
      const result = await api.compare(selection, id);
      if (useWorkspace.getState().report?.id === selection.scanId)
        useWorkspace.setState({ comparison: result });
    } catch (error) {
      setError(String(error));
    } finally {
      setLoading(false);
    }
  }
  return (
    <div className="mt-3">
      <div className="flex flex-wrap gap-2">
        <Button
          disabled={busy || loading || retention < 2}
          onClick={() => scan(selection)}
        >
          Rescan and verify
        </Button>
        <Button
          disabled={busy || loading}
          onClick={async () => {
            setLoading(true);
            setError("");
            try {
              setHistory(
                (await api.history()).filter((s) => s.id > selection.scanId),
              );
            } catch (error) {
              setError(String(error));
            } finally {
              setLoading(false);
            }
          }}
        >
          Compare saved scans
        </Button>
      </div>
      {retention < 2 && (
        <p>Keep at least two scans in Settings to verify changes.</p>
      )}
      {loading && <p role="status">Checking saved scans…</p>}
      {error && <p role="alert">{error}</p>}
      {history && !history.length && (
        <p>No newer saved scans. Rescan to compare.</p>
      )}
      {history && history.length > 0 && (
        <select
          aria-label="Compare with a newer scan"
          disabled={loading || busy}
          value=""
          onChange={(e) => void compare(Number(e.target.value))}
        >
          <option value="" disabled>
            Compare with a newer scan
          </option>
          {history.map((s) => (
            <option key={s.id} value={s.id}>
              Scan {s.id} · {date(s.finished)}
            </option>
          ))}
        </select>
      )}
    </div>
  );
}
