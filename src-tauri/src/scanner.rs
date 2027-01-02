pub use crate::policy::validate_root;
use crate::{
    detection,
    fingerprint::{DirectoryHash, TreeHash},
    identity::{Binding, Identity},
    model::*,
    models,
    policy::{self, Policy},
};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags, ResolveFlags, Stat};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub const MAX_NODES: usize = 250_000;
const LARGE_FILE: u64 = 64 * 1024 * 1024;
const MAX_LINKS: usize = 500_000;
pub use crate::session::Control;

#[derive(serde::Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub files: u64,
    pub directories: u64,
    pub allocated: u64,
    pub path: String,
}

pub fn validate_settings(s: &Settings) -> Result<GlobSet, String> {
    if !(1..=128).contains(&s.depth)
        || !(1..=8).contains(&s.concurrency)
        || !(1..=100).contains(&s.retention)
        || s.exclusions.len() > 64
    {
        return Err("Settings outside the supported range".into());
    }
    let mut rules = GlobSetBuilder::new();
    for pattern in &s.exclusions {
        if pattern.is_empty()
            || pattern.len() > 256
            || pattern.starts_with('/')
            || pattern.contains('\0')
            || pattern.split('/').any(|p| p == "..")
        {
            return Err("Use relative exclusion patterns without parent traversal".into());
        }
        rules.add(
            GlobBuilder::new(pattern)
                .literal_separator(true)
                .build()
                .map_err(|e| e.to_string())?,
        );
    }
    rules.build().map_err(|e| e.to_string())
}

pub fn open_folder(path: &Path) -> rustix::io::Result<rustix::fd::OwnedFd> {
    fs::openat2(
        fs::CWD,
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )
}

struct Task {
    id: usize,
    root: usize,
    depth: u16,
    identity: Identity,
}
#[derive(Default)]
struct Listing {
    models: Vec<models::File>,
    hash: Option<[u8; 32]>,
    direct: Size,
    modified: i64,
    children: Vec<(String, Stat)>,
    markers: MarkerSet,
    partial: bool,
    evidence: Evidence,
    skipped: u64,
    limited: u64,
    links: u64,
    duplicates: u64,
}

