//! Read-only Linux hardware readers. Each one takes its root so tests can use fixtures.
pub(super) mod battery;
pub(super) mod cpu;
pub(super) mod gpu;
pub(super) mod memory;
pub(super) mod system;

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    str::FromStr,
    time::Instant,
};

fn read(path: impl AsRef<Path>) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

fn number<T: FromStr>(path: impl AsRef<Path>) -> Option<T> {
    read(path)?.parse().ok()
}

fn children(path: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    entries
}

fn file_name(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

/// Sensors report millidegrees. Disconnected ones return absurd values.
fn celsius(path: impl AsRef<Path>) -> Option<f32> {
    number::<f32>(path)
        .map(|v| v / 1000.)
        .filter(|v| (-50. ..=150.).contains(v))
}

pub(super) fn push(history: &mut VecDeque<f32>, value: Option<f32>) {
    let Some(value) = value.filter(|v| v.is_finite()) else {
        return;
    };
    history.push_back(value);
    if history.len() > 120 {
        history.pop_front();
    }
}

/// A cumulative microjoule counter that becomes watts between two reads.
#[derive(Default)]
struct Energy {
    path: PathBuf,
    range: Option<u64>,
    last: Option<(Instant, u64)>,
}

impl Energy {
    fn new(path: PathBuf, range: Option<u64>) -> Self {
        Self {
            path,
            range,
            last: None,
        }
    }

    fn watts(&mut self, now: Instant) -> Option<f32> {
        let Some(value) = number::<u64>(&self.path) else {
            self.last = None;
            return None;
        };
        let (before, start) = self.last.replace((now, value))?;
        let seconds = now.duration_since(before).as_secs_f64();
        // The counter wraps around at `max_energy_range_uj`.
        let spent = value.checked_sub(start).or_else(|| {
            self.range
                .and_then(|max| max.checked_sub(start)?.checked_add(value))
        })?;
        // A counter reset looks like a wrap and would read as kilowatts.
        (seconds > 0.05)
            .then(|| (spent as f64 / 1e6 / seconds) as f32)
            .filter(|watts| *watts < 2000.)
    }
}

#[cfg(test)]
pub(super) struct Fixture(PathBuf);

#[cfg(test)]
impl Fixture {
    pub(super) fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("sysdash-fixture-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
    pub(super) fn root(&self) -> &Path {
        &self.0
    }
    pub(super) fn write(&self, path: &str, body: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("{body}\n")).unwrap();
    }
    pub(super) fn link(&self, path: &str, target: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target, path).unwrap();
    }
}

#[cfg(test)]
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_reset_counter_is_not_reported_as_kilowatts() {
        let files = Fixture::new("energy-reset");
        files.write("energy_uj", "5000000000");
        let mut rail = Energy::new(files.root().join("energy_uj"), Some(262_143_328_850));
        let now = Instant::now();
        assert_eq!(rail.watts(now), None);
        files.write("energy_uj", "1000000");
        assert_eq!(rail.watts(now + Duration::from_secs(1)), None);
    }

    #[test]
    fn energy_counter_becomes_watts_and_survives_wraparound() {
        let files = Fixture::new("energy");
        files.write("energy_uj", "9000000");
        let mut rail = Energy::new(files.root().join("energy_uj"), Some(10_000_000));
        let now = Instant::now();
        assert_eq!(rail.watts(now), None);
        files.write("energy_uj", "4000000");
        // 1 J until the wrap and 4 J after it, in two seconds.
        let watts = rail.watts(now + Duration::from_secs(2)).unwrap();
        assert!((watts - 2.5).abs() < 0.001);
        files.write("energy_uj", "denied");
        assert_eq!(rail.watts(now + Duration::from_secs(3)), None);
        assert!(rail.last.is_none());
    }

    #[test]
    fn histories_are_bounded_and_skip_missing_samples() {
        let mut history = VecDeque::new();
        for i in 0..200 {
            push(&mut history, (i % 2 == 0).then_some(i as f32));
        }
        push(&mut history, Some(f32::NAN));
        assert_eq!(history.len(), 100);
        for _ in 0..200 {
            push(&mut history, Some(1.));
        }
        assert_eq!(history.len(), 120);
    }
}
