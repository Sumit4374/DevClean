# Detection rules

The scanner collects a fixed set of manifest and artifact markers from filesystem metadata. It classifies the completed tree in parent-first order. The nearest project owns its descendants until a nested project starts. A recognized artifact suppresses project discovery within it, so a package inside node_modules does not become a workspace project.

| Project markers | Artifact context |
| --- | --- |
| package.json | node_modules, .next, .nuxt, .turbo, .vite, dist and build |
| pyproject.toml, requirements.txt, setup.py or Pipfile | venv and .venv with pyvenv.cfg, __pycache__, .pytest_cache, dist and build |
| Cargo.toml | target with debug, release or .rustc_info.json |
| pom.xml | target with classes or generated-sources |
| build.gradle or build.gradle.kts | build with classes or libs, .gradle |
| CMakeLists.txt | build with CMakeCache.txt |
| pubspec.yaml | build |
| go.mod or .git | Discovery only |

Rules require a direct child of the project except for nested Python bytecode caches. A project can match multiple ecosystem markers. Git presence is tracked separately, with Git as a fallback for repositories without a known manifest. A manifest in a generic build, dist or target directory starts a nested project. Each artifact is counted once. Specific markers such as Gradle classes take precedence over generic output names. The dashboard groups multi-ecosystem project bytes under Mixed. Missing markers and custom layouts can produce missed matches.

Confidence describes evidence for the classification. Risk describes potential loss. For example, pyvenv.cfg with a bin directory gives high confidence in a virtual environment, while its contents remain high risk. A pnpm layout or npm binary directory strengthens dependency evidence. Links alone do not block review. They raise low risk to review-required, and charged hard-link bytes are excluded from estimates. Sensitive names, special files, protected paths and incomplete results block selection.

See [Guided cleanup](guided-cleanup.md) for manual review and comparisons. Go and Android guidance covers project context. A Go manifest or Gradle project alone does not establish a disposable directory.

## Developer Environments

**Discover locations** probes known directories using the desktop process environment. Below, `cache` means `XDG_CACHE_HOME` or `~/.cache`, and `data` means `XDG_DATA_HOME` or `~/.local/share`. Overrides are path hints. DevClean checks the directory itself and a small set of known marker names. It does not run tools, inspect settings files or walk the home directory.

