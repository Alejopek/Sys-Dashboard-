//! Saves the average CPU and RAM of every minute, whether or not a window is drawn.
//!
//! Compositors stop painting hidden windows, so the UI loop cannot keep the history complete.
//! The window and the resident process both run this thread.
use super::{database, history, history::Measure, settings::Preferences};
use rusqlite::Connection;
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};
use sysinfo::System;

const PERIOD: Duration = Duration::from_secs(60);

pub struct Recorder {
    control: Sender<bool>,
    paused: bool,
}

/// Every saved minute, or why it could not be saved.
pub type Saved = Receiver<Result<Measure, String>>;

impl Recorder {
    /// Runs until the recorder is dropped. Nobody has to listen to the saved minutes.
    pub fn start() -> (Self, Saved) {
        let (control, updates) = mpsc::channel();
        let (tx, saved) = mpsc::channel();
        std::thread::spawn(move || run(&updates, &tx));
        let paused = false;
        (Self { control, paused }, saved)
    }

    pub fn set_paused(&mut self, paused: bool) {
        if self.paused != paused {
            self.paused = paused;
            let _ = self.control.send(paused);
        }
    }
}

fn run(updates: &Receiver<bool>, saved: &Sender<Result<Measure, String>>) {
    let Ok(mut system) = System::new() else {
        return;
    };
    let db = database::open();
    // The kernel counts processor time, so two reads give the exact average between them.
    system.refresh_cpu_usage();
    let mut next = Instant::now() + PERIOD;
    let mut paused = false;
    loop {
        let update = if paused {
            updates.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            updates.recv_timeout(next.saturating_duration_since(Instant::now()))
        };
        match update {
            Ok(value) => {
                if paused && !value {
                    // What happened during the pause stays out of the next average.
                    system.refresh_cpu_usage();
                    next = Instant::now() + PERIOD;
                }
                paused = value;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        next = Instant::now() + PERIOD;
        system.refresh_cpu_usage();
        system.refresh_memory();
        let ram = system.used_memory() as f64 * 100. / system.total_memory().max(1) as f64;
        let measure = (history::now(), system.global_cpu_usage(), ram as f32);
        let result = save(&db, measure).map(|()| measure);
        let _ = saved.send(result.map_err(|e| e.to_string()));
    }
}

fn save(db: &Connection, measure: Measure) -> rusqlite::Result<()> {
    database::save_minute(db, measure)?;
    // Read every time, because the choice can change in a window at any moment.
    let keep = Preferences::stored_retention(db);
    database::prune(db, history::RETENTION[keep])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_follows_the_stored_retention() {
        let db = database::open();
        let now = history::now();
        let day = f64::from(history::DAY);
        save(&db, (now - 9. * day, 1., 1.)).unwrap();
        save(&db, (now - 120., 1., 1.)).unwrap();
        assert_eq!(database::storage(&db).0, 2);
        database::save_value(&db, "retention", 5).unwrap();
        save(&db, (now, 1., 1.)).unwrap();
        assert_eq!(database::storage(&db).0, 2);
        assert_eq!(database::older(&db, Some(1)), 0);
    }

    #[test]
    fn dropping_the_recorder_ends_its_thread() {
        let (mut recorder, saved) = Recorder::start();
        recorder.set_paused(true);
        drop(recorder);
        assert!(saved.recv_timeout(Duration::from_secs(5)).is_err());
        assert_eq!(saved.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
