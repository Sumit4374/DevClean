use devclean::{
    cleanup::{
        CleanupPlanStatus as Status, PlanRequest, PlanView, Planner, ValidationFailure as Failure,
        ValidationResult,
    },
    model::{Config, Report, Size, Theme},
    scanner::{self, Control},
    storage::{ConfigChange, PolicyKind, Store},
};
use std::{fs, os::unix::fs::symlink, path::PathBuf, sync::Mutex};
use tempfile::{TempDir, tempdir};

struct Fixture {
    tmp: TempDir,
    root: PathBuf,
    target: PathBuf,
    config: Config,
    db: Mutex<Store>,
    planner: Planner,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("workspace");
        let project = root.join("project");
        let target = project.join("target");
        for name in [
            "Cargo.toml",
            "target/debug/a",
            "package.json",
            "package-lock.json",
            "node_modules/pkg/index.js",
            "pyproject.toml",
            ".venv/pyvenv.cfg",
            "dist/page",
        ] {
            let file = project.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "original").unwrap();
        }
        let mut db = Store::open(&tmp.path().join("db")).unwrap();
        let config = db
            .update_config(0, ConfigChange::Approve(vec![root.display().to_string()]))
            .unwrap();
        Self {
            tmp,
            root,
            target,
            config,
            db: Mutex::new(db),
            planner: Planner::default(),
        }
    }
    fn change(&self, change: ConfigChange) -> Config {
        let mut db = self.db.lock().unwrap();
        let generation = db.config().unwrap().generation;
        db.update_config(generation, change).unwrap()
    }
    fn report(&self) -> Report {
        scanner::scan(&self.config, &Control::default(), |_| {}).unwrap()
    }
    fn save(&self, report: Report) -> i64 {
        self.db.lock().unwrap().save_scan(report).unwrap().id
    }
    fn scan(&self) -> i64 {
        self.save(self.report())
    }
    fn id(&self, scan: i64, rule: &str) -> usize {
        self.db
            .lock()
            .unwrap()
            .summary(Some(scan))
            .unwrap()
            .unwrap()
            .candidates
            .iter()
            .find(|c| c.rule == rule)
            .unwrap()
            .id
    }
    fn plan(&self, scan_id: i64, ids: &[usize]) -> PlanView {
        self.planner
            .create(
                &self.db,
                PlanRequest {
                    scan_id,
                    candidate_ids: ids.to_vec(),
                },
                |_| {},
            )
            .unwrap()
    }
    fn status(&self, view: &PlanView) -> Status {
        self.planner.get(&self.db, &view.plan.id).unwrap().status
    }
}
fn rejected(view: &PlanView, index: usize, expected: Failure) {
    let item = &view.plan.items[index];
    let ValidationResult::Rejected { failure, reason } = &item.result else {
        panic!("Unexpected validation")
    };
    assert_eq!(*failure, expected);
    assert!(!reason.is_empty());
    assert_eq!(item.estimate.recoverable, Size::default());
}

#[test]
fn location_requires_a_current_verified_item_and_rechecks_the_subtree() {
    let f = Fixture::new();
    let scan = f.scan();
    let target = f.id(scan, "cargo.target");
    let other = f.id(scan, "python.venv");
    let view = f.plan(scan, &[target, other]);
    let open = |id| f.planner.location(&f.db, &view.plan.id, id);
    assert_eq!(open(target).unwrap(), f.target.to_str().unwrap());
    assert!(open(other).is_err());
    assert!(open(usize::MAX).is_err());
    fs::write(f.target.join("debug/a"), "changed").unwrap();
    assert!(open(target).is_err());
    assert_eq!(f.status(&view), Status::Invalidated);
    assert!(open(target).is_err());
    let fresh = f.plan(f.scan(), &[target]);
    f.planner.cancel(&f.db, &fresh.plan.id).unwrap();
    assert!(f.planner.location(&f.db, &fresh.plan.id, target).is_err());
}

