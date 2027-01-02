# DevClean

**Read-only Linux alpha candidate · v0.1.0-alpha.1**

DevClean is a local developer storage analyzer and guided cleanup assistant for Linux. It shows how much storage projects, shared dependency stores, build caches and installed toolchains use. It explains the evidence for each match and how to regenerate build outputs.

**DevClean analyzes storage and validates cleanup previews. It cannot delete files, move them to trash or reclaim space automatically.** Scans start only when you request one.

The alpha screenshots show KDE Plasma Wayland after a scan of five synthetic Rust, npm, pnpm, Python and Maven projects. The [Developer Environments screenshot](docs/phase-3a-inventory.png) shows a separate synthetic scan from the [Phase 3A development build](docs/phase-3a-report.md).

![Dashboard showing five projects and 74.04 MiB scanned](docs/alpha/scan.png)

![Read-only preview validating a 28 MiB Cargo target](docs/alpha/preview.png)

[Storage Explorer](docs/alpha/explorer.png) · [Light theme](docs/alpha/light.png) · [Release verification](docs/alpha-release-report.md) · [Manual checklist](docs/alpha-verification.md)

## Linux installation

The alpha targets x86-64 Linux 5.8 or newer with openat2 and statx mount IDs. Use a graphical session with the XDG desktop portal and a file chooser backend such as xdg-desktop-portal-kde or xdg-desktop-portal-gtk. Arch Linux with KDE Plasma Wayland is the reference desktop. The release workflow targets Ubuntu 22.04 and glibc 2.35. Debian and Ubuntu packages require GTK 3, WebKitGTK 4.1 and libsoup 3. Check the [release report](docs/alpha-release-report.md) for tested combinations.

The alpha is unpublished. Build from source below or use the [packaging guide](packaging/README.md) for local AppImage, Debian and Arch builds, startup and removal.

## Build from source

Desktop development requires pkg-config, a C compiler, Rust 1.94+, Node 24.15+ or 26, and pnpm 12.29.0. The Rust core declares 1.92 as its minimum. SQLite is bundled. Install the development libraries for your distribution using the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

For a self-contained local debug build with bundled web assets, use `pnpm tauri build --debug --no-bundle` and launch `src-tauri/target/debug/devclean`. The Vite server alone cannot access the native scanner.

## Getting started

1. Choose one or more folders in **Settings**. Check the full paths there before scanning. The top **Scan** button opens the native chooser when the list is empty and starts a scan after selection. Use **Settings** to remove a scan root.
2. Start the scan. Pause, resume or cancel from the toolbar. A cancelled scan leaves the previous snapshot available.
3. Explore folders by size, expand the tree, or use Ctrl+K to search. Select a project to inspect its dependencies and builds. Settings controls theme, units, scope, depth, workers, exclusion globs and history retention.
4. Use **Show scan details** for detected storage by risk. Select up to 128 artifacts for the **Cleanup Queue** and choose **Validate cleanup**. Review the evidence, regeneration instructions and rejected paths. Previews expire after five minutes. Use **Revalidate** to check again or **Cancel plan** to cancel.
5. Use **Open location** or **Copy path** from a validated preview. If you make changes yourself, keep your selection and choose **Rescan and verify**. Keep at least two scans in Settings. The comparison shows changes in observed storage and a separate filesystem free-space measurement.

When upgrading from Phase 2A, open **Settings**, choose each previously selected folder again and run a new scan. The app keeps older history for browsing. It also requests renewed approval when a directory is replaced or its mount identity changes. A settings conflict reloads the latest configuration for review.

## Developer Environments

1. Open **Developer Environments** and select **Discover locations**. DevClean checks known directory names and environment settings for Node.js, Python, JVM, Rust, Go and mobile development tools. Discovery leaves scan scope unchanged.
2. Expand **Detection and restoration guidance** to see why a location matched and what may depend on it. Select **Choose folder** and confirm the exact directory in the native picker. A location already inside a scan root gets its own inventory entry within that root.
3. Select **Scan all approved roots**. This includes existing project folders. Search by tool or path, filter by ecosystem or category, or choose **Explore** to inspect an observed directory. The breakdown covers the selected snapshot.
4. Use **Remove from inventory** to drop a location. This also removes a root added solely for that location. An independently approved parent stays in scope. Previously saved observations remain in history.

The [detection guide](docs/detection.md) lists supported layouts and overrides. Installed environments, SDKs, toolchains and emulator disks can contain important local data. All environment inventory stays outside cleanup previews and estimates.

## Containers

Open **Containers** to check standard local Docker and Podman sockets, including rootless installations. **Check sockets** reads metadata only. Select an endpoint and choose **Refresh inventory**. Confirm the exact socket in the native dialog. Engine socket access can grant broad privileges. Only approve an engine you trust.

