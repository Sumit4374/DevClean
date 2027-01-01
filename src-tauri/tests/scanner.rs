use devclean::{
    model::*,
    scanner::{self, Control},
    storage::{ConfigChange, Store},
};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::Path,
    sync::Arc,
    time::Duration,
};
use tempfile::tempdir;

fn config(root: &Path) -> Config {
    Config::for_root(root).unwrap()
}
fn scan(cfg: &Config) -> Report {
    scanner::scan(cfg, &Control::default(), |_| {}).unwrap()
}
#[test]
fn empty_and_sparse_storage_matches_metadata() {
    let root = tempdir().unwrap();
    let cfg = config(root.path());
    assert_eq!(scan(&cfg).summary.files, 0);
    let inside = root.path().join(".hidden/東京");
    fs::create_dir_all(&inside).unwrap();
    let file = inside.join("payload");
    fs::File::create(&file)
        .unwrap()
        .set_len(128 * 1024 * 1024)
        .unwrap();
    fs::hard_link(&file, root.path().join("alias")).unwrap();
    symlink(root.path(), inside.join("loop")).unwrap();
    let result = scan(&cfg);
    let stats = [root.path(), &root.path().join(".hidden"), &inside, &file]
        .map(|p| fs::metadata(p).unwrap());
    assert_eq!(
        result.summary.size.allocated,
        stats.iter().map(|m| m.blocks() * 512).sum::<u64>()
    );
    assert_eq!(
        result.summary.size.apparent,
        stats.iter().map(|m| m.len()).sum::<u64>()
    );
    assert_eq!(result.summary.links, 1);
    assert_eq!(result.summary.duplicates, 1);
    assert_eq!(result.nodes.iter().filter(|n| !n.directory).count(), 1);
    assert_eq!(
        result
            .nodes
            .iter()
            .find(|n| n.name == "東京")
            .unwrap()
            .parent,
        Some(1)
    );
}
#[test]
fn marker_context_and_nested_projects() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    for (project, manifest, artifact, marker) in [
        ("web", "package.json", "node_modules", "sub/package.json"),
        ("nested", "Cargo.toml", "target", "debug/data"),
        ("py", "requirements.txt", ".venv", "pyvenv.cfg"),
        ("jvm", "pom.xml", "target", "classes/item"),
        ("gradle", "build.gradle.kts", "build", "libs/jar"),
    ] {
        let base = root.join(project);
        let path = base.join(artifact).join(marker);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"fixture").unwrap();
        fs::write(base.join(manifest), b"").unwrap();
    }
    fs::write(root.join("package.json"), b"{}").unwrap();
    fs::create_dir_all(root.join("misc/node_modules")).unwrap();
    fs::create_dir_all(root.join("misc/build")).unwrap();
    fs::create_dir_all(root.join("nested/other/target")).unwrap();
    fs::create_dir_all(root.join("nested/.git")).unwrap();
    let mut cfg = config(root);
    cfg.protected
        .push(root.join("nested").to_str().unwrap().into());
    let result = scan(&cfg).summary;
    assert_eq!(result.projects.len(), 6);
    assert_eq!(result.candidates.len(), 5);
    assert_eq!(
        result.projects.iter().map(|p| p.own.allocated).sum::<u64>(),
        result.size.allocated
    );
    assert_eq!(
        result
            .candidates
            .iter()
            .filter(|c| c.risk == Risk::Protected)
            .count(),
        1
    );
    assert_eq!(
        result.reclaimable.allocated,
        result
            .candidates
            .iter()
            .filter(|c| matches!(c.risk, Risk::Low | Risk::Review))
            .map(|c| c.estimate.allocated)
            .sum::<u64>()
    );
    assert!(result.projects.iter().any(|p| p.git));
    cfg.excluded.push(root.join("web").to_str().unwrap().into());
    assert_eq!(scan(&cfg).summary.projects.len(), 5);
}
#[test]
fn names_alone_are_insufficient_and_sensitive_data_is_protected() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    fs::create_dir_all(root.join("build")).unwrap();
    fs::write(root.join("node_modules/.env.local"), b"secret").unwrap();
    assert!(scan(&config(root)).summary.candidates.is_empty());
    fs::write(root.join("package.json"), b"").unwrap();
    let result = scan(&config(root)).summary;
    assert_eq!(
        result
            .candidates
            .iter()
            .find(|c| c.category == Category::Dependencies)
            .unwrap()
            .risk,
        Risk::Protected
    );
    assert_eq!(
        result
            .candidates
            .iter()
            .find(|c| c.category == Category::Build)
            .unwrap()
            .risk,
        Risk::High
    );
}
#[test]
fn depth_globs_and_large_tree() {
    let temp = tempdir().unwrap();
    let path = temp.path();
    for i in 0..1000 {
        fs::create_dir_all(path.join(format!("dir{i}/child/leaf"))).unwrap();
    }
    let mut cfg = config(path);
    cfg.settings.depth = 2;
    cfg.settings.exclusions.push("dir0".into());
    let result = scan(&cfg).summary;
    assert_eq!(result.directories, 1999);
    assert_eq!(result.limited, 999);
    assert_eq!(result.skipped, 1);
}
#[test]
fn invalid_scope_and_rules() {
    for path in [
        "/",
        "/tmp/../home",
        "/tmp/./foo",
        "/proc/self",
        "relative",
        "/tmp//a",
        "/dev/null",
    ] {
        assert!(scanner::validate_root(path).is_err())
    }
    let tmp = tempdir().unwrap();
    let mut cfg = config(tmp.path());
    cfg.roots.push(format!("{}/nested", tmp.path().display()));
    assert!(scanner::scan(&cfg, &Control::default(), |_| {}).is_err());
    for pattern in ["../secret", "[", "/root", ""] {
        let settings = Settings {
            exclusions: vec![pattern.into()],
            ..Default::default()
        };
        assert!(scanner::validate_settings(&settings).is_err())
    }
    let link = tmp.path().join("alias");
    symlink(tmp.path(), &link).unwrap();
    assert!(Config::for_root(&link).is_err());
}
#[test]
fn permission_denied_is_partial() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("restricted");
    fs::create_dir(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let report = scan(&config(tmp.path()));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    if fs::metadata(tmp.path()).unwrap().uid() == 0 {
        return;
    }
    assert_eq!(report.summary.skipped, 1);
    assert!(report.nodes[0].partial);
}
#[test]
fn pause_and_cancel_while_paused() {
    let tmp = tempdir().unwrap();
    let cfg = config(tmp.path());
    let control = Arc::new(Control::default());
    control.pause(true).unwrap();
    let worker = control.clone();
    let handle = std::thread::spawn(move || scanner::scan(&cfg, &worker, |_| {}));
    std::thread::sleep(Duration::from_millis(20));
    assert!(!handle.is_finished());
    control.cancel().unwrap();
    assert_eq!(handle.join().unwrap().err().unwrap(), "Scan cancelled");
}
#[test]
fn changed_root_stays_anchored_and_cancellation_is_cooperative() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("project");
    let moved = tmp.path().join("original");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Cargo.toml"), "").unwrap();
    let cfg = config(&root);
    let report = scanner::scan(&cfg, &Control::default(), |progress| {
        if progress.directories == 0 {
            fs::rename(&root, &moved).unwrap();
            fs::create_dir(&root).unwrap();
            fs::write(root.join("package.json"), "").unwrap();
        }
    })
    .unwrap();
    assert_eq!(report.summary.projects[0].ecosystem, "Rust");
    assert!(report.nodes[0].partial);
    assert!(
        scanner::scan(&cfg, &Control::default(), |_| {})
            .err()
            .unwrap()
            .contains("approval required")
    );
    let cfg = config(&root);
    let control = Control::default();
    let cancelled = scanner::scan(&cfg, &control, |_| {
        control.cancel().unwrap();
    });
    assert_eq!(cancelled.err().unwrap(), "Scan cancelled");
}
#[test]
fn migration_restart_and_retention() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("devclean.sqlite");
    let input = tmp.path().join("input");
    fs::create_dir_all(input.join("project")).unwrap();
    let mut cfg = config(&input);
    cfg.settings.retention = 1;
    let mut db = Store::open(&path).unwrap();
    db.update_config(0, ConfigChange::Approve(cfg.roots.clone()))
        .unwrap();
    db.update_config(
        1,
        ConfigChange::ScanSettings {
            depth: 64,
            concurrency: 4,
            retention: 1,
            exclusions: vec![],
        },
    )
    .unwrap();
    let previous = db.save_scan(scan(&cfg)).unwrap();
    fs::write(input.join("project/Cargo.toml"), b"").unwrap();
    let current = db.save_scan(scan(&cfg)).unwrap();
    drop(db);
    let db = Store::open(&path).unwrap();
    assert_eq!(db.config().unwrap().roots, cfg.roots);
    assert!(db.summary(Some(previous.id)).unwrap().is_none());
    assert_eq!(db.summary(None).unwrap().unwrap().projects.len(), 1);
    assert_eq!(
        db.children(current.id, Some(0), &Default::default())
            .unwrap()
            .items
            .len(),
        1
    );
    assert_eq!(db.ancestors(current.id, 1).unwrap().len(), 2);
    assert_eq!(db.search(current.id, "PROJECT").unwrap().len(), 1);
    assert_eq!(db.history().unwrap().len(), 1);
    assert!(db.node(previous.id, 0).is_err());
}
#[test]
fn older_config_defaults() {
    let config: Config = serde_json::from_str(r#"{"roots":["/tmp/example"]}"#).unwrap();
    assert_eq!(config.settings.depth, 64);
    assert!(config.protected.is_empty());
}
