//! Intégration au système : instance unique, démarrage automatique, droits.

use std::io::{self, Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use std::{env, fs, thread};

use crate::config::config_home;

const UDEV_RULE: &str = include_str!("../../packaging/70-cps-limiter.rules");

/// Renvoie `false` si une instance tourne déjà, après lui avoir demandé
/// d'afficher sa fenêtre (si `show`).
pub fn claim_single_instance(show: bool, on_show: impl Fn() + Send + 'static) -> io::Result<bool> {
    // SAFETY: getuid ne peut pas échouer.
    let name = format!("cps-limiter-{}", unsafe { libc::getuid() });
    let addr = SocketAddr::from_abstract_name(name)?;
    match UnixListener::bind_addr(&addr) {
        Ok(listener) => {
            thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                    let mut msg = [0; 4];
                    if stream.read_exact(&mut msg).is_ok() && &msg == b"show" {
                        on_show();
                    }
                }
            });
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            if show {
                UnixStream::connect_addr(&addr)?.write_all(b"show")?;
            }
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

fn autostart_path() -> PathBuf {
    config_home().join("autostart/cps-limiter.desktop")
}

pub fn autostart_enabled() -> bool {
    autostart_path().exists()
}

pub fn set_autostart(enabled: bool) -> io::Result<()> {
    let path = autostart_path();
    if !enabled {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    fs::create_dir_all(path.parent().expect("chemin avec parent"))?;
    let exe = env::current_exe()?;
    fs::write(
        path,
        format!(
            "[Desktop Entry]\nType=Application\nName=CPS Limiter\nIcon=cps-limiter\n\
             Exec=\"{}\" --hidden\nTerminal=false\n",
            exe.display()
        ),
    )
}

/// Installe la règle udev ; polkit demande le mot de passe administrateur.
pub fn install_udev_rule() -> Result<(), String> {
    const SCRIPT: &str = "set -e\n\
        printf '%s' \"$1\" > /etc/udev/rules.d/70-cps-limiter.rules\n\
        modprobe uinput || true\n\
        udevadm control --reload\n\
        udevadm trigger --subsystem-match=input --subsystem-match=misc\n\
        udevadm settle";
    let status = Command::new("pkexec")
        .args(["/bin/sh", "-c", SCRIPT, "sh", UDEV_RULE])
        .status()
        .map_err(|e| format!("pkexec est introuvable : {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("L'autorisation a été refusée ou a échoué.".into())
    }
}
