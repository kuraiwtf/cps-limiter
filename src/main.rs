// Pas de console derrière la fenêtre.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod config;
mod limiter;
mod style;
mod tray;
mod ui;

#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod sys;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod sys;

use sys::{engine, platform};

use std::cell::RefCell;
use std::error::Error;

use iced::futures::channel::mpsc;

use config::Config;
use engine::Engine;
use tray::Signal;
use ui::App;

const USAGE: &str = "Usage : cps-limiter [--hidden]

  --hidden   démarre dans la zone de notification, sans ouvrir la fenêtre";

fn main() -> Result<(), Box<dyn Error>> {
    let mut hidden = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--hidden" => hidden = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("argument inconnu : {arg}\n{USAGE}").into()),
        }
    }

    let (tx, rx) = mpsc::unbounded();
    let show = tx.clone();
    if !platform::claim_single_instance(!hidden, move || {
        let _ = show.unbounded_send(Signal::Show);
    })? {
        return Ok(());
    }
    *ui::SIGNALS.lock().unwrap() = Some(rx);

    let config = Config::load();
    let engine = Engine::start(&config);
    let tray = tray::spawn(config.enabled, tx, hidden)
        .inspect_err(|e| eprintln!("zone de notification indisponible : {e}"))
        .ok();

    let init = RefCell::new(Some((config, engine, tray)));
    let app = iced::daemon(
        move || {
            let (config, engine, tray) = init.take().expect("démarrage unique");
            App::new(config, engine, tray, hidden)
        },
        App::update,
        App::view,
    )
    .title("CPS Limiter")
    .theme(ui::theme)
    .subscription(App::subscription)
    .default_font(ui::FONT);
    // Windows n'a pas Noto Sans : sans police connue, aucun texte ne s'affiche.
    #[cfg(windows)]
    let app = app
        .font(include_bytes!("../assets/fonts/NotoSans-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/NotoSans-Bold.ttf").as_slice());
    app.run()?;
    Ok(())
}
