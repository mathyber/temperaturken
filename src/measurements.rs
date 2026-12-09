//! Замеры: сохранённые средние/мин/макс по каждому датчику за последние 2 минуты
//! и сравнение двух замеров (или замера с текущими показаниями).
//!
//! Хранятся в `%APPDATA%\Temperaturken\measurements.json`.

use std::path::PathBuf;

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};

use crate::model::{DeviceKind, Snapshot};

#[derive(Clone, Serialize, Deserialize)]
pub struct Measurement {
    /// Уникальный id (миллисекунды Unix-времени создания).
    pub id: i64,
    pub name: String,
    /// Unix-время, секунды.
    pub taken_at: i64,
    /// За сколько секунд усреднены значения.
    pub window_secs: u32,
    pub devices: Vec<MeasuredDevice>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MeasuredDevice {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub sensors: Vec<MeasuredSensor>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MeasuredSensor {
    pub name: String,
    pub avg: f32,
    pub min: f32,
    pub max: f32,
}

impl Measurement {
    /// Замер из текущего снимка: статистика каждого датчика за последнее окно.
    pub fn from_snapshot(snap: &Snapshot, name: String) -> Self {
        let now = Local::now();
        let devices = snap
            .devices
            .iter()
            .map(|d| MeasuredDevice {
                id: d.id.clone(),
                name: d.name.clone(),
                kind: d.kind,
                sensors: d
                    .sensors
                    .iter()
                    .map(|s| MeasuredSensor { name: s.name.clone(), avg: s.recent.avg, min: s.recent.min, max: s.recent.max })
                    .collect(),
            })
            .collect();
        let window_secs = snap
            .devices
            .iter()
            .flat_map(|d| d.sensors.iter().map(|s| s.recent.samples))
            .max()
            .unwrap_or(0) as u32;

        Self { id: now.timestamp_millis(), name, taken_at: now.timestamp(), window_secs, devices }
    }

    pub fn default_name() -> String {
        Local::now().format("Замер %d.%m %H:%M").to_string()
    }

    pub fn taken_at_text(&self) -> String {
        Local
            .timestamp_opt(self.taken_at, 0)
            .single()
            .map(|t| t.format("%d.%m.%Y %H:%M").to_string())
            .unwrap_or_default()
    }

    pub fn window_text(&self) -> String {
        window_text(self.window_secs)
    }
}

pub fn window_text(secs: u32) -> String {
    if secs >= 60 {
        let (m, s) = (secs / 60, secs % 60);
        if s == 0 { format!("{m} мин") } else { format!("{m} мин {s} с") }
    } else {
        format!("{secs} с")
    }
}

// ───────────────────────────── Хранилище ─────────────────────────────

pub struct Store {
    pub items: Vec<Measurement>,
    /// Последняя ошибка чтения/записи — показывается в интерфейсе.
    pub error: Option<String>,
}

impl Store {
    pub fn load() -> Self {
        let Some(path) = file_path() else {
            return Self { items: Vec::new(), error: Some("не найдена папка %APPDATA%".into()) };
        };
        match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(items) => Self { items, error: None },
                Err(e) => Self { items: Vec::new(), error: Some(format!("файл замеров повреждён: {e}")) },
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self { items: Vec::new(), error: None },
            Err(e) => Self { items: Vec::new(), error: Some(format!("не удалось прочитать замеры: {e}")) },
        }
    }

    pub fn add(&mut self, m: Measurement) {
        self.items.push(m);
        self.save();
    }

    pub fn remove(&mut self, id: i64) {
        self.items.retain(|m| m.id != id);
        self.save();
    }

    pub fn get(&self, id: i64) -> Option<&Measurement> {
        self.items.iter().find(|m| m.id == id)
    }

    pub fn save(&mut self) {
        self.error = write(&self.items).err();
    }
}

fn file_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("Temperaturken").join("measurements.json"))
}

fn write(items: &[Measurement]) -> Result<(), String> {
    let path = file_path().ok_or("не найдена папка %APPDATA%")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("не удалось создать папку замеров: {e}"))?;
    }
    let json = serde_json::to_vec_pretty(items).map_err(|e| e.to_string())?;
    // Через временный файл, чтобы сбой посреди записи не испортил сохранённые замеры.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("не удалось сохранить замеры: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("не удалось сохранить замеры: {e}"))
}

// ───────────────────────────── Сравнение ─────────────────────────────

pub struct DeviceComparison {
    pub name: String,
    pub kind: DeviceKind,
    pub rows: Vec<SensorComparison>,
}

