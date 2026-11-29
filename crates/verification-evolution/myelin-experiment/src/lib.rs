//! Phase 9: Controlled experiment lifecycle (§17.11, §51).

use myelin_evaluation::MultiObjectiveScore;
use myelin_types::ArchitectureId;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Experiment {
    pub id: Uuid,
    pub hypothesis: String,
    pub control_arch: ArchitectureId,
    pub candidate_arch: ArchitectureId,
    pub control_score: Option<MultiObjectiveScore>,
    pub candidate_score: Option<MultiObjectiveScore>,
}
