//! Capture des souris (evdev) et réémission filtrée (uinput).
//!
//! Chaque souris physique est capturée en exclusivité et remplacée par un clone
//! virtuel. Quoi qu'il arrive au programme, le noyau libère la souris dès que
//! le descripteur est fermé.

use std::collections::BTreeMap;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};
use std::{fs, io};

use evdev::uinput::VirtualDevice;
use evdev::{Device, EventType, InputEvent, KeyCode, SynchronizationCode};

use crate::config::Config;
use crate::limiter::ButtonLimiter;

const RESCAN: Duration = Duration::from_secs(2);
const POLL_MS: i32 = 200;
/// Délai laissé au compositeur pour découvrir la souris virtuelle.
const SETTLE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    Permission,
    NoMouse,
    Other(String),
}

#[derive(Default)]
pub struct Engine {
    enabled: AtomicBool,
    /// Gauche, droit.
    buttons: Mutex<[ButtonLimiter; 2]>,
    devices: Mutex<BTreeMap<PathBuf, String>>,
    problem: Mutex<Option<Problem>>,
    supervisor: OnceLock<Thread>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Engine {
    pub fn start(config: &Config) -> Arc<Self> {
        let engine = Arc::new(Self::default());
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
        lock(&self.devices).values().cloned().collect()
    }

    pub fn problem(&self) -> Option<Problem> {
        lock(&self.problem).clone()
    }

    fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn scan(self: &Arc<Self>) {
        let mut problem = None;
        if self.enabled() {
            let mice = find_mice();
            if mice.is_empty() {
                problem = Some(Problem::NoMouse);
            }
            for path in mice {
                if lock(&self.devices).contains_key(&path) {
                    continue;
                }
                if let Err(e) = self.attach(&path) {
                    problem = Some(match e.kind() {
                        io::ErrorKind::PermissionDenied => Problem::Permission,
                        io::ErrorKind::ResourceBusy => Problem::Other(
                            "Une souris est déjà capturée par un autre programme.".into(),
                        ),
                        _ => Problem::Other(format!("{} : {e}", path.display())),
                    });
                }
            }
        }
        *lock(&self.problem) = problem;
    }

    /// Prend le contrôle d'une souris dans un fil dédié.
    fn attach(self: &Arc<Self>, path: &Path) -> io::Result<()> {
        let mut source = Device::open(path)?;
        source.set_nonblocking(true)?;
        // Vérifie que la souris est libre avant de créer un clone pour rien.
        source.grab()?;
        source.ungrab()?;
        let output = clone_device(&source)?;

        let name = source.name().unwrap_or("Souris").to_owned();
        lock(&self.devices).insert(path.to_owned(), name);
        let guard = Registration {
            engine: self.clone(),
            path: path.to_owned(),
        };
        thread::spawn(move || {
            if let Err(e) = guard.engine.forward(source, output) {
                // ENODEV : souris débranchée, situation normale.
                if e.raw_os_error() != Some(libc::ENODEV) {
                    eprintln!("{} : {e}", guard.path.display());
                }
            }
        });
        Ok(())
    }

    fn forward(&self, mut source: Device, mut output: VirtualDevice) -> io::Result<()> {
        thread::sleep(SETTLE);
        while !try_grab(&mut source)? {
            if !self.enabled() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(10));
        }

        let mut frame: Vec<InputEvent> = Vec::with_capacity(16);
        // Boutons dont l'appui a été bloqué : leur relâchement doit l'être aussi.
        let mut blocked = [false; 2];
        loop {
            // On ne rend jamais la souris pendant qu'un bouton est enfoncé.
            if !self.enabled() && source.get_key_state()?.iter().next().is_none() {
                source.ungrab()?;
                return Ok(());
            }
            if !wait_readable(&source)? {
                continue;
            }
            let events = match source.fetch_events() {
                Ok(events) => events,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                Err(e) => return Err(e),
            };
            for event in events {
                if event.event_type() == EventType::SYNCHRONIZATION {
                    if event.code() == SynchronizationCode::SYN_REPORT.0 {
                        // Un scancode seul ne sert à rien : son clic a été bloqué.
                        if frame.iter().any(|e| e.event_type() != EventType::MISC) {
                            output.emit(&frame)?;
                        }
                        frame.clear();
                    }
                } else if self.allows(event, &mut blocked) {
                    frame.push(event);
                }
            }
        }
    }

