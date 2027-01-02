//! This module is compiled only into unit tests. It can own a newly created
//! fixture, but cannot accept paths, renderer events or an existing database.
use super::{
    CleanupConfirmation, CleanupOperation, CleanupOperationItem, CleanupOperationStatus as Status,
    CleanupPlanStatus, ItemExecutionStatus as Item, MAX_ENTRIES, OperationFailure as Failure,
    OperationStorage, PlanRequest, PlanView, Planner, RestoreOperation, ValidationResult, now,
    plan_id,
    recovery::{self, Scope},
    validate::Inspection,
};
use crate::{
    model::{Config, Risk},
    policy::Policy,
    scanner,
    storage::{ConfigChange, Store},
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
    time::Instant,
};

type Result<T> = std::result::Result<T, String>;

struct Pending {
    confirmation: CleanupConfirmation,
    action_id: String,
    expires: Instant,
    restore: bool,
}

#[derive(Default)]
pub(super) struct Engine {
    // A single, non-reentrant lease covers scanning, planning, settings and moves.
    gate: Mutex<()>,
    pending: Mutex<Option<Pending>>,
    active: Mutex<Option<String>>,
    cancelled: AtomicBool,
    planner: Planner,
}

pub(super) struct Fixture {
    pub scope: Scope,
    pub db: Mutex<Store>,
    engine: Engine,
    targets: HashMap<String, crate::identity::Identity>,
}

fn digest(op: &CleanupOperation) -> Result<[u8; 32]> {
    // The journal orders attempts by time and ID. The clock can move backwards
    // between attempts, so hash that same order even before the first reload.
    let mut ordered = op.clone();
    ordered.restores.sort_unstable_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(Sha256::digest(serde_json::to_vec(&ordered).map_err(|e| e.to_string())?).into())
}

impl Fixture {
    pub fn seeded(count: usize) -> Result<Self> {
        let scope = Scope::new()?;
        let mut targets = HashMap::new();
        for i in 0..count {
            let project = scope.root.join(format!("project-{i}"));
            let target = project.join("target");
            std::fs::create_dir_all(target.join("debug")).map_err(|e| e.to_string())?;
            for (name, data) in [
                ("Cargo.toml", "[package]"),
                (
                    "target/CACHEDIR.TAG",
                    "Signature: 8a477f597d28d172789f06886806bc55",
                ),
                ("target/debug/object", "generated"),
                ("source.rs", "unrelated"),
            ] {
                std::fs::write(project.join(name), data).map_err(|e| e.to_string())?;
            }
            let fd = scanner::open_folder(&target).map_err(|e| e.to_string())?;
            let stat = rustix::fs::fstat(&fd).map_err(|e| e.to_string())?;
            targets.insert(
                target.display().to_string(),
                crate::identity::Identity::from(&stat),
            );
        }
        let mut db = Store::open(&scope.database())?;
        db.update_config(
            0,
            ConfigChange::Approve(vec![scope.root.display().to_string()]),
        )?;
        Ok(Self {
            scope,
            db: Mutex::new(db),
            engine: Engine::default(),
            targets,
        })
    }

    pub fn restart(&mut self) -> Result<()> {
        let mut db = Store::open(&self.scope.database())?;
        db.reconcile(&self.scope)?;
        self.db = Mutex::new(db);
        self.engine = Engine::default();
        Ok(())
    }

