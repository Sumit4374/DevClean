//! Explicit discovery probes a finite set of directory names. Only the regular
//! scanner traverses approved roots and accounts for storage.
use crate::{
    identity::{self, RootGrant},
    model::{Config, Evidence, Risk, Size},
    policy::Policy,
    scanner,
};
use rustix::fs::{self, AtFlags, FileType};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StorageKind {
    Cache,
    Store,
    Environment,
    Toolchain,
    Browser,
    Sdk,
    Emulator,
    Distribution,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub id: String,
    pub path: String,
    pub ecosystem: String,
    pub tool: String,
    pub category: StorageKind,
    pub risk: Risk,
    pub confidence: String,
    pub evidence: String,
    pub purpose: String,
    pub guidance: String,
    pub limitation: String,
    pub shared: bool,
    pub blocked: Option<String>,
    // A discovery observation is ephemeral. The persisted selection holds the
    // independently verified grant from the native approval transaction.
    #[serde(skip)]
    observed: Option<RootGrant>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub location: Location,
    pub grant: RootGrant,
    pub added_root: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub location: Location,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<crate::models::Library>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub associated_project: Option<String>,
    pub node_id: Option<usize>,
    pub size: Option<Size>,
    pub evidence: Evidence,
    pub risk: Risk,
    pub warning: Option<String>,
    pub grant: RootGrant,
}

#[derive(Default, Clone, Serialize)]
pub struct Discovery {
    pub locations: Vec<Location>,
    pub warnings: Vec<String>,
}

const VARIABLES: &[&str] = &[
    "HOME",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "npm_config_cache",
    "NPM_CONFIG_CACHE",
    "PNPM_HOME",
    "PNPM_STORE_DIR",
    "npm_config_store_dir",
    "pnpm_config_store_dir",
    "YARN_CACHE_FOLDER",
    "YARN_GLOBAL_FOLDER",
    "BUN_INSTALL",
    "BUN_INSTALL_CACHE_DIR",
    "COREPACK_HOME",
    "ELECTRON_CACHE",
    "ELECTRON_BUILDER_CACHE",
    "PLAYWRIGHT_BROWSERS_PATH",
    "PUPPETEER_CACHE_DIR",
    "NX_CACHE_DIRECTORY",
    "TURBO_CACHE_DIR",
    "PIP_CACHE_DIR",
    "UV_CACHE_DIR",
    "POETRY_CACHE_DIR",
    "POETRY_VIRTUALENVS_PATH",
    "PIPX_HOME",
    "WORKON_HOME",
    "UV_TOOL_DIR",
    "VIRTUAL_ENV",
    "CONDA_PREFIX",
    "CONDA_ENVS_PATH",
    "CONDA_PKGS_DIRS",
    "MAVEN_USER_HOME",
    "MAVEN_REPO_LOCAL",
    "GRADLE_USER_HOME",
    "KOTLIN_USER_HOME",
    "KONAN_DATA_DIR",
    "SDKMAN_DIR",
    "JAVA_HOME",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "GOPATH",
    "GOMODCACHE",
    "GOCACHE",
    "ANDROID_HOME",
    "ANDROID_SDK_ROOT",
    "ANDROID_USER_HOME",
    "ANDROID_EMULATOR_HOME",
    "ANDROID_AVD_HOME",
    "FLUTTER_ROOT",
    "PUB_CACHE",
    "EXPO_HOME",
];

pub fn discover_local(config: &Config) -> Result<Discovery, String> {
    let mut vars = BTreeMap::new();
    for &key in VARIABLES {
        if let Some(value) = std::env::var_os(key) {
            vars.insert(key.to_owned(), value.to_string_lossy().into_owned());
        }
    }
    discover(config, &vars)
}

pub(crate) struct Catalog<'a> {
    vars: &'a BTreeMap<String, String>,
    pub(crate) home: PathBuf,
    pub(crate) cache: PathBuf,
    data: PathBuf,
    policy: Policy<'a>,
    config: &'a Config,
    pub(crate) report: Discovery,
}

pub(crate) fn base(vars: &BTreeMap<String, String>, key: &str, default: PathBuf) -> PathBuf {
    vars.get(key)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or(default)
}

