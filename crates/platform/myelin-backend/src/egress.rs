//! Per-Domain egress proxy policy (§9.2, Appendix D):
//! Host/port allow-lists, HTTP method restrictions, request-size/rate limits,
//! single permitted DNS resolver, and loopback denial.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use myelin_types::{ErrorClass, MyelinError, MyelinResult};
use serde::{Deserialize, Serialize};

/// Allow-listed egress rule for a single host:port (§9.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EgressAllowRule {
    pub host: String,
    pub port: u16,
    pub allowed_methods: BTreeSet<String>,
}

/// Per-Domain egress proxy configuration (§9.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EgressProxyPolicy {
    pub default_deny: bool,
    pub deny_host_loopback: bool,
    pub permitted_dns_resolver: String,
    pub max_request_bytes: usize,
    pub max_requests_per_minute: u32,
    pub allow_rules: Vec<EgressAllowRule>,
}

impl Default for EgressProxyPolicy {
    fn default() -> Self {
        Self {
            default_deny: true,
            deny_host_loopback: true,
            permitted_dns_resolver: "127.0.0.53:53".into(),
            max_request_bytes: 1024 * 1024, // 1 MiB
            max_requests_per_minute: 60,
            allow_rules: Vec::new(),
        }
    }
}

/// Deterministic egress proxy gate (§9.2).
#[derive(Debug, Clone)]
pub struct EgressProxyGate {
    policy: EgressProxyPolicy,
    request_counts: Arc<Mutex<HashMap<String, u32>>>,
}

impl EgressProxyGate {
    pub fn new(policy: EgressProxyPolicy) -> Self {
        Self {
            policy,
            request_counts: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Evaluate an outbound request from a Domain against the egress proxy policy.
    pub fn check_request(
        &self,
        host: &str,
        port: u16,
        method: &str,
        payload_bytes: usize,
    ) -> MyelinResult<()> {
        if self.policy.deny_host_loopback && is_loopback_host(host) {
            return Err(MyelinError::new(
                ErrorClass::Unauthorized,
                format!("egress proxy denied loopback destination {host}:{port}"),
            ));
        }

        if payload_bytes > self.policy.max_request_bytes {
            return Err(MyelinError::new(
                ErrorClass::QuotaExceeded,
                format!(
                    "egress payload {} bytes exceeds limit {} bytes",
                    payload_bytes, self.policy.max_request_bytes
                ),
            ));
        }

        let method_upper = method.to_ascii_uppercase();
        let matched = self.policy.allow_rules.iter().find(|r| {
            r.host.eq_ignore_ascii_case(host)
                && r.port == port
                && r.allowed_methods.contains(&method_upper)
        });

        if matched.is_none() && self.policy.default_deny {
            return Err(MyelinError::new(
                ErrorClass::Unauthorized,
                format!("egress proxy default-deny blocked {method_upper} {host}:{port}"),
            ));
        }

        let mut counts = self.request_counts.lock().unwrap();
        let key = format!("{host}:{port}");
        let count = counts.entry(key).or_insert(0);
        if *count >= self.policy.max_requests_per_minute {
            return Err(MyelinError::new(
                ErrorClass::QuotaExceeded,
                format!("egress rate limit exceeded for {host}:{port}"),
            ));
        }
        *count += 1;

        Ok(())
    }

    pub fn check_dns_resolver(&self, resolver: &str) -> MyelinResult<()> {
        if resolver != self.policy.permitted_dns_resolver {
            return Err(MyelinError::new(
                ErrorClass::Unauthorized,
                format!(
                    "DNS resolver {resolver} denied; only {} is permitted",
                    self.policy.permitted_dns_resolver
                ),
            ));
        }
        Ok(())
    }
}

fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    h == "localhost" || h == "::1" || h == "[::1]" || h.starts_with("127.")
}
