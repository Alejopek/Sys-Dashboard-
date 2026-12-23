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
    let db = connect();
    // Keeps the once-a-minute insert from stalling the UI thread on fsync.
    let _ = db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL");
    let _ = db.execute_batch("CREATE TABLE IF NOT EXISTS stats (id INTEGER PRIMARY KEY AUTOINCREMENT, cpu REAL, ram REAL, timestamp DATETIME DEFAULT CURRENT_TIMESTAMP)");
    let _ = db.execute_batch("CREATE INDEX IF NOT EXISTS stats_time ON stats(timestamp)");
    let _ = db.execute_batch(
        "CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value INTEGER NOT NULL)",
    );
    let _ = db.execute_batch(
        "CREATE TABLE IF NOT EXISTS shortcuts(action TEXT PRIMARY KEY, keys TEXT NOT NULL)",
    );
    db
}
pub(super) fn flag(db: &Connection, key: &str, default: bool) -> bool {
    db.query_row("SELECT value FROM settings WHERE key=?1", [key], |row| {
        row.get(0)
    })
    .unwrap_or(default)
}
/// Every stored measurement from a Unix time on, oldest first.
pub(super) fn measures(db: &Connection, start: f64) -> Vec<Measure> {
    db.prepare_cached(
        "SELECT unixepoch(timestamp), cpu, ram FROM stats
         WHERE timestamp >= datetime(?1,'unixepoch') ORDER BY timestamp",
    )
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
            "SELECT count(*) FROM stats WHERE timestamp < datetime('now','-'||?1||' days')",
            [days],
            |r| r.get::<_, i64>(0),
        )
        .map_or(usize::MAX, |n| n as usize)
    })
}

pub(super) fn prune(db: &Connection, days: Option<u32>) -> rusqlite::Result<usize> {
    days.map_or(Ok(0), |days| {
        db.execute(
            "DELETE FROM stats WHERE timestamp < datetime('now','-'||?1||' days')",
            [days],
        )
    })
}

/// Stored measurements and the bytes in use by the whole database.
pub(super) fn storage(db: &Connection) -> (usize, u64) {
    let count = db.query_row("SELECT count(*) FROM stats", [], |r| r.get::<_, i64>(0));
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

pub(super) fn save_sample(db: &Connection, cpu: f32, ram: f32) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO stats (cpu,ram) VALUES (?1,?2)",
        rusqlite::params![cpu, ram],
    )
}
