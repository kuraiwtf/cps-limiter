use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::font::Weight;
use iced::futures::StreamExt;
use iced::futures::channel::mpsc::UnboundedReceiver;
use iced::widget::{
    Space, button, column, container, mouse_area, row, scrollable, slider, svg, text, toggler,
};
use iced::{Alignment, Color, Element, Fill, Font, Size, Subscription, Task, Theme, window};

use crate::config::{ButtonConfig, Config, MAX_CPS, MIN_CPS};
use crate::engine::{Engine, Problem};
use crate::platform;
use crate::style::*;
use crate::tray::{self, Signal, icon_rgba};

/// Installée sur la plupart des bureaux Linux, embarquée sous Windows.
pub const FONT: Font = Font::with_name("Noto Sans");
const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..FONT
};
const BOLD: Font = Font {
    weight: Weight::Bold,
    ..FONT
};

/// File des signaux du tray, récupérée une seule fois par l'abonnement.
pub static SIGNALS: Mutex<Option<UnboundedReceiver<Signal>>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    Limiter,
    Settings,
}

#[derive(Debug, Clone, Copy)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone)]
pub enum Message {
    Signal(Signal),
    CloseRequested(window::Id),
    Tick,
    Page(Page),
    Enabled(bool),
    ButtonEnabled(Side, bool),
    Limit(Side, u32),
    Save,
    Autostart(bool),
    #[cfg(target_os = "linux")]
    InstallRule,
    #[cfg(target_os = "linux")]
    RuleInstalled(Result<(), String>),
    Drag,
    Minimize,
    Close,
}

pub struct App {
    config: Config,
    engine: Arc<Engine>,
    tray: Option<tray::Handle>,
    window: Option<window::Id>,
    page: Page,
    autostart: bool,
    #[cfg(target_os = "linux")]
    installing: bool,
    error: Option<String>,
}

impl App {
    pub fn new(
        config: Config,
        engine: Arc<Engine>,
        tray: Option<tray::Handle>,
        hidden: bool,
    ) -> (Self, Task<Message>) {
        let mut app = Self {
            config,
            engine,
            tray,
            window: None,
            page: Page::Limiter,
            autostart: platform::autostart_enabled(),
            #[cfg(target_os = "linux")]
            installing: false,
            error: None,
        };
        // Sans tray, une fenêtre cachée serait inaccessible.
        let task = if hidden && app.tray.is_some() {
            Task::none()
        } else {
            app.open()
        };
        (app, task)
    }

    fn open(&mut self) -> Task<Message> {
        let (width, height, rgba) = icon_rgba(true);
        let (id, task) = window::open(window::Settings {
            size: Size::new(760.0, 560.0),
            resizable: false,
            decorations: false,
            // `close` tient `self.window` à jour : iced n'annonce pas la fermeture
            // de la dernière fenêtre.
            exit_on_close_request: false,
            icon: window::icon::from_rgba(rgba, width, height).ok(),
            #[cfg(target_os = "linux")]
            platform_specific: window::settings::PlatformSpecific {
                application_id: "cps-limiter".into(),
                ..Default::default()
            },
            // Coins arrondis et ombre de Windows 11, malgré l'absence de bordure.
            #[cfg(windows)]
            platform_specific: window::settings::PlatformSpecific {
                corner_preference: window::settings::platform::CornerPreference::Round,
                undecorated_shadow: true,
                ..Default::default()
            },
            ..Default::default()
        });
        self.window = Some(id);
        task.discard()
    }

    /// Wayland interdit à une application de se remettre au premier plan ou de
    /// se restaurer : rouvrir la fenêtre est le seul moyen fiable.
    fn show(&mut self) -> Task<Message> {
        match self.window.take() {
            Some(old) => Task::batch([self.open(), window::close(old)]),
            None => self.open(),
        }
    }

    /// Ferme la fenêtre ; l'application continue dans le tray s'il existe.
    fn close(&mut self) -> Task<Message> {
        match self.window.take() {
            Some(_) if self.tray.is_none() => iced::exit(),
            Some(id) => window::close(id),
            None => Task::none(),
        }
    }

