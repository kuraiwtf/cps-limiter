//! Palette et styles inspirés du thème sombre de Discord.

use iced::widget::{button, container, slider, svg, toggler};
use iced::{Background, Border, Color, Theme, border, color};

pub const DARKEST: Color = color!(0x1e1f22);
pub const PANEL: Color = color!(0x232428);
pub const SIDEBAR: Color = color!(0x2b2d31);
pub const MAIN: Color = color!(0x313338);
pub const HOVER: Color = color!(0x35373c);
pub const SELECTED: Color = color!(0x404249);
pub const TRACK: Color = color!(0x4e5058);
pub const OFF: Color = color!(0x80848e);
pub const BLURPLE: Color = color!(0x5865f2);
#[cfg(target_os = "linux")]
pub const BLURPLE_DARK: Color = color!(0x4752c4);
pub const GREEN: Color = color!(0x23a55a);
pub const YELLOW: Color = color!(0xf0b232);
pub const RED: Color = color!(0xf23f43);
pub const HEADING: Color = color!(0xf2f3f5);
pub const TEXT: Color = color!(0xdbdee1);
pub const MUTED: Color = color!(0x949ba4);

pub fn filled(color: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        text_color: Some(TEXT),
        border: border::rounded(radius),
        ..Default::default()
    }
}

pub fn notice(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Color { a: 0.1, ..accent }.into()),
        text_color: Some(TEXT),
        border: Border {
            color: accent,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

fn flat(background: Option<Color>, text_color: Color, radius: f32) -> button::Style {
    button::Style {
        background: background.map(Background::Color),
        text_color,
        border: border::rounded(radius),
        ..Default::default()
    }
}

pub fn nav(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| match (selected, status) {
        (true, _) => flat(Some(SELECTED), HEADING, 4.0),
        (_, button::Status::Hovered | button::Status::Pressed) => flat(Some(HOVER), TEXT, 4.0),
        _ => flat(None, MUTED, 4.0),
    }
}

pub fn window_button(hover: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| match status {
        button::Status::Hovered | button::Status::Pressed => flat(Some(hover), HEADING, 0.0),
        _ => flat(None, MUTED, 0.0),
    }
}

/// Seul bouton d'action : l'autorisation udev.
#[cfg(target_os = "linux")]
pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Active => flat(Some(BLURPLE), Color::WHITE, 3.0),
        button::Status::Disabled => flat(Some(TRACK), MUTED, 3.0),
        _ => flat(Some(BLURPLE_DARK), Color::WHITE, 3.0),
    }
}

pub fn toggle(_: &Theme, status: toggler::Status) -> toggler::Style {
    let (toggler::Status::Active { is_toggled }
    | toggler::Status::Hovered { is_toggled }
    | toggler::Status::Disabled { is_toggled }) = status;
    toggler::Style {
        background: if is_toggled { GREEN } else { OFF }.into(),
        background_border_width: 0.0,
        background_border_color: Color::TRANSPARENT,
        foreground: Color::WHITE.into(),
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: None,
        border_radius: None,
        padding_ratio: 0.14,
    }
}

pub fn slide(active: bool) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, _| slider::Style {
        rail: slider::Rail {
            backgrounds: (if active { BLURPLE } else { OFF }.into(), TRACK.into()),
            width: 8.0,
            border: border::rounded(4),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Rectangle {
                width: 10,
                border_radius: 3.0.into(),
            },
            background: if active { Color::WHITE } else { MUTED }.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

pub fn tint(color: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |_, _| svg::Style { color: Some(color) }
}
