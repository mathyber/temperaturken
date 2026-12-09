//! Источники температур (Windows):
//! 1. Процессор — собственный код поверх драйвера PawnIO (MSR / SMN), нужны права администратора.
//! 2. NVML — видеокарты NVIDIA.
//! 3. Драйвер диска (IOCTL_STORAGE_QUERY_PROPERTY) — диски, права администратора не нужны.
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
        self.storage.poll(&mut poll);

        match self.com {
            Some(com) => {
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
