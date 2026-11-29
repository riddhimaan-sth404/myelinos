//! `myelind` system daemon binary (T0 orchestrator, §7.2–§7.3).

use std::env;

use myelin_backend::DomainBackend;
use myelin_linux_backend::LinuxDomainBackend;
use myelin_store::PlatformStore;
use myelind::MyelinDaemon;

fn main() {
    let db_path = env::var("MYELIN_DB_PATH").unwrap_or_else(|_| "/var/lib/myelin/platform.db".into());
    let check_only = env::args().any(|a| a == "--check");

    let backend = LinuxDomainBackend::new();
    let caps = backend.probe_capabilities().expect("probe failed");

    if check_only {
        println!(
            "myelind check ok: backend={} namespaces={:?} cgroups_v2={:?}",
            caps.backend_name, caps.namespaces, caps.cgroups_v2
        );
        return;
    }

    let store = PlatformStore::open(&db_path).expect("failed to open platform SQLite WAL store");
    let _daemon = MyelinDaemon::new(backend, store).expect("failed to initialize myelind");
    println!("myelind initialized (backend={}, db={db_path})", caps.backend_name);
}
