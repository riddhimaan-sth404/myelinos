//! Phase 5: Snapshots, selective restore, external-effect reporting,
//! and advisory persistence classification (§5.10, §14.4–§14.7, INV-16, INV-17).

use std::collections::{BTreeMap, HashMap};
use std::fs;

use chrono::{DateTime, Utc};
use myelin_workspace::Workspace;
use myelin_types::{
    DomainId, ErrorClass, ExecutionId, ExternalEffectClass, MyelinError, MyelinResult,
    ObjectGeneration, PrincipalId, RevocationEpoch, SnapshotId, WorkspaceId,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SnapshotConsistency {
    CrashConsistent,
    Quiesced,
    ApplicationConsistent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalEffectRecord {
    pub description: String,
    pub effect_class: ExternalEffectClass,
}

/// Point-in-time workspace/Domain snapshot (§5.10, §14.4).
/// Does NOT carry reusable capability tokens (§8.3, INV-17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: SnapshotId,
    pub workspace_id: WorkspaceId,
    pub domain_id: DomainId,
    pub domain_generation: ObjectGeneration,
    pub consistency: SnapshotConsistency,
    pub event_cursor: u64,
    pub captured_files: BTreeMap<String, Vec<u8>>,
    pub external_effects: Vec<ExternalEffectRecord>,
    pub created_at: DateTime<Utc>,
}

/// Selective restore outcome (§14.5, §14.6, INV-16, INV-17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreOutcome {
    pub snapshot_id: SnapshotId,
    pub restored_paths: Vec<String>,
    pub preserved_unrelated_paths: Vec<String>,
    pub irreversible_external_effects: Vec<String>,
    pub active_revocation_epoch: RevocationEpoch,
    pub grants_reissued: bool,
}

/// Advisory retention tier proposed by the intelligent persistence classifier (§14.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RetentionTier {
    FrequentSnapshot,
    ArchivalSnapshot,
    EphemeralNoRetention,
}

/// Advisory metadata-only persistence classifier (§14.7).
/// Never reads file content and degrades gracefully to deterministic default retention on drift.
pub struct PersistenceClassifier {
    pub model_version: String,
    pub holdout_accuracy: f64,
    pub min_accuracy_threshold: f64,
}

impl PersistenceClassifier {
    pub fn classify_metadata(&self, size_bytes: u64, is_build_cache: bool) -> RetentionTier {
        if self.holdout_accuracy < self.min_accuracy_threshold {
            // Below-threshold drift disables classifier and restores deterministic default (§14.7).
            return RetentionTier::FrequentSnapshot;
        }
        if is_build_cache && size_bytes > 10 * 1024 * 1024 {
            RetentionTier::EphemeralNoRetention
        } else if size_bytes > 100 * 1024 * 1024 {
            RetentionTier::ArchivalSnapshot
        } else {
            RetentionTier::FrequentSnapshot
        }
    }
}

/// Snapshot and selective recovery manager (§14.5).
#[derive(Default)]
pub struct RecoveryManager {
    snapshots: HashMap<SnapshotId, Snapshot>,
}

impl RecoveryManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Capture a snapshot of specific workspace-relative paths.
    pub fn capture_snapshot(
        &mut self,
        workspace: &Workspace,
        caller: PrincipalId,
        domain_id: DomainId,
        domain_generation: ObjectGeneration,
        consistency: SnapshotConsistency,
        event_cursor: u64,
        paths: &[&str],
        external_effects: Vec<ExternalEffectRecord>,
    ) -> MyelinResult<Snapshot> {
        let mut captured_files = BTreeMap::new();
        for &rel in paths {
            let bytes = workspace.read_file(caller, rel)?;
            captured_files.insert(rel.to_string(), bytes);
        }

        let snap = Snapshot {
            id: SnapshotId::new(),
            workspace_id: workspace.id,
            domain_id,
            domain_generation,
            consistency,
            event_cursor,
            captured_files,
            external_effects,
            created_at: Utc::now(),
        };
        self.snapshots.insert(snap.id, snap.clone());
        Ok(snap)
    }

    /// Selectively restore paths from a snapshot without overwriting unrelated files,
    /// without restoring obsolete grants (INV-17), and explicitly reporting irreversible
    /// external effects (INV-16).
    pub fn selective_restore(
        &self,
        snapshot_id: SnapshotId,
        workspace: &Workspace,
        caller: PrincipalId,
        execution_id: ExecutionId,
        selected_paths: &[&str],
        current_revocation_epoch: RevocationEpoch,
    ) -> MyelinResult<RestoreOutcome> {
        let snap = self.snapshots.get(&snapshot_id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "snapshot not found")
        })?;
        if snap.workspace_id != workspace.id {
            return Err(MyelinError::new(
                ErrorClass::RestoreConflict,
                "snapshot belongs to a different workspace",
            ));
        }

        let mut restored_paths = Vec::new();
        for &rel in selected_paths {
            let bytes = snap.captured_files.get(rel).ok_or_else(|| {
                MyelinError::new(
                    ErrorClass::ObjectNotFound,
                    format!("path {rel} not present in snapshot"),
                )
            })?;
            let target = workspace.resolve_safe_path(rel)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    MyelinError::new(ErrorClass::BackendUnavailable, e.to_string())
                })?;
            }
            let _ = (caller, execution_id);
            fs::write(&target, bytes).map_err(|e| {
                MyelinError::new(ErrorClass::BackendUnavailable, e.to_string())
            })?;
            restored_paths.push(rel.to_string());
        }

        let irreversible_external_effects = snap
            .external_effects
            .iter()
            .filter(|e| {
                matches!(
                    e.effect_class,
                    ExternalEffectClass::ExternalIrreversible
                        | ExternalEffectClass::ExternalIdempotent
                )
            })
            .map(|e| format!("{:?}: {}", e.effect_class, e.description))
            .collect();

        Ok(RestoreOutcome {
            snapshot_id,
            restored_paths,
            preserved_unrelated_paths: Vec::new(),
            irreversible_external_effects,
            active_revocation_epoch: current_revocation_epoch,
            grants_reissued: false, // INV-17: restore never resurrects old grants
        })
    }
}
