//! Model inventory is derived from the ordinary scanner's observations.
//! Only manifest metadata and local link text are read, never weight contents.
use crate::{
    environment::{Catalog, Discovery, Location, StorageKind},
    model::{Config, Size},
    policy::{self, Policy},
    scanner::{self, Control},
};
use rustix::{
    fd::BorrowedFd,
    fs::{self, FileType, Mode, OFlags, ResolveFlags, Stat},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

const VARIABLES: &[&str] = &[
    "HOME",
    "XDG_CACHE_HOME",
    "OLLAMA_MODELS",
    "HF_HOME",
    "HF_HUB_CACHE",
    "HUGGINGFACE_HUB_CACHE",
    "HF_DATASETS_CACHE",
    "TRANSFORMERS_CACHE",
    "TORCH_HOME",
    "KERAS_HOME",
];

fn settings() -> BTreeMap<String, String> {
    VARIABLES
        .iter()
        .filter_map(|key| {
            std::env::var_os(key)
                .map(|value| (key.to_string(), value.to_string_lossy().into_owned()))
        })
        .collect()
}

pub fn discover_local(config: &Config) -> Result<Discovery, String> {
    discover(config, &settings())
}

pub fn discover(config: &Config, vars: &BTreeMap<String, String>) -> Result<Discovery, String> {
    let mut catalog = Catalog::new(config, vars)?;
    let home = catalog.home.clone();
    let cache = catalog.cache.clone();
    let path = |key: &str, fallback: PathBuf| crate::environment::base(vars, key, fallback);
    catalog.add(
        "Ollama",
        "Ollama",
        StorageKind::Model,
        path("OLLAMA_MODELS", home.join(".ollama/models")),
        "OLLAMA_MODELS / ~/.ollama/models",
        "Tagged manifests and content-addressed blobs",
    );
    // The standard system service directory is under /usr. Its protection is
    // unconditional, so display the limitation without probing that tree.
    if !vars.contains_key("OLLAMA_MODELS") && catalog.report.locations.is_empty() {
        catalog.report.warnings.push("Ollama’s system location /usr/share/ollama/.ollama/models is protected. Only user-accessible libraries can be included.".into());
    }
    let hf = path("HF_HOME", cache.join("huggingface"));
    let hub = path(
        "HF_HUB_CACHE",
        path("HUGGINGFACE_HUB_CACHE", hf.join("hub")),
    );
    let transformers = path("TRANSFORMERS_CACHE", hf.join("transformers"));
    let mut add = |ecosystem, tool, path, source, purpose| {
        catalog.add(ecosystem, tool, StorageKind::Model, path, source, purpose);
    };
    add(
        "Hugging Face",
        "Hugging Face Hub",
        hub.clone(),
        "HF_HUB_CACHE / HUGGINGFACE_HUB_CACHE / HF_HOME/hub",
        "Model repositories, revision snapshots and shared blobs",
    );
    if transformers != hub {
        add(
            "Hugging Face",
            "Transformers",
            transformers,
            "TRANSFORMERS_CACHE / HF_HOME/transformers",
            "Downloaded weights and legacy framework cache",
        );
    }
    add(
        "Hugging Face",
        "Hugging Face datasets",
        path("HF_DATASETS_CACHE", hf.join("datasets")),
        "HF_DATASETS_CACHE / HF_HOME/datasets",
        "Processed datasets and downloads",
    );
    for folder in [".lmstudio/models", ".cache/lm-studio/models"] {
        add(
            "LM Studio",
            "LM Studio",
            home.join(folder),
            "LM Studio model directory",
            "Local model files and GGUF downloads",
        );
    }
    add(
        "PyTorch",
        "Torch Hub",
        path("TORCH_HOME", cache.join("torch")).join("hub"),
        "TORCH_HOME/hub / XDG cache",
        "Framework cache and downloaded checkpoints",
    );
    let keras = path("KERAS_HOME", home.join(".keras"));
    add(
        "TensorFlow / Keras",
        "Keras models",
        keras.join("models"),
        "KERAS_HOME/models / ~/.keras/models",
        "Keras and TensorFlow model weights",
    );
    add(
        "TensorFlow / Keras",
        "Keras datasets",
        keras.join("datasets"),
        "KERAS_HOME/datasets / ~/.keras/datasets",
        "Cached datasets",
    );
    Ok(catalog.finish())
}

/// The caller supplies only a path returned by the native picker.
pub fn custom(config: &Config, path: &Path, lm_studio: bool) -> Result<Location, String> {
    let vars = settings();
    let mut catalog = Catalog::new(config, &vars)?;
    let tool = if lm_studio {
        "LM Studio"
    } else {
        "Custom models"
    };
    catalog.add(
        tool,
        tool,
        StorageKind::Model,
        path.to_path_buf(),
        "Native folder selection",
        "Local weights, checkpoints and other files",
    );
    catalog
        .finish()
        .locations
        .into_iter()
        .next()
        .ok_or_else(|| {
            "Choose an accessible model folder outside protected and excluded paths.".into()
        })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub exclusive: Size,
    pub shared: Size,
    pub unattributed: Size,
    pub items: Vec<Model>,
    pub partial: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub name: String,
    pub path: String,
    pub category: String,
    pub format: String,
    pub revision: Option<String>,
    pub confidence: String,
    pub modified: i64,
    pub logical: Option<u64>,
    pub exclusive: Option<Size>,
    pub shared: Size,
    pub partial: bool,
}

pub(crate) fn possible_model(name: &str) -> bool {
    matches!(name, ".ollama" | ".lmstudio" | "huggingface" | "lm-studio")
        || name.starts_with("models--")
        || name.starts_with("datasets--")
        || name.rsplit_once('.').is_some_and(|(_, ext)| {
            [
                "gguf",
                "safetensors",
                "onnx",
                "pt",
                "pth",
                "ckpt",
                "checkpoint",
                "keras",
                "h5",
            ]
            .iter()
            .any(|suffix| ext.eq_ignore_ascii_case(suffix))
                || ext.eq_ignore_ascii_case("bin") && name.starts_with("pytorch_model")
        })
}

fn format(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    if name.ends_with(".weights.h5") || name.ends_with(".keras") || name.ends_with(".h5") {
        return "Keras / HDF5";
    }
    if name.ends_with(".ckpt.index") || name.contains(".data-") && name.contains("-of-") {
        return "TensorFlow checkpoint";
    }
    match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("gguf") => "GGUF",
        Some("safetensors") => "SafeTensors",
        Some("onnx") => "ONNX",
        Some("pt" | "pth" | "ckpt" | "checkpoint") => "Checkpoint",
        Some("bin") if name.starts_with("pytorch_model") => "PyTorch weights",
        _ => "Unknown",
    }
}

