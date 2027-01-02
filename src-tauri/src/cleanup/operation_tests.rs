use super::{
    CleanupConfirmation, CleanupOperation, CleanupOperationStatus as Status,
    ItemExecutionStatus as Item, OperationFailure as Failure, ValidationFailure, executor::Fixture,
};
use crate::{
    model::Size,
    storage::{ConfigChange, PolicyKind, Store},
};
use std::{fs, path::PathBuf};

fn fixture(count: usize) -> Fixture {
    Fixture::seeded(count).unwrap()
}

fn prepare(f: &Fixture) -> (CleanupOperation, CleanupConfirmation) {
    let scan = f.scan().unwrap();
    let summary = f.db.lock().unwrap().summary(Some(scan)).unwrap().unwrap();
    let ids = summary.candidates.iter().map(|c| c.id).collect();
    let plan = f.plan(scan, ids).unwrap();
    let (op, token) = f.prepare(&plan.plan.id).unwrap();
    (op, token.unwrap())
}

fn original(op: &CleanupOperation, index: usize) -> PathBuf {
    PathBuf::from(op.items[index].path.as_ref().unwrap())
}

fn destination(op: &CleanupOperation, index: usize) -> PathBuf {
    PathBuf::from(op.items[index].destination.as_ref().unwrap())
}

fn restore(f: &Fixture, op: &CleanupOperation, index: usize) -> CleanupOperation {
    let (review, token) = f
        .prepare_restore(&op.id, op.items[index].candidate_id)
        .unwrap();
    match token {
        Some(token) => f.execute(token, |_| {}).unwrap(),
        None => review,
    }
}

#[test]
fn move_and_restore_survive_retention_and_restart() {
    let mut f = fixture(1);
    let (op, token) = prepare(&f);
    let source = original(&op, 0);
    let vault = destination(&op, 0);
    assert_eq!(op.status, Status::AwaitingConfirmation);
    assert!(source.exists() && !vault.exists());
    let moved = f
        .execute(token, |current| {
            if current.items[0].status == Item::IntentRecorded {
                let durable = f.db.lock().unwrap().operation(&current.id).unwrap();
                assert_eq!(durable.items[0].status, Item::IntentRecorded);
                assert!(source.exists() && !vault.exists());
            }
        })
        .unwrap();
    assert_eq!(moved.status, Status::Completed);
    assert!(!source.exists());
    assert_eq!(fs::read(vault.join("debug/object")).unwrap(), b"generated");
    assert_eq!(moved.items[0].status, Item::Moved);
    assert!(moved.items[0].recovery.is_some());
    assert_eq!(moved.storage.moved, op.storage.observed);
    assert_eq!(moved.storage.retained, moved.storage.moved);
    assert!(moved.storage.free_before.is_some() && moved.storage.free_after.is_some());
    assert_eq!(
        fs::read(source.parent().unwrap().join("source.rs")).unwrap(),
        b"unrelated"
    );
    f.change(ConfigChange::ScanSettings {
        depth: 64,
        concurrency: 2,
        retention: 1,
        exclusions: vec![],
    })
    .unwrap();
    f.scan().unwrap();
    f.restart().unwrap();
    assert!(
        f.db.lock()
            .unwrap()
            .summary(Some(op.scan_id))
            .unwrap()
            .is_none()
    );
    assert_eq!(f.db.lock().unwrap().cleanup_history().unwrap()[0].id, op.id);
    let restored = restore(&f, &moved, 0);
    assert_eq!(restored.items[0].status, Item::Restored);
    assert_eq!(restored.storage.retained, Size::default());
    assert_eq!(restored.storage.moved, moved.storage.moved);
    assert_eq!(fs::read(source.join("debug/object")).unwrap(), b"generated");
    assert!(!vault.exists());
    f.restart().unwrap();
    let saved = f.db.lock().unwrap().operation(&op.id).unwrap();
    assert_eq!(saved.restores[0].status, Item::Restored);
    assert!(f.prepare_restore(&op.id, op.items[0].candidate_id).is_err());
}

