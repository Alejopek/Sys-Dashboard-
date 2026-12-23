//! Per-core temperature from hwmon and package power from RAPL.
use super::{Energy, celsius, children, file_name, number, read};
use std::{
    collections::HashMap,
    fs::File,
    io::ErrorKind,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Instant,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    /// The CPU or kernel does not expose the counter.
    #[default]
    Missing,
    /// Present, but Linux only lets root read it.
    Locked,
    /// The authentication dialog is open.
    Waiting,
    Ready,
}

#[derive(Default)]
pub struct CpuSensors {
    package: Vec<PathBuf>,
    cores: Vec<Option<PathBuf>>,
    rails: Vec<Energy>,
    graphics_rail: Option<Energy>,
    grant: Option<Receiver<bool>>,
    /// The last authentication attempt was cancelled or failed.
    pub denied: bool,
    pub access: Access,
    pub temperature: Option<f32>,
    pub core_temperatures: Vec<Option<f32>>,
    pub watts: Option<f32>,
    /// The graphics domain of an integrated GPU.
    pub graphics_watts: Option<f32>,
}

impl CpuSensors {
    /// Forgets counter readings so the next one does not average the time away.
    pub fn clear(&mut self) {
        for rail in self.rails.iter_mut().chain(&mut self.graphics_rail) {
            rail.last = None;
        }
    }

    pub fn discover(sys: &Path) -> Self {
        let mut result = Self::default();
        let mut labels = HashMap::new();
        for hwmon in children(sys.join("class/hwmon")) {
            let name = read(hwmon.join("name")).unwrap_or_default();
            if !matches!(
                name.as_str(),
                "coretemp" | "k10temp" | "zenpower" | "cpu_thermal" | "fam15h_power"
            ) {
                continue;
            }
            let inputs: Vec<_> = children(&hwmon)
                .into_iter()
                .filter_map(|input| {
                    let sensor = file_name(&input)
                        .strip_prefix("temp")?
                        .strip_suffix("_input")?
                        .to_owned();
                    let label = read(hwmon.join(format!("temp{sensor}_label"))).unwrap_or_default();
                    Some((label, input))
                })
                .collect();
            let socket = inputs
                .iter()
                .find_map(|(label, _)| label.strip_prefix("Package id ")?.parse::<u32>().ok())
                .unwrap_or(0);
            // Tdie is the real AMD temperature. Tctl may carry a fan-control offset.
            let main = inputs
                .iter()
                .position(|(label, _)| label.starts_with("Package id"))
                .or_else(|| inputs.iter().position(|(label, _)| label == "Tdie"))
                .or_else(|| inputs.iter().position(|(label, _)| label == "Tctl"))
                .unwrap_or(0);
            for (i, (label, input)) in inputs.into_iter().enumerate() {
                if let Some(core) = label
                    .strip_prefix("Core ")
                    .and_then(|c| c.parse::<u32>().ok())
                {
                    labels.insert((socket, core), input);
                } else if i == main {
                    result.package.push(input);
                }
            }
        }
        // Hybrid CPUs skip core ids, so match them through the kernel topology.
        for cpu in 0.. {
            let topology = sys.join(format!("devices/system/cpu/cpu{cpu}"));
            if !topology.is_dir() {
                break;
            }
            let id = |file: &str| number::<u32>(topology.join("topology").join(file));
            result.cores.push(
                id("core_id")
                    .and_then(|core| labels.get(&(id("physical_package_id").unwrap_or(0), core)))
                    .cloned(),
            );
        }
        for zone in children(sys.join("class/powercap")) {
            // The MMIO interface repeats the same package.
            if !file_name(&zone).starts_with("intel-rapl:") {
                continue;
            }
            let energy = || {
                Energy::new(
                    zone.join("energy_uj"),
                    number(zone.join("max_energy_range_uj")),
                )
            };
            match read(zone.join("name")).as_deref() {
                Some(name) if name.starts_with("package") => result.rails.push(energy()),
                Some("uncore") => result.graphics_rail = Some(energy()),
                _ => {}
            }
        }
        result.access = result.check_access();
        result
    }

    pub fn has_temperature(&self) -> bool {
        !self.package.is_empty() || self.cores.iter().any(Option::is_some)
    }

    pub fn has_graphics_power(&self) -> bool {
        self.graphics_rail.is_some()
    }

    fn check_access(&self) -> Access {
        match self.rails.first().map(|rail| File::open(&rail.path)) {
            Some(Ok(_)) => Access::Ready,
            Some(Err(e)) if e.kind() == ErrorKind::PermissionDenied => Access::Locked,
            _ => Access::Missing,
        }
    }

    pub fn refresh(&mut self) {
        self.poll();
        self.temperature = self.package.iter().filter_map(celsius).reduce(f32::max);
        // Sibling threads share a sensor and sit next to each other.
        let mut last: Option<(&PathBuf, Option<f32>)> = None;
        self.core_temperatures.clear();
        for path in &self.cores {
            let value = path.as_ref().and_then(|path| match last {
                Some((previous, value)) if previous == path => value,
                _ => {
                    let value = celsius(path);
                    last = Some((path, value));
                    value
                }
            });
            self.core_temperatures.push(value);
        }
        if self.temperature.is_none() {
            self.temperature = self
                .core_temperatures
                .iter()
                .copied()
                .flatten()
                .reduce(f32::max);
        }
        if self.access == Access::Ready {
            let now = Instant::now();
            self.watts = self
                .rails
                .iter_mut()
                .map(|rail| rail.watts(now))
                .sum::<Option<f32>>();
            self.graphics_watts = self.graphics_rail.as_mut().and_then(|r| r.watts(now));
        }
    }