const MAX_FILES: usize = 100_000;
pub(crate) const MAX_ITEMS: usize = 10_000;
const MANIFEST_LIMIT: u64 = 256 * 1024;
const MAX_MANIFEST_BYTES: usize = 16 * 1024 * 1024;

type Inode = (u64, u64);

pub(crate) struct File {
    path: PathBuf,
    inode: Inode,
    bytes: Size,
    modified: i64,
    hard_link: bool,
    charged: bool,
    kind: Content,
}

enum Content {
    Regular,
    Alias(Option<PathBuf>),
    Manifest(Option<Vec<Layer>>),
}

#[derive(Default)]
pub(crate) struct Budget {
    files: AtomicUsize,
    manifest_bytes: AtomicUsize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    schema_version: u8,
    config: Option<Layer>,
    layers: Vec<Layer>,
}

#[derive(Deserialize)]
struct Layer {
    digest: String,
    size: Option<u64>,
}

fn read_manifest(
    fd: BorrowedFd<'_>,
    name: &str,
    stat: &Stat,
    budget: &Budget,
) -> Option<Vec<Layer>> {
    let length = u64::try_from(stat.st_size).ok()?;
    if length > MANIFEST_LIMIT
        || budget
            .manifest_bytes
            .fetch_add(length as usize, Ordering::Relaxed)
            + length as usize
            > MAX_MANIFEST_BYTES
    {
        return None;
    }
    let file = fs::openat2(
        fd,
        name,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
    )
    .ok()?;
    let identity = crate::identity::Identity::from(stat);
    if crate::identity::Identity::from(&fs::fstat(&file).ok()?) != identity {
        return None;
    }
    let mut file = std::fs::File::from(file);
    let mut bytes = Vec::with_capacity(length as usize);
    file.by_ref()
        .take(length + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 != length
        || crate::identity::Identity::from(&fs::fstat(&file).ok()?) != identity
    {
        return None;
    }
    let mut manifest: Manifest = serde_json::from_slice(&bytes).ok()?;
    if manifest.schema_version != 2 || manifest.layers.is_empty() || manifest.layers.len() > 1024 {
        return None;
    }
    manifest.layers.extend(manifest.config);
    for layer in &mut manifest.layers {
        let hash = layer.digest.strip_prefix("sha256:")?;
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        layer.digest = format!("sha256-{}", hash.to_ascii_lowercase());
    }
    Some(manifest.layers)
}

// Resolve a Hugging Face snapshot link as a lexical reference to an observed
// sibling blob. Never open a symlink or use its contents as a filesystem path.
fn blob_target(fd: BorrowedFd<'_>, name: &str, relative: &Path) -> Option<PathBuf> {
    let link = fs::readlinkat(fd, name, Vec::new()).ok()?;
    let text = link.to_str().ok()?;
    let mut parts = relative.iter();
    let repository = parts.next()?;
    if parts.next()? != "snapshots" {
        return None;
    }
    let mut target = text.split('/');
    for _ in 0..parts.count() {
        if target.next()? != ".." {
            return None;
        }
    }
    if target.next()? != "blobs" {
        return None;
    }
    let blob = target.next()?;
    if blob.is_empty() || blob == "." || blob == ".." || target.next().is_some() {
        return None;
    }
    Some(Path::new(repository).join("blobs").join(blob))
}

impl Budget {
    pub(crate) fn capture(
        &self,
        location: &Location,
        policy: &Policy<'_>,
        fd: BorrowedFd<'_>,
        path: &Path,
        stat: &Stat,
    ) -> Option<File> {
        let relative = path.strip_prefix(&location.path).ok()?;
        let name = relative.file_name()?.to_str()?;
        let symlink = FileType::from_raw_mode(stat.st_mode) == FileType::Symlink;
        let manifest = location.tool == "Ollama"
            && relative.starts_with("manifests")
            && relative.components().count() >= 5;
        let alias = symlink
            && location.tool == "Hugging Face Hub"
            && relative.iter().nth(1).is_some_and(|p| p == "snapshots");
        if symlink && !alias && !manifest
            || relative.iter().any(|p| {
                p.to_str().is_some_and(|name| {
                    policy::sensitive(name) || matches!(name, "token" | "stored_tokens" | "tokens")
                })
            })
            || policy.environment_issue(path).is_some()
        {
            return None;
        }
        if self.files.fetch_add(1, Ordering::Relaxed) >= MAX_FILES {
            return None;
        }
        let kind = if manifest {
            let layers = if !symlink && format(name) == "Unknown" && stat.st_nlink == 1 {
                read_manifest(fd, name, stat, self)
            } else {
                None
            };
            Content::Manifest(layers)
        } else if alias {
            Content::Alias(blob_target(fd, name, relative))
        } else {
            Content::Regular
        };
        Some(File {
            path: relative.to_owned(),
            inode: (stat.st_dev, stat.st_ino),
            bytes: scanner::size(stat),
            modified: stat.st_mtime,
            hard_link: stat.st_nlink > 1,
            charged: !symlink,
            kind,
        })
    }

    pub(crate) fn limited(&self) -> bool {
        self.files.load(Ordering::Relaxed) > MAX_FILES
    }
}

impl File {
    pub(crate) fn duplicate(&mut self) {
        self.charged = false;
    }
}

#[derive(Default)]
struct Draft {
    payload: BTreeSet<Inode>,
    formats: BTreeSet<&'static str>,
    modified: i64,
    partial: bool,
}

impl Draft {
    fn reference(&mut self, file: Option<&File>, name: &str) {
        self.formats.insert(format(name));
        if let Some(file) = file {
            self.payload.insert(file.inode);
            self.modified = self.modified.max(file.modified);
        } else {
            self.partial = true;
        }
    }
}

type Key = (String, String, Option<String>, PathBuf);
type Drafts = BTreeMap<Key, Draft>;

fn snapshot(file: &File, files: &BTreeMap<PathBuf, File>, rows: &mut Drafts) -> bool {
    let mut parts = file.path.iter();
    let Some(repo) = parts.next().and_then(|s| s.to_str()) else {
        return false;
    };
    let (prefix, category) = if repo.starts_with("models--") {
        ("models--", "Model revision")
    } else if repo.starts_with("datasets--") {
        ("datasets--", "Dataset cache")
    } else {
        return false;
    };
    if parts.next().is_none_or(|s| s != "snapshots") {
        return false;
    }
    let Some(revision) = parts.next().and_then(|s| s.to_str()) else {
        return false;
    };
    let name = repo.trim_start_matches(prefix).replace("--", "/");
    let path = Path::new(repo).join("snapshots").join(revision);
    let row = rows
        .entry((category.into(), name, Some(revision.into()), path))
        .or_default();
    let source = match &file.kind {
        Content::Alias(target) => target
            .as_ref()
            .and_then(|p| files.get(p))
            .filter(|f| matches!(f.kind, Content::Regular)),
        _ => Some(file),
    };
    row.reference(source, file.path.file_name().unwrap().to_str().unwrap());
    true
}

fn ollama(file: &File, files: &BTreeMap<PathBuf, File>, rows: &mut Drafts) {
    let Content::Manifest(layers) = &file.kind else {
        return;
    };
    let mut components = file
        .path
        .iter()
        .skip(1)
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let tag = components.pop();
    let name = components.join("/");
    let row = rows
        .entry(("Downloaded model".into(), name, tag, file.path.clone()))
        .or_default();
    row.modified = file.modified;
    let Some(layers) = layers else {
        row.partial = true;
        return;
    };
    for layer in layers {
        let blob = files
            .get(&Path::new("blobs").join(&layer.digest))
            .filter(|blob| {
                matches!(blob.kind, Content::Regular)
                    && layer.size.is_none_or(|n| n == blob.bytes.apparent)
            });
        row.reference(blob, "");
    }
}

fn classify(
    location: &Location,
    files: &BTreeMap<PathBuf, File>,
    control: &Control,
) -> Result<Drafts, String> {
    let mut rows = Drafts::new();
    for (i, file) in files.values().enumerate() {
        if i % 256 == 0 {
            control.checkpoint(false)?;
        }
        let tool = location.tool.as_str();
        if tool == "Ollama" {
            ollama(file, files, &mut rows);
            continue;
        }
        if tool == "Hugging Face Hub" && snapshot(file, files, &mut rows) {
            continue;
        }
        if !matches!(file.kind, Content::Regular) {
            continue;
        }
        let name = file.path.file_name().unwrap().to_str().unwrap();
        let kind = format(name);
        let category = match tool {
            "Hugging Face datasets" | "Keras datasets" => "Dataset cache",
            "Torch Hub" | "Transformers" if kind == "Unknown" => "Framework cache",
            "Hugging Face Hub" if file.path.iter().any(|p| p == "blobs") => continue,
            "Custom models" if kind != "Unknown" => "Custom checkpoint",
            "Custom models" | "LM Studio" if kind == "Unknown" => "Unknown storage",
            _ if kind == "Unknown" => continue,
            _ => "Downloaded model",
        };
        let grouped = matches!(
            category,
            "Dataset cache" | "Framework cache" | "Unknown storage"
        );
        let (name, path) = if grouped {
            (category.to_owned(), PathBuf::new())
        } else {
            (name.to_string(), file.path.clone())
        };
        rows.entry((category.into(), name, None, path))
            .or_default()
            .reference(Some(file), file.path.file_name().unwrap().to_str().unwrap());
    }
    Ok(rows)
}

pub(crate) fn inventory(
    location: &Location,
    files: Vec<File>,
    total: Size,
    partial: bool,
    remaining: &mut usize,
    control: &Control,
) -> Result<Library, String> {
    let mut library = Library {
        partial,
        ..Default::default()
    };
    let files: BTreeMap<_, _> = files.into_iter().map(|f| (f.path.clone(), f)).collect();
    let rows = classify(location, &files, control)?;
    let mut owners = HashMap::<Inode, usize>::new();
    for draft in rows.values() {
        for inode in &draft.payload {
            *owners.entry(*inode).or_default() += 1;
        }
    }
    let mut records = HashMap::<Inode, &File>::new();
    for file in files.values() {
        if matches!(file.kind, Content::Regular)
            && (file.charged || !records.contains_key(&file.inode))
        {
            records.insert(file.inode, file);
        }
    }
    let mut shared = BTreeSet::new();
    let incomplete = partial || rows.values().any(|r| r.partial);
    for (index, ((category, name, revision, path), row)) in rows.into_iter().enumerate() {
        if index % 256 == 0 {
            control.checkpoint(false)?;
        }
        if library.items.len() == *remaining {
            library.warnings.push(
                "Inventory limited to 10,000 records. Remaining storage is unattributed.".into(),
            );
            library.partial = true;
            break;
        }
        let mut logical = 0u64;
        let mut exclusive = Size::default();
        let mut referenced = Size::default();
        for inode in row.payload {
            let file = records[&inode];
            logical = logical.saturating_add(file.bytes.apparent);
            if file.hard_link || owners[&inode] > 1 {
                referenced += file.bytes;
                if file.charged && shared.insert(inode) {
                    library.shared += file.bytes;
                }
            } else if !incomplete && file.charged && category != "Unknown storage" {
                exclusive += file.bytes;
            }
        }
        library.exclusive += exclusive;
        let mut formats = row.formats;
        formats.remove("Unknown");
        let format = match formats.len() {
            0 => "Unknown",
            1 => formats.first().unwrap(),
            _ => "Mixed",
        };
        if row.partial {
            library.partial = true;
            if library.warnings.is_empty() {
                library.warnings.push(
                    "Some manifests or snapshot links are invalid, inaccessible or missing blobs."
                        .into(),
                );
            }
        }
        library.items.push(Model {
            name,
            revision,
            path: Path::new(&location.path).join(path).display().to_string(),
            confidence: if row.partial {
                "Low"
            } else if location.tool == "Ollama" || category == "Model revision" {
                "High"
            } else if format == "Unknown" {
                "Low"
            } else {
                "Medium"
            }
            .into(),
            exclusive: (!incomplete && category != "Unknown storage").then_some(exclusive),
            category,
            format: format.into(),
            modified: row.modified,
            logical: (!row.partial && !partial).then_some(logical),
            shared: referenced,
            partial: row.partial || partial,
        });
    }
    for inode in shared {
        if owners[&inode] < 2 {
            continue;
        }
        if library.items.len() >= *remaining {
            if !library.partial {
                library
                    .warnings
                    .push("Shared blob list limited to 10,000 records.".into());
                library.partial = true;
            }
            break;
        }
        let file = records[&inode];
        library.items.push(Model {
            name: file
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            path: Path::new(&location.path)
                .join(&file.path)
                .display()
                .to_string(),
            category: "Shared model blob".into(),
            format: "Unknown".into(),
            confidence: "High".into(),
            modified: file.modified,
            logical: Some(file.bytes.apparent),
            exclusive: Some(Size::default()),
            shared: file.bytes,
            revision: None,
            partial: false,
        });
    }
    *remaining -= library.items.len();
    library.unattributed = total.minus(library.exclusive).minus(library.shared);
    if partial {
        library
            .warnings
            .push("Partial observation. Exclusive ownership is unknown.".into());
    }
    if incomplete && !partial {
        library
            .warnings
            .push("Incomplete references prevent reliable exclusive attribution.".into());
    }
    Ok(library)
}
