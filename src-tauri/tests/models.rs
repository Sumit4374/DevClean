use devclean::{
    environment::{Location, StorageKind},
    model::{Config, Report, Risk, Size},
    models::{self, Library},
    scanner::{Control, scan},
    storage::{ConfigChange, Store},
};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
};
use tempfile::{TempDir, tempdir};

struct Fixture {
    home: TempDir,
    db: Store,
    vars: BTreeMap<String, String>,
}
impl Fixture {
    fn new() -> Self {
        let home = tempdir().unwrap();
        let db = Store::open(&home.path().join("db")).unwrap();
        let vars = BTreeMap::from([("HOME".into(), home.path().display().to_string())]);
        Self { home, db, vars }
    }
    fn dir(&self, name: &str) -> PathBuf {
        let path = self.home.path().join(name);
        fs::create_dir_all(&path).unwrap();
        path
    }
    fn file(&self, name: &str, data: impl AsRef<[u8]>) -> PathBuf {
        let path = self.home.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, data).unwrap();
        path
    }
    fn discover(&self) -> Vec<Location> {
        models::discover(&self.db.config().unwrap(), &self.vars)
            .unwrap()
            .locations
    }
    fn select(&mut self, location: Location) -> Config {
        self.db
            .update_config(
                self.db.config().unwrap().generation,
                ConfigChange::IncludeEnvironment(Box::new(location)),
            )
            .unwrap()
    }
    fn include(&mut self, tool: &str) -> Config {
        let location = self
            .discover()
            .into_iter()
            .find(|item| item.tool == tool)
            .unwrap();
        self.select(location)
    }
    fn scan(&self) -> Report {
        scan(&self.db.config().unwrap(), &Control::default(), |_| {}).unwrap()
    }
}

fn library(report: &Report) -> &Library {
    let item = &report.summary.environments[0];
    let library = item.models.as_ref().unwrap();
    let mut total = library.exclusive;
    total += library.shared;
    total += library.unattributed;
    assert_eq!(Some(total), item.size);
    library
}

#[test]
fn discovery_checks_defaults_and_overrides_without_granting_scope() {
    let mut f = Fixture::new();
    assert!(f.discover().is_empty());
    for dir in [
        ".ollama/models/blobs",
        ".cache/huggingface/hub",
        ".cache/huggingface/transformers",
        ".cache/huggingface/datasets",
        ".lmstudio/models",
        ".cache/lm-studio/models",
        ".cache/torch/hub/checkpoints",
        ".keras/models",
        ".keras/datasets",
    ] {
        f.dir(dir);
    }
    let found = f.discover();
    assert_eq!(found.len(), 9);
    assert!(
        found
            .iter()
            .all(|l| l.category == StorageKind::Model && l.risk == Risk::High)
    );
    assert!(f.db.config().unwrap().roots.is_empty());
    assert!(f.db.history().unwrap().is_empty());
    for (key, dir) in [
        ("OLLAMA_MODELS", "custom-ollama"),
        ("HF_HOME", "custom-hf"),
        ("HF_HUB_CACHE", "custom-hub"),
        ("HF_DATASETS_CACHE", "custom-data"),
        ("TORCH_HOME", "custom-torch"),
        ("TRANSFORMERS_CACHE", "custom-transformers"),
        ("KERAS_HOME", "custom-keras"),
    ] {
        f.vars.insert(key.into(), f.dir(dir).display().to_string());
    }
    for dir in [
        "custom-torch/hub",
        "custom-keras/models",
        "custom-keras/datasets",
    ] {
        f.dir(dir);
    }
    assert_eq!(
        f.discover()
            .iter()
            .filter(|l| l.path.contains("/custom-"))
            .count(),
        7
    );
    f.vars
        .insert("HF_HUB_CACHE".into(), "/usr/share/models".into());
    assert!(f.discover().iter().all(|l| l.tool != "Hugging Face Hub"));
    assert!(models::custom(&Config::default(), &f.dir(".ssh/models"), false).is_err());
}

