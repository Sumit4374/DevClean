//! Compare saved observations. Candidate IDs are local to one scan.
use super::{PlanRequest, ValidationFailure};
use crate::{model::*, policy::Policy, storage::Store};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub previous_scan: i64,
    pub current_scan: i64,
    pub previous: Size,
    pub current: Option<Size>,
    pub reduction: Option<Size>,
    pub items: Vec<Change>,
    pub volumes: Vec<Volume>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub path: String,
    pub previous: Size,
    pub current: Option<Size>,
    pub status: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Volume {
    pub root: String,
    pub previous: u64,
    pub current: u64,
}

impl Store {
    pub fn compare_cleanup(
        &self,
        request: PlanRequest,
        current_scan: i64,
    ) -> Result<Comparison, String> {
        request.validate()?;
        if current_scan <= request.scan_id || current_scan > 9_007_199_254_740_991 {
            return Err("Choose a newer saved scan for verification.".into());
        }
        let tx = self.0.unchecked_transaction().map_err(|e| e.to_string())?;
        let config = self.config()?;
        let read = |id| {
            self.summary(Some(id))?.ok_or_else(|| {
                "A scan was pruned. Retain at least two scans and start again.".to_string()
            })
        };
        let previous = read(request.scan_id)?;
        let current = read(current_scan)?;
        let scope = Policy::new(&config)?.scope()?;
        let before = previous
            .observation
            .as_ref()
            .ok_or("This older scan lacks verification data. Start with a fresh scan.")?;
        let after = current
            .observation
            .as_ref()
            .ok_or("This scan lacks verification data. Scan again.")?;
        if before.scope != scope || after.scope != scope {
            return Err(
                "Scan roots, approvals or protection settings changed. Start a new comparison."
                    .into(),
            );
        }

        let ids: HashSet<_> = request.candidate_ids.into_iter().collect();
        let selected: Vec<_> = previous
            .candidates
            .iter()
            .filter(|item| ids.contains(&item.id))
            .collect();
        if selected.len() != ids.len() || selected.iter().any(|item| item.plan_issue.is_some()) {
            return Err("Select eligible candidates from the previous scan.".into());
        }
        let mut roots = HashSet::new();
        let mut paths = HashSet::new();
        for item in &selected {
            let path = Path::new(&item.path);
            if !paths.insert(&item.path)
                || selected
                    .iter()
                    .any(|other| other.id != item.id && path.starts_with(&other.path))
            {
                return Err(ValidationFailure::Overlap.reason().into());
            }
            let binding = item.identity.as_ref().ok_or("Missing candidate identity")?;
            roots.insert(&binding.root);
        }

        // A directory can remain on disk after its classification markers disappear.
        // Fetch all selected paths in a single pass through the newer scan's node index.
        let names = serde_json::to_string(&paths).map_err(|e| e.to_string())?;
        let nodes = self.verification_nodes(current_scan, &names)?;
        tx.commit().map_err(|e| e.to_string())?;
        let candidates: HashMap<_, _> = current
            .candidates
            .iter()
            .map(|item| (&item.path, item))
            .collect();
        let incomplete = after.partial || current.skipped > 0 || current.limited > 0;
        let mut total = Size::default();
        let mut observed = Size::default();
        let mut complete = true;
        let mut items = Vec::with_capacity(selected.len());
        for item in selected {
            let node = nodes.get(&item.path);
            let candidate = candidates.get(&item.path);
            let (status, size) = match (node, candidate) {
                (Some(node), Some(new)) if !node.partial && new.plan_issue.is_none() => {
                    // Root timestamps may change when an unrelated sibling is created.
                    let same = item.identity.as_ref().map(|b| b.object)
                        == new.identity.as_ref().map(|b| b.object)
                        && item.fingerprint == new.fingerprint
                        && item.classification == new.classification
                        && item.size == new.size;
                    (if same { "unchanged" } else { "changed" }, Some(new.size))
                }
                (None, None) if !incomplete && current.links == 0 => {
                    ("missing", Some(Size::default()))
                }
                (Some(node), None) if !incomplete && !after.shared && current.links == 0 => {
                    ("changed", Some(node.size))
                }
                _ => ("uncertain", None),
            };
            total += item.size;
            if let Some(size) = size {
                observed += size;
            } else {
                complete = false;
            }
            items.push(Change {
                path: item.path.clone(),
                previous: item.size,
                current: size,
                status,
            });
        }
        let mut devices = HashSet::new();
        let mut volumes = Vec::new();
        for root in &config.roots {
            if roots.contains(root)
                && let (Some(&previous), Some(&current)) =
                    (before.available.get(root), after.available.get(root))
                && devices.insert(config.grants[root].device)
            {
                volumes.push(Volume {
                    root: root.clone(),
                    previous,
                    current,
                });
            }
        }
        Ok(Comparison {
            previous_scan: previous.id,
            current_scan: current.id,
            previous: total,
            current: complete.then_some(observed),
            reduction: complete.then(|| total.minus(observed)),
            items,
            volumes,
        })
    }
}
