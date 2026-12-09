//! Права администратора: проверка, перезапуск через UAC, открытие ссылок.

use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::sensors::wide;

/// Аргумент, с которым программа не пытается повысить права сама (иначе возможен цикл).
pub const NO_ELEVATE_ARG: &str = "--no-elevate";

pub fn is_elevated() -> bool {
    let mut token: HANDLE = null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut returned = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    unsafe { CloseHandle(token) };
    ok != 0 && elevation.TokenIsElevated != 0
}

/// Запускает копию программы с правами администратора (показывает UAC).
/// Возвращает true, если пользователь согласился и процесс запущен.
pub fn relaunch_elevated() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    shell_execute("runas", &exe.to_string_lossy(), Some(NO_ELEVATE_ARG))
}

pub fn open_url(url: &str) {
    shell_execute("open", url, None);
}

fn shell_execute(verb: &str, file: &str, params: Option<&str>) -> bool {
    let verb = wide(verb);
    let file = wide(file);
    let params = params.map(wide);
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ref().map_or(null(), |p| p.as_ptr()),
            null(),
            SW_SHOWNORMAL,
        )
    };
    // Значения <= 32 — коды ошибок (в т.ч. отказ в окне UAC).
    result as isize > 32
}
