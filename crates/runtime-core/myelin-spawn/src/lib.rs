//! Phase 6 & 8: Bounded dynamic construction, ConstructionPolicy,
//! AgentTopology, and non-recursive AgentResult (§19).

use std::collections::{BTreeSet, HashMap, HashSet};

use myelin_core::ContentDigest;
use myelin_policy::CapabilityOp;
use myelin_resource::ResourceBudget;
use myelin_types::{AgentId, ArchitectureId, ErrorClass, ExecutionId, MyelinError, MyelinResult};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSpec {
    pub role: String,
    pub architecture_id: ArchitectureId,
    pub requested_ops: BTreeSet<CapabilityOp>,
    pub budget: ResourceBudget,
    pub lifetime_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstructionPolicy {
    pub max_children_per_parent: usize,
    pub max_total_descendants: usize,
    pub max_depth: u32,
    pub max_lifetime_secs: u64,
    pub allowed_roles: BTreeSet<String>,
    pub capability_ceiling: BTreeSet<CapabilityOp>,
    pub budget_ceiling: ResourceBudget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentResult {
    pub execution_id: ExecutionId,
    pub agent_id: AgentId,
    pub success: bool,
    /// Non-recursive reference to output artifact/ChangeSet (§19.3).
    pub output_digest: ContentDigest,
    pub verified: bool,
}

/// Bounded parent/child topology (§19.2). Topology never confers authority.
#[derive(Default)]
pub struct AgentTopology {
    children: HashMap<AgentId, Vec<AgentId>>,
    parents: HashMap<AgentId, AgentId>,
    depths: HashMap<AgentId, u32>,
}

impl AgentTopology {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_root(&mut self, root: AgentId) {
        self.depths.insert(root, 0);
    }

    /// Validate and register a child spawn against `ConstructionPolicy` (§19.1, INV-06, INV-09).
    pub fn spawn_child(
        &mut self,
        parent: AgentId,
        child: AgentId,
        spec: &AgentSpec,
        policy: &ConstructionPolicy,
    ) -> MyelinResult<()> {
        if parent == child || self.parents.contains_key(&child) {
            return Err(MyelinError::new(
                ErrorClass::InvalidTransition,
                "cycle or duplicate child in agent topology",
            ));
        }

        let parent_depth = *self.depths.get(&parent).unwrap_or(&0);
        let child_depth = parent_depth + 1;
        if child_depth > policy.max_depth {
            return Err(MyelinError::new(
                ErrorClass::QuotaExceeded,
                format!("spawn depth {child_depth} exceeds max_depth {}", policy.max_depth),
            ));
        }

        let siblings = self.children.get(&parent).map(Vec::len).unwrap_or(0);
        if siblings >= policy.max_children_per_parent {
            return Err(MyelinError::new(
                ErrorClass::QuotaExceeded,
                "max_children_per_parent exceeded",
            ));
        }

        if self.count_descendants(parent) >= policy.max_total_descendants {
            return Err(MyelinError::new(
                ErrorClass::QuotaExceeded,
                "max_total_descendants exceeded",
            ));
        }

        if !policy.allowed_roles.contains(&spec.role) {
            return Err(MyelinError::new(
                ErrorClass::Unauthorized,
                format!("role {} not permitted by ConstructionPolicy", spec.role),
            ));
        }

        if !spec.requested_ops.is_subset(&policy.capability_ceiling) {
            return Err(MyelinError::new(
                ErrorClass::Unauthorized,
                "child requested capabilities exceed parent capability ceiling",
            ));
        }

        if spec.lifetime_secs > policy.max_lifetime_secs {
            return Err(MyelinError::new(
                ErrorClass::BudgetExceeded,
                "child lifetime exceeds max_lifetime_secs",
            ));
        }

        policy.budget_ceiling.validate_child_request(&spec.budget)?;

        self.children.entry(parent).or_default().push(child);
        self.parents.insert(child, parent);
        self.depths.insert(child, child_depth);
        Ok(())
    }

    pub fn children_of(&self, parent: AgentId) -> &[AgentId] {
        self.children.get(&parent).map(Vec::as_slice).unwrap_or(&[])
    }

    fn count_descendants(&self, root: AgentId) -> usize {
        let mut visited = HashSet::new();
        let mut stack = vec![root];
        let mut count = 0;
        while let Some(cur) = stack.pop() {
            if let Some(kids) = self.children.get(&cur) {
                for &k in kids {
                    if visited.insert(k) {
                        count += 1;
                        stack.push(k);
                    }
                }
            }
        }
        count
    }
}

/// Unique spawn request identifier.
pub type SpawnRequestId = Uuid;
