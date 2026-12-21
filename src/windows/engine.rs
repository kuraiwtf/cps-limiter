//! Filtrage des clics par un hook souris bas niveau (`WH_MOUSE_LL`).
//!
//! Windows appelle le hook avant de distribuer chaque événement de souris : un
//! clic refusé n'atteint jamais aucune application. Le hook est retiré dès que
//! le limiteur est désactivé, et Windows le retire de lui-même si le programme
//! s'arrête.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};
use std::{io, mem, ptr};

use windows_sys::Win32::Devices::HumanInterfaceDevice::HidD_GetProductString;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME,
    RIM_TYPEMOUSE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, HHOOK, LLMHF_INJECTED, MSG,
    MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_RBUTTONDOWN, WM_RBUTTONUP,
};

use crate::config::Config;
use crate::limiter::ButtonLimiter;

const RESCAN: Duration = Duration::from_secs(2);
/// Demande au fil du hook de l'installer ou de le retirer selon `enabled`.
const WM_SYNC: u32 = WM_APP + 1;

#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    NoMouse,
    Other(String),
}

#[derive(Default)]
pub struct Engine {
    enabled: AtomicBool,
    /// Gauche, droit.
    buttons: Mutex<[ButtonLimiter; 2]>,
    /// Boutons dont l'appui a été bloqué : leur relâchement doit l'être aussi.
    blocked: [AtomicBool; 2],
    hook_failed: AtomicBool,
    devices: Mutex<Vec<String>>,
    problem: Mutex<Option<Problem>>,
    supervisor: OnceLock<Thread>,
    hook_thread: AtomicU32,
}

/// Le hook est une fonction libre : il retrouve le moteur ici.
static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Engine {
    pub fn start(config: &Config) -> Arc<Self> {
        let engine = ENGINE.get_or_init(Arc::default).clone();

        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        thread::spawn(move || hook_thread(ready_tx));
        // Le fil doit avoir sa file de messages avant le premier `apply`.
        if let Ok(id) = ready_rx.recv() {
            engine.hook_thread.store(id, Ordering::Relaxed);
        }

        engine.apply(config);
        let e = engine.clone();
        let handle = thread::spawn(move || {
            loop {
                e.scan();
                thread::park_timeout(RESCAN);
            }
        });
        let _ = engine.supervisor.set(handle.thread().clone());
        engine
    }

    pub fn apply(&self, config: &Config) {
        {
            let mut b = lock(&self.buttons);
            b[0].set_limit(config.left.active_limit());
            b[1].set_limit(config.right.active_limit());
        }
        if self.enabled.swap(config.enabled, Ordering::Relaxed) != config.enabled {
            self.sync_hook();
            self.rescan();
        }
    }

    pub fn rescan(&self) {
        if let Some(t) = self.supervisor.get() {
            t.unpark();
        }
    }

    /// (reçus, transmis) sur la dernière seconde, par bouton.
    pub fn rates(&self) -> [(usize, usize); 2] {
        let now = Instant::now();
        let b = lock(&self.buttons);
        [b[0].rates(now), b[1].rates(now)]
    }

    pub fn devices(&self) -> Vec<String> {
        lock(&self.devices).clone()
    }

    pub fn problem(&self) -> Option<Problem> {
        lock(&self.problem).clone()
    }

    fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn sync_hook(&self) {
        let id = self.hook_thread.load(Ordering::Relaxed);
        // SAFETY: simple envoi de message ; échoue proprement si le fil n'existe plus.
        unsafe { PostThreadMessageW(id, WM_SYNC, 0, 0) };
    }

    fn scan(&self) {
        let mut problem = None;
        let mut devices = Vec::new();
        if self.enabled() {
            if self.hook_failed.load(Ordering::Relaxed) {
                problem = Some(Problem::Other(
                    "Impossible d'installer le hook souris.".into(),
                ));
            }
            devices = find_mice();
            if devices.is_empty() && problem.is_none() {
                problem = Some(Problem::NoMouse);
            }
        }
        *lock(&self.devices) = devices;
        *lock(&self.problem) = problem;
    }

    /// Décide du sort d'un événement ; `false` le supprime.
    fn allows(&self, message: u32) -> bool {
        let (i, down) = match message {
            WM_LBUTTONDOWN => (0, true),
            WM_LBUTTONUP => (0, false),
            WM_RBUTTONDOWN => (1, true),
            WM_RBUTTONUP => (1, false),
            _ => return true,
        };
        if down {
            let pass = !self.enabled() || lock(&self.buttons)[i].press(Instant::now());
            self.blocked[i].store(!pass, Ordering::Relaxed);
            pass
        } else {
            !self.blocked[i].swap(false, Ordering::Relaxed)
        }
    }
}

