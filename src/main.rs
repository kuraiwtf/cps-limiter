mod config;
mod engine;
mod limiter;
mod platform;
mod style;
mod tray;
mod ui;

use std::cell::RefCell;
use std::error::Error;

use iced::futures::channel::mpsc;

use config::Config;
use engine::Engine;
use tray::{Signal, Tray};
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
    let tray = Tray::spawn(config.enabled, tx, hidden)
        .inspect_err(|e| eprintln!("zone de notification indisponible : {e}"))
        .ok();

    let init = RefCell::new(Some((config, engine, tray)));
    iced::daemon(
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
    .default_font(ui::FONT)
    .run()?;
    Ok(())
}