#[test]
fn verification_tracks_missing_changed_and_recreated_directories_across_scans() {
    let f = Fixture::new();
    let before = f.scan();
    let id = f.id(before, "cargo.target");
    let compare = |current| {
        f.db.lock()
            .unwrap()
            .compare_cleanup(
                PlanRequest {
                    scan_id: before,
                    candidate_ids: vec![id, id],
                },
                current,
            )
            .unwrap()
    };
    let same = compare(f.scan());
    assert_eq!(same.items.len(), 1);
    assert_eq!(same.items[0].status, "unchanged");
    assert_eq!(same.reduction, Some(Size::default()));
    assert_eq!(same.volumes.len(), 1);
    fs::write(f.target.join("debug/a"), "changed").unwrap();
    assert_eq!(compare(f.scan()).items[0].status, "changed");
    // Simulate removal externally by relocating the fixture outside the scan root.
    fs::rename(&f.target, f.tmp.path().join("held")).unwrap();
    let missing = f.scan();
    let result = compare(missing);
    assert_eq!(result.items[0].status, "missing");
    assert_eq!(result.current, Some(Size::default()));
    assert_eq!(result.reduction, Some(result.previous));
    fs::create_dir_all(f.target.join("debug")).unwrap();
    fs::write(f.target.join("debug/a"), "original").unwrap();
    assert_eq!(compare(f.scan()).items[0].status, "changed");
    assert_eq!(compare(missing).items[0].status, "missing");
    fs::rename(f.target.join("debug"), f.target.join("custom")).unwrap();
    let unclassified = compare(f.scan());
    assert_eq!(unclassified.items[0].status, "changed");
    assert!(unclassified.current.unwrap().allocated > 0);
}

#[test]
fn verification_withholds_totals_on_partial_or_shared_observations() {
    let f = Fixture::new();
    let before = f.scan();
    let id = f.id(before, "cargo.target");
    let compare = |current| {
        f.db.lock()
            .unwrap()
            .compare_cleanup(
                PlanRequest {
                    scan_id: before,
                    candidate_ids: vec![id],
                },
                current,
            )
            .unwrap()
    };
    fs::hard_link(f.target.join("debug/a"), f.root.join("shared")).unwrap();
    let shared = compare(f.scan());
    assert_eq!(shared.items[0].status, "uncertain");
    assert!(shared.current.is_none() && shared.reduction.is_none());
    fs::rename(&f.target, f.tmp.path().join("held")).unwrap();
    let mut partial = f.report();
    partial.summary.skipped += 1;
    let result = compare(f.save(partial));
    assert_eq!(result.items[0].status, "uncertain");
    assert!(result.reduction.is_none());
    symlink("shared", &f.target).unwrap();
    assert_eq!(compare(f.scan()).items[0].status, "uncertain");
}

#[test]
fn comparison_rejects_bad_ids_pruned_scans_and_changed_scope() {
    let f = Fixture::new();
    let before = f.scan();
    let id = f.id(before, "cargo.target");
    let newer = f.scan();
    let compare = |candidate, current| {
        f.db.lock().unwrap().compare_cleanup(
            PlanRequest {
                scan_id: before,
                candidate_ids: vec![candidate],
            },
            current,
        )
    };
    assert!(compare(id, before).is_err());
    assert!(compare(usize::MAX, newer).is_err());
    assert!(compare(f.id(before, "python.venv"), newer).is_err());
    f.change(ConfigChange::Theme(Theme::Light));
    assert!(compare(id, newer).is_ok());
    f.change(ConfigChange::SetPolicy {
        policy: PolicyKind::Protected,
        path: f.target.display().to_string(),
    });
    assert!(compare(id, newer).is_err());
    f.change(ConfigChange::ScanSettings {
        depth: 64,
        concurrency: 2,
        retention: 1,
        exclusions: vec![],
    });
    assert!(compare(id, newer).unwrap_err().contains("pruned"));
}

#[test]
fn mixed_results_deduplicate_and_count_only_verified_storage() {
    let f = Fixture::new();
    let scan = f.scan();
    let cargo = f.id(scan, "cargo.target");
    let npm = f.id(scan, "node.dependencies");
    let py = f.id(scan, "python.venv");
    let dist = f.id(scan, "project.output");
    let view = f.plan(scan, &[cargo, cargo, 99999, py, dist, npm]);
    assert_eq!(view.status, Status::Ready);
    assert_eq!(view.plan.candidate_ids, [cargo, 99999, py, dist, npm]);
    assert_eq!(view.plan.approved_roots.len(), 1);
    assert_eq!(view.plan.expires_at - view.plan.created_at, 300);
    rejected(&view, 1, Failure::UnknownCandidate);
    rejected(&view, 2, Failure::HighRisk);
    rejected(&view, 3, Failure::WeakConfidence);
    let mut size = Size::default();
    for i in [0, 4] {
        let ValidationResult::Validated { evidence } = &view.plan.items[i].result else {
            panic!("Expected valid artifact")
        };
        assert_eq!(evidence.files, 1);
        assert_eq!(evidence.directories, 2);
        size += evidence.size;
    }
    assert_eq!(view.plan.estimate.recoverable, size);
    assert_eq!(view.plan.items[4].restore.as_deref(), Some("npm ci"));
    assert_eq!(fs::read(f.target.join("debug/a")).unwrap(), b"original");
    assert_eq!(
        f.planner.cancel(&f.db, &view.plan.id).unwrap(),
        Status::Cancelled
    );
    let stored = f.planner.get(&f.db, &view.plan.id).unwrap();
    assert_eq!(stored.status, Status::Cancelled);
    assert_eq!(
        serde_json::to_value(view.plan).unwrap(),
        serde_json::to_value(stored.plan).unwrap()
    );
}

