//! Минимальный клиент драйвера PawnIO через DeviceIoControl (без PawnIOLib.dll).
//!
//! Один хэндл устройства = один загруженный модуль. Протокол вызова функции модуля:
//! вход — 32 байта ASCII-имени функции (с нулями) + массив u64, выход — массив u64.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Registry::{
    RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

use super::wide;

const DEVICE_PATH: &str = r"\\?\GLOBALROOT\Device\PawnIO";
const IOCTL_LOAD_BINARY: u32 = 0xA1B2_2084;
const IOCTL_EXECUTE_FN: u32 = 0xA1B2_2104;
const FN_NAME_LEN: usize = 32;

const UNINSTALL_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO";

pub const ERROR_ACCESS_DENIED: u32 = 5;

/// Версия установленного PawnIO из раздела удаления программ, если он установлен.
pub fn installed_version() -> Option<String> {
    let key = wide(UNINSTALL_KEY);
    let value = wide("DisplayVersion");
    let flags = RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY;

    let mut size: u32 = 0;
    let status = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), flags, null_mut(), null_mut(), &mut size)
    };
    if status != 0 || size == 0 {
        return None;
    }
    let mut buf = vec![0u16; size as usize / 2];
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            flags,
            null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

pub struct Module {
    handle: HANDLE,
}

impl Module {
    /// Открывает устройство и загружает в него подписанный модуль.
    /// Ошибка — код Win32 (5 = нет прав, 2 = драйвер не установлен/не запущен).
    pub fn load(blob: &[u8]) -> Result<Self, u32> {
        let path = wide(DEVICE_PATH);
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(unsafe { GetLastError() });
        }
        let module = Module { handle };

        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_LOAD_BINARY,
                blob.as_ptr() as *const c_void,
                blob.len() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(unsafe { GetLastError() });
        }
        Ok(module)
    }

    /// Вызывает функцию модуля (`ioctl_*`). Ошибка — код Win32.
    pub fn execute(&self, function: &str, input: &[u64], out_len: usize) -> Result<Vec<u64>, u32> {
        let name = function.as_bytes();
        debug_assert!(name.len() < FN_NAME_LEN);

        let mut request = vec![0u8; FN_NAME_LEN + input.len() * 8];
        request[..name.len()].copy_from_slice(name);
        for (i, v) in input.iter().enumerate() {
            let at = FN_NAME_LEN + i * 8;
            request[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }

        let mut out = vec![0u64; out_len];
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_EXECUTE_FN,
                request.as_ptr() as *const c_void,
                request.len() as u32,
                out.as_mut_ptr() as *mut c_void,
                (out_len * 8) as u32,
                &mut returned,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(unsafe { GetLastError() });
        }
        out.truncate(returned as usize / 8);
        Ok(out)
    }

    /// Одно значение: `ioctl_xxx(arg) -> u64`.
    pub fn call1(&self, function: &str, arg: u64) -> Option<u64> {
        self.execute(function, &[arg], 1).ok()?.first().copied()
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle) };
    }
}
