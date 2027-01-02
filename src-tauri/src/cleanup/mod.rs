//! Read-only plans are immutable observations. Lifecycle state belongs to the registry.
#[cfg(all(test, feature = "desktop", feature = "custom-protocol"))]
mod desktop_fixture;
#[cfg(test)]
mod executor;
mod journal;
mod model;
mod operation;
#[cfg(test)]
mod operation_tests;
#[cfg(test)]
mod recovery;
mod validate;
mod verification;
use crate::{
    model::{Candidate, Config},
    policy::Policy,
    storage::Store,
};
pub use model::*;
pub use operation::*;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use validate::Inspection;
pub use verification::*;

const LIFETIME: Duration = Duration::from_secs(300);
const MAX_PLANS: usize = 16;
const MAX_ENTRIES: usize = 500_000;
struct Record {
    plan: CleanupPlan,
    deadline: Instant,
    status: CleanupPlanStatus,
    reason: Option<String>,
}
impl Record {
    // Terminal states are sticky. Expiry and snapshot/policy validity take priority
    // over an observation or a user cancellation.
    fn transition(
        &mut self,
        db: &Store,
        event: Option<(CleanupPlanStatus, &str)>,
    ) -> Result<(), String> {
        use CleanupPlanStatus::*;
        if !matches!(self.status, Ready | Rejected) {
            return Ok(());
        }
        let next = if Instant::now() >= self.deadline || now() >= self.plan.expires_at {
            Some((Expired, "The five-minute preview has expired."))
        } else {
            match db.plan_revision(self.plan.scan_id)? {
                None => Some((Invalidated, "The scan was removed from history.")),
                Some(revision) if revision != self.plan.policy_revision => {
                    Some((Invalidated, "Scope or protection settings changed."))
                }
                _ => event,
            }
        };
        if let Some((status, reason)) = next {
            self.status = status;
            self.reason = Some(reason.into());
        }
        Ok(())
    }
    fn view(&self) -> PlanView {
        PlanView {
            status: self.status,
            reason: self.reason.clone(),
            plan: self.plan.clone(),
        }
    }
}
#[derive(Default)]
pub struct Planner {
    plans: Mutex<VecDeque<Record>>,
    gate: Mutex<()>,
    active: Mutex<Option<String>>,
    cancelled: AtomicBool,
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn plan_id() -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    format!(
        "plan-{}-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}
fn check_id(id: &str) -> Result<(), String> {
    if id.len() > 64
        || !id.starts_with("plan-")
        || !id[5..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
    {
        return Err("Invalid cleanup plan ID".into());
    }
    Ok(())
}
impl Planner {
    pub fn create(
        &self,
        db: &Mutex<Store>,
        mut request: PlanRequest,
        progress: impl Fn(PlanProgress),
    ) -> Result<PlanView, String> {
        request.validate()?;
        let _guard = self
            .gate
            .try_lock()
            .map_err(|_| "Another cleanup plan is being validated")?;
        let (revision, config, summary) = db.lock().unwrap().plan_source(request.scan_id)?;
        let mut seen = HashSet::new();
        request.candidate_ids.retain(|id| seen.insert(*id));
        let selected: HashMap<_, _> = summary
            .candidates
            .iter()
            .filter(|c| seen.contains(&c.id))
            .map(|c| (c.id, c))
            .collect();
        let id = plan_id();
        self.cancelled.store(false, Ordering::Relaxed);
        *self.active.lock().unwrap() = Some(id.clone());
        let created_at = now();
        let deadline = Instant::now() + LIFETIME;
        let plan = CleanupPlan {
            id,
            scan_id: request.scan_id,
            created_at,
            expires_at: created_at + LIFETIME.as_secs(),
            policy_revision: revision,
            candidate_ids: request.candidate_ids,
            approved_roots: vec![],
            items: vec![],
            estimate: CleanupEstimate::default(),
            warnings: vec![
                "Read-only preview. Files may change after validation. Recovery is an estimate."
                    .into(),
            ],
        };
        let result = self.build(db, plan, deadline, &config, &selected, progress);
        let mut active = self.active.lock().unwrap();
        *active = None;
        let mut record = result?;
        if self.cancelled.load(Ordering::Relaxed) {
            return Err("Validation cancelled".into());
        }
        let db = db.lock().unwrap();
        record.transition(&db, None)?;
        let mut plans = self.plans.lock().unwrap();
        let view = record.view();
        if plans.len() >= MAX_PLANS {
            plans.pop_front();
        }
        plans.push_back(record);
        Ok(view)
    }
    fn build(
        &self,
        db: &Mutex<Store>,
        mut plan: CleanupPlan,
        deadline: Instant,
        config: &Config,
        selected: &HashMap<usize, &Candidate>,
        progress: impl Fn(PlanProgress),
    ) -> Result<Record, String> {
        let mut inspection = Inspection {
            policy: Policy::new(config)?,
            config,
            cancelled: &self.cancelled,
            remaining: MAX_ENTRIES,
        };
        let report = |completed| {
            progress(PlanProgress {
                plan_id: plan.id.clone(),
                scan_id: plan.scan_id,
                completed,
                total: plan.candidate_ids.len(),
            })
        };
        report(0);
        for (index, id) in plan.candidate_ids.iter().copied().enumerate() {
            if self.cancelled.load(Ordering::Relaxed) {
                return Err("Validation cancelled".into());
            }
            let item = match selected.get(&id) {
                None => CleanupPlanItem {
                    observed_at: now(),
                    candidate_id: id,
                    path: None,
                    risk: None,
                    confidence: None,
                    restore: None,
                    warnings: vec![],
                    estimate: CleanupEstimate::default(),
                    result: ValidationResult::rejected(ValidationFailure::UnknownCandidate),
                },
                Some(c) => inspect_item(c, selected, &mut inspection),
            };
            if let ValidationResult::Validated { evidence } = &item.result {
                let binding = &evidence.identity;
                if !plan
                    .approved_roots
                    .iter()
                    .any(|root| root.path == binding.root)
                {
                    plan.approved_roots.push(ApprovedRoot {
                        path: binding.root.clone(),
                        identity: binding.root_identity,
                    });
                }
                plan.estimate.observed += item.estimate.observed;
                plan.estimate.recoverable += item.estimate.recoverable;
            }
            if let Some(candidate) = selected.get(&id) {
                self.observe(db, candidate, &item)?;
            }
            plan.items.push(item);
            report(index + 1);
        }
        let status = if plan
            .items
            .iter()
            .any(|i| matches!(i.result, ValidationResult::Validated { .. }))
        {
            CleanupPlanStatus::Ready
        } else {
            CleanupPlanStatus::Rejected
        };
        Ok(Record {
            plan,
            status,
            reason: None,
            deadline,
        })
    }
    fn observe(
        &self,
        db: &Mutex<Store>,
        candidate: &Candidate,
        item: &CleanupPlanItem,
    ) -> Result<(), String> {
        let db = db.lock().unwrap();
        let mut plans = self.plans.lock().unwrap();
        for record in plans
            .iter_mut()
            .filter(|old| old.status == CleanupPlanStatus::Ready)
        {
            if let Some(event) = contradiction(&record.plan, candidate, item) {
                record.transition(&db, Some(event))?;
            }
        }
        Ok(())
    }
    fn inspect<T>(
        &self,
        db: &Mutex<Store>,
        id: &str,
        event: Option<(CleanupPlanStatus, &str)>,
        read: impl FnOnce(&Record) -> T,
    ) -> Result<T, String> {
        check_id(id)?;
        let db = db.lock().unwrap();
        let mut plans = self.plans.lock().unwrap();
        let record = plans
            .iter_mut()
            .find(|r| r.plan.id == id)
            .ok_or("Unknown cleanup plan")?;
        record.transition(&db, event)?;
        Ok(read(record))
    }
    pub fn get(&self, db: &Mutex<Store>, id: &str) -> Result<PlanView, String> {
        self.inspect(db, id, None, Record::view)
    }
    pub fn location(
        &self,
        db: &Mutex<Store>,
        id: &str,
        candidate_id: usize,
    ) -> Result<String, String> {
        let _gate = self
            .gate
            .try_lock()
            .map_err(|_| "Wait for validation to finish")?;
        let view = self.get(db, id)?;
        let stale = "Validate this candidate again before opening it.";
        if view.status != CleanupPlanStatus::Ready {
            return Err(stale.into());
        }
        let item = view
            .plan
            .items
            .iter()
            .find(|item| item.candidate_id == candidate_id)
            .ok_or(stale)?;
        if !matches!(item.result, ValidationResult::Validated { .. }) {
            return Err(stale.into());
        }
        let (_, config, summary) = db.lock().unwrap().plan_source(view.plan.scan_id)?;
        let candidate = summary
            .candidates
            .iter()
            .find(|c| c.id == candidate_id)
            .ok_or(stale)?;
        let mut inspection = Inspection {
            policy: Policy::new(&config)?,
            config: &config,
            cancelled: &AtomicBool::new(false),
            remaining: MAX_ENTRIES,
        };
        let fresh = inspect_item(
            candidate,
            &HashMap::from([(candidate_id, candidate)]),
            &mut inspection,
        );
        self.observe(db, candidate, &fresh)?;
        if let ValidationResult::Rejected { reason, .. } = fresh.result {
            return Err(reason);
        }
        if self.status(db, id)?.status != CleanupPlanStatus::Ready {
            return Err(stale.into());
        }
        Ok(candidate.path.clone())
    }
    pub fn status(&self, db: &Mutex<Store>, id: &str) -> Result<PlanState, String> {
        self.inspect(db, id, None, |r| PlanState {
            status: r.status,
            reason: r.reason.clone(),
        })
    }
    pub fn cancel(&self, db: &Mutex<Store>, id: &str) -> Result<CleanupPlanStatus, String> {
        check_id(id)?;
        let active = self.active.lock().unwrap();
        if active.as_deref() == Some(id) {
            self.cancelled.store(true, Ordering::Relaxed);
            return Ok(CleanupPlanStatus::Cancelled);
        }
        self.inspect(
            db,
            id,
            Some((CleanupPlanStatus::Cancelled, "The preview was cancelled.")),
            |r| r.status,
        )
    }
}

fn inspect_item(
    c: &Candidate,
    selected: &HashMap<usize, &Candidate>,
    inspection: &mut Inspection<'_>,
) -> CleanupPlanItem {
    let path = Path::new(&c.path);
    let overlap = selected.values().any(|other| {
        other.id != c.id
            && (path.starts_with(&other.path) || Path::new(&other.path).starts_with(path))
    });
    let mut warnings = c.protection.clone();
    warnings.push(c.reason.clone());
    if c.confidence == "Medium" || c.risk == CleanupRisk::Review {
        warnings.push("Review local changes and restoration requirements.".into())
    }
    let result = if overlap {
        Err(ValidationFailure::Overlap)
    } else {
        inspection.validate(c)
    };
    let (result, estimate) = match result {
        Ok(evidence) => {
            let estimate = CleanupEstimate {
                observed: evidence.size,
                recoverable: evidence.size,
            };
            (
                ValidationResult::Validated {
                    evidence: Box::new(evidence),
                },
                estimate,
            )
        }
        Err(failure) => (
            ValidationResult::rejected(failure),
            CleanupEstimate::default(),
        ),
    };
    CleanupPlanItem {
        observed_at: now(),
        candidate_id: c.id,
        path: Some(c.path.clone()),
        risk: Some(c.risk),
        confidence: Some(c.confidence.clone()),
        restore: Some(c.restore.clone()),
        warnings,
        estimate,
        result,
    }
}
fn contradiction(
    old: &CleanupPlan,
    candidate: &Candidate,
    item: &CleanupPlanItem,
) -> Option<(CleanupPlanStatus, &'static str)> {
    use CleanupPlanStatus::{Invalidated, Unverifiable};
    use ValidationFailure as Failure;
    for prior in &old.items {
        let ValidationResult::Validated { evidence: before } = &prior.result else {
            continue;
        };
        let same_root = candidate
            .identity
            .as_ref()
            .is_some_and(|b| b.root == before.identity.root && b.grant == before.identity.grant);
        let same_project = candidate
            .classification
            .as_ref()
            .is_some_and(|p| p.path == before.project.path);
        if let ValidationResult::Validated { evidence: after } = &item.result
            && same_project
            && (before.project.markers != after.project.markers
                || !before.project.identity.same_object(after.project.identity))
        {
            return Some((Invalidated, Failure::ProjectChanged.reason()));
        }
        if let ValidationResult::Rejected { failure, .. } = item.result
            && ((failure == Failure::RootChanged && same_root)
                || (failure == Failure::ProjectChanged && same_project))
        {
            return Some((Invalidated, failure.reason()));
        }
        if prior.path != item.path {
            continue;
        }
        match &item.result {
            ValidationResult::Rejected { failure, .. } if failure.changed() => {
                return Some((Invalidated, failure.reason()));
            }
            ValidationResult::Rejected {
                failure:
                    failure @ (Failure::Incomplete
                    | Failure::Unreadable
                    | Failure::LegacySnapshot
                    | Failure::BudgetExceeded
                    | Failure::DirectoryLimit),
                ..
            } => return Some((Unverifiable, failure.reason())),
            ValidationResult::Validated { evidence: after }
                if before.fingerprint != after.fingerprint
                    || before.identity.grant != after.identity.grant =>
            {
                return Some((Invalidated, Failure::DescendantChanged.reason()));
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expired_records_cannot_be_reactivated() {
        let db = Store::open(Path::new(":memory:")).unwrap();
        let mut record = Record {
            plan: CleanupPlan {
                id: "plan-1-1".into(),
                scan_id: 1,
                created_at: now(),
                expires_at: now() + 300,
                policy_revision: 1,
                candidate_ids: vec![1],
                approved_roots: vec![],
                items: vec![],
                estimate: CleanupEstimate::default(),
                warnings: vec![],
            },
            deadline: Instant::now(),
            status: CleanupPlanStatus::Ready,
            reason: None,
        };
        record.transition(&db, None).unwrap();
        assert_eq!(record.status, CleanupPlanStatus::Expired);
        record.deadline = Instant::now() + LIFETIME;
        record.transition(&db, None).unwrap();
        assert_eq!(record.status, CleanupPlanStatus::Expired);
    }

    #[test]
    fn expired_location_cannot_launch_even_with_unchanged_evidence() {
        let fixture = executor::Fixture::seeded(1).unwrap();
        let scan = fixture.scan().unwrap();
        let id = fixture
            .db
            .lock()
            .unwrap()
            .summary(Some(scan))
            .unwrap()
            .unwrap()
            .candidates[0]
            .id;
        let planner = Planner::default();
        let view = planner
            .create(
                &fixture.db,
                PlanRequest {
                    scan_id: scan,
                    candidate_ids: vec![id],
                },
                |_| {},
            )
            .unwrap();
        planner.plans.lock().unwrap()[0].deadline = Instant::now();
        assert!(planner.location(&fixture.db, &view.plan.id, id).is_err());
    }

    #[test]
    fn entry_budget_failure_cannot_produce_partial_evidence() {
        use crate::scanner::{self, Control};
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("Cargo.toml"), "fixture").unwrap();
        std::fs::create_dir_all(root.join("target/debug")).unwrap();
        std::fs::write(root.join("target/debug/file"), "fixture").unwrap();
        let config = Config::for_root(root).unwrap();
        let report = scanner::scan(&config, &Control::default(), |_| {}).unwrap();
        let mut inspection = Inspection {
            policy: Policy::new(&config).unwrap(),
            config: &config,
            cancelled: &AtomicBool::new(false),
            remaining: 1,
        };
        assert_eq!(
            inspection
                .validate(&report.summary.candidates[0])
                .unwrap_err(),
            ValidationFailure::BudgetExceeded
        );
    }
}