#[test]
fn in_place_edit_invalidates_prior_plan_even_with_matching_directory_and_size() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let old = f.plan(scan, &[id]);
    let ValidationResult::Validated { evidence } = &old.plan.items[0].result else {
        panic!()
    };
    fs::write(f.target.join("debug/a"), "modified").unwrap();
    evidence.identity.verify(&f.config.roots).unwrap();
    let new = f.plan(scan, &[id]);
    rejected(&new, 0, Failure::DescendantChanged);
    assert_ne!(old.plan.id, new.plan.id);
    assert_eq!(f.status(&old), Status::Invalidated);
}

#[test]
fn renamed_and_replaced_paths_and_roots_fail_closed() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    fs::rename(&f.target, f.target.with_extension("old")).unwrap();
    rejected(&f.plan(scan, &[id]), 0, Failure::PathChanged);
    fs::create_dir(&f.target).unwrap();
    rejected(&f.plan(scan, &[id]), 0, Failure::PathChanged);
    let sibling = f.plan(scan, &[f.id(scan, "node.dependencies")]);
    assert_eq!(sibling.status, Status::Ready);
    fs::rename(&f.root, f.tmp.path().join("old")).unwrap();
    fs::create_dir(&f.root).unwrap();
    rejected(&f.plan(scan, &[id]), 0, Failure::RootChanged);
    assert_eq!(f.status(&sibling), Status::Invalidated);
}

#[test]
fn current_policy_blocks_ancestors_descendants_and_exclusions() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let old = f.plan(scan, &[id]);
    f.change(ConfigChange::Theme(Theme::Light));
    assert_eq!(f.status(&old), Status::Ready);
    for path in [f.tmp.path().to_owned(), f.target.join("debug/a")] {
        let path = path.display().to_string();
        f.change(ConfigChange::SetPolicy {
            policy: PolicyKind::Protected,
            path: path.clone(),
        });
        rejected(&f.plan(scan, &[id]), 0, Failure::Protected);
        f.change(ConfigChange::RemovePolicy {
            policy: PolicyKind::Protected,
            path,
        });
    }
    let path = f.target.join("debug").display().to_string();
    f.change(ConfigChange::SetPolicy {
        policy: PolicyKind::Excluded,
        path: path.clone(),
    });
    rejected(&f.plan(scan, &[id]), 0, Failure::Protected);
    f.change(ConfigChange::RemovePolicy {
        policy: PolicyKind::Excluded,
        path,
    });
    assert_eq!(f.status(&old), Status::Invalidated);
    let new = f.plan(scan, &[id]);
    assert!(new.plan.policy_revision > old.plan.policy_revision);
    f.change(ConfigChange::RemoveRoot(f.config.roots[0].clone()));
    assert_eq!(f.status(&new), Status::Invalidated);
}

#[test]
fn links_sensitive_and_special_entries_block_even_below_unchanged_candidate() {
    for failure in [
        Failure::SymbolicLink,
        Failure::HardLink,
        Failure::Sensitive,
        Failure::SpecialEntry,
    ] {
        let f = Fixture::new();
        let scan = f.scan();
        let id = f.id(scan, "cargo.target");
        let file = f.target.join("debug/a");
        let entry = f.target.join("debug/b");
        match failure {
            Failure::SymbolicLink => symlink(f.tmp.path(), entry).unwrap(),
            Failure::HardLink => fs::hard_link(file, entry).unwrap(),
            Failure::Sensitive => fs::write(f.target.join("debug/.env"), "test").unwrap(),
            Failure::SpecialEntry => {
                rustix::fs::mkfifoat(rustix::fs::CWD, entry, rustix::fs::Mode::RUSR).unwrap()
            }
            _ => unreachable!(),
        };
        rejected(&f.plan(scan, &[id]), 0, failure);
        let current = f.scan();
        rejected(
            &f.plan(current, &[f.id(current, "cargo.target")]),
            0,
            failure,
        );
    }
}

