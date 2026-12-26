use super::history::Measure;
use rusqlite::Connection;

#[cfg(test)]
fn connect() -> Connection {
    Connection::open_in_memory().unwrap()
}
#[cfg(not(test))]
fn connect() -> Connection {
    let db_path = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("sys-dashboard");
    let _ = std::fs::create_dir_all(&db_path);
    let database_file = db_path.join("database.sqlite");
    if !database_file.exists()
        && let Some(config) = dirs::config_dir()
    {
        for legacy in [
            config.join("dashboard/database.sqlite"),
            config.join("Sys Dashboard/database.sqlite"),
        ] {
            if legacy.exists() {
                // A partial copy must not pass for the migrated database.
                let partial = db_path.join("database.sqlite.partial");
                if std::fs::copy(legacy, &partial).is_ok() {
                    let _ = std::fs::rename(partial, &database_file);
                }
                break;
            }
        }
    }
    Connection::open(&database_file)
        .unwrap_or_else(|_| Connection::open_in_memory().expect("SQLite en memoria"))
}

pub(super) fn open() -> Connection {
    let mut db = connect();
    // Keeps small writes from waiting on fsync.
    let _ = db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL");
    // The time is the key, so ranges need no index. CPU and RAM are tenths of a percent, which
    // SQLite stores in two bytes.
    let _ = db.execute_batch(
        "CREATE TABLE IF NOT EXISTS minutes(at INTEGER PRIMARY KEY, cpu INTEGER NOT NULL, ram INTEGER NOT NULL)",
    );
    // A failure leaves the old table for the next start.
    let _ = adopt_stats(&mut db);
    let _ = db.execute_batch(
        "CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value INTEGER NOT NULL)",
    );
    let _ = db.execute_batch(
        "CREATE TABLE IF NOT EXISTS shortcuts(action TEXT PRIMARY KEY, keys TEXT NOT NULL)",
    );
    db
}

/// Releases up to 1.9.2 kept text dates with an index, five times the size.
fn adopt_stats(db: &mut Connection) -> rusqlite::Result<()> {
    if !db.table_exists(None, "stats")? {
        return Ok(());
    }
    // Another process may be doing the same.
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if tx.table_exists(None, "stats")? {
        tx.execute_batch(
            "INSERT OR IGNORE INTO minutes(at, cpu, ram)
             SELECT unixepoch(timestamp), CAST(round(cpu * 10) AS INTEGER), CAST(round(ram * 10) AS INTEGER)
             FROM stats WHERE unixepoch(timestamp) IS NOT NULL;
             DROP TABLE stats;",
        )?;
    }
    tx.commit()
}

pub(super) fn flag(db: &Connection, key: &str, default: bool) -> bool {
    db.query_row("SELECT value FROM settings WHERE key=?1", [key], |row| {
        row.get(0)
    })
    .unwrap_or(default)
}
/// Every stored measurement from a Unix time on, oldest first.
pub(super) fn measures(db: &Connection, start: f64) -> Vec<Measure> {
    db.prepare_cached("SELECT at, cpu / 10.0, ram / 10.0 FROM minutes WHERE at >= ?1 ORDER BY at")
        .and_then(|mut stmt| {
            stmt.query_map([start as i64], |r| {
                Ok((r.get::<_, i64>(0)? as f64, r.get(1)?, r.get(2)?))
            })
            .map(|rows| rows.filter_map(Result::ok).collect())
        })
        .unwrap_or_default()
}

/// How many measurements are older than the given days. A failure never reads as zero,
/// because zero skips the confirmation.
pub(super) fn older(db: &Connection, days: Option<u32>) -> usize {
    days.map_or(0, |days| {
        db.query_row(
            "SELECT count(*) FROM minutes WHERE at < unixepoch() - ?1 * 86400",
            [days],
            |r| r.get::<_, i64>(0),
        )
        .map_or(usize::MAX, |n| n as usize)
    })
}

pub(super) fn prune(db: &Connection, days: Option<u32>) -> rusqlite::Result<usize> {
    days.map_or(Ok(0), |days| {
        db.prepare_cached("DELETE FROM minutes WHERE at < unixepoch() - ?1 * 86400")?
            .execute([days])
    })
}

/// Stored measurements and the bytes in use by the whole database.
pub(super) fn storage(db: &Connection) -> (usize, u64) {
    let count = db.query_row("SELECT count(*) FROM minutes", [], |r| r.get::<_, i64>(0));
    let bytes = db.query_row(
        "SELECT (page_count - freelist_count) * page_size
         FROM pragma_page_count, pragma_freelist_count, pragma_page_size",
        [],
        |r| r.get::<_, i64>(0),
    );
    (count.unwrap_or(0) as usize, bytes.unwrap_or(0) as u64)
}

pub(super) fn save_flag(db: &Connection, key: &str, value: bool) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT OR REPLACE INTO settings(key,value) VALUES (?1,?2)",
        rusqlite::params![key, value],
    )
}

pub(super) fn save_value(db: &Connection, key: &str, value: i64) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT OR REPLACE INTO settings(key,value) VALUES (?1,?2)",
        rusqlite::params![key, value],
    )
}

/// Two windows can be open. The second one finds the minute already saved.
pub(super) fn save_minute(db: &Connection, (at, cpu, ram): Measure) -> rusqlite::Result<usize> {
    let tenths = |value: f32| (value * 10.).round() as i64;
    db.prepare_cached(
        "INSERT INTO minutes(at, cpu, ram) SELECT ?1, ?2, ?3
         WHERE NOT EXISTS (SELECT 1 FROM minutes WHERE at > ?1 - 55 AND at <= ?1)",
    )?
    .execute([at as i64, tenths(cpu), tenths(ram)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_is_saved_once() {
        let db = open();
        for (at, saved) in [(1000., 1), (1010., 0), (1054., 0), (1060., 1), (900., 1)] {
            assert_eq!(save_minute(&db, (at, 12.34, 50.)).unwrap(), saved, "{at}");
        }
        assert_eq!(
            measures(&db, 1000.),
            [(1000., 12.3, 50.), (1060., 12.3, 50.)]
        );
    }

    #[test]
    fn older_histories_move_to_the_compact_table() {
        let mut db = open();
        db.execute_batch(
            "CREATE TABLE stats (id INTEGER PRIMARY KEY AUTOINCREMENT, cpu REAL, ram REAL, timestamp DATETIME DEFAULT CURRENT_TIMESTAMP);
             CREATE INDEX stats_time ON stats(timestamp);
             INSERT INTO stats(cpu,ram,timestamp) VALUES
                (12.345, 43.21, '2026-12-26 06:12:54'),
                (99.99, 100, '2026-12-26 06:13:54'),
                (1, 1, 'not a date');",
        )
        .unwrap();
        adopt_stats(&mut db).unwrap();
        assert!(!db.table_exists(None, "stats").unwrap());
        let at = 1_798_265_574.;
        assert_eq!(
            measures(&db, 0.),
            [(at, 12.3, 43.2), (at + 60., 100., 100.)]
        );
        adopt_stats(&mut db).unwrap();
        assert_eq!(storage(&db).0, 2);
    }
}