    fn button(&mut self, side: Side) -> &mut ButtonConfig {
        match side {
            Side::Left => &mut self.config.left,
            Side::Right => &mut self.config.right,
        }
    }

    fn commit(&mut self) {
        self.engine.apply(&self.config);
        if let Some(tray) = &self.tray {
            let enabled = self.config.enabled;
            tray.set_enabled(enabled);
        }
        self.save();
    }

    fn save(&mut self) {
        self.error = self
            .config
            .save()
            .err()
            .map(|e| format!("Impossible d'enregistrer la configuration : {e}"));
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Signal(Signal::Show) => return self.show(),
            Message::Signal(Signal::Toggle) => {
                self.config.enabled = !self.config.enabled;
                self.commit();
            }
            Message::Signal(Signal::Quit) => {
                // Retire l'icône tout de suite, sans attendre la fin du processus.
                self.tray = None;
                return iced::exit();
            }
            Message::Tick => {}
            Message::CloseRequested(id) => {
                if self.window == Some(id) {
                    return self.close();
                }
            }
            Message::Page(page) => self.page = page,
            Message::Enabled(enabled) => {
                self.config.enabled = enabled;
                self.commit();
            }
            Message::ButtonEnabled(side, enabled) => {
                self.button(side).enabled = enabled;
                self.commit();
            }
            Message::Limit(side, limit) => {
                self.button(side).limit = limit;
                self.engine.apply(&self.config);
            }
            Message::Save => self.save(),
            Message::Autostart(enabled) => {
                self.error = platform::set_autostart(enabled)
                    .err()
                    .map(|e| format!("Démarrage automatique : {e}"));
                self.autostart = platform::autostart_enabled();
            }
            #[cfg(target_os = "linux")]
            Message::InstallRule => {
                self.installing = true;
                return Task::perform(
                    async {
                        tokio::task::spawn_blocking(platform::install_udev_rule)
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::RuleInstalled,
                );
            }
            #[cfg(target_os = "linux")]
            Message::RuleInstalled(result) => {
                self.installing = false;
                self.error = result.err();
                self.engine.rescan();
            }
            Message::Drag => return self.window.map_or_else(Task::none, window::drag),
            Message::Minimize => {
                return self
                    .window
                    .map_or_else(Task::none, |id| window::minimize(id, true));
            }
            Message::Close => return self.close(),
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            Subscription::run(|| {
                let rx = SIGNALS.lock().unwrap_or_else(|e| e.into_inner()).take();
                iced::futures::stream::iter(rx).flatten()
            })
            .map(Message::Signal),
            window::close_requests().map(Message::CloseRequested),
        ];
        // Rien à rafraîchir quand la fenêtre est fermée.
        if self.window.is_some() {
            subs.push(iced::time::every(Duration::from_millis(100)).map(|_| Message::Tick));
        }
        Subscription::batch(subs)
    }