#[test]
fn confirmation_is_single_use_and_bound_to_the_record() {
    let f = fixture(1);
    let (op, token) = prepare(&f);
    let forged = CleanupConfirmation {
        operation_id: op.id.clone(),
        digest: token.digest,
        nonce: [0; 32],
    };
    assert!(f.execute(forged, |_| {}).is_err());
    assert!(original(&op, 0).exists());
    let duplicate = CleanupConfirmation {
        operation_id: token.operation_id.clone(),
        digest: token.digest,
        nonce: token.nonce,
    };
    f.execute(token, |_| {}).unwrap();
    assert!(f.execute(duplicate, |_| {}).is_err());

    let g = fixture(1);
    let (mut op, token) = prepare(&g);
    op.warnings.push("changed".into());
    g.db.lock().unwrap().record(&op).unwrap();
    assert!(g.execute(token, |_| {}).is_err());
    assert!(original(&op, 0).exists());
}

#[test]
fn stale_plans_and_policy_changes_cannot_authorize_moves() {
    for reason in ["cancel", "expire", "protect", "exclude", "prune", "replace"] {
        let f = fixture(1);
        let (op, token) = prepare(&f);
        let path = original(&op, 0);
        match reason {
            "cancel" => f.cancel_plan(&op.plan_id).unwrap(),
            "expire" => f.expire_plan(&op.plan_id),
            "protect" | "exclude" => {
                let policy = if reason == "protect" {
                    PolicyKind::Protected
                } else {
                    PolicyKind::Excluded
                };
                f.change(ConfigChange::SetPolicy {
                    policy,
                    path: path.join("debug").display().to_string(),
                })
                .unwrap();
            }
            "prune" => {
                f.change(ConfigChange::ScanSettings {
                    depth: 64,
                    concurrency: 2,
                    retention: 1,
                    exclusions: vec![],
                })
                .unwrap();
                f.scan().unwrap();
            }
            _ => {
                fs::rename(&path, path.with_extension("old")).unwrap();
                fs::create_dir(&path).unwrap();
            }
        }
        let result = f.execute(token, |_| {}).unwrap();
        assert_eq!(result.status, Status::Failed, "{reason}");
        assert!(path.exists() && !destination(&op, 0).exists());
    }
}

#[test]
fn changes_after_confirmation_and_after_intent_are_rejected() {
    for late in [false, true] {
        let f = fixture(1);
        let (op, token) = prepare(&f);
        let file = original(&op, 0).join("debug/object");
        if !late {
            fs::write(&file, b"changed!!").unwrap();
        }
        let result = f
            .execute(token, |current| {
                if late && current.items[0].status == Item::IntentRecorded {
                    fs::write(&file, b"changed!!").unwrap();
                }
            })
            .unwrap();
        assert_eq!(result.status, Status::Failed);
        assert!(matches!(
            result.items[0].failure,
            Some(Failure::Validation(ValidationFailure::DescendantChanged))
        ));
        assert_eq!(fs::read(file).unwrap(), b"changed!!");
        assert!(!destination(&op, 0).exists());
    }
}

#[test]
fn replaced_source_symlinks_are_rejected_before_either_rename() {
    for restoring in [false, true] {
        let f = fixture(1);
        let (op, mut token) = prepare(&f);
        let original = original(&op, 0);
        let vault = destination(&op, 0);
        if restoring {
            f.execute(token, |_| {}).unwrap();
            token = f
                .prepare_restore(&op.id, op.items[0].candidate_id)
                .unwrap()
                .1
                .unwrap();
        }
        let (source, dest) = if restoring {
            (vault, original)
        } else {
            (original, vault)
        };
        let held = source.with_extension("held");
        fs::rename(&source, &held).unwrap();
        std::os::unix::fs::symlink(&held, &source).unwrap();
        let result = f.execute(token, |_| {}).unwrap();
        if restoring {
            assert_eq!(result.restores[0].failure, Some(Failure::IdentityChanged));
        } else {
            assert_eq!(
                result.items[0].failure,
                Some(Failure::Validation(ValidationFailure::SymbolicLink))
            );
        }
        assert!(source.is_symlink() && !dest.exists());
        assert_eq!(fs::read(held.join("debug/object")).unwrap(), b"generated");
    }
}

