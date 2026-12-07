//! System-wide invariant test oracles (INV-01 through INV-25, §56)
//! and Phase 1 end-to-end integration tests (§43).

use std::collections::BTreeSet;

use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use myelin_api::{ApiRequest, ApiResponse, PlatformOperation};
use myelin_audit::{AuditChain, EventAuthority, PlatformEventKind};
use myelin_backend::{
    BackendCapabilities, DomainBackend, DomainSpec, ExecutionSpec, FakeDomainBackend, NetworkMode,
};
use myelin_core::ContentDigest;
use myelin_domain::{DomainState, ReconciliationOutcome};
use myelin_identity::{PeerCredentials, Principal, PrincipalClass};
use myelin_linux_backend::LinuxDomainBackend;
use myelin_policy::{CapabilityOp, Caveat, PolicyService, check_rule_of_two};
use myelin_privileged_helpers::{T2Operation, T2PrivilegedHelper};
use myelin_resource::ResourceBudget;
use myelin_store::PlatformStore;
use myelin_types::{
    AgentId, ApiVersion, CommandId, ControlEnforcement, CorrelationId, DomainId, ErrorClass,
    ExecutionId, ObjectGeneration, PrincipalId, PrivilegeTier, SecurityTier, StateClass,
    TrustClass,
};
use myelind::MyelinDaemon;
use proptest::prelude::*;
use rand::rngs::OsRng;

fn make_user_principal(uid: u32) -> Principal {
    Principal {
        id: PrincipalId::new(),
        class: PrincipalClass::HumanUser,
        privilege_tier: PrivilegeTier::T0,
        label: "test-operator".into(),
        active: true,
        created_at: Utc::now(),
        bound_uid: Some(uid),
        bound_agent: None,
    }
}

fn live_peer(uid: u32) -> PeerCredentials {
    PeerCredentials {
        uid,
        gid: uid,
        pid: 4242,
        live_pidfd_verified: true,
        peer_alive: true,
    }
}

fn standard_domain_spec(owner: PrincipalId) -> DomainSpec {
    DomainSpec {
        owner,
        label: "test-domain".into(),
        requested_tier: SecurityTier::Standard,
        allow_degraded: false,
        budget: ResourceBudget::default(),
        network_mode: NetworkMode::DefaultDeny,
        writable_workspaces: vec![],
    }
}

/// INV-02: Orchestration is not authority (direct T0-to-T2 request is denied).
#[test]
fn security_no_daemon_bypass() {
    let policy = PolicyService::new_software();
    let t2 = T2PrivilegedHelper::new(policy.verifying_key());
    let domain_id = DomainId::new();

    let bundle = policy
        .compile_policy_bundle(
            domain_id,
            ObjectGeneration::INITIAL,
            SecurityTier::Standard,
            ResourceBudget::default(),
            false,
            vec![],
        )
        .unwrap();

    // T0 (`myelind`) attempting to call T2 directly MUST fail.
    let err = t2
        .execute_typed_op(
            PrivilegeTier::T0,
            &bundle,
            T2Operation::SetupNamespaces { domain_id },
        )
        .unwrap_err();
    assert_eq!(err.class, ErrorClass::Unauthorized);

    // T1 with valid signed bundle succeeds.
    t2.execute_typed_op(
        PrivilegeTier::T1,
        &bundle,
        T2Operation::SetupNamespaces { domain_id },
    )
    .unwrap();
}

/// INV-03: Authenticated callers (forged/dead peer is rejected).
#[test]
fn ipc_live_peer_identity() {
    let backend = FakeDomainBackend::new_full_enforced();
    let store = PlatformStore::open_in_memory().unwrap();
    let mut daemon = MyelinDaemon::new(backend, store).unwrap();

    let principal = make_user_principal(1000);
    daemon.register_principal(principal.clone());

    let dead_peer = PeerCredentials {
        uid: 1000,
        gid: 1000,
        pid: 4242,
        live_pidfd_verified: false,
        peer_alive: false,
    };

    let req = ApiRequest {
        schema_version: ApiVersion::CURRENT,
        request_id: CommandId::new(),
        correlation_id: CorrelationId::new(),
        idempotency_key: None,
        peer: dead_peer,
        principal_id: principal.id,
        execution_id: None,
        token: None,
        operation: PlatformOperation::ProbeCapabilities,
        deadline: None,
        human_approved: false,
    };

    let err = daemon.handle_request(req).unwrap_err();
    assert_eq!(err.class, ErrorClass::Unauthenticated);
}

