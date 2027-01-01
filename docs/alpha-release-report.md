# DevClean v0.1.0-alpha.1 — Final Linux release verification

## Readiness

**The source candidate is ready for owner-approved tagging.** The owner verified the Arch installation. Public binaries still require the hosted build and target-system tests. The local Debian and AppImage binaries exceed the Ubuntu 22.04 baseline and must stay local.

The application analyzes storage and validates read-only previews. It cannot delete files, move files to trash or automatically reclaim storage. There is no startup scan. No repository, tag, release or package was published. Phase 2B requires separate approval and safety review.

## Owner installation verification

**Passed by the project owner.** The owner confirmed that the installed application works. The test host runs Arch Linux x86-64 with KDE Plasma Wayland. The local package database identifies the installed package as `devclean 0.1.0alpha1-1`. The platform and package details come from the host checks.

The installed `/usr/bin/devclean` matches the executable in the rebuilt Arch archive byte-for-byte. Its SHA-256 is `f6c08d5af8b0368303eeebe0ac98a28582f2d20b8cfbf3c741d1bd79d751624d`. The installed desktop entry, icon and MIT license also match the source. The rebuilt archive includes an additional Inter font license. The owner’s result covers the installed app.

`pacman -Qk devclean` reported all 14 installed paths present. The deeper `pacman -Qkk` check reported ownership differences for all 14 paths. The sandbox exposes both system files and the installed package with UID and GID 65534. Confirm ownership on the host outside the sandbox before treating this as a packaging fault. No ownership changes were made.

## Completed work

