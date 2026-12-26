//! Starts the resident process with the session.
//!
//! Desktops run the entries of `~/.config/autostart`, but compositors such as Hyprland do not.
//! Those that announce their session to systemd get a user unit instead.
use super::tray::{RESIDENT_FLAG, executable};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const ENTRY: &str = "autostart/sys-dashboard.desktop";
const UNIT: &str = "systemd/user/sys-dashboard.service";
const LINK: &str = "systemd/user/graphical-session.target.wants/sys-dashboard.service";

/// Tests never touch the session of the user.
fn root() -> Option<PathBuf> {
    if cfg!(test) { None } else { dirs::config_dir() }
}

/// An AppImage runs from a mount that disappears, so it starts from its own file.
fn program() -> io::Result<PathBuf> {
    let path = executable()?;
    // Programs opened from another AppImage inherit its variables.
    let inside = std::env::var_os("APPDIR").is_some_and(|dir| path.starts_with(dir));
    Ok(std::env::var_os("APPIMAGE")
        .filter(|_| inside)
        .map_or(path, PathBuf::from))
}

fn systemctl(args: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The files are the only record, so a change made with another program is respected.
/// An update can move the program, and then its entry is written again.
pub fn enabled() -> bool {
    let Some(root) = root() else { return false };
    let Some(program) = target(&root) else {
        return false;
    };
    if !program.exists() {
        let _ = set(true);
    }
    true
}

pub fn set(on: bool) -> io::Result<()> {
    let Some(root) = root() else { return Ok(()) };
    let unit = on && systemctl(&["--quiet", "is-active", "graphical-session.target"]);
    let result = write(&root, on.then_some((program()?.as_path(), unit)));
    // Only matters to a manager that outlives the session.
    std::thread::spawn(|| systemctl(&["daemon-reload"]));
    result
}

/// The program that starts with the session.
fn target(root: &Path) -> Option<PathBuf> {
    let read = |file: &str| fs::read_to_string(root.join(file)).ok();
    let body = read(LINK).or_else(|| {
        // Desktop settings turn an entry off without deleting it.
        read(ENTRY).filter(|body| {
            !body
                .lines()
                .any(|line| matches!(line, "Hidden=true" | "X-GNOME-Autostart-enabled=false"))
        })
    })?;
    let command = body.lines().find_map(|line| {
        line.strip_prefix("Exec=")
            .or(line.strip_prefix("ExecStart="))
    })?;
    let path = command.strip_prefix('"')?.rsplit_once('"')?.0;
    Some(unescape(path).into())
}

/// Replace what exists with an entry for the program, as a unit or for the desktop.
fn write(root: &Path, program: Option<(&Path, bool)>) -> io::Result<()> {
    for file in [LINK, UNIT, ENTRY] {
        match fs::remove_file(root.join(file)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    let Some((program, unit)) = program else {
        return Ok(());
    };
    let path = program
        .to_str()
        .filter(|path| !path.contains(char::is_control))
        .ok_or(io::ErrorKind::InvalidFilename)?;
    let create = |file: &str, body: String| {
        let file = root.join(file);
        fs::create_dir_all(file.parent().unwrap_or(root))?;
        fs::write(file, body)
    };
    if !unit {
        return create(
            ENTRY,
            format!(
                "[Desktop Entry]\nType=Application\nName=Sys Dashboard\nIcon=sys-dashboard\n\
                 Exec=\"{}\" {RESIDENT_FLAG}\n",
                // The value is escaped once as a string and once as an argument.
                escape(path, "\"`$\\").replace('\\', "\\\\")
            ),
        );
    }
    create(
        UNIT,
        format!(
            "[Unit]\nDescription=Sys Dashboard in the background\n\
             PartOf=graphical-session.target\nAfter=graphical-session.target\n\n\
             [Service]\nExecStart=\"{}\" {RESIDENT_FLAG}\n\
             # Links opened from the window outlive it.\nKillMode=process\n\n\
             [Install]\nWantedBy=graphical-session.target\n",
            escape(path, "\"\\")
        ),
    )?;
    let link = root.join(LINK);
    fs::create_dir_all(link.parent().unwrap_or(root))?;
    std::os::unix::fs::symlink("../sys-dashboard.service", link)
}

/// `%` starts a code in both formats and is written twice.
fn escape(path: &str, special: &str) -> String {
    let mut text = String::with_capacity(path.len());
    for c in path.chars() {
        if c == '%' {
            text.push('%');
        } else if special.contains(c) {
            text.push('\\');
        }
        text.push(c);
    }
    text
}

/// Enough to find the file again. Whatever is not recognized is simply written again.
fn unescape(path: &str) -> String {
    path.replace("%%", "%").replace("\\\\$", "$")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_entry_exists_and_it_leads_to_the_program() {
        let root = std::env::temp_dir().join(format!("sysdash-autostart-{}", std::process::id()));
        let has = |file: &str| fs::symlink_metadata(root.join(file)).is_ok();
        let program = Path::new("/opt/My $Apps/100%/sys-dashboard");
        assert_eq!(target(&root), None);
        for unit in [true, false, true] {
            write(&root, Some((program, unit))).unwrap();
            assert_eq!(target(&root).as_deref(), Some(program));
            assert_eq!([has(UNIT), has(LINK), has(ENTRY)], [unit, unit, !unit]);
        }
        let body = fs::read_to_string(root.join(LINK)).unwrap();
        assert!(body.contains("ExecStart=\"/opt/My $Apps/100%%/sys-dashboard\" --tray\n"));
        write(&root, Some((program, false))).unwrap();
        let entry = root.join(ENTRY);
        let body = fs::read_to_string(&entry).unwrap();
        assert!(body.contains("Exec=\"/opt/My \\\\$Apps/100%%/sys-dashboard\" --tray\n"));
        fs::write(&entry, body + "X-GNOME-Autostart-enabled=false\n").unwrap();
        assert_eq!(target(&root), None);
        write(&root, None).unwrap();
        assert!(![UNIT, LINK, ENTRY].into_iter().any(has));
        fs::remove_dir_all(&root).unwrap();
    }
}
