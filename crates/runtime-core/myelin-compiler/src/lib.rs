//! Phase 6: Fail-closed ArchitectureCompiler producing CompiledArch (§17.2, §17.3).

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use myelin_architecture::Architecture;
use myelin_core::ContentDigest;
use myelin_policy::CapabilityOp;
use myelin_resource::ResourceBudget;
use myelin_types::{ApiVersion, ArchitectureId, ErrorClass, MyelinError, MyelinResult, SecurityTier};
use serde::{Deserialize, Serialize};

/// Validated, resolved, executable architecture plus reproducibility manifest (§17.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledArch {
    pub architecture_id: ArchitectureId,
    pub schema_version: ApiVersion,
    pub version: String,
    pub manifest_digest: ContentDigest,
    pub required_capabilities: BTreeSet<CapabilityOp>,
    pub resource_policy: ResourceBudget,
    pub requested_tier: SecurityTier,
    pub compiled_at: DateTime<Utc>,
}

/// Fail-closed compiler for declarative architectures (§17.2).
pub struct ArchitectureCompiler {
    registered_providers: BTreeSet<String>,
    forbidden_capabilities: BTreeSet<CapabilityOp>,
}

impl ArchitectureCompiler {
    pub fn new(
        registered_providers: BTreeSet<String>,
        forbidden_capabilities: BTreeSet<CapabilityOp>,
    ) -> Self {
        Self {
            registered_providers,
            forbidden_capabilities,
        }
    }

    pub fn compile(&self, arch: &Architecture) -> MyelinResult<CompiledArch> {
        if arch.model_name.trim().is_empty() || !self.registered_providers.contains(&arch.model_provider) {
            return Err(MyelinError::new(
                ErrorClass::PolicyCompilationFailed,
                format!("unregistered or missing model provider: {}", arch.model_provider),
            ));
        }
        if !arch.context_policy.require_provenance_tags {
            return Err(MyelinError::new(
                ErrorClass::PolicyCompilationFailed,
                "context provenance tags cannot be disabled",
            ));
        }
        if arch.execution_policy.max_turns == 0 {
            return Err(MyelinError::new(
                ErrorClass::PolicyCompilationFailed,
                "execution max_turns must be > 0",
            ));
        }
        for cap in &arch.required_capabilities {
            if self.forbidden_capabilities.contains(cap) {
                return Err(MyelinError::new(
                    ErrorClass::Unauthorized,
                    format!("architecture requests forbidden capability {cap:?}"),
                ));
            }
        }

        let manifest_digest = ContentDigest::of_canonical(arch)?;
        Ok(CompiledArch {
            architecture_id: arch.id,
            schema_version: ApiVersion::CURRENT,
            version: arch.version.clone(),
            manifest_digest,
            required_capabilities: arch.required_capabilities.clone(),
            resource_policy: arch.resource_request.clone(),
            requested_tier: arch.requested_tier,
            compiled_at: Utc::now(),
        })
    }
}
