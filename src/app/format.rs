use super::{VecDeque, settings};

pub(super) fn compact_bytes(bytes: u64) -> String {
    let mut value = bytes as f64;
    let units = ["B", "K", "M", "G", "T"];
    let mut unit = 0;
    while value >= 1024. && unit < units.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0}{}", units[unit])
    } else {
        format!("{value:.2}{}", units[unit])
    }
}

pub(super) fn format_duration(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds / 3_600) % 24;
    let minutes = (seconds / 60) % 60;
    if days > 0 {
        format!("{days}d {hours:02}h {minutes:02}m")
    } else {
        format!("{hours:02}h {minutes:02}m")
    }
}

pub(super) fn bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = value as f64;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}
pub(super) fn average(values: &VecDeque<f32>) -> f32 {
    if values.is_empty() {
        0.
    } else {
        values.iter().sum::<f32>() / values.len() as f32
    }
}
pub(super) fn speed(n: u64) -> String {
    if settings::current().bits {
        let bits = n as f64 * 8.;
        return if bits >= 1e6 {
            format!("{:.1} Mb/s", bits / 1e6)
        } else if bits >= 1e3 {
            format!("{:.1} kb/s", bits / 1e3)
        } else {
            format!("{bits:.0} b/s")
        };
    }
    let (v, u) = if n >= 1_048_576 {
        (n as f64 / 1_048_576., "MB/s")
    } else if n >= 1024 {
        (n as f64 / 1024., "KB/s")
    } else {
        (n as f64, "B/s")
    };
    format!("{v:.1} {u}")
}
