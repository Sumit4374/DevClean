use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub theme: Theme,
    pub units: Units,
    pub depth: u16,
    pub concurrency: usize,
    pub exclusions: Vec<String>,
    pub retention: usize,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            units: Units::Binary,
            depth: 64,
            concurrency: 4,
            exclusions: vec![],
            retention: 20,
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    System,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Binary,
    Decimal,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub generation: i64,
    pub settings: Settings,
    pub roots: Vec<String>,
    pub grants: std::collections::BTreeMap<String, crate::identity::RootGrant>,
    pub environments: std::collections::BTreeMap<String, crate::environment::Selection>,
    #[serde(skip_deserializing)]
    pub reapproval: Vec<String>,
    #[serde(skip)]
    pub application_paths: Vec<String>,
    pub protected: Vec<String>,
    pub excluded: Vec<String>,
}
impl Config {
    pub fn for_root(path: &std::path::Path) -> Result<Self, String> {
        let mut config = Self::default();
        config.approve_root(path.to_str().ok_or("Folder name must be UTF-8")?)?;
        Ok(config)
    }
    /// Called only with paths selected by the native picker or by isolated core callers.
    pub fn approve_root(&mut self, path: &str) -> Result<(), String> {
        use std::path::Path;
        let grant = crate::identity::RootGrant::capture(path, self.generation + 1)?;
        if self
            .application_paths
            .iter()
            .any(|p| Path::new(path).starts_with(p))
        {
            return Err("DevClean application data is protected".into());
        }
        if self
            .roots
            .iter()
            .any(|p| p != path && Path::new(path).starts_with(p))
        {
            return Err("Choose the already selected parent folder to renew its approval".into());
        }
        for (p, selection) in &mut self.environments {
            if Path::new(p).starts_with(path) {
                selection.added_root = false;
            }
        }
        self.roots.retain(|p| !Path::new(p).starts_with(path));
        self.grants.retain(|p, _| !Path::new(p).starts_with(path));
        self.roots.push(path.into());
        self.grants.insert(path.into(), grant);
        if self.roots.len() > 32 {
            return Err("Select up to 32 folders".into());
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub allocated: u64,
    pub apparent: u64,
}
impl Size {
    pub fn minus(self, other: Self) -> Self {
        Self {
            allocated: self.allocated.saturating_sub(other.allocated),
            apparent: self.apparent.saturating_sub(other.apparent),
        }
    }
}
impl std::ops::AddAssign for Size {
    fn add_assign(&mut self, rhs: Self) {
        self.allocated = self.allocated.saturating_add(rhs.allocated);
        self.apparent = self.apparent.saturating_add(rhs.apparent);
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: usize,
    pub parent: Option<usize>,
    pub name: String,
    pub path: String,
    pub size: Size,
    pub direct: Size,
    pub modified: i64,
    pub project: Option<usize>,
    pub category: Option<Category>,
    pub directory: bool,
    pub children: usize,
    pub partial: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    Dependencies,
    Build,
    Cache,
    Environment,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Risk {
    Low,
    Review,
    High,
    Protected,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Evidence {
    pub symlinks: u64,
    pub hard_links: u64,
    pub shared: Size,
    pub sensitive: bool,
    pub model_data: bool,
    pub incomplete: bool,
    pub excluded: bool,
    pub special: bool,
    pub directory_limit: bool,
}
impl Evidence {
    pub fn merge(&mut self, other: Self) {
        self.symlinks += other.symlinks;
        self.hard_links += other.hard_links;
        self.shared += other.shared;
        self.sensitive |= other.sensitive;
        self.model_data |= other.model_data;
        self.incomplete |= other.incomplete;
        self.excluded |= other.excluded;
        self.special |= other.special;
        self.directory_limit |= other.directory_limit;
    }
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ArtifactStorage {
    pub detected: Size,
    pub low: Size,
    pub review: Size,
    pub high: Size,
    pub protected: Size,
}
impl ArtifactStorage {
    fn is_empty(&self) -> bool {
        self.detected == Size::default()
    }
    pub fn add(&mut self, c: &Candidate) {
        self.detected += c.size;
        match c.risk {
            Risk::Low => self.low += c.size,
            Risk::Review => self.review += c.size,
            Risk::High => self.high += c.size,
            Risk::Protected => self.protected += c.size,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: usize,
    pub path: String,
    pub project: usize,
    pub ecosystem: String,
    pub category: Category,
    pub size: Size,
    pub rule: String,
    pub risk: Risk,
    #[serde(default)]
    pub base_risk: Option<Risk>,
    #[serde(default)]
    pub evidence: Evidence,
    #[serde(default)]
    pub protection: Vec<String>,
    #[serde(default)]
    pub estimate: Size,
    #[serde(default)]
    pub identity: Option<crate::identity::Binding>,
    #[serde(default)]
    pub fingerprint: Option<[u8; 32]>,
    #[serde(default)]
    pub classification: Option<ProjectEvidence>,
    #[serde(default)]
    pub plan_issue: Option<crate::cleanup::ValidationFailure>,
    #[serde(default)]
    pub plan_reason: Option<String>,
    #[serde(default)]
    pub plan_eligible: Size,
    pub confidence: String,
    pub reason: String,
    pub restore: String,
    pub recovery: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEvidence {
    pub path: String,
    pub identity: crate::identity::Identity,
    pub rule_version: u16,
    pub rule: String,
    pub markers: MarkerSet,
    pub package_manager: Option<String>,
    pub restore: String,
}
pub type MarkerSet = std::collections::BTreeMap<String, Marker>;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub identity: crate::identity::Identity,
    pub mode: u32,
    pub modified: i64,
    pub modified_ns: u64,
}
impl From<&rustix::fs::Stat> for Marker {
    fn from(stat: &rustix::fs::Stat) -> Self {
        Self {
            identity: stat.into(),
            mode: stat.st_mode,
            modified: stat.st_mtime,
            modified_ns: stat.st_mtime_nsec,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: usize,
    pub path: String,
    pub name: String,
    pub ecosystem: String,
    #[serde(default)]
    pub ecosystems: Vec<String>,
    #[serde(default, skip_serializing_if = "ArtifactStorage::is_empty")]
    pub artifacts: ArtifactStorage,
    pub git: bool,
    pub modified: i64,
    pub size: Size,
    pub own: Size,
    pub reclaimable: Size,
    pub dependencies: Size,
    pub build: Size,
    pub protected: bool,
    pub partial: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanObservation {
    pub scope: [u8; 32],
    pub available: std::collections::BTreeMap<String, u64>,
    pub partial: bool,
    #[serde(default)]
    pub shared: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<ScanObservation>,
    #[serde(default)]
    pub depth: Option<u16>,
    #[serde(default)]
    pub plan_eligible: Size,
    #[serde(default)]
    pub exclusions: Vec<String>,
    pub id: i64,
    pub finished: i64,
    pub roots: Vec<String>,
    pub size: Size,
    pub reclaimable: Size,
    #[serde(default)]
    pub artifacts: ArtifactStorage,
    pub files: u64,
    pub directories: usize,
    pub skipped: u64,
    pub links: u64,
    pub duplicates: u64,
    pub limited: u64,
    pub projects: Vec<Project>,
    pub candidates: Vec<Candidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub environments: Vec<crate::environment::Inventory>,
    pub largest: Vec<Node>,
    pub warnings: Vec<String>,
}
pub struct Report {
    pub summary: Summary,
    pub nodes: Vec<Node>,
}
