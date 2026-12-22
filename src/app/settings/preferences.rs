//! Saved options and the active preferences for the UI thread.
use super::pages;
use crate::app::catalog::THEMES;
use rusqlite::{Connection, params};
use std::cell::Cell;

const RATES: [u64; 3] = [3000, 1000, 500];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub english: bool,
    /// 0 follows Caelestia, 1 is SysDash, 2 and up follow the stable catalog order.
    pub palette: usize,
    pub ram_limit: usize,
    pub start: usize,
    pub(super) rate: usize,
    pub auto_pause: bool,
    pub reduce: bool,
    pub compact: bool,
    pub private: bool,
    pub confirm: bool,
    pub readonly: bool,
    pub twelve: bool,
    pub bits: bool,
    pub(super) fahrenheit: bool,
    pub opaque: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            english: false,
            palette: 0,
            ram_limit: 0,
            start: 0,
            rate: 1,
            auto_pause: false,
            reduce: false,
            compact: false,
            private: false,
            confirm: true,
            readonly: false,
            twelve: false,
            bits: false,
            fahrenheit: false,
            opaque: false,
        }
    }
}
impl Preferences {
    pub fn interval(self) -> u64 {
        RATES[self.rate]
    }
    fn flags(&mut self) -> [(&'static str, &mut bool); 11] {
        [
            ("english", &mut self.english),
            ("opaque", &mut self.opaque),
            ("auto_pause", &mut self.auto_pause),
            ("reduce_motion", &mut self.reduce),
            ("compact", &mut self.compact),
            ("private", &mut self.private),
            ("confirm", &mut self.confirm),
            ("readonly", &mut self.readonly),
            ("twelve", &mut self.twelve),
            ("bits", &mut self.bits),
            ("fahrenheit", &mut self.fahrenheit),
        ]
    }
    pub fn load(db: &Connection) -> Self {
        let read = |key: &str| {
            db.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get::<_, u32>(0).map(|n| n as usize)
            })
            .ok()
        };
        let mut p = Self::default();
        if let Some(v) = read("start").filter(|&v| v < pages().len()) {
            p.start = v;
        }
        if let Some(v) = read("rate").filter(|&v| v < RATES.len()) {
            p.rate = v;
        }
        // Prior releases only stored the boolean “builtin” setting.
        p.palette = read("palette")
            .or_else(|| read("builtin").filter(|&v| v <= 1))
            .filter(|&v| v < THEMES.len() + 2)
            .unwrap_or_default();
        p.ram_limit = read("ram_limit").filter(|&v| v <= 50).unwrap_or(0);
        for (k, v) in p.flags() {
            if let Some(n @ 0..=1) = read(k) {
                *v = n == 1;
            }
        }
        p
    }
    pub(super) fn save(mut self, db: &mut Connection, sound: bool) -> rusqlite::Result<()> {
        let tx = db.transaction()?;
        let write = |k: &str, n: usize| {
            tx.execute(
                "INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)",
                params![k, n as i64],
            )
        };
        write("palette", self.palette)?;
        write("ram_limit", self.ram_limit)?;
        write("start", self.start)?;
        write("rate", self.rate)?;
        write("sound", sound as usize)?;
        for (k, v) in self.flags() {
            write(k, *v as usize)?;
        }
        tx.commit()
    }
}
// The same per-UI-thread model as the active Caelestia palette.
thread_local! {
    static PREFS:Cell<Preferences>=Cell::default();
    static PAUSED:Cell<bool>=const{Cell::new(false)};
}
pub fn activate(p: Preferences, suspended: bool) {
    PREFS.set(p);
    PAUSED.set(suspended);
}
pub fn current() -> Preferences {
    PREFS.get()
}
pub fn paused() -> bool {
    PAUSED.get()
}
pub fn temperature(t: f32) -> String {
    if current().fahrenheit {
        format!("{:.0} °F", t * 1.8 + 32.)
    } else {
        format!("{t:.0} °C")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_migrates_legacy_choice_until_first_save() {
        let mut db = crate::app::database::open();
        db.execute_batch("INSERT INTO settings VALUES('builtin', 1)")
            .unwrap();
        let mut prefs = Preferences::load(&db);
        assert_eq!(prefs.palette, 1);
        prefs.palette = 0;
        prefs.save(&mut db, false).unwrap();
        assert_eq!(Preferences::load(&db).palette, 0);
        db.execute(
            "UPDATE settings SET value=?1 WHERE key='palette'",
            [THEMES.len() as i64 + 2],
        )
        .unwrap();
        assert_eq!(Preferences::load(&db).palette, 0);
    }

    #[test]
    fn preferences_round_trip_and_ignore_invalid_values() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY,value INTEGER NOT NULL)")
            .unwrap();
        assert_eq!(Preferences::load(&db), Preferences::default());
        let mut p = Preferences {
            palette: THEMES.len() + 1,
            start: 4,
            ram_limit: 12,
            rate: 2,
            ..Default::default()
        };
        for (_, flag) in p.flags() {
            *flag = !*flag;
        }
        p.save(&mut db, false).unwrap();
        assert_eq!(Preferences::load(&db), p);
        db.execute_batch("UPDATE settings SET value=99").unwrap();
        assert_eq!(Preferences::load(&db), Preferences::default());
    }
}
