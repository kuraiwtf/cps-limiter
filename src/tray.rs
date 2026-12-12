use iced::futures::channel::mpsc::UnboundedSender;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, StandardItem};
use ksni::{Icon, MenuItem, ToolTip};

/// Demandes venant de l'extérieur de la fenêtre.
#[derive(Debug, Clone, Copy)]
pub enum Signal {
    Show,
    Toggle,
    Quit,
}

pub struct Tray {
    pub enabled: bool,
    signals: UnboundedSender<Signal>,
}

impl Tray {
    /// `starting_up` : au démarrage de session, le panneau peut ne pas être
    /// encore prêt ; on l'attend alors au lieu d'échouer.
    pub fn spawn(
        enabled: bool,
        signals: UnboundedSender<Signal>,
        starting_up: bool,
    ) -> Result<Handle<Self>, ksni::Error> {
        Self { enabled, signals }
            .assume_sni_available(starting_up)
            .spawn()
    }

    fn send(&self, signal: Signal) {
        let _ = self.signals.unbounded_send(signal);
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "cps-limiter".into()
    }

    fn title(&self) -> String {
        "CPS Limiter".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let (width, height, mut data) = icon_rgba(self.enabled);
        for px in data.as_chunks_mut::<4>().0 {
            px.rotate_right(1); // RGBA -> ARGB
        }
        vec![Icon {
            width: width as i32,
            height: height as i32,
            data,
        }]
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "CPS Limiter".into(),
            description: if self.enabled {
                "Limiteur actif"
            } else {
                "Limiteur inactif"
            }
            .into(),
            ..ToolTip::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(Signal::Show);
    }

    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        self.send(Signal::Toggle);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Ouvrir CPS Limiter".into(),
                activate: Box::new(|t: &mut Self| t.send(Signal::Show)),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Limiteur actif".into(),
                checked: self.enabled,
                activate: Box::new(|t: &mut Self| t.send(Signal::Toggle)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quitter".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|t: &mut Self| t.send(Signal::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub fn icon_rgba(enabled: bool) -> (u32, u32, Vec<u8>) {
    let png: &[u8] = if enabled {
        include_bytes!("../assets/icon-on.png")
    } else {
        include_bytes!("../assets/icon-off.png")
    };
    let pixmap = tiny_skia::Pixmap::decode_png(png).expect("icône embarquée valide");
    let data = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    (pixmap.width(), pixmap.height(), data)
}
