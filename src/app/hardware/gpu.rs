//! Graphics cards from DRM sysfs, with `nvidia-smi` on a worker for the NVIDIA driver.
use super::{Energy, celsius, children, file_name, number, push, read};
use std::{
    collections::{HashMap, VecDeque},
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub usage: Option<f32>,
    pub clock: Option<f32>,
    pub max_clock: Option<f32>,
    pub temperature: Option<f32>,
    pub watts: Option<f32>,
    pub used_memory: Option<u64>,
    pub total_memory: Option<u64>,
}

#[derive(Default)]
pub struct Gpu {
    pub name: String,
    pub driver: String,
    pub dedicated: bool,
    /// Runtime power management turned the card off. Reading it would wake it up.
    pub asleep: bool,
    /// Usage comes from the time outside RC6, not from an engine counter.
    pub estimated: bool,
    pub live: Live,
    pub usage: VecDeque<f32>,
    pub clock: VecDeque<f32>,
    pub temperature: VecDeque<f32>,
    pub watts: VecDeque<f32>,
    card: PathBuf,
    device: PathBuf,
    address: String,
    hwmon: Option<PathBuf>,
    energy: Option<Energy>,
    idle: Option<(Instant, u64)>,
}

#[derive(Default)]
pub struct Gpus {
    pub cards: Vec<Gpu>,
    nvidia: Option<NvidiaProbe>,
}

impl Gpus {
    pub fn discover(sys: &Path) -> Self {
        let mut cards: Vec<_> = children(sys.join("class/drm"))
            .into_iter()
            .filter(|card| {
                file_name(card)
                    .strip_prefix("card")
                    .is_some_and(|n| n.parse::<u32>().is_ok())
            })
            .filter_map(Gpu::discover)
            .collect();
        // The most capable card goes first.
        cards.sort_by_key(|gpu| !gpu.dedicated);
        Self {
            cards,
            nvidia: None,
        }
    }

    pub fn has_dedicated(&self) -> bool {
        self.cards.iter().any(|gpu| gpu.dedicated)
    }

    pub fn set_active(&mut self, active: bool) {
        if active && self.nvidia.is_none() {
            let nvidia: Vec<_> = self
                .cards
                .iter()
                .filter(|gpu| gpu.driver == "nvidia")
                .map(|gpu| (gpu.address.clone(), gpu.device.clone()))
                .collect();
            if !nvidia.is_empty() {
                self.nvidia = Some(NvidiaProbe::start(nvidia));
            }
        }
        if let Some(probe) = &self.nvidia {
            probe.enabled.store(active, Ordering::Relaxed);
        }
    }

    pub fn clear(&mut self) {
        for gpu in &mut self.cards {
            gpu.idle = None;
            if let Some(energy) = &mut gpu.energy {
                energy.last = None;
            }
            for history in [
                &mut gpu.usage,
                &mut gpu.clock,
                &mut gpu.temperature,
                &mut gpu.watts,
            ] {
                history.clear();
            }
        }
    }

    /// `die` carries the CPU package temperature and graphics rail for integrated GPUs.
    pub fn refresh(&mut self, die: (Option<f32>, Option<f32>)) {
        let now = Instant::now();
        let readings = self
            .nvidia
            .as_ref()
            .and_then(|probe| probe.readings.try_iter().last());
        for gpu in &mut self.cards {
            if gpu.driver == "nvidia" {
                gpu.asleep = suspended(&gpu.device);
                if gpu.asleep {
                    gpu.live = Live::default();
                } else if let Some(live) = readings.as_ref().and_then(|r| r.get(&gpu.address)) {
                    gpu.live = live.clone();
                }
            } else {
                gpu.sample(now);
            }
            if !gpu.dedicated {
                gpu.live.temperature = gpu.live.temperature.or(die.0);
                gpu.live.watts = gpu.live.watts.or(die.1);
            }
            for (history, value) in [
                (&mut gpu.usage, gpu.live.usage),
                (&mut gpu.clock, gpu.live.clock),
                (&mut gpu.temperature, gpu.live.temperature),
                (&mut gpu.watts, gpu.live.watts),
            ] {
                push(history, value);
            }
        }
    }
}

fn suspended(device: &Path) -> bool {
    // Touching a card that is falling asleep also cancels its suspension.
    matches!(
        read(device.join("power/runtime_status")).as_deref(),
        Some("suspended" | "suspending")
    )
}

