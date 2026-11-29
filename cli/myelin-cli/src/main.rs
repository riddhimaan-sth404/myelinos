//! `myelin` CLI: platform diagnostics, capability probing, and audit inspection (§28.1, §30.3).

use clap::{Parser, Subcommand};
use myelin_audit::EventAuthority;
use myelin_backend::DomainBackend;
use myelin_linux_backend::LinuxDomainBackend;
use myelin_store::PlatformStore;
use myelin_types::ApiVersion;

#[derive(Parser)]
#[command(name = "myelin", version, about = "MyelinOS platform CLI (v0.1 baseline)")]
struct Cli {
    /// Output machine-readable JSON
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Probe host Linux backend capabilities honestly (INV-11, INV-22)
    Probe,
    /// Show platform API version and status
    Status,
    /// Verify tamper-evident audit chain in a SQLite WAL store
    VerifyAudit {
        /// Path to the Myelin SQLite store
        #[arg(long, default_value = "myelin-platform.db")]
        db: String,
    },
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Probe => {
            let backend = LinuxDomainBackend::new();
            match backend.probe_capabilities() {
                Ok(caps) => {
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&caps).unwrap());
                    } else {
                        println!("Backend: {}", caps.backend_name);
                        println!("  namespaces:         {:?}", caps.namespaces);
                        println!("  cgroups_v2:         {:?}", caps.cgroups_v2);
                        println!("  seccomp:            {:?}", caps.seccomp);
                        println!("  landlock:           {:?}", caps.landlock);
                        println!("  netns_egress_proxy: {:?}", caps.netns_egress_proxy);
                        println!("  rootless:           {:?}", caps.rootless);
                        println!("  pidfd:              {:?}", caps.pidfd);
                        println!("  supports_freeze:    {}", caps.supports_freeze);
                    }
                }
                Err(e) => {
                    eprintln!("Probe error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Status => {
            let info = serde_json::json!({
                "api_version": ApiVersion::CURRENT.to_string(),
                "os": std::env::consts::OS,
                "arch": std::env::consts::ARCH,
                "privilege_tiers": ["T0 (myelind)", "T1 (policy)", "T2 (privileged-helper)"],
            });
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&info).unwrap());
            } else {
                println!("MyelinOS Platform CLI");
                println!("  API version: {}", ApiVersion::CURRENT);
                println!("  Host OS/Arch: {}/{}", std::env::consts::OS, std::env::consts::ARCH);
            }
        }
        Commands::VerifyAudit { db } => match PlatformStore::open(&db) {
            Ok(store) => match store.load_audit_chain(EventAuthority::PlatformAudit) {
                Ok(chain) => {
                    println!("Audit chain verified: {} events, head={}", chain.len(), chain.head_hash());
                }
                Err(e) => {
                    eprintln!("Audit integrity check FAILED: {e}");
                    std::process::exit(2);
                }
            },
            Err(e) => {
                eprintln!("Failed to open store {db}: {e}");
                std::process::exit(1);
            }
        },
    }
}
