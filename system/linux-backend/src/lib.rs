//! Linux-native DomainBackend adapter (§9.2, INV-11, INV-22, INV-23).
//!
//! Probes real Linux kernel features when running on Linux; on non-Linux hosts
//! (e.g. Windows development builds) honestly reports `Unsupported` rather than
//! simulating enforcement.

use myelin_backend::{
    BackendCapabilities, CanaryReport, DomainBackend, DomainSpec, ExecutionSpec,
    ObservedDomainState,
};
use myelin_resource::ResourceMetrics;
use myelin_types::{
    ControlEnforcement, DomainId, ErrorClass, ExecutionId, MyelinError, MyelinResult,
    ObjectGeneration,
};

#[derive(Debug, Clone)]
pub struct LinuxDomainBackend;

impl LinuxDomainBackend {
    pub fn new() -> Self {
        Self
    }

    #[cfg(target_os = "linux")]
    fn probe_linux_capabilities() -> BackendCapabilities {
        use std::path::Path;

        let namespaces = if Path::new("/proc/self/ns/user").exists()
            && Path::new("/proc/self/ns/mnt").exists()
            && Path::new("/proc/self/ns/pid").exists()
        {
            ControlEnforcement::Degraded
        } else {
            ControlEnforcement::Unsupported
        };

        let cgroups_v2 = if Path::new("/sys/fs/cgroup/cgroup.controllers").exists() {
            ControlEnforcement::Degraded
        } else {
            ControlEnforcement::Unsupported
        };

        let seccomp = match std::fs::read_to_string("/proc/self/status") {
            Ok(s) if s.contains("Seccomp:") => ControlEnforcement::Degraded,
            _ => ControlEnforcement::Unsupported,
        };

        let landlock = if Path::new("/sys/kernel/security/lsm").exists() {
            match std::fs::read_to_string("/sys/kernel/security/lsm") {
                Ok(lsm) if lsm.contains("landlock") => ControlEnforcement::Degraded,
                _ => ControlEnforcement::Unsupported,
            }
        } else {
            ControlEnforcement::Unsupported
        };

        let netns_egress_proxy = if Path::new("/proc/self/ns/net").exists() {
            ControlEnforcement::Degraded // Requires T2 netns + nftables setup
        } else {
            ControlEnforcement::Unsupported
        };

        BackendCapabilities {
            backend_name: "linux-native".into(),
            namespaces,
            cgroups_v2,
            seccomp,
            landlock,
            netns_egress_proxy,
            rootless: namespaces,
            pidfd: ControlEnforcement::Unsupported,
            supports_freeze: false,
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn probe_linux_capabilities() -> BackendCapabilities {
        // INV-11 & INV-22: Never claim Linux kernel enforcement on a non-Linux host.
        BackendCapabilities {
            backend_name: format!("non-linux-host ({})", std::env::consts::OS),
            namespaces: ControlEnforcement::Unsupported,
            cgroups_v2: ControlEnforcement::Unsupported,
            seccomp: ControlEnforcement::Unsupported,
            landlock: ControlEnforcement::Unsupported,
            netns_egress_proxy: ControlEnforcement::Unsupported,
            rootless: ControlEnforcement::Unsupported,
            pidfd: ControlEnforcement::Unsupported,
            supports_freeze: false,
        }
    }
}

impl Default for LinuxDomainBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl DomainBackend for LinuxDomainBackend {
    fn probe_capabilities(&self) -> MyelinResult<BackendCapabilities> {
        Ok(Self::probe_linux_capabilities())
    }

    fn create_domain(
        &self,
        _id: DomainId,
        _spec: &DomainSpec,
        _generation: ObjectGeneration,
    ) -> MyelinResult<ObservedDomainState> {
        unavailable()
    }

    fn prepare_domain(&self, _id: DomainId) -> MyelinResult<CanaryReport> {
        unavailable()
    }

    fn start_execution(&self, _id: DomainId, _spec: &ExecutionSpec) -> MyelinResult<()> {
        unavailable()
    }

    fn inspect_domain(&self, _id: DomainId) -> MyelinResult<ObservedDomainState> {
        unavailable()
    }

    fn freeze_domain(&self, _id: DomainId) -> MyelinResult<()> {
        unavailable()
    }

    fn resume_domain(&self, _id: DomainId) -> MyelinResult<()> {
        unavailable()
    }

    fn terminate_execution(&self, _id: DomainId, _execution: ExecutionId) -> MyelinResult<()> {
        unavailable()
    }

    fn destroy_domain(&self, _id: DomainId) -> MyelinResult<Vec<String>> {
        unavailable()
    }

    fn collect_metrics(&self, _id: DomainId) -> MyelinResult<ResourceMetrics> {
        unavailable()
    }
}

fn unavailable<T>() -> MyelinResult<T> {
    Err(MyelinError::new(
        ErrorClass::UnsupportedBackendCapability,
        "Linux Domain provisioning and supervision are unavailable in this build",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_discovery_cannot_attest_domain_enforcement() {
        let backend = LinuxDomainBackend::new();
        let capabilities = backend.probe_capabilities().unwrap();
        assert!(
            capabilities
                .as_control_list()
                .iter()
                .all(|(_, value)| *value != ControlEnforcement::Enforced)
        );
        assert!(!capabilities.supports_freeze);
        assert!(backend.prepare_domain(DomainId::new()).is_err());
    }
}