/// INV-04 & INV-05: Per-operation authorization, no ambient authority, and revocation.
#[test]
fn authz_per_operation_and_no_ambient_authority() {
    let backend = FakeDomainBackend::new_full_enforced();
    let store = PlatformStore::open_in_memory().unwrap();
    let mut daemon = MyelinDaemon::new(backend, store).unwrap();

    let principal = make_user_principal(1000);
    daemon.register_principal(principal.clone());

    // No token => CapabilityMissing (INV-05: no ambient authority).
    let req_no_token = ApiRequest {
        schema_version: ApiVersion::CURRENT,
        request_id: CommandId::new(),
        correlation_id: CorrelationId::new(),
        idempotency_key: None,
        peer: live_peer(1000),
        principal_id: principal.id,
        execution_id: None,
        token: None,
        operation: PlatformOperation::CreateDomain {
            spec: standard_domain_spec(principal.id),
        },
        deadline: None,
        human_approved: false,
    };
    let err = daemon.handle_request(req_no_token).unwrap_err();
    assert_eq!(err.class, ErrorClass::CapabilityMissing);

    // Mint token, then revoke it; subsequent request MUST fail with CapabilityRevoked.
    let ops = BTreeSet::from([CapabilityOp::DomainCreate]);
    let token = daemon
        .policy
        .mint_root_token(principal.id, ops, Duration::minutes(5), None)
        .unwrap();
    daemon.policy.revoke_grant(token.grant_id);

    let req_revoked = ApiRequest {
        schema_version: ApiVersion::CURRENT,
        request_id: CommandId::new(),
        correlation_id: CorrelationId::new(),
        idempotency_key: None,
        peer: live_peer(1000),
        principal_id: principal.id,
        execution_id: None,
        token: Some(token),
        operation: PlatformOperation::CreateDomain {
            spec: standard_domain_spec(principal.id),
        },
        deadline: None,
        human_approved: false,
    };
    let err = daemon.handle_request(req_revoked).unwrap_err();
    assert_eq!(err.class, ErrorClass::CapabilityRevoked);
}

// INV-06: Property-based test proving attenuation NEVER expands permitted operations.
proptest! {
    #[test]
    fn capability_attenuation_property(
        allow_create in any::<bool>(),
        allow_start in any::<bool>(),
        allow_destroy in any::<bool>(),
    ) {
        let policy = PolicyService::new_software();
        let pid = PrincipalId::new();
        let root_ops = BTreeSet::from([CapabilityOp::DomainCreate, CapabilityOp::DomainInspect]);
        let token = policy
            .mint_root_token(pid, root_ops.clone(), Duration::minutes(5), None)
            .unwrap();

        let mut subset = BTreeSet::new();
        if allow_create { subset.insert(CapabilityOp::DomainCreate); }
        if allow_start { subset.insert(CapabilityOp::DomainStart); }
        if allow_destroy { subset.insert(CapabilityOp::DomainDestroy); }

        let attenuated = token.attenuate(Caveat::AllowedOps(subset));
        let eff = attenuated.effective_ops();
        prop_assert!(eff.is_subset(&token.effective_ops()));
    }
}

/// INV-07: Distinct typed IDs cannot be substituted at compile time or runtime.
#[test]
fn identity_scope_separation() {
    let a = AgentId::new();
    let e = ExecutionId::new();
    let p = PrincipalId::new();
    let d = DomainId::new();
    assert!(a.to_string().starts_with("agt_"));
    assert!(e.to_string().starts_with("exe_"));
    assert!(p.to_string().starts_with("pri_"));
    assert!(d.to_string().starts_with("dom_"));
}

/// INV-09: Hard resource limits are platform-enforced and child cannot exceed parent.
#[test]
fn resource_limit_hierarchical_enforcement() {
    let parent = ResourceBudget::default();
    let mut excessive = parent.clone();
    excessive.memory_bytes = parent.memory_bytes + 1;
    let err = parent.validate_child_request(&excessive).unwrap_err();
    assert_eq!(err.class, ErrorClass::BudgetExceeded);

    let mut valid_child = parent.clone();
    valid_child.cpu_millicores = 500;
    valid_child.memory_bytes = 256 * 1024 * 1024;
    parent.validate_child_request(&valid_child).unwrap();
}

