use devclean::{
    model::*,
    policy::Policy,
    scanner::{self, Control},
};
use std::{fs, os::unix::fs::symlink, path::Path};
use tempfile::tempdir;

fn config(root: &Path) -> Config {
    Config::for_root(root).unwrap()
}
fn scan(config: &Config) -> Summary {
    scanner::scan(config, &Control::default(), |_| {})
        .unwrap()
        .summary
}
fn write(root: &Path, name: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "fixture").unwrap();
}
#[test]
fn link_evidence_is_distinct_from_protection_and_shared_bytes_are_excluded() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for file in [
        "package.json",
        "pnpm-lock.yaml",
        "node_modules/.pnpm/pkg@1/node_modules/pkg/package.json",
        "node_modules/.bin/tool",
        "node_modules/.pnpm/pkg@1/node_modules/pkg/lib.js",
        "pyproject.toml",
        ".venv/pyvenv.cfg",
        ".venv/bin/activate",
        ".venv/lib/python/site-packages/pkg.py",
    ] {
        write(root, file)
    }
    symlink(
        ".pnpm/pkg@1/node_modules/pkg",
        root.join("node_modules/pkg"),
    )
    .unwrap();
    symlink("../pkg/lib.js", root.join("node_modules/.bin/pkg")).unwrap();
    symlink("../../external", root.join(".venv/bin/python")).unwrap();
    let file = root.join("node_modules/.pnpm/pkg@1/node_modules/pkg/lib.js");
    fs::hard_link(&file, root.join("store")).unwrap();
    let report = scan(&config(root));
    assert_eq!(report.projects.len(), 1);
    let pnpm = report
        .candidates
        .iter()
        .find(|c| c.rule == "node.dependencies")
        .unwrap();
    assert_eq!(pnpm.risk, Risk::Review);
    assert_eq!(pnpm.confidence, "High");
    assert_eq!(pnpm.evidence.symlinks, 2);
    assert_eq!(pnpm.evidence.hard_links, 1);
    assert!(!pnpm.evidence.sensitive);
    assert_eq!(pnpm.estimate, pnpm.size.minus(pnpm.evidence.shared));
    assert_eq!(report.duplicates, 1);
    let venv = report
        .candidates
        .iter()
        .find(|c| c.rule == "python.venv")
        .unwrap();
    assert_eq!(venv.evidence.symlinks, 1);
    assert_eq!(venv.confidence, "High");
    assert_eq!(venv.risk, Risk::High);
    assert_eq!(venv.estimate, Size::default());
    assert_eq!(report.reclaimable, pnpm.estimate);
    assert_eq!(report.artifacts.high, venv.size);
    assert_eq!(report.artifacts.review, pnpm.size);
}
#[test]
fn npm_links_and_credentials_are_independent() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for file in [
        "package.json",
        "package-lock.json",
        "node_modules/pkg/package.json",
        "node_modules/pkg/cli.js",
    ] {
        write(root, file)
    }
    fs::create_dir(root.join("node_modules/.bin")).unwrap();
    symlink("../pkg/cli.js", root.join("node_modules/.bin/cli")).unwrap();
    let cfg = config(root);
    let s = scan(&cfg);
    assert_eq!(s.candidates[0].risk, Risk::Review);
    assert_eq!(s.candidates[0].restore, "npm ci");
    symlink("../pkg/cli.js", root.join("node_modules/.env")).unwrap();
    let s = scan(&cfg);
    assert_eq!(s.candidates[0].risk, Risk::Protected);
    assert!(s.candidates[0].evidence.sensitive);
    assert_eq!(s.candidates[0].evidence.symlinks, 2);
    assert_eq!(s.reclaimable, Size::default());
}
#[test]
fn policy_covers_ancestors_descendants_exclusions_and_component_boundaries() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("project");
    write(&root, "Cargo.toml");
    write(&root, "target/debug/name");
    let mut cfg = config(&root);
    let mut report = scan(&cfg);
    assert_eq!(report.candidates[0].risk, Risk::Low);
    cfg.protected.push(tmp.path().display().to_string());
    assert_eq!(scan(&cfg).candidates[0].risk, Risk::Protected);
    assert!(scan(&cfg).projects[0].protected);
    cfg.protected = vec![root.join("target/debug").display().to_string()];
    assert_eq!(scan(&cfg).candidates[0].risk, Risk::Protected);
    Policy::new(&cfg).unwrap().apply(&mut report);
    assert_eq!(report.candidates[0].risk, Risk::Protected);
    cfg.protected = vec![root.join("target-other").display().to_string()];
    Policy::new(&cfg).unwrap().apply(&mut report);
    assert_eq!(report.candidates[0].risk, Risk::Low);
    cfg.excluded
        .push(root.join("target/debug/name").display().to_string());
    let s = scan(&cfg);
    assert!(s.candidates[0].evidence.excluded);
    assert!(s.candidates[0].evidence.incomplete);
    assert_eq!(s.candidates[0].risk, Risk::Protected);
    cfg.excluded.clear();
    cfg.settings.exclusions.push("**/name".into());
    Policy::new(&cfg).unwrap().apply(&mut report);
    assert_eq!(report.candidates[0].risk, Risk::Protected);
    cfg.excluded.push(tmp.path().display().to_string());
    assert!(scanner::scan(&cfg, &Control::default(), |_| {}).is_err());
    for path in [
        "/etc",
        "/usr/lib",
        "/var/lib",
        "/home/user/.ssh/private",
        "/tmp/.git/objects",
        "/tmp/x\0y",
    ] {
        assert!(scanner::validate_root(path).is_err())
    }
}
#[test]
fn mixed_project_owns_each_artifact_once() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for path in [
        "Cargo.toml",
        "package.json",
        "pyproject.toml",
        "pom.xml",
        "build.gradle",
        "target/debug/f",
        "target/classes/f",
        "node_modules/lib/package.json",
        "build/libs/x",
        "dist/f",
        "src/__pycache__/a.pyc",
        "child/package.json",
        "child/node_modules/pkg/package.json",
    ] {
        write(root, path)
    }
    let report = scan(&config(root));
    assert_eq!(report.projects.len(), 2);
    assert_eq!(
        report.projects[0].ecosystems,
        ["Rust", "Maven", "Gradle", "Python", "Node.js"]
    );
    assert_eq!(report.candidates.len(), 6);
    assert_eq!(
        report
            .candidates
            .iter()
            .filter(|c| c.category == Category::Build)
            .count(),
        3
    );
    assert_eq!(
        report
            .candidates
            .iter()
            .find(|c| c.rule == "gradle.build")
            .unwrap()
            .ecosystem,
        "Gradle"
    );
    assert_eq!(
        report
            .candidates
            .iter()
            .find(|c| c.rule == "project.output")
            .unwrap()
            .confidence,
        "Low"
    );
    assert_eq!(
        report.projects.iter().map(|p| p.own.allocated).sum::<u64>(),
        report.size.allocated
    );
    assert_eq!(
        report
            .projects
            .iter()
            .map(|p| p.artifacts.detected.allocated)
            .sum::<u64>(),
        report.artifacts.detected.allocated
    );
    assert_eq!(
        report
            .candidates
            .iter()
            .map(|c| c.estimate.allocated)
            .sum::<u64>(),
        report.reclaimable.allocated
    );
    assert_eq!(
        report
            .candidates
            .iter()
            .filter(|c| c.project == report.projects[1].id)
            .count(),
        1
    );
}
#[test]
fn identity_checks_reject_changed_paths_and_unapproved_roots() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    write(root, "Cargo.toml");
    write(root, "target/debug/name");
    let cfg = config(root);
    let s = scan(&cfg);
    let binding = s.candidates[0].identity.as_ref().unwrap();
    assert_eq!(binding.relative, "target");
    assert!(binding.verify(&cfg.roots).is_ok());
    assert!(binding.verify(&[]).is_err());
    let mut changed = binding.clone();
    changed.relative = "../target".into();
    assert!(changed.verify(&cfg.roots).is_err());
    changed = binding.clone();
    changed.object.device += 1;
    assert!(changed.verify(&cfg.roots).is_err());
    write(root, "target/output");
    assert!(binding.verify(&cfg.roots).is_err());
    let fresh = scan(&cfg);
    fs::rename(root.join("target"), root.join("old")).unwrap();
    symlink("old", root.join("target")).unwrap();
    assert!(
        fresh.candidates[0]
            .identity
            .as_ref()
            .unwrap()
            .verify(&cfg.roots)
            .is_err()
    );
}

