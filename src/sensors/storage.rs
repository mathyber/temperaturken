//! Температура дисков напрямую у драйвера: `IOCTL_STORAGE_QUERY_PROPERTY` →
//! `StorageDeviceTemperatureProperty`. Хэндл диска открывается без прав доступа (только для запросов),
//! поэтому права администратора не нужны. Работает для NVMe и большинства SATA через стандартные драйверы.
//!
//! WMI (`MSFT_StorageReliabilityCounter`) не используется: прямой запрос к нему возвращает пустой список,
//! данные отдаются только через ассоциации с дисками и только администратору.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::DeviceIoControl;

use super::{wide, Poll};
use crate::model::{DeviceKind, RawDevice, Reading};

const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const STORAGE_DEVICE_PROPERTY: u32 = 0;
const STORAGE_DEVICE_TEMPERATURE_PROPERTY: u32 = 52;

/// Сколько `\\.\PhysicalDriveN` перебирать (номера могут идти с пропусками).
const MAX_DRIVES: u32 = 16;
/// Список дисков (имена) обновляем редко, температуры — каждый опрос.
const RESCAN_EVERY: u32 = 30;

struct Disk {
    number: u32,
    name: String,
}

#[derive(Default)]
pub struct Storage {
    disks: Vec<Disk>,
    tick: u32,
}

impl Storage {
    pub fn poll(&mut self, out: &mut Poll) {
        if self.tick == 0 {
            self.rescan();
        }
        self.tick = (self.tick + 1) % RESCAN_EVERY;

        let before = out.devices.len();
        for disk in &self.disks {
            let Some(handle) = open(disk.number) else { continue };
            let temps = temperatures(handle.0);
            drop(handle);
            if temps.is_empty() {
                continue;
            }
            let readings = if temps.len() == 1 {
                vec![Reading { name: "Температура".into(), value: temps[0] }]
            } else {
                // У NVMe первый датчик — сводная температура контроллера (Composite).
                temps
                    .iter()
                    .enumerate()
                    .map(|(i, &t)| Reading {
                        name: if i == 0 { "Общая".into() } else { format!("Датчик {i}") },
                        value: t,
                    })
                    .collect()
            };
            out.devices.push(RawDevice {
                id: format!("disk:{}", disk.number),
                name: disk.name.clone(),
                kind: DeviceKind::Storage,
                source: "Storage",
                readings,
            });
        }
        if out.devices.len() > before {
            out.sources.push("Storage");
        }
    }

    fn rescan(&mut self) {
        self.disks = (0..MAX_DRIVES)
            .filter_map(|number| {
                let handle = open(number)?;
                let name = product_name(handle.0).unwrap_or_else(|| format!("Диск {number}"));
                Some(Disk { number, name })
            })
            .collect();
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Хэндл диска без прав чтения/записи: для запросов свойств их не нужно.
fn open(number: u32) -> Option<Handle> {
    let path = wide(&format!(r"\\.\PhysicalDrive{number}"));
    let h = unsafe {
        CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut())
    };
    (h != INVALID_HANDLE_VALUE).then_some(Handle(h))
}

/// `STORAGE_PROPERTY_QUERY` с типом `PropertyStandardQuery`; ответ — сырые байты дескриптора.
fn query(handle: HANDLE, property: u32) -> Option<Vec<u8>> {
    let mut input = [0u8; 12];
    input[..4].copy_from_slice(&property.to_le_bytes());
    let mut out = vec![0u8; 1024];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            input.as_ptr() as *const c_void,
            input.len() as u32,
            out.as_mut_ptr() as *mut c_void,
            out.len() as u32,
            &mut returned,
            null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    out.truncate(returned as usize);
    Some(out)
}

fn temperatures(handle: HANDLE) -> Vec<f32> {
    query(handle, STORAGE_DEVICE_TEMPERATURE_PROPERTY).map(|b| parse_temperatures(&b)).unwrap_or_default()
}

/// `STORAGE_TEMPERATURE_DATA_DESCRIPTOR`: заголовок 24 байта, `InfoCount` по смещению 12,
/// далее `STORAGE_TEMPERATURE_INFO` по 16 байт, температура (°C, i16) по смещению 2.
fn parse_temperatures(b: &[u8]) -> Vec<f32> {
    let u16_at = |o: usize| b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let Some(count) = u16_at(12) else { return Vec::new() };
    (0..count as usize)
        .filter_map(|i| u16_at(24 + i * 16 + 2).map(|v| v as i16))
        // Неподдерживаемые датчики отдают 0 или мусор.
        .filter(|&t| t > 0 && t < 150)
        .map(f32::from)
        .collect()
}

/// Имя модели из `STORAGE_DEVICE_DESCRIPTOR` (смещения строк: VendorId — 12, ProductId — 16).
fn product_name(handle: HANDLE) -> Option<String> {
    let b = query(handle, STORAGE_DEVICE_PROPERTY)?;
    let text_at = |field: usize| -> Option<String> {
        let off = u32::from_le_bytes(b.get(field..field + 4)?.try_into().ok()?) as usize;
        if off == 0 || off >= b.len() {
            return None;
        }
        let end = b[off..].iter().position(|&c| c == 0).map_or(b.len(), |p| off + p);
        let s = String::from_utf8_lossy(&b[off..end]).trim().to_string();
        (!s.is_empty()).then_some(s)
    };
    let product = text_at(16)?;
    // Общие «производители» вроде NVMe/ATA ничего не говорят — показываем только модель.
    match text_at(12) {
        Some(v) if !matches!(v.to_ascii_uppercase().as_str(), "NVME" | "ATA") && !product.starts_with(&v) => {
            Some(format!("{v} {product}"))
        }
        _ => Some(product),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_temperature_descriptor() {
        // Ответ Samsung 970 EVO Plus: 3 датчика — 59, 59, 73 °C.
        let mut b = vec![0u8; 24 + 3 * 16];
        b[12] = 3;
        for (i, t) in [59i16, 59, 73].iter().enumerate() {
            b[24 + i * 16 + 2..24 + i * 16 + 4].copy_from_slice(&t.to_le_bytes());
        }
        assert_eq!(parse_temperatures(&b), vec![59.0, 59.0, 73.0]);
    }

    #[test]
    fn skips_unsupported_sensors() {
        let mut b = vec![0u8; 24 + 2 * 16];
        b[12] = 2;
        b[24 + 2..24 + 4].copy_from_slice(&41i16.to_le_bytes());
        // второй датчик — 0: не поддерживается
        assert_eq!(parse_temperatures(&b), vec![41.0]);
    }
}
