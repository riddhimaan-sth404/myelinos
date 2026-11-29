//! Phase 7: Policy-controlled web requests and content extraction (§18.2, §22, INV-25).

use myelin_backend::egress::EgressProxyGate;
use myelin_types::{MyelinResult, TrustClass};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebContent {
    pub host: String,
    pub port: u16,
    pub body: String,
    /// All web content is permanently tagged TrustClass::External (INV-25).
    pub trust: TrustClass,
}

pub struct PolicyWebClient {
    egress: EgressProxyGate,
}

impl PolicyWebClient {
    pub fn new(egress: EgressProxyGate) -> Self {
        Self { egress }
    }

    pub fn validate_fetch(&self, host: &str, port: u16, method: &str) -> MyelinResult<()> {
        self.egress.check_request(host, port, method, 0)
    }

    pub fn tag_response(host: impl Into<String>, port: u16, body: impl Into<String>) -> WebContent {
        WebContent {
            host: host.into(),
            port,
            body: body.into(),
            trust: TrustClass::External,
        }
    }
}