#[test]
fn incomplete_legacy_and_overlapping_snapshots_do_not_qualify() {
    let f = Fixture::new();
    let mut report = f.report();
    let candidate = report
        .summary
        .candidates
        .iter_mut()
        .find(|c| c.rule == "cargo.target")
        .unwrap();
    let id = candidate.id;
    let mut nested = candidate.clone();
    nested.path.push_str("/debug");
    nested.id = 9999;
    candidate.fingerprint = None;
    report.summary.candidates.push(nested);
    let scan = f.save(report);
    rejected(&f.plan(scan, &[id]), 0, Failure::LegacySnapshot);
    let overlap = f.plan(scan, &[id, 9999]);
    rejected(&overlap, 0, Failure::Overlap);
    rejected(&overlap, 1, Failure::Overlap);
    let mut report = f.report();
    report
        .summary
        .candidates
        .iter_mut()
        .find(|c| c.id == id)
        .unwrap()
        .evidence
        .incomplete = true;
    rejected(&f.plan(f.save(report), &[id]), 0, Failure::Incomplete);
}

#[test]
fn retention_invalidates_plans_and_prevents_stale_requests() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let old = f.plan(scan, &[id]);
    f.scan();
    f.change(ConfigChange::ScanSettings {
        depth: 64,
        concurrency: 4,
        retention: 1,
        exclusions: vec![],
    });
    assert_eq!(f.status(&old), Status::Invalidated);
    assert!(
        f.planner
            .create(
                &f.db,
                PlanRequest {
                    scan_id: scan,
                    candidate_ids: vec![id]
                },
                |_| {}
            )
            .is_err()
    );
}

#[test]
fn concurrent_request_is_rejected_and_cancellation_prevents_publication() {
    let f = Fixture::new();
    let scan_id = f.scan();
    let id = f.id(scan_id, "cargo.target");
    let request = || PlanRequest {
        scan_id,
        candidate_ids: vec![id],
    };
    let (started, received) = std::sync::mpsc::channel();
    let (release, resume) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let f = &f;
        let worker = scope.spawn(move || {
            f.planner.create(&f.db, request(), |p| {
                if p.completed == 0 {
                    started.send(p.plan_id).unwrap();
                    resume.recv().unwrap();
                }
            })
        });
        let pending = received.recv().unwrap();
        assert!(f.planner.create(&f.db, request(), |_| {}).is_err());
        assert_eq!(
            f.planner.cancel(&f.db, &pending).unwrap(),
            Status::Cancelled
        );
        release.send(()).unwrap();
        assert!(worker.join().unwrap().is_err());
        assert!(f.planner.get(&f.db, &pending).is_err());
    });
    assert_eq!(f.plan(scan_id, &[id]).status, Status::Ready);
}

#[test]
fn policy_change_during_validation_prevents_ready_status() {
    let f = Fixture::new();
    let scan_id = f.scan();
    let id = f.id(scan_id, "cargo.target");
    let view = f
        .planner
        .create(
            &f.db,
            PlanRequest {
                scan_id,
                candidate_ids: vec![id],
            },
            |p| {
                if p.completed == 1 {
                    f.change(ConfigChange::SetPolicy {
                        policy: PolicyKind::Protected,
                        path: f.config.roots[0].clone(),
                    });
                }
            },
        )
        .unwrap();
    assert_eq!(view.status, Status::Invalidated);
}

#[test]
fn forged_snapshot_binding_cannot_escape_the_root() {
    let f = Fixture::new();
    let mut report = f.report();
    let candidate = report
        .summary
        .candidates
        .iter_mut()
        .find(|c| c.rule == "cargo.target")
        .unwrap();
    let id = candidate.id;
    candidate.identity.as_mut().unwrap().relative = "../outside".into();
    let scan = f.save(report);
    rejected(&f.plan(scan, &[id]), 0, Failure::Protected);
}

