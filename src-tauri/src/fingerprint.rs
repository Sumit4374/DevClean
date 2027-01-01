//! Deterministic metadata fingerprints. No contents or symlink targets are read.
use rustix::fs::Stat;
use sha2::{Digest, Sha256};

pub(crate) const MAX_ENTRIES: usize = 100_000;
pub(crate) type Hash = [u8; 32];

fn entry(name: &str, st: &Stat) -> Hash {
    let mut hash = Sha256::new();
    hash.update((name.len() as u64).to_le_bytes());
    hash.update(name.as_bytes());
    hash.update(st.st_dev.to_le_bytes());
    hash.update(st.st_ino.to_le_bytes());
    hash.update(st.st_mode.to_le_bytes());
    hash.update(st.st_nlink.to_le_bytes());
    hash.update(st.st_size.to_le_bytes());
    hash.update(st.st_blocks.to_le_bytes());
    hash.update(st.st_ctime.to_le_bytes());
    hash.update(st.st_ctime_nsec.to_le_bytes());
    hash.update(st.st_mtime.to_le_bytes());
    hash.update(st.st_mtime_nsec.to_le_bytes());
    hash.finalize().into()
}

pub(crate) struct DirectoryHash {
    own: Hash,
    entries: Vec<Hash>,
    overflow: bool,
}
impl DirectoryHash {
    pub fn new(st: &Stat) -> Self {
        Self {
            own: entry("", st),
            entries: Vec::new(),
            overflow: false,
        }
    }
    pub fn add(&mut self, name: &str, stat: &Stat) {
        if self.entries.len() == MAX_ENTRIES {
            self.overflow = true;
            return;
        }
        self.entries.push(entry(name, stat));
    }
    pub fn finish(mut self) -> Option<Hash> {
        if self.overflow {
            return None;
        }
        self.entries.sort_unstable();
        let mut hash = Sha256::new();
        hash.update(b"devclean-directory-v1");
        hash.update(self.own);
        for entry in self.entries {
            hash.update(entry)
        }
        Some(hash.finalize().into())
    }
}

#[derive(Clone, Default)]
pub(crate) struct TreeHash {
    local: Option<Hash>,
    children: Vec<Hash>,
}
impl TreeHash {
    pub fn new(local: Option<Hash>) -> Self {
        Self {
            local,
            children: vec![],
        }
    }
    pub fn add(&mut self, child: Option<Hash>) {
        match child {
            Some(hash) => self.children.push(hash),
            None => self.local = None,
        }
    }
    pub fn finish(&mut self) -> Option<Hash> {
        let mut hash = Sha256::new();
        hash.update(b"devclean-subtree-v1");
        hash.update(self.local?);
        self.children.sort_unstable();
        for child in &self.children {
            hash.update(child)
        }
        Some(hash.finalize().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_limit_propagates_to_ancestors() {
        let tmp = tempfile::tempdir().unwrap();
        let stat = rustix::fs::stat(tmp.path()).unwrap();
        let mut directory = DirectoryHash::new(&stat);
        for i in 0..MAX_ENTRIES {
            directory.add(&i.to_string(), &stat);
        }
        let mut over = DirectoryHash::new(&stat);
        over.entries = directory.entries.clone();
        assert!(directory.finish().is_some());
        over.add("extra", &stat);
        let mut parent = TreeHash::new(DirectoryHash::new(&stat).finish());
        parent.add(over.finish());
        assert!(parent.finish().is_none());
    }
}