pub fn discover(config: &Config, vars: &BTreeMap<String, String>) -> Result<Discovery, String> {
    let mut catalog = Catalog::new(config, vars)?;
    catalog.node();
    catalog.python();
    catalog.jvm();
    catalog.systems();
    catalog.mobile();
    Ok(catalog.finish())
}

impl<'a> Catalog<'a> {
    pub(crate) fn new(
        config: &'a Config,
        vars: &'a BTreeMap<String, String>,
    ) -> Result<Self, String> {
        let home = base(vars, "HOME", PathBuf::new());
        if home
            .to_str()
            .is_none_or(|s| crate::policy::validate_root(s).is_err())
        {
            return Err("A safe absolute home directory is required for discovery.".into());
        }
        Ok(Self {
            cache: base(vars, "XDG_CACHE_HOME", home.join(".cache")),
            data: base(vars, "XDG_DATA_HOME", home.join(".local/share")),
            home,
            vars,
            policy: Policy::new(config)?,
            config,
            report: Discovery::default(),
        })
    }

    pub(crate) fn finish(mut self) -> Discovery {
        self.report.locations.sort_by(|a, b| {
            a.ecosystem
                .cmp(&b.ecosystem)
                .then(a.tool.cmp(&b.tool))
                .then(a.path.cmp(&b.path))
        });
        self.report
    }
}

