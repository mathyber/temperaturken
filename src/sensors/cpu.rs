//! Температуры процессора через PawnIO.
//!
//! Intel: IA32_THERM_STATUS (0x19C) на каждом ядре, IA32_PACKAGE_THERM_STATUS (0x1B1),
//!        TjMax из IA32_TEMPERATURE_TARGET (0x1A2). MSR читается на том ядре, где сейчас
//!        выполняется поток, поэтому поток временно привязывается к нужному ядру.
//! AMD Zen (семейства 17h–1Ah): SMN-регистры термоконтроллера — Tctl и температуры CCD.
//!
//! Логика и константы — по LibreHardwareMonitor (Hardware/Cpu/IntelCpu.cs, Amd17Cpu.cs).

use std::mem::zeroed;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore, GROUP_AFFINITY,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentThread, ReleaseMutex, SetThreadGroupAffinity, WaitForSingleObject,
};

use super::pawnio::{self, Module, ERROR_ACCESS_DENIED};
use super::{wide, Poll};
use crate::model::{DeviceKind, RawDevice, Reading};

static INTEL_MSR: &[u8] = include_bytes!("../../assets/pawnio/IntelMSR.bin");
static AMD_FAMILY_17: &[u8] = include_bytes!("../../assets/pawnio/AMDFamily17.bin");

/// Пока драйвер недоступен, пробуем снова раз в столько опросов (≈10 с):
/// пользователь может поставить PawnIO, не закрывая программу.
const RETRY_EVERY: u32 = 10;

pub enum Status {
    Active,
    /// PawnIO не установлен.
    DriverMissing,
    /// Драйвер есть, но процесс без прав администратора.
    NeedAdmin,
    Unsupported(String),
    Failed(String),
}

pub struct Cpu {
    info: CpuInfo,
    backend: Option<Backend>,
    status: Status,
    retry_in: u32,
}

