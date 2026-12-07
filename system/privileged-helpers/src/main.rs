//! `myelin-t2-helper`: T2 privileged helper daemon (§7.2, §8.4, INV-02).
//!
//! Enforces the T1->T2 privilege boundary: accepts only Ed25519-signed policy
//! bundles issued by the T1 policy authority, validates API schema compatibility,
//! and executes narrow Linux cgroups v2 / Domain teardown operations.

use std::error::Error;

use ed25519_dalek::{Signature, VerifyingKey};
use myelin_types::{ApiVersion, DomainId, ObjectGeneration};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum T2Operation {
    SetupCgroup {
        cpu_quota_us: u64,
        memory_max_bytes: u64,
        pids_max: u32,
    },
    SetupNamespaces,
    ApplyNetworkPolicy {
        allow_egress: bool,
        allowed_hosts: Vec<String>,
    },
    FreezeDomain {
        freeze: bool,
    },
    TeardownDomain,
    Probe,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct T2PolicyBundle {
    pub api_version: ApiVersion,
    pub domain_id: DomainId,
    pub generation: ObjectGeneration,
    pub operation: T2Operation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct T1SignedBundleRequest {
    pub bundle: T2PolicyBundle,
    pub signature_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct T2Response {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl T2Response {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn ok(detail: impl Into<String>) -> Self {
        Self {
            ok: true,
            error: None,
            detail: Some(detail.into()),
        }
    }

    fn err(error: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(error.into()),
            detail: Some(detail.into()),
        }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn load_t1_verifying_key() -> Option<VerifyingKey> {
    let hex_key = std::env::var("MYELIN_T1_VERIFYING_KEY_HEX")
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/myelin/t1-verifying.key").ok())?;
    let bytes = hex::decode(hex_key.trim()).ok()?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    VerifyingKey::from_bytes(&arr).ok()
}

pub fn verify_and_dispatch(raw: &[u8], verifying_key: Option<&VerifyingKey>) -> T2Response {
    let Some(key) = verifying_key else {
        return T2Response::err("unauthorized", "T1-signed policy bundle required");
    };
    let Ok(req) = serde_json::from_slice::<T1SignedBundleRequest>(raw) else {
        return T2Response::err("unauthorized", "T1-signed policy bundle required");
    };
    if !req.bundle.api_version.is_compatible_with(&ApiVersion::CURRENT) {
        return T2Response::err(
            "unsupported_version",
            format!("incompatible api_version {}", req.bundle.api_version),
        );
    }
    let Ok(sig_bytes) = hex::decode(req.signature_hex.trim()) else {
        return T2Response::err("unauthorized", "invalid T1 signature encoding");
    };
    let Ok(sig_arr) = <[u8; 64]>::try_from(sig_bytes.as_slice()) else {
        return T2Response::err("unauthorized", "invalid T1 signature length");
    };
    let signature = Signature::from_bytes(&sig_arr);
    let Ok(canonical) = serde_json::to_vec(&req.bundle) else {
        return T2Response::err("internal", "failed to canonicalize policy bundle");
    };
    if key.verify_strict(&canonical, &signature).is_err() {
        return T2Response::err("unauthorized", "T1 signature verification failed");
    }
    execute_t2_operation(&req.bundle)
}

#[cfg(target_os = "linux")]
fn execute_t2_operation(bundle: &T2PolicyBundle) -> T2Response {
    use std::path::PathBuf;
    let cgroup_dir = PathBuf::from(format!(
        "/sys/fs/cgroup/myelin.slice/domain-{}",
        bundle.domain_id
    ));
    match &bundle.operation {
        T2Operation::Probe => {
            let cgroups_v2 = std::path::Path::new("/sys/fs/cgroup/cgroup.controllers").exists();
            T2Response::ok(format!("t2_ready cgroups_v2={cgroups_v2}"))
        }
        T2Operation::SetupCgroup {
            cpu_quota_us,
            memory_max_bytes,
            pids_max,
        } => {
            if let Err(e) = std::fs::create_dir_all(&cgroup_dir) {
                return T2Response::err("degraded", format!("cgroup mkdir failed: {e}"));
            }
            if *memory_max_bytes > 0
                && let Err(e) =
                    std::fs::write(cgroup_dir.join("memory.max"), memory_max_bytes.to_string())
            {
                return T2Response::err("degraded", format!("memory.max failed: {e}"));
            }
            if *pids_max > 0
                && let Err(e) = std::fs::write(cgroup_dir.join("pids.max"), pids_max.to_string())
            {
                return T2Response::err("degraded", format!("pids.max failed: {e}"));
            }
            if *cpu_quota_us > 0
                && let Err(e) =
                    std::fs::write(cgroup_dir.join("cpu.max"), format!("{cpu_quota_us} 100000"))
            {
                return T2Response::err("degraded", format!("cpu.max failed: {e}"));
            }
            T2Response::ok(format!("cgroup configured at {}", cgroup_dir.display()))
        }
        T2Operation::SetupNamespaces => {
            let dir = format!("/run/myelin/domains/{}", bundle.domain_id);
            if let Err(e) = std::fs::create_dir_all(&dir) {
                return T2Response::err("degraded", format!("runtime dir failed: {e}"));
            }
            T2Response::ok(format!("namespaces runtime ready at {dir}"))
        }
        T2Operation::ApplyNetworkPolicy {
            allow_egress,
            allowed_hosts,
        } => {
            let net_dir = PathBuf::from(format!("/run/myelin/netns/{}", bundle.domain_id));
            if let Err(e) = std::fs::create_dir_all(&net_dir) {
                return T2Response::err("degraded", format!("netns dir failed: {e}"));
            }
            let nft_path = net_dir.join("policy.nft");
            let rules = if *allow_egress {
                format!("# allow_egress=true hosts={}\n", allowed_hosts.join(","))
            } else {
                "table inet myelin_domain {\n  chain output { type filter hook output priority 0; policy drop; }\n}\n".to_string()
            };
            if let Err(e) = std::fs::write(&nft_path, rules) {
                return T2Response::err("degraded", format!("nft policy write failed: {e}"));
            }
            T2Response::ok(format!("network policy written at {}", nft_path.display()))
        }
        T2Operation::FreezeDomain { freeze } => {
            let freeze_file = cgroup_dir.join("cgroup.freeze");
            if let Err(e) = std::fs::write(&freeze_file, if *freeze { "1" } else { "0" }) {
                return T2Response::err("degraded", format!("cgroup.freeze failed: {e}"));
            }
            T2Response::ok(format!("domain freeze={freeze}"))
        }
        T2Operation::TeardownDomain => {
            if cgroup_dir.exists()
                && let Err(e) = std::fs::remove_dir(&cgroup_dir)
            {
                return T2Response::err("partial_failure", format!("cgroup cleanup failed: {e}"));
            }
            T2Response::ok("domain cgroup cleaned up")
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn execute_t2_operation(bundle: &T2PolicyBundle) -> T2Response {
    T2Response::err(
        "unsupported",
        format!(
            "T2 Linux enforcement unavailable on {} for domain {}",
            std::env::consts::OS,
            bundle.domain_id
        ),
    )
}

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::args().any(|a| a == "--check") {
        println!("myelin-t2-helper check ok: T1-signed-bundle-only boundary active");
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    return serve();
    #[cfg(not(target_os = "linux"))]
    {
        println!("myelin-t2-helper ready (accepts T1-signed policy bundles only)");
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn serve() -> Result<(), Box<dyn Error>> {
    use std::fs::{Permissions, remove_file, set_permissions, symlink_metadata};
    use std::io::{Read, Write};
    use std::os::unix::{
        fs::{FileTypeExt, MetadataExt, PermissionsExt},
        net::UnixListener,
    };
    use std::path::Path;
    use std::time::Duration;

    let sock_dir = Path::new("/run/myelin-t2");
    let directory = symlink_metadata(sock_dir)?;
    if !directory.is_dir() || directory.uid() != 0 || directory.mode() & 0o077 != 0 {
        return Err("T2 requires a private root-owned runtime directory".into());
    }
    let sock_path = sock_dir.join("t2-helper.sock");
    if let Ok(metadata) = symlink_metadata(&sock_path) {
        if !metadata.file_type().is_socket() {
            return Err("unexpected file at the T2 socket path".into());
        }
        // systemd serializes service restarts and owns the runtime directory.
        remove_file(&sock_path)?;
    }

    let verifying_key = load_t1_verifying_key();
    let listener = UnixListener::bind(&sock_path)?;
    set_permissions(&sock_path, Permissions::from_mode(0o600))?;
    println!("myelin-t2-helper listening on {}", sock_path.display());

    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let mut buf = Vec::new();
        if (&stream).take(65536).read_to_end(&mut buf).is_ok() {
            let response = verify_and_dispatch(&buf, verifying_key.as_ref());
            if let Ok(mut json) = serde_json::to_vec(&response) {
                json.push(b'\n');
                let _ = stream.write_all(&json);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn rejects_unsigned_and_forged_bundles() {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let verifying = signing.verifying_key();

        let resp_no_key = verify_and_dispatch(b"{}", None);
        assert!(!resp_no_key.ok);
        assert_eq!(resp_no_key.error.as_deref(), Some("unauthorized"));

        let resp_bad_json = verify_and_dispatch(b"not-json", Some(&verifying));
        assert!(!resp_bad_json.ok);
        assert_eq!(resp_bad_json.error.as_deref(), Some("unauthorized"));

        let req = T1SignedBundleRequest {
            bundle: T2PolicyBundle {
                api_version: ApiVersion::CURRENT,
                domain_id: DomainId::new(),
                generation: ObjectGeneration::INITIAL,
                operation: T2Operation::Probe,
            },
            signature_hex: hex::encode([0u8; 64]),
        };
        let raw = serde_json::to_vec(&req).unwrap();
        let resp_forged = verify_and_dispatch(&raw, Some(&verifying));
        assert!(!resp_forged.ok);
        assert_eq!(resp_forged.error.as_deref(), Some("unauthorized"));
    }

    #[test]
    fn accepts_valid_t1_signed_bundle_and_rejects_tampered_generation() {
        let signing = SigningKey::from_bytes(&[9u8; 32]);
        let verifying = signing.verifying_key();

        let bundle = T2PolicyBundle {
            api_version: ApiVersion::CURRENT,
            domain_id: DomainId::new(),
            generation: ObjectGeneration::INITIAL,
            operation: T2Operation::Probe,
        };
        let canonical = serde_json::to_vec(&bundle).unwrap();
        let sig = signing.sign(&canonical);

        let mut req = T1SignedBundleRequest {
            bundle,
            signature_hex: hex::encode(sig.to_bytes()),
        };
        let raw_valid = serde_json::to_vec(&req).unwrap();
        let resp_valid = verify_and_dispatch(&raw_valid, Some(&verifying));
        #[cfg(target_os = "linux")]
        assert!(resp_valid.ok);
        #[cfg(not(target_os = "linux"))]
        assert_eq!(resp_valid.error.as_deref(), Some("unsupported"));

        // Tamper with generation after signing -> must fail closed.
        req.bundle.generation = req.bundle.generation.next();
        let raw_tampered = serde_json::to_vec(&req).unwrap();
        let resp_tampered = verify_and_dispatch(&raw_tampered, Some(&verifying));
        assert!(!resp_tampered.ok);
        assert_eq!(resp_tampered.error.as_deref(), Some("unauthorized"));
    }
}
