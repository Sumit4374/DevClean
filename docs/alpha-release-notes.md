# DevClean v0.1.0-alpha.1

DevClean’s first public alpha helps Linux developers see how much disk space their projects, dependencies and build outputs use.

**This release is read-only.** DevClean analyzes storage and validates cleanup previews. It cannot delete files, move files to trash or reclaim space automatically.

## What you can do

- Choose folders in Settings and start a scan when you’re ready. Pause, resume or cancel it from the toolbar.
- Browse the storage map and directory tree, compare projects by ecosystem, or use **Ctrl+K** to search.
- Inspect dependencies, build artifacts, virtual environments and caches. See which items are eligible for review and how to rebuild them.
- Select artifacts in the **Cleanup Queue** and open **Dry-run preview**. DevClean checks current filesystem metadata and protection rules, then shows validated and rejected items separately. Previews expire after five minutes.

## Running the alpha

Use x86-64 Linux 5.8 or later with a graphical session and a working XDG portal file chooser. The release build targets Ubuntu 22.04 with glibc 2.35. The project owner verified installation of the Arch package on Arch Linux with KDE Plasma Wayland.

- **AppImage** — Make the file executable and launch it from a user-owned directory.
- **Debian and Ubuntu** — Install `dev-clean_0.1.0~alpha.1_amd64.deb` with your package manager and launch `devclean`.
- **Arch Linux** — Build `devclean 0.1.0alpha1-1` from the PKGBUILD in the source archive.

For downloaded binaries, keep `SHA256SUMS` beside the packages and run `sha256sum -c SHA256SUMS` before installation. See `packaging/README.md` in the source archive for detailed instructions.

## Limits and feedback

Storage figures are estimates. Shared extents, sparse files, permissions, mount boundaries and concurrent changes can affect them. Detection cannot establish that an artifact is safe to remove. When upgrading, reselect any folders marked for renewed approval and scan again before creating previews.

Settings, scan history and paths stay on your device. When reporting a problem, include your distribution, desktop, package type and a small synthetic example. Redact personal paths and credentials. Follow `SECURITY.md` for private security reports.

DevClean is open source under the MIT license.
