use std::collections::HashMap;

use serde::Deserialize;
use wmi::{COMLibrary, WMIConnection};

use super::Poll;
use crate::model::{DeviceKind, RawDevice, Reading};

const NAMESPACES: [(&str, &str); 2] = [
    ("root\\LibreHardwareMonitor", "LibreHardwareMonitor"),
    ("root\\OpenHardwareMonitor", "OpenHardwareMonitor"),
];
/// Если LHM не найден, пробуем переподключиться раз в столько опросов.
const RETRY_EVERY: u32 = 5;

#[derive(Deserialize)]
#[serde(rename = "Hardware", rename_all = "PascalCase")]
struct Hardware {
    identifier: String,
    name: String,
    hardware_type: String,
}

#[derive(Deserialize)]
#[serde(rename = "Sensor", rename_all = "PascalCase")]
struct SensorRow {
    name: String,
    parent: String,
    value: Option<f32>,
    index: Option<i32>,
}

#[derive(Default)]
pub struct Lhm {
    conn: Option<(WMIConnection, &'static str)>,
    skip: u32,
}

impl Lhm {
    /// Возвращает true, если LHM отдал хотя бы один датчик температуры.
    pub fn poll(&mut self, com: COMLibrary, out: &mut Poll) -> bool {
        if self.conn.is_none() {
            if self.skip > 0 {
                self.skip -= 1;
                return false;
            }
            self.conn = NAMESPACES.iter().find_map(|(ns, label)| {
                WMIConnection::with_namespace_path(ns, com).ok().map(|c| (c, *label))
            });
            if self.conn.is_none() {
                self.skip = RETRY_EVERY;
                return false;
            }
        }

        let (conn, label) = self.conn.as_ref().unwrap();
        match read(conn, label) {
            Some(devices) if !devices.is_empty() => {
                out.devices.extend(devices);
                out.sources.push(label);
                true
            }
            _ => {
                // Программа закрыта или ещё не отдала данные — переподключимся позже.
                self.conn = None;
                self.skip = RETRY_EVERY;
                false
            }
        }
    }
}

fn read(conn: &WMIConnection, source: &'static str) -> Option<Vec<RawDevice>> {
    let hardware: Vec<Hardware> = conn
        .raw_query("SELECT Identifier, Name, HardwareType FROM Hardware")
        .ok()?;
    let mut sensors: Vec<SensorRow> = conn
        .raw_query("SELECT Name, Parent, Value, Index FROM Sensor WHERE SensorType = 'Temperature'")
        .ok()?;
    sensors.sort_by_key(|s| s.index.unwrap_or(0));

    let mut by_parent: HashMap<&str, Vec<Reading>> = HashMap::new();
    for s in &sensors {
        let Some(value) = s.value.filter(|v| v.is_finite() && *v > 0.0) else { continue };
        by_parent
            .entry(s.parent.as_str())
            .or_default()
            .push(Reading { name: s.name.clone(), value });
    }

    Some(
        hardware
            .iter()
            .filter_map(|hw| {
                let readings = by_parent.remove(hw.identifier.as_str())?;
                Some(RawDevice {
                    id: format!("lhm:{}", hw.identifier),
                    name: hw.name.clone(),
                    kind: kind_of(&hw.hardware_type),
                    source,
                    readings,
                })
            })
            .collect(),
    )
}

fn kind_of(hardware_type: &str) -> DeviceKind {
    let t = hardware_type.to_ascii_lowercase();
    match t.as_str() {
        "cpu" => DeviceKind::Cpu,
        "motherboard" | "mainboard" | "superio" | "embeddedcontroller" => DeviceKind::Motherboard,
        "memory" | "ram" => DeviceKind::Memory,
        "storage" | "hdd" => DeviceKind::Storage,
        "battery" => DeviceKind::Battery,
        _ if t.starts_with("gpu") => DeviceKind::Gpu,
        _ => DeviceKind::Other,
    }
}
