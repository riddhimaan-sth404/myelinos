//! Durable SQLite WAL store with transactional outbox, idempotency records,
//! and rebuildable derived projections (§15.3, §34, INV-12, INV-13, INV-15).

use std::path::Path;

use myelin_audit::{AuditChain, AuditEventEnvelope, EventAuthority};
use myelin_domain::DomainRecord;
use myelin_types::{CommandId, DomainId, ErrorClass, ExecutionId, MyelinError, MyelinResult, PrincipalId};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

/// Persisted command execution state for idempotency and restart recovery (§8.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRecord {
    pub command_id: CommandId,
    pub idempotency_key: String,
    pub operation_digest: String,
    pub status: String,
    pub response_json: Option<String>,
}

/// Authoritative SQLite WAL store (§15.3, §34).
pub struct PlatformStore {
    conn: Connection,
}

impl PlatformStore {
    /// Open or create a SQLite store at `path` with WAL mode and FULL durability.
    pub fn open(path: impl AsRef<Path>) -> MyelinResult<Self> {
        let conn = Connection::open(path).map_err(sqlite_err)?;
        Self::init(conn)
    }

    /// Open an in-memory SQLite store (for fast deterministic tests).
    pub fn open_in_memory() -> MyelinResult<Self> {
        let conn = Connection::open_in_memory().map_err(sqlite_err)?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> MyelinResult<Self> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = FULL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS audit_events (
                sequence INTEGER PRIMARY KEY,
                authority TEXT NOT NULL,
                event_id TEXT NOT NULL UNIQUE,
                envelope_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS outbox (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                event_id TEXT NOT NULL UNIQUE,
                published INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS domains (
                domain_id TEXT PRIMARY KEY,
                record_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS commands (
                command_id TEXT PRIMARY KEY,
                idempotency_key TEXT NOT NULL UNIQUE,
                status TEXT NOT NULL,
                response_json TEXT
            );

            CREATE TABLE IF NOT EXISTS scoped_commands (
                command_id TEXT NOT NULL PRIMARY KEY,
                principal_id TEXT NOT NULL,
                execution_id TEXT NOT NULL,
                idempotency_key TEXT NOT NULL,
                operation_digest TEXT NOT NULL,
                status TEXT NOT NULL CHECK(status IN ('InProgress','Committed','Failed')),
                response_json TEXT,
                UNIQUE (principal_id, execution_id, idempotency_key)
            );
            ",
        )
        .map_err(sqlite_err)?;

        Ok(Self { conn })
    }

    /// Atomically commit a Domain state update, its durable audit event, and an outbox row (§15.3).
    pub fn commit_domain_and_event(
        &mut self,
        domain: &DomainRecord,
        event: &AuditEventEnvelope,
    ) -> MyelinResult<()> {
        let domain_json = serde_json::to_string(domain).map_err(json_err)?;
        let event_json = serde_json::to_string(event).map_err(json_err)?;

        let tx = self.conn.transaction().map_err(sqlite_err)?;
        tx.execute(
            "INSERT INTO domains (domain_id, record_json) VALUES (?1, ?2)
             ON CONFLICT(domain_id) DO UPDATE SET record_json = excluded.record_json",
            params![domain.id.to_string(), domain_json],
        )
        .map_err(sqlite_err)?;

        tx.execute(
            "INSERT INTO audit_events (sequence, authority, event_id, envelope_json)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                event.sequence as i64,
                format!("{:?}", event.authority),
                event.event_id.to_string(),
                event_json,
            ],
        )
        .map_err(sqlite_err)?;

        tx.execute(
            "INSERT INTO outbox (event_id, published) VALUES (?1, 0)",
            params![event.event_id.to_string()],
        )
        .map_err(sqlite_err)?;

        tx.commit().map_err(sqlite_err)?;
        Ok(())
    }

    /// Append an audit event and outbox row without modifying a domain projection.
    pub fn append_event(&mut self, event: &AuditEventEnvelope) -> MyelinResult<()> {
        let event_json = serde_json::to_string(event).map_err(json_err)?;
        let tx = self.conn.transaction().map_err(sqlite_err)?;
        tx.execute(
            "INSERT INTO audit_events (sequence, authority, event_id, envelope_json)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                event.sequence as i64,
                format!("{:?}", event.authority),
                event.event_id.to_string(),
                event_json,
            ],
        )
        .map_err(sqlite_err)?;
        tx.execute(
            "INSERT INTO outbox (event_id, published) VALUES (?1, 0)",
            params![event.event_id.to_string()],
        )
        .map_err(sqlite_err)?;
        tx.commit().map_err(sqlite_err)?;
        Ok(())
    }

