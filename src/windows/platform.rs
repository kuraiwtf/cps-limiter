//! Intégration au système : instance unique et démarrage automatique.

use std::os::windows::ffi::OsStrExt;
use std::{env, io, ptr, thread};

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "CPS Limiter";

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

/// Renvoie `false` si une instance tourne déjà, après lui avoir demandé
/// d'afficher sa fenêtre (si `show`).
pub fn claim_single_instance(show: bool, on_show: impl Fn() + Send + 'static) -> io::Result<bool> {
    // SAFETY: noms terminés par un zéro ; les handles restent ouverts jusqu'à
    // la fin du processus, ce qui réserve le nom.
    unsafe {
        let event = CreateEventW(ptr::null(), 0, 0, wide(r"Local\cps-limiter-show").as_ptr());
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mutex = CreateMutexW(ptr::null(), 0, wide(r"Local\cps-limiter").as_ptr());
        if mutex.is_null() {
            return Err(io::Error::last_os_error());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if show {
                // Laisse l'autre instance passer sa fenêtre au premier plan.
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(event);
            }
            return Ok(false);
        }
        let event = event as usize;
        thread::spawn(move || {
            while WaitForSingleObject(event as _, INFINITE) == 0 {
                on_show();
            }
        });
        Ok(true)
    }
}

pub fn autostart_enabled() -> bool {
    // SAFETY: lecture sans tampon, seule l'existence de la valeur compte.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide(RUN_VALUE).as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        ) == 0
    }
}

pub fn set_autostart(enabled: bool) -> io::Result<()> {
    let key = wide(RUN_KEY);
    let value = wide(RUN_VALUE);
    // SAFETY: chaînes terminées par un zéro, longueur des données en octets.
    let status = unsafe {
        if enabled {
            let command = wide(format!("\"{}\" --hidden", env::current_exe()?.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        } else {
            match RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) {
                ERROR_FILE_NOT_FOUND => 0,
                status => status,
            }
        }
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}
