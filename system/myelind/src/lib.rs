//! `myelind`: T0 unprivileged orchestrator (§7.3, §8.4, INV-02).
//!
//! Coordinates authenticated requests, T1 authorization, Domain lifecycle,
//! T2 signed-bundle execution, and durable SQLite WAL audit persistence.

use std::collections::HashMap;

use myelin_api::{ApiRequest, ApiResponse, PlatformOperation};
use myelin_audit::{AuditChain, EventAuthority, PlatformEventKind};
use myelin_backend::DomainBackend;
use myelin_domain::{DomainManager, DomainRecord, ReconciliationOutcome};
use myelin_identity::{AuthenticationContext, Principal};
use myelin_policy::{CapabilityOp, PolicyService};
use myelin_privileged_helpers::{T2Operation, T2PrivilegedHelper};
use myelin_store::PlatformStore;
use myelin_types::{
    CorrelationId, DomainId, ErrorClass, MyelinError, MyelinResult, PrincipalId, PrivilegeTier, StateClass,
};

/// T0 Orchestrator facade (§7.3).
pub struct MyelinDaemon<B: DomainBackend> {
    backend: B,
    principals: HashMap<PrincipalId, Principal>,
    pub policy: PolicyService,
    t2_helper: T2PrivilegedHelper,
    pub domains: DomainManager,
    pub audit: AuditChain,
    pub store: PlatformStore,
}

impl<B: DomainBackend> MyelinDaemon<B> {
    pub fn new(backend: B, store: PlatformStore) -> MyelinResult<Self> {
        let policy = PolicyService::new_software();
        let t2_helper = T2PrivilegedHelper::new(policy.verifying_key());
        let loaded_domains = store.load_domains()?;
        let audit = store.load_audit_chain(EventAuthority::PlatformAudit)?;

        let mut daemon = Self {
            backend,
            principals: HashMap::new(),
            policy,
            t2_helper,
            domains: DomainManager::from_records(loaded_domains),
            audit,
            store,
        };
        let mut ids: Vec<_> = daemon.domains.list().iter().map(|record| record.id).collect();
        ids.sort_unstable();
        for id in ids {
            daemon.reconcile_domain(id, CorrelationId::new())?;
        }
        Ok(daemon)
    }

    fn reconcile_domain(
        &mut self,
        id: DomainId,
        correlation: CorrelationId,
    ) -> MyelinResult<(DomainRecord, ReconciliationOutcome)> {
        let audit = &mut self.audit;
        let store = &mut self.store;
        self.domains.reconcile_and_commit(&self.backend, id, |record, outcome| {
            let kind = match outcome {
                ReconciliationOutcome::DomainLostRecorded => PlatformEventKind::DomainLost,
                ReconciliationOutcome::DegradedMarked(_) => PlatformEventKind::DomainDegraded,
                _ => PlatformEventKind::BackendCapabilityChanged,
            };
            let mut updated_audit = audit.clone();
            let event = updated_audit.append(
                kind,
                correlation,
                StateClass::Domain,
                serde_json::json!({
                    "domain_id": record.id,
                    "generation": record.generation.0,
                    "outcome": format!("{outcome:?}"),
                }),
            )?;
            store.commit_domain_and_event(record, &event)?;
            *audit = updated_audit;
            Ok(())
        })
    }

