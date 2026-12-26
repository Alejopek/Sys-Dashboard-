//! CPU and RAM over time: live samples for short ranges and stored minutes for long ones.
use super::{VecDeque, database, tr};
use rusqlite::Connection;

pub(super) const DAY: u32 = 86_400;
/// Seconds shown by each stop of the range ribbon. The index is stored in the database.
pub(super) const RANGES: [u32; 7] = [60, 180, 900, 3600, DAY, 7 * DAY, 30 * DAY];
/// Days kept by each stop of the retention timeline, `None` keeps everything.
/// The index is stored in the database.
pub(super) const RETENTION: [Option<u32>; 6] =
    [None, Some(365), Some(90), Some(30), Some(7), Some(1)];
/// Ranges up to this one are drawn from memory.
const LIVE: u32 = 900;
const POINTS: f64 = 180.;

pub(super) fn range_name(i: usize) -> &'static str {
    match i {
        0 => tr("Último minuto", "Last minute"),
        1 => tr("Últimos 3 minutos", "Last 3 minutes"),
        2 => tr("Últimos 15 minutos", "Last 15 minutes"),
        3 => tr("Última hora", "Last hour"),
        4 => tr("Últimas 24 horas", "Last 24 hours"),
        5 => tr("Últimos 7 días", "Last 7 days"),
        _ => tr("Últimos 30 días", "Last 30 days"),
    }
}

/// Unix seconds, CPU and RAM percentages.
pub(super) type Measure = (f64, f32, f32);

/// The measurements that share a slice of the range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub at: f64,
    /// Average CPU and RAM.
    pub mean: [f32; 2],
    pub peak: [f32; 2],
}

pub(super) fn now() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.
}

fn step(range: u32) -> f64 {
    f64::from(range) / POINTS
}

/// Longer silences break the line instead of inventing a trend.
/// Stored measurements are a minute apart, so nothing below that is a gap.
pub(super) fn gap(range: u32) -> f64 {
    (step(range) * 2.5).max(150.)
}

/// Slices align with the clock, so old points stay still while new ones arrive.
fn group(samples: impl Iterator<Item = Measure>, step: f64) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    let mut slice = (f64::NAN, 0.);
    for (at, cpu, ram) in samples {
        let key = (at / step).floor();
        match points.last_mut() {
            Some(point) if slice.0 == key => {
                slice.1 += 1.;
                point.at = at;
                for (i, value) in [cpu, ram].into_iter().enumerate() {
                    point.mean[i] += (value - point.mean[i]) / slice.1;
                    point.peak[i] = point.peak[i].max(value);
                }
            }
            _ => {
                slice = (key, 1.);
                points.push(Point {
                    at,
                    mean: [cpu, ram],
                    peak: [cpu, ram],
                });
            }
        }
    }
    points
}

#[derive(Default)]
pub(super) struct History {
    live: VecDeque<Measure>,
    points: Option<(u32, Vec<Point>)>,
}

impl History {
    /// Continue from the measurements stored before this start.
    pub fn load(db: &Connection) -> Self {
        Self {
            live: database::measures(db, now() - f64::from(LIVE)).into(),
            points: None,
        }
    }

    pub fn push(&mut self, at: f64, cpu: f32, ram: f32) {
        // The clock can move backwards.
        while self.live.back().is_some_and(|last| last.0 >= at) {
            self.live.pop_back();
        }
        self.live.push_back((at, cpu, ram));
        while self
            .live
            .front()
            .is_some_and(|first| first.0 < at - f64::from(LIVE))
        {
            self.live.pop_front();
        }
        if self
            .points
            .as_ref()
            .is_some_and(|(range, _)| *range <= LIVE)
        {
            self.points = None;
        }
    }

    /// Average of the last minute, which represents it better than one instant.
    pub fn minute(&self) -> Option<(f32, f32)> {
        let end = self.end()?;
        let (mut cpu, mut ram, mut n) = (0., 0., 0.);
        for sample in self.live.iter().rev().take_while(|s| s.0 > end - 60.) {
            cpu += sample.1;
            ram += sample.2;
            n += 1.;
        }
        Some((cpu / n, ram / n))
    }

    /// A minute reached the database. It also covers the time without live samples.
    pub fn saved(&mut self, (at, cpu, ram): Measure) {
        if self.end().is_none_or(|end| at - end > 30.) {
            self.push(at, cpu, ram);
        }
        self.invalidate();
    }

    /// Stored measurements changed.
    pub fn invalidate(&mut self) {
        self.points = None;
    }

    /// Time of the last sample. Charts end here, so they freeze while paused.
    pub fn end(&self) -> Option<f64> {
        self.live.back().map(|last| last.0)
    }