    fn lease(&self) -> Result<MutexGuard<'_, ()>> {
        self.engine
            .gate
            .try_lock()
            .map_err(|_| "Fixture operation already active".into())
    }

    pub fn change(&self, change: ConfigChange) -> Result<Config> {
        let _lease = self.lease()?;
        let path = match &change {
            ConfigChange::SetPolicy { path, .. } | ConfigChange::RemovePolicy { path, .. } => {
                Some(path)
            }
            ConfigChange::IncludeEnvironment(location) => Some(&location.path),
            ConfigChange::ScanSettings { .. } | ConfigChange::Theme(_) => None,
            _ => return Err("Unsupported fixture configuration".into()),
        };
        if path.is_some_and(|p| {
            !Path::new(p).starts_with(&self.scope.root)
                || Path::new(p)
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
        }) {
            return Err("Outside the fixture workspace".into());
        }
        let mut db = self.db.lock().unwrap();
        let generation = db.config()?.generation;
        db.update_config(generation, change)
    }

    pub fn scan(&self) -> Result<i64> {
        self.scan_with(&scanner::Control::default(), |_| {})
    }

    pub fn scan_with(
        &self,
        control: &scanner::Control,
        progress: impl Fn(scanner::Progress) + Sync,
    ) -> Result<i64> {
        let _lease = self.lease()?;
        let config = self.db.lock().unwrap().config()?;
        if config.roots != [self.scope.root.display().to_string()] {
            return Err("Only the original fixture can be scanned".into());
        }
        let report = scanner::scan(&config, control, progress)?;
        Ok(self.db.lock().unwrap().save_scan(report)?.id)
    }

    pub fn plan(&self, scan_id: i64, candidate_ids: Vec<usize>) -> Result<PlanView> {
        self.plan_with(
            PlanRequest {
                scan_id,
                candidate_ids,
            },
            |_| {},
        )
    }

    pub fn plan_with(
        &self,
        request: PlanRequest,
        progress: impl Fn(super::PlanProgress),
    ) -> Result<PlanView> {
        let _lease = self.lease()?;
        self.engine.planner.create(&self.db, request, progress)
    }

    pub fn view(&self, id: &str) -> Result<PlanView> {
        self.engine.planner.get(&self.db, id)
    }

    #[cfg(all(feature = "desktop", feature = "custom-protocol"))]
    pub fn reopen(&self) -> Result<()> {
        let _lease = self.lease()?;
        if self.engine.pending.lock().unwrap().is_some() {
            return Err("A confirmation is pending".into());
        }
        let mut db = Store::open(&self.scope.database())?;
        db.reconcile(&self.scope)?;
        *self.db.lock().unwrap() = db;
        self.engine.planner.plans.lock().unwrap().clear();
        Ok(())
    }

    pub fn expire_confirmation(&self) {
        self.engine
            .pending
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .expires = Instant::now();
    }

    pub fn cancel_plan(&self, id: &str) -> Result<()> {
        self.engine.planner.cancel(&self.db, id)?;
        Ok(())
    }

    pub fn expire_plan(&self, id: &str) {
        let mut plans = self.engine.planner.plans.lock().unwrap();
        plans.iter_mut().find(|r| r.plan.id == id).unwrap().deadline = Instant::now();
    }

    fn persist(&self, op: &CleanupOperation) -> Result<()> {
        self.db.lock().unwrap().record(op)
    }

    fn issue(&self, op: &CleanupOperation, restore: bool) -> Result<CleanupConfirmation> {
        let mut nonce = [0; 32];
        if rustix::rand::getrandom(&mut nonce, rustix::rand::GetRandomFlags::empty())
            .map_err(|e| e.to_string())?
            != nonce.len()
        {
            return Err("Incomplete confirmation nonce".into());
        }
        let confirmation = CleanupConfirmation {
            operation_id: op.id.clone(),
            digest: digest(op)?,
            nonce,
        };
        *self.engine.pending.lock().unwrap() = Some(Pending {
            action_id: if restore {
                op.restores.last().unwrap().id.clone()
            } else {
                op.id.clone()
            },
            confirmation: CleanupConfirmation {
                operation_id: op.id.clone(),
                digest: confirmation.digest,
                nonce,
            },
            expires: Instant::now() + Duration::from_secs(60),
            restore,
        });
        Ok(confirmation)
    }

    pub fn prepare(
        &self,
        plan_id: &str,
    ) -> Result<(CleanupOperation, Option<CleanupConfirmation>)> {
        let _lease = self.lease()?;
        if self.engine.pending.lock().unwrap().is_some() {
            return Err("A confirmation is pending".into());
        }
        self.engine.cancelled.store(false, Ordering::Release);
        let view = self.view(plan_id)?;
        if !matches!(
            view.status,
            CleanupPlanStatus::Ready | CleanupPlanStatus::Rejected
        ) {
            return Err("The plan is no longer current".into());
        }
        let plan = view.plan;
        let id = format!("cleanup-{}", super::plan_id());
        let summary = self
            .db
            .lock()
            .unwrap()
            .summary(Some(plan.scan_id))?
            .ok_or("Missing scan")?;
        let mut op = CleanupOperation {
            id,
            plan_id: plan.id,
            scan_id: plan.scan_id,
            candidate_ids: plan.candidate_ids,
            policy_revision: plan.policy_revision,
            created_at: now(),
            completed_at: None,
            status: Status::Created,
            storage: OperationStorage::default(),
            warnings: vec![
                "Fixture quarantine retains disk space.".into(),
                "Recovery requires an unchanged object and a vacant original path.".into(),
            ],
            items: vec![],
            restores: vec![],
        };
        for item in plan.items {
            let (evidence, failure) = match item.result {
                ValidationResult::Rejected { failure, .. } => {
                    (None, Some(Failure::Validation(failure)))
                }
                ValidationResult::Validated { evidence } => {
                    let supported = evidence.project.rule == "cargo.target"
                        && item.risk == Some(Risk::Low)
                        && item.confidence.as_deref() == Some("High");
                    (Some(evidence), (!supported).then_some(Failure::Unsupported))
                }
            };
            let candidate = summary
                .candidates
                .iter()
                .find(|c| c.id == item.candidate_id);
            let eligible = failure.is_none();
            let mut estimate = item.estimate;
            if let Some(candidate) = candidate {
                estimate.observed = candidate.size;
            }
            op.storage.observed += estimate.observed;
            if eligible {
                op.storage.estimated_recoverable += item.estimate.recoverable;
            }
            op.items.push(CleanupOperationItem {
                candidate_id: item.candidate_id,
                path: item.path,
                risk: item.risk,
                observed_at: item.observed_at,
                project: candidate.and_then(|c| c.classification.as_ref().map(|p| p.path.clone())),
                destination: eligible.then(|| self.scope.destination(&op.id, item.candidate_id)),
                estimate,
                evidence,
                warnings: item.warnings,
                status: if eligible {
                    Item::Pending
                } else {
                    Item::Rejected
                },
                failure,
                recovery: None,
            });
        }
        self.persist(&op)?;
        for index in 0..op.items.len() {
            if op.items[index].status != Item::Pending {
                continue;
            }
            if let Err(error) = self.validate(&op, index, None) {
                op.items[index].status = Item::Rejected;
                op.items[index].failure = Some(error);
            }
            op.items[index].observed_at = now();
        }
        if op.items.iter().any(|item| item.status == Item::Rejected) {
            op.status = Status::Failed;
            op.storage.estimated_recoverable = Default::default();
            op.completed_at = Some(now());
            for item in &mut op.items {
                if item.status == Item::Pending {
                    item.status = Item::Cancelled;
                }
            }
            self.persist(&op)?;
            return Ok((op, None));
        }
        op.status = Status::AwaitingConfirmation;
        self.persist(&op)?;
        let confirmation = self.issue(&op, false)?;
        Ok((op, Some(confirmation)))
    }

    pub fn prepare_restore(
        &self,
        id: &str,
        candidate_id: usize,
    ) -> Result<(CleanupOperation, Option<CleanupConfirmation>)> {
        let _lease = self.lease()?;
        if self.engine.pending.lock().unwrap().is_some() {
            return Err("A confirmation is pending".into());
        }
        let db = self.db.lock().unwrap();
        let mut op = db.operation(id)?;
        if !matches!(op.status, Status::Completed | Status::PartiallyCompleted)
            || op
                .restores
                .iter()
                .any(|r| r.completed_at.is_none() || r.status == Item::Uncertain)
        {
            return Err("Operation requires review".into());
        }
        let item = op
            .items
            .iter()
            .find(|i| i.candidate_id == candidate_id && i.status == Item::Moved)
            .ok_or("Select an available recovery record")?;
        let receipt = item.recovery.as_ref().ok_or("Missing recovery record")?;
        op.restores.push(RestoreOperation {
            id: format!("restore-{}", plan_id()),
            operation_id: op.id.clone(),
            candidate_id,
            original_path: item.path.clone().ok_or("Missing original path")?,
            recovery_path: receipt.path.clone(),
            policy_revision: db.policy_revision()?,
            created_at: now(),
            completed_at: None,
            status: Item::Pending,
            failure: None,
        });
        drop(db);
        self.engine.cancelled.store(false, Ordering::Release);
        let attempt = op.restores.len() - 1;
        let index = op
            .items
            .iter()
            .position(|item| item.candidate_id == candidate_id)
            .unwrap();
        if let Err(error) = self.validate(&op, index, Some(attempt)) {
            failed(&mut op, index, Some(attempt), error, false);
            op.restores[attempt].completed_at = Some(now());
            self.persist(&op)?;
            return Ok((op, None));
        }
        self.persist(&op)?;
        let confirmation = self.issue(&op, true)?;
        Ok((op, Some(confirmation)))
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        let active = self.engine.active.lock().unwrap();
        if active.as_deref() == Some(id) {
            self.engine.cancelled.store(true, Ordering::Release);
            return Ok(());
        }
        drop(active);
        let _lease = self.lease()?;
        let mut pending = self.engine.pending.lock().unwrap();
        if pending.as_ref().is_none_or(|p| p.action_id != id) {
            return Err("No matching operation".into());
        }
        let request = pending.take().unwrap();
        let mut op = self
            .db
            .lock()
            .unwrap()
            .operation(&request.confirmation.operation_id)?;
        if request.restore {
            let restore = op
                .restores
                .iter_mut()
                .find(|r| r.id == request.action_id)
                .ok_or("Missing restoration record")?;
            restore.status = Item::Cancelled;
            restore.completed_at = Some(now());
        } else {
            finish(&mut op);
        }
        self.persist(&op)
    }

    pub fn execute(
        &self,
        confirmation: CleanupConfirmation,
        progress: impl Fn(&CleanupOperation),
    ) -> Result<CleanupOperation> {
        self.execute_with(confirmation, progress, |endpoints, restoring| {
            endpoints.move_one(restoring)
        })
    }

    pub fn execute_with(
        &self,
        confirmation: CleanupConfirmation,
        progress: impl Fn(&CleanupOperation),
        rename: impl Fn(&recovery::Endpoints, bool) -> std::result::Result<(), Failure>,
    ) -> Result<CleanupOperation> {
        let _lease = self.lease()?;
        let mut pending = self.engine.pending.lock().unwrap();
        let expected = pending.as_ref().ok_or("No pending confirmation")?;
        if expected.confirmation != confirmation {
            return Err("Invalid confirmation".into());
        }
        let expected = pending.take().unwrap();
        drop(pending);
        let mut op = self
            .db
            .lock()
            .unwrap()
            .operation(&confirmation.operation_id)?;
        let restore = if expected.restore {
            Some(
                op.restores
                    .iter()
                    .position(|r| r.id == expected.action_id)
                    .ok_or("Missing restoration record")?,
            )
        } else {
            None
        };
        let changed = digest(&op)? != confirmation.digest;
        if changed || Instant::now() >= expected.expires {
            if changed {
                op.status = Status::RequiresReview;
            }
            op.warnings
                .push("The confirmation is no longer valid.".into());
            op.completed_at.get_or_insert_with(now);
            if let Some(index) = restore {
                let attempt = &mut op.restores[index];
                attempt.status = Item::Failed;
                attempt.failure = Some(Failure::StalePlan);
                attempt.completed_at = Some(now());
            } else {
                for item in &mut op.items {
                    if item.status == Item::Pending {
                        item.status = Item::Cancelled;
                    }
                }
                if !changed {
                    op.status = Status::Cancelled;
                }
            }
            self.persist(&op)?;
            return Err("Confirmation is stale. Manual review required.".into());
        }
        self.engine.cancelled.store(false, Ordering::Release);
        *self.engine.active.lock().unwrap() = Some(expected.action_id);
        let result = self.run(&mut op, restore, expected.expires, &progress, &rename);
        *self.engine.active.lock().unwrap() = None;
        if let Err(error) = result {
            // A failed result commit leaves only the intent on disk. Reconcile
            // before exposing more work, and never retry the filesystem call.
            self.db.lock().unwrap().reconcile(&self.scope)?;
            return Err(error);
        }
        Ok(op)
    }

    fn run(
        &self,
        op: &mut CleanupOperation,
        restore: Option<usize>,
        deadline: Instant,
        progress: &impl Fn(&CleanupOperation),
        rename: &impl Fn(&recovery::Endpoints, bool) -> std::result::Result<(), Failure>,
    ) -> Result<()> {
        let restoring = restore.is_some();
        if !restoring {
            op.storage.free_before = self.scope.available();
            op.status = Status::Validating;
        }
        for index in 0..op.items.len() {
            if restore
                .is_some_and(|id| op.restores[id].candidate_id != op.items[index].candidate_id)
            {
                continue;
            }
            if self.engine.cancelled.load(Ordering::Acquire) {
                break;
            }
            if let Some(attempt) = restore {
                op.restores[attempt].status = Item::Validating;
            } else {
                op.items[index].status = Item::Validating;
                op.status = Status::Validating;
            }
            self.persist(op)?;
            progress(op);
            if self.engine.cancelled.load(Ordering::Acquire) {
                break;
            }
            let result = self.validate(op, index, restore);
            if let Err(error) = result {
                if self.engine.cancelled.load(Ordering::Acquire) {
                    break;
                }
                failed(op, index, restore, error, false);
                continue;
            }
            if !restoring {
                op.items[index].observed_at = now();
            }
            if let Some(attempt) = restore {
                op.restores[attempt].status = Item::IntentRecorded;
            } else {
                op.items[index].status = Item::IntentRecorded;
                op.status = Status::Executing;
            }
            self.persist(op)?;
            progress(op);
            if self.engine.cancelled.load(Ordering::Acquire) {
                if !restoring {
                    op.items[index].status = Item::Cancelled;
                }
                break;
            }
            // Recheck after the durable write. Only the private fixture can
            // supply endpoints. A competing external writer is unsupported.
            let (checked, config) = match self.validate(op, index, restore) {
                Ok(pair) => pair,
                Err(error) => {
                    if self.engine.cancelled.load(Ordering::Acquire) {
                        if !restoring {
                            op.items[index].status = Item::Cancelled;
                        }
                        break;
                    }
                    failed(op, index, restore, error, false);
                    continue;
                }
            };
            if !restoring {
                op.items[index].observed_at = now();
            }
            if self.engine.cancelled.load(Ordering::Acquire) {
                if !restoring {
                    op.items[index].status = Item::Cancelled;
                }
                break;
            }
            if Instant::now() >= deadline {
                failed(op, index, restore, Failure::StalePlan, false);
                break;
            }
            if let Err(error) = rename(&checked, restoring) {
                let uncertain = matches!(error, Failure::Filesystem(_));
                failed(op, index, restore, error, uncertain);
                if uncertain {
                    break;
                }
                continue;
            }
            let item = &mut op.items[index];
            let evidence = item.evidence.as_ref().unwrap();
            let identity = match checked.verify_move(&config, evidence, restoring) {
                Ok(identity) => identity,
                Err(error) => {
                    failed(op, index, restore, error, true);
                    break;
                }
            };
            if restoring {
                item.status = Item::Restored;
                item.recovery.as_mut().unwrap().restored_at = Some(now());
                op.storage.retained = op.storage.retained.minus(evidence.size);
                op.storage.restored += evidence.size;
                let attempt = &mut op.restores[restore.ok_or("Missing restoration attempt")?];
                attempt.status = Item::Restored;
                attempt.completed_at = Some(now());
            } else {
                item.status = Item::Moved;
                item.recovery = Some(recovery::receipt(
                    item.destination.clone().unwrap(),
                    identity,
                ));
                op.storage.moved += evidence.size;
                op.storage.retained += evidence.size;
            }
            self.persist(op)?;
            progress(op);
        }
        if let Some(attempt) = restore {
            let attempt = &mut op.restores[attempt];
            if matches!(
                attempt.status,
                Item::Pending | Item::Validating | Item::IntentRecorded
            ) {
                attempt.status = Item::Cancelled;
            }
            attempt.completed_at.get_or_insert_with(now);
        } else {
            op.storage.free_after = self.scope.available();
            finish(op);
        }
        self.persist(op)?;
        progress(op);
        Ok(())
    }

    fn validate(
        &self,
        op: &CleanupOperation,
        index: usize,
        restore: Option<usize>,
    ) -> std::result::Result<(recovery::Endpoints, Config), Failure> {
        let item = &op.items[index];
        let evidence = item.evidence.as_ref().ok_or(Failure::Unsupported)?;
        let original = item.path.as_deref().ok_or(Failure::OutsideFixture)?;
        if item.risk != Some(Risk::Low)
            || evidence.files != 2
            || evidence.directories != 2
            || !self
                .targets
                .get(original)
                .is_some_and(|target| target.same_object(evidence.identity.object))
            || Path::new(original) != self.scope.root.join(&evidence.identity.relative)
            || item.destination.as_deref()
                != Some(&self.scope.destination(&op.id, item.candidate_id))
        {
            return Err(Failure::OutsideFixture);
        }
        let mut current = None;
        let config = if let Some(attempt) = restore {
            let db = self.db.lock().unwrap();
            let attempt = &op.restores[attempt];
            if db.policy_revision().map_err(Failure::Filesystem)? != attempt.policy_revision {
                return Err(Failure::PolicyChanged);
            }
            db.config().map_err(Failure::Filesystem)?
        } else {
            let view = self
                .engine
                .planner
                .get(&self.db, &op.plan_id)
                .map_err(|_| Failure::StalePlan)?;
            if view.status != CleanupPlanStatus::Ready
                || view.plan.scan_id != op.scan_id
                || view.plan.candidate_ids != op.candidate_ids
                || view.plan.policy_revision != op.policy_revision
            {
                return Err(Failure::StalePlan);
            }
            let (revision, config, summary) = self
                .db
                .lock()
                .unwrap()
                .plan_source(op.scan_id)
                .map_err(|_| Failure::StalePlan)?;
            if revision != op.policy_revision {
                return Err(Failure::PolicyChanged);
            }
            current = summary
                .candidates
                .into_iter()
                .find(|c| c.id == item.candidate_id);
            config
        };
        let mut inspection = Inspection {
            policy: Policy::new(&config).map_err(|_| Failure::PolicyChanged)?,
            config: &config,
            cancelled: &self.engine.cancelled,
            remaining: MAX_ENTRIES,
        };
        if restore.is_some() {
            inspection
                .project_context(&evidence.project, Path::new(original), &evidence.identity)
                .map_err(Failure::Validation)?;
            let receipt = item.recovery.as_ref().ok_or(Failure::IdentityChanged)?;
            if receipt.restored_at.is_some() || Some(&receipt.path) != item.destination.as_ref() {
                return Err(Failure::IdentityChanged);
            }
        } else {
            let candidate = current.as_ref().ok_or(Failure::StalePlan)?;
            if candidate.path != original
                || candidate.risk != Risk::Low
                || candidate.confidence != "High"
                || candidate.rule != "cargo.target"
            {
                return Err(Failure::Unsupported);
            }
            let fresh = inspection
                .validate(candidate)
                .map_err(Failure::Validation)?;
            if fresh.fingerprint != evidence.fingerprint
                || fresh.project != evidence.project
                || fresh.identity.object != evidence.identity.object
                || fresh.identity.grant != evidence.identity.grant
            {
                return Err(Failure::IdentityChanged);
            }
        }
        let endpoints = self
            .scope
            .endpoints(&config, evidence, &op.id, item.candidate_id)?;
        endpoints.verify(&mut inspection, evidence, item.recovery.as_ref())?;
        Ok((endpoints, config))
    }
}

