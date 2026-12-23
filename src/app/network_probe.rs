//! Keep blocking network commands off the UI thread and bound queued readings.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread::Thread,
    time::Duration,
};

pub(super) struct Reading {
    pub(super) ping: Option<f32>,
    pub(super) jitter: Option<f32>,
    pub(super) interfaces: Vec<String>,
}
pub(super) struct Probe {
    enabled: Arc<AtomicBool>,
    readings: Receiver<Reading>,
    worker: Thread,
}
impl Probe {
    pub(super) fn start() -> Self {
        let (tx, readings) = mpsc::sync_channel(1);
        let enabled = Arc::new(AtomicBool::new(false));
        let active = Arc::downgrade(&enabled);
        let worker = std::thread::spawn(move || {
            while let Some(flag) = active.upgrade() {
                if flag.load(Ordering::Relaxed) {
                    let (ping, jitter) = ping_stats();
                    let reading = Reading {
                        ping,
                        jitter,
                        interfaces: interface_addresses(),
                    };
                    if tx.send(reading).is_err() {
                        break;
                    }
                }
                drop(flag);
                std::thread::park_timeout(Duration::from_secs(5));
            }
        })
        .thread()
        .clone();
        Self {
            enabled,
            readings,
            worker,
        }
    }
    pub(super) fn set_enabled(&self, enabled: bool) {
        // Wakes the worker on activation so the page does not wait out its nap.
        if !self.enabled.swap(enabled, Ordering::Relaxed) && enabled {
            self.worker.unpark();
        }
    }
    pub(super) fn try_read(&self) -> Option<Reading> {
        self.readings.try_recv().ok()
    }
}
pub(super) fn interface_addresses() -> Vec<String> {
    std::process::Command::new("ip")
        .args(["-o", "-4", "addr", "show", "scope", "global"])
        .output()
        .ok()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|line| {
                    let parts: Vec<_> = line.split_whitespace().collect();
                    let inet = parts.iter().position(|p| *p == "inet")?;
                    let iface = *parts.get(1)?;
                    let kind = if iface.starts_with("tailscale")
                        || iface.starts_with("tun")
                        || iface.starts_with("wg")
                        || iface.starts_with("vpn")
                    {
                        "VPN"
                    } else {
                        "Local"
                    };
                    Some(format!("{kind} · {iface} · {}", parts.get(inet + 1)?))
                })
                .collect()
        })
        .unwrap_or_default()
}
fn ping_stats() -> (Option<f32>, Option<f32>) {
    let output = std::process::Command::new("ping")
        .args(["-n", "-c", "2", "-W", "1", "1.1.1.1"])
        .output();
    let text = output
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    let stats = text.lines().find(|line| line.contains("min/avg/max"));
    let Some(stats) = stats else {
        return (None, None);
    };
    let values = stats
        .split('=')
        .nth(1)
        .unwrap_or("")
        .split_whitespace()
        .next()
        .unwrap_or("");
    let nums: Vec<f32> = values
        .split('/')
        .filter_map(|value| value.parse().ok())
        .collect();
    (nums.get(1).copied(), nums.get(3).copied())
}
