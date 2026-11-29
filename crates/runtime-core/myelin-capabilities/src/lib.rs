//! Phase 6: Runtime capability leases and escalation requests (§17.8).
//! Runtime never mints capabilities; an EscalationRequest is a proposal, not a grant.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use myelin_policy::{CapabilityOp, CapabilityToken};
use myelin_types::{AgentId, DomainId, ExecutionId, ExternalEffectClass};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityLease {
    pub token: CapabilityToken,
    pub domain_id: Option<DomainId>,
    pub execution_id: ExecutionId,
}

impl CapabilityLease {
    pub fn is_valid_now(&self) -> bool {
        Utc::now() <= self.token.effective_expiry()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalationRequest {
    pub id: Uuid,
    pub agent_id: AgentId,
    pub execution_id: ExecutionId,
    pub requested_ops: BTreeSet<CapabilityOp>,
    pub purpose: String,
    pub expected_effects: ExternalEffectClass,
    pub duration_secs: u64,
    pub approved: bool,
    pub created_at: DateTime<Utc>,
}

impl EscalationRequest {
    pub fn new(
        agent_id: AgentId,
        execution_id: ExecutionId,
        requested_ops: BTreeSet<CapabilityOp>,
        purpose: impl Into<String>,
        expected_effects: ExternalEffectClass,
        duration_secs: u64,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            agent_id,
            execution_id,
            requested_ops,
            purpose: purpose.into(),
            expected_effects,
            duration_secs,
            approved: false, // Request != Grant (§1.2, §17.8)
            created_at: Utc::now(),
        }
    }
}
