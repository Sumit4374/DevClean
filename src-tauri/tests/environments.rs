use devclean::{
    environment::{Discovery, Location, StorageKind, discover},
    model::{Config, Risk, Summary},
    scanner::{Control, scan},
    storage::{ConfigChange, Store},
};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
};
use tempfile::{TempDir, tempdir};

struct Fixture {
    home: TempDir,
    vars: BTreeMap<String, String>,
    db: Store,
}

impl Fixture {
    fn new() -> Self {
        let home = tempdir().unwrap();
        let db = Store::open(&home.path().join("db")).unwrap();
        let vars = BTreeMap::from([("HOME".into(), home.path().display().to_string())]);
        Self { home, vars, db }
    }

    fn dir(&self, name: &str) -> PathBuf {
        let path = self.home.path().join(name);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn set(&mut self, key: &str, name: &str) {
        let path = self.dir(name);
        self.vars.insert(key.into(), path.display().to_string());
    }

    fn discover(&self) -> Discovery {
        discover(&self.db.config().unwrap(), &self.vars).unwrap()
    }

    fn location(&self, name: &str) -> Location {
        let path = self.home.path().join(name);
        self.discover()
            .locations
            .into_iter()
            .find(|item| Path::new(&item.path) == path)
            .unwrap_or_else(|| panic!("Missing {name}"))
    }

    fn select(&mut self, name: &str) -> Config {
        let location = self.location(name);
        self.db
            .update_config(
                self.db.config().unwrap().generation,
                ConfigChange::IncludeEnvironment(Box::new(location)),
            )
            .unwrap()
    }

    fn scan(&self) -> Summary {
        scan(&self.db.config().unwrap(), &Control::default(), |_| {})
            .unwrap()
            .summary
    }
}

#[test]
fn default_locations_are_metadata_only_and_missing_installations_are_empty() {
    let f = Fixture::new();
    assert!(f.discover().locations.is_empty());
    let defaults = [
        ".npm/_cacache",
        ".local/share/pnpm/store/v11",
        ".cache/yarn",
        ".yarn/berry/cache",
        ".bun/install/cache",
        ".cache/node/corepack",
        ".cache/electron",
        ".cache/electron-builder",
        ".cache/ms-playwright",
        ".cache/puppeteer",
        ".cache/next",
        ".cache/nx",
        ".cache/turbo",
        ".cache/pip/wheels",
        ".cache/uv",
        ".local/share/uv/tools",
        ".cache/pypoetry/artifacts",
        ".cache/pypoetry/cache/repositories",
        ".cache/pypoetry/virtualenvs",
        ".local/share/pipx/venvs",
        ".virtualenvs",
        ".conda/envs",
        ".conda/pkgs",
        ".m2/repository",
        ".gradle/caches",
        ".gradle/wrapper/dists",
        ".gradle/jdks",
        ".kotlin/caches",
        ".konan/dependencies",
        ".sdkman/candidates/java",
        ".sdkman/candidates/kotlin",
        ".cargo/registry/cache",
        ".cargo/git/db",
        ".rustup/toolchains",
        "go/pkg/mod/cache",
        ".cache/go-build",
        "Android/Sdk/platforms",
        ".android/avd",
        ".android/cache",
        ".android/build-cache",
        ".cache/android-build-cache",
        ".pub-cache",
        "flutter/bin/cache/dart-sdk",
        ".cache/flutter",
        ".expo/cache",
        ".cache/expo",
    ];
    for name in defaults {
        f.dir(name);
    }
    let found = f.discover();
    assert_eq!(found.locations.len(), defaults.len() + 1);
    assert!(
        found
            .locations
            .iter()
            .all(|l| l.blocked.is_none() && !l.guidance.is_empty() && !l.limitation.is_empty())
    );
    assert_eq!(f.location(".npm").confidence, "High");
    assert_eq!(f.location(".cache/yarn").confidence, "Medium");
    assert!(f.location(".local/share/pnpm/store").shared);
    assert_eq!(f.location(".android/avd").category, StorageKind::Emulator);
    for name in [
        ".android/avd",
        "Android/Sdk",
        ".m2/repository",
        ".rustup/toolchains",
        ".conda/envs",
        ".cache/pypoetry/virtualenvs",
        ".local/share/pipx/venvs",
        "flutter/bin/cache",
    ] {
        assert_eq!(f.location(name).risk, Risk::High);
    }
    assert!(f.db.config().unwrap().roots.is_empty());
    assert!(f.db.history().unwrap().is_empty());
}

#[test]
fn custom_homes_lists_and_disabled_caches_override_defaults() {
    let mut f = Fixture::new();
    for (key, name) in [
        ("GRADLE_USER_HOME", "gradle"),
        ("MAVEN_USER_HOME", "maven"),
        ("CARGO_HOME", "rust"),
        ("XDG_CACHE_HOME", "xdg"),
        ("ANDROID_HOME", "sdk"),
        ("PNPM_STORE_DIR", "pnpm"),
        ("PIP_CACHE_DIR", "pip"),
        ("GOCACHE", "build"),
        ("GOMODCACHE", "modules"),
        ("VIRTUAL_ENV", "venv"),
        ("PUB_CACHE", "dart"),
        ("FLUTTER_ROOT", "flutter-custom"),
        ("JAVA_HOME", "jdk"),
        ("PUPPETEER_CACHE_DIR", "browser"),
    ] {
        f.set(key, name);
    }
    for name in [
        "gradle/caches",
        "maven/repository",
        "rust/git",
        "xdg/uv",
        "flutter-custom/bin/cache",
        ".cache/pip",
        ".gradle/caches",
        ".cache/ms-playwright",
        ".cache/go-build",
    ] {
        f.dir(name);
    }
    f.vars.insert("PLAYWRIGHT_BROWSERS_PATH".into(), "0".into());
    f.vars.insert(
        "CONDA_ENVS_PATH".into(),
        format!("{}:{}", f.dir("one").display(), f.dir("two").display()),
    );
    f.vars.insert("UV_TOOL_DIR".into(), "relative".into());
    f.vars
        .insert("ELECTRON_CACHE".into(), f.dir("pnpm").display().to_string());
    fs::write(f.dir("venv").join("pyvenv.cfg"), "home = synthetic").unwrap();
    let result = f.discover();
    for name in [
        "gradle/caches",
        "maven/repository",
        "rust/git",
        "xdg/uv",
        "sdk",
        "pnpm",
        "pip",
        "build",
        "modules",
        "venv",
        "dart",
        "flutter-custom/bin/cache",
        "jdk",
        "browser",
        "one",
        "two",
    ] {
        assert!(
            result
                .locations
                .iter()
                .any(|l| Path::new(&l.path) == f.home.path().join(name)),
            "{name}"
        );
    }
    assert_eq!(result.locations.len(), 16);
    assert!(result.warnings.iter().any(|w| w.contains("unsupported")));
    assert!(result.warnings.iter().any(|w| w.contains("counted once")));
    assert!(discover(&Config::default(), &BTreeMap::new()).is_err());
}

#[test]
fn protected_excluded_linked_and_unreadable_paths_cannot_be_approved() {
    let mut f = Fixture::new();
    let mut config = Config::default();
    config
        .protected
        .push(f.dir(".npm/keep").display().to_string());
    config
        .protected
        .push(f.dir(".gradle").display().to_string());
    config
        .excluded
        .push(f.dir(".cache/pip").display().to_string());
    config
        .application_paths
        .push(f.dir(".cache/uv").display().to_string());
    f.dir(".gradle/caches");
    symlink(f.dir("target"), f.home.path().join(".bun")).unwrap();
    f.set("GOCACHE", ".ssh/private");
    let inaccessible = f.dir(".cache/yarn");
    fs::set_permissions(&inaccessible, fs::Permissions::from_mode(0o000)).unwrap();
    let report = discover(&config, &f.vars).unwrap();
    fs::set_permissions(&inaccessible, fs::Permissions::from_mode(0o700)).unwrap();
    for tool in ["npm", "Gradle", "Bun", "Yarn"] {
        assert!(
            report
                .locations
                .iter()
                .any(|l| l.tool == tool && l.blocked.is_some()),
            "{tool}"
        );
    }
    assert!(
        report
            .locations
            .iter()
            .all(|l| !matches!(l.tool.as_str(), "pip" | "uv" | "Go build"))
    );
    assert!(report.warnings.iter().any(|w| w.contains("exclusion")));
    let linked = f.location(".bun/install/cache");
    assert!(
        f.db.update_config(0, ConfigChange::IncludeEnvironment(Box::new(linked)))
            .is_err()
    );
    assert!(f.db.config().unwrap().roots.is_empty());
}

#[test]
fn stale_and_serialized_discovery_cannot_authorize_a_replaced_directory() {
    let mut f = Fixture::new();
    let npm = f.dir(".npm");
    let observed = f.location(".npm");
    let forged = serde_json::from_value(serde_json::to_value(&observed).unwrap()).unwrap();
    assert!(
        f.db.update_config(0, ConfigChange::IncludeEnvironment(forged))
            .is_err()
    );
    fs::rename(&npm, f.home.path().join("old")).unwrap();
    f.dir(".npm");
    assert!(
        f.db.update_config(0, ConfigChange::IncludeEnvironment(Box::new(observed)))
            .is_err()
    );
    let config = f.select(".npm");
    fs::rename(&npm, f.home.path().join("approved")).unwrap();
    f.dir(".npm");
    assert!(scan(&config, &Control::default(), |_| {}).is_err());
    let renewed = f.select(".npm");
    assert_ne!(renewed.grants, config.grants);
    assert!(f.scan().environments[0].size.is_some());
}

#[test]
fn nested_cache_and_project_share_one_traversal_and_one_inode_charge() {
    let mut f = Fixture::new();
    let project = f.dir("project");
    let store = f.dir("project/node_modules/.pnpm");
    f.set("PNPM_STORE_DIR", "project/node_modules/.pnpm");
    fs::write(project.join("package.json"), "{}").unwrap();
    fs::write(store.join("package.json"), "{}").unwrap();
    fs::write(store.join("shared"), vec![7; 8192]).unwrap();
    fs::hard_link(store.join("shared"), project.join("main.js")).unwrap();
    symlink(project.join("main.js"), store.join("link")).unwrap();
    let root = project.display().to_string();
    f.db.update_config(0, ConfigChange::Approve(vec![root.clone()]))
        .unwrap();
    let before = scan(&f.db.config().unwrap(), &Control::default(), |_| {}).unwrap();
    assert_eq!(before.summary.candidates.len(), 1);
    let old = f.db.save_scan(before).unwrap();
    let config = f.select("project/node_modules/.pnpm");
    assert_eq!(config.roots, std::slice::from_ref(&root));
    assert_eq!(
        f.db.summary(Some(old.id)).unwrap().unwrap().candidates[0].risk,
        Risk::Protected
    );
    let report = f.scan();
    assert_eq!(report.projects.len(), 1);
    assert!(report.candidates.is_empty());
    let item = &report.environments[0];
    assert_eq!(item.associated_project, None);
    assert_eq!(item.evidence.symlinks, 1);
    assert_eq!(item.evidence.hard_links, 1);
    assert_eq!(report.size, old.size);
    let expected = [
        ".",
        "node_modules",
        "node_modules/.pnpm",
        "package.json",
        "main.js",
        "node_modules/.pnpm/package.json",
    ]
    .map(|name| fs::metadata(project.join(name)).unwrap());
    assert_eq!(
        report.size.apparent,
        expected.iter().map(MetadataExt::size).sum::<u64>()
    );
    assert_eq!(
        report.size.allocated,
        expected
            .iter()
            .map(|entry| entry.blocks() * 512)
            .sum::<u64>()
    );
    let mut total = report.projects[0].own;
    total += item.size.unwrap();
    assert_eq!(total, report.size);
    let remaining =
        f.db.update_config(
            config.generation,
            ConfigChange::RemoveEnvironment(item.location.id.clone()),
        )
        .unwrap();
    assert_eq!(remaining.roots, [root]);
}

#[test]
fn only_a_confirmed_python_project_gets_a_virtualenv_association() {
    let mut f = Fixture::new();
    f.set("VIRTUAL_ENV", "src/.venv");
    fs::write(f.dir("src/.venv").join("pyvenv.cfg"), "home = synthetic").unwrap();
    let root = f.dir("src");
    fs::write(root.join("pyproject.toml"), "[project]").unwrap();
    f.db.update_config(0, ConfigChange::Approve(vec![root.display().to_string()]))
        .unwrap();
    f.select("src/.venv");
    let report = f.scan();
    assert_eq!(
        report.environments[0].associated_project.as_deref(),
        root.to_str()
    );
    assert!(report.candidates.is_empty());
    f.set("PIP_CACHE_DIR", "src/nested/pip");
    let mut config = f.select("src/nested/pip");
    config.settings.depth = 1;
    let report = scan(&config, &Control::default(), |_| {}).unwrap();
    let hidden = report
        .summary
        .environments
        .iter()
        .find(|l| l.location.tool == "pip")
        .unwrap();
    assert_eq!(hidden.size, None);
    assert_eq!(hidden.risk, Risk::Protected);
    assert!(hidden.warning.is_some());
}

#[test]
fn partial_and_sensitive_inventory_keeps_observed_bytes_but_stays_protected() {
    let mut f = Fixture::new();
    let npm = f.dir(".npm");
    fs::write(npm.join(".env"), "fixture").unwrap();
    let unreadable = f.dir(".npm/locked");
    fs::write(unreadable.join("data"), "unobserved").unwrap();
    let config = f.select(".npm");
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
    let report = f.scan();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o700)).unwrap();
    let item = &report.environments[0];
    assert!(item.evidence.incomplete && item.evidence.sensitive);
    assert_eq!(item.risk, Risk::Protected);
    assert_eq!(item.size, Some(report.size));
    assert!(item.warning.is_some());
    assert!(report.candidates.is_empty());
    let mut excluded = config;
    excluded.settings.exclusions.push(".npm".into());
    assert!(scan(&excluded, &Control::default(), |_| {}).is_err());
    let report = discover(&excluded, &f.vars).unwrap();
    assert!(report.locations.is_empty());
}