impl Catalog<'_> {
    pub(crate) fn path(&self, key: &str, default: PathBuf) -> PathBuf {
        base(self.vars, key, default)
    }

    pub(crate) fn add(
        &mut self,
        ecosystem: &str,
        tool: &str,
        kind: StorageKind,
        path: PathBuf,
        source: &str,
        purpose: &str,
    ) {
        use StorageKind::*;
        let Some(path_text) = path.to_str() else {
            return;
        };
        if !path.is_absolute()
            || path_text.contains('\u{fffd}')
            || self.home.starts_with(&path)
            || crate::policy::validate_root(path_text).is_err()
        {
            self.report.warnings.push(format!(
                "{tool} has an unsupported or protected location. Check {source}."
            ));
            return;
        }
        if self.report.locations.iter().any(|l| l.path == path_text) {
            self.report.warnings.push(format!(
                "{tool} shares a location already listed. Its storage is counted once."
            ));
            return;
        }
        let mut blocked = self.policy.environment_issue(&path);
        let mut observed = None;
        let mut marker = None;
        if blocked.is_some() && self.policy.excluded(&path, Path::new("")) {
            self.report
                .warnings
                .push(format!("{tool} was skipped by an exclusion rule."));
            return;
        }
        if blocked.is_some() {
            // A protected default is only a match if the directory exists.
            // Never inspect its markers or issue a grant.
            if scanner::open_folder(&path).is_err() {
                return;
            }
        } else {
            match scanner::open_folder(&path) {
                Err(rustix::io::Errno::NOENT) => return,
                Err(_) => blocked = Some("Cannot open this directory without following links. Check permissions and path.".into()),
                Ok(fd) => {
                    observed = RootGrant::from_fd(&fd, 0).ok();
                    if observed.is_none() {
                        blocked = Some("Could not verify the directory and mount identity.".into());
                    }
                    // Directory names corroborate layout. No manifests, config files
                    // or executable contents are read, and no children are walked.
                    let markers: &[&str] = match tool {
                        "npm" => &["_cacache"],
                        "pnpm" => &["v3","v10","v11","files","index"],
                        "pip" => &["http-v2","wheels"],
                        "Cargo registry" => &["cache","index","src"],
                        "Cargo Git" => &["db","checkouts"],
                        "Gradle" => &["modules-2","build-cache-1"],
                        "Go modules" => &["cache"],
                        "Android SDK" => &["platforms","platform-tools","build-tools"],
                        "Python virtual environment" => &["pyvenv.cfg"],
                        "JDK" => &["release","bin"],
                        "Flutter" => &["dart-sdk","artifacts"],
                        "Ollama" => &["manifests", "blobs"],
                        "Torch Hub" => &["checkpoints"],
                        _ => &[],
                    };
                    marker = markers.iter().find(|name| fs::statat(&fd, **name, AtFlags::SYMLINK_NOFOLLOW)
                        .is_ok_and(|s| matches!(FileType::from_raw_mode(s.st_mode), FileType::Directory | FileType::RegularFile)));
                    if tool == "Python virtual environment" && marker.is_none() {return;}
                }
            }
        }
        if self
            .config
            .environments
            .keys()
            .any(|p| p != path_text && (path.starts_with(p) || Path::new(p).starts_with(&path)))
        {
            blocked =
                Some("Overlaps another included environment. Remove that selection first.".into());
        }
        if self
            .config
            .environments
            .get(path_text)
            .is_some_and(|s| (s.location.category == Model) != (kind == Model))
        {
            blocked = Some(
                "This folder already belongs to a different inventory. Remove its label first."
                    .into(),
            );
        }
        if self
            .config
            .roots
            .iter()
            .any(|p| p != path_text && Path::new(p).starts_with(&path))
        {
            blocked = Some("Contains an approved scan root. Choose a narrower location.".into());
        }
        if let Some(grant) = &observed
            && self
                .report
                .locations
                .iter()
                .filter_map(|l| l.observed.as_ref())
                .any(|other| other.device == grant.device && other.inode == grant.inode)
        {
            self.report
                .warnings
                .push(format!("{tool} points to an already listed directory."));
            return;
        }
        let (risk, guidance, limitation) = match kind {
            Model => (
                Risk::High,
                "Preserve original weights, datasets and training records.",
                "Local edits and fine-tuning may be irreplaceable. Age does not establish use.",
            ),
            Cache => (
                Risk::Review,
                "The tool can usually regenerate cached output during normal use.",
                "Offline builds may depend on cached files.",
            ),
            Store if tool == "Maven" => (
                Risk::High,
                "Preserve locally installed libraries and check the original build sources.",
                "Downloads and manually installed artifacts can occupy the same repository.",
            ),
            Store => (
                Risk::Review,
                "Use the original package manager and verify the source of each dependency.",
                "Shared dependencies or locally installed packages may be irreplaceable.",
            ),
            Environment => (
                Risk::High,
                "Keep the environment and record its interpreter and package versions.",
                "Local packages and editable installations may be missing from lockfiles.",
            ),
            Emulator => (
                Risk::High,
                "Back up the virtual device and its data before making changes.",
                "Disks and snapshots can hold user data.",
            ),
            Sdk | Toolchain => (
                Risk::High,
                "Check the installed versions and tool manager before making changes.",
                "Active tools and manually installed components may depend on this location.",
            ),
            Browser | Distribution => (
                Risk::Review,
                "Check the tool version and its documented download process.",
                "Offline tests and builds can depend on these binaries.",
            ),
        };
        let evidence = match marker {
            Some(name) => format!("{source} · found {name}"),
            None => source.to_string(),
        };
        let mut hash = Sha256::new();
        if kind == Model {
            hash.update(b"model\0");
        }
        let id = hash
            .chain_update(path_text.as_bytes())
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.report.locations.push(Location {
            id,
            path: path_text.into(),
            ecosystem: ecosystem.into(),
            tool: tool.into(),
            category: kind,
            risk,
            confidence: if marker.is_some() { "High" } else { "Medium" }.into(),
            evidence,
            purpose: purpose.into(),
            guidance: guidance.into(),
            limitation: limitation.into(),
            shared: matches!(kind, Cache | Store | Browser | Distribution)
                || matches!(tool, "Ollama" | "Hugging Face Hub"),
            blocked,
            observed,
        });
    }

    fn node(&mut self) {
        use StorageKind::*;
        let npm = self.path(
            "npm_config_cache",
            self.path("NPM_CONFIG_CACHE", self.home.join(".npm")),
        );
        self.add(
            "Node.js",
            "npm",
            Cache,
            npm,
            "npm_config_cache / NPM_CONFIG_CACHE / ~/.npm",
            "Registry responses and downloaded packages",
        );
        let pnpm = self.path("PNPM_HOME", self.data.join("pnpm"));
        self.add(
            "Node.js",
            "pnpm",
            Store,
            self.path(
                "PNPM_STORE_DIR",
                self.path(
                    "pnpm_config_store_dir",
                    self.path("npm_config_store_dir", pnpm.join("store")),
                ),
            ),
            "PNPM_STORE_DIR / pnpm_config_store_dir / npm_config_store_dir / PNPM_HOME / XDG data",
            "Content-addressable package store shared by projects",
        );
        self.add(
            "Node.js",
            "Yarn",
            Cache,
            self.path("YARN_CACHE_FOLDER", self.cache.join("yarn")),
            "YARN_CACHE_FOLDER / XDG cache",
            "Yarn package archives",
        );
        self.add(
            "Node.js",
            "Yarn Berry",
            Store,
            self.path("YARN_GLOBAL_FOLDER", self.home.join(".yarn/berry"))
                .join("cache"),
            "YARN_GLOBAL_FOLDER / ~/.yarn/berry",
            "Global Yarn package archives",
        );
        let bun = self.path("BUN_INSTALL", self.home.join(".bun"));
        self.add(
            "Node.js",
            "Bun",
            Store,
            self.path("BUN_INSTALL_CACHE_DIR", bun.join("install/cache")),
            "BUN_INSTALL_CACHE_DIR / BUN_INSTALL",
            "Bun package downloads",
        );
        self.add(
            "Node.js",
            "Corepack",
            Store,
            self.path("COREPACK_HOME", self.cache.join("node/corepack")),
            "COREPACK_HOME / XDG cache",
            "Downloaded package manager versions",
        );
        self.add(
            "Node.js",
            "Electron",
            Cache,
            self.path("ELECTRON_CACHE", self.cache.join("electron")),
            "ELECTRON_CACHE / XDG cache",
            "Electron runtime downloads",
        );
        self.add(
            "Node.js",
            "electron-builder",
            Cache,
            self.path(
                "ELECTRON_BUILDER_CACHE",
                self.cache.join("electron-builder"),
            ),
            "ELECTRON_BUILDER_CACHE / XDG cache",
            "Packaging tools and downloads",
        );
        if self
            .vars
            .get("PLAYWRIGHT_BROWSERS_PATH")
            .is_none_or(|s| s != "0")
        {
            self.add(
                "Node.js",
                "Playwright",
                Browser,
                self.path("PLAYWRIGHT_BROWSERS_PATH", self.cache.join("ms-playwright")),
                "PLAYWRIGHT_BROWSERS_PATH / XDG cache",
                "Browser binaries for automated tests",
            );
        }
        self.add(
            "Node.js",
            "Puppeteer",
            Browser,
            self.path("PUPPETEER_CACHE_DIR", self.home.join(".cache/puppeteer")),
            "PUPPETEER_CACHE_DIR / ~/.cache",
            "Browser binaries used by Puppeteer",
        );
        for (tool, key, folder) in [
            ("Nx", "NX_CACHE_DIRECTORY", "nx"),
            ("Turborepo", "TURBO_CACHE_DIR", "turbo"),
        ] {
            self.add(
                "Node.js",
                tool,
                Cache,
                self.path(key, self.cache.join(folder)),
                key,
                "Shared framework task outputs when configured outside a project",
            );
        }
        self.add(
            "Node.js",
            "Next.js",
            Cache,
            self.cache.join("next"),
            "XDG cache / next",
            "Possible shared framework downloads",
        );
    }

    fn python(&mut self) {
        use StorageKind::*;
        self.add(
            "Python",
            "pip",
            Cache,
            self.path("PIP_CACHE_DIR", self.cache.join("pip")),
            "PIP_CACHE_DIR / XDG cache",
            "HTTP responses and built wheels",
        );
        self.add(
            "Python",
            "uv",
            Cache,
            self.path("UV_CACHE_DIR", self.cache.join("uv")),
            "UV_CACHE_DIR / XDG cache",
            "Python downloads and build cache",
        );
        self.add(
            "Python",
            "uv tools",
            Environment,
            self.path("UV_TOOL_DIR", self.data.join("uv/tools")),
            "UV_TOOL_DIR / XDG data",
            "Installed Python tools and isolated environments",
        );
        let poetry = self.path("POETRY_CACHE_DIR", self.cache.join("pypoetry"));
        for (name, folder) in [
            ("Poetry artifacts", "artifacts"),
            ("Poetry repositories", "cache/repositories"),
        ] {
            self.add(
                "Python",
                name,
                Cache,
                poetry.join(folder),
                "POETRY_CACHE_DIR / XDG cache",
                "Downloaded distributions and repository metadata",
            );
        }
        self.add(
            "Python",
            "Poetry environments",
            Environment,
            self.path("POETRY_VIRTUALENVS_PATH", poetry.join("virtualenvs")),
            "POETRY_VIRTUALENVS_PATH / Poetry cache",
            "Poetry-managed virtual environments",
        );
        let pipx = self.path("PIPX_HOME", self.data.join("pipx"));
        self.add(
            "Python",
            "pipx",
            Environment,
            pipx.join("venvs"),
            "PIPX_HOME / XDG data",
            "Installed command-line tools and their environments",
        );
        if !self.vars.contains_key("PIPX_HOME") {
            self.add(
                "Python",
                "pipx legacy",
                Environment,
                self.home.join(".local/pipx/venvs"),
                "~/.local/pipx/venvs",
                "Older pipx environments",
            );
        }
        self.add(
            "Python",
            "virtualenvwrapper",
            Environment,
            self.path("WORKON_HOME", self.home.join(".virtualenvs")),
            "WORKON_HOME / ~/.virtualenvs",
            "User-managed virtual environments",
        );
        if let Some(path) = self.vars.get("VIRTUAL_ENV") {
            self.add(
                "Python",
                "Python virtual environment",
                Environment,
                path.into(),
                "VIRTUAL_ENV",
                "Active virtual environment",
            );
        }
        let conda = self.vars.get("CONDA_PREFIX").map(PathBuf::from);
        if let Some(prefix) = &conda {
            self.add(
                "Python",
                "Conda active environment",
                Environment,
                prefix.clone(),
                "CONDA_PREFIX",
                "Active interpreter and installed packages",
            );
        }
        for (key, folder, kind, name) in [
            ("CONDA_ENVS_PATH", "envs", Environment, "Conda environments"),
            ("CONDA_PKGS_DIRS", "pkgs", Store, "Conda packages"),
        ] {
            if let Some(list) = self.vars.get(key) {
                for path in std::env::split_paths(list).take(32) {
                    self.add("Python", name, kind, path, key, "Conda-managed storage");
                }
                if std::env::split_paths(list).count() > 32 {
                    self.report.warnings.push(format!(
                        "{key} contains more than 32 paths. Only the first 32 were checked."
                    ));
                }
            } else {
                for base in [
                    ".conda",
                    "miniconda3",
                    "anaconda3",
                    "miniforge3",
                    "mambaforge",
                ] {
                    self.add(
                        "Python",
                        name,
                        kind,
                        self.home.join(base).join(folder),
                        "Conda home layout",
                        "Conda-managed storage",
                    );
                }
                if let Some(prefix) = &conda
                    && let Some(parent) = prefix.parent()
                    && parent.file_name().is_some_and(|p| p == "envs")
                    && let Some(base) = parent.parent()
                {
                    let location = base.join(folder);
                    if !self
                        .report
                        .locations
                        .iter()
                        .any(|l| Path::new(&l.path) == location)
                    {
                        self.add(
                            "Python",
                            name,
                            kind,
                            location,
                            "CONDA_PREFIX parent",
                            "Conda-managed storage",
                        );
                    }
                }
            }
        }
    }

    fn jvm(&mut self) {
        use StorageKind::*;
        let maven = self.path("MAVEN_USER_HOME", self.home.join(".m2"));
        self.add(
            "JVM",
            "Maven",
            Store,
            self.path("MAVEN_REPO_LOCAL", maven.join("repository")),
            "MAVEN_REPO_LOCAL / MAVEN_USER_HOME / ~/.m2",
            "Local repository including installed libraries",
        );
        let gradle = self.path("GRADLE_USER_HOME", self.home.join(".gradle"));
        for (name, folder, kind, purpose) in [
            (
                "Gradle",
                "caches",
                Cache,
                "Dependency and build caches shared with Android builds",
            ),
            (
                "Gradle wrapper",
                "wrapper/dists",
                Distribution,
                "Downloaded Gradle distributions",
            ),
            (
                "Gradle JDKs",
                "jdks",
                Toolchain,
                "Gradle-managed Java toolchains",
            ),
        ] {
            self.add(
                "JVM",
                name,
                kind,
                gradle.join(folder),
                "GRADLE_USER_HOME / ~/.gradle",
                purpose,
            );
        }
        self.add(
            "JVM",
            "Kotlin",
            Cache,
            self.path("KOTLIN_USER_HOME", self.home.join(".kotlin"))
                .join("caches"),
            "KOTLIN_USER_HOME / ~/.kotlin",
            "Kotlin build tooling caches",
        );
        self.add(
            "JVM",
            "Kotlin/Native",
            Toolchain,
            self.path("KONAN_DATA_DIR", self.home.join(".konan"))
                .join("dependencies"),
            "KONAN_DATA_DIR / ~/.konan",
            "Compiler dependencies and native toolchains",
        );
        let sdkman = self.path("SDKMAN_DIR", self.home.join(".sdkman"));
        for (name, folder) in [("SDKMAN! Java", "java"), ("SDKMAN! Kotlin", "kotlin")] {
            self.add(
                "JVM",
                name,
                Toolchain,
                sdkman.join("candidates").join(folder),
                "SDKMAN_DIR / ~/.sdkman",
                "Installed SDK versions",
            );
        }
        if let Some(path) = self.vars.get("JAVA_HOME") {
            self.add(
                "JVM",
                "JDK",
                Toolchain,
                path.into(),
                "JAVA_HOME",
                "Selected Java installation",
            );
        }
    }

    fn systems(&mut self) {
        use StorageKind::*;
        let cargo = self.path("CARGO_HOME", self.home.join(".cargo"));
        for (name, folder, kind, purpose) in [
            (
                "Cargo registry",
                "registry",
                Store,
                "Registry index, archives and unpacked sources",
            ),
            (
                "Cargo Git",
                "git",
                Store,
                "Git mirrors and dependency checkouts",
            ),
            (
                "Cargo downloads",
                "registry/cache",
                Cache,
                "Downloaded crate archives only. Included in the registry when scanned together.",
            ),
        ] {
            self.add(
                "Rust",
                name,
                kind,
                cargo.join(folder),
                "CARGO_HOME / ~/.cargo",
                purpose,
            );
        }
        self.add(
            "Rust",
            "rustup",
            Toolchain,
            self.path("RUSTUP_HOME", self.home.join(".rustup"))
                .join("toolchains"),
            "RUSTUP_HOME / ~/.rustup",
            "Installed Rust compilers and standard libraries",
        );
        let gopath = self
            .vars
            .get("GOPATH")
            .and_then(|p| std::env::split_paths(p).next())
            .unwrap_or_else(|| self.home.join("go"));
        self.add(
            "Go",
            "Go modules",
            Store,
            self.path("GOMODCACHE", gopath.join("pkg/mod")),
            "GOMODCACHE / first GOPATH / ~/go",
            "Downloaded Go modules and archives",
        );
        if self.vars.get("GOCACHE").is_none_or(|s| s != "off") {
            self.add(
                "Go",
                "Go build",
                Cache,
                self.path("GOCACHE", self.cache.join("go-build")),
                "GOCACHE / XDG cache",
                "Compiled objects and test results",
            );
        }
    }

    fn mobile(&mut self) {
        use StorageKind::*;
        let sdk = self.path(
            "ANDROID_HOME",
            self.path("ANDROID_SDK_ROOT", self.home.join("Android/Sdk")),
        );
        self.add(
            "Android",
            "Android SDK",
            Sdk,
            sdk,
            "ANDROID_HOME / ANDROID_SDK_ROOT / ~/Android/Sdk",
            "Installed SDK components and system images",
        );
        let android = self.path("ANDROID_USER_HOME", self.home.join(".android"));
        let emulator = self.path("ANDROID_EMULATOR_HOME", android.clone());
        self.add(
            "Android",
            "Android emulator",
            Emulator,
            self.path("ANDROID_AVD_HOME", emulator.join("avd")),
            "ANDROID_AVD_HOME / ANDROID_EMULATOR_HOME / ANDROID_USER_HOME",
            "Virtual device disks and snapshots",
        );
        self.add(
            "Android",
            "Android tools",
            Cache,
            android.join("cache"),
            "ANDROID_USER_HOME / ~/.android",
            "Android tool downloads",
        );
        self.add(
            "Android",
            "Android build",
            Cache,
            android.join("build-cache"),
            "ANDROID_USER_HOME / ~/.android",
            "Legacy Android build output",
        );
        self.add(
            "Android",
            "Android build",
            Cache,
            self.cache.join("android-build-cache"),
            "XDG cache / android-build-cache",
            "Legacy Android build output",
        );
        self.add(
            "Dart",
            "Dart pub",
            Store,
            self.path("PUB_CACHE", self.home.join(".pub-cache")),
            "PUB_CACHE / ~/.pub-cache",
            "Dart and Flutter packages, Git checkouts and global tools",
        );
        if let Some(root) = self.vars.get("FLUTTER_ROOT") {
            self.add(
                "Flutter",
                "Flutter",
                Toolchain,
                Path::new(root).join("bin/cache"),
                "FLUTTER_ROOT/bin/cache",
                "Engine artifacts, cached tools and the Dart SDK",
            );
        } else {
            for base in ["flutter", "development/flutter", "sdk/flutter"] {
                self.add(
                    "Flutter",
                    "Flutter",
                    Toolchain,
                    self.home.join(base).join("bin/cache"),
                    "Flutter SDK layout",
                    "Engine artifacts, cached tools and the Dart SDK",
                );
            }
        }
        self.add(
            "Flutter",
            "Flutter cache",
            Cache,
            self.cache.join("flutter"),
            "XDG cache / flutter",
            "Shared Flutter tool cache",
        );
        self.add(
            "Node.js",
            "Expo",
            Cache,
            self.path("EXPO_HOME", self.home.join(".expo"))
                .join("cache"),
            "EXPO_HOME / ~/.expo",
            "Expo tool downloads and cached assets",
        );
        self.add(
            "Node.js",
            "Expo CLI",
            Cache,
            self.cache.join("expo"),
            "XDG cache / expo",
            "Expo CLI cached resources",
        );
    }
}

