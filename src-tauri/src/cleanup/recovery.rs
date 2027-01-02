//! Only the test binary can construct a scope. No constructor accepts an existing path.
use super::{
    FilesystemEvidence, OperationFailure as Failure, RecoveryRecord, now, validate::Inspection,
};
use crate::{
    identity::{self, Identity, RootGrant},
    model::Config,
    policy::Policy,
    scanner,
};
use rustix::{
    fd::OwnedFd,
    fs::{self, AtFlags, RenameFlags},
    io::Errno,
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use tempfile::TempDir;

type Result<T> = std::result::Result<T, Failure>;

pub(super) struct Scope {
    temp: TempDir,
    pub root: PathBuf,
    pub vault: PathBuf,
    workspace: RootGrant,
    quarantine: RootGrant,
    _lock: OwnedFd,
}

impl Scope {
    pub fn new() -> std::result::Result<Self, String> {
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let lock = scanner::open_folder(temp.path()).map_err(|e| e.to_string())?;
        fs::flock(&lock, fs::FlockOperation::NonBlockingLockExclusive)
            .map_err(|e| e.to_string())?;
        let root = temp.path().join("workspace");
        let vault = temp.path().join("quarantine");
        for path in [&root, &vault] {
            fs::mkdir(path, fs::Mode::RWXU).map_err(|e| e.to_string())?;
        }
        let workspace = RootGrant::capture(root.to_str().ok_or("Invalid fixture path")?, 1)?;
        let quarantine = RootGrant::capture(vault.to_str().ok_or("Invalid fixture path")?, 1)?;
        if workspace.device != quarantine.device || workspace.mount != quarantine.mount {
            return Err("Fixture and recovery mount differ".into());
        }
        Ok(Self {
            temp,
            root,
            vault,
            workspace,
            quarantine,
            _lock: lock,
        })
    }

    pub fn database(&self) -> PathBuf {
        self.temp.path().join("journal.sqlite")
    }

    pub fn destination(&self, operation_id: &str, id: usize) -> String {
        self.vault
            .join(format!("{operation_id}-{id}"))
            .display()
            .to_string()
    }

    pub fn available(&self) -> Option<u64> {
        let dir = scanner::open_folder(&self.root).ok()?;
        if !self.workspace.matches(&dir) {
            return None;
        }
        let stat = fs::fstatvfs(&dir).ok()?;
        stat.f_bavail.checked_mul(stat.f_frsize)
    }

    pub fn observation(
        &self,
        config: &Config,
        id: &str,
        item: &super::CleanupOperationItem,
    ) -> String {
        let endpoints = item
            .evidence
            .as_ref()
            .and_then(|e| self.endpoints(config, e, id, item.candidate_id).ok());
        let Some(endpoints) = endpoints else {
            return "Recovery locations could not be verified.".into();
        };
        let expected = item.evidence.as_ref().unwrap().identity.object;
        let describe = |parent: &OwnedFd, name: &str| match fs::statat(
            parent,
            name,
            AtFlags::SYMLINK_NOFOLLOW,
        ) {
            Err(Errno::NOENT) => "absent",
            Err(_) => "unavailable",
            Ok(stat) if expected.same_object(Identity::from(&stat)) => "matching object",
            Ok(_) => "different object",
        };
        format!(
            "Restart observation · Original {} · Quarantine {}. Manual review required.",
            describe(&endpoints.parent, "target"),
            describe(&endpoints.vault, &endpoints.name)
        )
    }

    pub fn endpoints(
        &self,
        config: &Config,
        evidence: &FilesystemEvidence,
        operation_id: &str,
        id: usize,
    ) -> Result<Endpoints> {
        let binding = &evidence.identity;
        let original = self.root.join(&binding.relative);
        let project = Path::new(&evidence.project.path);
        if Path::new(&binding.root) != self.root
            || binding.grant.as_ref() != Some(&self.workspace)
            || config.grants.get(&binding.root) != Some(&self.workspace)
            || original != project.join("target")
            || project.parent() != Some(self.root.as_path())
            || evidence.project.rule != "cargo.target"
        {
            return Err(Failure::OutsideFixture);
        }
        let policy = Policy::new(config).map_err(|_| Failure::PolicyChanged)?;
        if !policy.approved_folder(&original)
            || !policy.permits_recovery(&original)
            || !policy.permits_recovery(&self.vault)
        {
            return Err(Failure::PolicyChanged);
        }
        let root = binding
            .open_root(&config.roots)
            .map_err(|_| Failure::IdentityChanged)?;
        let relative = project
            .strip_prefix(&self.root)
            .map_err(|_| Failure::OutsideFixture)?;
        let parent =
            identity::open_relative(&root, relative.to_str().ok_or(Failure::OutsideFixture)?)
                .map_err(|_| Failure::IdentityChanged)?;
        let current = Identity::from(&fs::fstat(&parent).map_err(failure)?);
        if !current.same_object(evidence.project.identity) {
            return Err(Failure::IdentityChanged);
        }
        let vault = scanner::open_folder(&self.vault).map_err(|e| match e {
            Errno::ACCESS | Errno::PERM => Failure::PermissionDenied,
            _ => Failure::UnavailableDestination,
        })?;
        if !self.quarantine.matches(&vault)
            || fs::fstat(&vault).map_err(failure)?.st_mode & 0o777 != 0o700
        {
            return Err(Failure::UnavailableDestination);
        }
        let name = format!("{operation_id}-{id}");
        if name.contains('/') || name.contains('\0') {
            return Err(Failure::OutsideFixture);
        }
        Ok(Endpoints {
            parent,
            vault,
            name,
        })
    }
}

pub(super) fn failure(error: Errno) -> Failure {
    match error {
        Errno::EXIST | Errno::NOTEMPTY => Failure::Collision,
        Errno::ACCESS | Errno::PERM | Errno::ROFS => Failure::PermissionDenied,
        Errno::XDEV => Failure::CrossDevice,
        Errno::NOSPC => Failure::DiskFull,
        Errno::NOENT | Errno::NOTDIR | Errno::LOOP => Failure::IdentityChanged,
        _ => Failure::Filesystem(error.to_string()),
    }
}

pub(super) struct Endpoints {
    parent: OwnedFd,
    vault: OwnedFd,
    name: String,
}

fn absent(parent: &OwnedFd, name: &str) -> Result<()> {
    match fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Err(Failure::Collision),
        Err(Errno::NOENT) => Ok(()),
        Err(e) => Err(failure(e)),
    }
}

