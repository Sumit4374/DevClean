# DevClean

**Read-only Linux alpha candidate · v0.1.0-alpha.1**

DevClean is a local, read-only Linux desktop utility for developers. A workspace can accumulate gigabytes of build output, dependencies and virtual environments. DevClean shows which projects own that space and what it might take to rebuild the artifacts.

**DevClean analyzes storage and validates cleanup previews. It cannot delete files, move them to trash or reclaim space automatically.** Scans start only when you request one.

The screenshots show the current desktop app on KDE Plasma Wayland after a real scan of five synthetic Rust, npm, pnpm, Python and Maven projects.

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
4. Use **Show scan details** for detected storage by risk. Select up to 128 artifacts for the **Cleanup Queue** and choose **Dry-run preview**. DevClean checks the selected folders again and shows validated estimates, rejections and restoration guidance. Plans expire after five minutes. Use **Revalidate** to check again or **Cancel plan** to cancel. Older snapshots without subtree evidence require a new scan. Cleanup execution is unavailable.

When upgrading from Phase 2A, open **Settings**, choose each previously selected folder again and run a new scan. The app keeps older history for browsing. It also requests renewed approval when a directory is replaced or its mount identity changes. A settings conflict reloads the latest configuration for review.

## Storage and privacy

Allocated space uses Linux block counts multiplied by 512. Apparent size sums metadata lengths. Both include directory entries and count hard-linked files once per scan. The scanner follows no symbolic links, avoids nested mounts and reports skipped entries. Nested projects have inclusive totals in the project list. The ecosystem breakdown attributes each entry to its nearest project once and groups multi-ecosystem projects under Mixed. Shared hard-link bytes are excluded from reclaimable estimates.

Snapshots and settings live in the local application data directory under `org.devclean.desktop/devclean.sqlite`. The default retention is 20 snapshots. Paths and metadata are sensitive. DevClean reads directory entries and metadata, never uploads information, and has no account, telemetry, remote code or background scan.

## Current limitations

- This is a metadata walk over a changing filesystem. Results may be partial. Sparse files, shared extents, compressed storage and filesystem snapshots can affect physical space estimates.
- The explorer shows directories and files of at least 64 MiB in pages of 200. Smaller files contribute to direct storage. The scanner limits scope to 32 roots, 250,000 indexed entries and 500,000 distinct hard-linked inodes.
- Detection uses built-in rules. Project-level Git information indicates repository presence. The app does not inspect branches, changes or file contents. A candidate is a heuristic, and estimates do not predict how much space a deletion would free.
- Each scan walks the selected scope again. Incremental indexing, container and AI inventories, community rules, cleanup execution, Windows and macOS are future work.
- Scan depth applies from each approved root to discovery and planning. A directory with more than 100,000 entries cannot supply a complete fingerprint. A preview checks at most 500,000 entries. Linked trees, incomplete evidence and high-risk artifacts contribute zero to plan eligibility.
- Validation records a separate time for each item. Project markers and subtree metadata can change after inspection. See the [Phase 2A.1 report](docs/phase-2a1-report.md).

## Development and contributions

See [CONTRIBUTING.md](CONTRIBUTING.md) for local checks, synthetic fixtures and pull requests. Follow the [code of conduct](CODE_OF_CONDUCT.md) and report vulnerabilities privately. The [roadmap](ROADMAP.md) tracks upcoming work.

The independent Rust library handles traversal, classification and SQLite. Tauri constrains native operations to named commands. React, TypeScript, Tailwind, Base UI, Zustand, TanStack Query and ECharts provide the desktop interface. See the [architecture decision](docs/decisions/0001-desktop.md), [detection notes](docs/detection.md), [security policy](SECURITY.md), [roadmap](ROADMAP.md) and [contributor guide](CONTRIBUTING.md).

Licensed under [MIT](LICENSE). Inter is distributed under the SIL Open Font License.