    fn allows(&self, event: InputEvent, blocked: &mut [bool; 2]) -> bool {
        if event.event_type() != EventType::KEY {
            return true;
        }
        let i = match KeyCode(event.code()) {
            KeyCode::BTN_LEFT => 0,
            KeyCode::BTN_RIGHT => 1,
            _ => return true,
        };
        match event.value() {
            1 => {
                let pass = !self.enabled() || lock(&self.buttons)[i].press(Instant::now());
                blocked[i] = !pass;
                pass
            }
            0 => !std::mem::take(&mut blocked[i]),
            _ => !blocked[i],
        }
    }
}

/// Retire la souris de la liste à la fin du fil, même en cas de panique.
struct Registration {
    engine: Arc<Engine>,
    path: PathBuf,
}

impl Drop for Registration {
    fn drop(&mut self) {
        lock(&self.engine.devices).remove(&self.path);
    }
}

/// Capture la souris si aucun bouton n'est enfoncé. Sinon, le bureau ne verrait
/// jamais le relâchement et garderait le bouton coincé.
fn try_grab(source: &mut Device) -> io::Result<bool> {
    let idle = |d: &Device| Ok::<_, io::Error>(d.get_key_state()?.iter().next().is_none());
    if !idle(source)? {
        return Ok(false);
    }
    source.grab()?;
    // Le bureau a déjà traité les événements antérieurs à la capture.
    loop {
        match source.fetch_events() {
            Ok(events) => events.for_each(drop),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) => return Err(e),
        }
    }
    if idle(source)? {
        return Ok(true);
    }
    source.ungrab()?;
    Ok(false)
}

fn wait_readable(source: &Device) -> io::Result<bool> {
    let mut fd = libc::pollfd {
        fd: source.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `fd` est un pollfd valide et le descripteur vit aussi longtemps que `source`.
    match unsafe { libc::poll(&mut fd, 1, POLL_MS) } {
        -1 => {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                Ok(false)
            } else {
                Err(e)
            }
        }
        n => Ok(n > 0),
    }
}

/// Même nom et mêmes identifiants que l'original : le bureau conserve ainsi
/// les réglages de vitesse et d'accélération propres à cette souris.
fn clone_device(source: &Device) -> io::Result<VirtualDevice> {
    let mut b = VirtualDevice::builder()?
        .name(source.name().unwrap_or("Souris"))
        .input_id(source.input_id())
        .with_properties(source.properties())?;
    if let Some(keys) = source.supported_keys() {
        b = b.with_keys(keys)?;
    }
    if let Some(axes) = source.supported_relative_axes() {
        b = b.with_relative_axes(axes)?;
    }
    if let Some(misc) = source.misc_properties() {
        b = b.with_msc(misc)?;
    }
    b.build()
}

fn find_mice() -> Vec<PathBuf> {
    let Ok(dir) = fs::read_dir("/sys/class/input") else {
        return Vec::new();
    };
    dir.flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter(|e| is_physical_mouse(&e.path()))
        .map(|e| Path::new("/dev/input").join(e.file_name()))
        .collect()
}

fn is_physical_mouse(sys: &Path) -> bool {
    // Les périphériques uinput sont ignorés, à commencer par nos propres clones.
    // (Les souris Bluetooth sont sous /devices/virtual/misc/uhid.)
    if fs::canonicalize(sys).map_or(true, |p| p.starts_with("/sys/devices/virtual/input")) {
        return false;
    }
    let has = |kind: &str, bit: usize| {
        fs::read_to_string(sys.join("device/capabilities").join(kind))
            .is_ok_and(|mask| has_bit(&mask, bit))
    };
    // ABS_X écarte pavés tactiles et tablettes.
    has("key", KeyCode::BTN_LEFT.0.into()) && has("rel", 0) && !has("abs", 0)
}

