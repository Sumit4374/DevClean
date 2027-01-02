# Phase 3B — Container Storage Intelligence

## Implementation

The **Containers** view checks standard Docker and Podman Unix sockets, including rootless installations. Opening the view and selecting **Check sockets** inspect metadata only. **Refresh inventory** asks for native approval for one endpoint. After approval, the app requests storage summaries and displays the last successful refresh, resource details, search, classification filters and size sorting.

Container inventory is read-only and stays in memory. It has no cleanup actions, filesystem candidates, persisted grants or scheduled refreshes. Existing SQLite v5 settings, snapshots and operation history use the same schema.

## Supported endpoints and APIs

| Endpoint | Standard Linux socket | Requests after approval |
| --- | --- | --- |
| Docker | `/run/docker.sock` | Docker version and disk usage |
| Rootless Docker | `/run/user/<uid>/docker.sock` | Same Docker adapter |
| Podman | `/run/podman/podman.sock` | Libpod version and disk usage, optional association metadata |
| Rootless Podman | `/run/user/<uid>/podman/podman.sock` | Same Podman adapter |

The Docker adapter checks the advertised API range. It uses the legacy usage response for API 1.41–1.51, or requests verbose API 1.52 usage when supported. It handles category totals and reclaimable estimates separately from the individual records. The Podman adapter checks the engine version and requests Libpod 4.0.0 disk usage. When needed it uses the compatible container list for named mounts and the Libpod volume list for drivers. A missing supplementary response produces a warning. [Docker API changes](https://docs.docker.com/reference/api/engine/version-history/) · [Podman API](https://docs.podman.io/en/v5.8.3/_static/api.html?version=v5.7)

| Resource | Docker | Podman |
| --- | --- | --- |
| Images | IDs, tags, creation time, logical size, shared bytes and container count. Unique size uses checked subtraction when available. | IDs, repository and tag, creation time, logical, shared and unique sizes, container count. Rows with the same image ID share one entry. |
| Containers | Names, IDs, image, state, creation time, writable layer size and named volume mounts. | Names, IDs, image, status, creation time, writable layer size and named mounts when the supplementary list supplies them. |
| Volumes | Name, driver, reported usage and reference count where supplied. | Name, driver when available, size, links and any per-volume reclaimable estimate. |
| Build cache | Record IDs, size, use and sharing flags, creation and last-use timestamps, and the category estimate where supplied. | The Libpod disk usage report has no build cache list. The view shows unavailable. |

The supported fields describe what the adapters can interpret. A missing field, negative sentinel or unsupported measurement stays unknown. Explicit zero remains zero. Empty lists and unavailable lists have distinct UI states. [Podman disk usage types](https://pkg.go.dev/github.com/containers/podman/v4/pkg/domain/entities) · [Docker build cache usage](https://github.com/moby/moby/blob/master/api/types/build/disk_usage.go)

## Accounting and classification

The overview uses the engine's per-category figures. It never adds image sizes, estimates or categories together. Docker's legacy layer total and Podman's image total are displayed as reported. Image sizes can include overlapping layers. A container's size describes its writable layer. Shared cache records and persistent volumes have their own rows.

Physical allocation and overlap with approved filesystem roots are unknown. Engine observations never enter dashboard scan totals or cleanup estimates. The app does not traverse engine-managed directories. Reclaimable figures are estimates supplied by the engine, and actual space recovery can differ. [Podman disk usage limitations](https://docs.podman.io/en/latest/markdown/podman-system-df.1.html)

Active and inactive describe engine state or usage. Unreferenced requires a reported zero reference count. Shared denotes common image layers, shared cache storage or a volume with multiple references. Unknown covers missing evidence. Volumes always carry a persistent-data warning. Conflicting attachment counts produce a warning and unknown reference status. A stopped container, unreferenced image or unattached volume may still hold needed data.

## Architecture and permissions

- Rust resolves four endpoint IDs to fixed paths. It ignores remote host settings and renderer-supplied paths. Discovery checks owner, type and effective access without opening a connection. Symlinks are rejected. The refresh holds an open descriptor to pin the socket before showing the native confirmation.
- On systemd hosts, the desktop checks loaded socket and service units using local D-Bus with auto-start disabled. A known inactive socket-activated service blocks connection. DevClean never issues a start request or changes permissions. The check cannot exclude a service stopping immediately before connection. Podman documents socket activation and the authority of its API. [Podman service documentation](https://docs.podman.io/en/latest/markdown/podman-system-service.1.html)
- The adapters issue only fixed HTTP GET requests over local Unix streams. No shell, network endpoint, credential lookup, container inspection or filesystem walk is involved. Typed decoding discards unrelated payload fields, including labels, commands, bind sources and driver options. Engine responses can include those fields in transit. They are excluded from the inventory and error messages.
- A separate backend session tracks one active inventory operation. A blocking worker keeps the UI responsive. Cancellation is scoped to the session ID. A cancelled or failed refresh preserves the last successful report. A refresh has a 20-second request deadline after approval and service setup, a 16 KiB header limit, an 8 MiB response budget, 20,000 records per list and 50,000 volume associations. The UI pages through 60 rows at a time.
- Endpoint checks and status polling cannot initiate inventory requests. The frontend retrieves the backend's last in-memory report for the selected endpoint. Closing the application discards these reports.

## Desktop captures

![Containers overview showing shared images and independent engine totals](phase-3b-overview.png)

![Volumes with persistent-data warnings and a shared application volume](phase-3b-volumes.png)

These are native WebKitGTK captures on KDE Plasma Wayland. A temporary test build pointed the endpoint catalog at private fixture sockets and substituted fixture approval and service checks. The built frontend invoked the actual inventory worker, HTTP parser and Docker adapter. The mock listener received only `GET /version` and `GET /v1.52/system/df?verbose=1`. No installed engine was contacted.

The fixture reported two images with logical sizes of 500 MiB and 460 MiB and 320 MiB of common layers. The view displays the mock engine's 640 MiB total. It also shows a shared 200 MiB application volume and a 60 MiB unreferenced backup. These figures describe the fixture only. Its isolated SQLite database remained at schema 5 with zero filesystem scans.

## Verification

| Check | Result |
| --- | --- |
| Rust tests with desktop features | 88 passed |
| Rust tests without desktop features | 88 passed |
| Rust formatting and Clippy | Passed, including both feature configurations with warnings denied |
| TypeScript, frontend production build | Passed |
| Frontend tests | 22 passed |
| Playwright with Chrome | 4 passed using mocked desktop IPC |
| ESLint | Zero errors. Two existing TanStack Virtual warnings in Explorer and Projects. |
| Prettier | Passed for frontend and browser sources. The workspace check excluded the ignored local automation hook. |
| Tauri desktop builds | Debug and optimized builds passed without packaging or signing. The first optimized build received SIGTERM during compilation. A retry completed in 32.13 seconds. |
| Native startup | The optimized application launched on KDE Plasma Wayland with isolated XDG directories, SQLite schema 5 and zero scans. GTK reported a missing optional appmenu module. |

The [nine container tests](../src-tauri/src/containers/tests.rs) exercise temporary sockets, missing and inaccessible paths, symlink rejection, rootless layouts, API compatibility, HTTP framing, privacy filtering, shared layers, volume references, partial results, cancellation, deadlines, record limits and 5,000 images. The sandbox denied Unix socket binding. The suites passed with local socket access enabled for isolated fixtures, without elevation. The [frontend tests](../src/workspace.test.tsx) and [browser tests](../tests/desktop.spec.ts) cover explicit refresh, missing endpoints, filtering, warnings and separation from filesystem totals.

## Files

- Added [container models and accounting](../src-tauri/src/containers/mod.rs), [Unix HTTP transport](../src-tauri/src/containers/wire.rs), [Docker](../src-tauri/src/containers/docker.rs), [Podman](../src-tauri/src/containers/podman.rs), [desktop commands](../src-tauri/src/containers/desktop.rs), [Rust tests](../src-tauri/src/containers/tests.rs) and the [Containers view](../src/containers.tsx).
- Updated Rust registration in `src-tauri/src/lib.rs` and `src-tauri/src/desktop.rs`, enabled Rustix socket support and declared the already locked time crate for timestamp parsing in `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock`.
- Updated `src/api.ts`, `src/app.tsx`, `src/model.ts`, `src/state.ts`, `src/style.css`, `src/workspace.test.tsx` and `tests/desktop.spec.ts`.
- Updated `AGENTS.md`, `README.md`, `SECURITY.md`, `ROADMAP.md` and `CHANGELOG.md`. Added this report and two desktop captures.

## Remaining limitations and next phase

The tests exercised mock engines. Live Docker and Podman versions, the interactive approval dialog and real systemd activation behavior remain unverified. Custom socket paths, Docker Desktop contexts, remote engines and nonstandard service managers are outside the supported discovery model. Socket availability alone cannot establish engine health. Engine data can change between requests. The app cannot guarantee physical allocation or reclaimability.

The next step is an isolated Linux compatibility pass with already-running rootless and system-managed engines, including inactive socket units and native approval cancellation. Local AI model discovery and production cleanup remain separate milestones.
