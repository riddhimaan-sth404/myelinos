//! `myelin` CLI: platform diagnostics, capability probing, and audit inspection (§28.1, §30.3).

use clap::{Parser, Subcommand};
use myelin_audit::EventAuthority;
use myelin_backend::DomainBackend;
use myelin_linux_backend::LinuxDomainBackend;
use myelin_package::PackageLayer;
use myelin_pkgmgr::PackageManager;
use myelin_store::PlatformStore;
use myelin_types::{ApiVersion, GenerationId};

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
    /// Query the running diagnostic daemon over its local Unix socket.
    #[cfg(target_os = "linux")]
    DaemonStatus,
    /// Create or list projects owned by your local account.
    #[cfg(target_os = "linux")]
    Project {
        #[command(subcommand)]
        action: ProjectCommands,
    },
    /// Verify tamper-evident audit chain in a SQLite WAL store
    VerifyAudit {
        /// Path to the Myelin SQLite store
        #[arg(long, default_value = "/var/lib/myelin-platform/platform.db")]
        db: String,
    },
    /// Dynamically manage isolated security domains
    Domain {
        #[command(subcommand)]
        action: DomainCommands,
    },
    /// Axon — unified Arch + AUR package manager backed by the immutable store
    Pkg {
        #[command(subcommand)]
        action: PkgCommands,
    },
    /// Show recent platform audit events
    Events {
        #[arg(long, default_value = "/var/lib/myelin-platform/platform.db")]
        db: String,
    },
    /// Export a sanitized diagnostic support bundle JSON
    SupportBundle {
        #[arg(long, default_value = "/var/lib/myelin-platform/platform.db")]
        db: String,
    },
}

#[cfg(target_os = "linux")]
#[derive(Subcommand)]
enum ProjectCommands {
    Create {
        name: String,
        /// Reuse the same UUID when retrying a creation whose outcome is unknown.
        #[arg(long)]
        request_id: Option<String>,
    },
    List,
}

#[derive(Subcommand)]
enum DomainCommands {
    /// List active and recorded security domains
    List,
    /// Create and provision a new isolated domain with in-domain canary verification
    Create {
        label: String,
        #[arg(long)]
        tier: Option<String>,
        #[arg(long, default_value_t = false)]
        allow_degraded: bool,
    },
    /// Run in-domain isolation canary verification on a domain
    Canary { domain_id: String },
    /// Freeze (suspend) a domain
    Freeze { domain_id: String },
    /// Resume a suspended domain
    Resume { domain_id: String },
    /// Terminate and destroy a domain
    Terminate { domain_id: String },
}

