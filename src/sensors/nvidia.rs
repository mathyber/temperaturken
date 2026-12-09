use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
use nvml_wrapper::Nvml;

use super::Poll;
use crate::model::{DeviceKind, RawDevice, Reading};

/// NVML грузится динамически из драйвера NVIDIA; без него провайдер просто молчит.
pub struct Nvidia {
    nvml: Option<Nvml>,
}

impl Nvidia {
    pub fn new() -> Self {
        Self { nvml: Nvml::init().ok() }
    }

    pub fn poll(&mut self, out: &mut Poll) {
        let Some(nvml) = &self.nvml else { return };
        let Ok(count) = nvml.device_count() else { return };

        let mut found = false;
        for i in 0..count {
            let Ok(dev) = nvml.device_by_index(i) else { continue };
            let Ok(temp) = dev.temperature(TemperatureSensor::Gpu) else { continue };
            let name = dev.name().unwrap_or_else(|_| format!("NVIDIA GPU #{i}"));
            out.devices.push(RawDevice {
                id: format!("nvml:{i}"),
                name,
                kind: DeviceKind::Gpu,
                source: "NVML",
                readings: vec![Reading { name: "Ядро GPU".into(), value: temp as f32 }],
            });
            found = true;
        }
        if found {
            out.sources.push("NVML");
        }
    }
}
