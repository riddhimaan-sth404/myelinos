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

/// Real local TCP proxy enforcing `EgressProxyGate` on incoming HTTP/CONNECT requests (§9.2).
pub struct EgressProxyServer {
    gate: EgressProxyGate,
    listener: std::net::TcpListener,
}

impl EgressProxyServer {
    pub fn bind(bind_addr: &str, policy: EgressProxyPolicy) -> MyelinResult<Self> {
        let listener = std::net::TcpListener::bind(bind_addr).map_err(|e| {
            MyelinError::new(ErrorClass::ResourceUnavailable, format!("bind egress proxy: {e}"))
        })?;
        Ok(Self {
            gate: EgressProxyGate::new(policy),
            listener,
        })
    }

    pub fn local_addr(&self) -> MyelinResult<std::net::SocketAddr> {
        self.listener.local_addr().map_err(|e| {
            MyelinError::new(ErrorClass::ResourceUnavailable, format!("egress local_addr: {e}"))
        })
    }

    /// Accept and enforce policy on a single HTTP/CONNECT connection.
    pub fn serve_one(&self) -> MyelinResult<()> {
        use std::io::{BufRead, BufReader, Write};
        let (mut stream, _) = self.listener.accept().map_err(|e| {
            MyelinError::new(ErrorClass::ResourceUnavailable, format!("accept: {e}"))
        })?;
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| {
            MyelinError::new(ErrorClass::ResourceUnavailable, e.to_string())
        })?);
        let mut first_line = String::new();
        let _ = reader.read_line(&mut first_line);
        let mut parts = first_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let target = parts.next().unwrap_or("");
        let (host, port) = parse_host_port(target);
        match self.gate.check_request(&host, port, method, first_line.len()) {
            Ok(()) => {
                if method.eq_ignore_ascii_case("CONNECT") {
                    if let Ok(mut upstream) = std::net::TcpStream::connect((host.as_str(), port)) {
                        let _ = stream.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n");
                        let mut up_clone = upstream.try_clone().ok();
                        let mut st_clone = stream.try_clone().ok();
                        if let (Some(mut u), Some(mut s)) = (up_clone.take(), st_clone.take()) {
                            std::thread::spawn(move || {
                                let _ = std::io::copy(&mut s, &mut u);
                            });
                            let _ = std::io::copy(&mut upstream, &mut stream);
                        }
                    } else {
                        let _ = stream.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n");
                    }
                } else {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
                }
            }
            Err(err) => {
                let body = format!("{{\"error\":\"{}\"}}", err.message);
                let resp = format!(
                    "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        }
        Ok(())
    }
}

fn parse_host_port(target: &str) -> (String, u16) {
    let trimmed = target
        .strip_prefix("http://")
        .or_else(|| target.strip_prefix("https://"))
        .unwrap_or(target);
    let authority = trimmed.split('/').next().unwrap_or(trimmed);
    if let Some((h, p)) = authority.rsplit_once(':')
        && let Ok(port) = p.parse::<u16>()
    {
        return (h.to_string(), port);
    }
    let default_port = if target.starts_with("https://") { 443 } else { 80 };
    (authority.to_string(), default_port)
}
