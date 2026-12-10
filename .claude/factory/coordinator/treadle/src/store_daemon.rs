//! The daemon's tables: the wakeup queue, the webhook delivery keys, the persisted loop state and the hook-source state.
//! All additive (`CREATE TABLE IF NOT EXISTS`), so an older database gains them on open and keeps every row it had.
//! No table holds a webhook payload or a secret: a delivery is only its source, its id and when it arrived.

use rusqlite::Connection;

/// Creates the daemon tables and their indexes when they are missing.
pub(crate) fn create_tables(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS wakeups (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kind TEXT NOT NULL,
            project TEXT,
            issue TEXT,
            reason TEXT NOT NULL,
            queued_at INTEGER NOT NULL,
            not_before INTEGER NOT NULL,
            taken_at INTEGER,
            done_at INTEGER,
            attempts INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS wakeups_kind ON wakeups (kind, done_at, taken_at);
        CREATE INDEX IF NOT EXISTS wakeups_due ON wakeups (not_before) WHERE done_at IS NULL;
        CREATE TABLE IF NOT EXISTS deliveries (
            source TEXT NOT NULL,
            id TEXT NOT NULL,
            received_at INTEGER NOT NULL,
            PRIMARY KEY (source, id)
        );
        CREATE TABLE IF NOT EXISTS daemon_loops (
            kind TEXT PRIMARY KEY,
            consecutive_timeouts INTEGER NOT NULL DEFAULT 0,
            consecutive_panics INTEGER NOT NULL DEFAULT 0,
            backoff_until INTEGER,
            last_run_started INTEGER,
            last_run_ended INTEGER,
            last_outcome TEXT,
            last_sweep INTEGER
        );
        CREATE TABLE IF NOT EXISTS hook_sources (
            source TEXT PRIMARY KEY,
            last_delivery INTEGER,
            last_warned INTEGER,
            silent INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS daemon_meta (
            k TEXT PRIMARY KEY,
            v TEXT NOT NULL
        );",
    )
}

#[cfg(test)]
mod tests {
    use crate::store::Store;
    use rusqlite::Connection;

    fn has_table(path: &std::path::Path, name: &str) -> bool {
        let db = Connection::open(path).unwrap();
        db.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1").unwrap().exists([name]).unwrap()
    }

    const TABLES: [&str; 5] = ["wakeups", "deliveries", "daemon_loops", "hook_sources", "daemon_meta"];

    #[test]
    fn a_fresh_database_has_the_daemon_tables() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        Store::open(&path).unwrap();
        for t in TABLES {
            assert!(has_table(&path, t), "{t} is missing");
        }
        // Opening again changes nothing.
        Store::open(&path).unwrap();
        for t in TABLES {
            assert!(has_table(&path, t), "{t} is missing after a second open");
        }
    }

    #[test]
    fn an_existing_phase2f_database_migrates_and_keeps_its_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        {
            // The schema 2f left: the implement tables, none of the daemon ones.
            let db = Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE implement_passes (id INTEGER PRIMARY KEY AUTOINCREMENT, started_at INTEGER NOT NULL, ended_at INTEGER NOT NULL, advanced INTEGER NOT NULL, handed_back INTEGER NOT NULL, stopped_on TEXT);
                 INSERT INTO implement_passes (started_at, ended_at, advanced, handed_back, stopped_on) VALUES (10, 20, 3, 1, 'the interrupt');
                 CREATE TABLE ports (issue TEXT PRIMARY KEY, port INTEGER NOT NULL);
                 INSERT INTO ports (issue, port) VALUES ('CLM-7', 20007)",
            )
            .unwrap();
            assert!(!has_table(&path, "wakeups"));
        }
        let mut store = Store::open(&path).unwrap();
        for t in TABLES {
            assert!(has_table(&path, t), "{t} is missing");
        }
        let pass = store.last_implement_pass().unwrap().unwrap();
        assert_eq!((pass.started_at, pass.ended_at, pass.advanced, pass.handed_back), (10, 20, 3, 1));
        assert_eq!(store.port_for("CLM-7", 20000, &|_| Ok(false)).unwrap(), 20007);
    }

    #[test]
    fn the_delivery_key_is_per_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        Store::open(&path).unwrap();
        let db = Connection::open(&path).unwrap();
        let insert = |source: &str, id: &str| db.execute("INSERT INTO deliveries (source, id, received_at) VALUES (?1, ?2, 1)", [source, id]);
        insert("github", "abc").unwrap();
        // The same id from another source is a different delivery; the same id from the same source is a replay.
        insert("linear", "abc").unwrap();
        assert!(insert("github", "abc").is_err());
    }
}
