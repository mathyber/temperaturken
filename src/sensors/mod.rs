//! Источники температур (Windows):
//! 1. Процессор — собственный код поверх драйвера PawnIO (MSR / SMN), нужны права администратора.
//! 2. NVML — видеокарты NVIDIA.
//! 3. Storage reliability counters — диски (нужны права администратора).
//! 4. ACPI thermal zones — запасной вариант, если температуры CPU недоступны.

mod acpi;
mod cpu;
mod nvidia;
mod pawnio;
mod storage;

use std::sync::atomic::{AtomicBool, Ordering};

use wmi::COMLibrary;

use crate::model::{DeviceKind, RawDevice};

#[derive(Default)]
pub struct Poll {
    pub devices: Vec<RawDevice>,
    pub sources: Vec<&'static str>,
    pub notes: Vec<String>,
    pub pawnio_missing: bool,
}

pub struct Providers {
    com: Option<COMLibrary>,
    cpu: cpu::Cpu,
    nvidia: nvidia::Nvidia,
    acpi: acpi::Acpi,
    storage: storage::Storage,
}

impl Providers {
    pub fn new() -> Self {
        Self {
            com: COMLibrary::new().ok(),
            cpu: cpu::Cpu::new(),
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

        if RESCAN.swap(false, Ordering::Relaxed) {
            self.cpu.retry_now();
        }
        self.cpu.poll(&mut poll);
        match self.cpu.status() {
            cpu::Status::Active | cpu::Status::NeedAdmin => {}
            cpu::Status::DriverMissing => poll.pawnio_missing = true,
            cpu::Status::Unsupported(why) => poll.notes.push(format!("Температура CPU: {why}")),
            cpu::Status::Failed(why) => poll.notes.push(format!("Температура CPU недоступна: {why}")),
        }

        self.nvidia.poll(&mut poll);

        match self.com {
            Some(com) => {
                self.storage.poll(com, &mut poll);
                // ACPI-зона — грубая замена датчику CPU, показываем её, только если его нет.
                if !poll.devices.iter().any(|d| d.kind == DeviceKind::Cpu) {
                    self.acpi.poll(com, &mut poll);
                }
            }
            None => poll.notes.push("Не удалось инициализировать COM — WMI-датчики недоступны".into()),
        }
        poll
    }
}

static RESCAN: AtomicBool = AtomicBool::new(false);

/// Попросить провайдеров заново поискать драйверы на следующем опросе (например, после установки PawnIO).
pub fn request_rescan() {
    RESCAN.store(true, Ordering::Relaxed);
}

/// UTF-16 строка с завершающим нулём для Win32 API.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Фейковые устройства для проверки вёрстки: `TEMPERATURKEN_DEMO=1`.
fn demo(poll: &mut Poll) {
    use crate::model::Reading;
    use std::time::{SystemTime, UNIX_EPOCH};

    // Остаток от деления — иначе f32 на величинах ~1.8e9 теряет точность и "волна" стоит на месте.
    let t = (SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64() % 10_000.0) as f32;
    // TEMPERATURKEN_DEMO=2 — "после чистки": всё на 6° холоднее (для проверки сравнения замеров).
    let shift = if std::env::var("TEMPERATURKEN_DEMO").as_deref() == Ok("2") { -6.0 } else { 0.0 };
    let wave = |base: f32, amp: f32, phase: f32| base + shift + amp * (t * 0.3 + phase).sin();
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
