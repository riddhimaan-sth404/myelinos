//! Phase 7: Structured inter-agent communication protocol (§20).

use chrono::{DateTime, Utc};
use myelin_types::{AgentId, ApiVersion, ContractId, TrustClass};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MessageKind {
    Task,
    Finding,
    Hypothesis,
    Evidence,
    Patch,
    Review,
    Question,
    Decision,
    Result,
}

/// Typed inter-agent message (§20). Sending a message never grants workspace/memory access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMessage {
    pub id: Uuid,
    pub schema_version: ApiVersion,
    pub sender: AgentId,
    pub recipient: AgentId,
    pub contract_id: Option<ContractId>,
    pub kind: MessageKind,
    pub trust: TrustClass,
    pub payload: serde_json::Value,
    pub sent_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}
