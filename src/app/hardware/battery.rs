//! Battery charge, power draw and health from `/sys/class/power_supply`.
use super::{children, read};
use std::{collections::HashMap, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Flow {
    Charging,
    Discharging,
    /// Connected without moving energy, either full or held at a charge limit.
    #[default]
    Idle,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battery {
    pub percent: f32,
    pub flow: Flow,
    pub watts: Option<f32>,
    /// Current capacity over the design capacity.
    pub health: Option<f32>,
    /// Watt-hours available at full charge.
    pub capacity: Option<f32>,
    pub cycles: Option<u32>,
    pub minutes: Option<u32>,
    pub model: String,
}

#[derive(Default)]
struct Pack {
    watts: Option<f32>,
    now: Option<f32>,
    full: Option<f32>,
    design: Option<f32>,
}

impl Battery {
    pub fn read(root: &Path) -> Option<Self> {
        let mut result = Self::default();
        let mut packs = Vec::new();
        let (mut percent, mut charging, mut discharging) = (0., false, false);
        for path in children(root) {
            // One uevent read returns every attribute, which matters with slow ACPI firmware.
            let Some(body) = read(path.join("uevent")) else {
                continue;
            };
            let values: HashMap<_, _> = body
                .lines()
                .filter_map(|line| line.strip_prefix("POWER_SUPPLY_")?.split_once('='))
                .collect();
            // Peripherals such as mice report a battery with a device scope.
            if values.get("TYPE") != Some(&"Battery")
                || values.get("SCOPE") == Some(&"Device")
                || values.get("PRESENT") == Some(&"0")
            {
                continue;
            }
            let value = |key: &str| values.get(key)?.trim().parse::<f32>().ok();
            let volts = value("VOLTAGE_NOW").map(|v| v / 1e6);
            let design_volts = value("VOLTAGE_MIN_DESIGN").map(|v| v / 1e6).or(volts);
            // Firmware reports either energy in µWh or charge in µAh.
            let energy = |suffix: &str| {
                value(&format!("ENERGY_{suffix}"))
                    .map(|v| v / 1e6)
                    .or_else(|| Some(value(&format!("CHARGE_{suffix}"))? / 1e6 * design_volts?))
                    .filter(|v| *v > 0.)
            };
            packs.push(Pack {
                watts: value("POWER_NOW")
                    .map(|v| v / 1e6)
                    .or_else(|| Some(value("CURRENT_NOW")? / 1e6 * volts?))
                    .map(f32::abs),
                now: energy("NOW"),
                full: energy("FULL"),
                design: energy("FULL_DESIGN"),
            });
            percent += value("CAPACITY").unwrap_or(0.);
            charging |= values.get("STATUS") == Some(&"Charging");
            discharging |= values.get("STATUS") == Some(&"Discharging");
            result.cycles = result
                .cycles
                .max(value("CYCLE_COUNT").map(|v| v as u32).filter(|v| *v > 0));
            if result.model.is_empty() {
                result.model = ["MANUFACTURER", "MODEL_NAME"]
                    .iter()
                    .filter_map(|key| values.get(key))
                    .map(|v| v.trim())
                    .filter(|v| !v.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        }
        if packs.is_empty() {
            return None;
        }
        let sum = |get: fn(&Pack) -> Option<f32>| packs.iter().map(get).sum::<Option<f32>>();
        let (now, full) = (sum(|p| p.now), sum(|p| p.full));
        result.capacity = full;
        result.percent = match (now, full) {
            // Several packs weigh by capacity. A single one keeps the firmware percentage.
            (Some(now), Some(full)) if packs.len() > 1 => now / full * 100.,
            _ => percent / packs.len() as f32,
        }
        .clamp(0., 100.);
        result.flow = match (charging, discharging) {
            (_, true) => Flow::Discharging,
            (true, _) => Flow::Charging,
            _ => Flow::Idle,
        };
        result.watts = packs
            .iter()
            .filter_map(|p| p.watts)
            .reduce(|a, b| a + b)
            .filter(|w| *w < 1000.);
        result.health = sum(|p| p.design)
            .and_then(|design| Some((full? / design).min(1.)))
            .filter(|v| *v > 0.);
        result.minutes = result
            .watts
            .filter(|w| *w > 0.3)
            .and_then(|watts| {
                let left = match result.flow {
                    Flow::Discharging => now?,
                    Flow::Charging => (full? - now?).max(0.),
                    Flow::Idle => return None,
                };
                Some((left / watts * 60.) as u32)
            })
            .filter(|m| *m < 100 * 60);
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hardware::Fixture;

    #[test]
    fn reads_power_health_and_time_from_energy_firmware() {
        let files = Fixture::new("battery-energy");
        files.write(
            "AC0/uevent",
            "POWER_SUPPLY_TYPE=Mains\nPOWER_SUPPLY_ONLINE=1",
        );
        files.write("mouse/uevent", "POWER_SUPPLY_TYPE=Battery\nPOWER_SUPPLY_SCOPE=Device\nPOWER_SUPPLY_STATUS=Discharging\nPOWER_SUPPLY_CAPACITY=5");
        files.write("BAT0/uevent", "POWER_SUPPLY_STATUS=Charging\nPOWER_SUPPLY_TYPE=Battery\nPOWER_SUPPLY_CYCLE_COUNT=1239\nPOWER_SUPPLY_POWER_NOW=5000000\nPOWER_SUPPLY_ENERGY_FULL_DESIGN=40000000\nPOWER_SUPPLY_ENERGY_FULL=30000000\nPOWER_SUPPLY_ENERGY_NOW=25000000\nPOWER_SUPPLY_CAPACITY=83\nPOWER_SUPPLY_MODEL_NAME=ASUS Battery\nPOWER_SUPPLY_MANUFACTURER= ");
        let battery = Battery::read(files.root()).unwrap();
        assert_eq!(battery.percent, 83.);
        assert_eq!(battery.flow, Flow::Charging);
        assert_eq!(battery.watts, Some(5.));
        assert_eq!(battery.health, Some(0.75));
        assert_eq!(battery.minutes, Some(60));
        assert_eq!(battery.cycles, Some(1239));
        assert_eq!(battery.model, "ASUS Battery");
    }

    #[test]
    fn derives_watts_from_current_and_adds_packs() {
        let files = Fixture::new("battery-charge");
        for (name, now) in [("BAT0", 1_000_000), ("BAT1", 3_000_000)] {
            files.write(&format!("{name}/uevent"), &format!("POWER_SUPPLY_STATUS=Discharging\nPOWER_SUPPLY_TYPE=Battery\nPOWER_SUPPLY_CURRENT_NOW=-1000000\nPOWER_SUPPLY_VOLTAGE_NOW=10000000\nPOWER_SUPPLY_CHARGE_FULL=4000000\nPOWER_SUPPLY_CHARGE_NOW={now}\nPOWER_SUPPLY_CAPACITY=50"));
        }
        let battery = Battery::read(files.root()).unwrap();
        assert_eq!(battery.watts, Some(20.));
        assert_eq!(battery.percent, 50.);
        assert_eq!(battery.minutes, Some(120));
        assert_eq!((battery.health, battery.cycles), (None, None));
    }

    #[test]
    fn desktops_have_no_battery() {
        assert_eq!(Battery::read(Fixture::new("battery-none").root()), None);
        assert_eq!(Battery::read(Path::new("/nonexistent")), None);
    }
}