pub struct SensorComparison {
    pub name: String,
    pub before: Option<MeasuredSensor>,
    pub after: Option<MeasuredSensor>,
}

impl SensorComparison {
    /// Разница средних: отрицательная — стало холоднее.
    pub fn delta(&self) -> Option<f32> {
        Some(self.after.as_ref()?.avg - self.before.as_ref()?.avg)
    }
}

impl DeviceComparison {
    /// Изменение самой горячей точки устройства (по средним).
    pub fn hottest_delta(&self) -> Option<f32> {
        let hottest = |pick: fn(&SensorComparison) -> Option<&MeasuredSensor>| {
            self.rows.iter().filter_map(pick).map(|s| s.avg).reduce(f32::max)
        };
        Some(hottest(|r| r.after.as_ref())? - hottest(|r| r.before.as_ref())?)
    }
}

/// Сопоставляет устройства (по id, затем по имени) и датчики (по имени).
pub fn compare(before: &Measurement, after: &Measurement) -> Vec<DeviceComparison> {
    let mut used = vec![false; before.devices.len()];
    let mut result = Vec::new();

    for a in &after.devices {
        let found = before
            .devices
            .iter()
            .enumerate()
            .find(|(i, b)| !used[*i] && b.id == a.id)
            .or_else(|| before.devices.iter().enumerate().find(|(i, b)| !used[*i] && b.name == a.name));
        let b = found.map(|(i, b)| {
            used[i] = true;
            b
        });
        result.push(compare_device(b, Some(a)));
    }
    for (i, b) in before.devices.iter().enumerate() {
        if !used[i] {
            result.push(compare_device(Some(b), None));
        }
    }
    result.sort_by(|x, y| x.kind.cmp(&y.kind).then_with(|| x.name.cmp(&y.name)));
    result
}

fn compare_device(before: Option<&MeasuredDevice>, after: Option<&MeasuredDevice>) -> DeviceComparison {
    let main = after.or(before).expect("хотя бы одна сторона есть");
    let mut rows: Vec<SensorComparison> = Vec::new();

    for s in after.map(|d| d.sensors.as_slice()).unwrap_or_default() {
        let b = before.and_then(|d| d.sensors.iter().find(|x| x.name == s.name));
        rows.push(SensorComparison { name: s.name.clone(), before: b.cloned(), after: Some(s.clone()) });
    }
    for s in before.map(|d| d.sensors.as_slice()).unwrap_or_default() {
        if !rows.iter().any(|r| r.name == s.name) {
            rows.push(SensorComparison { name: s.name.clone(), before: Some(s.clone()), after: None });
        }
    }

    DeviceComparison { name: main.name.clone(), kind: main.kind, rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: i64, devices: Vec<(&str, &str, Vec<(&str, f32)>)>) -> Measurement {
        Measurement {
            id,
            name: format!("m{id}"),
            taken_at: 0,
            window_secs: 120,
            devices: devices
                .into_iter()
                .map(|(id, name, sensors)| MeasuredDevice {
                    id: id.into(),
                    name: name.into(),
                    kind: DeviceKind::Cpu,
                    sensors: sensors
                        .into_iter()
                        .map(|(n, v)| MeasuredSensor { name: n.into(), avg: v, min: v, max: v })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn matches_devices_and_computes_deltas() {
        let before = m(1, vec![("cpu", "CPU", vec![("Package", 80.0), ("Core #1", 75.0)]), ("old", "Gone", vec![("T", 40.0)])]);
        let after = m(2, vec![("cpu", "CPU", vec![("Package", 72.0), ("Core #2", 70.0)])]);
        let cmp = compare(&before, &after);

        let cpu = cmp.iter().find(|d| d.name == "CPU").unwrap();
        let package = cpu.rows.iter().find(|r| r.name == "Package").unwrap();
        assert_eq!(package.delta(), Some(-8.0));
        assert!(cpu.rows.iter().any(|r| r.name == "Core #1" && r.after.is_none()));
        assert!(cpu.rows.iter().any(|r| r.name == "Core #2" && r.before.is_none()));
        assert_eq!(cpu.hottest_delta(), Some(-8.0));

        let gone = cmp.iter().find(|d| d.name == "Gone").unwrap();
        assert!(gone.rows[0].after.is_none());
    }

    #[test]
    fn round_trips_through_json() {
        let original = m(5, vec![("cpu", "CPU", vec![("Package", 61.5)])]);
        let json = serde_json::to_string(&original).unwrap();
        let back: Measurement = serde_json::from_str(&json).unwrap();
        assert_eq!(back.devices[0].sensors[0].avg, 61.5);
    }
}