#[test]
fn late_validation_detects_the_changed_path_across_snapshots() {
    let f = Fixture::new();
    let scan = f.scan();
    let old = f.plan(scan, &[f.id(scan, "cargo.target")]);
    fs::write(f.target.join("debug/a"), "updated file").unwrap();
    let newer = f.scan();
    let new = f.plan(newer, &[f.id(newer, "cargo.target")]);
    assert_eq!(new.status, Status::Ready);
    assert_eq!(f.status(&old), Status::Invalidated);
}

#[test]
fn ipc_rejects_forged_fields_and_invalid_ids() {
    use serde_json::json;
    for key in ["path", "size", "risk", "identity", "restore", "id"] {
        let mut request = json!({"scanId":1,"candidateIds":[1]});
        request[key] = json!("forged");
        assert!(serde_json::from_value::<PlanRequest>(request).is_err());
    }
    for value in [
        json!([-1]),
        json!([1.5]),
        json!(["1"]),
        json!([]),
        json!([9007199254740992u64]),
        json!(vec![1; 129]),
    ] {
        let request = json!({"scanId":1,"candidateIds":value});
        assert!(
            serde_json::from_value::<PlanRequest>(request)
                .and_then(|r| r.validate().map_err(serde::de::Error::custom))
                .is_err()
        );
    }
    assert!(
        PlanRequest {
            scan_id: 0,
            candidate_ids: vec![1]
        }
        .validate()
        .is_err()
    );
    assert!(
        Planner::default()
            .cancel(&Fixture::new().db, "../../path")
            .is_err()
    );
}

#[test]
fn cancelled_at_last_progress_never_publishes_or_disturbs_prior_plan() {
    let f = Fixture::new();
    let scan_id = f.scan();
    let id = f.id(scan_id, "cargo.target");
    let prior = f.plan(scan_id, &[id]);
    let pending = std::cell::OnceCell::new();
    let result = f.planner.create(
        &f.db,
        PlanRequest {
            scan_id,
            candidate_ids: vec![id],
        },
        |progress| {
            if progress.completed == progress.total {
                assert_eq!(
                    f.planner.cancel(&f.db, &progress.plan_id).unwrap(),
                    Status::Cancelled
                );
                pending.set(progress.plan_id).unwrap();
            }
        },
    );
    assert_eq!(result.unwrap_err(), "Validation cancelled");
    assert!(f.planner.get(&f.db, pending.get().unwrap()).is_err());
    assert_eq!(f.status(&prior), Status::Ready);
}

#[test]
fn registry_evicts_oldest_and_returned_views_are_independent() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let oldest = f.plan(scan, &[id]);
    let mut second = f.plan(scan, &[id]);
    second.plan.items.clear();
    for _ in 0..15 {
        f.plan(scan, &[id]);
    }
    assert!(f.planner.get(&f.db, &oldest.plan.id).is_err());
    let retained = f.planner.get(&f.db, &second.plan.id).unwrap();
    assert_eq!(retained.status, Status::Ready);
    assert_eq!(retained.plan.items.len(), 1);
}

#[test]
fn pruning_during_validation_invalidates_before_publication() {
    let f = Fixture::new();
    let scan_id = f.scan();
    let id = f.id(scan_id, "cargo.target");
    f.scan();
    let result = f
        .planner
        .create(
            &f.db,
            PlanRequest {
                scan_id,
                candidate_ids: vec![id],
            },
            |progress| {
                if progress.completed == progress.total {
                    f.change(ConfigChange::ScanSettings {
                        depth: 64,
                        concurrency: 4,
                        retention: 1,
                        exclusions: vec![],
                    });
                }
            },
        )
        .unwrap();
    assert_eq!(result.status, Status::Invalidated);
    assert_eq!(f.status(&result), Status::Invalidated);
}

#[test]
fn linked_dependency_is_rejected_even_when_its_target_is_inside_the_root() {
    let f = Fixture::new();
    let deps = f.root.join("project/node_modules");
    let package = deps.join(".pnpm/pkg@1/node_modules/pkg");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("index.js"), "fixture").unwrap();
    symlink(".pnpm/pkg@1/node_modules/pkg", deps.join("linked")).unwrap();
    let scan = f.scan();
    let id = f.id(scan, "node.dependencies");
    let view = f.plan(scan, &[id]);
    assert_eq!(view.status, Status::Rejected);
    rejected(&view, 0, Failure::SymbolicLink);
}

