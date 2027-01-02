use super::{
    Engine, Inventory, Records, Resource, Result, Section, docker, number, timestamp, wire::Client,
};
use serde::Deserialize;
use std::collections::BTreeMap;

pub(super) struct Podman;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Version {
    version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Usage {
    images_size: Option<i64>,
    images: Option<Records<Image>>,
    containers: Option<Records<Container>>,
    volumes: Option<Records<Volume>>,
}

impl Engine for Podman {
    fn inventory(&self, client: &Client<'_>) -> Result<Inventory> {
        let version: Version = client.get("/v4.0.0/libpod/version")?;
        if version
            .version
            .split('.')
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .is_none_or(|v| v < 4)
        {
            return Err("Podman needs Libpod API 4 or newer.".into());
        }
        let data: Usage = client.get("/v4.0.0/libpod/system/df")?;
        let mut report = Inventory {
            version: version.version,
            images: Section {
                total: number(data.images_size),
                items: data.images.map(|list| images(list.0)),
                ..Default::default()
            },
            ..Default::default()
        };
        // Libpod df reports a count of local volumes, but no mount names or
        // drivers. Only request the supplementary lists when needed.
        if let Some(Records(items)) = data.containers {
            let mut mounts = BTreeMap::new();
            if !items.is_empty() {
                match client.get::<Records<docker::Container>>("/v1.40/containers/json?all=1") {
                    Ok(Records(list)) => {
                        for mut item in list {
                            mounts.insert(std::mem::take(&mut item.id), item.volumes());
                        }
                    }
                    Err(_) => report
                        .warnings
                        .push("Podman did not provide container mount names.".into()),
                }
            }
            report.containers.items = Some(
                items
                    .into_iter()
                    .map(|item| {
                        let names = mounts.remove(&item.container_id).flatten();
                        item.resource(names)
                    })
                    .collect(),
            );
        }
        if let Some(Records(items)) = data.volumes {
            let mut drivers = BTreeMap::new();
            if !items.is_empty() {
                match client.get::<Records<docker::Volume>>("/v4.0.0/libpod/volumes/json") {
                    Ok(Records(list)) => {
                        for volume in list {
                            drivers.insert(volume.name, volume.driver);
                        }
                    }
                    Err(_) => report
                        .warnings
                        .push("Podman did not provide volume drivers.".into()),
                }
            }
            report.volumes.items = Some(
                items
                    .into_iter()
                    .map(|item| {
                        let driver = drivers.remove(&item.volume_name).flatten();
                        item.resource(driver)
                    })
                    .collect(),
            );
        }
        Ok(report)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Image {
    #[serde(rename = "ImageID")]
    image_id: String,
    repository: Option<String>,
    tag: Option<String>,
    created: Option<String>,
    size: Option<i64>,
    shared_size: Option<i64>,
    unique_size: Option<i64>,
    containers: Option<i64>,
}

fn images(list: Vec<Image>) -> Vec<Resource> {
    // Libpod emits one row per tag. The image ID identifies storage.
    let mut by_id = BTreeMap::<String, Resource>::new();
    for image in list {
        let item = by_id
            .entry(image.image_id.clone())
            .or_insert_with(|| Resource {
                id: image.image_id.clone(),
                name: image.image_id,
                created: timestamp(image.created),
                size: number(image.size),
                shared_size: number(image.shared_size),
                unique_size: number(image.unique_size),
                references: number(image.containers),
                ..Default::default()
            });
        if let Some((repository, tag)) = image.repository.zip(image.tag) {
            let tags = item.tags.get_or_insert_with(Vec::new);
            if !repository.is_empty()
                && !tag.is_empty()
                && repository != "<none>"
                && tag != "<none>"
            {
                tags.push(format!("{repository}:{tag}"));
            }
        }
    }
    by_id
        .into_values()
        .map(|mut item| {
            if let Some(tags) = &mut item.tags {
                tags.sort_unstable();
                tags.dedup();
            }
            item.image();
            item
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Container {
    #[serde(rename = "ContainerID")]
    container_id: String,
    names: Option<String>,
    image: Option<String>,
    created: Option<String>,
    status: Option<String>,
    #[serde(rename = "RWSize")]
    rw_size: Option<i64>,
    local_volumes: Option<i64>,
}

impl Container {
    fn resource(self, volumes: Option<Vec<String>>) -> Resource {
        let mut item = Resource {
            name: self.names.unwrap_or_else(|| self.container_id.clone()),
            id: self.container_id,
            created: timestamp(self.created),
            image: self.image,
            state: self.status,
            size: number(self.rw_size),
            volumes,
            ..Default::default()
        };
        if item.volumes.is_none() && self.local_volumes == Some(0) {
            item.volumes = Some(Vec::new());
        }
        item.container();
        item
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Volume {
    volume_name: String,
    size: Option<i64>,
    links: Option<i64>,
    reclaimable_size: Option<i64>,
}

impl Volume {
    fn resource(self, driver: Option<String>) -> Resource {
        Resource {
            id: self.volume_name.clone(),
            name: self.volume_name,
            driver,
            size: number(self.size),
            references: number(self.links),
            reclaimable: number(self.reclaimable_size),
            ..Default::default()
        }
    }
}
