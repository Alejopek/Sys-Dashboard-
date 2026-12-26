//! Saved options and the active preferences for the UI thread.
use crate::app::{
    Page,
    catalog::THEMES,
    history::{RANGES, RETENTION},
    material,
    palette::MATERIAL,
    shortcuts::{self, Shortcuts},
    sound::Cue,
};
use rusqlite::{Connection, params};
use std::cell::Cell;

const RATES: [u64; 3] = [3000, 1000, 500];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub english: bool,
    /// 0 follows Caelestia, 1 is SysDash, 2 and up follow the stable catalog order.
    /// `MATERIAL` is generated from the fields below.
    pub palette: usize,
    /// Generate from `material_color` instead of the wallpaper.
    pub material_custom: bool,
    /// 0xRRGGBB chosen by hand.
    pub material_color: usize,
    /// 0xRRGGBB last taken from the wallpaper.
    pub material_wallpaper: usize,
    /// Which of the wallpaper colors to use.
    pub material_pick: usize,
    pub material_variant: usize,
    pub shortcuts: Shortcuts,
    /// Look for a new version when the application starts.
    pub check_updates: bool,
    pub ram_limit: usize,
    /// Index in `history::RANGES`.
    pub range: usize,
    /// Index in `history::RETENTION`. The default never deletes anything.
    pub retention: usize,
    /// Stable `Page` id.
    pub start: usize,
    /// 0 disables the notification icon, 1 shows it with the window, 2 keeps it after closing.
    pub tray: usize,
    /// Show integrated graphics. Dedicated cards are always visible.
    pub gpu: bool,
    /// `shortcuts` is arranged for a hidden GPU page.
    pub gpu_parked: bool,
    pub(super) rate: usize,
    pub auto_pause: bool,
    pub reduce: bool,
    pub compact: bool,
    pub tree: bool,
    pub grouped: bool,
    pub process_columns: usize,
    pub process_filters: usize,
    pub private: bool,
    pub confirm: bool,
    pub readonly: bool,
    pub twelve: bool,
    /// Show and animate the seconds. Costs a few extra frames every second.
    pub seconds: bool,
    pub bits: bool,
    pub(super) fahrenheit: bool,
    pub opaque: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            english: true,
            palette: 0,
            material_custom: false,
            material_color: material::DEFAULT_SEED,
            material_wallpaper: material::DEFAULT_SEED,
            material_pick: 0,
            material_variant: 0,
            shortcuts: Default::default(),
            check_updates: false,
            ram_limit: 0,
            range: 0,
            retention: 0,
            start: 0,
            tray: 1,
            gpu: false,
            gpu_parked: false,
            rate: 1,
            auto_pause: false,
            reduce: false,
            compact: false,
            tree: true,
            grouped: false,
            process_columns: 0,
            process_filters: 0,
            private: false,
            confirm: true,
            readonly: false,
            twelve: false,
            seconds: false,
            bits: false,
            fahrenheit: false,
            opaque: true,
        }
    }
}
impl Preferences {
    pub fn interval(self) -> u64 {
        RATES[self.rate]
    }
    pub fn material_seed(self) -> u32 {
        (if self.material_custom {
            self.material_color
        } else {
            self.material_wallpaper
        }) as u32
    }
    fn flags(&mut self) -> [(&'static str, &mut bool); 18] {
        [
            ("english", &mut self.english),
            ("opaque", &mut self.opaque),
            ("auto_pause", &mut self.auto_pause),
            ("reduce_motion", &mut self.reduce),
            ("compact", &mut self.compact),
            ("process_tree", &mut self.tree),
            ("process_grouped", &mut self.grouped),
            ("private", &mut self.private),
            ("confirm", &mut self.confirm),
            ("readonly", &mut self.readonly),
            ("twelve", &mut self.twelve),
            ("seconds", &mut self.seconds),
            ("bits", &mut self.bits),
            ("fahrenheit", &mut self.fahrenheit),
            ("gpu_integrated", &mut self.gpu),
            ("gpu_parked", &mut self.gpu_parked),
            ("material_custom", &mut self.material_custom),
            ("check_updates", &mut self.check_updates),
        ]
    }
    /// Saved on its own and read again before deleting, so another window with an old value
    /// neither restores nor applies it.
    pub fn stored_retention(db: &Connection) -> usize {
        db.query_row(
            "SELECT value FROM settings WHERE key='retention'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .ok()
        .and_then(|v| usize::try_from(v).ok())
        .filter(|v| *v < RETENTION.len())
        .unwrap_or(0)
    }
    pub fn load(db: &Connection) -> Self {
        let read = |key: &str| {
            db.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get::<_, u32>(0).map(|n| n as usize)
            })
            .ok()
        };
        let mut p = Self::default();
        if let Some(v) = read("start").filter(|&v| Page::from_id(v).is_some()) {
            p.start = v;
        }
        if let Some(v) = read("tray").filter(|&v| v <= 2) {
            p.tray = v;
        }
        if let Some(v) = read("rate").filter(|&v| v < RATES.len()) {
            p.rate = v;
        }
        // Prior releases only stored the boolean “builtin” setting.
        p.palette = read("palette")
            .or_else(|| read("builtin").filter(|&v| v <= 1))
            .filter(|&v| v < THEMES.len() + 2 || v == MATERIAL)
            .unwrap_or_default();
        // Each set bit hides one sort shortcut or category in the toolbar.
        p.process_columns = read("process_columns")
            .filter(|v| *v < 1 << 10)
            .unwrap_or(0);
        p.process_filters = read("process_filters")
            .filter(|v| *v < 1 << 10)
            .unwrap_or(0);
        p.ram_limit = read("ram_limit").filter(|&v| v <= 50).unwrap_or(0);
        p.range = read("history_range")
            .filter(|v| *v < RANGES.len())
            .unwrap_or(0);
        p.retention = Self::stored_retention(db);
        for (key, limit, value) in p.material() {
            if let Some(v) = read(key).filter(|&v| v < limit) {
                *value = v;
            }
        }
        let stored = shortcuts::ACTIONS.map(|(_, action)| {
            db.query_row(
                "SELECT keys FROM shortcuts WHERE action=?1",
                [action],
                |r| r.get::<_, String>(0),
            )
            .ok()
            .and_then(|text| shortcuts::decode(&text))
        });
        for (i, combo) in stored.into_iter().enumerate() {
            // Releases can add defaults, so the first owner keeps a repeated combination.
            if let Some(combo) = combo
                && (combo.is_none() || !p.shortcuts.0[..i].contains(&combo))
            {
                p.shortcuts.0[i] = combo;
            }
        }
        // A default that was never stored gives way to a stored choice.
        for (i, own) in stored.iter().enumerate() {
            if own.is_none() && stored.contains(&Some(p.shortcuts.0[i])) {
                p.shortcuts.0[i] = None;
            }
        }
        for (k, v) in p.flags() {
            if let Some(n @ 0..=1) = read(k) {
                *v = n == 1;
            }
        }
        p
    }
    /// The sound of what the user changed since `old`. Values that follow a drag are silent.
    pub(crate) fn cue(&self, old: &Self) -> Option<Cue> {
        let switches = |p: &Self| {
            [
                p.auto_pause,
                p.reduce,
                p.opaque,
                p.private,
                p.readonly,
                p.confirm,
                p.check_updates,
                p.gpu,
                p.twelve,
                p.seconds,
                p.bits,
                p.fahrenheit,
            ]
        };
        let choices = |p: &Self| {
            [
                p.rate,
                p.range,
                p.retention,
                p.start,
                p.tray,
                p.compact as usize,
                p.english as usize,
                p.tree as usize + 2 * p.grouped as usize,
            ]
        };
        let paint = |p: &Self| {
            (
                p.palette,
                p.material_variant,
                p.material_pick,
                p.material_custom,
            )
        };
        let flags = |p: &Self| p.process_columns.count_ones() + p.process_filters.count_ones();
        if paint(self) != paint(old) {
            return Some(Cue::Paint);
        }
        let on = switches(self)
            .into_iter()
            .zip(switches(old))
            .find_map(|(new, old)| (new != old).then_some(new))
            .or_else(|| (flags(self) != flags(old)).then(|| flags(self) > flags(old)));
        on.map(Cue::Switch).or_else(|| {
            choices(self)
                .into_iter()
                .zip(choices(old))
                .find_map(|(new, old)| (new != old).then_some(Cue::Step(new)))
        })
    }
    /// Key, exclusive limit and field.
    fn material(&mut self) -> [(&'static str, usize, &mut usize); 4] {
        [
            ("material_color", 1 << 24, &mut self.material_color),
            ("material_wallpaper", 1 << 24, &mut self.material_wallpaper),
            ("material_pick", 4, &mut self.material_pick),
            (
                "material_variant",
                material::VARIANTS,
                &mut self.material_variant,
            ),
        ]
    }
    pub(crate) fn save(mut self, db: &mut Connection, sound: bool) -> rusqlite::Result<()> {
        let tx = db.transaction()?;
        let write = |k: &str, n: usize| {
            tx.execute(
                "INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)",
                params![k, n as i64],
            )
        };
        write("palette", self.palette)?;
        write("process_columns", self.process_columns)?;
        write("process_filters", self.process_filters)?;
        write("ram_limit", self.ram_limit)?;
        write("history_range", self.range)?;
        write("start", self.start)?;
        write("rate", self.rate)?;
        write("tray", self.tray)?;
        write("sound", sound as usize)?;
        for (key, _, value) in self.material() {
            write(key, *value)?;
        }
        for (k, v) in self.flags() {
            write(k, *v as usize)?;
        }
        for ((_, action), combo) in shortcuts::ACTIONS.into_iter().zip(self.shortcuts.0) {
            tx.execute(
                "INSERT OR REPLACE INTO shortcuts(action,keys) VALUES(?1,?2)",
                params![action, shortcuts::encode(combo)],
            )?;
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

/// Without the unit letter, for dense tiles.
pub fn degrees(t: f32) -> String {
    let value = if current().fahrenheit {
        t * 1.8 + 32.
    } else {
        t
    };
    format!("{value:.0}°")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_shortcut_wins_over_an_unstored_default() {
        let db = crate::app::database::open();
        let pause = Preferences::default().shortcuts.0[1].unwrap();
        db.execute(
            "INSERT INTO shortcuts VALUES('settings', ?1)",
            [shortcuts::encode(Some(pause))],
        )
        .unwrap();
        let shortcuts = Preferences::load(&db).shortcuts.0;
        assert_eq!((shortcuts[0], shortcuts[1]), (Some(pause), None));
    }

    #[test]
    fn upgrading_without_an_apps_row_respects_stored_choices() {
        let apps = shortcuts::COUNT - 1;
        assert_eq!(shortcuts::ACTIONS[apps].1, "apps");
        let ctrl = |text| shortcuts::decode(text).unwrap();
        let mut db = crate::app::database::open();
        Preferences::default().save(&mut db, true).unwrap();
        db.execute("DELETE FROM shortcuts WHERE action='apps'", [])
            .unwrap();
        assert_eq!(Preferences::load(&db).shortcuts.0[apps], ctrl("ctrl+8"));
        // Ctrl+8 already given to another action stays there.
        db.execute(
            "UPDATE shortcuts SET keys='ctrl+8' WHERE action='pause'",
            [],
        )
        .unwrap();
        let keys = Preferences::load(&db).shortcuts.0;
        assert_eq!((keys[1], keys[apps]), (ctrl("ctrl+8"), None));
    }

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
        let mut db = crate::app::database::open();
        assert_eq!(Preferences::load(&db), Preferences::default());
        let mut p = Preferences {
            palette: MATERIAL,
            material_color: 0xffffff,
            material_wallpaper: 0,
            material_pick: 3,
            material_variant: material::VARIANTS - 1,
            start: 6,
            tray: 2,
            ram_limit: 12,
            process_filters: 0b101001,
            process_columns: 0b1101011,
            rate: 2,
            ..Default::default()
        };
        p.shortcuts.0[3] = None;
        p.shortcuts.0[4] = shortcuts::decode("alt+shift+F9").unwrap();
        for (_, flag) in p.flags() {
            *flag = !*flag;
        }
        p.save(&mut db, false).unwrap();
        assert_eq!(Preferences::load(&db), p);
        db.execute_batch("UPDATE settings SET value=-1; UPDATE shortcuts SET keys='ctrl+C'")
            .unwrap();
        assert_eq!(Preferences::load(&db), Preferences::default());
    }
}