#[test]
fn changed_mount_identity_rejects_an_otherwise_matching_grant() {
    let f = fixture(1);
    let (op, _) = prepare(&f);
    let mut binding = op.items[0].evidence.as_ref().unwrap().identity.clone();
    let config = f.db.lock().unwrap().config().unwrap();
    assert!(binding.verify(&config.roots).is_ok());
    binding.grant.as_mut().unwrap().mount ^= 1;
    assert!(matches!(
        binding.open_verified(&config.roots),
        Err(crate::identity::BindingError::Root)
    ));
    assert!(original(&op, 0).exists() && !destination(&op, 0).exists());
}

#[test]
fn mixed_risk_and_rejected_candidates_block_the_batch() {
    let f = fixture(1);
    let p = f.scope.root.join("project-0");
    fs::write(p.join("package.json"), "{}").unwrap();
    fs::create_dir_all(p.join("node_modules")).unwrap();
    fs::write(p.join("node_modules/dep"), "dependency").unwrap();
    fs::write(p.join("pyproject.toml"), "[project]").unwrap();
    fs::create_dir(p.join(".venv")).unwrap();
    fs::write(p.join(".venv/pyvenv.cfg"), "fixture").unwrap();
    let scan = f.scan().unwrap();
    let ids =
        f.db.lock()
            .unwrap()
            .summary(Some(scan))
            .unwrap()
            .unwrap()
            .candidates
            .iter()
            .map(|c| c.id)
            .collect();
    let view = f.plan(scan, ids).unwrap();
    let (op, token) = f.prepare(&view.plan.id).unwrap();
    assert!(token.is_none());
    assert_eq!(op.status, Status::Failed);
    assert!(
        op.items
            .iter()
            .any(|i| i.failure == Some(Failure::Unsupported))
    );
    assert!(
        op.items
            .iter()
            .any(|i| i.failure == Some(Failure::Validation(ValidationFailure::HighRisk)))
    );
    assert_eq!(fs::read(p.join("node_modules/dep")).unwrap(), b"dependency");
    assert!(p.join("target").exists() && p.join(".venv").exists());
}

#[test]
fn lost_vault_and_collisions_do_not_overwrite() {
    let f = fixture(1);
    let (op, token) = prepare(&f);
    fs::rename(&f.scope.vault, f.scope.vault.with_extension("old")).unwrap();
    fs::create_dir(&f.scope.vault).unwrap();
    let result = f.execute(token, |_| {}).unwrap();
    assert_eq!(
        result.items[0].failure,
        Some(Failure::UnavailableDestination)
    );
    assert!(original(&op, 0).exists());

    let f = fixture(1);
    let (op, token) = prepare(&f);
    fs::write(destination(&op, 0), b"occupied").unwrap();
    let result = f.execute(token, |_| {}).unwrap();
    assert_eq!(result.items[0].failure, Some(Failure::Collision));
    assert_eq!(fs::read(destination(&op, 0)).unwrap(), b"occupied");
    assert!(original(&op, 0).exists());
}

#[test]
fn restore_rejects_collisions_changed_receipts_and_protection() {
    for reason in ["collision", "changed", "protected", "parent"] {
        let f = fixture(1);
        let (op, token) = prepare(&f);
        let moved = f.execute(token, |_| {}).unwrap();
        let path = original(&op, 0);
        let vault = destination(&op, 0);
        match reason {
            "collision" => fs::write(&path, b"occupied").unwrap(),
            "changed" => fs::write(vault.join("debug/object"), b"modified!").unwrap(),
            "protected" => {
                f.change(ConfigChange::SetPolicy {
                    policy: PolicyKind::Protected,
                    path: path.display().to_string(),
                })
                .unwrap();
            }
            _ => {
                let parent = path.parent().unwrap();
                fs::rename(parent, parent.with_extension("old")).unwrap();
                fs::create_dir(parent).unwrap();
            }
        }
        let result = restore(&f, &moved, 0);
        assert_eq!(result.restores[0].status, Item::Failed, "{reason}");
        assert_eq!(result.items[0].status, Item::Moved);
        assert!(vault.exists());
        if reason == "collision" {
            assert_eq!(fs::read(&path).unwrap(), b"occupied");
        } else {
            assert!(!path.exists());
        }
    }
}

