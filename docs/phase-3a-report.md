# Phase 3A — Global developer cache and environment discovery

## Status

Implemented in the development tree. Developer Environments lets users discover likely storage locations, approve individual folders and measure their storage in the next scan. The desktop remains read-only. The fixture-only recovery prototype and the SQLite v5 journal retain their existing boundaries.

## What the inventory covers

| Ecosystem | Implemented detectors | Important distinctions |
| --- | --- | --- |
| Node.js | npm, pnpm, Yarn Classic and Berry, Bun, Corepack, Electron, electron-builder, Playwright, Puppeteer, Nx, Turborepo, Next.js and Expo | Shared package stores and browser installations retain separate categories. Framework cache names are hints. |
| Python | pip, uv, Poetry, Conda, pipx, virtualenvwrapper and an active virtualenv | Caches and package stores are separate from installed environments. Editable packages and local source trees may be irreplaceable. |
| JVM | Maven, Gradle, Gradle wrapper distributions, Gradle JDKs, Kotlin, Kotlin/Native, SDKMAN! Java and Kotlin, and JAVA_HOME | Maven repositories can mix downloads and locally installed libraries. The whole repository has high risk. |
| Rust | Cargo registry, crate archives, Git mirrors and checkouts, rustup toolchains | The registry includes its archive directory. Select one of these overlapping locations. Installed toolchains have high risk. |
| Go | Module store and build cache | The module store and compiler output have separate entries. |
| Mobile | Android SDK, AVDs, Android tool and legacy build caches, Flutter SDK cache, Flutter tool cache, Dart pub and Expo | SDK components, Flutter's bundled Dart SDK and emulator disks receive high risk. Android projects can also use the shared Gradle cache. |

The [detection guide](detection.md) lists actual layout rules and overrides. The inventory reports directories and associated storage. It does not enumerate installed package versions or assert that a matching tool is active.

## Discovery and approval

1. The [Rust catalog](../src-tauri/src/environment.rs) checks a bounded set of paths from the desktop environment and known Linux layouts. Discovery probes directory metadata and fixed child names without recursive traversal. A path match gives medium confidence. A corroborating marker raises it to high. Confidence measures identification, while risk describes potential loss.
2. The [desktop commands](../src-tauri/src/desktop.rs) keep the latest discovery observations in memory. The renderer submits an ID and settings generation. The native picker must return the exact discovered path. The [configuration transaction](../src-tauri/src/storage.rs) rechecks the observation and [path policy](../src-tauri/src/policy.rs) before saving the selection. A replacement requires rediscovery and renewed approval.
3. The [Developer Environments view](../src/environments.tsx) displays purpose, evidence, risk, shared status, limitations and restoration guidance before scanning. The user starts a separate scan of **all** approved roots. The view displays allocated and apparent sizes from the selected snapshot, with search and ecosystem and category filters. Missing observations show an explanation instead of a zero.
4. Selections persist in the existing settings JSON and measured inventory in the snapshot JSON. Older records without inventory decode as empty. No migration or dependency change was needed. Scope changes update policy revision. Removing an inventory-only root drops its grant. Removing a label inside an approved parent leaves that parent in scope.

## Accounting and protection

The [scanner](../src-tauri/src/scanner.rs) uses the same traversal and inode accounting for project and environment storage. A selection under an approved root reuses the existing tree. Overlapping inventory selections are rejected. An inventory entry takes its size and evidence from the matching directory node after identity verification. A changed or unobserved location has no measured size. Partial results retain observed bytes and carry a warning.

Allocated bytes use Linux block counts multiplied by 512. Apparent bytes use metadata lengths. Both include directory entries. The first observed hard link receives the charge for a shared inode. Another scan can assign that charge to a different location. Symbolic links are skipped. The dashboard combines exclusive project totals, inventory and remaining storage. An inclusive parent directory still shows the entire subtree in Storage Explorer.

Inventory subtrees are excluded from project artifact detection and cleanup estimates. An older candidate intersecting a current selection is protected. Shared stores have no single project owner. A selected active virtual environment can identify its immediate Python project when the scan finds a conventional venv name, a pyvenv.cfg marker and Python project evidence.

## Desktop capture

![Developer Environments on KDE Plasma Wayland showing seven locations and 44 MiB allocated](phase-3a-inventory.png)

A temporary desktop harness used a synthetic home, isolated XDG directories and the regular settings transaction to seed seven approvals. It opened Developer Environments, requested discovery and started a scan through the actual UI. WebKitGTK captured the rendered window after the scan was saved. The harness used the production scanner, SQLite store and built frontend. The native folder picker was bypassed for the fixture setup.

The saved snapshot contained seven files, 14 directories and seven inventory entries. It recorded **46,137,344 allocated bytes** and **46,138,184 apparent bytes**. The fixture contained Rust registry and toolchain storage, Android emulator data, npm, Gradle, Go build and pip caches. The screenshot shows rounded values.

## Verification

| Check | Result |
| --- | --- |
| Rust tests with desktop features | 79 passed |
| Rust tests with `--no-default-features` | 79 passed |
| Rust formatting and Clippy with warnings denied | Passed in both feature configurations |
| Frontend tests | 20 passed |
| Playwright with Chrome | 3 passed using the existing mocked desktop IPC suite |
| TypeScript and Vite production build | Passed |
| ESLint | Zero errors. Two existing TanStack Virtual warnings in Explorer and Projects. |
| Prettier | Tracked sources and new frontend files passed. The unrestricted workspace check also found a formatting difference in an ignored local `.github/modernize/.runtime/agent-hooks/guardModernizeDelegation.mjs` file. Excluding that file passed. |
| Tauri desktop builds | Debug and optimized builds passed with bundling and signing disabled. |
| Native startup | The optimized application started on KDE Plasma Wayland with fresh XDG directories. SQLite reported schema 5 and zero scans. GTK reported a missing optional appmenu module. |

The [eight Rust integration tests](../src-tauri/tests/environments.rs) use temporary directories and synthetic environment settings. They cover empty discovery, default and custom layouts, disabled caches, duplicate locations, protected and excluded paths, symlink rejection, permission errors, replaced folders, forged observations, partial scans, shared hard links, overlapping scopes, project association and persistence across restart. The [frontend tests](../src/workspace.test.tsx) check explicit discovery, empty results, retry, blocked choices, approval, filtering and scan-derived sizes.

## Limitations

- The desktop process may lack variables set only in a shell. Custom paths stored exclusively in settings files, external SDK locations and uncommon layouts can be missed. A directory name can produce a false positive.
- Inventory is a snapshot. Changes after scanning, shared extents, filesystem compression and mount aliases can affect attribution. Depth, scan limits, exclusions and permissions can leave unobserved storage.
- An existing parent root already covers its descendants. Declining a label leaves that scope intact. An environment approval cannot override a protected or excluded path.
- The native selection dialog for the new command was not exercised interactively. Tests used isolated synthetic directories. No installed tool or user cache was scanned or modified.

## Phase 3B recommendations

Evaluate Docker and Podman separately. Start with explicit opt-in and read-only inventory. Treat socket access as a distinct permission decision. Avoid automatic connections, privilege escalation and direct traversal of engine-owned storage. Test rootless layouts, unavailable engines, shared layers, volumes and ambiguous physical byte counts with isolated fixtures. Keep local AI model management for a separate milestone.