enum Backend {
    Intel(Intel),
    Amd(Amd),
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            info: CpuInfo::detect(),
            backend: None,
            status: Status::Failed("ещё не инициализирован".into()),
            retry_in: 0,
        }
    }

    /// Сбросить ожидание и попробовать открыть драйвер на ближайшем опросе.
    pub fn retry_now(&mut self) {
        if self.backend.is_none() && !matches!(self.status, Status::Unsupported(_)) {
            self.retry_in = 0;
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn poll(&mut self, out: &mut Poll) {
        if self.backend.is_none() {
            if self.retry_in > 0 {
                self.retry_in -= 1;
                return;
            }
            match self.init() {
                Ok(backend) => {
                    self.backend = Some(backend);
                    self.status = Status::Active;
                }
                Err(status) => {
                    let permanent = matches!(status, Status::Unsupported(_));
                    self.status = status;
                    self.retry_in = if permanent { u32::MAX } else { RETRY_EVERY };
                    return;
                }
            }
        }

        let readings = match self.backend.as_mut().unwrap() {
            Backend::Intel(intel) => intel.read(),
            Backend::Amd(amd) => amd.read(),
        };
        if readings.is_empty() {
            return;
        }
        out.devices.push(RawDevice {
            id: "cpu".into(),
            name: self.info.brand.clone(),
            kind: DeviceKind::Cpu,
            source: "PawnIO",
            readings,
        });
        out.sources.push("PawnIO");
    }

    fn init(&self) -> Result<Backend, Status> {
        let info = &self.info;
        let (blob, is_intel) = match info.vendor.as_str() {
            "GenuineIntel" => (INTEL_MSR, true),
            "AuthenticAMD" | "HygonGenuine" if (0x17..=0x1A).contains(&info.family) => (AMD_FAMILY_17, false),
            "AuthenticAMD" | "HygonGenuine" => {
                return Err(Status::Unsupported(format!(
                    "AMD family {:#x} пока не поддерживается",
                    info.family
                )))
            }
            other => return Err(Status::Unsupported(format!("процессор {other} не поддерживается"))),
        };

        let module = Module::load(blob).map_err(|code| {
            if pawnio::installed_version().is_none() {
                Status::DriverMissing
            } else if code == ERROR_ACCESS_DENIED {
                Status::NeedAdmin
            } else {
                Status::Failed(format!("PawnIO: ошибка Win32 {code}"))
            }
        })?;

        Ok(if is_intel {
            Backend::Intel(Intel::new(module, info.package_thermal))
        } else {
            Backend::Amd(Amd::new(module, info))
        })
    }
}

// ───────────────────────────── CPUID ─────────────────────────────

struct CpuInfo {
    vendor: String,
    brand: String,
    family: u32,
    model: u32,
    /// CPUID.06H:EAX[6] — есть датчик температуры корпуса (package).
    package_thermal: bool,
}

impl CpuInfo {
    #[cfg(target_arch = "x86_64")]
    fn detect() -> Self {
        use std::arch::x86_64::__cpuid;

        let leaf0 = __cpuid(0);
        let mut vendor = Vec::with_capacity(12);
        for reg in [leaf0.ebx, leaf0.edx, leaf0.ecx] {
            vendor.extend_from_slice(&reg.to_le_bytes());
        }
        let vendor = String::from_utf8_lossy(&vendor).into_owned();

        let eax = __cpuid(1).eax;
        let base_family = (eax >> 8) & 0xF;
        let base_model = (eax >> 4) & 0xF;
        let family = if base_family == 0xF { base_family + ((eax >> 20) & 0xFF) } else { base_family };
        let model = if base_family == 0x6 || base_family == 0xF {
            (((eax >> 16) & 0xF) << 4) | base_model
        } else {
            base_model
        };

        let package_thermal = leaf0.eax >= 6 && __cpuid(6).eax & (1 << 6) != 0;

        let mut brand = Vec::with_capacity(48);
        if __cpuid(0x8000_0000).eax >= 0x8000_0004 {
            for leaf in 0x8000_0002..=0x8000_0004u32 {
                let r = __cpuid(leaf);
                for reg in [r.eax, r.ebx, r.ecx, r.edx] {
                    brand.extend_from_slice(&reg.to_le_bytes());
                }
            }
        }
        let brand = String::from_utf8_lossy(&brand)
            .trim_matches(|c: char| c == '\0' || c.is_whitespace())
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let brand = if brand.is_empty() { "Процессор".to_string() } else { brand };

        Self { vendor, brand, family, model, package_thermal }
    }

    #[cfg(not(target_arch = "x86_64"))]
    fn detect() -> Self {
        Self { vendor: String::new(), brand: "Процессор".into(), family: 0, model: 0, package_thermal: false }
    }
}

// ─────────────────────── Физические ядра и привязка ───────────────────────

struct CoreSlot {
    /// Привязка к одному логическому процессору этого ядра.
    affinity: GROUP_AFFINITY,
    efficiency_class: u8,
}

/// Физические ядра (по одному логическому процессору на ядро).
fn physical_cores() -> Vec<CoreSlot> {
    let mut len = 0u32;
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, null_mut(), &mut len) };
    if len == 0 {
        return Vec::new();
    }
    // u64 — для выравнивания структур внутри буфера.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buf.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
            &mut len,
        )
    };
    if ok == 0 {
        return Vec::new();
    }

    let base = buf.as_ptr() as *const u8;
    let mut offset = 0usize;
    let mut cores = Vec::new();
    while offset < len as usize {
        let rec = unsafe { &*(base.add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX) };
        if rec.Relationship == RelationProcessorCore {
            let proc = unsafe { &rec.Anonymous.Processor };
            let mask = proc.GroupMask[0];
            if mask.Mask != 0 {
                let mut affinity: GROUP_AFFINITY = unsafe { zeroed() };
                affinity.Mask = 1usize << mask.Mask.trailing_zeros();
                affinity.Group = mask.Group;
                cores.push(CoreSlot { affinity, efficiency_class: proc.EfficiencyClass });
            }
        }
        if rec.Size == 0 {
            break;
        }
        offset += rec.Size as usize;
    }
    cores
}