#[test]
fn partial_failure_keeps_first_receipt_and_continues_independent_items() {
    let f = fixture(3);
    let (op, token) = prepare(&f);
    let result = f
        .execute(token, |current| {
            if current.items[0].status == Item::Moved && current.items[1].status == Item::Pending {
                fs::write(destination(&op, 1), "collision").unwrap();
            }
        })
        .unwrap();
    assert_eq!(result.status, Status::PartiallyCompleted);
    assert_eq!(result.items[0].status, Item::Moved);
    assert_eq!(result.items[1].failure, Some(Failure::Collision));
    assert_eq!(result.items[2].status, Item::Moved);
    assert!(original(&op, 1).exists() && !original(&op, 2).exists());
    assert_eq!(restore(&f, &result, 0).items[0].status, Item::Restored);
}

#[test]
fn cancellation_stops_the_next_item_and_excludes_other_work() {
    let f = fixture(2);
    let (op, token) = prepare(&f);
    let result = f
        .execute(token, |current| {
            if current.items[0].status == Item::Moved && current.items[1].status == Item::Pending {
                assert!(f.scan().is_err());
                assert!(
                    f.change(ConfigChange::RemoveRoot(f.scope.root.display().to_string()))
                        .is_err()
                );
                assert!(f.prepare_restore(&op.id, op.items[0].candidate_id).is_err());
                f.cancel(&op.id).unwrap();
                assert!(f.cancel("another-operation").is_err());
            }
        })
        .unwrap();
    assert_eq!(result.status, Status::PartiallyCompleted);
    assert_eq!(result.items[0].status, Item::Moved);
    assert_eq!(result.items[1].status, Item::Cancelled);
    assert!(original(&op, 1).exists());
    let (retry, token) = prepare(&f);
    assert_eq!(retry.items.len(), 1);
    assert_eq!(f.execute(token, |_| {}).unwrap().status, Status::Completed);

    let f = fixture(1);
    let (op, token) = prepare(&f);
    f.cancel(&op.id).unwrap();
    assert!(f.execute(token, |_| {}).is_err());
    assert!(original(&op, 0).exists());
}

#[test]
fn restart_never_replays_a_committed_intention() {
    let mut f = fixture(1);
    let (mut op, token) = prepare(&f);
    op.status = Status::Executing;
    op.items[0].status = Item::IntentRecorded;
    f.db.lock().unwrap().record(&op).unwrap();
    f.restart().unwrap();
    let saved = f.db.lock().unwrap().operation(&op.id).unwrap();
    assert_eq!(saved.status, Status::RequiresReview);
    assert_eq!(saved.items[0].status, Item::Uncertain);
    assert!(f.execute(token, |_| {}).is_err());
    assert!(original(&op, 0).exists() && !destination(&op, 0).exists());
    f.restart().unwrap();
    assert_eq!(
        f.db.lock().unwrap().operation(&op.id).unwrap().warnings,
        saved.warnings
    );
}

#[test]
fn interrupted_restore_never_retries_or_claims_success() {
    let mut f = fixture(1);
    let (op, token) = prepare(&f);
    f.execute(token, |_| {}).unwrap();
    let (mut pending, _) = f.prepare_restore(&op.id, op.items[0].candidate_id).unwrap();
    pending.restores[0].status = Item::IntentRecorded;
    f.db.lock().unwrap().record(&pending).unwrap();
    f.restart().unwrap();
    let saved = f.db.lock().unwrap().operation(&op.id).unwrap();
    assert_eq!(saved.status, Status::RequiresReview);
    assert_eq!(saved.restores[0].status, Item::Uncertain);
    assert!(f.prepare_restore(&op.id, op.items[0].candidate_id).is_err());
    assert!(destination(&op, 0).exists() && !original(&op, 0).exists());
}

