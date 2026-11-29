//! Phase 7: Provenance-aware memory store with contradiction links,
//! time-T belief queries, and untrusted-source weight guards (§17.7, INV-25).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use myelin_types::{ErrorClass, EventId, MyelinError, MyelinResult, TrustClass};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MemorySourceKind {
    ObservedFact,
    Inference,
    Correction,
    ExternalSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryItem {
    pub id: Uuid,
    pub key: String,
    pub value: String,
    pub source_kind: MemorySourceKind,
    pub trust: TrustClass,
    pub confidence: f32,
    pub provenance_events: Vec<EventId>,
    pub supersedes: Option<Uuid>,
    pub contradicts: Vec<Uuid>,
    pub recorded_at: DateTime<Utc>,
}

/// Provenance-aware knowledge store (§17.7).
#[derive(Default)]
pub struct MemoryStore {
    items: HashMap<Uuid, MemoryItem>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a memory item. Untrusted external sources are capped at low confidence (§17.7).
    pub fn write(
        &mut self,
        key: impl Into<String>,
        value: impl Into<String>,
        source_kind: MemorySourceKind,
        trust: TrustClass,
        requested_confidence: f32,
        provenance_events: Vec<EventId>,
    ) -> MemoryItem {
        let confidence = match trust {
            TrustClass::External | TrustClass::Model => requested_confidence.min(0.35),
            _ => requested_confidence.clamp(0.0, 1.0),
        };
        let item = MemoryItem {
            id: Uuid::now_v7(),
            key: key.into(),
            value: value.into(),
            source_kind,
            trust,
            confidence,
            provenance_events,
            supersedes: None,
            contradicts: Vec::new(),
            recorded_at: Utc::now(),
        };
        self.items.insert(item.id, item.clone());
        item
    }

    /// Link a contradiction between two beliefs (§17.7).
    pub fn mark_contradiction(&mut self, a: Uuid, b: Uuid) -> MyelinResult<()> {
        if !self.items.contains_key(&a) || !self.items.contains_key(&b) {
            return Err(MyelinError::new(
                ErrorClass::ObjectNotFound,
                "memory item not found for contradiction link",
            ));
        }
        self.items.get_mut(&a).unwrap().contradicts.push(b);
        self.items.get_mut(&b).unwrap().contradicts.push(a);
        Ok(())
    }

    /// Query what the agent believed for `key` at time `t` (§17.7).
    pub fn belief_at(&self, key: &str, t: DateTime<Utc>) -> Vec<&MemoryItem> {
        let mut matches: Vec<&MemoryItem> = self
            .items
            .values()
            .filter(|m| m.key == key && m.recorded_at <= t)
            .collect();
        matches.sort_by_key(|m| m.recorded_at);
        matches
    }
}
