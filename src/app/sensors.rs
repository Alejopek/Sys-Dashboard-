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
