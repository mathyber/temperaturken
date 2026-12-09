//! Встроенный установщик драйвера PawnIO (официальный, подписан namazso).
//! Как в LibreHardwareMonitor: распаковываем во временную папку, запускаем с `-install`,
//! ждём завершения и удаляем файл.

use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui;

static PAWNIO_SETUP: &[u8] = include_bytes!("../assets/pawnio/PawnIO_setup.exe");

/// Windows: "The requested operation requires elevation".
const ERROR_ELEVATION_REQUIRED: i32 = 740;

#[derive(Clone, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Running,
    Finished,
    Failed(String),
}

#[derive(Clone, Default)]
pub struct Installer {
    state: Arc<Mutex<State>>,
}

impl Installer {
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    /// Запускает установщик в фоне; окно программы при этом не блокируется.
    pub fn start(&self, ctx: egui::Context) {
        {
            let mut state = self.state.lock().unwrap();
            if *state == State::Running {
                return;
            }
            *state = State::Running;
        }
        let state = self.state.clone();
        thread::spawn(move || {
            let result = run_setup();
            *state.lock().unwrap() = match result {
                Ok(()) => State::Finished,
                Err(e) => State::Failed(e),
            };
            // Драйвер мог появиться — пусть датчики CPU проверят его сразу, а не через 10 с.
            crate::sensors::request_rescan();
            ctx.request_repaint();
        });
    }
}

fn run_setup() -> Result<(), String> {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let path = std::env::temp_dir().join(format!("PawnIO_setup_{}_{nonce}.exe", std::process::id()));

    std::fs::write(&path, PAWNIO_SETUP).map_err(|e| format!("не удалось распаковать установщик: {e}"))?;
    let status = Command::new(&path).arg("-install").status();
    let _ = std::fs::remove_file(&path);

    match status {
        Ok(s) if s.success() => Ok(()),
        // Пользователь закрыл установщик или установка не удалась — драйвер просто не появится.
        Ok(s) => Err(format!("установщик завершился с кодом {}", s.code().unwrap_or(-1))),
        Err(e) if e.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) => {
            Err("нужны права администратора — перезапустите Temperaturken от администратора".into())
        }
        Err(e) => Err(format!("не удалось запустить установщик: {e}")),
    }
}
