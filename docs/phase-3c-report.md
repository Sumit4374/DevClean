# Phase 3C — Local AI model storage

## Implementation

**AI Models** adds explicit discovery and native approval for local model libraries. It shows observed allocation and apparent size by ecosystem, with a separate accounting of exclusive, shared and unattributed bytes. Search covers names, paths, tags, revisions and classifications. Filters cover ecosystem and format. The list sorts by allocated size, logical size or name and renders 50 records per page.

Use **Discover libraries** to check known paths. Select a discovered folder in the native picker or use **Choose model folder** for custom models or LM Studio. **Refresh all approved roots** starts the ordinary scan session. The scan includes every approved root. A cancelled scan leaves the last completed observation available.

## Supported layouts

The default cache base is `XDG_CACHE_HOME` or `~/.cache`. Discovery reads only allowlisted settings from the desktop process. It checks directories and fixed marker names without walking unapproved libraries.

| Ecosystem | Discovery and interpretation |
| --- | --- |
| Ollama | `OLLAMA_MODELS` or `~/.ollama/models`. Tags come from the manifest path. Layer and configuration digests identify local blobs. The standard Linux service path `/usr/share/ollama/.ollama/models` is protected by the existing system policy. |
| Hugging Face Hub | `HF_HUB_CACHE`, legacy `HUGGINGFACE_HUB_CACHE` or `HF_HOME/hub`. The default HF home is `huggingface` below the cache base. Model and dataset repositories use snapshot directories and sibling blobs. |
| Transformers and datasets | `TRANSFORMERS_CACHE` or `HF_HOME/transformers` for legacy cache layouts. `HF_DATASETS_CACHE` or `HF_HOME/datasets` for dataset storage. Identical Hub and Transformers paths appear once. |
| LM Studio | `~/.lmstudio/models`, legacy `~/.cache/lm-studio/models` or a custom folder. Recognized files include GGUF downloads. |
| PyTorch | `TORCH_HOME/hub` or `torch/hub` under the cache base. Checkpoint filenames and framework cache entries are distinguished. |
| TensorFlow and Keras | `models` and `datasets` under `KERAS_HOME` or `~/.keras`. Keras, HDF5 and TensorFlow checkpoint filenames provide hints. |
| Custom models | A folder chosen in the native picker. Recognized files are classified as custom checkpoints. Other files are grouped as unknown storage. |