#[test]
fn missing_v2_fingerprint_survives_migration_and_requires_rescan() {
    let f = Fixture::new();
    let path = f.tmp.path().join("v2.db");
    let mut report = f.report();
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    old.execute_batch(include_str!("../migrations/002.sql"))
        .unwrap();
    let id = report
        .summary
        .candidates
        .iter()
        .find(|c| c.rule == "cargo.target")
        .unwrap()
        .id;
    report.summary.id = 1;
    let mut data = serde_json::to_value(report.summary).unwrap();
    for candidate in data["candidates"].as_array_mut().unwrap() {
        candidate.as_object_mut().unwrap().remove("fingerprint");
    }
    old.execute(
        "INSERT INTO scans(id,finished,data) VALUES (1,0,?)",
        [data.to_string()],
    )
    .unwrap();
    drop(old);
    let mut db = Store::open(&path).unwrap();
    db.update_config(0, ConfigChange::Approve(f.config.roots.clone()))
        .unwrap();
    let view = f
        .planner
        .create(
            &Mutex::new(db),
            PlanRequest {
                scan_id: 1,
                candidate_ids: vec![id],
            },
            |_| {},
        )
        .unwrap();
    rejected(&view, 0, Failure::LegacySnapshot);
}

#[test]
fn unreadable_names_and_missing_directory_evidence_fail_closed() {
    use std::os::unix::ffi::OsStrExt;
    let f = Fixture::new();
    let path = f
        .target
        .join("debug")
        .join(std::ffi::OsStr::from_bytes(b"bad-\xff"));
    fs::write(path, "synthetic").unwrap();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    rejected(&f.plan(scan, &[id]), 0, Failure::Incomplete);
}

#[test]
fn project_markers_are_rechecked_even_when_artifacts_are_unchanged() {
    for (rule, marker) in [
        ("cargo.target", "Cargo.toml"),
        ("node.dependencies", "package-lock.json"),
    ] {
        let f = Fixture::new();
        let scan = f.scan();
        let id = f.id(scan, rule);
        let prior = f.plan(scan, &[id]);
        let ValidationResult::Validated { evidence } = &prior.plan.items[0].result else {
            panic!()
        };
        assert!(evidence.project.markers.contains_key(marker));
        assert_eq!(evidence.project.package_manager.as_deref(), Some("npm"));
        let path = f.root.join("project").join(marker);
        if rule == "cargo.target" {
            fs::rename(&path, path.with_extension("old")).unwrap()
        } else {
            fs::write(&path, "modified").unwrap()
        }
        evidence.identity.verify(&f.config.roots).unwrap();
        rejected(&f.plan(scan, &[id]), 0, Failure::ProjectChanged);
        assert_eq!(f.status(&prior), Status::Invalidated);
        assert!(
            f.planner
                .status(&f.db, &prior.plan.id)
                .unwrap()
                .reason
                .unwrap()
                .contains("manifests")
        );
    }
}

#[test]
fn added_lockfile_and_new_project_structure_invalidate_restoration_evidence() {
    let f = Fixture::new();
    let scan = f.scan();
    let npm = f.id(scan, "node.dependencies");
    let cargo = f.id(scan, "cargo.target");
    let other = f.plan(scan, &[cargo]);
    fs::write(f.root.join("project/pnpm-lock.yaml"), "fixture").unwrap();
    rejected(&f.plan(scan, &[npm]), 0, Failure::ProjectChanged);
    assert_eq!(f.status(&other), Status::Invalidated);
    let fresh = f.scan();
    assert_eq!(
        f.plan(fresh, &[f.id(fresh, "node.dependencies")])
            .plan
            .items[0]
            .restore
            .as_deref(),
        Some("pnpm install --frozen-lockfile")
    );
    fs::write(f.target.join("package.json"), "fixture").unwrap();
    rejected(
        &f.plan(fresh, &[f.id(fresh, "cargo.target")]),
        0,
        Failure::PathChanged,
    );
    assert!(
        !f.report()
            .summary
            .candidates
            .iter()
            .any(|c| c.rule == "cargo.target")
    );
}

