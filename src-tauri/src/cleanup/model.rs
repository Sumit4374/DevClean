pub use crate::model::Risk as CleanupRisk;
use crate::{
    identity::{Binding, Identity},
    model::Size,
};
use serde::{Deserialize, Serialize};

pub const MAX_SELECTION: usize = 128;
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlanRequest {
    pub scan_id: i64,
    #[serde(deserialize_with = "bounded_ids")]
    pub candidate_ids: Vec<usize>,
}
fn bounded_ids<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<usize>, D::Error> {
    struct Ids;
    impl<'de> serde::de::Visitor<'de> for Ids {
        type Value = Vec<usize>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a bounded list of candidate IDs")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut values: A,
        ) -> Result<Self::Value, A::Error> {
            let mut ids = Vec::new();
            while let Some(id) = values.next_element()? {
                if ids.len() == MAX_SELECTION {
                    return Err(serde::de::Error::custom("Too many candidate IDs"));
                }
                ids.push(id);
            }
            Ok(ids)
        }
    }
    deserializer.deserialize_seq(Ids)
}
impl PlanRequest {
    pub fn validate(&self) -> Result<(), String> {
        if self.scan_id <= 0
            || self.scan_id > 9_007_199_254_740_991
            || self.candidate_ids.is_empty()
            || self.candidate_ids.len() > MAX_SELECTION
            || self
                .candidate_ids
                .iter()
                .any(|id| *id > 9_007_199_254_740_991)
        {
            return Err("Select 1 to 128 candidate IDs from a saved scan".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanupPlanStatus {
    Ready,
    Rejected,
    Expired,
    Cancelled,
    Invalidated,
    Unverifiable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValidationFailure {
    UnknownCandidate,
    Overlap,
    Protected,
    Incomplete,
    LegacySnapshot,
    DirectoryLimit,
    BudgetExceeded,
    DepthChanged,
    ProjectChanged,
    ApprovalRequired,
    RootChanged,
    PathChanged,
    DescendantChanged,
    SymbolicLink,
    HardLink,
    SpecialEntry,
    MountBoundary,
    Sensitive,
    Unreadable,
    WeakConfidence,
    HighRisk,
    Cancelled,
}
impl ValidationFailure {
    pub fn reason(self) -> &'static str {
        match self {
            Self::UnknownCandidate => "This candidate ID does not belong to the selected scan.",
            Self::Overlap => "The selection includes overlapping paths.",
            Self::Protected => "Current protection or exclusion rules block this path.",
            Self::Incomplete => "The scan did not cover the entire subtree.",
            Self::LegacySnapshot => {
                "This scan lacks current project or subtree evidence. Run a new scan."
            }
            Self::DirectoryLimit => {
                "A directory exceeds 100,000 entries. This structure cannot be validated."
            }
            Self::BudgetExceeded => {
                "This plan reached 500,000 entries. Select fewer artifacts or a smaller subtree."
            }
            Self::DepthChanged => {
                "The scan depth changed or this folder is outside it. Scan again at the current depth."
            }
            Self::ProjectChanged => {
                "The project, its manifests or restoration prerequisites changed. Run a new scan."
            }
            Self::ApprovalRequired => "Choose this folder again in Settings and run a new scan.",
            Self::RootChanged => {
                "The approved root changed or is unavailable. Choose it again in Settings and rescan."
            }
            Self::PathChanged => {
                "The candidate was moved, replaced or modified. Rescan before reviewing."
            }
            Self::DescendantChanged => {
                "Descendant metadata changed since the scan. Rescan before reviewing."
            }
            Self::SymbolicLink => "A symbolic link was found. Its target was not followed.",
            Self::HardLink => "A hard-linked file may share storage outside this folder.",
            Self::SpecialEntry => "A special filesystem entry prevents validation.",
            Self::MountBoundary => "A mount boundary prevents complete validation.",
            Self::Sensitive => "A sensitive file or directory was detected.",
            Self::Unreadable => "The subtree could not be read completely.",
            Self::WeakConfidence => "Detection evidence is too weak for a recovery estimate.",
            Self::HighRisk => {
                "High-risk artifacts require manual review and receive no recovery estimate."
            }
            Self::Cancelled => "Validation was cancelled.",
        }
    }
    pub(crate) fn changed(self) -> bool {
        matches!(
            self,
            Self::RootChanged
                | Self::PathChanged
                | Self::DescendantChanged
                | Self::SymbolicLink
                | Self::HardLink
                | Self::SpecialEntry
                | Self::MountBoundary
                | Self::Sensitive
                | Self::ProjectChanged
        )
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesystemEvidence {
    pub project: crate::model::ProjectEvidence,
    pub identity: Binding,
    pub fingerprint: [u8; 32],
    pub files: usize,
    pub directories: usize,
    pub size: Size,
}
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ValidationResult {
    Validated {
        evidence: Box<FilesystemEvidence>,
    },
    Rejected {
        failure: ValidationFailure,
        reason: String,
    },
}
impl ValidationResult {
    pub fn rejected(failure: ValidationFailure) -> Self {
        Self::Rejected {
            failure,
            reason: failure.reason().into(),
        }
    }
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct CleanupEstimate {
    pub observed: Size,
    pub recoverable: Size,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupPlanItem {
    pub observed_at: u64,
    pub candidate_id: usize,
    pub path: Option<String>,
    pub risk: Option<CleanupRisk>,
    pub confidence: Option<String>,
    pub restore: Option<String>,
    pub warnings: Vec<String>,
    pub estimate: CleanupEstimate,
    pub result: ValidationResult,
}
#[derive(Debug, Clone, Serialize)]
pub struct ApprovedRoot {
    pub path: String,
    pub identity: Identity,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupPlan {
    pub id: String,
    pub scan_id: i64,
    pub created_at: u64,
    pub expires_at: u64,
    pub policy_revision: i64,
    pub candidate_ids: Vec<usize>,
    pub approved_roots: Vec<ApprovedRoot>,
    pub items: Vec<CleanupPlanItem>,
    pub estimate: CleanupEstimate,
    pub warnings: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct PlanView {
    pub status: CleanupPlanStatus,
    pub reason: Option<String>,
    pub plan: CleanupPlan,
}
#[derive(Debug, Clone, Serialize)]
pub struct PlanState {
    pub status: CleanupPlanStatus,
    pub reason: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanProgress {
    pub plan_id: String,
    pub scan_id: i64,
    pub completed: usize,
    pub total: usize,
}
