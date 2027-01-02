//! Local engine observations have their own accounting domain. Nothing here
//! contributes to a filesystem snapshot, artifact estimate or cleanup plan.
#[cfg(feature = "desktop")]
pub(crate) mod desktop;
mod docker;
mod podman;
mod wire;

use crate::session::Control;
use rustix::{
    fd::OwnedFd,
    fs::{self, Access, AtFlags, FileType, Mode, OFlags, ResolveFlags},
    process::geteuid,
};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, SeqAccess, Visitor},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

type Result<T> = std::result::Result<T, String>;
const MAX_RECORDS: usize = 20_000;

// A small payload can contain millions of empty objects. Bound the number of
// allocations while decoding, before expanding summaries into UI records.
struct Records<T>(Vec<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Records<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct List<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for List<T> {
            type Value = Records<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a bounded inventory list")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    if items.len() >= MAX_RECORDS {
                        return Err(de::Error::custom("Inventory record limit exceeded"));
                    }
                    items.push(item);
                }
                Ok(Records(items))
            }
        }
        deserializer.deserialize_seq(List(std::marker::PhantomData))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Endpoint {
    Docker,
    DockerRootless,
    Podman,
    PodmanRootless,
}

impl Endpoint {
    const ALL: [Self; 4] = [
        Self::Docker,
        Self::DockerRootless,
        Self::Podman,
        Self::PodmanRootless,
    ];
    fn rootless(self) -> bool {
        matches!(self, Self::DockerRootless | Self::PodmanRootless)
    }
    #[cfg(feature = "desktop")]
    fn engine(self) -> &'static str {
        match self {
            Self::Docker | Self::DockerRootless => "Docker",
            Self::Podman | Self::PodmanRootless => "Podman",
        }
    }
    fn path(self) -> PathBuf {
        let mut base = PathBuf::from("/run");
        if self.rootless() {
            base = base.join("user").join(geteuid().as_raw().to_string());
        }
        match self {
            Self::Docker | Self::DockerRootless => base.join("docker.sock"),
            Self::Podman | Self::PodmanRootless => base.join("podman/podman.sock"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Availability {
    Missing,
    Inaccessible,
    Invalid,
    Present,
}

#[derive(Serialize)]
pub struct Discovery {
    endpoint: Endpoint,
    path: PathBuf,
    availability: Availability,
}

fn probe(path: &Path, owner: u32) -> std::result::Result<OwnedFd, Availability> {
    let fd = fs::openat2(
        fs::CWD,
        path,
        OFlags::PATH | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )
    .map_err(|err| match err {
        rustix::io::Errno::NOENT => Availability::Missing,
        rustix::io::Errno::ACCESS | rustix::io::Errno::PERM => Availability::Inaccessible,
        _ => Availability::Invalid,
    })?;
    let stat = fs::fstat(&fd).map_err(|_| Availability::Inaccessible)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Socket || stat.st_uid != owner {
        return Err(Availability::Invalid);
    }
    fs::accessat(
        fs::CWD,
        path,
        Access::WRITE_OK,
        AtFlags::SYMLINK_NOFOLLOW | AtFlags::EACCESS,
    )
    .map_err(|_| Availability::Inaccessible)?;
    Ok(fd)
}

fn open(endpoint: Endpoint) -> std::result::Result<OwnedFd, Availability> {
    let uid = if endpoint.rootless() {
        geteuid().as_raw()
    } else {
        0
    };
    probe(&endpoint.path(), uid)
}

/// Discovery is entirely passive, even for a socket-activated service.
pub fn discover() -> Vec<Discovery> {
    Endpoint::ALL
        .into_iter()
        .map(|endpoint| Discovery {
            path: endpoint.path(),
            endpoint,
            availability: open(endpoint).map_or_else(|why| why, |_| Availability::Present),
        })
        .collect()
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    version: String,
    refreshed: u64,
    images: Section,
    containers: Section,
    volumes: Section,
    build_cache: Section,
    warnings: Vec<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Section {
    // None means the engine did not provide a list. An empty list is evidence.
    items: Option<Vec<Resource>>,
    total: Option<u64>,
    reclaimable: Option<u64>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Resource {
    id: String,
    name: String,
    size: Option<u64>,
    created: Option<i64>,
    shared_size: Option<u64>,
    unique_size: Option<u64>,
    references: Option<u64>,
    tags: Option<Vec<String>>,
    image: Option<String>,
    state: Option<String>,
    volumes: Option<Vec<String>>,
    containers: Option<Vec<String>>,
    driver: Option<String>,
    last_used: Option<i64>,
    reclaimable: Option<u64>,
    classes: Vec<&'static str>,
    evidence: Vec<String>,
}

impl Resource {
    fn classify(&mut self, class: &'static str, reason: impl Into<String>) {
        self.classes.push(class);
        self.evidence.push(reason.into());
    }
    fn referenced(&mut self) {
        match self.references {
            Some(0) => self.classify(
                "Unreferenced",
                "The engine reports zero container references.",
            ),
            Some(n) => self.classify(
                "Active",
                format!("Referenced by {n} container(s), including stopped containers."),
            ),
            None => self.classify("Unknown", "The engine did not report the reference count."),
        }
    }
    fn image(&mut self) {
        self.referenced();
        if self.shared_size.is_some_and(|n| n > 0) {
            self.classify("Shared", "Some layers are shared with other images.");
        }
        if self.unique_size.is_none() {
            self.unique_size = self
                .size
                .zip(self.shared_size)
                .and_then(|(size, shared)| size.checked_sub(shared));
        }
    }
    fn container(&mut self) {
        match self
            .state
            .as_deref()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("running" | "restarting" | "paused") => {
                self.classify("Active", "The engine reports a live or paused container.")
            }
            Some("exited" | "stopped" | "created" | "dead" | "configured") => {
                self.classify("Inactive", "The container is stopped or has yet to start.")
            }
            _ => self.classify("Unknown", "The engine did not confirm the container state."),
        }
    }
    fn volume(&mut self) {
        self.classify(
            "Persistent data",
            "This volume can contain irreplaceable data even without attached containers.",
        );
        self.referenced();
        if self.references.is_some_and(|n| n > 1) {
            self.classify("Shared", "Multiple containers reference this volume.");
        }
    }
}

fn number(value: Option<i64>) -> Option<u64> {
    value.and_then(|n| u64::try_from(n).ok())
}
fn timestamp(value: Option<String>) -> Option<i64> {
    OffsetDateTime::parse(&value?, &Rfc3339)
        .ok()
        .map(|t| t.unix_timestamp())
        .filter(|n| *n > 0)
}
fn tags(values: Option<Vec<String>>) -> Option<Vec<String>> {
    values.map(|mut tags| {
        tags.retain(|tag| !matches!(tag.as_str(), "" | "<none>:<none>" | "<none>"));
        tags
    })
}

impl Inventory {
    fn finish(mut self) -> Result<Self> {
        for section in [
            &self.images,
            &self.containers,
            &self.volumes,
            &self.build_cache,
        ] {
            if let Some(items) = &section.items
                && items.iter().any(|item| item.id.is_empty())
            {
                return Err(
                    "The engine returned an inventory record without an identifier.".into(),
                );
            }
        }
        let mut links = BTreeMap::<&str, Vec<String>>::new();
        let containers = self.containers.items.as_deref();
        let complete =
            containers.is_some_and(|items| items.iter().all(|item| item.volumes.is_some()));
        let mut associations = 0;
        for item in containers.unwrap_or_default() {
            for name in item.volumes.as_deref().unwrap_or_default() {
                associations += 1;
                if associations > 50_000 {
                    return Err("The inventory exceeds the volume association limit.".into());
                }
                let refs = links.entry(name).or_default();
                refs.push(item.name.clone());
            }
        }
        if let Some(volumes) = &mut self.volumes.items {
            for item in volumes {
                let refs = links.remove(item.name.as_str()).unwrap_or_default();
                if complete || !refs.is_empty() {
                    if item.references.is_some_and(|n| {
                        n < refs.len() as u64 || complete && n != refs.len() as u64
                    }) {
                        self.warnings.push("The engine reported inconsistent volume references. Refresh to check attachments.".into());
                        item.references = None;
                    }
                    item.containers = Some(refs);
                }
                item.volume();
            }
        }
        if !complete
            && self
                .volumes
                .items
                .as_ref()
                .is_some_and(|items| !items.is_empty())
        {
            self.warnings
                .push("Volume attachments may be incomplete.".into());
        }
        for (title, section) in [
            ("Images", &self.images),
            ("Containers", &self.containers),
            ("Volumes", &self.volumes),
        ] {
            if section.items.is_none() {
                self.warnings
                    .push(format!("{title} were unavailable in this response."));
            }
        }
        if self.images.items.is_none()
            && self.containers.items.is_none()
            && self.volumes.items.is_none()
            && self.build_cache.items.is_none()
        {
            return Err("The engine returned no supported inventory sections.".into());
        }
        self.warnings.sort_unstable();
        self.warnings.dedup();
        self.refreshed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Ok(self)
    }
}

// Only the adapters can select a fixed, read-only request. No renderer input
// can supply an HTTP method, URL, socket pathname or request body.
trait Engine {
    fn inventory(&self, client: &wire::Client<'_>) -> Result<Inventory>;
}

fn inspect(
    endpoint: Endpoint,
    fd: &OwnedFd,
    control: &Control,
    timeout: Duration,
    guard: impl Fn() -> Result<()>,
) -> Result<Inventory> {
    let client = wire::Client::new(fd, control, timeout, &guard);
    let inventory = match endpoint {
        Endpoint::Docker | Endpoint::DockerRootless => docker::Docker.inventory(&client),
        Endpoint::Podman | Endpoint::PodmanRootless => podman::Podman.inventory(&client),
    }?;
    client.check()?;
    let report = inventory.finish()?;
    client.check()?;
    Ok(report)
}

#[cfg(test)]
mod tests;