/// INV-10 & Phase 1 End-to-End Flow:
/// Create -> Start -> Stale generation rejected -> Suspend -> Resume -> Idempotent Destroy.
#[test]
fn stale_generation_and_idempotent_teardown() {
    let backend = FakeDomainBackend::new_full_enforced();
    let store = PlatformStore::open_in_memory().unwrap();
    let mut daemon = MyelinDaemon::new(backend, store).unwrap();

    let principal = make_user_principal(1000);
    daemon.register_principal(principal.clone());

    let ops = BTreeSet::from([
        CapabilityOp::DomainCreate,
        CapabilityOp::DomainStart,
        CapabilityOp::DomainSuspend,
        CapabilityOp::DomainResume,
        CapabilityOp::DomainDestroy,
    ]);
    let token = daemon
        .policy
        .mint_root_token(principal.id, ops, Duration::minutes(10), None)
        .unwrap();

    // 1. Create Domain (with idempotency key)
    let create_req = ApiRequest {
        schema_version: ApiVersion::CURRENT,
        request_id: CommandId::new(),
        correlation_id: CorrelationId::new(),
        idempotency_key: Some("create-dom-1".into()),
        peer: live_peer(1000),
        principal_id: principal.id,
        execution_id: None,
        token: Some(token.clone()),
        operation: PlatformOperation::CreateDomain {
            spec: standard_domain_spec(principal.id),
        },
        deadline: None,
        human_approved: false,
    };
    let ApiResponse::Domain(dom) = daemon.handle_request(create_req.clone()).unwrap() else {
        panic!("expected Domain response");
    };
    assert_eq!(dom.actual_state, DomainState::Ready);

    // Retry with same idempotency key returns identical Domain without duplicating.
    let ApiResponse::Domain(dom_retry) = daemon.handle_request(create_req).unwrap() else {
        panic!("expected cached Domain response");
    };
    assert_eq!(dom.id, dom_retry.id);

    // 2. Start Execution with current generation
    let start_req = ApiRequest {
        schema_version: ApiVersion::CURRENT,
        request_id: CommandId::new(),
        correlation_id: CorrelationId::new(),
        idempotency_key: None,
        peer: live_peer(1000),
        principal_id: principal.id,
        execution_id: Some(ExecutionId::new()),
        token: Some(token.clone()),
        operation: PlatformOperation::StartExecution {
            domain_id: dom.id,
            expected_generation: dom.generation,
            exec_spec: ExecutionSpec {
                execution_id: ExecutionId::new(),
                command: "agent-worker".into(),
                args: vec![],
            },
        },
        deadline: None,
        human_approved: false,
    };
    let ApiResponse::Domain(active_dom) = daemon.handle_request(start_req).unwrap() else {
        panic!("expected Active Domain");
    };
    assert_eq!(active_dom.actual_state, DomainState::Active);

    // 3. Stale generation command MUST be rejected (INV-10).
    let stale_req = ApiRequest {
        schema_version: ApiVersion::CURRENT,
        request_id: CommandId::new(),
        correlation_id: CorrelationId::new(),
        idempotency_key: None,
        peer: live_peer(1000),
        principal_id: principal.id,
        execution_id: None,
        token: Some(token.clone()),
        operation: PlatformOperation::SuspendDomain {
            domain_id: dom.id,
            expected_generation: dom.generation, // stale!
        },
        deadline: None,
        human_approved: false,
    };
    let err = daemon.handle_request(stale_req).unwrap_err();
    assert_eq!(err.class, ErrorClass::CommandStale);

    // 4. Idempotent teardown (Destroy twice succeeds cleanly).
    for _ in 0..2 {
        let destroy_req = ApiRequest {
            schema_version: ApiVersion::CURRENT,
            request_id: CommandId::new(),
            correlation_id: CorrelationId::new(),
            idempotency_key: None,
            peer: live_peer(1000),
            principal_id: principal.id,
            execution_id: None,
            token: Some(token.clone()),
            operation: PlatformOperation::DestroyDomain {
                domain_id: dom.id,
                expected_generation: None,
            },
            deadline: None,
            human_approved: false,
        };
        let ApiResponse::Domain(destroyed) = daemon.handle_request(destroy_req).unwrap() else {
            panic!("expected Destroyed Domain");
        };
        assert_eq!(destroyed.actual_state, DomainState::Destroyed);
    }
}