#[test]
fn ollama_tags_share_blobs_without_charging_references_twice() {
    let mut f = Fixture::new();
    let hash = "a".repeat(64);
    let other = "b".repeat(64);
    let root = ".ollama/models";
    f.file(&format!("{root}/blobs/sha256-{hash}"), b"12345678");
    f.file(&format!("{root}/blobs/sha256-{other}"), b"abc");
    let layer = serde_json::json!({"digest":format!("sha256:{hash}"),"size":8});
    for tag in ["v1", "v2"] {
        let mut layers = vec![layer.clone(), layer.clone()];
        if tag == "v2" {
            layers.push(serde_json::json!({"digest":format!("sha256:{other}"),"size":3}));
        }
        f.file(
            &format!("{root}/manifests/registry.ollama.ai/library/demo/{tag}"),
            serde_json::json!({"schemaVersion":2,"layers":layers}).to_string(),
        );
    }
    f.include("Ollama");
    let report = f.scan();
    let lib = library(&report);
    assert_eq!(lib.items.len(), 3);
    assert_eq!(lib.items[0].revision.as_deref(), Some("v1"));
    assert_eq!(lib.items[0].logical, Some(8));
    assert_eq!(lib.items[0].exclusive, Some(Size::default()));
    assert_eq!(lib.items[1].logical, Some(11));
    assert_eq!(lib.shared.apparent, 8);
    assert_eq!(lib.exclusive.apparent, 3);
    assert_eq!(lib.items[2].category, "Shared model blob");
    assert_eq!(report.summary.plan_eligible, Size::default());
    assert!(report.summary.candidates.is_empty());
    let saved = f.db.save_scan(report).unwrap();
    let db = Store::open(&f.home.path().join("db")).unwrap();
    let loaded = db.summary(Some(saved.id)).unwrap().unwrap();
    assert_eq!(
        loaded.environments[0]
            .models
            .as_ref()
            .unwrap()
            .shared
            .apparent,
        8
    );
    let mut json = serde_json::to_value(loaded).unwrap();
    json["environments"][0]
        .as_object_mut()
        .unwrap()
        .remove("models");
    let old = serde_json::from_value::<devclean::model::Summary>(json).unwrap();
    assert!(old.environments[0].models.is_none());
}

#[test]
fn invalid_missing_and_oversized_manifests_cannot_claim_exclusive_bytes() {
    let mut f = Fixture::new();
    let dir = ".ollama/models/manifests/registry/library/test";
    for (tag, content) in [
        ("bad", "{"),
        (
            "escape",
            r#"{"schemaVersion":2,"layers":[{"digest":"sha256:../../outside"}]}"#,
        ),
        (
            "missing",
            &format!(
                r#"{{"schemaVersion":2,"layers":[{{"digest":"sha256:{}"}}]}}"#,
                "d".repeat(64)
            ),
        ),
    ] {
        f.file(&format!("{dir}/{tag}"), content);
    }
    f.file(&format!("{dir}/oversized"), vec![0; 256 * 1024 + 1]);
    f.include("Ollama");
    let report = f.scan();
    let lib = library(&report);
    assert!(lib.partial);
    assert_eq!(lib.items.len(), 4);
    assert!(
        lib.items
            .iter()
            .all(|item| item.partial && item.logical.is_none())
    );
    assert_eq!(lib.exclusive, Size::default());
    assert!(lib.items.iter().all(|item| item.exclusive.is_none()));
    assert_eq!(lib.unattributed, report.summary.size);
}

#[test]
fn hub_resolves_only_observed_sibling_blobs_and_preserves_snapshot_revisions() {
    let mut f = Fixture::new();
    let base = ".cache/huggingface/hub/models--team--demo";
    f.file(&format!("{base}/blobs/hash"), b"shared");
    for revision in ["r1", "r2"] {
        let folder = f.dir(&format!("{base}/snapshots/{revision}"));
        symlink("../../blobs/hash", folder.join("weights.safetensors")).unwrap();
        symlink("../../blobs/hash", folder.join("duplicate.safetensors")).unwrap();
    }
    f.file(
        &format!("{base}/snapshots/r2/additional.onnx"),
        b"exclusive",
    );
    f.include("Hugging Face Hub");
    let report = f.scan();
    let lib = library(&report);
    assert_eq!(lib.items[0].name, "team/demo");
    assert_eq!(lib.items[0].format, "SafeTensors");
    assert_eq!(lib.items[0].logical, Some(6));
    assert_eq!(lib.items[1].format, "Mixed");
    assert_eq!(lib.shared.apparent, 6);
    assert_eq!(lib.exclusive.apparent, 9);
    assert_eq!(report.summary.links, 4);
    let outside = f.file("outside", vec![0; 2048]);
    let folder = f.dir(&format!("{base}/snapshots/r3"));
    symlink(outside, folder.join("external.gguf")).unwrap();
    symlink("../../blobs/missing", folder.join("absent.onnx")).unwrap();
    let incomplete = f.scan();
    let lib = library(&incomplete);
    assert!(lib.partial);
    assert!(
        lib.items
            .iter()
            .any(|item| item.revision.as_deref() == Some("r3") && item.logical.is_none())
    );
    assert_eq!(lib.exclusive, Size::default());
    assert!(incomplete.summary.size.apparent < 2048);
}