The view shows images, containers, volumes and available build cache records. Search, filter by classification, sort by size and open a resource for details. Engine estimates can overlap with other resources and filesystem scans. DevClean displays them separately. Unreferenced volumes can still contain important data.

Inventory is held in memory until the app closes. The [Phase 3B report](docs/phase-3b-report.md) describes the supported APIs, limitations and [synthetic desktop example](docs/phase-3b-overview.png).

## AI Models

Open **AI Models** and select **Discover libraries** to check known local model and dataset directories. Confirm each folder in the native picker. For a custom library, select **Custom models** or **LM Studio** and choose **Choose model folder**. **Refresh all approved roots** starts a regular scan that includes your other approved folders.

Search names and revisions, filter by format or ecosystem, and open a record to see its logical size and shared storage. The overview charges shared inodes once. Model storage stays outside cleanup previews and estimates. The [Phase 3C report](docs/phase-3c-report.md) lists supported paths and includes [desktop captures](docs/phase-3c-overview.png).

## Guided cleanup and recovery tests

The [guided cleanup guide](docs/guided-cleanup.md) covers artifact risks, manual review, saved scan comparisons and partial results. The [Phase 4B report](docs/phase-4b-report.md) includes native screenshots and verification results. A reduction in observed storage does not establish what caused it or how much disk space became available.

The regular desktop displays read-only Cleanup History. A separate Rust unit-test desktop creates two synthetic Cargo projects and supports native confirmation, same-filesystem quarantine and restoration. Closing the test discards its temporary workspace. Quarantine keeps the data on disk.

The [Phase 4A report](docs/phase-4a-report.md) includes the test command, native screenshots and the source replacement race that blocks production execution.

## Storage and privacy

Allocated space uses Linux block counts multiplied by 512. Apparent size sums metadata lengths. Both include directory entries and count hard-linked files once per scan. The scanner follows no symbolic links, avoids nested mounts and reports skipped entries. Nested projects have inclusive totals in the project list. The ecosystem breakdown attributes each entry to its nearest project once and groups multi-ecosystem projects under Mixed. Shared hard-link bytes are excluded from reclaimable estimates.

Snapshots and settings live in the local application data directory under `org.devclean.desktop/devclean.sqlite`. The default retention is 20 snapshots. Paths and metadata are sensitive. DevClean reads directory entries and metadata, never uploads information, and has no account, telemetry, remote code or background scan. Discovery checks a finite list of paths only when requested. It reads no tool configuration files and runs no package managers.

## Current limitations

- This is a metadata walk over a changing filesystem. Results may be partial. Sparse files, shared extents, compressed storage and filesystem snapshots can affect physical space estimates.
- The explorer shows directories and files of at least 64 MiB in pages of 200. Smaller files contribute to direct storage. The scanner limits scope to 32 roots, 250,000 indexed entries and 500,000 distinct hard-linked inodes.
- Detection uses built-in rules. Project-level Git information indicates repository presence. The app does not inspect branches, changes or file contents. A candidate is a heuristic, and estimates do not predict how much space a deletion would free.
- A tool can use a custom path visible only to a shell or configuration file. The desktop sees its own environment. Directory matches can be stale or ambiguous. Overlapping inventory locations require a choice of one folder.
- Container discovery uses standard Linux Unix sockets. Custom and remote endpoints are outside its scope. Podman build cache and some engine totals may be unavailable.
- Model identification uses filenames and local layouts. Only bounded Ollama manifests are parsed after approval. DevClean never loads weights or connects to an inference server. The system Ollama library under `/usr` is protected.
- Each scan walks the selected scope again. Incremental indexing, community rules, cleanup execution, Windows and macOS are future work.
- Scan depth applies from each approved root to discovery and planning. A directory with more than 100,000 entries cannot supply a complete fingerprint. A preview checks at most 500,000 entries. Linked trees, incomplete evidence and high-risk artifacts contribute zero to plan eligibility.
- Validation records a separate time for each item. Project markers and subtree metadata can change after inspection. See the [Phase 2A.1 report](docs/phase-2a1-report.md).

## Development and contributions

See [CONTRIBUTING.md](CONTRIBUTING.md) for local checks, synthetic fixtures and pull requests. Follow the [code of conduct](CODE_OF_CONDUCT.md) and report vulnerabilities privately. The [roadmap](ROADMAP.md) tracks upcoming work.

The independent Rust library handles traversal, classification and SQLite. Tauri constrains native operations to named commands. React, TypeScript, Tailwind, Base UI, Zustand, TanStack Query and ECharts provide the desktop interface. See the [architecture decision](docs/decisions/0001-desktop.md), [detection notes](docs/detection.md), [security policy](SECURITY.md), [roadmap](ROADMAP.md) and [contributor guide](CONTRIBUTING.md).

Licensed under [MIT](LICENSE). Inter is distributed under the SIL Open Font License.
