//! Foundational typed identifiers, canonical error taxonomy, trust classes,
//! and schema versioning for MyelinOS (§33, §37, Appendix C).
//!
//! No side effects or platform I/O are permitted in this crate (§32).

use std::fmt;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

macro_rules! define_typed_id {
    ($(#[$meta:meta])* $name:ident, $prefix:expr) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Mint a new unique time-ordered identifier (UUIDv7).
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            /// Construct from a known UUID.
            pub const fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// Return the underlying UUID.
            pub const fn as_uuid(&self) -> Uuid {
                self.0
            }

            /// Parse from a hyphenated UUID string.
            pub fn parse(s: &str) -> Result<Self, uuid::Error> {
                Uuid::parse_str(s).map(Self)
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}_{}", $prefix, self.0)
            }
        }
    };
}

define_typed_id!(
    /// Immutable, globally unique identity for a persistent autonomous agent (§17.1).
    AgentId, "agt"
);
define_typed_id!(
    /// Unique identity for one bounded run/attempt of an agent or task (§17.1).
    ExecutionId, "exe"
);
define_typed_id!(
    /// Identity of a specific declarative architecture version (§17.1).
    ArchitectureId, "arch"
);
define_typed_id!(
    /// Authenticated security principal participating in platform operations (§5.1).
    PrincipalId, "pri"
);
define_typed_id!(
    /// Unique lifecycle-managed execution, authority, and resource boundary (§5.2).
    DomainId, "dom"
);
define_typed_id!(
    /// Managed project/task working area (§5.5).
    WorkspaceId, "wks"
);
define_typed_id!(
    /// Stable identity of a project coordination record (§5.6).
    ProjectId, "prj"
);
define_typed_id!(
    /// Unique durable event record identifier (§15.2).
    EventId, "evt"
);
define_typed_id!(
    /// Unique request/command identifier (§8.4, §15.3).
    CommandId, "cmd"
);
define_typed_id!(
    /// Immutable published system or environment generation identifier (§5.8).
    GenerationId, "gen"
);
define_typed_id!(
    /// Immutable or versioned artifact identifier (§5.7).
    ArtifactId, "art"
);
define_typed_id!(
    /// Multi-step platform transaction identifier (§5.9).
    TransactionId, "tx"
);
define_typed_id!(
    /// Bounded delegation contract identifier (§17.13).
    ContractId, "ctr"
);
define_typed_id!(
    /// Captured point-in-time state snapshot identifier (§5.10).
    SnapshotId, "snp"
);
define_typed_id!(
    /// Capability grant/token identifier (§10).
    GrantId, "grt"
);
define_typed_id!(
    /// Cross-boundary correlation identifier linking platform and runtime (§15.1).
    CorrelationId, "cor"
);

/// Monotonic fencing generation counter for optimistic concurrency on mutable objects (§1.6, §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ObjectGeneration(pub u64);

impl ObjectGeneration {
    pub const INITIAL: Self = Self(1);

    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// Monotonically increasing revocation epoch (§8.3, §10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RevocationEpoch(pub u64);

impl RevocationEpoch {
    pub const INITIAL: Self = Self(1);

    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// Platform API semantic version (§8.4, §37).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiVersion {
    pub major: u16,
    pub minor: u16,
}

impl ApiVersion {
    pub const CURRENT: Self = Self { major: 0, minor: 1 };

    pub const fn is_compatible_with(&self, supported: &Self) -> bool {
        self.major == supported.major && self.minor <= supported.minor
    }
}

impl fmt::Display for ApiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}.{}", self.major, self.minor)
    }
}

/// Three-tier privilege separation model (§7.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PrivilegeTier {
    /// Unprivileged orchestrator (`myelind`), runtime, CLI/desktop clients.
    T0,
    /// Policy service: signs capability tokens and compiled policy bundles; no host privilege.
    T1,
    /// Privileged helper: narrow typed Linux operations; accepts signed bundles from T1 only.
    T2,
}

/// Requested Domain security tier (§10.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SecurityTier {
    /// Lab/red-team or explicit degraded mode with acknowledged missing controls.
    Degraded,
    /// Standard rootless container isolation (namespaces, cgroups v2, seccomp, netns).
    Standard,
    /// Strict isolation requiring full LSM/seccomp/netns/canary verification.
    Strict,
}

/// Honest per-control enforcement status (§9.1, §10.1, INV-11, INV-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlEnforcement {
    Enforced,
    Degraded,
    Unsupported,
}

/// Context trust/taint classification (§22, INV-25).
/// Ordered from highest trust (`Platform`) to lowest trust (`Model`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TrustClass {
    /// Signed operator-authored policy.
    Platform = 4,
    /// Authenticated human input.
    Operator = 3,
    /// Artifact/result confirmed by deterministic checks.
    Verified = 2,
    /// Web content, third-party data, outside-workspace files, other agents' free text.
    External = 1,
    /// Model output (inherits least-trusted input).
    Model = 0,
}

impl TrustClass {
    /// Model output inherits the least-trusted class of any input that informed it (§22).
    pub fn combine(self, other: Self) -> Self {
        if (self as u8) <= (other as u8) {
            self
        } else {
            other
        }
    }
}

/// Authoritative state classification (§6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StateClass {
    System,
    Domain,
    Environment,
    Application,
    Workspace,
    User,
    ExternalShared,
    Derived,
}

/// External effect classification for replay and recovery semantics (§14.6, INV-16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExternalEffectClass {
    LocalReversible,
    LocalCompensatable,
    ExternalIdempotent,
    ExternalIrreversible,
}

/// Canonical machine-readable error classes (Appendix C).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ErrorClass {
    Unauthenticated,
    Unauthorized,
    CapabilityMissing,
    CapabilityExpired,
    CapabilityRevoked,
    DelegationInvalid,
    ObjectNotFound,
    ObjectConflict,
    InvalidTransition,
    CommandStale,
    GenerationMismatch,
    UnsupportedBackendCapability,
    SecurityProfileUnsatisfied,
    SecurityDegraded,
    PolicyCompilationFailed,
    ResourceUnavailable,
    BudgetExceeded,
    QuotaExceeded,
    DeadlineExceeded,
    InvalidInput,
    SchemaVersionUnsupported,
    ArtifactIntegrityFailed,
    ProvenanceInsufficient,
    OperationTimedOut,
    OperationCancelled,
    OperationPartiallyCompleted,
    CompensationFailed,
    RecoveryRequired,
    BackendUnavailable,
    ProcessContainmentFailed,
    CleanupIncomplete,
    SnapshotInconsistent,
    RestoreConflict,
    ExternalEffectUncertain,
    ReplayUnsafe,
    VerificationFailed,
    PromotionDenied,
}

/// Structured, secret-free error type used across Myelin APIs (Appendix C).
#[derive(Debug, Clone, Error, Serialize, Deserialize)]
#[error("[{class:?}] {message}")]
pub struct MyelinError {
    pub class: ErrorClass,
    pub message: String,
    pub object_id: Option<String>,
    pub correlation_id: Option<CorrelationId>,
}

impl MyelinError {
    pub fn new(class: ErrorClass, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
            object_id: None,
            correlation_id: None,
        }
    }

    pub fn with_object(mut self, object_id: impl Into<String>) -> Self {
        self.object_id = Some(object_id.into());
        self
    }

    pub fn with_correlation(mut self, correlation_id: CorrelationId) -> Self {
        self.correlation_id = Some(correlation_id);
        self
    }
}

pub type MyelinResult<T> = Result<T, MyelinError>;