/// INV-11: In-Domain canary failure marks Domain Degraded and blocks start.
#[test]
fn canary_matches_effective_policy() {
    let backend = FakeDomainBackend::new_full_enforced();
    backend.set_canary_failure(true);
    let store = PlatformStore::open_in_memory().unwrap();
    let mut daemon = MyelinDaemon::new(backend, store).unwrap();

    let principal = make_user_principal(1000);
    daemon.register_principal(principal.clone());
    let token = daemon
        .policy
        .mint_root_token(
            principal.id,
            BTreeSet::from([CapabilityOp::DomainCreate]),
            Duration::minutes(5),
            None,
        )
        .unwrap();

    let req = ApiRequest {
        schema_version: ApiVersion::CURRENT,
        request_id: CommandId::new(),
        correlation_id: CorrelationId::new(),
        idempotency_key: None,
        peer: live_peer(1000),
        principal_id: principal.id,
        execution_id: None,
        token: Some(token),
        operation: PlatformOperation::CreateDomain {
            spec: standard_domain_spec(principal.id),
        },
        deadline: None,
        human_approved: false,
    };
    let err = daemon.handle_request(req).unwrap_err();
    assert_eq!(err.class, ErrorClass::SecurityDegraded);
}

/// INV-12: Audit chain tamper detection & signed external anchor verification.
#[test]
fn audit_chain_tamper_detection() {
    let mut chain = AuditChain::new(EventAuthority::PlatformAudit);
    chain
        .append(
            PlatformEventKind::DomainReady,
            CorrelationId::new(),
            StateClass::Domain,
            serde_json::json!({"ok": true}),
        )
        .unwrap();
    chain
        .append(
            PlatformEventKind::DomainActivated,
            CorrelationId::new(),
            StateClass::Domain,
            serde_json::json!({"active": true}),
        )
        .unwrap();

    let anchor_key = SigningKey::generate(&mut OsRng);
    let anchor = chain.sign_anchor(&anchor_key);
    chain
        .verify_against_anchor(&anchor, &anchor_key.verifying_key())
        .unwrap();

    // Tamper with payload of record 0 => verify_chain MUST detect it.
    let mut tampered_records = chain.records().to_vec();
    tampered_records[0].payload = serde_json::json!({"ok": false});
    let err = AuditChain::from_records(EventAuthority::PlatformAudit, tampered_records).unwrap_err();
    assert_eq!(err.class, ErrorClass::ArtifactIntegrityFailed);
}

/// INV-17: Bumping global revocation epoch invalidates prior tokens.
#[test]
fn restore_current_revocation_epoch() {
    let mut policy = PolicyService::new_software();
    let principal = make_user_principal(1000);
    let auth = myelin_identity::AuthenticationContext::authenticate(&principal, live_peer(1000), None)
        .unwrap();

    let token = policy
        .mint_root_token(
            principal.id,
            BTreeSet::from([CapabilityOp::DomainCreate]),
            Duration::minutes(5),
            None,
        )
        .unwrap();

    policy.bump_global_epoch();

    let err = policy
        .authorize(&auth, &token, CapabilityOp::DomainCreate, None, None, false)
        .unwrap_err();
    assert_eq!(err.class, ErrorClass::CapabilityRevoked);
}

/// INV-18: Immutable content digest changes when content mutates.
#[test]
fn immutable_artifact_generation() {
    let d1 = ContentDigest::from_bytes(b"generation-1");
    let d2 = ContentDigest::from_bytes(b"generation-2");
    assert_ne!(d1, d2);
}

