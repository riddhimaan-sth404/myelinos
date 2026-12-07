//! Phase 4: Reproducible environments and host-versus-project package isolation (§5.4, §13.2, §46).

use std::collections::{BTreeMap, HashMap};

use myelin_artifact::ArtifactStore;
use myelin_core::ContentDigest;
use myelin_types::{ArtifactId, ErrorClass, MyelinError, MyelinResult};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Package/environment ownership layers (§13.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PackageLayer {
    HostSystem,
    MyelinPlatform,
    ProjectOrAgent,
    ExecutionTemp,
    UserApp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageRef {
    pub name: String,
    pub version: String,
    pub artifact_id: ArtifactId,
    pub digest: ContentDigest,
}

/// Reproducible, pinned environment manifest (§5.4, §46).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentManifest {
    pub id: Uuid,
    pub name: String,
    pub layer: PackageLayer,
    pub packages: Vec<PackageRef>,
    pub env_vars: BTreeMap<String, String>,
    pub manifest_digest: ContentDigest,
}

/// Single package/environment coordinator enforcing host-vs-project isolation (§13.2, §46).
#[derive(Default)]
pub struct EnvironmentManager {
    environments: HashMap<Uuid, EnvironmentManifest>,
}

impl EnvironmentManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create an environment whose package references are validated against `ArtifactStore`.
    pub fn create_environment(
        &mut self,
        store: &ArtifactStore,
        name: impl Into<String>,
        layer: PackageLayer,
        packages: Vec<PackageRef>,
        env_vars: BTreeMap<String, String>,
    ) -> MyelinResult<EnvironmentManifest> {
        for pkg in &packages {
            let art = store.get(pkg.artifact_id)?;
            if art.digest != pkg.digest {
                return Err(MyelinError::new(
                    ErrorClass::ArtifactIntegrityFailed,
                    format!("package {} digest mismatch", pkg.name),
                ));
            }
        }
        let name = name.into();
        let manifest_digest = ContentDigest::of_canonical(&(&name, layer, &packages, &env_vars))?;
        let env = EnvironmentManifest {
            id: Uuid::now_v7(),
            name,
            layer,
            packages,
            env_vars,
            manifest_digest,
        };
        self.environments.insert(env.id, env.clone());
        Ok(env)
    }

    /// Add a package to a project/agent profile without mutating HostSystem or MyelinPlatform (§13.2, §46).
    pub fn add_project_package(
        &mut self,
        store: &ArtifactStore,
        env_id: Uuid,
        pkg: PackageRef,
    ) -> MyelinResult<EnvironmentManifest> {
        let art = store.get(pkg.artifact_id)?;
        if art.digest != pkg.digest {
            return Err(MyelinError::new(
                ErrorClass::ArtifactIntegrityFailed,
                "package digest mismatch",
            ));
        }

        let env = self.environments.get_mut(&env_id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "environment not found")
        })?;

        if matches!(
            env.layer,
            PackageLayer::HostSystem | PackageLayer::MyelinPlatform
        ) {
            return Err(MyelinError::new(
                ErrorClass::Unauthorized,
                "project package changes cannot mutate HostSystem or MyelinPlatform environments",
            ));
        }

        env.packages.push(pkg);
        env.manifest_digest =
            ContentDigest::of_canonical(&(&env.name, env.layer, &env.packages, &env.env_vars))?;
        Ok(env.clone())
    }

    pub fn get(&self, id: Uuid) -> MyelinResult<&EnvironmentManifest> {
        self.environments.get(&id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "environment not found")
        })
    }

    pub fn save_to_file(&self, path: &std::path::Path) -> MyelinResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))?;
        }
        let data = serde_json::to_vec_pretty(&self.environments).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))?;
        std::fs::write(path, data).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))
    }

    pub fn load_from_file(path: &std::path::Path) -> MyelinResult<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let data = std::fs::read(path).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))?;
        let environments = serde_json::from_slice(&data).map_err(|e| MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string()))?;
        Ok(Self { environments })
    }
}