| Tools | Locations and overrides |
| --- | --- |
| npm, pnpm | `~/.npm` with `npm_config_cache` or `NPM_CONFIG_CACHE`. pnpm uses `data/pnpm/store`, `PNPM_HOME/store` or a store path from `PNPM_STORE_DIR`, `pnpm_config_store_dir` or `npm_config_store_dir`. |
| Yarn, Bun, Corepack | `cache/yarn` and `~/.yarn/berry/cache` with `YARN_CACHE_FOLDER` and `YARN_GLOBAL_FOLDER`. Bun uses `~/.bun/install/cache`, `BUN_INSTALL` or `BUN_INSTALL_CACHE_DIR`. Corepack uses `cache/node/corepack` or `COREPACK_HOME`. |
| Electron and browsers | `cache/electron`, `cache/electron-builder`, `cache/ms-playwright` and `~/.cache/puppeteer`. Overrides include `ELECTRON_CACHE`, `ELECTRON_BUILDER_CACHE`, `PLAYWRIGHT_BROWSERS_PATH` and `PUPPETEER_CACHE_DIR`. Playwright's `0` setting skips global discovery. |
| Frameworks | `NX_CACHE_DIRECTORY` and `TURBO_CACHE_DIR`. The `cache/nx`, `cache/turbo` and `cache/next` names are heuristic matches. Project-local framework caches are outside this global catalog. |
| pip, uv, Poetry | `cache/pip`, `cache/uv`, `data/uv/tools` and `cache/pypoetry` subdirectories for artifacts, repository cache and virtual environments. Overrides include `PIP_CACHE_DIR`, `UV_CACHE_DIR`, `UV_TOOL_DIR`, `POETRY_CACHE_DIR` and `POETRY_VIRTUALENVS_PATH`. |
| Python environments | pipx venvs under `PIPX_HOME`, `data/pipx` or legacy `~/.local/pipx`. virtualenvwrapper uses `WORKON_HOME` or `~/.virtualenvs`. An active `VIRTUAL_ENV` requires `pyvenv.cfg`. |
| Conda | `CONDA_PREFIX`, `CONDA_ENVS_PATH`, `CONDA_PKGS_DIRS` and `envs` or `pkgs` under common Conda homes. Up to 32 paths per configured list. |
| Maven and Gradle | `MAVEN_REPO_LOCAL` or `repository` under `MAVEN_USER_HOME` or `~/.m2`. Gradle uses `GRADLE_USER_HOME` or `~/.gradle` for `caches`, `wrapper/dists` and `jdks`. Gradle caches include Android build storage. |
| Kotlin and JVMs | `KOTLIN_USER_HOME/caches`, `KONAN_DATA_DIR/dependencies` or the equivalent `~/.kotlin` and `~/.konan` layouts. `SDKMAN_DIR` or `~/.sdkman` for Java and Kotlin candidates, plus `JAVA_HOME`. |
| Rust | `CARGO_HOME` or `~/.cargo` for `registry`, `registry/cache` and `git`. `RUSTUP_HOME/toolchains` or `~/.rustup/toolchains` for installed compilers. |
| Go | `GOMODCACHE` or `pkg/mod` under the first `GOPATH` entry or `~/go`. `GOCACHE` or `cache/go-build` for builds. `GOCACHE=off` skips the build cache. |
| Android | `ANDROID_HOME`, `ANDROID_SDK_ROOT` or `~/Android/Sdk`. Virtual devices use `ANDROID_AVD_HOME` or `avd` under the emulator or Android user home. Tool and legacy build caches use `cache` and `build-cache` under `ANDROID_USER_HOME` or `~/.android`, plus the heuristic `cache/android-build-cache`. |
| Flutter, Dart and Expo | `FLUTTER_ROOT/bin/cache` or common home SDK layouts, `cache/flutter`, `PUB_CACHE` or `~/.pub-cache`, `EXPO_HOME/cache` or `~/.expo/cache`, and `cache/expo`. |

A matching path gives medium confidence. A corroborating marker such as npm's `_cacache` or Gradle's `modules-2` raises it to high. The match describes the layout. Installed environments, toolchains, SDKs, emulator data and Maven repositories carry high risk. Stores and caches generally require review. Partial or sensitive observations are protected.

Choose one of two overlapping locations, such as the whole Cargo registry or the archive cache. Shared stores have no single project owner. DevClean associates a selected `.venv` or `venv` with a Python project only when the scan observes its marker directly beneath that project. Inventory contributes to scanned storage and stays outside the cleanup queue.

For upstream layout details see [pnpm](https://pnpm.io/settings), [uv](https://docs.astral.sh/uv/reference/storage/), [Gradle](https://docs.gradle.org/current/userguide/directory_layout.html), [Cargo](https://doc.rust-lang.org/cargo/guide/cargo-home.html), [Go](https://go.dev/cmd/go/) and [Android](https://developer.android.com/tools/variables).

Detected storage includes every candidate. The low, review, high and protected buckets sum to that total. Estimated reclaimable storage includes only low and review bytes after subtracting charged hard links. High-risk candidates can be inspected in a preview with zero estimated recovery. Restoration guidance is never executed.

To add an ecosystem, extend the marker list, ecosystem precedence and match arms in `src-tauri/src/detection.rs`. Add a temporary fixture to `src-tauri/tests/scanner.rs` covering valid context, missing evidence, nested projects and protection. Document any ambiguity. External executable plugins are outside the design.
