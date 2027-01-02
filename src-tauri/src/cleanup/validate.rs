use super::model::*;
use crate::{
    detection,
    fingerprint::{DirectoryHash, Hash, MAX_ENTRIES, TreeHash},
    identity::{self, Binding, BindingError, Identity, Kind},
    model::{Candidate, Config, Marker, MarkerSet, Size},
    policy::{self, Policy},
    scanner,
};
use rustix::{
    fd::OwnedFd,
    fs::{self, AtFlags, Dir, Mode, OFlags, ResolveFlags},
    io::Errno,
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

type Check<T> = Result<T, ValidationFailure>;
use ValidationFailure as Failure;
impl From<BindingError> for Failure {
    fn from(err: BindingError) -> Self {
        match err {
            BindingError::Root => Self::RootChanged,
            BindingError::Object => Self::PathChanged,
            BindingError::Link => Self::SymbolicLink,
            BindingError::Mount => Self::MountBoundary,
            BindingError::Unreadable => Self::Unreadable,
        }
    }
}
fn io(err: Errno) -> Failure {
    match err {
        Errno::XDEV => Failure::MountBoundary,
        Errno::LOOP => Failure::SymbolicLink,
        Errno::NOENT | Errno::NOTDIR | Errno::STALE => Failure::DescendantChanged,
        _ => Failure::Unreadable,
    }
}

pub(super) struct Inspection<'a> {
    pub policy: Policy<'a>,
    pub config: &'a Config,
    pub cancelled: &'a AtomicBool,
    pub remaining: usize,
}
impl Inspection<'_> {
    pub fn validate(&mut self, c: &Candidate) -> Check<FilesystemEvidence> {
        if let Some(issue) = c.plan_issue {
            return Err(issue);
        }
        let binding = c.identity.as_ref().ok_or(Failure::LegacySnapshot)?;
        let expected = c.fingerprint.ok_or(Failure::LegacySnapshot)?;
        if binding.grant.as_ref() != self.config.grants.get(&binding.root) {
            return Err(Failure::ApprovalRequired);
        }
        let fd = binding.open_verified(&self.config.roots)?;
        self.project(c, binding)?;
        let mut evidence = FilesystemEvidence {
            project: c.classification.clone().ok_or(Failure::LegacySnapshot)?,
            identity: binding.clone(),
            fingerprint: expected,
            files: 0,
            directories: 0,
            size: Size::default(),
        };
        let relative = Path::new(&binding.relative);
        let digest = self.walk(
            fd,
            relative,
            relative.components().count(),
            &mut evidence,
            None,
        )?;
        binding.open_verified(&self.config.roots)?;
        self.project(c, binding)?;
        if digest != expected || evidence.size != c.size || c.estimate != evidence.size {
            return Err(Failure::DescendantChanged);
        }
        Ok(evidence)
    }

    fn project(&self, c: &Candidate, binding: &Binding) -> Check<()> {
        let context = c.classification.as_ref().ok_or(Failure::LegacySnapshot)?;
        if context.rule_version != detection::RULE_VERSION
            || context.rule != c.rule
            || context.restore != c.restore
        {
            return Err(Failure::ProjectChanged);
        }
        self.project_context(context, Path::new(&c.path), binding)
    }

    pub(super) fn project_context(
        &self,
        context: &crate::model::ProjectEvidence,
        target: &Path,
        binding: &Binding,
    ) -> Check<()> {
        let project = Path::new(&context.path);
        let suffix = target
            .strip_prefix(project)
            .map_err(|_| Failure::ProjectChanged)?;
        if suffix.components().count() != 1
            && target.file_name() != Some(std::ffi::OsStr::new("__pycache__"))
        {
            return Err(Failure::ProjectChanged);
        }
        if suffix.as_os_str().is_empty() || !self.policy.approved_folder(project) {
            return Err(Failure::ProjectChanged);
        }
        let relative = project
            .strip_prefix(&binding.root)
            .map_err(|_| Failure::ProjectChanged)?;
        let root = binding.open_root(&self.config.roots)?;
        // Nested Python caches inherit a project only while no nearer project intervenes.
        for ancestor in target.ancestors().skip(1).take_while(|p| *p != project) {
            let relative = ancestor
                .strip_prefix(&binding.root)
                .map_err(|_| Failure::ProjectChanged)?;
            let ancestor_fd =
                identity::open_relative(&root, relative.to_str().ok_or(Failure::ProjectChanged)?)?;
            let markers = self.markers(&ancestor_fd, ancestor, relative)?;
            if !detection::ecosystems(&markers).is_empty() {
                return Err(Failure::ProjectChanged);
            }
        }
        let fd = if relative.as_os_str().is_empty() {
            root
        } else {
            identity::open_relative(&root, relative.to_str().ok_or(Failure::ProjectChanged)?)?
        };
        let before = Identity::from(&fs::fstat(&fd).map_err(io)?);
        if !before.same_object(context.identity) {
            return Err(Failure::ProjectChanged);
        }
        let markers = self.markers(&fd, project, relative)?;
        if markers != context.markers
            || detection::package_manager(&markers) != context.package_manager.as_deref()
            || (context.rule == "node.dependencies"
                && detection::node_restore(&markers) != context.restore)
        {
            return Err(Failure::ProjectChanged);
        }
        if Identity::from(&fs::fstat(&fd).map_err(io)?) != before {
            return Err(Failure::Incomplete);
        }
        Ok(())
    }

    fn markers(&self, fd: &OwnedFd, project: &Path, relative: &Path) -> Check<MarkerSet> {
        let mut markers = MarkerSet::new();
        for name in detection::PROJECT_MARKERS {
            if self.cancelled.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            if self
                .policy
                .excluded(&project.join(name), &relative.join(name))
            {
                continue;
            }
            let entry = fs::openat2(
                fd,
                *name,
                OFlags::PATH | OFlags::CLOEXEC,
                Mode::empty(),
                ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
            );
            let entry = match entry {
                Err(Errno::NOENT) => continue,
                Err(Errno::LOOP) => return Err(Failure::ProjectChanged),
                other => other.map_err(io)?,
            };
            let marker = Marker::from(&fs::fstat(&entry).map_err(io)?);
            if marker.identity.kind == Kind::File
                || (*name == ".git" && marker.identity.kind == Kind::Directory)
            {
                markers.insert((*name).into(), marker);
            }
        }
        Ok(markers)
    }

    #[cfg(test)]
    pub(super) fn verify_relocated(
        &mut self,
        fd: OwnedFd,
        original: &FilesystemEvidence,
    ) -> Check<()> {
        let mut observed = original.clone();
        observed.size = Size::default();
        observed.files = 0;
        observed.directories = 0;
        let relative = Path::new(&original.identity.relative);
        let hash = self.walk(
            fd,
            relative,
            relative.components().count(),
            &mut observed,
            Some(original.identity.object),
        )?;
        if hash != original.fingerprint
            || observed.size != original.size
            || observed.files != original.files
            || observed.directories != original.directories
        {
            return Err(Failure::DescendantChanged);
        }
        Ok(())
    }

    fn walk(
        &mut self,
        fd: OwnedFd,
        relative: &Path,
        depth: usize,
        evidence: &mut FilesystemEvidence,
        relocated: Option<Identity>,
    ) -> Check<Hash> {
        if depth > usize::from(self.config.settings.depth) {
            return Err(Failure::DepthChanged);
        }
        let mut dir = Dir::new(fd).map_err(io)?;
        let before = dir.stat().map_err(io)?;
        // A rename changes only the moved root's ctime. Keep the live stat for
        // the final race check and normalize that one field for comparison.
        let mut hashed = before;
        if let Some(original) = relocated {
            if !original.same_object(Identity::from(&before)) {
                return Err(Failure::PathChanged);
            }
            hashed.st_ctime = original.changed;
            hashed.st_ctime_nsec = original.changed_ns;
        }
        let mut local = DirectoryHash::new(&hashed);
        let mut children = Vec::new();
        let mut count = 0;
        evidence.directories += 1;
        evidence.size += scanner::size(&before);
        while let Some(item) = dir.read() {
            let entry = item.map_err(io)?;
            let raw = entry.file_name();
            if matches!(raw.to_bytes(), b"." | b"..") {
                continue;
            }
            if self.cancelled.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            if count == MAX_ENTRIES {
                return Err(Failure::DirectoryLimit);
            }
            if self.remaining == 0 {
                return Err(Failure::BudgetExceeded);
            }
            self.remaining -= 1;
            count += 1;
            let name = raw.to_str().map_err(|_| Failure::Unreadable)?;
            if policy::sensitive(name) {
                return Err(Failure::Sensitive);
            }
            if crate::models::possible_model(name) {
                return Err(Failure::Protected);
            }
            let path = relative.join(name);
            if self
                .policy
                .excluded(&Path::new(&evidence.identity.root).join(&path), &path)
            {
                return Err(Failure::Protected);
            }
            let stat =
                fs::statat(dir.fd().map_err(io)?, raw, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
            if stat.st_dev != before.st_dev {
                return Err(Failure::MountBoundary);
            }
            if stat.st_ino != entry.ino() {
                return Err(Failure::DescendantChanged);
            }
            let identity = Identity::from(&stat);
            let flags = match identity.kind {
                Kind::Symlink => return Err(Failure::SymbolicLink),
                Kind::Other => return Err(Failure::SpecialEntry),
                Kind::Directory => OFlags::DIRECTORY | OFlags::RDONLY,
                Kind::File if stat.st_nlink > 1 => return Err(Failure::HardLink),
                Kind::File => OFlags::PATH,
            };
            let child = fs::openat2(
                dir.fd().map_err(io)?,
                raw,
                flags | OFlags::CLOEXEC,
                Mode::empty(),
                ResolveFlags::BENEATH | ResolveFlags::NO_XDEV | ResolveFlags::NO_SYMLINKS,
            )
            .map_err(io)?;
            if Identity::from(&fs::fstat(&child).map_err(io)?) != identity {
                return Err(Failure::DescendantChanged);
            }
            local.add(name, &stat);
            if identity.kind == Kind::Directory {
                children.push(self.walk(child, &path, depth + 1, evidence, None)?);
            } else {
                evidence.files += 1;
                evidence.size += scanner::size(&stat);
            }
        }
        if Identity::from(&dir.stat().map_err(io)?) != Identity::from(&before) {
            return Err(Failure::DescendantChanged);
        }
        let mut tree = TreeHash::new(local.finish());
        for child in children {
            tree.add(Some(child))
        }
        tree.finish().ok_or(Failure::DirectoryLimit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cross_mount_errors_fail_closed() {
        assert_eq!(io(Errno::XDEV), Failure::MountBoundary);
        assert_eq!(io(Errno::LOOP), Failure::SymbolicLink);
    }
}
