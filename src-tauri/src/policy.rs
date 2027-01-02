use crate::{cleanup::ValidationFailure as Failure, model::*, scanner::validate_settings};
use globset::GlobSet;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

const SYSTEM: &[&str] = &[
    "/proc", "/sys", "/run", "/dev", "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib64", "/root",
    "/boot", "/var", "/opt", "/srv",
];
pub fn sensitive(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".ssh"
            | ".gnupg"
            | ".aws"
            | ".kube"
            | ".npmrc"
            | ".pypirc"
            | "credentials"
            | "token"
            | "stored_tokens"
            | "id_rsa"
            | "id_ed25519"
            | ".netrc"
            | ".docker"
            | ".gcloud"
    ) || name.starts_with(".env")
        || name.ends_with(".pem")
        || name.ends_with(".key")
}
fn validate_path(path: &str) -> Result<(), String> {
    if path.len() > 4096
        || !path.starts_with('/')
        || path.contains('\0')
        || path
            .split('/')
            .skip(1)
            .any(|p| matches!(p, "" | "." | ".."))
    {
        return Err("Expected an absolute, normalized folder path".into());
    }
    Ok(())
}
fn critical(path: &Path) -> bool {
    SYSTEM.iter().any(|p| path.starts_with(p))
        || path.iter().any(|part| part.to_str().is_some_and(sensitive))
}
pub fn validate_root(path: &str) -> Result<(), String> {
    validate_path(path)?;
    if critical(Path::new(path)) {
        return Err("Choose a folder outside protected system and credential locations".into());
    }
    Ok(())
}
pub struct Policy<'a> {
    config: &'a Config,
    protected: BTreeSet<PathBuf>,
    excluded: BTreeSet<PathBuf>,
    globs: GlobSet,
}
impl<'a> Policy<'a> {
    // Bind comparisons to scan scope, independently of appearance and retention.
    pub(crate) fn scope(&self) -> Result<[u8; 32], String> {
        use sha2::{Digest, Sha256};
        let c = self.config;
        let data = serde_json::to_vec(&(
            &c.roots,
            &c.grants,
            &c.excluded,
            &c.protected,
            &c.application_paths,
            &c.environments,
            c.settings.depth,
            &c.settings.exclusions,
        ))
        .map_err(|e| e.to_string())?;
        Ok(Sha256::digest(data).into())
    }
    pub fn new(config: &'a Config) -> Result<Self, String> {
        for path in config.protected.iter().chain(&config.excluded) {
            validate_path(path)?
        }
        Ok(Self {
            config,
            protected: config
                .protected
                .iter()
                .chain(&config.application_paths)
                .map(PathBuf::from)
                .collect(),
            excluded: config.excluded.iter().map(PathBuf::from).collect(),
            globs: validate_settings(&config.settings)?,
        })
    }
    pub fn validate_scope(&self) -> Result<(), String> {
        for path in &self.config.roots {
            validate_root(path)?;
            if self.excluded(Path::new(path), Path::new("")) {
                return Err("Selected root is excluded".into());
            }
        }
        for (path, selection) in &self.config.environments {
            if selection.location.category == crate::environment::StorageKind::Model
                && let Some(reason) = self.environment_issue(Path::new(path))
            {
                return Err(reason);
            }
            if selection.location.path != *path || !self.approved_folder(Path::new(path)) {
                return Err(
                    "An environment is excluded or outside the scan scope. Review your settings."
                        .into(),
                );
            }
            if crate::identity::RootGrant::capture(path, selection.grant.generation).as_ref()
                != Ok(&selection.grant)
            {
                return Err(format!(
                    "Folder approval required. Rediscover and approve this location again. {path}"
                ));
            }
        }
        Ok(())
    }
    pub fn approved_folder(&self, path: &Path) -> bool {
        if critical(path)
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return false;
        }
        self.config.roots.iter().any(|root| {
            let Ok(relative) = path.strip_prefix(root) else {
                return false;
            };
            validate_root(root).is_ok()
                && relative
                    .ancestors()
                    .all(|part| !self.excluded(&Path::new(root).join(part), part))
        })
    }
    pub fn excluded(&self, path: &Path, relative: &Path) -> bool {
        self.config
            .application_paths
            .iter()
            .any(|p| path.starts_with(p))
            || (!self.excluded.is_empty() && path.ancestors().any(|p| self.excluded.contains(p)))
            || self.globs.is_match(relative)
            || path
                .file_name()
                .is_some_and(|n| self.globs.is_match(Path::new(n)))
    }
    fn intersects(set: &BTreeSet<PathBuf>, path: &Path) -> bool {
        !set.is_empty()
            && (path.ancestors().any(|p| set.contains(p))
                || set
                    .range(path.to_path_buf()..)
                    .next()
                    .is_some_and(|p| p.starts_with(path)))
    }
    fn protected(&self, path: &Path) -> bool {
        critical(path) || path.ancestors().any(|p| self.protected.contains(p))
    }
    pub(crate) fn environment_issue(&self, path: &Path) -> Option<String> {
        if critical(path) || Self::intersects(&self.protected, path) {
            return Some("Protected path or application data".into());
        }
        if Self::intersects(&self.excluded, path) || self.excluded(path, Path::new("")) {
            return Some("Excluded by current settings".into());
        }
        if self.config.roots.iter().any(|r| path.starts_with(r)) && !self.approved_folder(path) {
            return Some("Excluded within the selected scan root".into());
        }
        None
    }
    #[cfg(test)]
    pub(crate) fn permits_recovery(&self, path: &Path) -> bool {
        !critical(path)
            && !Self::intersects(&self.protected, path)
            && !Self::intersects(&self.excluded, path)
            && !self
                .config
                .environments
                .keys()
                .any(|p| path.starts_with(p) || Path::new(p).starts_with(path))
            && !self.excluded(path, path)
    }
    pub fn apply(&self, summary: &mut Summary) {
        let mut projects = HashMap::new();
        let environment_paths: BTreeSet<_> =
            self.config.environments.keys().map(PathBuf::from).collect();
        summary.reclaimable = Size::default();
        summary.plan_eligible = Size::default();
        summary.artifacts = ArtifactStorage::default();
        for item in &mut summary.environments {
            let path = Path::new(&item.location.path);
            item.risk = item.location.risk;
            if self.environment_issue(path).is_some()
                || !self.approved_folder(path)
                || self
                    .config
                    .environments
                    .get(&item.location.path)
                    .is_none_or(|s| s.grant != item.grant)
                || summary.exclusions != self.config.settings.exclusions
                || summary.depth != Some(self.config.settings.depth)
                || item.node_id.is_none()
                || item.evidence.incomplete
                || item.evidence.sensitive
                || item.evidence.excluded
                || item.evidence.special
            {
                item.risk = Risk::Protected;
            }
        }
        for (idx, project) in summary.projects.iter_mut().enumerate() {
            if project.ecosystems.is_empty() {
                project.ecosystems.push(project.ecosystem.clone())
            }
            let path = Path::new(&project.path);
            project.protected = self.protected(path) || !self.approved_folder(path);
            project.reclaimable = Size::default();
            project.artifacts = ArtifactStorage::default();
            projects.insert(project.id, idx);
        }
        for c in &mut summary.candidates {
            let path = Path::new(&c.path);
            c.protection.clear();
            let mut protect = |reason: &str| c.protection.push(reason.into());
            if critical(path) {
                protect("System or credential path")
            }
            if Self::intersects(&self.protected, path) {
                protect("Protected ancestor or descendant")
            }
            if Self::intersects(&environment_paths, path) {
                protect("Environment storage is inventory only")
            }
            if Self::intersects(&self.excluded, path) || c.evidence.excluded {
                protect("Excluded path")
            }
            if c.evidence.sensitive {
                protect("Sensitive entries")
            }
            if c.evidence.model_data {
                protect("Possible model weights or model library")
            }
            if c.evidence.incomplete {
                protect("Incomplete scan")
            }
            if c.evidence.special {
                protect("Special filesystem entries")
            }
            if !self.config.settings.exclusions.is_empty()
                && summary.exclusions != self.config.settings.exclusions
            {
                protect("Exclusion patterns changed. Rescan to verify descendants.")
            }
            if c.base_risk.is_none() || c.identity.is_none() {
                protect("Legacy snapshot. Rescan to verify protection.")
            }
            if summary
                .depth
                .is_some_and(|depth| depth != self.config.settings.depth)
            {
                protect(Failure::DepthChanged.reason());
            }
            if let Some(binding) = &c.identity
                && self.config.roots.contains(&binding.root)
                && binding.grant.as_ref() != self.config.grants.get(&binding.root)
            {
                protect(Failure::ApprovalRequired.reason());
            }
            if let Some(binding) = &c.identity
                && (!self.config.roots.contains(&binding.root)
                    || validate_root(&binding.root).is_err()
                    || !self.approved_folder(path)
                    || Path::new(&binding.root).join(&binding.relative) != path)
            {
                protect("Outside current scan scope")
            }
            c.risk = if !c.protection.is_empty() {
                Risk::Protected
            } else if c.base_risk == Some(Risk::Low)
                && (c.evidence.hard_links > 0 || c.evidence.symlinks > 0)
            {
                Risk::Review
            } else {
                c.base_risk.unwrap_or(Risk::Protected)
            };
            c.plan_issue = if c.evidence.sensitive {
                Some(Failure::Sensitive)
            } else if c.evidence.special {
                Some(Failure::SpecialEntry)
            } else if c.evidence.excluded {
                Some(Failure::Protected)
            } else if c.evidence.incomplete {
                Some(Failure::Incomplete)
            } else if c.evidence.directory_limit {
                Some(Failure::DirectoryLimit)
            } else if c.classification.is_none()
                || c.fingerprint.is_none()
                || summary.depth.is_none()
                || c.identity.as_ref().is_none_or(|b| b.grant.is_none())
            {
                Some(Failure::LegacySnapshot)
            } else if summary.depth != Some(self.config.settings.depth) {
                Some(Failure::DepthChanged)
            } else if c.identity.as_ref().is_some_and(|b| {
                self.config.roots.contains(&b.root)
                    && b.grant.as_ref() != self.config.grants.get(&b.root)
            }) {
                Some(Failure::ApprovalRequired)
            } else if c.risk == Risk::Protected {
                Some(Failure::Protected)
            } else if !matches!(c.confidence.as_str(), "High" | "Medium") {
                Some(Failure::WeakConfidence)
            } else if c.risk == Risk::High {
                Some(Failure::HighRisk)
            } else if c.evidence.symlinks > 0 {
                Some(Failure::SymbolicLink)
            } else if c.evidence.hard_links > 0 {
                Some(Failure::HardLink)
            } else {
                None
            };
            c.plan_reason = c.plan_issue.map(|issue| issue.reason().into());
            c.estimate = if matches!(c.risk, Risk::Low | Risk::Review)
                && !matches!(
                    c.plan_issue,
                    Some(Failure::LegacySnapshot | Failure::DirectoryLimit)
                ) {
                c.size.minus(c.evidence.shared)
            } else {
                Size::default()
            };
            c.plan_eligible = if c.plan_issue.is_none() {
                c.estimate
            } else {
                Size::default()
            };
            summary.plan_eligible += c.plan_eligible;
            summary.artifacts.add(c);
            summary.reclaimable += c.estimate;
            if let Some(&idx) = projects.get(&c.project) {
                let project = &mut summary.projects[idx];
                project.artifacts.add(c);
                project.reclaimable += c.estimate;
            }
        }
    }
}
