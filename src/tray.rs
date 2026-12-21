//! Zone de notification : partie commune aux plateformes.

pub use crate::sys::tray::{Handle, spawn};

/// Demandes venant de l'extérieur de la fenêtre.
#[derive(Debug, Clone, Copy)]
pub enum Signal {
    Show,
    Toggle,
    Quit,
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