impl Gpu {
    fn discover(card: PathBuf) -> Option<Self> {
        // Resolve the device before reading its attributes, so the PCI address is known.
        let device = card.join("device").canonicalize().ok()?;
        let id =
            |file: &str| u32::from_str_radix(read(device.join(file))?.strip_prefix("0x")?, 16).ok();
        let vendor = id("vendor")?;
        let address = file_name(&device).to_ascii_lowercase();
        let driver = device
            .join("driver")
            .read_link()
            .ok()
            .map(|path| file_name(&path).to_owned())
            .unwrap_or_default();
        let hwmon = children(device.join("hwmon")).into_iter().next();
        let dedicated = match vendor {
            0x10de => true,
            // The integrated controller always lives on the root bus.
            0x8086 => !address.starts_with("0000:00:"),
            // Only APUs report the voltage of the northbridge they share with the CPU.
            0x1002 => !hwmon.iter().flat_map(children).any(|file| {
                let name = file_name(&file);
                name.starts_with("in")
                    && name.ends_with("_label")
                    && read(&file).as_deref() == Some("vddnb")
            }),
            // Virtual displays.
            _ => false,
        };
        let name = id("device")
            .and_then(|device| pci_name(vendor, device))
            .unwrap_or_else(|| {
                match vendor {
                    0x10de => "NVIDIA",
                    0x8086 => "Intel Graphics",
                    0x1002 => "AMD Radeon",
                    0x1af4 => "Virtio GPU",
                    _ => "GPU",
                }
                .to_owned()
            });
        let energy = hwmon
            .as_ref()
            .map(|h| h.join("energy1_input"))
            .filter(|path| path.is_file())
            .map(|path| Energy::new(path, None));
        Some(Self {
            name,
            driver,
            dedicated,
            card,
            device,
            address,
            hwmon,
            energy,
            ..Default::default()
        })
    }

    fn has_sensor(&self, files: &[&str]) -> bool {
        self.driver == "nvidia"
            || self
                .hwmon
                .as_ref()
                .is_some_and(|h| files.iter().any(|file| h.join(file).is_file()))
    }

    pub fn has_temperature(&self) -> bool {
        self.has_sensor(&["temp1_input", "temp2_input"])
    }

    pub fn has_power(&self) -> bool {
        self.has_sensor(&["power1_average", "power1_input", "energy1_input"])
    }

    fn sample(&mut self, now: Instant) {
        self.asleep = suspended(&self.device);
        if self.asleep {
            self.live = Live::default();
            self.idle = None;
            return;
        }
        let first = |paths: &[&str]| paths.iter().find_map(|p| number::<f32>(self.card.join(p)));
        let sensor = |file: &str| self.hwmon.as_ref().map(|h| h.join(file));
        let mut live = Live {
            usage: number(self.device.join("gpu_busy_percent")),
            // `act` is zero while the engine sleeps, unlike the requested clock.
            clock: first(&[
                "gt_act_freq_mhz",
                "gt/gt0/rps_act_freq_mhz",
                "device/tile0/gt0/freq0/act_freq",
                "gt_cur_freq_mhz",
            ])
            .or_else(|| number::<f32>(sensor("freq1_input")?).map(|hz| hz / 1e6)),
            max_clock: first(&[
                "gt_RP0_freq_mhz",
                "gt/gt0/rps_RP0_freq_mhz",
                "device/tile0/gt0/freq0/rp0_freq",
            ]),
            temperature: sensor("temp1_input")
                .and_then(celsius)
                .or_else(|| celsius(sensor("temp2_input")?)),
            watts: ["power1_average", "power1_input"]
                .iter()
                .find_map(|file| number::<f32>(sensor(file)?))
                .map(|uw| uw / 1e6),
            used_memory: number(self.device.join("mem_info_vram_used")),
            total_memory: number(self.device.join("mem_info_vram_total")),
        };
        if live.watts.is_none() {
            live.watts = self.energy.as_mut().and_then(|e| e.watts(now));
        }
        self.estimated = live.usage.is_none();
        if self.estimated {
            let idle = [
                "gt/gt0/rc6_residency_ms",
                "power/rc6_residency_ms",
                "device/tile0/gt0/gtidle/idle_residency_ms",
            ]
            .iter()
            .find_map(|file| number::<u64>(self.card.join(file)));
            let previous = idle.and_then(|ms| self.idle.replace((now, ms)));
            live.usage = previous.zip(idle).and_then(|((before, start), end)| {
                let elapsed = now.duration_since(before).as_secs_f32() * 1000.;
                // A 32-bit counter wraps after several weeks. Skip that sample.
                let slept = end.checked_sub(start)? as f32;
                (elapsed > 50.).then(|| (100. * (1. - slept / elapsed)).clamp(0., 100.))
            });
        }
        self.live = live;
    }
}

