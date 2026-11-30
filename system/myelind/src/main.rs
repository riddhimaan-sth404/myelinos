//! Local read-only platform status endpoint.

use std::error::Error;

use myelin_backend::DomainBackend;
use myelin_linux_backend::LinuxDomainBackend;

fn main() -> Result<(), Box<dyn Error>> {
    let backend = LinuxDomainBackend::new();
    if std::env::args().any(|a| a == "--check") {
        println!("myelind check ok: {}", backend.probe_capabilities()?.backend_name);
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    return serve(backend);
    #[cfg(not(target_os = "linux"))]
    Err("myelind requires Linux".into())
}

#[cfg(target_os = "linux")]
fn serve(backend: LinuxDomainBackend) -> Result<(), Box<dyn Error>> {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    use std::time::Duration;
    use myelin_api::{DaemonStatus, diagnostics_socket, ipc_linux::extract_live_peer_credentials};

    let path = diagnostics_socket();
    let listener = UnixListener::bind(&path)?;
    // Public system diagnostics. The containing directory is service-owned.
    set_permissions(&path, Permissions::from_mode(0o666))?;
    for connection in listener.incoming() {
        let stream = connection?;
        let peer = match extract_live_peer_credentials(&stream) {
            Ok(peer) if peer.validate_live().is_ok() => peer,
            _ => continue,
        };
        stream.set_write_timeout(Some(Duration::from_secs(1)))?;
        let report = DaemonStatus {
            api_version: myelin_types::ApiVersion::CURRENT,
            peer_uid: peer.uid,
            backend: backend.probe_capabilities()?,
        };
        // Client disconnects have no effect on other clients.
        let _ = serde_json::to_writer(stream, &report);
    }
    Ok(())
}
