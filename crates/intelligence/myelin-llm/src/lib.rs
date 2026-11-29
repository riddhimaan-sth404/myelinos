//! Phase 7: Model provider interface, router, usage accounting,
//! and recorded-response deterministic replay (§22, §24, §49).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use myelin_types::{ErrorClass, MyelinError, MyelinResult, TrustClass};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRequest {
    pub prompt: String,
    pub input_trust: TrustClass,
    pub max_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelResponse {
    pub provider: String,
    pub model: String,
    pub content: String,
    /// Model output inherits the least-trusted class of any input (§22, INV-25).
    pub output_trust: TrustClass,
    pub input_tokens: u32,
    pub output_tokens: u32,
}

pub trait ModelProvider: Send + Sync {
    fn provider_name(&self) -> &str;
    fn infer(&self, req: &ModelRequest) -> MyelinResult<ModelResponse>;
}

/// Deterministic recorded-response provider for replay tests (§24, §35.6).
#[derive(Clone)]
pub struct RecordedResponseProvider {
    name: String,
    model: String,
    queue: Arc<Mutex<VecDeque<String>>>,
}

impl RecordedResponseProvider {
    pub fn new(name: impl Into<String>, model: impl Into<String>, responses: Vec<String>) -> Self {
        Self {
            name: name.into(),
            model: model.into(),
            queue: Arc::new(Mutex::new(responses.into())),
        }
    }
}

impl ModelProvider for RecordedResponseProvider {
    fn provider_name(&self) -> &str {
        &self.name
    }

    fn infer(&self, req: &ModelRequest) -> MyelinResult<ModelResponse> {
        let content = self.queue.lock().unwrap().pop_front().ok_or_else(|| {
            MyelinError::new(
                ErrorClass::ReplayUnsafe,
                "recorded response queue exhausted",
            )
        })?;

        Ok(ModelResponse {
            provider: self.name.clone(),
            model: self.model.clone(),
            content,
            output_trust: req.input_trust.combine(TrustClass::Model),
            input_tokens: (req.prompt.len() / 4) as u32,
            output_tokens: 32,
        })
    }
}

/// Usage/cost accounting and budget-bounded router (§22, §49).
pub struct ModelRouter {
    total_tokens_used: u64,
    token_budget: u64,
}

impl ModelRouter {
    pub fn new(token_budget: u64) -> Self {
        Self {
            total_tokens_used: 0,
            token_budget,
        }
    }

    pub fn route(
        &mut self,
        provider: &dyn ModelProvider,
        req: &ModelRequest,
    ) -> MyelinResult<ModelResponse> {
        if self.total_tokens_used >= self.token_budget {
            return Err(MyelinError::new(
                ErrorClass::BudgetExceeded,
                "model router token budget exhausted",
            ));
        }
        let resp = provider.infer(req)?;
        self.total_tokens_used += u64::from(resp.input_tokens + resp.output_tokens);
        Ok(resp)
    }

    pub fn total_tokens_used(&self) -> u64 {
        self.total_tokens_used
    }
}