struct Reader<'a> {
    model_roots: BTreeMap<&'a str, &'a crate::environment::Selection>,
    model_budget: models::Budget,
    roots: Vec<rustix::fd::OwnedFd>,
    config: &'a Config,
    control: &'a Control,
    policy: Policy<'a>,
    links: Mutex<HashSet<(u64, u64)>>,
    files: AtomicU64,
    directories: AtomicU64,
    allocated: AtomicU64,
    last: Mutex<Instant>,
    progress: &'a (dyn Fn(Progress) + Sync),
}
pub(crate) fn size(stat: &Stat) -> Size {
    Size {
        allocated: stat.st_blocks.max(0) as u64 * 512,
        apparent: stat.st_size.max(0) as u64,
    }
}
impl Reader<'_> {
    fn model_for(&self, path: &str) -> Option<&crate::environment::Selection> {
        if self.model_roots.is_empty() {
            return None;
        }
        Path::new(path)
            .ancestors()
            .find_map(|ancestor| self.model_roots.get(ancestor.to_str()?).copied())
    }
    fn tick(&self, path: &str) {
        if let Ok(mut last) = self.last.try_lock()
            && last.elapsed().as_millis() >= 120
        {
            *last = Instant::now();
            (self.progress)(Progress {
                files: self.files.load(Relaxed),
                directories: self.directories.load(Relaxed),
                allocated: self.allocated.load(Relaxed),
                path: path.into(),
            });
        }
    }
    fn read(&self, task: &Task, node: &Node) -> Result<Listing, String> {
        let worker = self.control.worker()?;
        let root = &self.roots[task.root];
        let base = Path::new(&self.config.roots[task.root]);
        let relative = Path::new(&node.path)
            .strip_prefix(base)
            .expect("relative directory");
        let target = if relative.as_os_str().is_empty() {
            Path::new(".")
        } else {
            relative
        };
        let mut out = Listing::default();
        if self.policy.excluded(Path::new(&node.path), relative) {
            out.partial = true;
            out.skipped = 1;
            return Ok(out);
        }
        let fd = fs::openat2(
            root,
            target,
            OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
        );
        let Ok(fd) = fd else {
            out.skipped = 1;
            out.partial = true;
            return Ok(out);
        };
        let model = self.model_for(&node.path);
        if let Some(selection) = model
            && selection.location.path == node.path
            && !selection.grant.matches(&fd)
        {
            out.partial = true;
            out.skipped = 1;
            return Ok(out);
        }
        let mut dir = Dir::new(fd).map_err(|e| e.to_string())?;
        let before = dir.stat().map_err(|e| e.to_string())?;
        let mut hash = DirectoryHash::new(&before);
        if !task.identity.same_object(Identity::from(&before)) {
            out.partial = true;
            out.skipped = 1;
            return Ok(out);
        }
        if task.identity != Identity::from(&before) {
            out.partial = true;
            out.skipped += 1;
        }
        out.direct = size(&before);
        out.modified = before.st_mtime;
        self.directories.fetch_add(1, Relaxed);
        self.allocated.fetch_add(out.direct.allocated, Relaxed);
        let mut count = 0;
        while let Some(entry) = dir.read() {
            count += 1;
            if count % 128 == 0 {
                worker.checkpoint()?;
                self.tick(&node.path);
            }
            let Ok(entry) = entry else {
                out.partial = true;
                out.skipped += 1;
                break;
            };
            let raw = entry.file_name();
            if matches!(raw.to_bytes(), b"." | b"..") {
                continue;
            }
            let Ok(name) = raw.to_str() else {
                out.partial = true;
                out.skipped += 1;
                continue;
            };
            let path = relative.join(name);
            if self.policy.excluded(&base.join(&path), &path) {
                out.evidence.excluded = true;
                out.partial = true;
                out.skipped += 1;
                continue;
            }
            out.evidence.sensitive |= policy::sensitive(name);
            out.evidence.model_data |= models::possible_model(name);
            let Ok(stat) = fs::statat(
                dir.fd().map_err(|e| e.to_string())?,
                raw,
                AtFlags::SYMLINK_NOFOLLOW,
            ) else {
                out.partial = true;
                out.skipped += 1;
                continue;
            };
            if entry.ino() != stat.st_ino || stat.st_dev != before.st_dev {
                out.partial = true;
                out.skipped += 1;
                continue;
            }
            let kind = FileType::from_raw_mode(stat.st_mode);
            hash.add(name, &stat);
            let mut model_file = if let Some(selection) = model
                && matches!(kind, FileType::RegularFile | FileType::Symlink)
            {
                self.model_budget.capture(
                    &selection.location,
                    &self.policy,
                    dir.fd().map_err(|e| e.to_string())?,
                    &base.join(&path),
                    &stat,
                )
            } else {
                None
            };
            if kind == FileType::Symlink {
                out.models.extend(model_file);
                out.links += 1;
                out.evidence.symlinks += 1;
                continue;
            }
            if !matches!(kind, FileType::Directory | FileType::RegularFile) {
                out.skipped += 1;
                out.evidence.special = true;
                out.partial = true;
                continue;
            }
            if detection::MARKERS.contains(&name)
                && (kind == FileType::RegularFile
                    || matches!(
                        name,
                        ".git"
                            | "debug"
                            | "release"
                            | "classes"
                            | "libs"
                            | "generated-sources"
                            | ".bin"
                            | ".pnpm"
                            | "lib"
                            | "Scripts"
                            | "bin"
                            | "deps"
                            | "incremental"
                    ))
            {
                out.markers.insert(name.into(), Marker::from(&stat));
            }

            if kind == FileType::Directory {
                if task.depth >= self.config.settings.depth {
                    out.partial = true;
                    out.limited += 1;
                    continue;
                }
                out.children.push((name.into(), stat));
            } else {
                self.files.fetch_add(1, Relaxed);
                if stat.st_nlink > 1 {
                    out.evidence.hard_links += 1;
                    let mut links = self.links.lock().unwrap();
                    if links.len() >= MAX_LINKS && !links.contains(&(stat.st_dev, stat.st_ino)) {
                        return Err("Hard-link limit reached. Choose a smaller scope.".into());
                    }
                    if !links.insert((stat.st_dev, stat.st_ino)) {
                        out.duplicates += 1;
                        if let Some(mut file) = model_file.take() {
                            file.duplicate();
                            out.models.push(file);
                        }
                        continue;
                    }
                }
                let bytes = size(&stat);
                out.models.extend(model_file);
                if stat.st_nlink > 1 {
                    out.evidence.shared += bytes;
                }
                self.allocated.fetch_add(bytes.allocated, Relaxed);
                out.modified = out.modified.max(stat.st_mtime);
                if bytes.allocated.max(bytes.apparent) >= LARGE_FILE {
                    out.children.push((name.into(), stat))
                } else {
                    out.direct += bytes
                }
            }
            if out.children.len() > MAX_NODES {
                return Err("Directory limit reached. Choose a smaller scope.".into());
            }
        }
        let after = dir.stat().map_err(|e| e.to_string())?;
        if Identity::from(&before) != Identity::from(&after)
            || (before.st_mtime, before.st_mtime_nsec) != (after.st_mtime, after.st_mtime_nsec)
        {
            out.partial = true;
            out.skipped += 1;
        }
        self.tick(&node.path);
        out.hash = hash.finish();
        out.evidence.directory_limit = out.hash.is_none();
        out.children.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }
}

