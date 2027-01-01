# Linux packaging

These instructions use the v0.1.0-alpha.1 checkout on x86-64. See the [release report](../docs/alpha-release-report.md) for verification status. Produce local candidates as a regular user. The application itself runs without elevated privileges.

Use Linux 5.8 or newer with a graphical session, GTK 3, WebKitGTK 4.1, libsoup 3, xdg-desktop-portal and a working desktop portal backend. For desktop builds, install the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/), Rust 1.94 or later, Node 24.15+ or 26 and pnpm 12.29.0. Use a clean checkout with both lockfiles.

Build release candidates on Ubuntu 22.04 x86-64 with glibc 2.35. The [AppImage guide](https://v2.tauri.app/distribute/appimage/) explains the baseline constraint. Newer Arch builds can require newer glibc symbols. Use the Ubuntu-built files for distribution and verify them on each target system.

## AppImage and Debian

The preparation script requires Bash, dpkg, dpkg-deb, desktop-file-utils and binutils. From the repository root, run the following commands. Tauri downloads packaging helpers for the AppImage. On a build host without FUSE, set `APPIMAGE_EXTRACT_AND_RUN=1` for the Tauri build command.

```sh
pnpm install --frozen-lockfile
pnpm tauri build --ci --no-sign --bundles deb,appimage
MAX_GLIBC=2.35 bash packaging/prepare-linux.sh
cd src-tauri/target/release/candidates
sha256sum -c SHA256SUMS
```

Only use the prepared packages in `candidates`. The script rewrites the Debian control version, verifies ordering, checks the embedded application binaries against the glibc ceiling, compares icons and license files, and writes SHA-256 digests. For local testing on a newer machine, omit `MAX_GLIBC` and keep the artifacts local. The raw Tauri output under `bundle/deb` still uses the application version.

### AppImage

Keep the file in a user-owned directory. For the normal launch test, use a machine with a working FUSE runtime and access to `/dev/fuse`. Check the digest before making the file executable. Use a fresh profile from the [manual checklist](../docs/alpha-verification.md).

```sh
test -c /dev/fuse
test -r /dev/fuse
test -w /dev/fuse
chmod +x DevClean_0.1.0-alpha.1_amd64.AppImage
env -u APPIMAGE_EXTRACT_AND_RUN ./DevClean_0.1.0-alpha.1_amd64.AppImage
```

While the app is open, run `findmnt -rn -o TARGET,FSTYPE | grep '/.mount_'` in a second terminal and confirm the DevClean mount. Complete the native workflow and check that the mount disappears after exit. Record errors or warnings.

For a system without FUSE, use `APPIMAGE_EXTRACT_AND_RUN=1 ./DevClean_0.1.0-alpha.1_amd64.AppImage`. Tauri can warn about the extracted executable path because it expects a mounted AppImage. The image includes a desktop entry and icon. Menu integration depends on your desktop's AppImage integration tool. To uninstall, remove the AppImage and any launcher you created.

### Debian and Ubuntu

Use an authorized, disposable test system. From the directory containing the downloaded candidates, verify the checksums and package metadata. The Debian package is `dev-clean` and the executable is `devclean`. Debian uses a tilde to order the prerelease before the stable version. The UI still displays `0.1.0-alpha.1`. [Debian version policy](https://www.debian.org/doc/debian-policy/ch-controlfields.html#version)

```sh
sha256sum -c SHA256SUMS
deb=./dev-clean_0.1.0~alpha.1_amd64.deb
dpkg-deb -f "$deb" Package Version Architecture Depends
version=$(dpkg-deb -f "$deb" Version)
test "$version" = '0.1.0~alpha.1'
dpkg --compare-versions "$version" lt 0.1.0
sudo apt install "$deb"
dpkg-query -W dev-clean
dpkg -V dev-clean
desktop-file-validate /usr/share/applications/DevClean.desktop
test -s /usr/share/icons/hicolor/512x512/apps/devclean.png
devclean
```

Launch from the Development menu and complete the [manual checks](../docs/alpha-verification.md). After exit, use `sudo apt remove dev-clean` and confirm the executable and desktop entry are gone. Check that `dpkg-query -W dev-clean` no longer reports an installed package.

## Arch Linux

Use a checkout with `base-devel`, `rust`, `nodejs`, `pnpm`, `pkgconf` and the dependencies listed in [PKGBUILD](arch/PKGBUILD). This recipe builds the surrounding checkout. Keep it in `packaging/arch` and run from the repository root.

```sh
makepkg --dir packaging/arch
pacman -Qip packaging/arch/devclean-0.1.0alpha1-1-x86_64.pkg.tar.zst
```

The package uses `0.1.0alpha1-1` because Arch reserves hyphens for the package release number. The app still displays `0.1.0-alpha.1`. The recipe disables GCC LTO for compatibility with the bundled SQLite build. It includes the icon, desktop entry and MIT and Inter licenses.

To install and start it on an authorized test system, run the following commands. To uninstall, use `sudo pacman -R devclean`.

```sh
sudo pacman -U packaging/arch/devclean-0.1.0alpha1-1-x86_64.pkg.tar.zst
pacman -Q devclean
pacman -Qkk devclean
desktop-file-validate /usr/share/applications/devclean.desktop
test -s /usr/share/icons/hicolor/512x512/apps/devclean.png
devclean
```

Check the Development menu and complete the native checklist. After removal, verify that `pacman -Q devclean` reports the package is absent and the executable and desktop entry are gone.

## Local data and verification

Removing the application leaves local history and settings in `$XDG_DATA_HOME/org.devclean.desktop/devclean.sqlite` or the corresponding directory under `~/.local/share`. Package removal does not remove scanned projects.

For a clean smoke test, start with a fresh temporary directory and set XDG data, config, cache and state directories inside it. Verify that no scan starts on launch, select a synthetic project through the native picker, then test scanning, preview and settings persistence. For release candidates, compare the archive digests against the supplied manifest using `sha256sum -c SHA256SUMS` before testing.