- Corrected Debian ordering in [the preparation script](../packaging/prepare-linux.sh). The final archive contains `Version: 0.1.0~alpha.1`. Debian's `dpkg --compare-versions` confirmed it sorts after `0.1.0~alpha.0` and before both `0.1.0~alpha.2` and `0.1.0`. The original Tauri archive used `0.1.0-alpha.1`, which sorts after `0.1.0`.
- Used Debian 12's dpkg and dpkg-deb 1.21.23 from a temporary extraction on Arch. Verified the dpkg and libselinux1 downloads against Debian's SHA-256 values. No installation or system configuration changes were needed. [dpkg](https://packages.debian.org/bookworm/amd64/dpkg/download) · [libselinux1](https://packages.debian.org/bookworm/amd64/libselinux1/download)
- Checked the bundled frontend version and compared all four current screenshots byte-for-byte with the native captures. Reviewed the release notes, README, package instructions, project license and version labels. The desktop build requires Rust 1.94 or newer because the locked dialog and filesystem plugins require it. The core declares Rust 1.92.
- Added the [manual verification checklist](alpha-verification.md) and [installation and FUSE instructions](../packaging/README.md). The checklist separates native selection, scan, preview, restart, root replacement, reapproval and removal.
- Matched the version in package.json, Cargo.toml, Cargo.lock, Tauri and the sidebar. The GitHub tag adds the prefix `v`. Arch uses `0.1.0alpha1-1` and `vercmp` confirmed it sorts before `0.1.0`.
- Fixed the sidebar version wrap and compact toolbar layout. Added clearer empty, cancellation, reapproval and read-only messages. Explorer errors now take precedence over an empty-folder message.
- Project details and the queue use the same sum of candidate eligibility. The browser regression sets observed storage to 4 KiB and eligible storage to zero. It checks the project estimate and keyboard navigation at the minimum 920 × 620 window size.
- Added the [packaging guide](../packaging/README.md), [Arch recipe](../packaging/arch/PKGBUILD), [release notes](alpha-release-notes.md), [contribution guide](../CONTRIBUTING.md), [code of conduct](../CODE_OF_CONDUCT.md), three issue templates and a pull request template. Updated the README, changelog, roadmap and security guidance.

## Native verification

Arch Linux, KDE Plasma Wayland, x86-64. The runs used `GDK_BACKEND=wayland` with DISPLAY unset and separate temporary XDG data, config, cache and state directories. The final rebuild repeated startup checks on all three packages. The workflow and migration results below come from Phase 2A.2. A temporary Tauri test build used the production web assets and command handlers with a WebKit driver to operate the UI and capture screenshots. The automated scans used grants for synthetic roots created through the Rust configuration API. Native chooser testing used a separate profile.

| Check | Result |
| --- | --- |
| Launch | All three packages opened and initialized SQLite schema 4 with zero scans. GTK reported a missing optional appmenu module. |
| Native selection | The KDE chooser opened and returned one grant. The path differed from the requested temporary workspace. The driver stopped without scanning that path. Exact selection remains unverified. |
| Reapproval | An upgraded v3 profile showed the renewal prompt in Settings. The frontend regression and Rust tests cover approval updates. Manual renewal through the chooser remains open. |
| Scan and discovery | 15 files, 22 directories, five projects, four ecosystems and five detected artifacts. The [dashboard](alpha/scan.png) showed 74.04 MiB scanned and 58 MiB eligible before validation. |
| Storage Explorer | The [expanded tree and treemap](alpha/explorer.png) displayed the synthetic workspace. The Projects view showed the Rust and Python projects. |
| Controls | On 200,000 empty files, the backend acknowledged pause, resume and cancellation. History stayed empty. An earlier slower attempt finished before cancellation, so the retry sent the controls as soon as they became enabled. |
| Preview | The [Cargo target preview](alpha/preview.png) validated 28 MiB and showed the observation time. Cancellation and revalidation passed. |
| Expiration | After 302 seconds the preview displayed “Plan expired” and hid the validated estimate. |
| Theme, restart and root removal | The [light theme](alpha/light.png), history and root persisted on restart. Removing the root in Settings left the configured root list empty. |
| Database upgrades | The packaged Arch executable migrated separate schema 1, 2 and 3 databases to schema 4. The synthetic root and retention setting of 12 survived. The migration smoke tests used configuration records without historical scans. Rust fixtures cover legacy history. |

The screenshot fixture contained a Cargo target, npm dependencies, a pnpm-style dependency symlink, a Python virtual environment and a Maven target. The five artifact sizes were 28, 18, 8, 8 and 12 MiB respectively. The screenshots are WebKit captures of the actual window content at 1320 × 860.

## Packaging and installation

| Package | Build and inspection | Startup |
| --- | --- | --- |
| AppImage | Tauri bundled the release binary with LinuxDeploy. Extracted the actual image and checked the desktop entry, icon and licenses. | `APPIMAGE_EXTRACT_AND_RUN=1` passed. No `/dev/fuse` was available. |
| Debian | Repacked `dev-clean` for amd64 with version `0.1.0~alpha.1` and root-owned archive entries. All six payload checksums passed. The desktop entry, icon and licenses passed validation. | Extracted `usr/bin/devclean` launched on Arch. |
| Arch | `makepkg --dir packaging/arch` built from a temporary checkout with frozen pnpm dependencies. `pacman -Qip` confirmed metadata. The desktop entry, icon and MIT license passed checks. | Extracted `usr/bin/devclean` launched on Arch. |

The initial Arch build failed to link SQLite with GCC LTO enabled. Disabling LTO for the recipe resolved it. The AppImage rebuild succeeded after restoring the packaging helper cache. Tauri logged an AppImage detection warning in extraction mode. Its Linux check expects the executable under a temporary `.mount_` directory. The host lacked FUSE, so a mounted launch remains outstanding.

The automated Debian and Arch tests used temporary extraction. The owner separately verified the installed Arch application. Debian installation, menu launch and package removal remain open. All three rebuilt archives contain the MIT license and the Inter SIL Open Font License 1.1, verified against the source and installed font package.

## Compatibility and release baseline

The local build host uses glibc 2.44. Both packaged executables reference GLIBC_2.39, including a weak version reference. The release check conservatively uses the highest referenced version. Running the script with `MAX_GLIBC=2.35` correctly rejected the local build before staging files. The workflow builds on Ubuntu 22.04 x86-64 and enforces that ceiling. Actual Ubuntu builds and compatibility with Debian 12 remain unverified. [Tauri Linux baseline guidance](https://v2.tauri.app/distribute/appimage/)

The application needs Linux 5.8 or later for root mount identity, a graphical session and a working XDG portal backend. Debian metadata declares GTK 3, WebKitGTK 4.1 and xdg-desktop-portal. The desktop executable also links libsoup 3. Verify dependency resolution and startup on the target distribution.

### Local artifacts

These unsigned files are ignored by Git. The hashes identify the local builds only. Both prepared files passed `sha256sum -c SHA256SUMS` in the candidates directory. The raw Debian file under `bundle/deb` is intermediate output.

```text
3142b52979d4c27c1254202231c08ba10a300d639ef6289453c32a1772fcfbb8  src-tauri/target/release/candidates/DevClean_0.1.0-alpha.1_amd64.AppImage
cb201368f06fb2f51af70474e6a3e9b707399c220a216228caae0e9ca665e512  src-tauri/target/release/candidates/dev-clean_0.1.0~alpha.1_amd64.deb
da856532a1e5ce4520d7f70c44321bb8ae4db2c03cd744a6f5cecf41c147be6e  packaging/arch/devclean-0.1.0alpha1-1-x86_64.pkg.tar.zst
```

## Final checks and CI

| Check | Local result |
| --- | --- |
| Frozen pnpm install | Passed in the Arch build checkout during package preparation |
| Prettier, TypeScript, production Vite build | Passed |
| ESLint | Zero errors, two existing TanStack Virtual compatibility warnings in Explorer and Projects |
| Vitest | 15 passed |
| Playwright with Chrome and mocked native IPC | 3 passed |
| Rust formatting and Clippy with and without desktop features | Passed with warnings denied |
| Rust tests with desktop features | 54 passed |
| Rust tests without default features | 54 passed |
| Tauri debug and release builds | Passed locally |
| GitHub Actions | Workflow YAML and shell syntax checked locally. The tag check accepted `v0.1.0-alpha.1` and rejected a missing prefix, a different alpha and the stable version. Hosted runs remain unverified. |

The [Linux workflow](../.github/workflows/ci.yml) runs on branch pushes, pull requests and manual dispatch. It checks frozen pnpm dependencies, locked Cargo metadata, frontend, Rust and desktop builds. The [tag workflow](../.github/workflows/release.yml) calls those checks once for alpha tags. It compares the tag against package.json, Tauri and Cargo before packaging. Both workflows use read-only repository permissions. The release job uploads only the two verified candidate files and SHA256SUMS as `devclean-v0.1.0-alpha.1-linux-x86_64` for seven days. Publication requires explicit owner approval.

## Repository review

Reviewed the tracked files and untracked release additions for generated output, private paths, credential patterns and unexpected binaries. The only home-directory path found was a synthetic Rust test case. The current screenshots use synthetic projects. Two older tracked screenshots in `docs/` show v0.1.0 and are outside the alpha set. The README uses only `docs/alpha/`.

Git ignores build outputs, package archives, local caches, dependencies, test results, environment files and SQLite data. The release commit includes the two lockfiles, packaging recipes and four current screenshots. Keep the generated archives and checksum manifests outside Git.

## Remaining checks and limitations

1. Select an exact synthetic root through the native chooser, remove it, replace the directory and confirm that renewed approval works. Check the selected path before starting a scan.
2. Test the actual CI artifacts on clean Ubuntu and Debian systems. Verify installation, menu launch, portal selection, restart, upgrade and removal. Test a FUSE-mounted AppImage and check for mount warnings. On Arch, verify menu launch and removal of the rebuilt package.
3. Verify the hosted workflow, glibc ceiling and checksums on the tagged commit. Use the Ubuntu-built candidates for the prerelease. The public binaries are unsigned.

The scanner observes a changing filesystem. Permissions, exclusions, depth limits, links and mount boundaries can produce partial results. Shared extents and compression affect physical allocation. Metadata checks cannot prove that generated files are replaceable or remain unchanged. Plans expire after five minutes. Local history contains paths and metadata. See the [security policy](../SECURITY.md) and [hardening report](phase-2a1-report.md).

## Owner-only publication procedure

Run the following commands in Bash after explicit owner approval. The prepared changes are in the working tree on `master`. This checkout has no Git remote. Use the intended existing GitHub repository and an authenticated GitHub CLI. A public tag can expose workflow artifacts.

```sh
git status --short
gh auth status
read -r -p "GitHub repository (OWNER/REPO) " REPO
gh repo view "$REPO"
git remote add origin "https://github.com/$REPO.git"
git remote -v
```

Review and stage the release files. Check the staged diff before committing.

```sh
git add -- .github .gitignore .prettierignore AGENTS.md CHANGELOG.md CODE_OF_CONDUCT.md \
  CONTRIBUTING.md README.md ROADMAP.md SECURITY.md docs/alpha docs/alpha-release-notes.md \
  docs/alpha-release-report.md docs/alpha-verification.md package.json packaging/README.md \
  packaging/prepare-linux.sh packaging/arch/PKGBUILD packaging/arch/devclean.desktop \
  src-tauri/Cargo.lock src-tauri/Cargo.toml src-tauri/tauri.conf.json \
  src/app.tsx src/cleanup.tsx src/explorer.tsx src/model.ts src/projects.tsx src/state.ts \
  src/style.css tests/desktop.spec.ts
git diff --cached --check
git diff --cached --stat
git diff --cached
```

After reviewing the staged changes, commit and push the branch.

```sh
git commit -m "Prepare DevClean v0.1.0-alpha.1"
git push -u origin HEAD
gh run list -R "$REPO" --workflow ci.yml --commit "$(git rev-parse HEAD)"
```

After the branch checks pass, tag the reviewed commit and push the tag.

```sh
test -z "$(git status --porcelain)"
git tag -a v0.1.0-alpha.1 -m "DevClean v0.1.0-alpha.1"
git push origin refs/tags/v0.1.0-alpha.1
COMMIT=$(git rev-parse "v0.1.0-alpha.1^{commit}")
gh run list -R "$REPO" --workflow release.yml --commit "$COMMIT" --branch v0.1.0-alpha.1
```

Wait for the tag run to appear. Download the successful run into a fresh directory and check its commit and digests.

```sh
RUN_ID=$(gh run list -R "$REPO" --workflow release.yml --commit "$COMMIT" --branch v0.1.0-alpha.1 \
  --limit 1 --json databaseId --jq '.[0].databaseId')
test -n "$RUN_ID"
gh run watch -R "$REPO" "$RUN_ID" --exit-status
test "$(gh run view -R "$REPO" "$RUN_ID" --json headSha --jq .headSha)" = "$COMMIT"
CANDIDATES=$(mktemp -d)
gh run download -R "$REPO" "$RUN_ID" --name devclean-v0.1.0-alpha.1-linux-x86_64 --dir "$CANDIDATES"
(cd "$CANDIDATES" && sha256sum -c SHA256SUMS)
```

Complete the [manual checklist](alpha-verification.md) on those exact files. Stop if a check fails. The Arch recipe ships with the source. After owner approval of the verified assets, publish the first prerelease and inspect its listing.

```sh
(cd "$CANDIDATES" && sha256sum -c SHA256SUMS)
gh release create -R "$REPO" v0.1.0-alpha.1 --verify-tag --prerelease \
  --title "DevClean v0.1.0-alpha.1" --notes-file docs/alpha-release-notes.md \
  "$CANDIDATES/dev-clean_0.1.0~alpha.1_amd64.deb" \
  "$CANDIDATES/DevClean_0.1.0-alpha.1_amd64.AppImage" "$CANDIDATES/SHA256SUMS"
gh release view -R "$REPO" v0.1.0-alpha.1
```

[GitHub CLI release options](https://cli.github.com/manual/gh_release_create) · [Tauri AppImage compatibility](https://v2.tauri.app/distribute/appimage/) · [Debian version rules](https://www.debian.org/doc/debian-policy/ch-controlfields.html#version)