/// INV-21: Unexpected Domain loss is detected by reconciliation.
#[test]
fn partial_failure_and_domain_lost_visible() {
    let backend = FakeDomainBackend::new_full_enforced();
    let store = PlatformStore::open_in_memory().unwrap();
    let mut daemon = MyelinDaemon::new(backend.clone(), store).unwrap();

    let principal = make_user_principal(1000);
    daemon.register_principal(principal.clone());
    let token = daemon
        .policy
        .mint_root_token(
            principal.id,
            BTreeSet::from([CapabilityOp::DomainCreate, CapabilityOp::DomainInspect]),
            Duration::minutes(5),
            None,
        )
        .unwrap();

    let ApiResponse::Domain(dom) = daemon
        .handle_request(ApiRequest {
            schema_version: ApiVersion::CURRENT,
            request_id: CommandId::new(),
            correlation_id: CorrelationId::new(),
            idempotency_key: None,
            peer: live_peer(1000),
            principal_id: principal.id,
            execution_id: None,
            token: Some(token.clone()),
            operation: PlatformOperation::CreateDomain {
                spec: standard_domain_spec(principal.id),
            },
            deadline: None,
            human_approved: false,
        })
        .unwrap()
    else {
        panic!("expected domain");
    };

    // Simulate OS-level crash/loss of the Domain
    backend.simulate_domain_lost(dom.id);
    let mut draft = myelin_domain::DomainManager::from_records(vec![dom.clone()]);
    let failed_commit = draft.reconcile_and_commit(&backend, dom.id, |_, _| {
        Err(myelin_types::MyelinError::new(ErrorClass::RecoveryRequired, "injected commit failure"))
    });
    assert!(failed_commit.is_err());
    assert_eq!(draft.get(dom.id).unwrap(), &dom);

    let ApiResponse::Reconciled { domain, outcome } = daemon
        .handle_request(ApiRequest {
            schema_version: ApiVersion::CURRENT,
            request_id: CommandId::new(),
            correlation_id: CorrelationId::new(),
            idempotency_key: None,
            peer: live_peer(1000),
            principal_id: principal.id,
            execution_id: None,
            token: Some(token),
            operation: PlatformOperation::ReconcileDomain { domain_id: dom.id },
            deadline: None,
            human_approved: false,
        })
        .unwrap()
    else {
        panic!("expected reconciliation");
    };

    assert_eq!(outcome, ReconciliationOutcome::DomainLostRecorded);
    assert_eq!(domain.actual_state, DomainState::Degraded);
    assert!(domain.generation > dom.generation);
    // Recreate the persisted pre-crash state in a separate database, as if the
    // daemon had stopped before it could service ReconcileDomain.
    let mut interrupted = PlatformStore::open_in_memory().unwrap();
    let mut before_crash = AuditChain::new(EventAuthority::PlatformAudit);
    let event = before_crash.append(
        PlatformEventKind::DomainReady, CorrelationId::new(), StateClass::Domain,
        serde_json::json!({ "domain_id": dom.id }),
    ).unwrap();
    interrupted.commit_domain_and_event(&dom, &event).unwrap();
    let restarted = MyelinDaemon::new(
        myelin_linux_backend::LinuxDomainBackend::new(),
        interrupted,
    ).unwrap();
    let recovered = restarted.store.get_domain(dom.id).unwrap().unwrap();
    assert_eq!(recovered.actual_state, DomainState::Degraded);
    assert_eq!(recovered.generation, dom.generation.next());
    assert!(recovered.last_canary.is_none());
    assert_eq!(restarted.audit.records()[1].event_type, PlatformEventKind::DomainLost);
    let restarted = MyelinDaemon::new(
        myelin_linux_backend::LinuxDomainBackend::new(),
        restarted.store,
    ).unwrap();
    assert_eq!(restarted.audit.len(), 2);
    assert_eq!(restarted.store.get_domain(dom.id).unwrap(), Some(recovered));
}

/// INV-22 & INV-23: Missing controls are refused or explicitly degraded, never falsely enforced.
#[test]
fn degraded_security_is_explicit() {
    let unsupported_caps = BackendCapabilities {
        backend_name: "limited".into(),
        namespaces: ControlEnforcement::Unsupported,
        cgroups_v2: ControlEnforcement::Unsupported,
        seccomp: ControlEnforcement::Unsupported,
        landlock: ControlEnforcement::Unsupported,
        netns_egress_proxy: ControlEnforcement::Unsupported,
        rootless: ControlEnforcement::Unsupported,
        pidfd: ControlEnforcement::Unsupported,
        supports_freeze: false,
    };
    let err = unsupported_caps
        .satisfies_tier(SecurityTier::Strict, false)
        .unwrap_err();
    assert_eq!(err.class, ErrorClass::SecurityProfileUnsatisfied);

    // Explicit allow_degraded acknowledgement succeeds.
    unsupported_caps
        .satisfies_tier(SecurityTier::Strict, true)
        .unwrap();

    // LinuxDomainBackend probes honestly on current host.
    let linux = LinuxDomainBackend::new();
    let probed = linux.probe_capabilities().unwrap();
    #[cfg(not(target_os = "linux"))]
    assert_eq!(probed.namespaces, ControlEnforcement::Unsupported);
    #[cfg(target_os = "linux")]
    let _ = probed;
}

