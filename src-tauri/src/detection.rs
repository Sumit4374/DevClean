use crate::model::*;
pub const RULE_VERSION: u16 = 1;
pub const PROJECT_MARKERS: &[&str] = &[
    ".git",
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "Pipfile",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "go.mod",
    "CMakeLists.txt",
    "pubspec.yaml",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];

pub const MARKERS: &[&str] = &[
    ".git",
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "Pipfile",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "go.mod",
    "CMakeLists.txt",
    "pubspec.yaml",
    "pyvenv.cfg",
    "CMakeCache.txt",
    "debug",
    "release",
    ".rustc_info.json",
    "classes",
    "libs",
    "generated-sources",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    ".pnpm",
    ".package-lock.json",
    ".bin",
    "bin",
    "Scripts",
    "lib",
    "CACHEDIR.TAG",
    "deps",
    "incremental",
];

pub fn ecosystems(markers: &MarkerSet) -> Vec<String> {
    let mut matches = Vec::new();
    for (eco, names) in [
        ("Rust", &["Cargo.toml"][..]),
        ("Maven", &["pom.xml"]),
        ("Gradle", &["build.gradle", "build.gradle.kts"]),
        (
            "Python",
            &["pyproject.toml", "requirements.txt", "setup.py", "Pipfile"],
        ),
        ("Node.js", &["package.json"]),
        ("Go", &["go.mod"]),
        ("C/C++", &["CMakeLists.txt"]),
        ("Flutter", &["pubspec.yaml"]),
    ] {
        if names.iter().any(|name| markers.contains_key(*name)) {
            matches.push(eco.into())
        }
    }
    if matches.is_empty() && markers.contains_key(".git") {
        matches.push("Git".into())
    }
    matches
}

