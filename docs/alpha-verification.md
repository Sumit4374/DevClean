# Manual verification for v0.1.0-alpha.1

Use a fresh desktop session on a disposable test system. Record the package filename, SHA-256 digest, distribution, kernel, glibc version, desktop, session type and portal backend. Record each check as passed, failed or untested. Use a separate temporary fixture and profile for each package.

## Prepare the test

Follow the [package instructions](../packaging/README.md) to check the archive and install it on an authorized test system. For AppImage, check a normal FUSE launch. Use one shell for the following commands and all launches. Leave your normal desktop session and portal running.

```sh
test_dir=$(mktemp -d)
export XDG_DATA_HOME="$test_dir/data"
export XDG_CONFIG_HOME="$test_dir/config"
export XDG_CACHE_HOME="$test_dir/cache"
export XDG_STATE_HOME="$test_dir/state"
root="$test_dir/workspace"
mkdir -p "$root/orbit/target/debug"
printf '[package]\nname = "orbit"\nversion = "0.1.0"\n' > "$root/orbit/Cargo.toml"
dd if=/dev/zero of="$root/orbit/target/debug/orbit" bs=1M count=2
printf '%s\n' "$root"
sha256sum "$root/orbit/Cargo.toml" "$root/orbit/target/debug/orbit" > "$test_dir/fixture.sha256"
```

The selected folder must be the printed `workspace` directory. Keep the database, test manifest and other application data outside it. Launch `devclean` or the AppImage from this shell. For a menu launch, use a separate disposable desktop profile.

## Native workflow

- [ ] On first launch the sidebar shows **Read-only v0.1.0-alpha.1** and history is empty. No scan starts.
- [ ] In **Settings → Choose folders**, cancel the native dialog. Confirm the root list remains empty. Open it again, navigate to the printed path and confirm only that directory. Compare the full path in Settings before scanning. If it differs, stop and record the mismatch. The toolbar **Scan** button can start scanning immediately after selection, so use Settings for this check.
- [ ] Press **Scan**. Confirm one Rust project called **orbit**, two files and one Cargo build artifact. Check the root and target in **Storage Explorer**. Allocated totals can vary by filesystem.
- [ ] In **Build Artifacts**, select `orbit/target`, open **Review queue (1)** and choose **Dry-run preview**. Confirm **Validated (1)**, the exact path, an observation time, restoration guidance and a read-only estimate. Verify there is no action to delete or trash files.
- [ ] Choose **Cancel plan** and confirm the validated estimate disappears. Choose **Revalidate**. Leave the new preview open for five minutes and confirm **Plan expired** replaces the estimate.
- [ ] Close the preview, switch to light mode and quit. Restart with the same profile. Confirm the theme, root and previous snapshot persist without an automatic scan. Check `sha256sum -c "$test_dir/fixture.sha256"`.
- [ ] Quit again. Rename the synthetic root and create a fresh directory at its original path using the commands below. The original fixture stays intact.
- [ ] Restart and open Settings. Confirm the renewal prompt. A scan with the outdated grant must be blocked. Select the replacement via **Choose folders**, verify the path and confirm the warning clears. Start a new scan and check that the replacement project appears in place of the original.
- [ ] Remove the root in **Settings** and restart. Confirm the root list stays empty and history is still available. Verify the original files using the final command below.

```sh
mv "$root" "$test_dir/original-workspace"
mkdir -p "$root/replacement"
printf '[package]\nname = "replacement"\nversion = "0.1.0"\n' > "$root/replacement/Cargo.toml"
```

After completing the last two checks, verify the original fixture.

```sh
sed "s|$root/|$test_dir/original-workspace/|g" "$test_dir/fixture.sha256" | sha256sum -c -
```

## Platform results

- [ ] Ubuntu 22.04 x86-64 with the Debian package and a working portal. Check dependency resolution, menu entry, restart and removal.
- [ ] Debian 12 x86-64 with the Debian package. Repeat the same checks before claiming Debian support.
- [x] Owner installation check on Arch Linux x86-64 with KDE Plasma Wayland and `devclean 0.1.0alpha1-1`. See the [release report](alpha-release-report.md) for scope.
- [ ] Arch package built from the tagged source. Verify menu launch and removal.
- [ ] Ubuntu 22.04 and Arch Linux with the actual AppImage mounted through FUSE. Check startup, portal access and any Tauri mount warnings.
- [ ] For upgrades, use a disposable copy of an older synthetic database. Check schema 4, retained settings and history, and any required root renewal. Never use a personal database.

Record failures with the step, actual result and a redacted log or screenshot. Keep a separate result for extraction-only launches.
