//! Источники температур (Windows):
//! 1. LibreHardwareMonitor / OpenHardwareMonitor через WMI — самый полный (ядра CPU, SuperIO, диски, GPU).
//! 2. NVML — видеокарты NVIDIA.
//! 3. ACPI thermal zones — то, что отдаёт BIOS, доступно без прав администратора.
//! 4. Storage reliability counters — температура дисков (нужны права администратора).
//!
//! Если LHM запущен, берём всё из него, остальное только дублировало бы данные.

mod acpi;
mod lhm;
mod nvidia;
mod storage;

use wmi::COMLibrary;

use crate::model::RawDevice;

#[derive(Default)]
pub struct Poll {
    pub devices: Vec<RawDevice>,
    pub sources: Vec<&'static str>,
    pub notes: Vec<String>,
    pub lhm_active: bool,
    pub need_admin: bool,
}

pub struct Providers {
    com: Option<COMLibrary>,
    lhm: lhm::Lhm,
    nvidia: nvidia::Nvidia,
    acpi: acpi::Acpi,
    storage: storage::Storage,
}

impl Providers {
    pub fn new() -> Self {
        let com = COMLibrary::new().ok();
        Self {
            com,
            lhm: lhm::Lhm::default(),
            nvidia: nvidia::Nvidia::new(),
            acpi: acpi::Acpi::default(),
            storage: storage::Storage::default(),
        }
    }

    pub fn poll(&mut self) -> Poll {
        let mut poll = Poll::default();
        if std::env::var_os("TEMPERATURKEN_DEMO").is_some() {
            demo(&mut poll);
        }

        let Some(com) = self.com else {
            poll.notes.push("Не удалось инициализировать COM — WMI-датчики недоступны".into());
            self.nvidia.poll(&mut poll);
            return poll;
        };

        if self.lhm.poll(com, &mut poll) {
            poll.lhm_active = true;
            return poll;
        }

        self.nvidia.poll(&mut poll);
        self.acpi.poll(com, &mut poll);
        self.storage.poll(com, &mut poll);
        poll
    }
}

/// Фейковые устройства для проверки вёрстки: `TEMPERATURKEN_DEMO=1`.
fn demo(poll: &mut Poll) {
    use crate::model::{DeviceKind, Reading};
    use std::time::{SystemTime, UNIX_EPOCH};

    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f32();
    let wave = |base: f32, amp: f32, phase: f32| base + amp * (t * 0.3 + phase).sin();
    let dev = |id: &str, name: &str, kind, readings: Vec<(&str, f32)>| RawDevice {
        id: format!("demo:{id}"),
        name: name.into(),
        kind,
        source: "Demo",
        readings: readings.into_iter().map(|(n, v)| Reading { name: n.into(), value: v }).collect(),
    };

    poll.devices.extend([
        dev("cpu", "AMD Ryzen 7 7800X3D", DeviceKind::Cpu, vec![
            ("Tctl/Tdie", wave(71.0, 9.0, 0.0)),
            ("CCD1 (Tdie)", wave(66.0, 8.0, 0.5)),
            ("Package", wave(69.0, 7.0, 1.0)),
        ]),
        dev("gpu", "NVIDIA GeForce RTX 4070", DeviceKind::Gpu, vec![
            ("GPU Core", wave(58.0, 6.0, 2.0)),
            ("GPU Hot Spot", wave(70.0, 7.0, 2.2)),
            ("GPU Memory Junction", wave(76.0, 5.0, 2.4)),
        ]),
        dev("mb", "ASUS TUF GAMING B650-PLUS", DeviceKind::Motherboard, vec![
            ("Chipset", wave(48.0, 2.0, 3.0)),
            ("VRM", wave(55.0, 4.0, 3.3)),
        ]),
        dev("ram", "Kingston FURY 32GB", DeviceKind::Memory, vec![("DIMM #1", wave(41.0, 2.0, 4.0))]),
        dev("ssd", "Samsung SSD 990 PRO 2TB", DeviceKind::Storage, vec![
            ("Composite", wave(44.0, 3.0, 5.0)),
            ("Sensor 2", wave(52.0, 3.0, 5.5)),
        ]),
        dev("bat", "Laptop Battery", DeviceKind::Battery, vec![("Cell", wave(34.0, 1.0, 6.0))]),
        dev("other", "Unknown Sensor", DeviceKind::Other, vec![("Temp", wave(95.0, 3.0, 7.0))]),
    ]);
    poll.sources.push("Demo");
}
