use std::collections::HashMap;

use serde::Deserialize;
use wmi::{COMLibrary, WMIConnection};

use super::Poll;
use crate::model::{DeviceKind, RawDevice, Reading};

/// Диски опрашиваем реже: запрос заметно тяжелее остальных.
const POLL_EVERY: u32 = 5;

#[derive(Deserialize)]
#[serde(rename = "MSFT_PhysicalDisk", rename_all = "PascalCase")]
struct PhysicalDisk {
    device_id: String,
    friendly_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename = "MSFT_StorageReliabilityCounter", rename_all = "PascalCase")]
struct Reliability {
    device_id: Option<String>,
    temperature: Option<u8>,
}

#[derive(Default)]
pub struct Storage {
    conn: Option<WMIConnection>,
    failed: bool,
    tick: u32,
    cached: Vec<RawDevice>,
    denied: bool,
}

impl Storage {
    pub fn poll(&mut self, com: COMLibrary, out: &mut Poll) {
        if self.failed {
            return;
        }
        if self.tick == 0 {
            self.refresh(com);
        }
        self.tick = (self.tick + 1) % POLL_EVERY;

        if self.denied {
            out.need_admin = true;
            out.notes.push("Температура дисков доступна только с правами администратора".into());
        }
        if !self.cached.is_empty() {
            out.devices.extend(self.cached.iter().cloned());
            out.sources.push("Storage");
        }
    }

    fn refresh(&mut self, com: COMLibrary) {
        if self.conn.is_none() {
            match WMIConnection::with_namespace_path("root\\Microsoft\\Windows\\Storage", com) {
                Ok(c) => self.conn = Some(c),
                Err(_) => {
                    self.failed = true;
                    return;
                }
            }
        }
        let conn = self.conn.as_ref().unwrap();

        let Ok(disks) =
            conn.raw_query::<PhysicalDisk>("SELECT DeviceId, FriendlyName FROM MSFT_PhysicalDisk")
        else {
            return;
        };

        let counters = match conn.raw_query::<Reliability>(
            "SELECT DeviceId, Temperature FROM MSFT_StorageReliabilityCounter",
        ) {
            Ok(c) => {
                self.denied = false;
                c
            }
            Err(_) => {
                // Без админа WMI отвечает "Access denied".
                self.denied = true;
                self.cached.clear();
                return;
            }
        };

        let temps: HashMap<String, u8> = counters
            .into_iter()
            .filter_map(|c| Some((c.device_id?, c.temperature.filter(|t| *t > 0)?)))
            .collect();

        self.cached = disks
            .into_iter()
            .filter_map(|d| {
                let t = *temps.get(&d.device_id)?;
                Some(RawDevice {
                    id: format!("disk:{}", d.device_id),
                    name: d.friendly_name.unwrap_or_else(|| format!("Диск {}", d.device_id)),
                    kind: DeviceKind::Storage,
                    source: "Storage",
                    readings: vec![Reading { name: "Температура".into(), value: t as f32 }],
                })
            })
            .collect();
    }
}