#[test]
fn permission_failure_cannot_move_the_fixture() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture(1);
    let (op, token) = prepare(&f);
    fs::set_permissions(&f.scope.vault, fs::Permissions::from_mode(0o000)).unwrap();
    let result = f.execute(token, |_| {}).unwrap();
    fs::set_permissions(&f.scope.vault, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(
        result.items[0].failure,
        Some(Failure::PermissionDenied | Failure::UnavailableDestination)
    ));
    assert!(original(&op, 0).exists() && !destination(&op, 0).exists());
}

#[test]
fn a_failed_receipt_commit_leaves_a_durable_uncertain_move() {
    let mut f = fixture(1);
    let (op, token) = prepare(&f);
    // The rename succeeds but the transaction recording its outcome fails.
    f.db.lock()
        .unwrap()
        .0
        .execute_batch(
            "CREATE TEMP TRIGGER fail_receipt BEFORE UPDATE ON cleanup_items
         WHEN json_extract(NEW.data,'$.status')='moved'
         BEGIN SELECT RAISE(ABORT,'simulated journal write failure'); END;",
        )
        .unwrap();
    assert!(f.execute(token, |_| {}).is_err());
    assert!(!original(&op, 0).exists() && destination(&op, 0).exists());
    assert_eq!(
        f.db.lock().unwrap().operation(&op.id).unwrap().items[0].status,
        Item::Uncertain
    );
    f.restart().unwrap();
    let current = f.db.lock().unwrap().operation(&op.id).unwrap();
    assert_eq!(current.status, Status::RequiresReview);
    assert_eq!(current.items[0].status, Item::Uncertain);
    assert!(current.items[0].recovery.is_none());
    assert!(f.prepare_restore(&op.id, op.items[0].candidate_id).is_err());
    assert_eq!(
        fs::read(destination(&op, 0).join("debug/object")).unwrap(),
        b"generated"
    );
}

#[test]
fn changed_evidence_before_confirmation_is_visible_and_denied() {
    let f = fixture(1);
    let scan = f.scan().unwrap();
    let id =
        f.db.lock()
            .unwrap()
            .summary(Some(scan))
            .unwrap()
            .unwrap()
            .candidates[0]
            .id;
    let plan = f.plan(scan, vec![id]).unwrap();
    fs::write(
        f.scope.root.join("project-0/target/debug/object"),
        b"replacement",
    )
    .unwrap();
    let (op, token) = f.prepare(&plan.plan.id).unwrap();
    assert!(token.is_none());
    assert_eq!(op.items[0].status, Item::Rejected);
    assert!(op.items[0].failure.is_some());
}

#[test]
fn failed_intent_commit_prevents_the_rename() {
    let f = fixture(1);
    let (op, token) = prepare(&f);
    f.db.lock()
        .unwrap()
        .0
        .execute_batch(
            "CREATE TEMP TRIGGER fail_intent BEFORE UPDATE ON cleanup_items
         WHEN json_extract(NEW.data,'$.status')='intentRecorded'
         BEGIN SELECT RAISE(ABORT,'simulated intent failure'); END;",
        )
        .unwrap();
    assert!(f.execute(token, |_| {}).is_err());
    assert!(original(&op, 0).exists() && !destination(&op, 0).exists());
    let recorded = f.db.lock().unwrap().operation(&op.id).unwrap();
    assert_eq!(recorded.status, Status::Cancelled);
    assert_eq!(recorded.storage.moved, Size::default());
}

