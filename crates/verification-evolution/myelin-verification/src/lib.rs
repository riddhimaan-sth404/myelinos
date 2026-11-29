//! Phase 9: Independent verification and deterministic oracle precedence (§26, INV-20).

use myelin_types::{ErrorClass, MyelinError, MyelinResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelLineage {
    pub model_weights_id: String,
    pub prompt_lineage_hash: String,
}

/// Verify that the verifier does not share the candidate's model weights or prompt lineage (§26).
pub fn check_verifier_independence(
    candidate: &ModelLineage,
    verifier: &ModelLineage,
) -> MyelinResult<()> {
    if candidate.model_weights_id == verifier.model_weights_id
        || candidate.prompt_lineage_hash == verifier.prompt_lineage_hash
    {
        return Err(MyelinError::new(
            ErrorClass::VerificationFailed,
            "verifier lacks independence from candidate (shared weights or prompt lineage)",
        ));
    }
    Ok(())
}

/// Deterministic oracle precedence (INV-20):
/// A failing deterministic check ALWAYS blocks promotion even if an LLM judge approves.
pub fn evaluate_promotion_gate(
    deterministic_checks_passed: bool,
    llm_judge_approved: bool,
) -> MyelinResult<()> {
    if !deterministic_checks_passed {
        return Err(MyelinError::new(
            ErrorClass::VerificationFailed,
            "deterministic verification failed; LLM judge approval cannot override",
        ));
    }
    if !llm_judge_approved {
        return Err(MyelinError::new(
            ErrorClass::PromotionDenied,
            "advisory reviewer did not approve promotion",
        ));
    }
    Ok(())
}