/// Marketing names sit between brackets in the PCI database.
fn short_name(name: &str) -> String {
    name.rfind('[')
        .and_then(|start| name[start + 1..].split_once(']'))
        .map_or(name, |(inside, _)| inside)
        .trim()
        .to_owned()
}

fn pci_name(vendor: u32, device: u32) -> Option<String> {
    let file = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"]
        .iter()
        .find_map(|path| File::open(path).ok())?;
    find_pci_name(BufReader::new(file), vendor, device)
}

fn find_pci_name(mut ids: impl BufRead, vendor: u32, device: u32) -> Option<String> {
    let (vendor, device) = (format!("{vendor:04x}  "), format!("\t{device:04x}  "));
    let (mut line, mut inside) = (String::new(), false);
    loop {
        line.clear();
        if ids.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if inside {
            if let Some(name) = line.strip_prefix(&device) {
                return Some(short_name(name));
            }
            if !line.starts_with(['\t', '#']) {
                return None;
            }
        } else {
            inside = line.starts_with(&vendor);
        }
    }
}

/// Runs `nvidia-smi` only while its page is visible and never wakes a sleeping card.
struct NvidiaProbe {
    enabled: Arc<AtomicBool>,
    readings: Receiver<HashMap<String, Live>>,
}

impl NvidiaProbe {
    fn start(cards: Vec<(String, PathBuf)>) -> Self {
        let (tx, readings) = mpsc::sync_channel(1);
        let enabled = Arc::new(AtomicBool::new(false));
        let active = Arc::downgrade(&enabled);
        std::thread::spawn(move || {
            while let Some(flag) = active.upgrade() {
                if flag.load(Ordering::Relaxed) {
                    let awake: Vec<_> = cards
                        .iter()
                        .filter(|(_, device)| !suspended(device))
                        .map(|(address, _)| address.as_str())
                        .collect();
                    if !awake.is_empty()
                        && let Some(reading) = nvidia_smi(&awake.join(","))
                        && matches!(
                            tx.try_send(reading),
                            Err(mpsc::TrySendError::Disconnected(_))
                        )
                    {
                        break;
                    }
                }
                drop(flag);
                std::thread::sleep(Duration::from_millis(1500));
            }
        });
        Self { enabled, readings }
    }
}