#[test]
fn stale_writes_from_a_second_connection_cannot_relax_scope() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let mut second = Store::open(&f.tmp.path().join("db")).unwrap();
    let stale = second.config().unwrap();
    let path = f.root.join("project").display().to_string();
    f.change(ConfigChange::SetPolicy {
        policy: PolicyKind::Protected,
        path: path.clone(),
    });
    for change in [
        ConfigChange::Theme(Theme::Light),
        ConfigChange::ScanSettings {
            depth: stale.settings.depth,
            concurrency: stale.settings.concurrency,
            retention: stale.settings.retention,
            exclusions: stale.settings.exclusions,
        },
    ] {
        assert_eq!(
            second.update_config(stale.generation, change).unwrap_err(),
            devclean::storage::STALE_CONFIG
        );
    }
    let current = second.config().unwrap();
    assert_eq!(current.protected, [path]);
    let saved = second
        .update_config(current.generation, ConfigChange::Theme(Theme::Light))
        .unwrap();
    assert_eq!(saved.roots, current.roots);
    assert_eq!(saved.grants, current.grants);
    assert_eq!(saved.protected, current.protected);
    rejected(&f.plan(scan, &[id]), 0, Failure::Protected);
}

#[test]
fn replacement_and_reapproval_cannot_reactivate_old_bindings() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let root = f.config.roots[0].clone();
    f.change(ConfigChange::RemoveRoot(root.clone()));
    let renewed = f.change(ConfigChange::Approve(vec![root.clone()]));
    assert_ne!(
        renewed.grants[&root].generation,
        f.config.grants[&root].generation
    );
    rejected(&f.plan(scan, &[id]), 0, Failure::ApprovalRequired);
    fs::write(f.root.join("unrelated"), "fixture").unwrap();
    let fresh = f.save(scanner::scan(&renewed, &Control::default(), |_| {}).unwrap());
    let id = f.id(fresh, "cargo.target");
    assert_eq!(f.plan(fresh, &[id]).status, Status::Ready);
    fs::rename(&f.root, f.tmp.path().join("old")).unwrap();
    fs::create_dir_all(&f.root).unwrap();
    assert!(
        scanner::scan(&renewed, &Control::default(), |_| {})
            .err()
            .unwrap()
            .contains("approval required")
    );
    rejected(&f.plan(fresh, &[id]), 0, Failure::RootChanged);
    let replacement = f.change(ConfigChange::Approve(vec![root]));
    assert!(scanner::scan(&replacement, &Control::default(), |_| {}).is_ok());
    rejected(&f.plan(fresh, &[id]), 0, Failure::ApprovalRequired);
}

#[test]
fn incomplete_revalidation_and_cancellation_preserve_negative_evidence() {
    use std::os::unix::ffi::OsStrExt;
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let original = f.plan(scan, &[id]);
    fs::write(
        f.target
            .join("debug")
            .join(std::ffi::OsStr::from_bytes(b"bad-\xff")),
        "fixture",
    )
    .unwrap();
    let newer = f.scan();
    rejected(
        &f.plan(newer, &[f.id(newer, "cargo.target")]),
        0,
        Failure::Incomplete,
    );
    assert_eq!(f.status(&original), Status::Unverifiable);
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let original = f.plan(scan, &[id]);
    fs::write(f.target.join("debug/a"), "modified").unwrap();
    let result = f.planner.create(
        &f.db,
        PlanRequest {
            scan_id: scan,
            candidate_ids: vec![id, f.id(scan, "node.dependencies")],
        },
        |progress| {
            if progress.completed == 1 {
                f.planner.cancel(&f.db, &progress.plan_id).unwrap();
            }
        },
    );
    assert_eq!(result.unwrap_err(), "Validation cancelled");
    assert_eq!(f.status(&original), Status::Invalidated);
}

#[test]
fn depth_and_policy_transitions_precede_cancellation() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let original = f.plan(scan, &[id]);
    let config = f.change(ConfigChange::ScanSettings {
        depth: 1,
        concurrency: 4,
        retention: 20,
        exclusions: vec![],
    });
    assert_eq!(
        f.planner.cancel(&f.db, &original.plan.id).unwrap(),
        Status::Invalidated
    );
    assert_eq!(f.status(&original), Status::Invalidated);
    rejected(&f.plan(scan, &[id]), 0, Failure::DepthChanged);
    assert!(
        scanner::scan(&config, &Control::default(), |_| {})
            .unwrap()
            .summary
            .candidates
            .is_empty()
    );
}