#[test]
fn inventory_persists_across_restart_without_overlapping_registry_and_downloads() {
    let mut f = Fixture::new();
    let cache = f.dir(".cargo/registry/cache");
    fs::write(cache.join("example.crate"), "crate").unwrap();
    let downloads = f.location(".cargo/registry/cache");
    let config = f.select(".cargo/registry");
    assert!(
        f.db.update_config(
            config.generation,
            ConfigChange::IncludeEnvironment(Box::new(downloads))
        )
        .is_err()
    );
    let report = scan(&config, &Control::default(), |_| {}).unwrap();
    let saved = f.db.save_scan(report).unwrap();
    let mut db = Store::open(&f.home.path().join("db")).unwrap();
    assert_eq!(db.config().unwrap().environments, config.environments);
    let item = &db.summary(Some(saved.id)).unwrap().unwrap().environments[0];
    assert_eq!(item.size, Some(saved.size));
    let config = db
        .update_config(
            config.generation,
            ConfigChange::RemoveEnvironment(item.location.id.clone()),
        )
        .unwrap();
    assert!(config.roots.is_empty());
    let historical = db.summary(Some(saved.id)).unwrap().unwrap();
    assert_eq!(historical.environments[0].risk, Risk::Protected);
    assert_eq!(historical.size, saved.size);
    let mut old = serde_json::to_value(historical).unwrap();
    old.as_object_mut().unwrap().remove("environments");
    assert!(
        serde_json::from_value::<Summary>(old)
            .unwrap()
            .environments
            .is_empty()
    );
}
