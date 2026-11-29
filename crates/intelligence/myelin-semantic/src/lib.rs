//! Phase 7: Rebuildable derived AST/symbol index (§14.1, INV-15).

use std::collections::BTreeMap;

use myelin_types::StateClass;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolEntry {
    pub symbol: String,
    pub file_path: String,
    pub line: usize,
}

/// Derived, rebuildable symbol index (INV-15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticIndex {
    pub state_class: StateClass,
    pub symbols: BTreeMap<String, Vec<SymbolEntry>>,
}

impl SemanticIndex {
    /// Rebuild the index deterministically from authoritative source files (INV-15).
    pub fn rebuild_from_sources(files: &BTreeMap<String, String>) -> Self {
        let mut symbols: BTreeMap<String, Vec<SymbolEntry>> = BTreeMap::new();
        for (path, content) in files {
            for (idx, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("pub fn ").or_else(|| trimmed.strip_prefix("fn "))
                    && let Some(name) = rest.split('(').next()
                {
                    let name = name.trim().to_string();
                    symbols.entry(name.clone()).or_default().push(SymbolEntry {
                        symbol: name,
                        file_path: path.clone(),
                        line: idx + 1,
                    });
                }
            }
        }
        Self {
            state_class: StateClass::Derived,
            symbols,
        }
    }
}
