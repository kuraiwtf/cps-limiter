//! Icône de la zone de notification (`Shell_NotifyIconW`), dans un fil dédié
//! avec sa propre fenêtre invisible.

use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::{io, mem, ptr, thread};

use iced::futures::channel::mpsc::UnboundedSender;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_SELECT, NINF_KEY, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
    HICON, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SM_CXSMICON, SendMessageW, SetForegroundWindow, TPM_BOTTOMALIGN,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE,
    WM_CONTEXTMENU, WM_DESTROY, WM_MBUTTONUP, WM_NULL, WNDCLASSW,
};

use crate::tray::{Signal, icon_rgba};

const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const WM_TRAY: u32 = WM_APP + 1;
const WM_REFRESH: u32 = WM_APP + 2;

const ID_SHOW: usize = 1;
const ID_TOGGLE: usize = 2;
const ID_QUIT: usize = 3;

/// État partagé avec la procédure de fenêtre, qui n'a pas de contexte.
struct Shared {
    enabled: AtomicBool,
    signals: Mutex<Option<UnboundedSender<Signal>>>,
    /// Message diffusé quand l'Explorateur redémarre : l'icône est à recréer.
    taskbar_created: OnceLock<u32>,
}

static SHARED: Shared = Shared {
    enabled: AtomicBool::new(false),
    signals: Mutex::new(None),
    taskbar_created: OnceLock::new(),
};

fn send(signal: Signal) {
    if let Some(tx) = &*SHARED.signals.lock().unwrap_or_else(|e| e.into_inner()) {
        let _ = tx.unbounded_send(signal);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Handle {
    hwnd: usize,
}

impl Handle {
    pub fn set_enabled(&self, enabled: bool) {
        SHARED.enabled.store(enabled, Ordering::Relaxed);
        // SAFETY: la fenêtre appartient au fil du tray ; un envoi raté est sans effet.
        unsafe { PostMessageW(self.hwnd as HWND, WM_REFRESH, 0, 0) };
    }
}

impl Drop for Handle {
    /// Retire l'icône et attend que ce soit fait : sinon elle resterait affichée
    /// jusqu'à ce que la souris la survole.
    fn drop(&mut self) {
        // SAFETY: appel bloquant vers le fil du tray, qui traite WM_CLOSE.
        unsafe { SendMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0) };
    }
}

pub fn spawn(
    enabled: bool,
    signals: UnboundedSender<Signal>,
    starting_up: bool,
) -> Result<Handle, Box<dyn Error>> {
    SHARED.enabled.store(enabled, Ordering::Relaxed);
    *SHARED.signals.lock().unwrap_or_else(|e| e.into_inner()) = Some(signals);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        // SAFETY: la fenêtre et sa boucle de messages vivent dans ce fil.
        unsafe { run(tx, starting_up) }
    });
    let hwnd = rx.recv()??;
    Ok(Handle { hwnd })
}

/// `starting_up` : à l'ouverture de session, la barre des tâches peut ne pas
/// être prête ; l'icône sera alors ajoutée à son signal TaskbarCreated.
unsafe fn run(ready: mpsc::Sender<io::Result<usize>>, starting_up: bool) {
    unsafe {
        let class = wide("cps-limiter-tray");
        let instance = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..mem::zeroed()
        };
        RegisterClassW(&wc);
        let _ = SHARED
            .taskbar_created
            .set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        // Fenêtre jamais affichée (et pas « message-only », qui ne recevrait
        // pas TaskbarCreated).
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if hwnd.is_null() {
            let _ = ready.send(Err(io::Error::last_os_error()));
            return;
        }
        if !add_icon(hwnd) && !starting_up {
            let _ = ready.send(Err(io::Error::other("Shell_NotifyIcon a échoué")));
            DestroyWindow(hwnd);
            return;
        }
        let _ = ready.send(Ok(hwnd as usize));

        let mut msg: MSG = mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        // SAFETY: structure C sans invariant, remplie par la suite.
        ..unsafe { mem::zeroed() }
    }
}