fn failed(
    op: &mut CleanupOperation,
    index: usize,
    restore: Option<usize>,
    error: Failure,
    uncertain: bool,
) {
    let status = if uncertain {
        Item::Uncertain
    } else {
        Item::Failed
    };
    if let Some(attempt) = restore {
        let restore = &mut op.restores[attempt];
        restore.status = status;
        restore.failure = Some(error.clone());
    }
    if restore.is_none() || uncertain {
        op.items[index].status = status;
        op.items[index].failure = Some(error);
    }
    if uncertain {
        op.status = Status::RequiresReview;
    }
}

pub(super) fn finish(op: &mut CleanupOperation) {
    for item in &mut op.items {
        if matches!(item.status, Item::Pending | Item::Validating) {
            item.status = Item::Cancelled;
        }
    }
    let moved = op.items.iter().filter(|i| i.status == Item::Moved).count();
    op.status = if op.items.iter().any(|i| i.status == Item::Uncertain) {
        Status::RequiresReview
    } else if moved == op.items.len() {
        Status::Completed
    } else if moved > 0 {
        Status::PartiallyCompleted
    } else if op.items.iter().any(|i| i.status == Item::Failed) {
        Status::Failed
    } else {
        Status::Cancelled
    };
    op.completed_at = Some(now());
}
