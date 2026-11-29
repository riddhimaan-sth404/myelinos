//! Principal and OS-backed peer identity primitives (§5.1, §8.1, INV-03, INV-07).

use chrono::{DateTime, Utc};
use myelin_types::{
    AgentId, ErrorClass, ExecutionId, MyelinError, MyelinResult, PrincipalId, PrivilegeTier,
};
use serde::{Deserialize, Serialize};

/// Classes of authenticated principals (§5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PrincipalClass {
    HumanUser,
    SystemService,
    RuntimeService,
    Agent,
    Execution,
    ExternalCaller,
}

/// Authoritative principal record (§5.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Principal {
    pub id: PrincipalId,
    pub class: PrincipalClass,
    pub privilege_tier: PrivilegeTier,
    pub label: String,
    pub active: bool,
    pub created_at: DateTime<Utc>,
    /// Optional bound OS UID for local IPC verification.
    pub bound_uid: Option<u32>,
    /// Optional bound AgentId (never conflated with PrincipalId, INV-07).
    pub bound_agent: Option<AgentId>,
}

/// OS-backed peer credentials obtained from the IPC transport (§3, §8.4, INV-03).
/// Caller-supplied PID or identity strings alone are never accepted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerCredentials {
    pub uid: u32,
    pub gid: u32,
    pub pid: u32,
    /// True if verified via Linux `pidfd` or equivalent live-process handle at check time.
    pub live_pidfd_verified: bool,
    /// True if peer liveness was confirmed at authorization time.
    pub peer_alive: bool,
}

impl PeerCredentials {
    /// Validate that OS-backed peer identity is live and not forged (§8.4, INV-03).
    pub fn validate_live(&self) -> MyelinResult<()> {
        if self.pid == 0 {
            return Err(MyelinError::new(
                ErrorClass::Unauthenticated,
                "invalid peer PID 0",
            ));
        }
        if !self.peer_alive || !self.live_pidfd_verified {
            return Err(MyelinError::new(
                ErrorClass::Unauthenticated,
                "peer process is not live-verified via OS credentials",
            ));
        }
        Ok(())
    }
}

/// Verified authentication context attached to every API request (§8.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthenticationContext {
    pub principal_id: PrincipalId,
    pub principal_class: PrincipalClass,
    pub privilege_tier: PrivilegeTier,
    pub peer: PeerCredentials,
    pub execution_id: Option<ExecutionId>,
    pub authenticated_at: DateTime<Utc>,
}

impl AuthenticationContext {
    /// Authenticate a local peer against a known Principal record (§8.1, §8.4).
    pub fn authenticate(
        principal: &Principal,
        peer: PeerCredentials,
        execution_id: Option<ExecutionId>,
    ) -> MyelinResult<Self> {
        if !principal.active {
            return Err(MyelinError::new(
                ErrorClass::Unauthenticated,
                "principal is inactive or disabled",
            )
            .with_object(principal.id.to_string()));
        }

        peer.validate_live()?;

        if let Some(expected_uid) = principal.bound_uid
            && peer.uid != expected_uid
        {
            return Err(MyelinError::new(
                ErrorClass::Unauthenticated,
                format!(
                    "OS peer uid {} does not match bound principal uid {}",
                    peer.uid, expected_uid
                ),
            )
            .with_object(principal.id.to_string()));
        }

        Ok(Self {
            principal_id: principal.id,
            principal_class: principal.class,
            privilege_tier: principal.privilege_tier,
            peer,
            execution_id,
            authenticated_at: Utc::now(),
        })
    }
}
