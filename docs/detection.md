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

Detected storage includes every candidate. The low, review, high and protected buckets sum to that total. Estimated reclaimable storage includes only low and review bytes after subtracting charged hard links. High-risk candidates can be inspected in a preview with zero estimated recovery. Restoration guidance is never executed.

To add an ecosystem, extend the marker list, ecosystem precedence and match arms in `src-tauri/src/detection.rs`. Add a temporary fixture to `src-tauri/tests/scanner.rs` covering valid context, missing evidence, nested projects and protection. Document any ambiguity. External executable plugins are outside the design.
