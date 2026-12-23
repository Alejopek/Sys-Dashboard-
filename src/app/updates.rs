//! Release check against the AUR, plus the links of the About section.
use super::{egui, settings};
use std::{
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Instant,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPOSITORY: &str = "https://github.com/Alejopek/Sys-Dashboard-";
pub const PACKAGE: &str = "https://aur.archlinux.org/packages/sys-dashboard";
const RELEASES: &str = "https://aur.archlinux.org/rpc/v5/info/sys-dashboard";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Failed,
}

#[derive(Default)]
pub struct Updates {
    pub status: Status,
    pub changed: Option<Instant>,
    answer: Option<Receiver<Option<String>>>,
}

impl Updates {
    /// Nothing is sent besides the request itself.
    pub fn check(&mut self, ctx: &egui::Context) {
        if self.answer.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.answer = Some(rx);
        self.set(Status::Checking);
        std::thread::spawn(move || {
            let body = Command::new("curl")
                .args(["-fsS", "--proto", "=https", "--max-time", "10"])
                .args(["--max-filesize", "65536", "--user-agent", "sys-dashboard"])
                .arg(RELEASES)
                .stderr(Stdio::null())
                .output()
                .ok()
                .filter(|out| out.status.success());
            let version = body.and_then(|out| published(&String::from_utf8_lossy(&out.stdout)));
            let _ = tx.send(version);
            ctx.request_repaint();
        });
    }

    /// Check once per session when the user asked for it.
    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.changed.is_none() && settings::current().check_updates && !cfg!(test) {
            self.check(ctx);
        }
        let Some(answer) = &self.answer else { return };
        let version = match answer.try_recv() {
            Ok(version) => version,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
        };
        self.answer = None;
        self.set(match version {
            Some(v) if newer(&v, VERSION) => Status::Available(v),
            Some(_) => Status::Current,
            None => Status::Failed,
        });
    }

    fn set(&mut self, status: Status) {
        self.status = status;
        self.changed = Some(Instant::now());
    }

    pub fn available(&self) -> bool {
        matches!(self.status, Status::Available(_))
    }
}

/// `"Version":"1:1.7.0-2"` without the epoch and the package release.
fn published(body: &str) -> Option<String> {
    let (_, rest) = body.split_once("\"Version\":\"")?;
    let (version, _) = rest.split_once('"')?;
    let version = version.split_once(':').map_or(version, |(_, v)| v);
    let version = version.split_once('-').map_or(version, |(v, _)| v);
    parts(version)?;
    Some(version.to_owned())
}

fn parts(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|n| n.parse().ok()).collect()
}

fn newer(remote: &str, local: &str) -> bool {
    match (parts(remote), parts(local)) {
        (Some(remote), Some(local)) => remote > local,
        _ => false,
    }
}

/// Hand a link to the desktop without waiting for the browser.
pub fn open(url: String) {
    if cfg!(test) {
        return;
    }
    std::thread::spawn(move || {
        let _ = Command::new("xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

/// A prefilled issue. GitHub shows it for editing before anything is published.
pub fn issue(diagnostics: &str) -> String {
    let body = if settings::current().english {
        format!(
            "### What happened?\n\n\n### Steps to reproduce\n\n1. \n\n### Environment\n\n{diagnostics}\n"
        )
    } else {
        format!(
            "### ¿Qué pasó?\n\n\n### Pasos para reproducirlo\n\n1. \n\n### Entorno\n\n{diagnostics}\n"
        )
    };
    format!("{REPOSITORY}/issues/new?body={}", encode(&body))
}

fn encode(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(text.len() * 2);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aur_answers_are_compared_by_number() {
        let body =
            r#"{"resultcount":1,"results":[{"Name":"sys-dashboard","Version":"1:1.10.0-2"}]}"#;
        assert_eq!(published(body).as_deref(), Some("1.10.0"));
        assert_eq!(published(r#"{"resultcount":0,"results":[]}"#), None);
        assert_eq!(published(r#"{"Version":"<script>"}"#), None);
        assert!(newer("1.10.0", "1.9.9"));
        assert!(newer("2.0", "1.9.9"));
        assert!(!newer("1.7.0", "1.7.0"));
        assert!(!newer("1.6.9", "1.7.0"));
        assert!(parts(VERSION).is_some());
    }

    #[test]
    fn answers_settle_once() {
        for (answer, expected) in [
            (
                Some("999.0.0".to_owned()),
                Status::Available("999.0.0".into()),
            ),
            (Some("0.1.0".to_owned()), Status::Current),
            (None, Status::Failed),
        ] {
            let (tx, rx) = mpsc::channel();
            let mut updates = Updates {
                answer: Some(rx),
                ..Default::default()
            };
            let ctx = egui::Context::default();
            updates.poll(&ctx);
            assert_eq!(updates.status, Status::Idle);
            tx.send(answer).unwrap();
            updates.poll(&ctx);
            assert_eq!(updates.status, expected);
            assert!(updates.answer.is_none());
        }
    }

    #[test]
    fn issue_links_escape_every_reserved_character() {
        let url = issue("Kernel: 7.2 & ñ #1");
        let query = url.strip_prefix(REPOSITORY).unwrap();
        assert!(query.contains("Kernel%3A%207.2%20%26%20%C3%B1%20%231"));
        assert!(!query.contains([' ', '#', '&', '\n']));
    }
}