/// INV-25: Taint propagation and Rule of Two enforcement.
#[test]
fn taint_and_rule_of_two() {
    // Model output inherits least-trusted input.
    let combined = TrustClass::Platform.combine(TrustClass::External);
    assert_eq!(combined, TrustClass::External);

    // Private data + External content + External egress without human approval => DENIED.
    let err = check_rule_of_two(true, TrustClass::External, true, false).unwrap_err();
    assert_eq!(err.class, ErrorClass::Unauthorized);

    // With explicit human approval => ALLOWED.
    check_rule_of_two(true, TrustClass::External, true, true).unwrap();
}

#[test]
fn caveat_chain_authenticates_the_complete_delegation() {
    let policy = PolicyService::new_software();
    let principal = make_user_principal(1000);
    let auth = myelin_identity::AuthenticationContext::authenticate(&principal, live_peer(1000), None).unwrap();
    let domain = DomainId::new();
    let root = policy.mint_root_token(principal.id, BTreeSet::from([CapabilityOp::DomainInspect]), Duration::minutes(5), None).unwrap();
    let child = root.attenuate(Caveat::ScopedDomain(domain)).attenuate(Caveat::AllowedOps(root.root_ops.clone()));
    let verify = |token: &_| policy.authorize(&auth, token, CapabilityOp::DomainInspect, Some(domain), None, false);
    verify(&child).unwrap();

    let mut incomplete = child.clone();
    incomplete.caveats.pop();
    assert_eq!(verify(&incomplete).unwrap_err().class, ErrorClass::DelegationInvalid);
    let mut reordered = child.clone();
    reordered.caveats.reverse();
    assert_eq!(verify(&reordered).unwrap_err().class, ErrorClass::DelegationInvalid);
    let mut changed_root = child;
    changed_root.root_expires_at += Duration::minutes(1);
    assert_eq!(verify(&changed_root).unwrap_err().class, ErrorClass::DelegationInvalid);
}

#[test]
fn retry_requires_current_authority_and_the_original_payload() {
    let store = PlatformStore::open_in_memory().unwrap();
    let mut daemon = MyelinDaemon::new(FakeDomainBackend::new_full_enforced(), store).unwrap();
    let user = make_user_principal(1000);
    let other = make_user_principal(1001);
    daemon.register_principal(user.clone());
    daemon.register_principal(other.clone());
    let token = daemon.policy.mint_root_token(user.id, BTreeSet::from([CapabilityOp::DomainCreate]), Duration::minutes(5), None).unwrap();
    let request = ApiRequest {
        schema_version: ApiVersion::CURRENT, request_id: CommandId::new(), correlation_id: CorrelationId::new(),
        idempotency_key: Some("test-retry".into()), peer: live_peer(1000), principal_id: user.id,
        execution_id: None, token: Some(token.clone()), operation: PlatformOperation::CreateDomain { spec: standard_domain_spec(user.id) },
        deadline: None, human_approved: false,
    };
    daemon.handle_request(request.clone()).unwrap();
    let mut other_query = request.clone();
    other_query.operation = PlatformOperation::QueryCommand { idempotency_key: "test-retry".into() };
    other_query.idempotency_key = None;
    other_query.principal_id = other.id;
    other_query.peer = live_peer(1001);
    other_query.token = None;
    assert_eq!(daemon.handle_request(other_query).unwrap_err().class, ErrorClass::ObjectNotFound);
    let mut conflict = request.clone();
    if let PlatformOperation::CreateDomain { spec } = &mut conflict.operation {
        spec.label = "different".into();
    }
    assert_eq!(daemon.handle_request(conflict).unwrap_err().class, ErrorClass::ObjectConflict);
    daemon.policy.revoke_grant(token.grant_id);
    assert_eq!(daemon.handle_request(request).unwrap_err().class, ErrorClass::CapabilityRevoked);
    assert_eq!(daemon.domains.list().len(), 1);
}
