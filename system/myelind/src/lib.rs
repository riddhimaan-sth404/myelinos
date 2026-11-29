//! `myelind`: T0 unprivileged orchestrator (§7.3, §8.4, INV-02).
//!
//! Coordinates authenticated requests, T1 authorization, Domain lifecycle,
//! T2 signed-bundle execution, and durable SQLite WAL audit persistence.

use std::collections::HashMap;

use myelin_api::{ApiRequest, ApiResponse, PlatformOperation};
use myelin_audit::{AuditChain, EventAuthority, PlatformEventKind};
use myelin_backend::DomainBackend;
use myelin_domain::DomainManager;
use myelin_identity::{AuthenticationContext, Principal};
use myelin_policy::{CapabilityOp, PolicyService};
use myelin_privileged_helpers::{T2Operation, T2PrivilegedHelper};
use myelin_store::PlatformStore;
use myelin_types::{
    ErrorClass, MyelinError, MyelinResult, PrincipalId, PrivilegeTier, StateClass,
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

        Ok(Self {
            backend,
            principals: HashMap::new(),
            policy,
            t2_helper,
            domains: DomainManager::from_records(loaded_domains),
            audit,
            store,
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
        // 1. Validate envelope (schema version, deadline, OS-backed live peer identity).
        req.validate_envelope()?;

        // 2. Idempotency deduplication for retryable mutations (§8.4).
        if let Some(ref key) = req.idempotency_key
            && let Some(existing) = self.store.find_command_by_idempotency(key)?
            && let Some(resp_json) = existing.response_json
        {
            let cached: ApiResponse = serde_json::from_str(&resp_json).map_err(|e| {
                MyelinError::new(ErrorClass::InvalidInput, format!("cached response error: {e}"))
            })?;
            return Ok(cached);
        }

        // 3. Authenticate principal against OS peer credentials (INV-03).
        let principal = self.principals.get(&req.principal_id).ok_or_else(|| {
            MyelinError::new(ErrorClass::Unauthenticated, "unknown principal")
                .with_correlation(req.correlation_id)
        })?;
        let auth = AuthenticationContext::authenticate(
            principal,
            req.peer.clone(),
            req.execution_id,
        )?;

        // 4. Admission-time authorization (INV-04).
        if let Some(required_op) = req.operation.required_capability() {
            if let Err(err) = self.authorize_op(&auth, &req, required_op) {
                let deny_evt = self.audit.append(
                    PlatformEventKind::AuthorizationDenied,
                    req.correlation_id,
                    StateClass::System,
                    serde_json::json!({
                        "principal_id": req.principal_id,
                        "op": format!("{required_op:?}"),
                        "reason": err.message,
                    }),
                )?;
                self.store.append_event(&deny_evt)?;
                return Err(err);
            }
        }

        // 5. Commit-time revalidation for mutating operations (INV-04).
        if req.operation.is_mutating()
            && let Some(required_op) = req.operation.required_capability()
        {
            self.authorize_op(&auth, &req, required_op)?;
        }

        // 6. Execute operation and commit state + audit event atomically (§15.3, INV-13).
        let response = self.dispatch_operation(&req)?;

        if let Some(ref key) = req.idempotency_key {
            let resp_json = serde_json::to_string(&response).map_err(|e| {
                MyelinError::new(ErrorClass::InvalidInput, e.to_string())
            })?;
            self.store.save_command_result(
                req.request_id,
                key,
                "Committed",
                Some(&resp_json),
            )?;
        }

        Ok(response)
    }

    fn authorize_op(
        &self,
        auth: &AuthenticationContext,
        req: &ApiRequest,
        required_op: CapabilityOp,
    ) -> MyelinResult<()> {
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
            req.human_approved,
        )
    }

    fn dispatch_operation(&mut self, req: &ApiRequest) -> MyelinResult<ApiResponse> {
        match &req.operation {
            PlatformOperation::ProbeCapabilities => {
                let caps = self.backend.probe_capabilities()?;
                Ok(ApiResponse::Capabilities(caps))
            }
            PlatformOperation::CreateDomain { spec } => {
                let record = self.domains.create_and_prepare(&self.backend, spec.clone())?;
                // Compile T1 bundle and invoke T2 privileged helper (never direct T0->T2).
                let caps = self.backend.probe_capabilities()?;
                let bundle = self.policy.compile_policy_bundle(
                    record.id,
                    record.generation,
                    spec.requested_tier,
                    spec.budget.clone(),
                    !matches!(spec.network_mode, myelin_backend::NetworkMode::DefaultDeny),
                    caps.as_control_list(),
                )?;
                self.t2_helper.execute_typed_op(
                    PrivilegeTier::T1,
                    &bundle,
                    T2Operation::SetupNamespaces {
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
                        "tier": format!("{:?}", spec.requested_tier),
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
                let (record, outcome) = self.domains.reconcile(&self.backend, *domain_id)?;
                let kind = match &outcome {
                    myelin_domain::ReconciliationOutcome::DomainLostRecorded => {
                        PlatformEventKind::DomainLost
                    }
                    myelin_domain::ReconciliationOutcome::DegradedMarked(_) => {
                        PlatformEventKind::DomainDegraded
                    }
                    _ => PlatformEventKind::BackendCapabilityChanged,
                };
                let evt = self.audit.append(
                    kind,
                    req.correlation_id,
                    StateClass::Domain,
                    serde_json::json!({
                        "domain_id": record.id,
                        "outcome": format!("{outcome:?}"),
                    }),
                )?;
                self.store.commit_domain_and_event(&record, &evt)?;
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
                let list = self.domains.list().into_iter().cloned().collect();
                Ok(ApiResponse::Domains(list))
            }
            PlatformOperation::QueryCommand { idempotency_key } => {
                let rec = self
                    .store
                    .find_command_by_idempotency(idempotency_key)?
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
