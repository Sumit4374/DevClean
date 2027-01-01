//! Observed metadata is evidence for revalidation, never a deletion capability.
use rustix::fs::{self, FileType, Mode, OFlags, ResolveFlags, Stat};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Directory,
    File,
    Symlink,
    Other,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub device: u64,
    pub inode: u64,
    pub kind: Kind,
    pub changed: i64,
    pub changed_ns: u64,
    pub size: i64,
}
impl From<&Stat> for Identity {
    fn from(st: &Stat) -> Self {
        let kind = match FileType::from_raw_mode(st.st_mode) {
            FileType::Directory => Kind::Directory,
            FileType::RegularFile => Kind::File,
            FileType::Symlink => Kind::Symlink,
            _ => Kind::Other,
        };
        Self {
            device: st.st_dev,
            inode: st.st_ino,
            kind,
            changed: st.st_ctime,
            changed_ns: st.st_ctime_nsec,
            size: st.st_size,
        }
    }
}
impl Identity {
    pub fn same_object(self, other: Self) -> bool {
        self.device == other.device && self.inode == other.inode && self.kind == other.kind
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootGrant {
    pub generation: i64,
    pub device: u64,
    pub inode: u64,
    pub mount: u64,
}
impl RootGrant {
    pub fn capture(path: &str, generation: i64) -> Result<Self, String> {
        crate::policy::validate_root(path)?;
        let fd = crate::scanner::open_folder(Path::new(path))
            .map_err(|e| format!("Cannot access this folder: {e}"))?;
        Self::from_fd(&fd, generation)
    }
    pub(crate) fn from_fd(fd: &rustix::fd::OwnedFd, generation: i64) -> Result<Self, String> {
        let stat = fs::fstat(fd).map_err(|e| e.to_string())?;
        let mount = fs::statx(fd, "", fs::AtFlags::EMPTY_PATH, fs::StatxFlags::MNT_ID)
            .map_err(|e| format!("Cannot verify the root mount: {e}"))?;
        if mount.stx_mask & fs::StatxFlags::MNT_ID.bits() == 0 {
            return Err("Root mount identity unavailable. Linux 5.8 or later is required.".into());
        }
        Ok(Self {
            generation,
            device: stat.st_dev,
            inode: stat.st_ino,
            mount: mount.stx_mnt_id,
        })
    }
    pub fn matches(&self, fd: &rustix::fd::OwnedFd) -> bool {
        Self::from_fd(fd, self.generation).is_ok_and(|actual| &actual == self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Binding {
    pub root: String,
    pub relative: String,
    pub root_identity: Identity,
    pub object: Identity,
    #[serde(default)]
    pub grant: Option<RootGrant>,
}
impl Binding {
    pub fn new(
        root: &str,
        path: &str,
        root_identity: Identity,
        object: Identity,
    ) -> Result<Self, String> {
        let relative = Path::new(path)
            .strip_prefix(root)
            .map_err(|_| "Outside approved root")?;
        let relative = relative.to_str().ok_or("Non-UTF-8 relative path")?;
        validate_relative(relative)?;
        Ok(Self {
            root: root.into(),
            relative: relative.into(),
            root_identity,
            object,
            grant: None,
        })
    }
    pub fn verify(&self, approved: &[String]) -> Result<(), String> {
        self.open_verified(approved)
            .map(|_| ())
            .map_err(|e| format!("{e:?}"))
    }
    pub(crate) fn open_verified(
        &self,
        approved: &[String],
    ) -> Result<rustix::fd::OwnedFd, BindingError> {
        let root = self.open_root(approved)?;
        let fd = open_relative(&root, &self.relative)?;
        let actual = Identity::from(&fs::fstat(&fd).map_err(|_| BindingError::Unreadable)?);
        if actual != self.object {
            return Err(BindingError::Object);
        }
        Ok(fd)
    }
    pub(crate) fn open_root(
        &self,
        approved: &[String],
    ) -> Result<rustix::fd::OwnedFd, BindingError> {
        if !approved.contains(&self.root) {
            return Err(BindingError::Root);
        }
        crate::policy::validate_root(&self.root).map_err(|_| BindingError::Root)?;
        let root =
            crate::scanner::open_folder(Path::new(&self.root)).map_err(|_| BindingError::Root)?;
        let actual = Identity::from(&fs::fstat(&root).map_err(|_| BindingError::Root)?);
        if !actual.same_object(self.root_identity)
            || self.grant.as_ref().is_some_and(|g| !g.matches(&root))
        {
            return Err(BindingError::Root);
        }
        Ok(root)
    }
}
pub(crate) fn open_relative(
    root: &rustix::fd::OwnedFd,
    relative: &str,
) -> Result<rustix::fd::OwnedFd, BindingError> {
    validate_relative(relative).map_err(|_| BindingError::Object)?;
    fs::openat2(
        root,
        relative,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_XDEV | ResolveFlags::NO_SYMLINKS,
    )
    .map_err(|e| match e {
        rustix::io::Errno::XDEV => BindingError::Mount,
        rustix::io::Errno::LOOP => BindingError::Link,
        rustix::io::Errno::ACCESS | rustix::io::Errno::PERM => BindingError::Unreadable,
        _ => BindingError::Object,
    })
}
#[derive(Debug)]
pub(crate) enum BindingError {
    Root,
    Object,
    Link,
    Mount,
    Unreadable,
}
fn validate_relative(path: &str) -> Result<(), String> {
    if path.is_empty()
        || path.contains('\0')
        || path.split('/').any(|p| matches!(p, "" | "." | ".."))
        || Path::new(path)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("Invalid relative path".into());
    }
    Ok(())
}
