use serde::Deserialize;
use wmi::{COMLibrary, WMIConnection};

use super::Poll;
use crate::model::{DeviceKind, RawDevice, Reading};

/// Счётчик производительности thermal zone — в отличие от MSAcpi_ThermalZoneTemperature
/// читается без прав администратора.
#[derive(Deserialize)]
#[serde(rename = "Win32_PerfFormattedData_Counters_ThermalZoneInformation", rename_all = "PascalCase")]
struct Zone {
    name: String,
    /// Десятые доли кельвина.
    high_precision_temperature: Option<u32>,
    /// Кельвины.
    temperature: Option<u32>,
}

#[derive(Default)]
pub struct Acpi {
    conn: Option<WMIConnection>,
    failed: bool,
}

impl Acpi {
    pub fn poll(&mut self, com: COMLibrary, out: &mut Poll) {
        if self.failed {
            return;
        }
        if self.conn.is_none() {
            match WMIConnection::new(com) {
                Ok(c) => self.conn = Some(c),
                Err(_) => {
                    self.failed = true;
                    return;
                }
            }
        }
        let conn = self.conn.as_ref().unwrap();

        let Ok(zones) = conn.raw_query::<Zone>(
            "SELECT Name, HighPrecisionTemperature, Temperature \
             FROM Win32_PerfFormattedData_Counters_ThermalZoneInformation",
        ) else {
            return;
        };

        let readings: Vec<Reading> = zones
            .into_iter()
            .filter_map(|z| {
                let kelvin = match (z.high_precision_temperature, z.temperature) {
                    (Some(hp), _) if hp > 0 => hp as f32 / 10.0,
                    (_, Some(t)) if t > 0 => t as f32,
                    _ => return None,
                };
                let celsius = kelvin - 273.15;
                (celsius > 0.0 && celsius < 150.0).then(|| Reading {
                    name: zone_name(&z.name),
                    value: celsius,
                })
            })
            .collect();

        if !readings.is_empty() {
            out.devices.push(RawDevice {
                id: "acpi".into(),
                name: "ACPI Thermal Zones".into(),
                kind: DeviceKind::Motherboard,
                source: "ACPI",
                readings,
            });
            out.sources.push("ACPI");
        }
    }
}

/// `\_TZ.TZ01` -> `Зона TZ01`
fn zone_name(raw: &str) -> String {
    let short = raw.rsplit('.').next().unwrap_or(raw).trim_start_matches('\\');
    format!("Зона {short}")
}
