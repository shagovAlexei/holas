// SPDX-License-Identifier: GPL-3.0-only
//! The panel icon (live daemon state) and its popup, laid out like cosmic-lang-switch's.
use crate::fl;
use crate::logic::{self, Page, Settings, State};
use cosmic::app::{Core, Task};
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::platform_specific::shell::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::{Alignment, Length, Subscription, window::Id};
use cosmic::widget::{self, divider, icon};
use cosmic::{Application, Element};
use std::time::Duration;

pub const APP_ID: &str = "io.github.shagovAlexei.holas";

const IDLE: &[u8] = include_bytes!("../icons/idle-symbolic.svg");
const RECORDING: &[u8] = include_bytes!("../icons/recording.svg");
const RECORDING_DOT: &[u8] = include_bytes!("../icons/recording-dot.svg");
const BUSY: &[u8] = include_bytes!("../icons/busy.svg");
const DICT_EXAMPLE: &str = include_str!("../../dict.example.txt");

/// How often the state file is read; the recording dot blinks every `BLINK` ticks.
const TICK: Duration = Duration::from_millis(150);
const BLINK: u32 = 3;

#[derive(Clone, Debug)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    Tick,
    SetEnabled(bool),
    PasteLast,
    OpenDict,
    Open(Page),
    Done,
}

pub struct Applet {
    core: Core,
    popup: Option<Id>,
    state: State,
    settings: Settings,
    last: Option<String>,
    ticks: u32,
    /// Why the last change could not be saved (shown in the popup).
    error: Option<String>,
}

impl Applet {
    /// The icon needs only `state`; the menu's other files are read while it is open.
    fn refresh(&mut self) {
        let dir = logic::run_dir();
        let state = std::fs::read_to_string(dir.join("state")).ok();
        self.state = logic::parse_state(state.as_deref(), logic::daemon_alive());
        if self.popup.is_some() {
            self.refresh_menu();
        }
    }

    fn refresh_menu(&mut self) {
        self.last = std::fs::read_to_string(logic::run_dir().join("last.txt"))
            .ok()
            .filter(|t| !t.is_empty());
        if let Ok(text) = std::fs::read_to_string(logic::config_path())
            && let Ok(s) = logic::read_settings(&text)
        {
            self.settings = s;
        }
    }

    fn panel_icon(&self) -> icon::Handle {
        let bytes = match self.state {
            State::Recording if (self.ticks / BLINK).is_multiple_of(2) => RECORDING_DOT,
            State::Recording => RECORDING,
            State::Busy => BUSY,
            State::Idle | State::Off => IDLE,
        };
        let mut h = icon::from_svg_bytes(bytes);
        h.symbolic = matches!(self.state, State::Idle | State::Off);
        h
    }

    fn status(&self) -> String {
        match self.state {
            State::Idle => fl!("status-idle"),
            State::Recording => fl!("status-recording"),
            State::Busy => fl!("status-busy"),
            State::Off if !self.settings.enabled => fl!("status-off"),
            State::Off => fl!("daemon-missing"),
        }
    }
}

fn separator<'a>() -> Element<'a, Message> {
    let s = cosmic::theme::active().cosmic().spacing;
    padded_control(divider::horizontal::default())
        .padding([s.space_xxs, s.space_s])
        .into()
}

/// Starts a program detached from the applet.
pub fn launch(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    tokio::spawn(cosmic::process::spawn(cmd));
}