impl Config {
    pub(crate) fn include_environment(&mut self, mut location: Location) -> Result<(), String> {
        let path = Path::new(&location.path);
        let policy = Policy::new(self)?;
        if let Some(reason) = location
            .blocked
            .clone()
            .or_else(|| policy.environment_issue(path))
        {
            return Err(reason);
        }
        if self.environments.len() >= 32 && !self.environments.contains_key(&location.path) {
            return Err("Select up to 32 environment locations".into());
        }
        if self.environments.get(&location.path).is_some_and(|s| {
            (s.location.category == StorageKind::Model) != (location.category == StorageKind::Model)
        }) {
            return Err("This location already belongs to another inventory.".into());
        }
        if self
            .environments
            .keys()
            .any(|p| p != &location.path && (path.starts_with(p) || Path::new(p).starts_with(path)))
            || self
                .roots
                .iter()
                .any(|p| p != &location.path && Path::new(p).starts_with(path))
        {
            return Err(
                "This location overlaps a selected folder. Review the existing scope first.".into(),
            );
        }
        let observed = location
            .observed
            .take()
            .ok_or("Rediscover this location before selecting it")?;
        let fd = scanner::open_folder(path).map_err(|_| "Location no longer available")?;
        if !observed.matches(&fd) {
            return Err("Location changed. Discover it again before approving.".into());
        }
        let grant = RootGrant::from_fd(&fd, self.generation + 1)?;
        let mut added_root = self
            .environments
            .get(&location.path)
            .is_some_and(|s| s.added_root);
        let root = self.roots.iter().find(|root| path.starts_with(root));
        if let Some(root) = root
            && root != &location.path
        {
            let parent =
                scanner::open_folder(Path::new(root)).map_err(|_| "Scan root unavailable")?;
            if !self.grants.get(root).is_some_and(|r| r.matches(&parent)) {
                return Err("Approve the scan root again in Settings".into());
            }
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .ok_or("Invalid location")?;
            let child = identity::open_relative(&parent, relative)
                .map_err(|_| "Location is outside the approved mount")?;
            if !grant.matches(&child) {
                return Err("Location identity changed".into());
            }
        } else if root.is_some() {
            self.grants.insert(location.path.clone(), grant.clone());
        } else {
            self.approve_root(&location.path)?;
            if self.grants.get(&location.path) != Some(&grant) {
                return Err("Location identity changed during approval".into());
            }
            added_root = true;
        }
        self.environments.insert(
            location.path.clone(),
            Selection {
                location,
                grant,
                added_root,
            },
        );
        Ok(())
    }

    pub(crate) fn remove_environment(&mut self, id: &str) -> Result<(), String> {
        let path = self
            .environments
            .iter()
            .find(|(_, s)| s.location.id == id)
            .map(|(p, _)| p.clone())
            .ok_or("Unknown environment selection")?;
        let selection = self.environments.remove(&path).unwrap();
        if selection.added_root {
            self.roots.retain(|p| p != &path);
            self.grants.remove(&path);
        }
        Ok(())
    }
}