unsafe fn add_icon(hwnd: HWND) -> bool {
    let mut nid = data(hwnd);
    nid.uFlags = NIF_MESSAGE;
    nid.uCallbackMessage = WM_TRAY;
    unsafe {
        if Shell_NotifyIconW(NIM_ADD, &nid) == 0 {
            return false;
        }
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &nid);
        refresh(hwnd);
    }
    true
}

/// Met à jour l'image et l'infobulle selon l'état du limiteur.
unsafe fn refresh(hwnd: HWND) {
    let enabled = SHARED.enabled.load(Ordering::Relaxed);
    let mut nid = data(hwnd);
    nid.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    let tip = if enabled {
        "CPS Limiter : actif"
    } else {
        "CPS Limiter : inactif"
    };
    for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
        *dst = src;
    }
    unsafe {
        nid.hIcon = make_icon(enabled);
        Shell_NotifyIconW(NIM_MODIFY, &nid);
        if !nid.hIcon.is_null() {
            DestroyIcon(nid.hIcon);
        }
    }
}

/// Icône à la taille attendue par la zone de notification (selon l'échelle).
unsafe fn make_icon(enabled: bool) -> HICON {
    let (width, height, rgba) = icon_rgba(enabled);
    let size = match unsafe { GetSystemMetrics(SM_CXSMICON) } {
        s if s > 0 => s as u32,
        _ => 16,
    };
    let Some(src) = tiny_skia::IntSize::from_wh(width, height)
        .and_then(|s| tiny_skia::Pixmap::from_vec(premultiply(rgba), s))
    else {
        return ptr::null_mut();
    };
    let Some(mut dst) = tiny_skia::Pixmap::new(size, size) else {
        return ptr::null_mut();
    };
    let scale = size as f32 / width as f32;
    dst.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &tiny_skia::PixmapPaint {
            quality: tiny_skia::FilterQuality::Bicubic,
            ..Default::default()
        },
        tiny_skia::Transform::from_scale(scale, size as f32 / height as f32),
        None,
    );
    // BGRA non prémultiplié, comme l'attendent les icônes 32 bits ; le masque
    // est ignoré au profit de la couche alpha.
    let bgra: Vec<u8> = dst
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.blue(), c.green(), c.red(), c.alpha()]
        })
        .collect();
    let mask = vec![0u8; (size * size) as usize];
    let size = size as i32;
    // SAFETY: tampons dimensionnés pour une image size × size.
    unsafe {
        CreateIcon(
            ptr::null_mut(),
            size,
            size,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
    }
}

fn premultiply(mut rgba: Vec<u8>) -> Vec<u8> {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        for c in &mut px[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    rgba
}

unsafe fn show_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        let enabled = SHARED.enabled.load(Ordering::Relaxed);
        AppendMenuW(
            menu,
            MF_STRING,
            ID_SHOW,
            wide("Ouvrir CPS Limiter").as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING | if enabled { MF_CHECKED } else { 0 },
            ID_TOGGLE,
            wide("Limiteur actif").as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(menu, MF_STRING, ID_QUIT, wide("Quitter").as_ptr());

        let mut pos = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pos);
        // Sans cela, le menu ne se ferme pas quand on clique ailleurs.
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pos.x,
            pos.y,
            0,
            hwnd,
            ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        match id as usize {
            ID_SHOW => send(Signal::Show),
            ID_TOGGLE => send(Signal::Toggle),
            ID_QUIT => send(Signal::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_TRAY => match (lparam & 0xffff) as u32 {
                NIN_SELECT | NIN_KEYSELECT => send(Signal::Show),
                WM_MBUTTONUP => send(Signal::Toggle),
                WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            },
            WM_REFRESH => refresh(hwnd),
            WM_CLOSE => {
                Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
                DestroyWindow(hwnd);
            }
            WM_DESTROY => PostQuitMessage(0),
            m if Some(&m) == SHARED.taskbar_created.get() => {
                add_icon(hwnd);
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
        0
    }
}