#[test]
fn protected_descendants_and_linked_items_never_receive_confirmation() {
    for reason in ["protected", "link", "shared", "sensitive"] {
        let f = fixture(1);
        let target = f.scope.root.join("project-0/target");
        let file = target.join("debug/object");
        match reason {
            "protected" => {
                f.change(ConfigChange::SetPolicy {
                    policy: PolicyKind::Protected,
                    path: file.display().to_string(),
                })
                .unwrap();
            }
            "link" => std::os::unix::fs::symlink("debug/object", target.join("link")).unwrap(),
            "shared" => fs::hard_link(&file, f.scope.root.join("other")).unwrap(),
            _ => fs::write(target.join(".env"), b"fixture").unwrap(),
        };
        let scan = f.scan().unwrap();
        let candidate =
            f.db.lock()
                .unwrap()
                .summary(Some(scan))
                .unwrap()
                .unwrap()
                .candidates[0]
                .id;
        let plan = f.plan(scan, vec![candidate]).unwrap();
        let (op, token) = f.prepare(&plan.plan.id).unwrap();
        assert!(token.is_none(), "{reason}");
        assert_eq!(op.items[0].status, Item::Rejected);
        assert_eq!(op.storage.estimated_recoverable, Size::default());
        assert_eq!(fs::read(file).unwrap(), b"generated");
        assert_eq!(fs::read_dir(&f.scope.vault).unwrap().count(), 0);
    }
}

#[test]
fn v4_migrates_without_losing_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("legacy.sqlite");
    let old = rusqlite::Connection::open(&file).unwrap();
    for migration in [
        include_str!("../../migrations/001.sql"),
        include_str!("../../migrations/002.sql"),
        include_str!("../../migrations/003.sql"),
        include_str!("../../migrations/004.sql"),
    ] {
        old.execute_batch(migration).unwrap();
    }
    old.execute(
        "INSERT INTO config VALUES (1,?)",
        [r#"{"settings":{"retention":7}}"#],
    )
    .unwrap();
    drop(old);
    let store = Store::open(&file).unwrap();
    assert_eq!(store.config().unwrap().settings.retention, 7);
    assert!(store.cleanup_history().unwrap().is_empty());
    assert_eq!(
        store
            .0
            .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        5
    );
}

#[test]
fn expiry_and_stale_restore_cancellation_do_not_consume_a_later_receipt() {
    let f = fixture(1);
    let (op, token) = prepare(&f);
    f.expire_confirmation();
    assert!(f.execute(token, |_| {}).is_err());
    assert!(original(&op, 0).exists());
    assert_eq!(
        f.db.lock().unwrap().operation(&op.id).unwrap().status,
        Status::Cancelled
    );
    let (op, token) = prepare(&f);
    f.execute(token, |_| {}).unwrap();
    let (attempt, token) = f.prepare_restore(&op.id, op.items[0].candidate_id).unwrap();
    let token = token.unwrap();
    f.expire_confirmation();
    assert!(f.execute(token, |_| {}).is_err());
    let (pending, token) = f.prepare_restore(&op.id, op.items[0].candidate_id).unwrap();
    let token = token.unwrap();
    assert!(f.cancel(&op.id).is_err());
    assert!(f.cancel(&attempt.restores[0].id).is_err());
    assert!(pending.restores.last().unwrap().completed_at.is_none());
    let restored = f.execute(token, |_| {}).unwrap();
    assert_eq!(restored.storage.restored, restored.storage.moved);
    assert_eq!(restored.storage.retained, Size::default());
    assert_eq!(restored.restores.last().unwrap().status, Item::Restored);
}

