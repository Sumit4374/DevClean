#!/usr/bin/env bash
# Run from the checkout root after the Tauri deb and appimage build.
set -euo pipefail

version=$(node -p "require('./package.json').version")
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+-alpha\.[0-9]+$ ]]; then
  echo "Expected an alpha version, got $version" >&2
  exit 1
fi
debian_version="${version%%-*}~${version#*-}"
bundle=src-tauri/target/release/bundle
raw="$bundle/deb/DevClean_${version}_amd64.deb"
image="DevClean_${version}_amd64.AppImage"
deb="dev-clean_${debian_version}_amd64.deb"
output=src-tauri/target/release/candidates
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

# Tauri uses the application semver in the control file. Debian interprets
# the hyphen as a revision, so rewrite only the package version.
test "$(dpkg-deb -f "$raw" Package)" = dev-clean
test "$(dpkg-deb -f "$raw" Version)" = "$version"
test "$(dpkg-deb -f "$raw" Architecture)" = amd64
dpkg-deb --raw-extract "$raw" "$work/staging"
sed -i "s/^Version: .*/Version: $debian_version/" "$work/staging/DEBIAN/control"
dpkg-deb --root-owner-group --build "$work/staging" "$work/$deb"
actual=$(dpkg-deb -f "$work/$deb" Version)
test "$actual" = "$debian_version"
dpkg --compare-versions "$actual" lt "${version%%-*}"
dpkg-deb --extract "$work/$deb" "$work/debian"
cmp "$work/staging/usr/bin/devclean" "$work/debian/usr/bin/devclean"
cp "$bundle/appimage/$image" "$work/$image"
chmod +x "$work/$image"
(cd "$work" && "./$image" --appimage-extract > /dev/null)

for root in "$work/debian" "$work/squashfs-root"; do
  test -x "$root/usr/bin/devclean"
  desktop-file-validate "$root/usr/share/applications/DevClean.desktop"
  cmp src-tauri/icons/icon.png "$root/usr/share/icons/hicolor/512x512/apps/devclean.png"
  required=$(readelf --version-info "$root/usr/bin/devclean" |
    sed -n 's/.*Name: GLIBC_\([0-9.]*\).*/\1/p' | sort -V | tail -1)
  test -n "$required"
  echo "$root requires glibc $required"
  if [[ -n ${MAX_GLIBC:-} ]]; then
    if ! dpkg --compare-versions "$required" le "$MAX_GLIBC"; then
      echo "glibc $required exceeds release baseline $MAX_GLIBC" >&2
      exit 1
    fi
  fi
done
test -x "$work/squashfs-root/AppRun"
cmp LICENSE "$work/debian/usr/share/doc/dev-clean/copyright"
cmp LICENSE "$work/squashfs-root/usr/share/doc/devclean/LICENSE"
font_license=node_modules/@fontsource-variable/inter/LICENSE
cmp "$font_license" "$work/debian/usr/share/doc/dev-clean/Inter-OFL.txt"
cmp "$font_license" "$work/squashfs-root/usr/share/doc/devclean/Inter-OFL.txt"
(cd "$work/debian" && md5sum -c ../staging/DEBIAN/md5sums)
mkdir -p "$output"
cp "$work/$deb" "$work/$image" "$output/"
cd "$output"
sha256sum "$deb" "$image" > SHA256SUMS
sha256sum -c SHA256SUMS