    pub fn points(&mut self, db: &Connection, range: u32) -> &[Point] {
        if self.points.as_ref().is_none_or(|(r, _)| *r != range) {
            let start = self.end().unwrap_or_else(now) - f64::from(range);
            let points = if range <= LIVE {
                let samples = self.live.iter().copied().filter(|s| s.0 >= start);
                group(samples, step(range))
            } else {
                let mut stored = database::measures(db, start);
                // The clock was ahead when these were saved.
                stored.retain(|sample| self.end().is_none_or(|end| sample.0 < end));
                // The current minute is not stored yet.
                stored.extend(
                    self.minute()
                        .zip(self.end())
                        .map(|((cpu, ram), at)| (at, cpu, ram)),
                );
                group(stored.into_iter(), step(range))
            };
            self.points = Some((range, points));
        }
        // Long ranges are read once a minute, but their tip always marks the present.
        if let Some(end) = self.end()
            && let Some((_, points)) = &mut self.points
            && let Some(last) = points.last_mut()
            && end - last.at < 90.
        {
            last.at = end;
        }
        self.points.as_ref().map_or(&[], |(_, points)| points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_keep_averages_peaks_and_the_last_moment() {
        let samples = [
            (0., 10., 50.),
            (4., 90., 52.),
            (9., 20., 54.),
            (10., 5., 60.),
        ];
        let points = group(samples.into_iter(), 10.);
        assert_eq!(points.len(), 2);
        assert_eq!((points[0].at, points[1].at), (9., 10.));
        assert_eq!((points[0].mean, points[0].peak), ([40., 52.], [90., 54.]));
        assert!(group(std::iter::empty(), 10.).is_empty());
    }

    #[test]
    fn live_samples_are_bounded_and_follow_the_clock_back() {
        let db = database::open();
        let mut history = History::default();
        assert!(history.minute().is_none());
        assert!(history.points(&db, 60).is_empty());
        for i in 0..4000 {
            history.push(f64::from(i) * 0.5, (i % 2) as f32 * 100., 40.);
        }
        assert_eq!(history.live.len(), 1801);
        assert_eq!(history.minute(), Some((50., 40.)));
        for range in RANGES {
            assert!(history.points(&db, range).len() <= POINTS as usize + 2);
        }
        history.push(1500., 10., 40.);
        assert_eq!(history.end(), Some(1500.));
        assert!(
            history
                .live
                .iter()
                .zip(history.live.iter().skip(1))
                .all(|(a, b)| a.0 < b.0)
        );
    }

    #[test]
    fn long_ranges_read_stored_minutes_and_pruning_respects_the_limit() {
        let db = database::open();
        let day = f64::from(DAY);
        for (age, cpu) in [(40. * day, 90.), (3. * day, 30.), (600., 20.)] {
            database::save_minute(&db, (now() - age, cpu, 50.)).unwrap();
        }
        let mut history = History::load(&db);
        assert_eq!(history.live.len(), 1);
        for (range, oldest) in [(3600, 20.), (7 * DAY, 30.), (30 * DAY, 30.)] {
            history.push(now(), 20., 50.);
            history.invalidate();
            assert_eq!(history.points(&db, range)[0].mean[0], oldest, "{range}");
        }
        assert_eq!(database::older(&db, None), 0);
        assert_eq!(database::prune(&db, None).unwrap(), 0);
        assert_eq!(database::older(&db, Some(30)), 1);
        assert_eq!(database::prune(&db, Some(30)).unwrap(), 1);
        assert_eq!(database::prune(&db, Some(1)).unwrap(), 1);
        assert_eq!(database::storage(&db).0, 1);
    }

    #[test]
    fn saved_minutes_fill_only_what_was_not_drawn() {
        let db = database::open();
        let mut history = History::default();
        history.push(1000., 10., 50.);
        // The window was visible for this one and hidden for the rest.
        history.saved((1010., 90., 50.));
        assert_eq!(history.live.len(), 1);
        history.saved((1070., 20., 50.));
        history.saved((1130., 30., 50.));
        history.push(1140., 40., 50.);
        assert_eq!(history.live.len(), 4);
        assert_eq!(history.points(&db, 900).len(), 4);
    }

    #[test]
    #[ignore = "manual query benchmark"]
    fn benchmark_history() {
        let db = database::open();
        db.execute_batch(
            "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<525600)
             INSERT INTO minutes(at,cpu,ram)
             SELECT unixepoch()-(525600-i)*60, abs(random()%1000), 500 FROM n",
        )
        .unwrap();
        eprintln!("bytes={}", database::storage(&db).1);
        let mut history = History::load(&db);
        for range in RANGES {
            history.invalidate();
            let start = std::time::Instant::now();
            let n = history.points(&db, range).len();
            eprintln!("range={range} points={n} {:?}", start.elapsed());
        }
    }
}