fn open(parent: &OwnedFd, name: &str) -> Result<OwnedFd> {
    identity::open_relative(parent, name).map_err(|_| Failure::IdentityChanged)
}

impl Endpoints {
    fn pair(&self, restoring: bool) -> ((&OwnedFd, &str), (&OwnedFd, &str)) {
        let source = (&self.parent, "target");
        let destination = (&self.vault, self.name.as_str());
        if restoring {
            (destination, source)
        } else {
            (source, destination)
        }
    }

    pub fn verify(
        &self,
        inspection: &mut Inspection<'_>,
        evidence: &FilesystemEvidence,
        receipt: Option<&RecoveryRecord>,
    ) -> Result<()> {
        let ((source, name), (dest, new_name)) = self.pair(receipt.is_some());
        absent(dest, new_name)?;
        let fd = open(source, name)?;
        let identity = Identity::from(&fs::fstat(&fd).map_err(failure)?);
        if identity != receipt.map_or(evidence.identity.object, |r| r.identity) {
            return Err(Failure::IdentityChanged);
        }
        if receipt.is_some() {
            inspection
                .verify_relocated(fd, evidence)
                .map_err(Failure::Validation)?;
        }
        Ok(())
    }

    // A successful syscall crosses the journal boundary. Anything that fails
    // afterwards is uncertain, even if the destination looks plausible.
    pub fn move_one(&self, restoring: bool) -> Result<()> {
        let ((from, name), (to, target)) = self.pair(restoring);
        fs::renameat_with(from, name, to, target, RenameFlags::NOREPLACE).map_err(failure)
    }

    pub fn verify_move(
        &self,
        config: &Config,
        evidence: &FilesystemEvidence,
        restoring: bool,
    ) -> Result<Identity> {
        let ((source, name), (dest, target)) = self.pair(restoring);
        fs::fsync(source).map_err(failure)?;
        fs::fsync(dest).map_err(failure)?;
        absent(source, name)?;
        let fd = open(dest, target)?;
        let identity = Identity::from(&fs::fstat(&fd).map_err(failure)?);
        let mut inspection = Inspection {
            config,
            policy: Policy::new(config).map_err(|_| Failure::PolicyChanged)?,
            cancelled: &AtomicBool::new(false),
            remaining: super::MAX_ENTRIES,
        };
        inspection
            .verify_relocated(fd, evidence)
            .map_err(Failure::Validation)?;
        let current = Identity::from(&fs::fstat(open(dest, target)?).map_err(failure)?);
        if identity != current {
            return Err(Failure::IdentityChanged);
        }
        Ok(identity)
    }
}

pub(super) fn receipt(path: String, identity: Identity) -> RecoveryRecord {
    RecoveryRecord {
        path,
        identity,
        verified_at: now(),
        restored_at: None,
    }
}