#[derive(Subcommand)]
enum PkgCommands {
    /// Sync Arch repository databases via libalpm
    Sync {
        #[arg(long)]
        force: bool,
    },
    /// Search Arch repos (libalpm) and AUR (RPC v5)
    Search { query: String },
    /// Show package details from Arch repos or AUR
    Info { package: String },
    /// Install a package into an isolated profile (never mutates base OS)
    Install {
        package: String,
        #[arg(long, default_value = "default")]
        profile: String,
    },
    /// Remove a package from a profile and publish a new generation
    Remove {
        package: String,
        #[arg(long, default_value = "default")]
        profile: String,
    },
    /// List packages installed in a profile
    List {
        #[arg(long, default_value = "default")]
        profile: String,
    },
    /// List immutable store generations
    Generations,
    /// Roll back to a verified generation
    Rollback {
        generation_id: String,
        #[arg(long, default_value = "default")]
        profile: String,
    },
    /// Verify content-addressed blobs and generations in the immutable store
    Verify,
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let bin_name = args
        .first()
        .and_then(|p| std::path::Path::new(p).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let cli = if bin_name == "axon" {
        let mut rewritten = Vec::with_capacity(args.len() + 1);
        rewritten.push(args.remove(0));
        rewritten.push("pkg".to_string());
        rewritten.extend(args);
        Cli::parse_from(rewritten)
    } else {
        Cli::parse()
    };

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
        #[cfg(target_os = "linux")]
        Commands::DaemonStatus => {
            use std::io::Read;
            use std::os::unix::net::UnixStream;
            use std::time::Duration;
            let result = (|| -> Result<myelin_api::DaemonStatus, Box<dyn std::error::Error>> {
                let stream = UnixStream::connect(myelin_api::diagnostics_socket())?;
                stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                let mut bytes = Vec::new();
                stream.take(65537).read_to_end(&mut bytes)?;
                if bytes.len() > 65536 {
                    return Err("oversized diagnostics response".into());
                }
                let report: myelin_api::DaemonStatus = serde_json::from_slice(&bytes)?;
                if !report.api_version.is_compatible_with(&ApiVersion::CURRENT) {
                    return Err("unsupported diagnostics version".into());
                }
                Ok(report)
            })();
            match result {
                Ok(report) if cli.json => println!("{}", serde_json::to_string_pretty(&report).unwrap()),
                Ok(report) => println!("myelind {} ({}) authenticated uid {}", report.api_version, report.backend.backend_name, report.peer_uid),
                Err(err) => { eprintln!("Daemon status unavailable: {err}"); std::process::exit(1); }
            }
        }
        #[cfg(target_os = "linux")]
        Commands::Project { action } => {
            if let Err(err) = run_projects(action, cli.json) {
                eprintln!("Project request failed: {err}");
                std::process::exit(1);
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
        Commands::VerifyAudit { db } => match PlatformStore::open_read_only(&db) {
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
        Commands::Pkg { action } => handle_pkg(action, cli.json),
        Commands::Domain { action } => {
            if let Err(err) = handle_domain(action, cli.json) {
                eprintln!("Domain operation failed: {err}");
                std::process::exit(1);
            }
        }
        Commands::Events { db } => match PlatformStore::open_read_only(&db) {
            Ok(store) => match store.load_audit_chain(EventAuthority::PlatformAudit) {
                Ok(chain) => {
                    let events = chain.records();
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(events).unwrap());
                    } else {
                        for ev in events.iter().rev().take(25).rev() {
                            println!("#{} {:?} {}", ev.sequence, ev.event_type, ev.timestamp);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Failed to load events: {e}");
                    std::process::exit(1);
                }
            },
            Err(e) => {
                eprintln!("Failed to open store {db}: {e}");
                std::process::exit(1);
            }
        },
        Commands::SupportBundle { db } => {
            let caps = LinuxDomainBackend::new().probe_capabilities().ok();
            let audit_summary = PlatformStore::open_read_only(&db)
                .and_then(|s| s.load_audit_chain(EventAuthority::PlatformAudit))
                .map(|c| serde_json::json!({ "events": c.len(), "head_hash": c.head_hash() }))
                .unwrap_or_else(|_| serde_json::json!({ "events": 0, "status": "unavailable" }));
            let bundle = serde_json::json!({
                "api_version": ApiVersion::CURRENT.to_string(),
                "os": std::env::consts::OS,
                "arch": std::env::consts::ARCH,
                "capabilities": caps,
                "audit": audit_summary,
            });
            println!("{}", serde_json::to_string_pretty(&bundle).unwrap());
        }
    }
}

fn default_platform_db() -> String {
    std::env::var("MYELIN_PLATFORM_DB")
        .unwrap_or_else(|_| "/var/lib/myelin-platform/platform.db".to_string())
}

#[cfg(target_os = "linux")]
fn call_platform_daemon(
    operation: myelin_api::PlatformOperation,
) -> Option<Result<myelin_api::ApiResponse, Box<dyn std::error::Error>>> {
    use std::io::Read;
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use myelin_api::{ApiResponse, PlatformClientEnvelope};
    use myelin_types::MyelinResult;

    let mut stream = UnixStream::connect(myelin_api::platform_socket()).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let env = PlatformClientEnvelope {
        schema_version: ApiVersion::CURRENT,
        idempotency_key: None,
        operation,
        human_approved: true,
    };
    if let Err(e) = serde_json::to_writer(&mut stream, &env) {
        return Some(Err(e.into()));
    }
    let _ = stream.shutdown(Shutdown::Write);
    let mut bytes = Vec::new();
    if let Err(e) = stream.take(1_048_576).read_to_end(&mut bytes) {
        return Some(Err(e.into()));
    }
    let res: MyelinResult<ApiResponse> = match serde_json::from_slice(&bytes) {
        Ok(r) => r,
        Err(e) => return Some(Err(e.into())),
    };
    Some(res.map_err(|e| format!("{:?}: {}", e.class, e.message).into()))
}

fn handle_domain(action: DomainCommands, json: bool) -> Result<(), Box<dyn std::error::Error>> {
    use myelin_audit::PlatformEventKind;
    use myelin_backend::{DomainSpec, NetworkMode};
    use myelin_domain::DomainManager;
    use myelin_resource::ResourceBudget;
    use myelin_types::{CorrelationId, DomainId, PrincipalId, SecurityTier, StateClass};

    #[cfg(target_os = "linux")]
    if myelin_api::platform_socket().exists() {
        use myelin_api::{ApiResponse, PlatformOperation};
        match &action {
            DomainCommands::List => {
                if let Some(res) = call_platform_daemon(PlatformOperation::ListDomains) {
                    if let ApiResponse::Domains(list) = res? {
                        if json {
                            println!("{}", serde_json::to_string_pretty(&list)?);
                        } else if list.is_empty() {
                            println!("No security domains configured.");
                        } else {
                            for d in list {
                                println!(
                                    "{}  label={:<18} desired={:?} actual={:?} tier={:?}",
                                    d.id, d.spec.label, d.desired_state, d.actual_state, d.spec.requested_tier
                                );
                            }
                        }
                        return Ok(());
                    }
                }
            }
            DomainCommands::Create { label, tier, allow_degraded } => {
                let effective_tier = tier.clone().unwrap_or_else(|| {
                    std::fs::read_to_string("/etc/myelin/default-tier")
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "standard".into())
                });
                let requested_tier = match effective_tier.to_lowercase().as_str() {
                    "strict" => SecurityTier::Strict,
                    "degraded" => SecurityTier::Degraded,
                    _ => SecurityTier::Standard,
                };
                let spec = DomainSpec {
                    owner: PrincipalId::parse("00000000-0000-0000-0000-000000000000").unwrap_or_else(|_| PrincipalId::new()),
                    label: label.clone(),
                    requested_tier,
                    allow_degraded: *allow_degraded,
                    budget: ResourceBudget::default(),
                    network_mode: NetworkMode::DefaultDeny,
                    writable_workspaces: Vec::new(),
                };
                if let Some(res) = call_platform_daemon(PlatformOperation::CreateDomain { spec }) {
                    if let ApiResponse::Domain(rec) = res? {
                        if json {
                            println!("{}", serde_json::to_string_pretty(&rec)?);
                        } else {
                            println!("Created & provisioned domain {} ({:?})", rec.id, rec.actual_state);
                        }
                        return Ok(());
                    }
                }
            }
            DomainCommands::Freeze { domain_id } => {
                let id = DomainId::parse(domain_id)?;
                if let Some(ApiResponse::Domains(list)) =
                    call_platform_daemon(PlatformOperation::ListDomains).transpose()?
                    && let Some(rec) = list.into_iter().find(|d| d.id == id)
                    && let Some(res) = call_platform_daemon(PlatformOperation::SuspendDomain {
                        domain_id: id,
                        expected_generation: rec.generation,
                    })
                    && let ApiResponse::Domain(updated) = res?
                {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&updated)?);
                    } else {
                        println!("Frozen domain {} ({:?})", updated.id, updated.actual_state);
                    }
                    return Ok(());
                }
            }
            DomainCommands::Resume { domain_id } => {
                let id = DomainId::parse(domain_id)?;
                if let Some(ApiResponse::Domains(list)) =
                    call_platform_daemon(PlatformOperation::ListDomains).transpose()?
                    && let Some(rec) = list.into_iter().find(|d| d.id == id)
                    && let Some(res) = call_platform_daemon(PlatformOperation::ResumeDomain {
                        domain_id: id,
                        expected_generation: rec.generation,
                    })
                    && let ApiResponse::Domain(updated) = res?
                {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&updated)?);
                    } else {
                        println!("Resumed domain {} ({:?})", updated.id, updated.actual_state);
                    }
                    return Ok(());
                }
            }
            DomainCommands::Terminate { domain_id } => {
                let id = DomainId::parse(domain_id)?;
                if let Some(res) = call_platform_daemon(PlatformOperation::DestroyDomain {
                    domain_id: id,
                    expected_generation: None,
                }) && let ApiResponse::Domain(updated) = res?
                {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&updated)?);
                    } else {
                        println!("Terminated domain {} ({:?})", updated.id, updated.actual_state);
                    }
                    return Ok(());
                }
            }
            DomainCommands::Canary { domain_id } => {
                let id = DomainId::parse(domain_id)?;
                if let Some(res) = call_platform_daemon(PlatformOperation::ReconcileDomain { domain_id: id })
                    && let ApiResponse::Reconciled { domain, outcome } = res?
                {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&domain)?);
                    } else {
                        println!("Reconciled {}: {:?}", domain.id, outcome);
                    }
                    return Ok(());
                }
            }
        }
    }

    let db_path = default_platform_db();
    let mut store = PlatformStore::open(&db_path)?;
    let backend = LinuxDomainBackend::new();
    let mut mgr = DomainManager::from_records(store.load_domains()?);
    let mut audit = store.load_audit_chain(EventAuthority::PlatformAudit)?;

    let mut persist = |rec: &myelin_domain::DomainRecord, kind: PlatformEventKind, msg: &str| -> Result<(), Box<dyn std::error::Error>> {
        let ev = audit.append(
            kind,
            CorrelationId::new(),
            StateClass::Domain,
            serde_json::json!({ "domain_id": rec.id.to_string(), "label": rec.spec.label, "state": format!("{:?}", rec.actual_state), "msg": msg }),
        )?;
        store.commit_domain_and_event(rec, &ev)?;
        Ok(())
    };

    match action {
        DomainCommands::List => {
            let list: Vec<_> = mgr.list().into_iter().cloned().collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else if list.is_empty() {
                println!("No security domains configured.");
            } else {
                for d in list {
                    println!(
                        "{}  label={:<18} desired={:?} actual={:?} tier={:?}",
                        d.id, d.spec.label, d.desired_state, d.actual_state, d.spec.requested_tier
                    );
                }
            }
        }
        DomainCommands::Create { label, tier, allow_degraded } => {
            let effective_tier = tier.unwrap_or_else(|| {
                std::fs::read_to_string("/etc/myelin/default-tier")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "standard".into())
            });
            let requested_tier = match effective_tier.to_lowercase().as_str() {
                "strict" => SecurityTier::Strict,
                "degraded" => SecurityTier::Degraded,
                _ => SecurityTier::Standard,
            };
            let spec = DomainSpec {
                owner: PrincipalId::new(),
                label,
                requested_tier,
                allow_degraded,
                budget: ResourceBudget::default(),
                network_mode: NetworkMode::DefaultDeny,
                writable_workspaces: Vec::new(),
            };
            let rec = mgr.create_and_prepare(&backend, spec)?;
            persist(&rec, PlatformEventKind::DomainReady, "created and canary-verified")?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rec)?);
            } else {
                println!("Created & provisioned domain {} ({:?})", rec.id, rec.actual_state);
            }
        }
        DomainCommands::Canary { domain_id } => {
            let id = DomainId::parse(&domain_id)?;
            let existing = mgr.get(id)?.clone();
            let _ = backend.create_domain(id, &existing.spec, existing.generation);
            let report = backend.prepare_domain(id)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Canary {}: passed={} ({})", report.domain_id, report.passed, report.details);
            }
        }
        DomainCommands::Freeze { domain_id } => {
            let id = DomainId::parse(&domain_id)?;
            let obj_gen = mgr.get(id)?.generation;
            let existing = mgr.get(id)?.clone();
            let _ = backend.create_domain(id, &existing.spec, obj_gen);
            let rec = mgr.suspend_domain(&backend, id, obj_gen)?;
            persist(&rec, PlatformEventKind::DomainSuspended, "domain frozen")?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rec)?);
            } else {
                println!("Frozen domain {} ({:?})", rec.id, rec.actual_state);
            }
        }
        DomainCommands::Resume { domain_id } => {
            let id = DomainId::parse(&domain_id)?;
            let existing = mgr.get(id)?.clone();
            let obj_gen = existing.generation;
            let _ = backend.create_domain(id, &existing.spec, obj_gen);
            let rec = mgr.resume_domain(&backend, id, obj_gen)?;
            persist(&rec, PlatformEventKind::DomainActivated, "domain resumed")?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rec)?);
            } else {
                println!("Resumed domain {} ({:?})", rec.id, rec.actual_state);
            }
        }
        DomainCommands::Terminate { domain_id } => {
            let id = DomainId::parse(&domain_id)?;
            let existing = mgr.get(id)?.clone();
            let obj_gen = existing.generation;
            let _ = backend.create_domain(id, &existing.spec, obj_gen);
            let rec = mgr.destroy_domain(&backend, id, Some(obj_gen))?;
            persist(&rec, PlatformEventKind::DomainDestroyed, "domain terminated")?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rec)?);
            } else {
                println!("Terminated domain {} ({:?})", rec.id, rec.actual_state);
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn run_projects(action: ProjectCommands, json: bool) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Read;
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    use myelin_api::{ProjectOperation, ProjectRequest};
    use myelin_store::ProjectRecord;
    use myelin_types::{MyelinResult, ProjectId};

    let mut operation = match action {
        ProjectCommands::Create { name, request_id } => ProjectOperation::Create {
            request_id: match request_id {
                Some(id) => ProjectId::parse(id.strip_prefix("prj_").unwrap_or(&id))?,
                None => ProjectId::new(),
            },
            name,
        },
        ProjectCommands::List => ProjectOperation::List { after: None },
    };
    let mut projects = Vec::new();
    loop {
        let listing = matches!(operation, ProjectOperation::List { .. });
        let mut stream = UnixStream::connect(myelin_api::project_socket())?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        serde_json::to_writer(&mut stream, &ProjectRequest { api_version: ApiVersion::CURRENT, operation })?;
        stream.shutdown(Shutdown::Write)?;
        let mut bytes = Vec::new();
        stream.take(524_289).read_to_end(&mut bytes)?;
        if bytes.len() > 524_288 {
            return Err("oversized project response".into());
        }
        let page: Vec<ProjectRecord> = serde_json::from_slice::<MyelinResult<_>>(&bytes)??;
        let next = page.last().map(|project| project.id);
        let exhausted = page.is_empty();
        projects.extend(page);
        if !listing || exhausted {
            break;
        }
        operation = ProjectOperation::List { after: next };
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&projects)?);
    } else {
        for project in projects {
            println!("{}\t{}", project.id, project.name);
        }
    }
    Ok(())
}

