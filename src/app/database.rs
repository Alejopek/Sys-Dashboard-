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
pub(super) fn history(db: &Connection) -> Vec<(f32, f32)> {
    let history = db
        .prepare("SELECT cpu, ram FROM stats ORDER BY id DESC LIMIT 100")
        .and_then(|mut stmt| {
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        })
        .unwrap_or_default();
    history.into_iter().rev().collect()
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

pub(super) fn save_sample(db: &Connection, cpu: f32, ram: f64) -> rusqlite::Result<usize> {
    db.execute(
        "INSERT INTO stats (cpu,ram) VALUES (?1,?2)",
        rusqlite::params![cpu, ram],
    )
}
