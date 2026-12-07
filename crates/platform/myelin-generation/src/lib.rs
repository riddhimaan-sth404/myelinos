//! Phase 5: Immutable system/environment generations, promotion gates,
//! and safe rollback selection (§5.8, §14.2, §47, INV-17, INV-18).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use myelin_core::ContentDigest;
use myelin_types::{ApiVersion, ErrorClass, GenerationId, MyelinError, MyelinResult};
use serde::{Deserialize, Serialize};

/// Immutable published generation (§5.8, §14.2, INV-18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Generation {
    pub id: GenerationId,
    pub parent_id: Option<GenerationId>,
    pub platform_version: ApiVersion,
    pub artifact_digests: Vec<ContentDigest>,
    pub config_digest: ContentDigest,
    pub verified: bool,
    pub promoted: bool,
    pub published_at: DateTime<Utc>,
}

/// Authoritative generation registry (§14.2, INV-01).
#[derive(Default, Serialize, Deserialize)]
pub struct GenerationManager {
    generations: HashMap<GenerationId, Generation>,
    active_generation: Option<GenerationId>,
}

impl GenerationManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Publish a new immutable candidate generation. Never mutates prior generations (INV-18).
    pub fn publish_candidate(
        &mut self,
        parent_id: Option<GenerationId>,
        artifact_digests: Vec<ContentDigest>,
        config_digest: ContentDigest,
    ) -> Generation {
        let generation = Generation {
            id: GenerationId::new(),
            parent_id,
            platform_version: ApiVersion::CURRENT,
            artifact_digests,
            config_digest,
            verified: false,
            promoted: false,
            published_at: Utc::now(),
        };
        self.generations.insert(generation.id, generation.clone());
        generation
    }

    pub fn mark_verified(&mut self, id: GenerationId) -> MyelinResult<&Generation> {
        let g = self.generations.get_mut(&id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "generation not found")
        })?;
        g.verified = true;
        Ok(g)
    }

    /// Promote a verified generation to active (§13.3). Unverified generations fail closed.
    pub fn promote(&mut self, id: GenerationId) -> MyelinResult<&Generation> {
        let g = self.generations.get_mut(&id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "generation not found")
        })?;
        if !g.verified {
            return Err(MyelinError::new(
                ErrorClass::PromotionDenied,
                "cannot promote unverified generation",
            ));
        }
        g.promoted = true;
        self.active_generation = Some(id);
        Ok(g)
    }

    /// Roll back active pointer to a prior verified generation (§14.5, §47).
    /// Does not modify user data or restore revoked security grants (INV-17).
    pub fn rollback_to(&mut self, target_id: GenerationId) -> MyelinResult<&Generation> {
        let g = self.generations.get(&target_id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "target generation not found")
        })?;
        if !g.verified {
            return Err(MyelinError::new(
                ErrorClass::PromotionDenied,
                "cannot roll back to unverified generation",
            ));
        }
        self.active_generation = Some(target_id);
        Ok(g)
    }

    pub fn active(&self) -> Option<&Generation> {
        self.active_generation.and_then(|id| self.generations.get(&id))
    }

    pub fn save_to_file(&self, path: &std::path::Path) -> MyelinResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))?;
        }
        let data = serde_json::to_vec_pretty(self).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))?;
        std::fs::write(path, data).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))
    }

    pub fn load_from_file(path: &std::path::Path) -> MyelinResult<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let data = std::fs::read(path).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))?;
        serde_json::from_slice(&data).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))
    }
}
