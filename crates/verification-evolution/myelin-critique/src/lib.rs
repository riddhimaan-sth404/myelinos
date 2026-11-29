//! Phase 9: Bounded critic execution and evidence-linked critiques (§23).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Critique {
    pub claim_id: Uuid,
    pub concern: String,
    pub rationale: String,
    pub evidence_ids: Vec<Uuid>,
    pub blocking: bool,
}