The layout rules use the [Ollama FAQ](https://docs.ollama.com/faq), [Hugging Face cache guide](https://huggingface.co/docs/huggingface_hub/en/guides/manage-cache), [Hub environment settings](https://huggingface.co/docs/huggingface_hub/en/package_reference/environment_variables), [dataset cache guide](https://huggingface.co/docs/datasets/en/cache), [LM Studio import guide](https://lmstudio.ai/docs/app/advanced/import-model), [Torch Hub reference](https://docs.pytorch.org/docs/stable/hub.html) and [Keras FAQ](https://keras.io/getting-started/faq/).

Extensions identify GGUF, SafeTensors, ONNX, PyTorch weight names, checkpoints, Keras and HDF5 files. A revision can contain mixed formats. A filename provides a hint, while an observed snapshot layout or a valid manifest gives stronger identification evidence. Architecture, parameter count and quantization remain unknown. Confidence describes identification only.

## Architecture and protection

- The [model catalog](../src-tauri/src/models.rs) uses the [environment discovery and approval code](../src-tauri/src/environment.rs). The [desktop commands](../src-tauri/src/desktop.rs) resolve transient IDs in Rust and require exact native selection. A custom path comes directly from the picker. Settings updates use the existing generation-checked transaction.
- The [scanner](../src-tauri/src/scanner.rs) captures file metadata during its ordinary traversal, including small files folded into directory totals. Directory approvals use device, inode, mount and grant generation. A nested selection reuses its approved parent. Overlapping library selections are rejected.
- The [policy](../src-tauri/src/policy.rs) checks protected and excluded paths. Model subtrees stay out of project candidates. Recognized model evidence protects enclosing artifacts even outside a selected model library. Current selections protect intersecting candidates in older reports.
- Only Ollama manifests in the expected layout are read. Reads use a descriptor-relative open with no link traversal or mount crossing, regular-file identity checks and a 256 KiB limit per manifest. The scan allows 16 MiB of manifest data and up to 1,024 layers per manifest. Schema version, digest syntax and any declared size are checked. No weight content is opened for identification.
- Hugging Face snapshot links are read as text. Only relative references to a sibling blob in the same repository can match an observed regular file. Absolute, escaping, missing and unrecognized targets cannot supply storage. No symlink target is opened.
- The existing SQLite v5 settings and snapshot JSON carry optional model records. Older snapshots remain readable. The local database can contain model paths, names and revisions. No migration, new dependency, network connection or inference service is required.

## Storage accounting

The library total comes from the scanner's directory node. Apparent bytes use metadata lengths. Allocated bytes use Linux block counts multiplied by 512. The scanner charges a hard-linked inode once across the entire scan. The dashboard uses exclusive project ownership plus each library total once. The explorer still shows inclusive parent directories.

A model's logical size counts each referenced inode once within that record. The same inode can appear in several logical sizes. A blob shared by revisions or tags contributes once to the library's shared allocation. Hard-linked files remain shared even when another root receives the charge. Exclusive attribution requires a single observed owner and complete evidence. Missing references suppress exclusive attribution. Unattributed bytes include directories, manifest metadata, unrecognized files and storage lacking reliable ownership.

The overview partitions measured bytes into exclusive, shared and unattributed storage. Individual rows and shared blob entries are reference views. Adding their sizes would double count shared files. None of these figures estimates guaranteed recovery.

## Native captures

![AI Models overview in dark mode](phase-3c-overview.png)

![Hugging Face revision details in light mode](phase-3c-details.png)

A temporary KDE Plasma Wayland harness seeded six synthetic library approvals through the settings transaction. It checked that startup created zero scans, then explicitly requested a refresh through the desktop UI. WebKitGTK captured the resulting inventory and light-theme details. The fixture used lightweight placeholder files, two local snapshot links and two Ollama manifests. The native picker was bypassed during fixture setup.

The saved scan contained nine files, 20 directories and ten inventory records across six libraries. It measured **26,222,592 allocated bytes** and **26,215,972 apparent bytes**. The allocated total comprised 13 MiB exclusive, 12 MiB shared and 8 KiB unattributed. The two Hugging Face revisions referenced one 8 MiB blob. Two Ollama tags referenced one 4 MiB blob.

## Verification

| Check | Result |
| --- | --- |
| Rust tests with desktop features | 96 passed |
| Rust tests with `--no-default-features` | 96 passed |
| Rust formatting and Clippy | Passed with warnings denied in both configurations |
| TypeScript, frontend production build and Prettier for frontend and browser sources | Passed |
| Frontend tests | 24 passed |
| Playwright with Chrome | 5 passed using mocked desktop IPC |
| ESLint | Zero errors. Two existing TanStack Virtual warnings in Explorer and Projects. |
| Tauri desktop builds | Debug and optimized builds passed without bundling or signing |
| Native startup | Optimized build launched on KDE Plasma Wayland with isolated XDG directories, schema 5 and zero scans. GTK reported a missing optional appmenu module. |

The [eight model integration tests](../src-tauri/tests/models.rs) cover missing and custom layouts, invalid and oversized manifests, shared tags and revisions, missing and external links, hard links, partial results, protected paths, permission failures, cancellation, overlapping scope, historical snapshots and 2,000 lightweight weights. The [frontend tests](../src/workspace.test.tsx) and [browser suite](../tests/desktop.spec.ts) cover explicit discovery, retries, filtering, pagination, details and the minimum window size. Existing container tests used private temporary Unix sockets.

## Files

- Added `src-tauri/src/models.rs`, `src-tauri/tests/models.rs`, `src/models.tsx`, this report and two native captures.
- Updated `src-tauri/src/{lib,desktop,environment,model,policy,scanner}.rs` for discovery, native commands, accounting and protection.
- Updated `src/{api,model,state}.ts`, `src/{app,dashboard,environments,settings,workspace.test}.tsx` and `tests/desktop.spec.ts` for the desktop workflow and tests.
- Updated `AGENTS.md`, `README.md`, `ROADMAP.md`, `CHANGELOG.md` and `SECURITY.md`.

## Limitations and recommended Phase 4 scope

The scan is a point-in-time observation. Filesystem compression, shared extents, sparse files, external references and concurrent changes can affect attribution. The scanner cannot establish physical exclusivity, model validity or whether an old checkpoint is needed. Custom caches configured only in a tool's settings file may require manual selection. The standard Ollama system store remains outside approved scope.

The scan records up to 100,000 model file observations and 10,000 inventory rows across libraries. Limits and incomplete references produce warnings. The frontend receives bounded snapshot records and pages locally. Native folder selection and live installed model libraries remain unverified for this phase.

For Phase 4, prioritize signed Linux packaging, native picker checks across distributions and reproducible benchmarks for large, shared and sparse libraries. Include protected roots, mount boundaries and retention costs in the compatibility pass.