    /// Load and verify the persisted audit chain for an authority (INV-12).
    pub fn load_audit_chain(&self, authority: EventAuthority) -> MyelinResult<AuditChain> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT envelope_json FROM audit_events WHERE authority = ?1 ORDER BY sequence ASC",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map(params![format!("{authority:?}")], |row| {
                let raw: String = row.get(0)?;
                Ok(raw)
            })
            .map_err(sqlite_err)?;

        let mut records = Vec::new();
        for row in rows {
            let raw = row.map_err(sqlite_err)?;
            let env: AuditEventEnvelope = serde_json::from_str(&raw).map_err(json_err)?;
            records.push(env);
        }
        AuditChain::from_records(authority, records)
    }

    pub fn load_domains(&self) -> MyelinResult<Vec<DomainRecord>> {
        let mut stmt = self
            .conn
            .prepare("SELECT record_json FROM domains")
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(sqlite_err)?;
        let mut out = Vec::new();
        for row in rows {
            let raw = row.map_err(sqlite_err)?;
            out.push(serde_json::from_str(&raw).map_err(json_err)?);
        }
        Ok(out)
    }

    pub fn get_domain(&self, id: DomainId) -> MyelinResult<Option<DomainRecord>> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT record_json FROM domains WHERE domain_id = ?1",
                params![id.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        match raw {
            Some(s) => Ok(Some(serde_json::from_str(&s).map_err(json_err)?)),
            None => Ok(None),
        }
    }

    /// Reserve the key before any effect. Another worker or retry observes the
    /// receipt, including after a crash between dispatch and finalization.
    pub fn reserve_command(
        &mut self,
        command_id: CommandId,
        principal: PrincipalId,
        execution: Option<ExecutionId>,
        key: &str,
        digest: &str,
    ) -> MyelinResult<Option<CommandRecord>> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sqlite_err)?;
        // Old receipts lack the principal and payload needed for a safe replay.
        let legacy: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM commands WHERE idempotency_key=?1 OR command_id=?2)",
            params![key, command_id.to_string()], |r| r.get(0)
        ).map_err(sqlite_err)?;
        if legacy {
            return Err(MyelinError::new(ErrorClass::RecoveryRequired, "legacy command needs reconciliation"));
        }
        let existing = find_command(&tx, principal, execution, key)?;
        if let Some(ref record) = existing {
            if record.operation_digest != digest {
                return Err(MyelinError::new(ErrorClass::ObjectConflict, "key already used for another operation"));
            }
        } else {
            let inserted = tx.execute(
                "INSERT INTO scoped_commands
                 (command_id,principal_id,execution_id,idempotency_key,operation_digest,status)
                 VALUES (?1,?2,?3,?4,?5,'InProgress') ON CONFLICT(command_id) DO NOTHING",
                params![command_id.to_string(), principal.to_string(), execution.map(|e| e.to_string()).unwrap_or_default(), key, digest],
            ).map_err(sqlite_err)?;
            if inserted != 1 {
                return Err(MyelinError::new(ErrorClass::ObjectConflict, "command ID already in use"));
            }
        }
        tx.commit().map_err(sqlite_err)?;
        Ok(existing)
    }

    pub fn find_command_by_idempotency(
        &self, principal: PrincipalId, execution: Option<ExecutionId>, key: &str,
    ) -> MyelinResult<Option<CommandRecord>> {
        find_command(&self.conn, principal, execution, key)
    }

    pub fn finish_command(
        &self, command: CommandId, success: bool, result_json: &str,
    ) -> MyelinResult<()> {
        let count = self.conn.execute(
            "UPDATE scoped_commands SET status=?1,response_json=?2 WHERE command_id=?3 AND status='InProgress'",
            params![if success { "Committed" } else { "Failed" }, result_json, command.to_string()],
        ).map_err(sqlite_err)?;
        if count != 1 {
            return Err(MyelinError::new(ErrorClass::RecoveryRequired, "missing pending command receipt"));
        }
        Ok(())
    }

    pub fn count_pending_outbox(&self) -> MyelinResult<usize> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM outbox WHERE published = 0", [], |r| {
                r.get(0)
            })
            .map_err(sqlite_err)?;
        Ok(count as usize)
    }
}

fn find_command(
    conn: &Connection, principal: PrincipalId, execution: Option<ExecutionId>, key: &str,
) -> MyelinResult<Option<CommandRecord>> {
    let row: Option<(String, String, String, Option<String>)> = conn.query_row(
        "SELECT command_id,operation_digest,status,response_json FROM scoped_commands
         WHERE principal_id=?1 AND execution_id=?2 AND idempotency_key=?3",
        params![principal.to_string(), execution.map(|e| e.to_string()).unwrap_or_default(), key],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    ).optional().map_err(sqlite_err)?;
    row.map(|(id, operation_digest, status, response_json)| {
        let command_id = CommandId::parse(id.strip_prefix("cmd_").unwrap_or(&id)).map_err(|e| {
            MyelinError::new(ErrorClass::InvalidInput, format!("bad command ID: {e}"))
        })?;
        Ok(CommandRecord { command_id, operation_digest, status, response_json, idempotency_key: key.into() })
    }).transpose()
}

fn sqlite_err(e: rusqlite::Error) -> MyelinError {
    MyelinError::new(ErrorClass::BackendUnavailable, format!("sqlite error: {e}"))
}

fn json_err(e: serde_json::Error) -> MyelinError {
    MyelinError::new(ErrorClass::InvalidInput, format!("json error: {e}"))
}