/// Keeps one daemon running. Every panel's applet runs this; the daemon's lock decides who
/// starts it. A daemon dies with the sandbox that started it, so another applet takes over.
async fn supervise() {
    loop {
        if !logic::daemon_alive() {
            let started = std::time::Instant::now();
            match tokio::process::Command::new(logic::daemon_bin())
                .status()
                .await
            {
                Ok(status) => log::warn!("daemon exited: {status}"),
                Err(e) => log::error!("starting the daemon: {e}"),
            }
            if started.elapsed() < Duration::from_secs(30) {
                // Dies at start: don't reload the model in a tight loop.
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

pub fn open_settings(page: Page) {
    let me = std::env::current_exe().unwrap_or_else(|_| "holas-applet".into());
    launch(me, &["--settings", page.as_arg()]);
}

/// Writes one key of the daemon's config.toml (it re-reads the file on change).
pub fn save_setting(key: &str, value: toml_edit::Value) -> Result<(), String> {
    logic::save_setting_at(&logic::config_path(), key, value)
}

pub fn open_dict() {
    let path = logic::dict_path();
    if !path.exists() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, DICT_EXAMPLE);
    }
    launch("xdg-open", &[&path.to_string_lossy()]);
}

impl Application for Applet {
    type Executor = cosmic::executor::multi::Executor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, (): ()) -> (Self, Task<Message>) {
        let mut applet = Self {
            core,
            popup: None,
            state: State::Off,
            settings: Settings::default(),
            last: None,
            ticks: 0,
            error: None,
        };
        applet.refresh();
        // Flatpak has no systemd service for the daemon: the applet runs it.
        let task = if logic::in_flatpak() {
            Task::perform(supervise(), |()| cosmic::action::app(Message::Done))
        } else {
            Task::none()
        };
        (applet, task)
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        cosmic::iced::time::every(TICK).map(|_| Message::Tick)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::TogglePopup => {
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
                let id = Id::unique();
                self.popup = Some(id);
                self.refresh_menu();
                let settings = self.core.applet.get_popup_settings(
                    self.core.main_window_id().unwrap(),
                    id,
                    None,
                    None,
                    None,
                );
                return get_popup(settings);
            }
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Tick => {
                self.ticks = self.ticks.wrapping_add(1);
                self.refresh();
            }
            Message::SetEnabled(on) => match save_setting("enabled", on.into()) {
                Ok(()) => {
                    self.settings.enabled = on;
                    self.error = None;
                }
                // The toggle stays where the daemon really is.
                Err(e) => self.error = Some(fl!("config-error", error = e)),
            },
            Message::PasteLast => {
                // Close the popup first so the paste lands in the window under it.
                let close = self.popup.take().map_or_else(Task::none, destroy_popup);
                let paste = Task::perform(
                    async {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        launch(logic::daemon_bin(), &["--paste-last"]);
                    },
                    |()| cosmic::action::app(Message::Done),
                );
                return Task::batch([close, paste]);
            }
            Message::OpenDict => {
                open_dict();
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
            }
            Message::Open(page) => {
                open_settings(page);
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
            }
            Message::Done => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let applet = &self.core.applet;
        let handle = self.panel_icon();
        let button = if handle.symbolic {
            applet.icon_button_from_handle(handle)
        } else {
            // Coloured states keep their own colours (a symbolic icon is recoloured by the theme).
            let (w, h) = applet.suggested_size(true);
            let icon = widget::icon(handle)
                .width(Length::Fixed(f32::from(w)))
                .height(Length::Fixed(f32::from(h)));
            applet.button_from_element(icon, true)
        };
        applet
            .autosize_window(button.on_press(Message::TogglePopup))
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        let mut list = widget::column::with_capacity(10).padding([8, 0]);
        list = list.push(padded_control(
            widget::row::with_capacity(2)
                .align_y(Alignment::Center)
                .push(widget::text::body(self.status()).width(Length::Fill))
                .push(widget::toggler(self.settings.enabled).on_toggle(Message::SetEnabled)),
        ));
        list = list.push(padded_control(widget::text::caption(fl!(
            "hold-hint",
            keys = self.settings.hotkey.clone()
        ))));
        if let Some(e) = &self.error {
            list = list.push(padded_control(widget::text::caption(e.as_str())));
        }
        list = list.push(separator());
        if let Some(last) = &self.last {
            let short: String = last.chars().take(40).collect();
            let short = if short.len() < last.len() {
                format!("{short}…")
            } else {
                short
            };
            list = list.push(
                menu_button(
                    widget::column::with_capacity(2)
                        .push(widget::text::body(fl!("paste-last")))
                        .push(widget::text::caption(short)),
                )
                .on_press(Message::PasteLast),
            );
        }
        list = list.push(
            menu_button(widget::text::body(fl!("open-dictionary"))).on_press(Message::OpenDict),
        );
        list = list.push(separator());
        let button = |name: &'static str, tip: String, page: Page| {
            widget::tooltip(
                widget::button::icon(icon::from_name(name)).on_press(Message::Open(page)),
                widget::text::body(tip),
                widget::tooltip::Position::Top,
            )
        };
        let s = cosmic::theme::active().cosmic().spacing;
        let row = widget::row::with_capacity(6)
            .spacing(s.space_l)
            .push(widget::Space::new().width(Length::Fill))
            .push(button(
                "emblem-system-symbolic",
                fl!("settings"),
                Page::General,
            ))
            .push(button("help-browser-symbolic", fl!("help"), Page::Help))
            .push(button("help-about-symbolic", fl!("about"), Page::About))
            .push(button(
                "emblem-favorite-symbolic",
                fl!("donate-title"),
                Page::Donate,
            ))
            .push(widget::Space::new().width(Length::Fill));
        list = list.push(padded_control(row));
        self.core.applet.popup_container(list).into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
