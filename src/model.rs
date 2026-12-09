/// Тип железки — от него зависит иконка и порядок плиток.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum DeviceKind {
    Cpu,
    Gpu,
    Motherboard,
    Memory,
    Storage,
    Battery,
    Other,
}

impl DeviceKind {
    pub fn label(self) -> &'static str {
        match self {
            DeviceKind::Cpu => "Процессор",
            DeviceKind::Gpu => "Видеокарта",
            DeviceKind::Motherboard => "Материнская плата",
            DeviceKind::Memory => "Память",
            DeviceKind::Storage => "Накопитель",
            DeviceKind::Battery => "Батарея",
            DeviceKind::Other => "Прочее",
        }
    }
}

/// Одно показание, как его отдал провайдер.
#[derive(Clone, Debug)]
pub struct Reading {
    pub name: String,
    pub value: f32,
}

/// Устройство, как его отдал провайдер (без статистики).
#[derive(Clone, Debug)]
pub struct RawDevice {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub source: &'static str,
    pub readings: Vec<Reading>,
}

/// Датчик с накопленными мин/макс за время работы программы.
#[derive(Clone, Debug)]
pub struct Sensor {
    pub name: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
}

#[derive(Clone, Debug)]
pub struct Device {
    /// Стабильный идентификатор от провайдера (например, `cpu`, `nvml:0`).
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub source: &'static str,
    pub sensors: Vec<Sensor>,
    /// История самой горячей точки устройства (для мини-графика).
    pub history: Vec<f32>,
}

impl Device {
    pub fn hottest(&self) -> Option<f32> {
        self.sensors.iter().map(|s| s.value).reduce(f32::max)
    }
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub ready: bool,
    pub devices: Vec<Device>,
    pub sources: Vec<&'static str>,
    pub notes: Vec<String>,
    pub elevated: bool,
    pub pawnio_missing: bool,
}