#[test]
fn application_state_is_excluded_and_protects_containing_artifacts() {
    let f = Fixture::new();
    let state = f.target.join("debug/org.devclean.desktop");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("devclean.sqlite"), "synthetic database").unwrap();
    let mut db = Store::open_with_paths(
        &f.tmp.path().join("new.db"),
        vec![state.display().to_string()],
    )
    .unwrap();
    let config = db
        .update_config(0, ConfigChange::Approve(f.config.roots.clone()))
        .unwrap();
    assert!(config.protected.is_empty());
    let report = scanner::scan(&config, &Control::default(), |_| {}).unwrap();
    assert!(
        !report
            .nodes
            .iter()
            .any(|n| n.path.starts_with(state.to_str().unwrap()))
    );
    let candidate = report
        .summary
        .candidates
        .iter()
        .find(|c| c.rule == "cargo.target")
        .unwrap();
    assert_eq!(candidate.plan_eligible, Size::default());
    assert_eq!(candidate.plan_issue, Some(Failure::Protected));
    assert!(
        db.update_config(
            config.generation,
            ConfigChange::Approve(vec![state.display().to_string()])
        )
        .is_err()
    );
}

#[test]
fn each_item_has_its_own_observation_and_eligibility() {
    let f = Fixture::new();
    let scan = f.scan();
    let ids = [f.id(scan, "cargo.target"), f.id(scan, "node.dependencies")];
    let plan = f
        .planner
        .create(
            &f.db,
            PlanRequest {
                scan_id: scan,
                candidate_ids: ids.to_vec(),
            },
            |p| {
                if p.completed == 1 {
                    fs::write(f.target.join("debug/a"), "modified").unwrap();
                }
            },
        )
        .unwrap();
    assert_eq!(plan.status, Status::Ready);
    assert!(plan.plan.items.iter().all(|i| i.observed_at>=plan.plan.created_at && i.observed_at<=plan.plan.expires_at));
    assert!(plan.plan.items[0].observed_at <= plan.plan.items[1].observed_at);
    rejected(&f.plan(scan, &[ids[0]]), 0, Failure::DescendantChanged);
    assert_eq!(f.status(&plan), Status::Invalidated);
}

#[test]
fn newly_nested_project_cannot_inherit_previous_cache_classification() {
    let f = Fixture::new();
    let nested = f.root.join("project/src");
    fs::create_dir_all(nested.join("__pycache__")).unwrap();
    let scan = f.scan();
    let id = f.id(scan, "python.cache");
    assert_eq!(f.plan(scan, &[id]).status, Status::Ready);
    fs::write(nested.join("package.json"), "{}").unwrap();
    rejected(&f.plan(scan, &[id]), 0, Failure::ProjectChanged);
}

#[test]
fn migration_preserves_scope_but_requires_native_approval_of_legacy_roots() {
    let f = Fixture::new();
    let path = f.tmp.path().join("v3.sqlite");
    let db = rusqlite::Connection::open(&path).unwrap();
    for sql in [
        include_str!("../migrations/001.sql"),
        include_str!("../migrations/002.sql"),
        include_str!("../migrations/003.sql"),
    ] {
        db.execute_batch(sql).unwrap();
    }
    let data = serde_json::json!({"roots":f.config.roots,"protected":f.config.roots});
    db.execute("INSERT INTO config VALUES (1,?)", [data.to_string()])
        .unwrap();
    drop(db);
    let mut store = Store::open(&path).unwrap();
    let legacy = store.config().unwrap();
    assert_eq!(legacy.generation, 0);
    assert!(legacy.grants.is_empty());
    assert!(
        scanner::scan(&legacy, &Control::default(), |_| {})
            .err()
            .unwrap()
            .contains("approval required")
    );
    let renewed = store
        .update_config(0, ConfigChange::Approve(legacy.roots.clone()))
        .unwrap();
    assert_eq!(renewed.protected, legacy.protected);
    assert!(
        scanner::scan(&renewed, &Control::default(), |_| {})
            .unwrap()
            .summary
            .candidates
            .iter()
            .all(|c| c.plan_eligible == Size::default())
    );
}

#[test]
fn cancellation_after_pruning_preserves_the_retention_reason() {
    let f = Fixture::new();
    let scan = f.scan();
    let id = f.id(scan, "cargo.target");
    let plan = f.plan(scan, &[id]);
    f.scan();
    f.change(ConfigChange::ScanSettings {
        depth: 64,
        concurrency: 4,
        retention: 1,
        exclusions: vec![],
    });
    assert_eq!(
        f.planner.cancel(&f.db, &plan.plan.id).unwrap(),
        Status::Invalidated
    );
    assert!(
        f.planner
            .status(&f.db, &plan.plan.id)
            .unwrap()
            .reason
            .unwrap()
            .contains("history")
    );
}
