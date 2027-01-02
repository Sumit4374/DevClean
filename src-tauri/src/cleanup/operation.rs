//! The durable history contains observations and receipts, never authorization tokens.
use super::{CleanupEstimate, FilesystemEvidence, ValidationFailure};
use crate::{
    identity::Identity,
    model::{Risk, Size},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanupOperationStatus {
    Created,
    AwaitingConfirmation,
    Validating,
    Executing,
    Cancelling,
    Completed,
    PartiallyCompleted,
    Cancelled,
    Failed,
    RequiresReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemExecutionStatus {
    Pending,
    Rejected,
    Validating,
    IntentRecorded,
    Moved,
    Restored,
    Cancelled,
    Failed,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "camelCase")]
pub enum OperationFailure {
    Validation(ValidationFailure),
    Unsupported,
    StalePlan,
    PolicyChanged,
    OutsideFixture,
    UnavailableDestination,
    Collision,
    PermissionDenied,
    CrossDevice,
    DiskFull,
    IdentityChanged,
    Interrupted,
    Filesystem(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRecord {
    pub path: String,
    pub identity: Identity,
    pub verified_at: u64,
    pub restored_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupOperationItem {
    pub candidate_id: usize,
    pub project: Option<String>,
    pub path: Option<String>,
    pub destination: Option<String>,
    pub risk: Option<Risk>,
    pub observed_at: u64,
    pub estimate: CleanupEstimate,
    pub evidence: Option<Box<FilesystemEvidence>>,
    pub status: ItemExecutionStatus,
    pub failure: Option<OperationFailure>,
    pub warnings: Vec<String>,
    pub recovery: Option<RecoveryRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOperation {
    pub id: String,
    pub operation_id: String,
    pub candidate_id: usize,
    pub original_path: String,
    pub recovery_path: String,
    pub policy_revision: i64,
    pub created_at: u64,
    pub completed_at: Option<u64>,
    pub status: ItemExecutionStatus,
    pub failure: Option<OperationFailure>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationStorage {
    pub observed: Size,
    pub estimated_recoverable: Size,
    pub moved: Size,
    pub retained: Size,
    #[serde(default)]
    pub restored: Size,
    // Independent observations of available bytes. Other writers can affect both.
    pub free_before: Option<u64>,
    pub free_after: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupOperation {
    pub id: String,
    pub plan_id: String,
    pub scan_id: i64,
    pub candidate_ids: Vec<usize>,
    pub policy_revision: i64,
    pub created_at: u64,
    pub completed_at: Option<u64>,
    pub status: CleanupOperationStatus,
    pub storage: OperationStorage,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<CleanupOperationItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restores: Vec<RestoreOperation>,
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct CleanupConfirmation {
    pub operation_id: String,
    pub digest: [u8; 32],
    pub nonce: [u8; 32],
}
