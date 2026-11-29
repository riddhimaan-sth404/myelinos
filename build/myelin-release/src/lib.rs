//! Phases 11–12: TUF update metadata (2-of-3 Root, Targets, Snapshot, Timestamp),
//! boot integrity probing (§36.5), and reproducible release evidence (§40, §53–§54).

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use myelin_core::ContentDigest;
use myelin_types::{ErrorClass, GenerationId, MyelinError, MyelinResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReleaseChannel {
    Development,
    Preview,
    Stable,
}

/// TUF Root metadata with threshold policy (target 2-of-3 key holders, §40).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TufRoot {
    pub version: u64,
    pub threshold: usize,
    pub key_holders: Vec<String>,
    pub signatures_present: usize,
    pub expires_at: DateTime<Utc>,
}

/// TUF Targets metadata binding artifact digests to release channels (§40).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TufTargets {
    pub version: u64,
    pub channel: ReleaseChannel,
    pub artifacts: BTreeMap<String, ContentDigest>,
    pub expires_at: DateTime<Utc>,
}

/// TUF Snapshot pinning Targets version (§40).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TufSnapshot {
    pub version: u64,
    pub targets_version: u64,
    pub expires_at: DateTime<Utc>,
}

/// Short-lived TUF Timestamp preventing freeze attacks (§40).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TufTimestamp {
    pub version: u64,
    pub snapshot_version: u64,
    pub expires_at: DateTime<Utc>,
}

/// TUF verification state tracking monotonic versions to block rollback & freeze attacks (§40, Appendix D).
pub struct TufClientState {
    pub last_root_version: u64,
    pub last_targets_version: u64,
    pub last_snapshot_version: u64,
    pub last_timestamp_version: u64,
}

impl Default for TufClientState {
    fn default() -> Self {
        Self {
            last_root_version: 0,
            last_targets_version: 0,
            last_snapshot_version: 0,
            last_timestamp_version: 0,
        }
    }
}

impl TufClientState {
    pub fn verify_update(
        &mut self,
        root: &TufRoot,
        timestamp: &TufTimestamp,
        snapshot: &TufSnapshot,
        targets: &TufTargets,
        now: DateTime<Utc>,
    ) -> MyelinResult<()> {
        // 1. Root threshold & expiry
        if root.signatures_present < root.threshold {
            return Err(MyelinError::new(
                ErrorClass::Unauthorized,
                "TUF root threshold signatures not met",
            ));
        }
        if now > root.expires_at
            || now > timestamp.expires_at
            || now > snapshot.expires_at
            || now > targets.expires_at
        {
            return Err(MyelinError::new(
                ErrorClass::CapabilityExpired,
                "TUF metadata expired (freeze/expiry check failed)",
            ));
        }

        // 2. Monotonic version rollback protection (§40)
        if root.version < self.last_root_version
            || timestamp.version < self.last_timestamp_version
            || snapshot.version < self.last_snapshot_version
            || targets.version < self.last_targets_version
        {
            return Err(MyelinError::new(
                ErrorClass::CommandStale,
                "TUF rollback attack detected: metadata version regressed",
            ));
        }

        // 3. Cross-role consistency
        if timestamp.snapshot_version != snapshot.version
            || snapshot.targets_version != targets.version
        {
            return Err(MyelinError::new(
                ErrorClass::ArtifactIntegrityFailed,
                "TUF snapshot/targets version mismatch",
            ));
        }

        self.last_root_version = root.version;
        self.last_timestamp_version = timestamp.version;
        self.last_snapshot_version = snapshot.version;
        self.last_targets_version = targets.version;
        Ok(())
    }
}

/// First-boot platform integrity report (§36.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootIntegrityReport {
    pub secure_boot_enabled: bool,
    pub tpm_available: bool,
    pub disk_encrypted_luks: bool,
    pub degraded_integrity_mode: bool,
}

impl BootIntegrityReport {
    pub fn evaluate(secure_boot: bool, tpm: bool, luks: bool) -> Self {
        let degraded = !(secure_boot && tpm && luks);
        Self {
            secure_boot_enabled: secure_boot,
            tpm_available: tpm,
            disk_encrypted_luks: luks,
            degraded_integrity_mode: degraded,
        }
    }
}

/// Reproducible release evidence bundle (§40, §54).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseEvidenceBundle {
    pub channel: ReleaseChannel,
    pub generation_id: GenerationId,
    pub source_revision: String,
    pub rust_toolchain: String,
    pub sbom_digest: ContentDigest,
    pub rollback_generation: Option<GenerationId>,
}