    /// Ask polkit to give this user the energy counters until the next boot.
    pub fn unlock(&mut self, ctx: eframe::egui::Context) {
        if self.access != Access::Locked {
            return;
        }
        let Ok(user) = std::fs::metadata("/proc/self").map(|m| m.uid()) else {
            return;
        };
        let files: Vec<_> = self
            .rails
            .iter()
            .chain(&self.graphics_rail)
            .filter_map(|rail| rail.path.canonicalize().ok())
            .collect();
        if files.is_empty() {
            self.access = self.check_access();
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.grant = Some(rx);
        self.denied = false;
        self.access = Access::Waiting;
        std::thread::spawn(move || {
            // Changing the owner keeps the counter hidden from every other user.
            let granted = Command::new("pkexec")
                .args(["/usr/bin/chown", &user.to_string(), "--"])
                .args(files)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success());
            let _ = tx.send(granted);
            ctx.request_repaint();
        });
    }

    /// Collect the authentication result. Returns true when it just changed.
    pub fn poll(&mut self) -> bool {
        let Some(grant) = &self.grant else {
            return false;
        };
        let granted = match grant.try_recv() {
            Ok(granted) => granted,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => false,
        };
        self.grant = None;
        self.access = self.check_access();
        self.denied = !granted || self.access != Access::Ready;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hardware::Fixture;

    fn topology(files: &Fixture, cores: &[(u32, u32)]) {
        for (cpu, (socket, core)) in cores.iter().enumerate() {
            let dir = format!("devices/system/cpu/cpu{cpu}/topology");
            files.write(&format!("{dir}/core_id"), &core.to_string());
            files.write(&format!("{dir}/physical_package_id"), &socket.to_string());
        }
    }

    #[test]
    fn hybrid_core_ids_map_to_their_own_sensor() {
        let files = Fixture::new("cpu-hybrid");
        topology(&files, &[(0, 0), (0, 0), (0, 4), (0, 4), (0, 8), (0, 9)]);
        files.write("class/hwmon/hwmon1/name", "nvme");
        files.write("class/hwmon/hwmon1/temp1_input", "90000");
        for (sensor, label, value) in [
            (1, "Package id 0", 61000),
            (2, "Core 0", 52000),
            (6, "Core 4", 55000),
            (10, "Core 8", 48000),
        ] {
            files.write(&format!("class/hwmon/hwmon4/temp{sensor}_label"), label);
            files.write(
                &format!("class/hwmon/hwmon4/temp{sensor}_input"),
                &value.to_string(),
            );
        }
        files.write("class/hwmon/hwmon4/name", "coretemp");
        let mut cpu = CpuSensors::discover(files.root());
        cpu.refresh();
        assert_eq!(cpu.temperature, Some(61.));
        assert_eq!(
            cpu.core_temperatures,
            [Some(52.), Some(52.), Some(55.), Some(55.), Some(48.), None]
        );
        assert_eq!(cpu.access, Access::Missing);
    }

    #[test]
    fn two_sockets_do_not_mix_their_cores() {
        let files = Fixture::new("cpu-sockets");
        topology(&files, &[(0, 0), (1, 0)]);
        for (socket, value) in [(0, 40000), (1, 70000)] {
            let dir = format!("class/hwmon/hwmon{socket}");
            files.write(&format!("{dir}/name"), "coretemp");
            files.write(
                &format!("{dir}/temp1_label"),
                &format!("Package id {socket}"),
            );
            files.write(&format!("{dir}/temp1_input"), &value.to_string());
            files.write(&format!("{dir}/temp2_label"), "Core 0");
            files.write(&format!("{dir}/temp2_input"), &(value + 1000).to_string());
        }
        let mut cpu = CpuSensors::discover(files.root());
        cpu.refresh();
        assert_eq!(cpu.temperature, Some(70.));
        assert_eq!(cpu.core_temperatures, [Some(41.), Some(71.)]);
    }

    #[test]
    fn amd_reports_only_the_die_and_rapl_ignores_duplicates() {
        let files = Fixture::new("cpu-amd");
        topology(&files, &[(0, 0), (0, 1)]);
        files.write("class/hwmon/hwmon0/name", "k10temp");
        files.write("class/hwmon/hwmon0/temp1_label", "Tctl");
        files.write("class/hwmon/hwmon0/temp1_input", "80000");
        files.write("class/hwmon/hwmon0/temp2_label", "Tdie");
        files.write("class/hwmon/hwmon0/temp2_input", "70000");
        for (zone, name) in [
            ("intel-rapl:0", "package-0"),
            ("intel-rapl:0:0", "core"),
            ("intel-rapl:0:1", "uncore"),
            ("intel-rapl:1", "psys"),
            ("intel-rapl-mmio:0", "package-0"),
        ] {
            files.write(&format!("class/powercap/{zone}/name"), name);
            files.write(&format!("class/powercap/{zone}/energy_uj"), "1");
        }
        let mut cpu = CpuSensors::discover(files.root());
        cpu.refresh();
        assert_eq!(cpu.temperature, Some(70.));
        assert_eq!(cpu.core_temperatures, [None, None]);
        assert_eq!(cpu.rails.len(), 1);
        assert!(cpu.graphics_rail.is_some());
        assert_eq!(cpu.access, Access::Ready);
    }
}