#[test]
fn protected_inventory_and_model_weights_block_moves_and_restoration() {
    let f = fixture(1);
    let (op, token) = prepare(&f);
    f.execute(token, |_| {}).unwrap();
    let project = f.scope.root.join("project-0");
    let config = f.db.lock().unwrap().config().unwrap();
    let library = crate::models::custom(&config, &project, false).unwrap();
    f.change(ConfigChange::IncludeEnvironment(Box::new(library)))
        .unwrap();
    let result = restore(&f, &op, 0);
    assert_eq!(result.restores[0].failure, Some(Failure::PolicyChanged));
    assert!(destination(&op, 0).exists());
    assert!(!original(&op, 0).exists());

    let f = fixture(1);
    let project = f.scope.root.join("project-0");
    fs::write(project.join("target/debug/model.gguf"), "weights").unwrap();
    let scan = f.scan().unwrap();
    let summary = f.db.lock().unwrap().summary(Some(scan)).unwrap().unwrap();
    assert_eq!(summary.candidates[0].risk, crate::model::Risk::Protected);
    let view = f.plan(scan, vec![summary.candidates[0].id]).unwrap();
    assert!(f.prepare(&view.plan.id).unwrap().1.is_none());
    assert!(
        f.change(ConfigChange::Approve(vec![
            f.scope.vault.display().to_string()
        ]))
        .is_err()
    );
    assert!(
        f.change(ConfigChange::SetPolicy {
            policy: PolicyKind::Protected,
            path: f.scope.root.join("../quarantine").display().to_string()
        })
        .is_err()
    );
}

#[test]
fn medium_confidence_and_unseeded_targets_are_never_authorized() {
    let f = fixture(1);
    let path = f.scope.root.join("project-0/target");
    fs::rename(
        path.join("CACHEDIR.TAG"),
        path.parent().unwrap().join("marker"),
    )
    .unwrap();
    let scan = f.scan().unwrap();
    let summary = f.db.lock().unwrap().summary(Some(scan)).unwrap().unwrap();
    assert_eq!(summary.candidates[0].confidence, "Medium");
    let view = f.plan(scan, vec![summary.candidates[0].id]).unwrap();
    assert!(f.prepare(&view.plan.id).unwrap().1.is_none());
    let f = fixture(1);
    let path = f.scope.root.join("project-0/target");
    fs::rename(&path, path.with_extension("old")).unwrap();
    fs::create_dir_all(path.join("debug")).unwrap();
    fs::write(path.join("CACHEDIR.TAG"), "marker").unwrap();
    fs::write(path.join("debug/object"), "user data").unwrap();
    let scan = f.scan().unwrap();
    let summary = f.db.lock().unwrap().summary(Some(scan)).unwrap().unwrap();
    let view = f.plan(scan, vec![summary.candidates[0].id]).unwrap();
    assert!(f.prepare(&view.plan.id).unwrap().1.is_none());
}

#[test]
fn source_substitution_at_rename_is_detected_after_the_move_in_both_directions() {
    for restoring in [false, true] {
        let mut f = fixture(1);
        let (op, mut token) = prepare(&f);
        if restoring {
            f.execute(token, |_| {}).unwrap();
            token = f
                .prepare_restore(&op.id, op.items[0].candidate_id)
                .unwrap()
                .1
                .unwrap();
        }
        let source = if restoring {
            destination(&op, 0)
        } else {
            original(&op, 0)
        };
        let target = if restoring {
            original(&op, 0)
        } else {
            destination(&op, 0)
        };
        let result = f
            .execute_with(
                token,
                |_| {},
                |endpoints, restore| {
                    fs::rename(&source, source.with_extension("held")).unwrap();
                    fs::create_dir(&source).unwrap();
                    fs::write(source.join("substitute"), "different").unwrap();
                    endpoints.move_one(restore)
                },
            )
            .unwrap();
        assert!(target.join("substitute").exists());
        assert!(source.with_extension("held").exists());
        assert_eq!(result.status, Status::RequiresReview);
        assert_eq!(result.items[0].status, Item::Uncertain);
        f.restart().unwrap();
        assert!(f.prepare_restore(&op.id, op.items[0].candidate_id).is_err());
    }
}