fn make_node(id: usize, path: String, parent: Option<usize>, file: Option<Stat>) -> Node {
    let name = Path::new(&path)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let direct = file.as_ref().map(size).unwrap_or_default();
    Node {
        id,
        parent,
        path,
        name,
        size: direct,
        direct,
        modified: file.map_or(0, |s| s.st_mtime),
        project: None,
        category: None,
        children: 0,
        directory: file.is_none(),
        partial: false,
    }
}

pub fn scan(
    config: &Config,
    control: &Control,
    progress: impl Fn(Progress) + Sync,
) -> Result<Report, String> {
    if config.roots.is_empty() || config.roots.len() > 32 {
        return Err("Select 1 to 32 folders".into());
    }
    let policy = Policy::new(config)?;
    policy.validate_scope()?;
    let mut roots = Vec::new();
    let mut identities = Vec::new();
    let mut root_ids = Vec::new();
    let mut nodes = Vec::new();
    let mut work = VecDeque::new();
    for (i, path) in config.roots.iter().enumerate() {
        if config.roots[..i]
            .iter()
            .any(|other| Path::new(path).starts_with(other) || Path::new(other).starts_with(path))
        {
            return Err("Scan folders cannot overlap".into());
        }
        let root = open_folder(Path::new(path)).map_err(|e| format!("Cannot open {path}: {e}"))?;
        if !config
            .grants
            .get(path)
            .is_some_and(|grant| grant.matches(&root))
        {
            return Err(format!(
                "Folder approval required. Choose this folder again in Settings. {path}"
            ));
        }
        let identity = Identity::from(&fs::fstat(&root).map_err(|e| e.to_string())?);
        if identities
            .iter()
            .any(|id: &Identity| id.same_object(identity))
        {
            return Err("Duplicate scan root".into());
        }
        identities.push(identity);
        root_ids.push(i);
        roots.push(root);
        nodes.push(make_node(i, path.clone(), None, None));
        work.push_back(Task {
            id: i,
            root: i,
            depth: 0,
            identity,
        });
    }

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(config.settings.concurrency)
        .build()
        .map_err(|e| e.to_string())?;
    let reader = Reader {
        model_roots: config
            .environments
            .iter()
            .filter(|(_, selection)| {
                selection.location.category == crate::environment::StorageKind::Model
            })
            .map(|(path, selection)| (path.as_str(), selection))
            .collect(),
        model_budget: models::Budget::default(),
        roots,
        config,
        control,
        policy,
        links: Mutex::default(),
        files: AtomicU64::default(),
        directories: AtomicU64::default(),
        allocated: AtomicU64::default(),
        last: Mutex::new(Instant::now()),
        progress: &progress,
    };
    let mut summary = Summary {
        roots: config.roots.clone(),
        depth: Some(config.settings.depth),
        exclusions: config.settings.exclusions.clone(),
        ..Default::default()
    };
    let mut markers = vec![MarkerSet::new(); nodes.len()];
    let mut model_files = BTreeMap::<&str, Vec<models::File>>::new();
    let mut evidence = vec![Evidence::default(); nodes.len()];
    let mut hashes = vec![TreeHash::default(); nodes.len()];
    progress(Progress {
        path: config.roots[0].clone(),
        ..Default::default()
    });
    while !work.is_empty() {
        let tasks: Vec<_> = work
            .drain(..work.len().min(config.settings.concurrency))
            .collect();
        let listings = pool.install(|| {
            tasks
                .par_iter()
                .map(|task| reader.read(task, &nodes[task.id]))
                .collect::<Result<Vec<_>, _>>()
        })?;
        for (task, listing) in tasks.into_iter().zip(listings) {
            let node = &mut nodes[task.id];
            if !listing.models.is_empty()
                && let Some(selection) = reader.model_for(&node.path)
            {
                model_files
                    .entry(&selection.location.path)
                    .or_default()
                    .extend(listing.models);
            }
            node.modified = listing.modified;
            node.partial = listing.partial;
            node.size = listing.direct;
            node.direct = listing.direct;
            node.children = listing.children.len();
            if listing.partial && summary.warnings.len() < 20 {
                summary.warnings.push(node.path.clone())
            }
            summary.skipped += listing.skipped;
            summary.limited += listing.limited;
            summary.links += listing.links;
            summary.duplicates += listing.duplicates;
            markers[task.id] = listing.markers;
            evidence[task.id] = listing.evidence;
            hashes[task.id] = TreeHash::new(listing.hash);
            if nodes.len() + listing.children.len() > MAX_NODES {
                return Err("Scan limit reached. Choose a smaller scope or reduce depth.".into());
            }
            for (name, stat) in listing.children {
                let id = nodes.len();
                let path = format!("{}/{}", nodes[task.id].path, name);
                let directory = FileType::from_raw_mode(stat.st_mode) == FileType::Directory;
                if directory {
                    work.push_back(Task {
                        id,
                        root: task.root,
                        depth: task.depth + 1,
                        identity: Identity::from(&stat),
                    })
                }
                nodes.push(make_node(
                    id,
                    path,
                    Some(task.id),
                    (!directory).then_some(stat),
                ));
                markers.push(MarkerSet::new());
                evidence.push(Evidence::default());
                hashes.push(TreeHash::default());
                identities.push(Identity::from(&stat));
                root_ids.push(task.root);
            }
        }
    }
    summary.files = reader.files.load(Relaxed);
    summary.directories = reader.directories.load(Relaxed) as usize;
    let mut changed_roots = vec![false; config.roots.len()];
    let mut available = BTreeMap::new();
    for (i, path) in config.roots.iter().enumerate() {
        let current = open_folder(Path::new(path))
            .ok()
            .filter(|fd| config.grants[path].matches(fd));
        let current = current
            .as_ref()
            .and_then(|fd| fs::fstat(fd).ok())
            .map(|st| Identity::from(&st));
        if current != Some(identities[i]) {
            changed_roots[i] = true;
            nodes[i].partial = true;
            summary.skipped += 1;
            if summary.warnings.len() < 20 && !summary.warnings.contains(path) {
                summary.warnings.push(path.clone())
            }
        } else if let Ok(stat) = fs::fstatvfs(&reader.roots[i])
            && let Some(bytes) = stat.f_bavail.checked_mul(stat.f_frsize)
        {
            available.insert(path.clone(), bytes);
        }
    }
    for id in (0..nodes.len()).rev() {
        if id % 256 == 0 {
            control.checkpoint(false)?
        }
        if let Some(parent) = nodes[id].parent {
            let (earlier, rest) = nodes.split_at_mut(id);
            earlier[parent].size += rest[0].size;
            earlier[parent].modified = earlier[parent].modified.max(rest[0].modified);
            earlier[parent].partial |= rest[0].partial;
            let child = evidence[id];
            evidence[parent].merge(child);
            if rest[0].directory {
                let child = hashes[id].finish();
                hashes[parent].add(child);
            }
        } else {
            summary.size += nodes[id].size;
        }
    }
    let mut inventory = config
        .environments
        .iter()
        .map(|(path, selection)| {
            (
                path.as_str(),
                crate::environment::Inventory {
                    location: selection.location.clone(),
                    models: None,
                    associated_project: None,
                    grant: selection.grant.clone(),
                    node_id: None,
                    size: None,
                    evidence: Evidence::default(),
                    risk: selection.location.risk,
                    warning: Some(
                        "Location was outside the observed tree. Check depth and exclusions."
                            .into(),
                    ),
                },
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut environment_nodes = HashSet::new();
    let mut model_records = models::MAX_ITEMS;
    for node in &nodes {
        if let Some(item) = inventory.get_mut(node.path.as_str()) {
            environment_nodes.insert(node.id);
            let root = root_ids[node.id];
            let identity = identities[node.id];
            let relative = Path::new(&node.path)
                .strip_prefix(&config.roots[root])
                .unwrap();
            let matches = if relative.as_os_str().is_empty() {
                item.grant.matches(&reader.roots[root])
            } else {
                crate::identity::open_relative(&reader.roots[root], relative.to_str().unwrap())
                    .is_ok_and(|fd| item.grant.matches(&fd))
            };
            if !matches
                || identity.device != item.grant.device
                || identity.inode != item.grant.inode
                || changed_roots[root]
            {
                item.warning =
                    Some("Location changed. Renew approval before scanning again.".into());
                item.evidence.incomplete = true;
                continue;
            }
            item.node_id = Some(node.id);
            item.size = Some(node.size);
            item.evidence = evidence[node.id];
            item.evidence.incomplete = node.partial;
            item.warning = node
                .partial
                .then(|| "Partial observation. Some entries were skipped.".into());
            if item.location.category == crate::environment::StorageKind::Model {
                let files = model_files.remove(node.path.as_str()).unwrap_or_default();
                item.models = Some(models::inventory(
                    &item.location,
                    files,
                    node.size,
                    node.partial
                        || reader.model_budget.limited()
                        || item.evidence.excluded
                        || item.evidence.sensitive,
                    &mut model_records,
                    control,
                )?);
            }
        }
    }
    summary.environments = inventory.into_values().collect();
    classify(
        &mut summary,
        &mut nodes,
        &markers,
        &evidence,
        &environment_nodes,
        control,
    )?;
    // Only associate a verified in-project virtualenv with its immediate
    // Python project. A shared store's location alone never establishes use.
    for item in &mut summary.environments {
        if let Some(id) = item.node_id
            && item.location.tool == "Python virtual environment"
            && matches!(nodes[id].name.as_str(), ".venv" | "venv")
            && markers[id].contains_key("pyvenv.cfg")
            && let Some(parent) = nodes[id].parent
            && let Some(project) = summary
                .projects
                .iter()
                .find(|p| p.id == parent && p.ecosystems.iter().any(|name| name == "Python"))
        {
            item.associated_project = Some(project.path.clone());
        }
    }
    for (index, c) in summary.candidates.iter_mut().enumerate() {
        if index % 256 == 0 {
            control.checkpoint(false)?
        }
        let root = root_ids[c.id];
        c.evidence.incomplete = nodes[c.id].partial || changed_roots[root];
        c.fingerprint = hashes[c.id].finish();
        let project_markers: MarkerSet = markers[c.project]
            .iter()
            .filter(|(name, _)| detection::PROJECT_MARKERS.contains(&name.as_str()))
            .map(|(name, marker)| (name.clone(), marker.clone()))
            .collect();
        c.classification = Some(ProjectEvidence {
            path: nodes[c.project].path.clone(),
            identity: identities[c.project],
            rule_version: detection::RULE_VERSION,
            rule: c.rule.clone(),
            package_manager: detection::package_manager(&project_markers).map(str::to_owned),
            markers: project_markers,
            restore: c.restore.clone(),
        });
        let mut binding = Binding::new(
            &config.roots[root],
            &c.path,
            identities[root],
            identities[c.id],
        )?;
        binding.grant = config.grants.get(&binding.root).cloned();
        c.identity = Some(binding);
    }
    summary.observation = Some(ScanObservation {
        scope: reader.policy.scope()?,
        available,
        partial: nodes.iter().any(|node| node.partial),
        shared: evidence[..config.roots.len()]
            .iter()
            .any(|item| item.hard_links > 0),
    });
    reader.policy.apply(&mut summary);
    summary.finished = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    progress(Progress {
        files: summary.files,
        directories: summary.directories as u64,
        allocated: summary.size.allocated,
        path: String::new(),
    });
    control.checkpoint(true)?;
    Ok(Report { summary, nodes })
}

fn classify(
    summary: &mut Summary,
    nodes: &mut [Node],
    markers: &[MarkerSet],
    evidence: &[Evidence],
    environments: &HashSet<usize>,
    control: &Control,
) -> Result<(), String> {
    let mut projects = std::collections::HashMap::<usize, usize>::new();
    let mut suppressed = vec![false; nodes.len()];
    let mut in_environment = vec![false; nodes.len()];
    let mut contains_environment = HashSet::new();
    for &id in environments {
        let mut parent = nodes[id].parent;
        while let Some(index) = parent {
            if !contains_environment.insert(index) {
                break;
            }
            parent = nodes[index].parent;
        }
    }

    let mut largest = Vec::new();
    for id in 0..nodes.len() {
        if id % 256 == 0 {
            control.checkpoint(false)?
        }
        let parent = nodes[id].parent;
        let inherited = parent.and_then(|p| nodes[p].project);
        let node = &mut nodes[id];
        in_environment[id] =
            environments.contains(&id) || parent.is_some_and(|p| in_environment[p]);
        if in_environment[id] {
            // Inventory and project ownership partition the same traversal.
            // Keep these nodes in the explorer and out of project candidates.
            suppressed[id] = true;
            continue;
        }
        node.project = inherited;
        suppressed[id] = parent.is_some_and(|p| suppressed[p]) || policy::sensitive(&node.name);
        if !suppressed[id] && node.directory {
            if let Some(project_id) = inherited
                && !contains_environment.contains(&id)
            {
                let project = &mut summary.projects[projects[&project_id]];
                if let Some(mut candidate) =
                    detection::candidate(node, project, &markers[id], &markers[project_id])
                {
                    node.category = Some(candidate.category);
                    suppressed[id] = true;
                    candidate.evidence = evidence[id];
                    match candidate.category {
                        Category::Dependencies | Category::Environment => {
                            project.dependencies += node.size
                        }
                        Category::Build => project.build += node.size,
                        Category::Cache => {}
                    }
                    summary.candidates.push(candidate);
                }
            }
            let ecosystems = if suppressed[id] {
                vec![]
            } else {
                detection::ecosystems(&markers[id])
            };
            if !ecosystems.is_empty() {
                projects.insert(id, summary.projects.len());
                node.project = Some(id);
                summary.projects.push(Project {
                    id,
                    name: node.name.clone(),
                    path: node.path.clone(),
                    ecosystem: ecosystems[0].clone(),
                    ecosystems,
                    artifacts: ArtifactStorage::default(),
                    git: markers[id].contains_key(".git"),
                    size: node.size,
                    own: Size::default(),
                    reclaimable: Size::default(),
                    dependencies: Size::default(),
                    build: Size::default(),
                    modified: node.modified,
                    protected: false,
                    partial: node.partial,
                });
            }
        }
        if let Some(project) = node.project {
            summary.projects[projects[&project]].own += node.direct;
        }
        if node.parent.is_some() && !suppressed[id] || node.category.is_some() {
            largest.push(id);
        }
    }
    if largest.len() > 8 {
        largest.select_nth_unstable_by_key(8, |i| std::cmp::Reverse(nodes[*i].size.allocated));
        largest.truncate(8);
    }
    largest.sort_unstable_by_key(|i| std::cmp::Reverse(nodes[*i].size.allocated));
    summary.largest = largest.iter().take(8).map(|i| nodes[*i].clone()).collect();
    Ok(())
}
