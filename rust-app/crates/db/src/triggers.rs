//! History-stat trigger whitelist, ported from the original
//! (`HISTORY_EXCLUSION_TRIGGERS` in `HistoryStats.kt`) and the backup
//! validation rule from `BackupDatabaseValidation.kt`:
//!
//! > "Reject triggers before migrations or restore callbacks can write to
//! > the staged database. Only the app's own history-stat triggers, with
//! > their exact SQL, may remain."
//!
//! A trigger found in a database is acceptable **only** when its name is in
//! the whitelist **and** its stored SQL matches the whitelisted SQL exactly
//! (`HISTORY_EXCLUSION_TRIGGERS[name] == sql`). Every other trigger —
//! unknown name or deviating SQL — is a violation.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use rusqlite::Connection;

/// Tables the original generates history-exclusion triggers for.
pub const TRIGGER_TABLES: [&str; 5] = [
    "event",
    "history_snapshot",
    "song",
    "song_artist_map",
    "artist",
];

/// Operations the original generates triggers for.
pub const TRIGGER_OPERATIONS: [&str; 3] = ["INSERT", "UPDATE", "DELETE"];

/// Generates the exact trigger SQL the original uses:
/// `CREATE TRIGGER <name> AFTER <OP> ON <table> BEGIN DELETE FROM
/// history_stat_exclusion WHERE kind = 'prepared'; END`
pub fn trigger_sql(table: &str, operation: &str) -> String {
    let name = format!("history_exclusion_{table}_{operation}");
    format!(
        "CREATE TRIGGER {name} AFTER {operation} ON {table} \
         BEGIN DELETE FROM history_stat_exclusion WHERE kind = 'prepared'; END"
    )
}

/// The whitelist: trigger name → exact expected SQL (15 entries).
pub fn history_exclusion_triggers() -> &'static BTreeMap<String, String> {
    static TRIGGERS: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    TRIGGERS.get_or_init(|| {
        let mut map = BTreeMap::new();
        for table in TRIGGER_TABLES {
            for operation in TRIGGER_OPERATIONS {
                let name = format!("history_exclusion_{table}_{operation}");
                map.insert(name, trigger_sql(table, operation));
            }
        }
        map
    })
}

/// Why a trigger violates the whitelist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerViolationReason {
    /// The trigger name is not in the whitelist.
    UnknownTrigger,
    /// The name is whitelisted but the stored SQL deviates.
    SqlMismatch { expected: String },
}

/// One trigger violating the whitelist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerViolation {
    pub name: String,
    pub reason: TriggerViolationReason,
}

/// Checks all triggers of an open database against the whitelist.
/// Returns the list of violations (empty when the database is clean).
pub fn check_trigger_whitelist(conn: &Connection) -> rusqlite::Result<Vec<TriggerViolation>> {
    let whitelist = history_exclusion_triggers();
    let mut violations = Vec::new();
    let mut stmt = conn.prepare("SELECT name, sql FROM sqlite_master WHERE type = 'trigger'")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
    })?;
    for row in rows {
        let (name, sql) = row?;
        match (whitelist.get(&name), sql) {
            (Some(expected), Some(actual)) if expected == &actual => {}
            (Some(expected), _) => violations.push(TriggerViolation {
                name,
                reason: TriggerViolationReason::SqlMismatch {
                    expected: expected.clone(),
                },
            }),
            (None, _) => violations.push(TriggerViolation {
                name,
                reason: TriggerViolationReason::UnknownTrigger,
            }),
        }
    }
    Ok(violations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelist_has_15_exact_entries() {
        let whitelist = history_exclusion_triggers();
        assert_eq!(whitelist.len(), 15);
        let expected = "CREATE TRIGGER history_exclusion_song_INSERT AFTER INSERT ON song \
         BEGIN DELETE FROM history_stat_exclusion WHERE kind = 'prepared'; END";
        assert_eq!(
            whitelist
                .get("history_exclusion_song_INSERT")
                .map(String::as_str),
            Some(expected)
        );
        assert!(whitelist.contains_key("history_exclusion_event_DELETE"));
        assert!(whitelist.contains_key("history_exclusion_artist_UPDATE"));
        assert!(whitelist.contains_key("history_exclusion_song_artist_map_INSERT"));
        assert!(whitelist.contains_key("history_exclusion_history_snapshot_DELETE"));
    }

    #[test]
    fn database_without_triggers_is_clean() {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY);")
            .expect("table");
        let violations = check_trigger_whitelist(&conn).expect("check");
        assert!(violations.is_empty());
    }

    #[test]
    fn whitelisted_trigger_with_exact_sql_is_accepted() {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch("CREATE TABLE song (id TEXT PRIMARY KEY); CREATE TABLE history_stat_exclusion (kind TEXT);")
            .expect("tables");
        let sql = &history_exclusion_triggers()["history_exclusion_song_INSERT"];
        conn.execute_batch(sql).expect("create trigger");
        let violations = check_trigger_whitelist(&conn).expect("check");
        assert!(violations.is_empty(), "{violations:?}");
    }

    #[test]
    fn unknown_trigger_is_rejected() {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE t (id INTEGER PRIMARY KEY);
             CREATE TRIGGER evil_trigger AFTER INSERT ON t BEGIN SELECT 1; END",
        )
        .expect("schema");
        let violations = check_trigger_whitelist(&conn).expect("check");
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].name, "evil_trigger");
        assert_eq!(violations[0].reason, TriggerViolationReason::UnknownTrigger);
    }

    #[test]
    fn whitelisted_name_with_deviating_sql_is_rejected() {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(
            "CREATE TABLE song (id TEXT PRIMARY KEY);
             CREATE TABLE history_stat_exclusion (kind TEXT);
             CREATE TRIGGER history_exclusion_song_INSERT AFTER INSERT ON song \
             BEGIN DELETE FROM history_stat_exclusion; END",
        )
        .expect("schema");
        let violations = check_trigger_whitelist(&conn).expect("check");
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].name, "history_exclusion_song_INSERT");
        assert!(matches!(
            violations[0].reason,
            TriggerViolationReason::SqlMismatch { .. }
        ));
    }
}