    pub fn view(&self, _: window::Id) -> Element<'_, Message> {
        let page = match self.page {
            Page::Limiter => self.limiter_page(),
            Page::Settings => self.settings_page(),
        };
        let mut content = column![].spacing(12);
        if self.config.enabled
            && let Some(problem) = self.engine.problem()
        {
            content = content.push(self.problem(problem));
        }
        if let Some(error) = &self.error {
            content = content.push(banner(RED, text(error.as_str()).size(14).into()));
        }
        let main = container(scrollable(
            container(content.push(page)).padding([20, 24]).width(Fill),
        ))
        .style(filled(MAIN, 0.0))
        .width(Fill)
        .height(Fill);
        column![title_bar(), row![self.sidebar(), main]].into()
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let nav_item = |label, icon: &'static [u8], page| {
            let selected = self.page == page;
            let color = if selected { HEADING } else { MUTED };
            button(
                row![
                    glyph(icon, 20.0, color),
                    text(label).size(15).font(SEMIBOLD)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Fill)
            .padding([8, 10])
            .style(nav(selected))
            .on_press(Message::Page(page))
        };
        let logo: &'static [u8] = if self.config.enabled {
            include_bytes!("../assets/icon-on.svg")
        } else {
            include_bytes!("../assets/icon-off.svg")
        };
        let (dot, status) = match (self.config.enabled, self.engine.devices().is_empty()) {
            (false, _) => (OFF, "Inactif"),
            (true, true) => (YELLOW, "En attente"),
            (true, false) => (GREEN, "Actif"),
        };
        let status = container(
            row![
                svg(svg::Handle::from_memory(logo)).width(34).height(34),
                column![
                    text("Limiteur").size(14).font(SEMIBOLD).color(HEADING),
                    row![
                        container(Space::new().width(8).height(8)).style(filled(dot, 4.0)),
                        text(status).size(12).color(MUTED),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                ],
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding(10)
        .width(Fill)
        .style(filled(PANEL, 0.0));

        container(column![
            column![
                section("Menu"),
                nav_item(
                    "Limiteur",
                    include_bytes!("../assets/nav-mouse.svg"),
                    Page::Limiter
                ),
                nav_item(
                    "Paramètres",
                    include_bytes!("../assets/nav-settings.svg"),
                    Page::Settings
                ),
            ]
            .spacing(4)
            .padding([16, 8]),
            Space::new().height(Fill),
            status,
        ])
        .width(200)
        .height(Fill)
        .style(filled(SIDEBAR, 0.0))
        .into()
    }

    fn limiter_page(&self) -> Element<'_, Message> {
        let [left, right] = self.engine.rates();
        column![
            heading("Limiteur de CPS"),
            card(setting(
                "Activer le limiteur",
                "Les clics au-delà du seuil sont ignorés.",
                self.config.enabled,
                Message::Enabled,
            )),
            self.button_card("Clic gauche", Side::Left, &self.config.left, left),
            self.button_card("Clic droit", Side::Right, &self.config.right, right),
        ]
        .spacing(12)
        .into()
    }

    fn button_card<'a>(
        &'a self,
        title: &'a str,
        side: Side,
        config: &'a ButtonConfig,
        (received, sent): (usize, usize),
    ) -> Element<'a, Message> {
        let active = self.config.enabled && config.enabled;
        let stat = |label, value: usize, color: Color| {
            let value = if self.config.enabled {
                value.to_string()
            } else {
                "–".into()
            };
            row![
                text(value)
                    .size(15)
                    .font(BOLD)
                    .color(if self.config.enabled { color } else { MUTED }),
                text(label).size(13).color(MUTED),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        };
        let blocked = received.saturating_sub(sent);
        card(
            column![
                row![
                    text(title)
                        .size(16)
                        .font(SEMIBOLD)
                        .color(HEADING)
                        .width(Fill),
                    toggler(config.enabled)
                        .size(24)
                        .style(toggle)
                        .on_toggle(move |on| Message::ButtonEnabled(side, on)),
                ]
                .align_y(Alignment::Center),
                row![
                    slider(MIN_CPS..=MAX_CPS, config.limit, move |v| Message::Limit(
                        side, v
                    ))
                    .on_release(Message::Save)
                    .height(22)
                    .style(slide(active)),
                    row![
                        text(config.limit).size(24).font(BOLD).color(if active {
                            HEADING
                        } else {
                            MUTED
                        }),
                        text("CPS").size(12).font(SEMIBOLD).color(MUTED),
                    ]
                    .spacing(6)
                    .width(76)
                    .align_y(Alignment::Center),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
                row![
                    stat("reçus/s", received, TEXT),
                    stat("transmis/s", sent, GREEN),
                    stat("bloqués/s", blocked, if blocked > 0 { RED } else { TEXT }),
                ]
                .spacing(24),
            ]
            .spacing(8)
            .into(),
        )
    }

    fn settings_page(&self) -> Element<'_, Message> {
        let devices = self.engine.devices();
        let list: Element<_> = if devices.is_empty() {
            let hint = if self.config.enabled {
                "Aucune souris prise en charge pour le moment."
            } else {
                "Activez le limiteur pour détecter vos souris."
            };
            text(hint).size(14).color(MUTED).into()
        } else {
            column(devices.into_iter().map(|name| {
                row![
                    glyph(include_bytes!("../assets/nav-mouse.svg"), 18.0, GREEN),
                    text(name).size(14),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
            }))
            .spacing(8)
            .into()
        };
        column![
            heading("Paramètres"),
            card(setting(
                "Lancer au démarrage",
                "Démarre avec la session, directement dans la zone de notification.",
                self.autostart,
                Message::Autostart,
            )),
            Space::new().height(4),
            section("Souris contrôlées"),
            card(list),
        ]
        .spacing(12)
        .into()
    }

    fn problem(&self, problem: Problem) -> Element<'_, Message> {
        match problem {
            #[cfg(target_os = "linux")]
            Problem::Permission => banner(
                YELLOW,
                row![
                    column![
                        text("Autorisation requise").size(15).font(SEMIBOLD).color(HEADING),
                        text("L'accès à la souris nécessite l'ajout d'une règle udev (une seule fois).")
                            .size(13),
                    ]
                    .spacing(2)
                    .width(Fill),
                    button(
                        text(if self.installing { "En cours…" } else { "Autoriser" })
                            .size(14)
                            .font(SEMIBOLD)
                    )
                    .padding([8, 16])
                    .style(primary)
                    .on_press_maybe((!self.installing).then_some(Message::InstallRule)),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .into(),
            ),
            Problem::NoMouse => banner(YELLOW, text("Aucune souris détectée.").size(14).into()),
            Problem::Other(e) => banner(RED, text(e).size(14).into()),
        }
    }
}