/// Fil propriétaire du hook. Windows appelle le hook depuis la boucle de
/// messages de ce fil : elle ne doit jamais être bloquée.
fn hook_thread(ready: std::sync::mpsc::Sender<u32>) {
    // SAFETY: appels Win32 sans précondition particulière sur ce fil.
    unsafe {
        // Un hook lent ralentit le pointeur de tout le système.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let mut msg: MSG = mem::zeroed();
        // Crée la file de messages du fil avant d'annoncer son identifiant.
        PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());

        let mut hook: HHOOK = ptr::null_mut();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            if msg.hwnd.is_null() && msg.message == WM_SYNC {
                let Some(engine) = ENGINE.get() else { continue };
                let want = engine.enabled();
                if want && hook.is_null() {
                    hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), ptr::null_mut(), 0);
                    if hook.is_null() {
                        eprintln!("hook souris : {}", io::Error::last_os_error());
                    }
                } else if !want && !hook.is_null() {
                    UnhookWindowsHookEx(hook);
                    hook = ptr::null_mut();
                    for b in &engine.blocked {
                        b.store(false, Ordering::Relaxed);
                    }
                }
                engine
                    .hook_failed
                    .store(want && hook.is_null(), Ordering::Relaxed);
                engine.rescan();
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: pour HC_ACTION, `lparam` pointe sur un MSLLHOOKSTRUCT valide.
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        // Les clics simulés par logiciel ne sont pas limités, comme les souris
        // virtuelles sous Linux.
        if info.flags & LLMHF_INJECTED == 0
            && let Some(engine) = ENGINE.get()
            && !engine.allows(wparam as u32)
        {
            return 1;
        }
    }
    // SAFETY: transmission normale au hook suivant.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

/// Noms des souris physiques branchées.
fn find_mice() -> Vec<String> {
    let size = mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    // SAFETY: tailles et tampons cohérents ; un premier appel donne le nombre.
    unsafe {
        if GetRawInputDeviceList(ptr::null_mut(), &mut count, size) != 0 {
            return Vec::new();
        }
        let mut list = vec![mem::zeroed::<RAWINPUTDEVICELIST>(); count as usize];
        let n = GetRawInputDeviceList(list.as_mut_ptr(), &mut count, size);
        if n == u32::MAX {
            return Vec::new();
        }
        list.truncate(n as usize);
        let mut names: Vec<String> = list
            .iter()
            .filter(|d| d.dwType == RIM_TYPEMOUSE)
            .filter_map(|d| device_path(d.hDevice))
            .filter(|path| is_physical(path))
            .map(|path| product_name(&path).unwrap_or_else(|| "Souris".into()))
            .collect();
        names.sort();
        names
    }
}

fn device_path(device: windows_sys::Win32::Foundation::HANDLE) -> Option<Vec<u16>> {
    let mut len = 0;
    // SAFETY: le premier appel donne la longueur en caractères, le second remplit.
    unsafe {
        GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, ptr::null_mut(), &mut len);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        let n = GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, buf.as_mut_ptr().cast(), &mut len);
        if n == u32::MAX {
            return None;
        }
        // Garde le zéro final pour CreateFileW.
        if let Some(end) = buf.iter().position(|c| *c == 0) {
            buf.truncate(end + 1);
        } else {
            buf.push(0);
        }
        Some(buf)
    }
}

/// Écarte la souris du bureau à distance et les périphériques purement logiciels.
fn is_physical(path: &[u16]) -> bool {
    let path = String::from_utf16_lossy(path).to_ascii_uppercase();
    !path.contains("ROOT#") && !path.contains("RDP_MOU")
}

/// Nom commercial d'une souris HID, s'il est disponible.
fn product_name(path: &[u16]) -> Option<String> {
    // SAFETY: `path` se termine par un zéro ; aucun droit d'accès n'est demandé,
    // ce qui suffit pour lire les chaînes HID d'une souris ouverte par le système.
    unsafe {
        let handle = CreateFileW(
            path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut buf = [0u16; 127];
        let ok = HidD_GetProductString(
            handle,
            buf.as_mut_ptr().cast(),
            mem::size_of_val(&buf) as u32,
        );
        CloseHandle(handle);
        if !ok {
            return None;
        }
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        let name = String::from_utf16_lossy(&buf[..end]).trim().to_owned();
        (!name.is_empty()).then_some(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_press_blocks_its_release() {
        let engine = Engine::default();
        engine.enabled.store(true, Ordering::Relaxed);
        lock(&engine.buttons)[0].set_limit(Some(1));
        assert!(engine.allows(WM_LBUTTONDOWN));
        assert!(engine.allows(WM_LBUTTONUP));
        assert!(!engine.allows(WM_LBUTTONDOWN));
        assert!(!engine.allows(WM_LBUTTONUP));
        assert!(engine.allows(WM_RBUTTONDOWN), "bouton non limité");
        assert!(engine.allows(WM_RBUTTONUP));
    }
}
