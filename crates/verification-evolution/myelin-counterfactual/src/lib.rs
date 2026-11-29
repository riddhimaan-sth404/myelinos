//! Phase 9: Isolated CounterfactualEnv branch environments (§17.11).

use myelin_types::{DomainId, SnapshotId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterfactualEnv {
    pub id: Uuid,
    pub base_snapshot: SnapshotId,
    pub isolated_domain: DomainId,
    pub intervention_label: String,
    pub can_mutate_production: bool,
}

impl CounterfactualEnv {
    pub fn new(
        base_snapshot: SnapshotId,
        isolated_domain: DomainId,
        intervention_label: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            base_snapshot,
            isolated_domain,
            intervention_label: intervention_label.into(),
            can_mutate_production: false, // §17.11: isolated from production state
        }
    }
}