#[test]
fn session_commands_require_current_session_and_valid_transition() {
    use devclean::session::{Phase, Sessions};
    let tmp = tempdir().unwrap();
    let cfg = config(tmp.path());
    let mut sessions = Sessions::default();
    let worker = sessions.start().unwrap();
    let first = worker.status().session;
    assert!(sessions.start().is_err());
    assert_eq!(
        sessions.get(&first).unwrap().pause(true).unwrap().phase,
        Phase::Paused
    );
    assert!(worker.pause(true).is_err());
    assert_eq!(worker.pause(false).unwrap().phase, Phase::Running);
    let sequence = worker.status().sequence;
    let result = scanner::scan(&cfg, &worker, |p| {
        let update = worker.progress(p).unwrap();
        assert_eq!(update.session, first);
        assert!(update.sequence > sequence);
    })
    .unwrap();
    assert!(result.nodes[0].directory);
    assert_eq!(worker.status().phase, Phase::Saving);
    assert!(worker.cancel().is_err());
    assert!(worker.pause(true).is_err());
    assert_eq!(worker.complete(Ok(5)).phase, Phase::Completed);
    assert_eq!(worker.status().snapshot, Some(5));
    assert!(worker.progress(Default::default()).is_none());
    let second = sessions.start().unwrap();
    assert_ne!(second.status().session, first);
    assert!(sessions.get(&first).is_err());
    assert_eq!(second.cancel().unwrap().phase, Phase::Cancelling);
    assert!(second.cancel().is_err());
    assert!(scanner::scan(&cfg, &second, |_| {}).is_err());
    assert_eq!(
        second.complete(Err("cancelled".into())).phase,
        Phase::Cancelled
    );
    let third = sessions.start().unwrap();
    assert_eq!(
        third.complete(Err("disk error".into())).phase,
        Phase::Failed
    );
    assert!(!sessions.active());
}
#[test]
fn paginated_tree_and_retention_are_consistent() {
    use devclean::storage::{ConfigChange, PAGE_SIZE, PageRequest, Sort, Store};
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("workspace");
    for i in 0..451 {
        write(&root, &format!("dir-{i:03}/file"))
    }
    let mut cfg = config(&root);
    let path = tmp.path().join("test.db");
    let mut store = Store::open(&path).unwrap();
    store
        .update_config(0, ConfigChange::Approve(cfg.roots.clone()))
        .unwrap();
    let scan = || scanner::scan(&cfg, &Control::default(), |_| {}).unwrap();
    let id = store.save_scan(scan()).unwrap().id;
    let mut query = PageRequest {
        sort: Sort::Name,
        ..Default::default()
    };
    let mut names = Vec::new();
    loop {
        let page = store.children(id, Some(0), &query).unwrap();
        assert!(page.items.len() <= PAGE_SIZE);
        assert_eq!(page.count, 451);
        names.extend(page.items.iter().map(|n| n.name.clone()));
        if let Some(next) = page.next {
            query.offset = next
        } else {
            break;
        }
    }
    assert_eq!(
        names,
        (0..451).map(|i| format!("dir-{i:03}")).collect::<Vec<_>>()
    );
    let filtered = store
        .children(
            id,
            Some(0),
            &PageRequest {
                query: "dir-450".into(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(filtered.count, 1);
    assert_eq!(filtered.items[0].name, "dir-450");
    assert_eq!(store.search(id, "dir-").unwrap().len(), 80);
    let latest = store.save_scan(scan()).unwrap().id;
    cfg.settings.retention = 1;
    store
        .update_config(
            1,
            ConfigChange::ScanSettings {
                depth: 64,
                concurrency: 4,
                retention: 1,
                exclusions: vec![],
            },
        )
        .unwrap();
    assert!(store.children(id, Some(0), &query).is_err());
    assert!(store.summary(Some(id)).unwrap().is_none());
    assert_eq!(store.history().unwrap()[0].id, latest);
    assert_eq!(store.summary(None).unwrap().unwrap().id, latest);
}
#[test]
fn old_history_preserves_data_but_requires_rescan_for_estimates() {
    use devclean::storage::Store;
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("project");
    write(&root, "package.json");
    write(&root, "node_modules/lib/package.json");
    let cfg = config(&root);
    let result = scanner::scan(&cfg, &Control::default(), |_| {}).unwrap();
    let path = tmp.path().join("old.db");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    let mut data = serde_json::to_value(&result.summary).unwrap();
    data["id"] = 1.into();
    let item = data["candidates"][0].as_object_mut().unwrap();
    for field in ["identity", "evidence", "baseRisk", "estimate", "protection"] {
        item.remove(field);
    }
    data["projects"][0]
        .as_object_mut()
        .unwrap()
        .remove("ecosystems");
    old.execute("INSERT INTO scans VALUES (1,0,?)", [data.to_string()])
        .unwrap();
    old.execute(
        "INSERT INTO config VALUES (1,?)",
        [serde_json::to_string(&cfg).unwrap()],
    )
    .unwrap();
    for n in result.nodes {
        old.execute(
            "INSERT INTO nodes VALUES (1,?,?,?)",
            rusqlite::params![
                n.id as i64,
                n.parent.map(|p| p as i64),
                serde_json::to_string(&n).unwrap()
            ],
        )
        .unwrap();
    }
    drop(old);
    let store = Store::open(&path).unwrap();
    let s = store.summary(Some(1)).unwrap().unwrap();
    assert_eq!(s.projects[0].ecosystems, ["Node.js"]);
    assert_eq!(s.candidates[0].risk, Risk::Protected);
    assert_eq!(s.reclaimable, Size::default());
    assert_eq!(
        store
            .children(1, Some(0), &Default::default())
            .unwrap()
            .items
            .len(),
        1
    );
    assert_eq!(store.history().unwrap().len(), 1);
    assert_eq!(store.search(1, "node_modules").unwrap().len(), 1);
}

#[test]
fn nested_project_with_output_name_and_partial_artifacts() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for path in [
        "package.json",
        "build/Cargo.toml",
        "build/target/debug/obj",
        "node_modules/pkg/.git/config",
        "dist/nested/file",
    ] {
        write(root, path)
    }
    let mut cfg = config(root);
    cfg.settings.depth = 1;
    let partial = scan(&cfg);
    assert_eq!(partial.projects.len(), 2);
    assert!(
        partial
            .candidates
            .iter()
            .all(|c| c.risk == Risk::Protected && c.evidence.incomplete)
    );
    cfg.settings.depth = 64;
    let report = scan(&cfg);
    assert_eq!(report.projects.len(), 2);
    assert_eq!(report.candidates.len(), 3);
    assert!(
        report
            .candidates
            .iter()
            .all(|c| !c.path.ends_with("/build"))
    );
    assert_eq!(
        report
            .candidates
            .iter()
            .find(|c| c.rule == "cargo.target")
            .unwrap()
            .project,
        report.projects[1].id
    );
    let dep = report
        .candidates
        .iter()
        .find(|c| c.rule == "node.dependencies")
        .unwrap();
    assert!(dep.evidence.sensitive);
    assert_eq!(dep.risk, Risk::Protected);
    let policy = Policy::new(&cfg).unwrap();
    assert!(!policy.approved_folder(&root.join("node_modules/pkg/.git")));
    assert!(!policy.approved_folder(&root.join("../other")));
}
#[test]
fn root_replacement_marks_artifact_incomplete_instead_of_reusing_display_path() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("work");
    write(&root, "Cargo.toml");
    write(&root, "target/debug/main");
    let cfg = config(&root);
    let result = scanner::scan(&cfg, &Control::default(), |p| {
        if p.directories == 0 {
            fs::rename(&root, tmp.path().join("moved")).unwrap();
            write(&root, "package.json");
        }
    })
    .unwrap();
    let item = &result.summary.candidates[0];
    assert_eq!(item.risk, Risk::Protected);
    assert!(item.evidence.incomplete);
    assert!(item.identity.as_ref().unwrap().verify(&cfg.roots).is_err());
    assert_eq!(result.summary.reclaimable, Size::default());
}
