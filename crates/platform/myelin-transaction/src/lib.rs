//! Phase 5: Multi-step transaction orchestration, prepare/commit,
//! saga compensation, and partial-completion recording (§5.9, §14.3, INV-21).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use myelin_types::{ErrorClass, MyelinError, MyelinResult, TransactionId};
use serde::{Deserialize, Serialize};

/// Canonical transaction lifecycle (§14.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TransactionState {
    Requested,
    Validating,
    Prepared,
    Applying,
    Verifying,
    Committed,
    Failed,
    Compensating,
    RecoveryRequired,
    Aborted,
    Recovered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OperationGuarantee {
    Atomic,
    Idempotent,
    Compensatable,
    BestEffort,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransactionStep {
    pub name: String,
    pub guarantee: OperationGuarantee,
    pub completed: bool,
    pub compensated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransactionRecord {
    pub id: TransactionId,
    pub scope: String,
    pub state: TransactionState,
    pub steps: Vec<TransactionStep>,
    pub failure_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Transaction coordinator (§14.3, INV-21).
#[derive(Default)]
pub struct TransactionManager {
    txs: HashMap<TransactionId, TransactionRecord>,
}

impl TransactionManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(
        &mut self,
        scope: impl Into<String>,
        step_specs: Vec<(&str, OperationGuarantee)>,
    ) -> TransactionRecord {
        let now = Utc::now();
        let steps = step_specs
            .into_iter()
            .map(|(name, guarantee)| TransactionStep {
                name: name.to_string(),
                guarantee,
                completed: false,
                compensated: false,
            })
            .collect();

        let rec = TransactionRecord {
            id: TransactionId::new(),
            scope: scope.into(),
            state: TransactionState::Prepared,
            steps,
            failure_reason: None,
            created_at: now,
            updated_at: now,
        };
        self.txs.insert(rec.id, rec.clone());
        rec
    }

    pub fn mark_step_completed(&mut self, id: TransactionId, idx: usize) -> MyelinResult<()> {
        let tx = self.txs.get_mut(&id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "transaction not found")
        })?;
        let step = tx.steps.get_mut(idx).ok_or_else(|| {
            MyelinError::new(ErrorClass::InvalidInput, "step index out of bounds")
        })?;
        tx.state = TransactionState::Applying;
        step.completed = true;
        tx.updated_at = Utc::now();
        Ok(())
    }

    pub fn commit(&mut self, id: TransactionId) -> MyelinResult<&TransactionRecord> {
        let tx = self.txs.get_mut(&id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "transaction not found")
        })?;
        if tx.steps.iter().any(|s| !s.completed) {
            return Err(MyelinError::new(
                ErrorClass::OperationPartiallyCompleted,
                "cannot commit transaction with incomplete steps",
            ));
        }
        tx.state = TransactionState::Committed;
        tx.updated_at = Utc::now();
        Ok(tx)
    }

    /// Record failure and run deterministic compensation across completed steps (§14.3, INV-21).
    pub fn fail_and_compensate(
        &mut self,
        id: TransactionId,
        reason: impl Into<String>,
    ) -> MyelinResult<&TransactionRecord> {
        let tx = self.txs.get_mut(&id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "transaction not found")
        })?;
        tx.state = TransactionState::Compensating;
        tx.failure_reason = Some(reason.into());

        let mut all_compensated = true;
        for step in tx.steps.iter_mut().rev() {
            if step.completed {
                match step.guarantee {
                    OperationGuarantee::Atomic
                    | OperationGuarantee::Idempotent
                    | OperationGuarantee::Compensatable => {
                        step.compensated = true;
                    }
                    OperationGuarantee::BestEffort => {
                        all_compensated = false;
                    }
                }
            }
        }

        tx.state = if all_compensated {
            TransactionState::Aborted
        } else {
            TransactionState::RecoveryRequired
        };
        tx.updated_at = Utc::now();
        Ok(tx)
    }

    pub fn get(&self, id: TransactionId) -> MyelinResult<&TransactionRecord> {
        self.txs.get(&id).ok_or_else(|| {
            MyelinError::new(ErrorClass::ObjectNotFound, "transaction not found")
        })
    }
}