    pub fn register_principal(&mut self, principal: Principal) {
        self.principals.insert(principal.id, principal);
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Execute a typed, authenticated platform API request (§8.4).
    pub fn handle_request(&mut self, req: ApiRequest) -> MyelinResult<ApiResponse> {
        // Validate envelope (schema version, deadline, OS-backed live peer identity).
        req.validate_envelope()?;

        // Authenticate principal against OS peer credentials (INV-03).
        let principal = self.principals.get(&req.principal_id).ok_or_else(|| {
            MyelinError::new(ErrorClass::Unauthenticated, "unknown principal")
                .with_correlation(req.correlation_id)
        })?;
        let auth = AuthenticationContext::authenticate(
            principal,
            req.peer.clone(),
            req.execution_id,
        )?;
        self.record_admission(
            PlatformEventKind::PrincipalAuthenticated,
            req.correlation_id,
            serde_json::json!({ "principal_id": auth.principal_id, "request_id": req.request_id }),
        )?;

        // Admission-time authorization (INV-04).
        if let Some(required_op) = req.operation.required_capability() {
            if let Err(err) = self.authorize_op(&auth, &req, required_op) {
                self.record_admission(
                    PlatformEventKind::AuthorizationDenied,
                    req.correlation_id,
                    serde_json::json!({
                        "principal_id": req.principal_id,
                        "request_id": req.request_id,
                        "op": format!("{required_op:?}"),
                        "reason": err.message,
                    }),
                )?;
                return Err(err);
            }
            self.record_admission(
                PlatformEventKind::AuthorizationGranted,
                req.correlation_id,
                serde_json::json!({
                    "principal_id": auth.principal_id,
                    "request_id": req.request_id,
                    "op": format!("{required_op:?}"),
                    "target_domain": req.operation.target_domain(),
                    "grant_id": req.token.as_ref().map(|token| token.grant_id),
                }),
            )?;
        }

        // A cached response discloses the result of an authorized operation. Check
        // the caller's current grant before reserving a key or returning a receipt.
        let Some(key) = &req.idempotency_key else {
            return self.authorize_and_dispatch(&auth, &req);
        };
        let digest = myelin_core::ContentDigest::of_canonical(&req.operation)?;
        if let Some(receipt) = self.store.reserve_command(
            req.request_id, auth.principal_id, auth.execution_id, key, digest.as_hex(),
        )? {
            if let Some(json) = receipt.response_json {
                return serde_json::from_str::<MyelinResult<ApiResponse>>(&json)
                    .map_err(|e| MyelinError::new(ErrorClass::RecoveryRequired, e.to_string()))?;
            }
            return Ok(ApiResponse::CommandStatus {
                command_id: receipt.command_id, status: receipt.status,
            });
        }
        let result = self.authorize_and_dispatch(&auth, &req);
        let json = serde_json::to_string(&result)
            .map_err(|e| MyelinError::new(ErrorClass::RecoveryRequired, e.to_string()))?;
        self.store.finish_command(req.request_id, result.is_ok(), &json)?;
        result
    }

    fn record_admission(
        &mut self,
        kind: PlatformEventKind,
        correlation: CorrelationId,
        payload: serde_json::Value,
    ) -> MyelinResult<()> {
        let mut next = self.audit.clone();
        let event = next.append(kind, correlation, StateClass::System, payload)?;
        self.store.append_event(&event)?;
        self.audit = next;
        Ok(())
    }

    fn authorize_and_dispatch(&mut self, auth: &AuthenticationContext, req: &ApiRequest) -> MyelinResult<ApiResponse> {
        // A database lock wait may have consumed the deadline or token lifetime.
        req.validate_envelope()?;
        if req.operation.is_mutating()
            && let Some(required_op) = req.operation.required_capability()
        {
            self.authorize_op(auth, req, required_op)?;
        }
        self.dispatch_operation(req)
    }

    fn authorize_op(
        &self,
        auth: &AuthenticationContext,
        req: &ApiRequest,
        required_op: CapabilityOp,
    ) -> MyelinResult<()> {
        if let PlatformOperation::CreateDomain { spec } = &req.operation
            && spec.owner != auth.principal_id
            && !spec.owner.as_uuid().is_nil()
        {
            return Err(MyelinError::new(
                ErrorClass::Unauthorized,
                "a Domain creation grant cannot assign ownership to another principal",
            ).with_correlation(req.correlation_id));
        }
        let token = req.token.as_ref().ok_or_else(|| {
            MyelinError::new(
                ErrorClass::CapabilityMissing,
                format!("operation {required_op:?} requires a capability token"),
            )
            .with_correlation(req.correlation_id)
        })?;

        self.policy.authorize(
            auth,
            token,
            required_op,
            req.operation.target_domain(),
            req.operation.target_generation(),
            false, // A caller flag is not an independently verified approval receipt.
        )
    }

    fn dispatch_operation(&mut self, req: &ApiRequest) -> MyelinResult<ApiResponse> {
        match &req.operation {
            PlatformOperation::ProbeCapabilities => {
                let caps = self.backend.probe_capabilities()?;
                Ok(ApiResponse::Capabilities(caps))
            }
            PlatformOperation::CreateDomain { spec } => {
                let mut bound_spec = spec.clone();
                if bound_spec.owner.as_uuid().is_nil() {
                    bound_spec.owner = req.principal_id;
                }
                let record = self.domains.create_and_prepare(&self.backend, bound_spec.clone())?;
                // Compile T1 bundle and invoke T2 privileged helper (never direct T0->T2).
                let caps = self.backend.probe_capabilities()?;
                let bundle = self.policy.compile_policy_bundle(
                    record.id,
                    record.generation,
                    bound_spec.requested_tier,
                    bound_spec.budget.clone(),
                    !matches!(bound_spec.network_mode, myelin_backend::NetworkMode::DefaultDeny),
                    caps.as_control_list(),
                )?;
                self.t2_helper.execute_typed_op(
                    PrivilegeTier::T1,
                    &bundle,
                    T2Operation::SetupNamespaces {
                        domain_id: record.id,
                    },
                )?;
                self.t2_helper.execute_typed_op(
                    PrivilegeTier::T1,
                    &bundle,
                    T2Operation::ConfigureCgroup {
                        domain_id: record.id,
                    },
                )?;
                self.t2_helper.execute_typed_op(
                    PrivilegeTier::T1,
                    &bundle,
                    T2Operation::ApplyNetworkPolicy {
                        domain_id: record.id,
                    },
                )?;

                let evt = self.audit.append(
                    PlatformEventKind::DomainReady,
                    req.correlation_id,
                    StateClass::Domain,
                    serde_json::json!({
                        "domain_id": record.id,
                        "generation": record.generation.0,
                        "tier": format!("{:?}", bound_spec.requested_tier),
                    }),
                )?;
                self.store.commit_domain_and_event(&record, &evt)?;
                Ok(ApiResponse::Domain(record))
            }
            PlatformOperation::StartExecution {
                domain_id,
                expected_generation,
                exec_spec,
            } => {
                let record = self.domains.start_execution(
                    &self.backend,
                    *domain_id,
                    *expected_generation,
                    exec_spec,
                )?;
                let evt = self.audit.append(
                    PlatformEventKind::DomainActivated,
                    req.correlation_id,
                    StateClass::Domain,
                    serde_json::json!({
                        "domain_id": record.id,
                        "execution_id": exec_spec.execution_id,
                        "generation": record.generation.0,
                    }),
                )?;
                self.store.commit_domain_and_event(&record, &evt)?;
                Ok(ApiResponse::Domain(record))
            }
            PlatformOperation::InspectDomain { domain_id } => {
                let observed = self.backend.inspect_domain(*domain_id)?;
                Ok(ApiResponse::DomainObserved(observed))
            }
            PlatformOperation::SuspendDomain {
                domain_id,
                expected_generation,
            } => {
                let record = self.domains.suspend_domain(
                    &self.backend,
                    *domain_id,
                    *expected_generation,
                )?;
                let evt = self.audit.append(
                    PlatformEventKind::DomainSuspended,
                    req.correlation_id,
                    StateClass::Domain,
                    serde_json::json!({
                        "domain_id": record.id,
                        "generation": record.generation.0,
                    }),
                )?;
                self.store.commit_domain_and_event(&record, &evt)?;
                Ok(ApiResponse::Domain(record))
            }
            PlatformOperation::ResumeDomain {
                domain_id,
                expected_generation,
            } => {
                let record = self.domains.resume_domain(
                    &self.backend,
                    *domain_id,
                    *expected_generation,
                )?;
                let evt = self.audit.append(
                    PlatformEventKind::DomainActivated,
                    req.correlation_id,
                    StateClass::Domain,
                    serde_json::json!({
                        "domain_id": record.id,
                        "generation": record.generation.0,
                    }),
                )?;
                self.store.commit_domain_and_event(&record, &evt)?;
                Ok(ApiResponse::Domain(record))
            }
            PlatformOperation::DestroyDomain {
                domain_id,
                expected_generation,
            } => {
                let record = self.domains.destroy_domain(
                    &self.backend,
                    *domain_id,
                    *expected_generation,
                )?;
                if let Ok(caps) = self.backend.probe_capabilities()
                    && let Ok(bundle) = self.policy.compile_policy_bundle(
                        record.id,
                        record.generation,
                        record.spec.requested_tier,
                        record.spec.budget.clone(),
                        false,
                        caps.as_control_list(),
                    )
                {
                    let _ = self.t2_helper.execute_typed_op(
                        PrivilegeTier::T1,
                        &bundle,
                        T2Operation::TeardownDomain {
                            domain_id: record.id,
                        },
                    );
                }
                let evt = self.audit.append(
                    PlatformEventKind::DomainDestroyed,
                    req.correlation_id,
                    StateClass::Domain,
                    serde_json::json!({
                        "domain_id": record.id,
                        "residuals": record.residuals,
                    }),
                )?;
                self.store.commit_domain_and_event(&record, &evt)?;
                Ok(ApiResponse::Domain(record))
            }
            PlatformOperation::ReconcileDomain { domain_id } => {
                let (record, outcome) = self.reconcile_domain(*domain_id, req.correlation_id)?;
                Ok(ApiResponse::Reconciled {
                    domain: record,
                    outcome,
                })
            }
            PlatformOperation::CollectMetrics { domain_id } => {
                let metrics = self.backend.collect_metrics(*domain_id)?;
                Ok(ApiResponse::Metrics(metrics))
            }
            PlatformOperation::ListDomains => {
                let list = self.domains.list().into_iter().filter(|d| d.spec.owner == req.principal_id).cloned().collect();
                Ok(ApiResponse::Domains(list))
            }
            PlatformOperation::QueryCommand { idempotency_key } => {
                let rec = self
                    .store
                    .find_command_by_idempotency(req.principal_id, req.execution_id, idempotency_key)?
                    .ok_or_else(|| {
                        MyelinError::new(ErrorClass::ObjectNotFound, "command not found")
                    })?;
                Ok(ApiResponse::CommandStatus {
                    command_id: rec.command_id,
                    status: rec.status,
                })
            }
        }
    }
}