fn nvidia_smi(ids: &str) -> Option<HashMap<String, Live>> {
    let output = Command::new("timeout")
        .args([
            "4",
            "nvidia-smi",
            "-i",
            ids,
            "--query-gpu=pci.bus_id,utilization.gpu,temperature.gpu,power.draw,clocks.gr,clocks.max.gr,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| parse_nvidia(&String::from_utf8_lossy(&output.stdout)))
}

fn parse_nvidia(text: &str) -> HashMap<String, Live> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(',').map(str::trim);
            // The tool prints an eight-digit domain and sysfs a four-digit one.
            let address = fields.next()?.to_ascii_lowercase();
            let (domain, slot) = address.split_once(':')?;
            let domain = u32::from_str_radix(domain, 16).ok()?;
            // Unsupported fields say “[N/A]”.
            let mut value = || fields.next()?.parse::<f32>().ok();
            let live = Live {
                usage: value(),
                temperature: value(),
                watts: value(),
                clock: value(),
                max_clock: value(),
                used_memory: value().map(|mib| mib as u64 * 1_048_576),
                total_memory: value().map(|mib| mib as u64 * 1_048_576),
            };
            Some((format!("{domain:04x}:{slot}"), live))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hardware::Fixture;

    fn card(files: &Fixture, n: u32, address: &str, vendor: &str, driver: &str) -> String {
        let device = format!("devices/{address}");
        files.write(&format!("{device}/vendor"), vendor);
        files.write(&format!("{device}/device"), "0xffff");
        files.link(&format!("{device}/driver"), &format!("../drivers/{driver}"));
        files.link(
            &format!("class/drm/card{n}/device"),
            &format!("../../../{device}"),
        );
        device
    }

    #[test]
    fn classifies_integrated_and_dedicated_cards() {
        let files = Fixture::new("gpu-kinds");
        card(&files, 0, "0000:00:02.0", "0x8086", "i915");
        card(&files, 1, "0000:03:00.0", "0x8086", "xe");
        let apu = card(&files, 2, "0000:05:00.0", "0x1002", "amdgpu");
        files.write(&format!("{apu}/hwmon/hwmon3/in0_label"), "vddgfx");
        files.write(&format!("{apu}/hwmon/hwmon3/in2_label"), "vddnb");
        card(&files, 3, "0000:06:00.0", "0x1002", "amdgpu");
        card(&files, 4, "0000:00:01.0", "0x1af4", "virtio-pci");
        files.write("class/drm/card0-eDP-1/status", "connected");
        let gpus = Gpus::discover(files.root());
        assert_eq!(gpus.cards.len(), 5);
        let dedicated: Vec<_> = gpus
            .cards
            .iter()
            .filter(|g| g.dedicated)
            .map(|g| g.address.as_str())
            .collect();
        assert_eq!(dedicated, ["0000:03:00.0", "0000:06:00.0"]);
        assert!(gpus.has_dedicated() && gpus.cards[0].dedicated);
    }

    #[test]
    fn reads_amd_sensors_and_leaves_sleeping_cards_alone() {
        let files = Fixture::new("gpu-amd");
        let device = card(&files, 0, "0000:03:00.0", "0x1002", "amdgpu");
        for (file, value) in [
            ("gpu_busy_percent", "42"),
            ("mem_info_vram_used", "1024"),
            ("mem_info_vram_total", "4096"),
            ("hwmon/hwmon1/temp1_input", "66000"),
            ("hwmon/hwmon1/power1_average", "87500000"),
            ("hwmon/hwmon1/freq1_input", "1800000000"),
        ] {
            files.write(&format!("{device}/{file}"), value);
        }
        let mut gpus = Gpus::discover(files.root());
        gpus.refresh((Some(10.), Some(1.)));
        let live = &gpus.cards[0].live;
        assert_eq!((live.usage, live.clock), (Some(42.), Some(1800.)));
        assert_eq!((live.temperature, live.watts), (Some(66.), Some(87.5)));
        assert_eq!(live.total_memory, Some(4096));
        assert!(!gpus.cards[0].estimated);
        files.write(&format!("{device}/power/runtime_status"), "suspended");
        gpus.refresh((None, None));
        assert!(gpus.cards[0].asleep);
        assert_eq!(gpus.cards[0].live, Live::default());
        assert_eq!(gpus.cards[0].usage.len(), 1);
    }

    #[test]
    fn integrated_intel_uses_idle_time_and_shared_die_sensors() {
        let files = Fixture::new("gpu-intel");
        card(&files, 0, "0000:00:02.0", "0x8086", "i915");
        files.write("class/drm/card0/gt/gt0/rc6_residency_ms", "1000");
        files.write("class/drm/card0/gt_act_freq_mhz", "300");
        let mut gpus = Gpus::discover(files.root());
        let gpu = &mut gpus.cards[0];
        let now = Instant::now();
        gpu.sample(now);
        assert_eq!(gpu.live.usage, None);
        files.write("class/drm/card0/gt/gt0/rc6_residency_ms", "1750");
        gpu.sample(now + Duration::from_secs(1));
        assert!((gpu.live.usage.unwrap() - 25.).abs() < 0.1);
        assert!(gpu.estimated);
        gpus.refresh((Some(55.), None));
        assert_eq!(gpus.cards[0].live.temperature, Some(55.));
        assert_eq!(gpus.cards[0].live.watts, None);
    }

    #[test]
    fn parses_nvidia_output_and_missing_fields() {
        let cards = parse_nvidia(
            "00000000:01:00.0, 12, 47, 18.42, 1500, 2100, 512, 8192\n0000000A:02:00.0, [N/A], 40, [N/A], 0, 0, 1, 2\ngarbage",
        );
        assert_eq!(cards.len(), 2);
        let first = &cards["0000:01:00.0"];
        assert_eq!((first.usage, first.watts), (Some(12.), Some(18.42)));
        assert_eq!(first.total_memory, Some(8192 * 1_048_576));
        assert_eq!(cards["000a:02:00.0"].watts, None);
    }

    #[test]
    fn finds_marketing_names_inside_their_vendor() {
        let ids = "# db\n1002  AMD\n\t46a8  Wrong\n8086  Intel Corporation\n\t46a8  Alder Lake-UP3 GT2 [Iris Xe Graphics]\n\t\t1043 0001  Board\n\t46b0  Plain\n9999  Other\n\t1111  Nope\n";
        let find = |vendor, device| find_pci_name(ids.as_bytes(), vendor, device);
        assert_eq!(find(0x8086, 0x46a8).as_deref(), Some("Iris Xe Graphics"));
        assert_eq!(find(0x8086, 0x46b0).as_deref(), Some("Plain"));
        assert_eq!(find(0x8086, 0x1111), None);
    }
}
