use super::tr;
pub(super) fn thread_count(pid: u32) -> usize {
    // Field 20 follows the parenthesized executable name, which may contain spaces or ")".
    std::fs::read(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            let end = stat.iter().rposition(|&b| b == b')')?;
            std::str::from_utf8(&stat[end + 1..])
                .ok()?
                .split_ascii_whitespace()
                .nth(17)?
                .parse()
                .ok()
        })
        .unwrap_or(1)
}
pub(super) fn process_program(process: &sysinfo::Process) -> String {
    let name = process.name().to_string_lossy().trim().to_owned();
    if !name.is_empty() {
        return name;
    }
    process
        .exe()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| tr("proceso desconocido", "unknown process").into())
}

pub(super) fn meminfo_value(key: &str) -> Option<u64> {
    std::fs::read_to_string("/proc/meminfo")
        .ok()?
        .lines()
        .find_map(|line| {
            let (label, value) = line.split_once(':')?;
            if label != key {
                return None;
            }
            value
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
                .map(|kb| kb * 1024)
        })
}
pub(super) fn battery_info() -> (Option<u8>, bool) {
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return (None, false);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = std::fs::read_to_string(path.join("type")).unwrap_or_default();
        if kind.trim() != "Battery" {
            continue;
        }
        let capacity = std::fs::read_to_string(path.join("capacity"))
            .ok()
            .and_then(|v| v.trim().parse().ok());
        let status = std::fs::read_to_string(path.join("status")).unwrap_or_default();
        return (capacity, status.trim() == "Charging");
    }
    (None, false)
}

pub(super) fn gpu_clock() -> Option<f32> {
    std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .find_map(|e| {
            let name = e.file_name();
            let card = name.to_str()?.strip_prefix("card")?;
            card.parse::<u32>().ok()?;
            ["gt/gt0/rps_cur_freq_mhz", "gt_cur_freq_mhz"]
                .iter()
                .find_map(|file| {
                    std::fs::read_to_string(e.path().join(file))
                        .ok()?
                        .trim()
                        .parse()
                        .ok()
                })
        })
}