/// Masque sysfs : mots hexadécimaux, poids fort en premier.
fn has_bit(mask: &str, bit: usize) -> bool {
    let width = usize::BITS as usize;
    mask.split_whitespace()
        .rev()
        .nth(bit / width)
        .and_then(|w| usize::from_str_radix(w, 16).ok())
        .is_some_and(|w| w >> (bit % width) & 1 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev::{AttributeSet, RelativeAxisCode};

    #[test]
    fn sysfs_bitmask() {
        let mask = "ffff0000 0 0 0 0\n";
        assert!(has_bit(mask, 0x110));
        assert!(!has_bit(mask, 0x10f));
        assert!(!has_bit(mask, 0));
        assert!(!has_bit("3", 500));
    }

    /// Bout en bout avec une souris virtuelle. Le test capture aussi le clone :
    /// aucun clic n'atteint le bureau. À lancer avec `cargo test -- --ignored`.
    #[test]
    #[ignore = "nécessite l'accès à /dev/uinput"]
    fn end_to_end() {
        const NAME: &str = "cps-limiter test mouse";
        let keys = AttributeSet::from_iter([KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT]);
        let axes = AttributeSet::from_iter([RelativeAxisCode::REL_X, RelativeAxisCode::REL_Y]);
        let mut mouse = VirtualDevice::builder()
            .unwrap()
            .name(NAME)
            .with_keys(&keys)
            .unwrap()
            .with_relative_axes(&axes)
            .unwrap()
            .build()
            .unwrap();
        thread::sleep(Duration::from_millis(500));
        let path = mouse
            .enumerate_dev_nodes_blocking()
            .unwrap()
            .flatten()
            .next()
            .unwrap();

        let mut config = Config {
            enabled: true,
            ..Config::default()
        };
        config.left.limit = 10;
        config.right.enabled = false;
        let engine = Arc::new(Engine::default());
        engine.apply(&config);
        engine.attach(&path).unwrap();
        thread::sleep(SETTLE + Duration::from_millis(400));

        let mut clone = evdev::enumerate()
            .find(|(p, d)| *p != path && d.name() == Some(NAME))
            .expect("clone introuvable")
            .1;
        clone.grab().unwrap();
        clone.set_nonblocking(true).unwrap();
        assert!(
            Device::open(&path).unwrap().grab().is_err(),
            "source non capturée"
        );

        let (mut left, mut right, mut moves) = ([0; 2], [0; 2], 0);
        // 2 s à 20 CPS sur chaque bouton, avec un déplacement à chaque clic.
        for _ in 0..40 {
            for value in [1, 0] {
                mouse
                    .emit(&[
                        InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_X.0, 1),
                        InputEvent::new(EventType::KEY.0, KeyCode::BTN_LEFT.0, value),
                        InputEvent::new(EventType::KEY.0, KeyCode::BTN_RIGHT.0, value),
                    ])
                    .unwrap();
                thread::sleep(Duration::from_millis(25));
                // Lecture au fil de l'eau : le tampon du noyau est petit.
                for e in clone.fetch_events().unwrap() {
                    match (e.event_type(), KeyCode(e.code())) {
                        (EventType::KEY, KeyCode::BTN_LEFT) => left[e.value() as usize] += 1,
                        (EventType::KEY, KeyCode::BTN_RIGHT) => right[e.value() as usize] += 1,
                        (EventType::RELATIVE, _) => moves += e.value(),
                        _ => {}
                    }
                }
            }
        }
        println!("gauche {left:?}, droit {right:?}, déplacement {moves}");
        assert_eq!(
            left[0], left[1],
            "appuis et relâchements doivent aller par paires"
        );
        assert!((18..=21).contains(&left[1]), "{left:?}");
        assert_eq!(right, [40, 40], "bouton non limité");
        assert_eq!(moves, 80, "déplacements intacts");

        config.enabled = false;
        engine.apply(&config);
        thread::sleep(Duration::from_millis(500));
        assert!(engine.devices().is_empty());
        Device::open(&path)
            .unwrap()
            .grab()
            .expect("souris libérée après désactivation");
    }
}