fn handle_pkg(action: PkgCommands, json: bool) {
    let mgr = match PackageManager::open_default() {
        Ok(m) => m,
        Err(e) => {
            eprintln!("Package store unavailable: {e}");
            std::process::exit(1);
        }
    };
    match action {
        PkgCommands::Sync { force } => {
            if let Err(e) = mgr.sync_arch_repos(force) {
                eprintln!("Sync failed: {e}");
                std::process::exit(1);
            }
            println!("Synced Arch repositories into isolated store.");
        }
        PkgCommands::Search { query } => match mgr.search(&query) {
            Ok(hits) if json => println!("{}", serde_json::to_string_pretty(&hits).unwrap()),
            Ok(hits) => {
                for p in hits {
                    println!("[{}] {} {} - {}", p.source_label(), p.name(), p.version(), p.description());
                }
            }
            Err(e) => {
                eprintln!("Search failed: {e}");
                std::process::exit(1);
            }
        },
        PkgCommands::Info { package } => match mgr.info(&package) {
            Ok(p) if json => println!("{}", serde_json::to_string_pretty(&p).unwrap()),
            Ok(p) => {
                println!("Name   : {}", p.name());
                println!("Version: {}", p.version());
                println!("Source : {}", p.source_label());
                println!("Desc   : {}", p.description());
                println!("Depends: {}", p.depends().join(", "));
            }
            Err(e) => {
                eprintln!("Info failed: {e}");
                std::process::exit(1);
            }
        },
        PkgCommands::Install { package, profile } => {
            match mgr.install(&package, &profile, PackageLayer::UserApp) {
                Ok((pkg, generation)) if json => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "package": pkg, "generation": generation })).unwrap());
                }
                Ok((pkg, generation)) => {
                    println!("Installed {} {} ({}) into profile '{}' -> generation {}", pkg.name, pkg.version, pkg.source, profile, generation.id);
                }
                Err(e) => {
                    eprintln!("Install failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        PkgCommands::Remove { package, profile } => match mgr.remove(&package, &profile) {
            Ok(generation) => println!("Removed {package} from '{profile}' -> generation {}", generation.id),
            Err(e) => {
                eprintln!("Remove failed: {e}");
                std::process::exit(1);
            }
        },
        PkgCommands::List { profile } => match mgr.list_profile(&profile) {
            Ok(state) if json => println!("{}", serde_json::to_string_pretty(&state).unwrap()),
            Ok(state) => {
                println!("Profile '{}' (layer {:?}, active gen {:?}):", state.name, state.layer, state.active_generation);
                for pkg in state.packages.values() {
                    println!("  {} {} [{}] -> {}", pkg.name, pkg.version, pkg.source, pkg.store_path.display());
                }
            }
            Err(e) => {
                eprintln!("List failed: {e}");
                std::process::exit(1);
            }
        },
        PkgCommands::Generations => match mgr.generations() {
            Ok(gens) if json => println!("{}", serde_json::to_string_pretty(&gens).unwrap()),
            Ok(gens) => {
                for g in gens {
                    println!("{} | verified={} promoted={} | {}", g.id, g.verified, g.promoted, g.published_at);
                }
            }
            Err(e) => {
                eprintln!("Generations failed: {e}");
                std::process::exit(1);
            }
        },
        PkgCommands::Rollback { generation_id, profile } => {
            let Ok(id) = GenerationId::parse(&generation_id) else {
                eprintln!("Invalid generation ID: {generation_id}");
                std::process::exit(1);
            };
            match mgr.rollback(id, &profile) {
                Ok(generation) => println!("Rolled back profile '{profile}' to generation {}", generation.id),
                Err(e) => {
                    eprintln!("Rollback failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        PkgCommands::Verify => match mgr.verify_store() {
            Ok(rep) if json => println!("{}", serde_json::to_string_pretty(&rep).unwrap()),
            Ok(rep) => {
                println!("Store verification: passed={} (blobs={}, generations={})", rep.passed, rep.blobs_checked, rep.generations_checked);
                if !rep.passed {
                    for err in rep.errors {
                        eprintln!("  ERROR: {err}");
                    }
                    std::process::exit(2);
                }
            }
            Err(e) => {
                eprintln!("Verify failed: {e}");
                std::process::exit(1);
            }
        },
    }
}