#[test]
fn model_storage_inside_project_is_accounted_once_and_protects_old_candidates() {
    let mut f = Fixture::new();
    let project = f.dir("project");
    f.file("project/Cargo.toml", "[package]");
    f.file("project/target/debug/a", "build");
    let root = project.display().to_string();
    f.db.update_config(0, ConfigChange::Approve(vec![root]))
        .unwrap();
    let old = f.db.save_scan(f.scan()).unwrap();
    assert_eq!(old.candidates.len(), 1);
    let weights = f.file("project/target/models/weights.ckpt", b"checkpoint");
    fs::hard_link(&weights, project.join("other")).unwrap();
    let before = f.scan();
    assert_eq!(before.summary.candidates[0].risk, Risk::Protected);
    let location =
        models::custom(&f.db.config().unwrap(), weights.parent().unwrap(), false).unwrap();
    let config = f.select(location);
    assert_eq!(config.roots.len(), 1);
    assert_eq!(
        f.db.summary(Some(old.id)).unwrap().unwrap().candidates[0].risk,
        Risk::Protected
    );
    let report = f.scan();
    let lib = library(&report);
    assert_eq!(lib.items[0].category, "Custom checkpoint");
    assert_eq!(lib.items[0].shared.apparent, 10);
    assert_eq!(report.summary.duplicates, 1);
    assert_eq!(report.summary.size, before.summary.size);
    assert!(report.summary.candidates.is_empty());
    let mut total = report.summary.projects[0].own;
    total += report.summary.environments[0].size.unwrap();
    assert_eq!(total, report.summary.size);
    let parent = models::custom(&config, &project, true).unwrap();
    assert!(
        f.db.update_config(
            config.generation,
            ConfigChange::IncludeEnvironment(Box::new(parent))
        )
        .is_err()
    );
}

#[test]
fn frameworks_datasets_custom_and_lm_studio_preserve_distinct_classifications() {
    let mut f = Fixture::new();
    for file in [
        ".cache/torch/hub/checkpoints/weights.pth",
        ".cache/torch/hub/repo/hubconf.py",
        ".keras/models/demo.weights.h5",
        ".keras/datasets/part.zip",
        ".cache/huggingface/datasets/demo.arrow",
        ".lmstudio/models/org/name/demo.gguf",
        "manual/unknown.xyz",
        "manual/weights.onnx",
    ] {
        f.file(file, b"fixture");
    }
    for tool in [
        "Torch Hub",
        "Keras models",
        "Keras datasets",
        "Hugging Face datasets",
        "LM Studio",
    ] {
        f.include(tool);
    }
    let custom = models::custom(&f.db.config().unwrap(), &f.dir("manual"), false).unwrap();
    f.select(custom);
    let report = f.scan();
    let items = report
        .summary
        .environments
        .iter()
        .flat_map(|entry| &entry.models.as_ref().unwrap().items)
        .collect::<Vec<_>>();
    for category in [
        "Dataset cache",
        "Downloaded model",
        "Framework cache",
        "Unknown storage",
        "Custom checkpoint",
    ] {
        assert!(items.iter().any(|entry| entry.category == category));
    }
    assert!(items.iter().any(|entry| entry.format == "GGUF"));
    assert!(items.iter().any(|entry| entry.format == "Keras / HDF5"));
    assert!(items.iter().any(|entry| entry.format == "Unknown"));
    assert!(report.summary.projects.is_empty());
    assert!(report.summary.candidates.is_empty());
}

#[test]
fn protection_permission_changes_and_cancellation_fail_closed() {
    let mut f = Fixture::new();
    let folder = f.dir(".lmstudio/models");
    let locked = f.dir(".lmstudio/models/private");
    f.file(".lmstudio/models/private/file.gguf", "secret");
    let mut config = f.include("LM Studio");
    let control = Control::default();
    assert!(
        scan(&config, &control, |_| {
            let _ = control.cancel();
        })
        .is_err()
    );
    assert!(f.db.history().unwrap().is_empty());
    config.protected.push(locked.display().to_string());
    assert!(scan(&config, &Control::default(), |_| {}).is_err());
    config.protected.clear();
    config.settings.exclusions.push("private".into());
    let partial = scan(&config, &Control::default(), |_| {}).unwrap();
    assert!(library(&partial).partial);
    assert!(library(&partial).items.is_empty());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let report = f.scan();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(library(&report).partial);
    assert_eq!(report.summary.environments[0].risk, Risk::Protected);
    fs::rename(&folder, f.home.path().join("previous")).unwrap();
    f.dir(".lmstudio/models");
    assert!(scan(&config, &Control::default(), |_| {}).is_err());
}

#[test]
fn lightweight_inventory_scales_without_indexing_each_weight_in_the_explorer() {
    let mut f = Fixture::new();
    let folder = f.dir(".lmstudio/models");
    for n in 0..2000 {
        fs::write(folder.join(format!("{n}.gguf")), "data").unwrap();
    }
    f.include("LM Studio");
    let report = f.scan();
    assert_eq!(report.nodes.len(), 1);
    assert_eq!(library(&report).items.len(), 2000);
    assert_eq!(library(&report).exclusive.apparent, 8000);
}
