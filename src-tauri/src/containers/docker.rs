use super::{
    Engine, Inventory, Records, Resource, Result, Section, number, tags, timestamp, wire::Client,
};
use serde::Deserialize;

pub(super) struct Docker;

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Version {
    version: String,
    api_version: String,
    #[serde(alias = "MinAPIVersion")]
    min_api_version: Option<String>,
    components: Vec<Component>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Component {
    name: String,
}

fn api(value: &str) -> Result<u16> {
    value
        .strip_prefix("1.")
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "Unsupported Docker API version.".into())
}

impl Engine for Docker {
    fn inventory(&self, client: &Client<'_>) -> Result<Inventory> {
        let version: Version = client.get("/version")?;
        if version
            .components
            .iter()
            .any(|c| c.name.to_ascii_lowercase().contains("podman"))
        {
            return Err("This socket reports Podman. Use its native endpoint.".into());
        }
        let max = api(&version.api_version)?;
        let min = version
            .min_api_version
            .as_deref()
            .map(api)
            .transpose()?
            .unwrap_or(0);
        if max < 41 || min > max || min > 52 {
            return Err("Docker needs a compatible API between 1.41 and 1.52.".into());
        }
        let data: Usage = if max >= 52 {
            client.get("/v1.52/system/df?verbose=1")?
        } else {
            client.get(&format!("/v1.{max}/system/df"))?
        };
        let mut images = section(data.image_usage, data.images, Image::resource);
        images.total = images.total.or(number(data.layers_size));
        let mut inventory = Inventory {
            version: version.version,
            images,
            containers: section(data.container_usage, data.containers, Container::resource),
            volumes: section(data.volume_usage, data.volumes, Volume::resource),
            build_cache: section(data.build_cache_usage, data.build_cache, Cache::resource),
            ..Default::default()
        };
        if inventory.build_cache.items.is_none() {
            inventory
                .warnings
                .push("The engine did not provide build cache records.".into());
        }
        Ok(inventory)
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Usage {
    layers_size: Option<i64>,
    images: Option<Records<Image>>,
    containers: Option<Records<Container>>,
    volumes: Option<Records<Volume>>,
    build_cache: Option<Records<Cache>>,
    #[serde(alias = "ImagesUsage")]
    image_usage: Option<Details<Image>>,
    #[serde(alias = "ContainersUsage")]
    container_usage: Option<Details<Container>>,
    #[serde(alias = "VolumesUsage")]
    volume_usage: Option<Details<Volume>>,
    build_cache_usage: Option<Details<Cache>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Details<T> {
    total_size: Option<i64>,
    reclaimable: Option<i64>,
    items: Option<Records<T>>,
}

fn section<T>(
    details: Option<Details<T>>,
    legacy: Option<Records<T>>,
    convert: fn(T) -> Resource,
) -> Section {
    let details = details.unwrap_or(Details {
        total_size: None,
        reclaimable: None,
        items: None,
    });
    Section {
        total: number(details.total_size),
        reclaimable: number(details.reclaimable),
        items: details
            .items
            .or(legacy)
            .map(|list| list.0.into_iter().map(convert).collect()),
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Image {
    #[serde(alias = "ID")]
    id: String,
    repo_tags: Option<Vec<String>>,
    created: Option<i64>,
    size: Option<i64>,
    shared_size: Option<i64>,
    containers: Option<i64>,
}

impl Image {
    fn resource(self) -> Resource {
        let mut item = Resource {
            name: self.id.clone(),
            id: self.id,
            tags: tags(self.repo_tags),
            created: self.created.filter(|n| *n > 0),
            size: number(self.size),
            shared_size: number(self.shared_size),
            references: number(self.containers),
            ..Default::default()
        };
        item.image();
        item
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct Container {
    #[serde(alias = "ID")]
    pub id: String,
    names: Vec<String>,
    image: Option<String>,
    created: Option<i64>,
    #[serde(alias = "SizeRW")]
    size_rw: Option<i64>,
    state: Option<String>,
    mounts: Option<Vec<Mount>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Mount {
    #[serde(rename = "Type")]
    kind: Option<String>,
    name: Option<String>,
}

impl Container {
    pub fn volumes(self) -> Option<Vec<String>> {
        let mut volumes = Vec::new();
        for mount in self.mounts? {
            if mount.kind?.as_str() == "volume" {
                volumes.push(mount.name?);
            }
        }
        volumes.sort_unstable();
        volumes.dedup();
        Some(volumes)
    }
    fn resource(mut self) -> Resource {
        let mut item = Resource {
            name: self
                .names
                .first()
                .map(|s| s.trim_start_matches('/').to_owned())
                .unwrap_or_else(|| self.id.clone()),
            id: std::mem::take(&mut self.id),
            image: self.image.take(),
            state: self.state.take(),
            created: self.created.filter(|n| *n > 0),
            size: number(self.size_rw),
            volumes: self.volumes(),
            ..Default::default()
        };
        item.container();
        item
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct Volume {
    pub name: String,
    pub driver: Option<String>,
    usage_data: Option<VolumeUsage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct VolumeUsage {
    size: Option<i64>,
    ref_count: Option<i64>,
}

impl Volume {
    fn resource(self) -> Resource {
        Resource {
            id: self.name.clone(),
            name: self.name,
            driver: self.driver,
            size: self.usage_data.as_ref().and_then(|v| number(v.size)),
            references: self.usage_data.and_then(|v| number(v.ref_count)),
            ..Default::default()
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Cache {
    #[serde(rename = "ID", alias = "Id")]
    id: String,
    size: Option<i64>,
    in_use: Option<bool>,
    shared: Option<bool>,
    last_used_at: Option<String>,
    created_at: Option<String>,
}

impl Cache {
    fn resource(self) -> Resource {
        let mut item = Resource {
            name: self.id.clone(),
            id: self.id,
            size: number(self.size),
            last_used: timestamp(self.last_used_at),
            created: timestamp(self.created_at),
            ..Default::default()
        };
        match self.in_use {
            Some(true) => item.classify("Active", "The builder reports this record in use."),
            Some(false) => item.classify("Inactive", "The builder reports this record idle."),
            None => item.classify("Unknown", "The builder did not report usage."),
        }
        if self.shared == Some(true) {
            item.classify("Shared", "The builder reports shared storage.");
        }
        item
    }
}