pub fn package_manager(markers: &MarkerSet) -> Option<&'static str> {
    for (name, manager) in [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("package-lock.json", "npm"),
    ] {
        if markers.contains_key(name) {
            return Some(manager);
        }
    }
    None
}
pub fn node_restore(markers: &MarkerSet) -> &'static str {
    match package_manager(markers) {
        Some("pnpm") => "pnpm install --frozen-lockfile",
        Some("yarn") => "yarn install",
        Some("bun") => "bun install --frozen-lockfile",
        Some("npm") => "npm ci",
        _ => "Reinstall using the project's package manager.",
    }
}
pub fn candidate(
    node: &Node,
    project: &Project,
    markers: &MarkerSet,
    project_markers: &MarkerSet,
) -> Option<Candidate> {
    if node.parent != Some(project.id) && node.name != "__pycache__" {
        return None;
    }
    let has = |key: &str| markers.contains_key(key);
    let has_eco = |eco: &str| project.ecosystems.iter().any(|e| e == eco);
    let name = node.name.as_str();
    // A manifest in a generic output folder can indicate a nested project.
    if matches!(name, "build" | "dist" | "target") && !ecosystems(markers).is_empty() {
        return None;
    }
    // Prefer specific output evidence over generic build directory names.
    let ecosystem = match name {
        "target"
            if has_eco("Maven")
                && (has("classes") || has("generated-sources"))
                && !has(".rustc_info.json")
                && !has("CACHEDIR.TAG") =>
        {
            "Maven"
        }
        "target"
            if has_eco("Rust") && (has("debug") || has("release") || has(".rustc_info.json")) =>
        {
            "Rust"
        }
        "target" if has_eco("Maven") => "Maven",
        "build" if has_eco("Gradle") && (has("classes") || has("libs")) => "Gradle",
        "build" if has_eco("C/C++") && has("CMakeCache.txt") => "C/C++",
        "build" if has_eco("Flutter") => "Flutter",
        "build" | "dist" if has_eco("Node.js") => "Node.js",
        "build" | "dist" | "venv" | ".venv" | "__pycache__" | ".pytest_cache"
            if has_eco("Python") =>
        {
            "Python"
        }
        "node_modules" | ".next" | ".nuxt" | ".turbo" | ".vite" if has_eco("Node.js") => "Node.js",
        ".gradle" if has_eco("Gradle") => "Gradle",
        _ => return None,
    };
    let (category, risk, rule, reason, restore) = match (ecosystem, name) {
        ("Node.js", "node_modules") => {
            let restore = node_restore(project_markers);
            (
                Category::Dependencies,
                Risk::Review,
                "node.dependencies",
                "Installed packages beside package.json. Local edits and untracked packages may be lost.",
                restore,
            )
        }
        ("Node.js", ".next" | ".nuxt" | ".turbo" | ".vite") => (
            Category::Cache,
            Risk::Review,
            "node.cache",
            "Framework cache in a Node.js project. Check for custom assets.",
            "Run the project's development or build script.",
        ),
        ("Node.js", "dist" | "build") | ("Python", "dist" | "build") => (
            Category::Build,
            Risk::High,
            "project.output",
            "Possible build output beside a manifest. This folder may contain hand-written files.",
            "Check the project's build instructions and back up custom files.",
        ),
        ("Rust", "target") if has("debug") || has("release") || has(".rustc_info.json") => (
            Category::Build,
            Risk::Low,
            "cargo.target",
            "Cargo.toml and compiler output markers indicate a Cargo build directory.",
            "cargo build (use the original profile and features)",
        ),
        ("Maven", "target") if has("classes") || has("generated-sources") => (
            Category::Build,
            Risk::Review,
            "maven.target",
            "Maven manifest and compiled output markers.",
            "mvn package",
        ),
        ("Gradle", "build") if has("classes") || has("libs") => (
            Category::Build,
            Risk::Review,
            "gradle.build",
            "Gradle manifest and build output markers.",
            "./gradlew build",
        ),
        ("Gradle", ".gradle") => (
            Category::Cache,
            Risk::Review,
            "gradle.cache",
            "Project-local Gradle state may include custom configuration.",
            "Run the project's Gradle build.",
        ),
        ("Python", "venv" | ".venv") if has("pyvenv.cfg") => (
            Category::Environment,
            Risk::High,
            "python.venv",
            "A virtual environment can hold local packages and unrecorded changes.",
            "Recreate with the same Python version and reinstall from a verified lockfile.",
        ),
        ("Python", "__pycache__" | ".pytest_cache") => (
            Category::Cache,
            Risk::Low,
            "python.cache",
            "Python project cache. Check for custom files before any removal.",
            "Run the Python application or tests again.",
        ),
        ("C/C++", "build") if has("CMakeCache.txt") => (
            Category::Build,
            Risk::Review,
            "cmake.build",
            "CMake configuration and build output.",
            "Reconfigure with the original options and rebuild.",
        ),
        ("Flutter", "build") => (
            Category::Build,
            Risk::Review,
            "flutter.build",
            "Possible Flutter build output.",
            "Rebuild for the original target.",
        ),
        _ => return None,
    };
    Some(Candidate {
        id: node.id,
        path: node.path.clone(),
        project: project.id,
        ecosystem: ecosystem.into(),
        category,
        size: node.size,
        rule: rule.into(),
        risk,
        base_risk: Some(risk),
        evidence: Evidence::default(),
        identity: None,
        fingerprint: None,
        classification: None,
        plan_issue: None,
        plan_reason: None,
        plan_eligible: Size::default(),
        estimate: Size::default(),
        protection: vec![],
        confidence: match rule {
            "project.output" | "flutter.build" => "Low",
            "node.dependencies"
                if !has(".pnpm")
                    && !has(".bin")
                    && !has(".package-lock.json")
                    && !has("package.json") =>
            {
                "Medium"
            }
            "cargo.target" if !has(".rustc_info.json") && !has("CACHEDIR.TAG") => "Medium",
            "python.venv" if !has("bin") && !has("Scripts") && !has("lib") => "Medium",
            "node.cache" | "gradle.cache" | "python.cache" => "Medium",
            _ => "High",
        }
        .into(),
        reason: reason.into(),
        restore: restore.into(),
        recovery: false,
    })
}