fn title_bar<'a>() -> Element<'a, Message> {
    let control = |icon: &'static [u8], hover, message| {
        button(container(glyph(icon, 12.0, TEXT)).center(Fill))
            .width(40)
            .height(Fill)
            .padding(0)
            .style(window_button(hover))
            .on_press(message)
    };
    container(row![
        mouse_area(
            container(text("CPS Limiter").size(12).font(BOLD).color(MUTED))
                .padding([0, 12])
                .center_y(Fill)
                .width(Fill),
        )
        .on_press(Message::Drag),
        control(
            include_bytes!("../assets/minimize.svg"),
            HOVER,
            Message::Minimize
        ),
        control(include_bytes!("../assets/close.svg"), RED, Message::Close),
    ])
    .height(28)
    .style(filled(DARKEST, 0.0))
    .into()
}

fn glyph<'a>(bytes: &'static [u8], size: f32, color: Color) -> Element<'a, Message> {
    svg(svg::Handle::from_memory(bytes))
        .width(size)
        .height(size)
        .style(tint(color))
        .into()
}

fn heading<'a>(label: &'a str) -> Element<'a, Message> {
    text(label).size(20).font(BOLD).color(HEADING).into()
}

fn section<'a>(label: &'a str) -> Element<'a, Message> {
    container(text(label.to_uppercase()).size(12).font(BOLD).color(MUTED))
        .padding([2, 10])
        .into()
}

fn card(content: Element<'_, Message>) -> Element<'_, Message> {
    container(content)
        .padding(16)
        .width(Fill)
        .style(filled(SIDEBAR, 8.0))
        .into()
}

fn banner(accent: Color, content: Element<'_, Message>) -> Element<'_, Message> {
    container(content)
        .padding([12, 16])
        .width(Fill)
        .style(notice(accent))
        .into()
}

fn setting<'a>(
    title: &'a str,
    description: &'a str,
    value: bool,
    on_toggle: fn(bool) -> Message,
) -> Element<'a, Message> {
    row![
        column![
            text(title).size(16).font(SEMIBOLD).color(HEADING),
            text(description).size(13).color(MUTED),
        ]
        .spacing(2)
        .width(Fill),
        toggler(value).size(24).style(toggle).on_toggle(on_toggle),
    ]
    .spacing(16)
    .align_y(Alignment::Center)
    .into()
}

pub fn theme(_: &App, _: window::Id) -> Theme {
    Theme::Dark
}