/// Выполнить `f` на конкретном логическом процессоре.
fn on_core<T>(affinity: &GROUP_AFFINITY, f: impl FnOnce() -> T) -> T {
    let thread = unsafe { GetCurrentThread() };
    let mut previous: GROUP_AFFINITY = unsafe { zeroed() };
    let pinned = unsafe { SetThreadGroupAffinity(thread, affinity, &mut previous) } != 0;
    let result = f();
    if pinned {
        unsafe { SetThreadGroupAffinity(thread, &previous, null_mut()) };
    }
    result
}

// ───────────────────────────── Intel ─────────────────────────────

const IA32_THERM_STATUS: u64 = 0x19C;
const IA32_TEMPERATURE_TARGET: u64 = 0x1A2;
const IA32_PACKAGE_THERM_STATUS: u64 = 0x1B1;

struct IntelCore {
    label: String,
    affinity: GROUP_AFFINITY,
    tj_max: f32,
}

struct Intel {
    msr: Module,
    cores: Vec<IntelCore>,
    package: Option<(GROUP_AFFINITY, f32)>,
}

impl Intel {
    fn new(msr: Module, package_thermal: bool) -> Self {
        let slots = physical_cores();
        let hybrid = slots.iter().any(|s| s.efficiency_class != slots[0].efficiency_class);
        let top_class = slots.iter().map(|s| s.efficiency_class).max().unwrap_or(0);

        let cores: Vec<IntelCore> = slots
            .iter()
            .enumerate()
            .map(|(i, slot)| {
                let tj_max = on_core(&slot.affinity, || read_tj_max(&msr));
                let kind = match (hybrid, slot.efficiency_class == top_class) {
                    (false, _) => "",
                    (true, true) => " (P)",
                    (true, false) => " (E)",
                };
                IntelCore { label: format!("Ядро #{}{kind}", i + 1), affinity: slot.affinity, tj_max }
            })
            .collect();

        let package = cores
            .first()
            .filter(|_| package_thermal)
            .map(|c| (c.affinity, c.tj_max));

        Self { msr, cores, package }
    }

    fn read(&mut self) -> Vec<Reading> {
        let mut readings = Vec::with_capacity(self.cores.len() + 1);

        if let Some((affinity, tj_max)) = self.package {
            let value = on_core(&affinity, || self.msr.call1("ioctl_read_msr", IA32_PACKAGE_THERM_STATUS));
            if let Some(t) = value.and_then(|v| decode_therm_status(v, tj_max)) {
                readings.push(Reading { name: "Корпус (Package)".into(), value: t });
            }
        }

        for core in &self.cores {
            let value = on_core(&core.affinity, || self.msr.call1("ioctl_read_msr", IA32_THERM_STATUS));
            if let Some(t) = value.and_then(|v| decode_therm_status(v, core.tj_max)) {
                readings.push(Reading { name: core.label.clone(), value: t });
            }
        }
        readings
    }
}

fn read_tj_max(msr: &Module) -> f32 {
    msr.call1("ioctl_read_msr", IA32_TEMPERATURE_TARGET)
        .map(|v| ((v >> 16) & 0xFF) as f32)
        .filter(|t| *t >= 50.0 && *t <= 130.0)
        .unwrap_or(100.0)
}

/// Бит 31 — показание валидно, биты 22:16 — сколько градусов осталось до TjMax.
fn decode_therm_status(value: u64, tj_max: f32) -> Option<f32> {
    let eax = value as u32;
    if eax & 0x8000_0000 == 0 {
        return None;
    }
    let delta = ((eax >> 16) & 0x7F) as f32;
    Some(tj_max - delta)
}

// ───────────────────────────── AMD Zen ─────────────────────────────

const THM_TCON_CUR_TMP: u64 = 0x0005_9800;
const CUR_TEMP_RANGE_SEL: u32 = 0x8_0000;
const CUR_TEMP_TJ_SEL: u32 = 0x3_0000;

struct CcdLayout {
    base: u64,
    count: u32,
    /// У Zen 5 EPYC (Turin) отдельный бит валидности 0x800.
    valid_bit: bool,
}

struct Amd {
    smn: Module,
    tdie_offset: f32,
    ccd: Option<CcdLayout>,
    pci_mutex: HANDLE,
}

impl Amd {
    fn new(smn: Module, info: &CpuInfo) -> Self {
        // Общий мьютекс доступа к PCI, которым пользуются и другие мониторилки.
        let name = wide(r"Global\Access_PCI");
        let pci_mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };

        Self { smn, tdie_offset: tdie_offset(&info.brand), ccd: ccd_layout(info.family, info.model), pci_mutex }
    }

    fn read_smn(&self, address: u64) -> Option<u32> {
        let locked = if self.pci_mutex.is_null() {
            false
        } else {
            let r = unsafe { WaitForSingleObject(self.pci_mutex, 10) };
            if r != WAIT_OBJECT_0 && r != WAIT_ABANDONED {
                return None;
            }
            true
        };
        let value = self.smn.call1("ioctl_read_smn", address).map(|v| v as u32);
        if locked {
            unsafe { ReleaseMutex(self.pci_mutex) };
        }
        value
    }

    fn read(&mut self) -> Vec<Reading> {
        let mut readings = Vec::new();

        if let Some(raw) = self.read_smn(THM_TCON_CUR_TMP) {
            let offset_range = raw & CUR_TEMP_RANGE_SEL != 0 || raw & CUR_TEMP_TJ_SEL == CUR_TEMP_TJ_SEL;
            let mut tctl = ((raw >> 21) * 125) as f32 * 0.001;
            if offset_range {
                tctl -= 49.0;
            }
            readings.push(Reading { name: "Tctl".into(), value: tctl });
            if self.tdie_offset < 0.0 {
                readings.push(Reading { name: "Tdie".into(), value: tctl + self.tdie_offset });
            }
        }

        if let Some(layout) = &self.ccd {
            for i in 0..layout.count {
                let Some(raw) = self.read_smn(layout.base + i as u64 * 4) else { continue };
                let present = if layout.valid_bit { raw & 0x800 != 0 } else { raw & 0xFFF > 0 };
                if !present {
                    continue;
                }
                let t = ((raw & 0xFFF) as i64 * 125 - 305_000) as f32 * 0.001;
                if t > 0.0 && t < 125.0 {
                    readings.push(Reading { name: format!("CCD #{}", i + 1), value: t });
                }
            }
        }
        readings
    }
}

impl Drop for Amd {
    fn drop(&mut self) {
        if !self.pci_mutex.is_null() {
            unsafe { CloseHandle(self.pci_mutex) };
        }
    }
}

/// Tctl у части процессоров завышен относительно реальной Tdie (таблица из k10temp/LHM).
fn tdie_offset(brand: &str) -> f32 {
    if ["1600X", "1700X", "1800X"].iter().any(|m| brand.contains(m)) {
        -20.0
    } else if brand.contains("Threadripper 19") || brand.contains("Threadripper 29") {
        -27.0
    } else if brand.contains("2700X") {
        -10.0
    } else {
        0.0
    }
}

fn ccd_layout(family: u32, model: u32) -> Option<CcdLayout> {
    let zen23 = CcdLayout { base: 0x0005_9954, count: 8, valid_bit: false };
    let zen45 = CcdLayout { base: 0x0005_9B08, count: 8, valid_bit: false };
    match (family, model) {
        (0x17, 0x31 | 0x71) | (0x19, 0x01 | 0x21) => Some(zen23),
        (0x19, 0x61) | (0x1A, 0x44) => Some(zen45),
        (0x1A, m) if m <= 0x2F => Some(CcdLayout { base: 0x0005_99F0, count: 16, valid_bit: true }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intel_therm_status_decodes_distance_to_tjmax() {
        // valid + 35 градусов до TjMax 100 -> 65
        let raw = 0x8000_0000u64 | (35 << 16);
        assert_eq!(decode_therm_status(raw, 100.0), Some(65.0));
        assert_eq!(decode_therm_status(35 << 16, 100.0), None);
    }

    #[test]
    fn amd_offsets() {
        assert_eq!(tdie_offset("AMD Ryzen 7 1700X Eight-Core Processor"), -20.0);
        assert_eq!(tdie_offset("AMD Ryzen 7 7800X3D 8-Core Processor"), 0.0);
        assert!(ccd_layout(0x19, 0x61).is_some());
        assert!(ccd_layout(0x19, 0x50).is_none());
    }
}
