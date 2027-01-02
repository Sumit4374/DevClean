# Guided cleanup

DevClean helps you decide what to inspect and compare the results of manual changes. It reads metadata and displays instructions. You control any changes through your own tools. The preview cannot establish whether your project will rebuild or whether a folder is safe to remove.

## Review a candidate

1. In **Settings**, approve the project folder and keep at least two scans. Start a scan. For a useful comparison, retain the same roots, approvals, depth, exclusions, protections and inventory settings.
2. Open **Build Artifacts**, **Dependencies** or **Tool Caches**. Select a row to review its evidence, risk and regeneration instructions. Select eligible rows with their checkboxes and open **Cleanup Queue**. A preview covers up to 128 candidates.
3. Choose **Validate cleanup**. Review the validated and rejected groups. Confidence describes classification evidence. Risk describes possible loss. A high-confidence match can still contain important data.
4. Use **Open location** to ask the native file manager to show a validated folder. DevClean repeats validation first. Check the destination and its contents yourself. **Copy path** copies the displayed path. If clipboard access fails, select the path in the fallback field and press Ctrl+C.
5. Read **View regeneration instructions**. Confirm the project's toolchain, lockfiles, build options and any custom files. Preserve source, credentials, signing keys, datasets, model weights, checkpoints and shared stores. Keep uncertain artifacts. Stop active builds before any manual maintenance.
6. Close the preview and retain your queue selection. If you choose to make changes, use your own tools. DevClean never runs displayed commands. A preview expires after five minutes. Revalidate before relying on an old observation.

## What the guidance covers

| Ecosystem | Review |
| --- | --- |
| Node.js | Installed packages can contain edits and local links. Verify the package manager and lockfile. Keep shared stores. Framework caches may contain custom assets. |
| Python | Bytecode and test caches can regenerate. Keep installed environments and editable packages. Preserve the Python version and a verified dependency list. |
| Rust | Check Cargo output for custom binaries and generated data. Rebuild using the original profile, target and features. Keep shared registries and toolchains. |
| Java and JVM | Review Maven and Gradle build outputs, generated sources and custom packaging. Keep shared repositories and project configuration. |
| Go | Project guidance covers Go versions, build tags and targets. Preserve shared module and build caches. DevClean does not infer a cleanup candidate from a Go manifest alone. |
| Android | Gradle project guidance covers module tasks, build variants, SDKs and signing. Preserve keystores and emulator storage. |
| Flutter | Check the target and flavor. Preserve assets, signing keys and package caches. Generic build folders have low confidence. |

## Verify changes

Choose **Rescan and verify** in Cleanup Queue. A completed scan compares the selected paths with the earlier scan. Cancellation or failure leaves the earlier selection available. To compare saved results, open a previous snapshot in **Scan History**, select its candidates in the artifact screens, then choose **Compare saved scans** and select a newer scan.

- **Missing** means the later directory inventory did not observe the artifact. A small file at the same path may be outside the directory index.
- **Changed** includes recreated directories, changed metadata and folders that lost their classification markers.
- **Unchanged** means the recorded evidence matches. The scanner does not compare file contents.
- **Uncertain** means the observation cannot support a reliable figure. Partial results, links and protection can prevent a comparison. An uncertain item makes the combined reduction unavailable.

The observed reduction is the positive difference between the earlier and later selected storage, with increases offsetting decreases. The separate free-space measurement covers the filesystem and can rise or fall for unrelated reasons. Neither establishes causation. Older snapshots without comparison evidence remain readable. If settings changed or history was pruned, start with a fresh baseline.