#[test]
fn simulated_disk_full_and_cross_device_failures_preserve_sources() {
    for (errno, expected) in [
        (rustix::io::Errno::NOSPC, Failure::DiskFull),
        (rustix::io::Errno::XDEV, Failure::CrossDevice),
    ] {
        let f = fixture(1);
        let (op, token) = prepare(&f);
        let result = f
            .execute_with(token, |_| {}, |_, _| Err(super::recovery::failure(errno)))
            .unwrap();
        assert_eq!(result.items[0].failure, Some(expected));
        assert!(original(&op, 0).exists() && !destination(&op, 0).exists());
    }
}

#[test]
fn second_lease_fails_and_restoration_receipt_commits_with_its_terminal_timestamp() {
    let f = fixture(1);
    let lock = crate::scanner::open_folder(f.scope.root.parent().unwrap()).unwrap();
    assert!(
        rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_err()
    );
    let (op, token) = prepare(&f);
    f.execute(token, |_| {}).unwrap();
    let (_, token) = f.prepare_restore(&op.id, op.items[0].candidate_id).unwrap();
    let token = token.unwrap();
    f.execute(token, |current| {
        if current.items[0].status == Item::Restored {
            let saved = f.db.lock().unwrap().operation(&op.id).unwrap();
            assert!(saved.restores[0].completed_at.is_some());
            assert_eq!(saved.storage.restored, saved.storage.moved);
        }
    })
    .unwrap();
}

#[test]
fn persistent_journal_failure_blocks_restoration_retries_until_reconciliation() {
    let mut f = fixture(1);
    let (op, token) = prepare(&f);
    f.execute(token, |_| {}).unwrap();
    let (_, token) = f.prepare_restore(&op.id, op.items[0].candidate_id).unwrap();
    f.db.lock()
        .unwrap()
        .0
        .execute_batch(
            "CREATE TEMP TRIGGER fail_restore BEFORE UPDATE ON restore_operations
         WHEN json_extract(NEW.data,'$.status') IN ('restored','uncertain')
         BEGIN SELECT RAISE(ABORT,'simulated persistent write failure'); END;",
        )
        .unwrap();
    assert!(f.execute(token.unwrap(), |_| {}).is_err());
    assert!(original(&op, 0).exists());
    let saved = f.db.lock().unwrap().operation(&op.id).unwrap();
    assert_eq!(saved.restores[0].status, Item::IntentRecorded);
    assert!(f.prepare_restore(&op.id, op.items[0].candidate_id).is_err());
    f.restart().unwrap();
    let saved = f.db.lock().unwrap().operation(&op.id).unwrap();
    assert_eq!(saved.status, Status::RequiresReview);
    assert_eq!(saved.restores[0].status, Item::Uncertain);
    assert!(
        saved.items[0]
            .warnings
            .iter()
            .any(|s| s.contains("Original matching object"))
    );
    assert!(f.prepare_restore(&op.id, op.items[0].candidate_id).is_err());
}

#[test]
fn restore_attempt_is_selected_by_id_even_if_the_clock_moves_backwards() {
    let f = fixture(1);
    let (op, token) = prepare(&f);
    f.execute(token, |_| {}).unwrap();
    let (attempt, _) = f.prepare_restore(&op.id, op.items[0].candidate_id).unwrap();
    f.cancel(&attempt.restores[0].id).unwrap();
    f.db.lock().unwrap().0.execute(
        "UPDATE restore_operations SET created_at=?1,data=json_set(data,'$.createdAt',?1) WHERE id=?2",
        rusqlite::params![i64::MAX, attempt.restores[0].id],
    ).unwrap();
    let (next, token) = f.prepare_restore(&op.id, op.items[0].candidate_id).unwrap();
    let action = next.restores.last().unwrap().id.clone();
    let result = f.execute(token.unwrap(), |_| {}).unwrap();
    assert_eq!(result.restores[0].id, action);
    assert_eq!(result.restores[0].status, Item::Restored);
    assert_eq!(result.restores[1].status, Item::Cancelled);
}

#[test]
fn scanning_does_not_hold_the_journal_lock_during_progress() {
    let f = fixture(1);
    f.scan_with(&crate::scanner::Control::default(), |_| {
        assert!(f.db.try_lock().is_ok());
    })
    .unwrap();
}
