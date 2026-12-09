use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui;

use crate::model::{Device, Sensor, Snapshot};
use crate::sensors::Providers;

const POLL_INTERVAL: Duration = Duration::from_millis(1000);
const HISTORY_LEN: usize = 120;

/// Фоновый поток: опрашивает датчики и кладёт свежий снимок в `shared`.
/// WMI/COM живёт только в этом потоке.
pub fn spawn(shared: Arc<Mutex<Snapshot>>, ctx: egui::Context) {
    thread::Builder::new()
        .name("sensors".into())
        .spawn(move || run(shared, ctx))
        .expect("не удалось запустить поток датчиков");
}

#[derive(Default)]
struct Stats {
    minmax: HashMap<String, (f32, f32)>,
    history: HashMap<String, Vec<f32>>,
}

fn run(shared: Arc<Mutex<Snapshot>>, ctx: egui::Context) {
    let mut providers = Providers::new();
    let mut stats = Stats::default();
    let elevated = crate::elevation::is_elevated();

    loop {
        let poll = providers.poll();

        let mut devices: Vec<Device> = poll
            .devices
            .into_iter()
            .filter(|d| !d.readings.is_empty())
            .map(|raw| {
                let sensors: Vec<Sensor> = raw
                    .readings
                    .into_iter()
                    .map(|r| {
                        let key = format!("{}|{}", raw.id, r.name);
                        let mm = stats.minmax.entry(key).or_insert((r.value, r.value));
                        mm.0 = mm.0.min(r.value);
                        mm.1 = mm.1.max(r.value);
                        Sensor { name: r.name, value: r.value, min: mm.0, max: mm.1 }
                    })
                    .collect();

                let hottest = sensors.iter().map(|s| s.value).fold(f32::MIN, f32::max);
                let hist = stats.history.entry(raw.id.clone()).or_default();
                hist.push(hottest);
                if hist.len() > HISTORY_LEN {
                    hist.remove(0);
                }

                Device {
                    id: raw.id,
                    name: raw.name,
                    kind: raw.kind,
                    source: raw.source,
                    sensors,
                    history: hist.clone(),
                }
            })
            .collect();

        devices.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));

        *shared.lock().unwrap() = Snapshot {
            ready: true,
            devices,
            sources: poll.sources,
            notes: poll.notes,
            elevated,
            pawnio_missing: poll.pawnio_missing,
        };
        ctx.request_repaint();

        thread::sleep(POLL_INTERVAL);
    }
}
