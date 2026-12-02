// SPDX-License-Identifier: GPL-3.0-only
//! The settings window: `holas-applet --settings [page]` (one instance; laid out like
//! cosmic-lang-switch's settings window).
use crate::fl;
use crate::logic::{self, HotkeyError, Page, Settings, Swallow};
use crate::panel::{APP_ID, open_dict, save_setting};
use cosmic::app::{Core, Task};
use cosmic::iced::{Length, Subscription};
use cosmic::widget::{self, settings, text_editor};
use cosmic::{Application, ApplicationExt, Element};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct Flags {
    pub page: Option<String>,
}

impl cosmic::app::CosmicFlags for Flags {
    type SubCommand = String;
    type Args = Vec<String>;
}

/// No hyphens: single-instance mode turns this into a D-Bus name and object path.
pub const SETTINGS_ID: &str = "io.github.shagovAlexei.Holas.Settings";

/// Stripe Payment Link «holas — Donate» (account «Shagov Alexei Donate»): no server needed.
pub const DONATE_URL: &str = "https://donate.stripe.com/7sY3cw6x7fJn4fg2J967S07";

/// Models offered in the dropdown (onnx-asr names); the first is the default.
const MODELS: [&str; 3] = [
    "gigaam-v3-e2e-rnnt",
    "gigaam-v3-e2e-ctc",
    "nemo-parakeet-tdt-0.6b-v3",
];
const MIN_DURATIONS: [f64; 4] = [0.2, 0.3, 0.5, 1.0];
/// Values of `ui_language` in config.toml, in the dropdown's order ("" = the desktop's).
const LANGUAGES: [&str; 3] = ["", "en", "ru"];
/// The daemon gives up a capture after 10 s; we wait a little longer for its answer.
const CAPTURE_WAIT: Duration = Duration::from_secs(11);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Dictation,
    Paste,
}

#[derive(Clone, Debug)]
pub enum Message {
    Tab(widget::segmented_button::Entity),
    Capture(Slot),
    Poll,
    SetModel(usize),
    SetMinDuration(usize),
    SetSounds(bool),
    SetPostprocessEnabled(bool),
    SetPostprocess(String),
    SetLanguage(usize),
    DictEdit(text_editor::Action),
    DictSave,
    DictOpen,
    ShowAbout,
    CloseAbout,
    OpenUrl(String),
}

pub struct SettingsApp {
    core: Core,
    settings: Settings,
    language: String,
    tabs: widget::segmented_button::SingleSelectModel,
    capturing: Option<(Slot, Instant)>,
    hint: Option<String>,
    dict: text_editor::Content,
    dict_saved: bool,
    about: widget::about::About,
    models: Vec<String>,
    durations: Vec<String>,
    languages: Vec<String>,
}

fn tabs(active: Page) -> widget::segmented_button::SingleSelectModel {
    let mut model = widget::segmented_button::ModelBuilder::default()
        .insert(|b| b.text(fl!("tab-general")).data(Page::General))
        .insert(|b| b.text(fl!("tab-dictionary")).data(Page::Dictionary))
        .insert(|b| b.text(fl!("tab-help")).data(Page::Help))
        .build();
    let pos = match active {
        Page::Dictionary => 1,
        Page::Help => 2,
        _ => 0,
    };
    model.activate_position(pos);
    model
}

fn about() -> widget::about::About {
    widget::about::About::default()
        .name("holas")
        .icon(widget::icon::from_name(APP_ID).handle())
        .version(env!("CARGO_PKG_VERSION"))
        .author("Shagov Alexei")
        .comments(fl!("about-comments"))
        .license("GPL-3.0-only")
        .license_url("https://www.gnu.org/licenses/gpl-3.0.html")
        .links([(
            fl!("about-gigaam"),
            "https://github.com/salute-developers/GigaAM".to_string(),
        )])
}

fn donate() -> Element<'static, Message> {
    widget::column::with_capacity(3)
        .spacing(8)
        .align_x(cosmic::iced::Alignment::Center)
        .width(Length::Fill)
        .push(widget::text::heading(fl!("donate-title")))
        .push(widget::text::body(fl!("donate-text")))
        .push(
            widget::button::suggested(fl!("donate-title"))
                .on_press(Message::OpenUrl(DONATE_URL.to_string())),
        )
        .into()
}

fn read_dict() -> String {
    std::fs::read_to_string(logic::dict_path()).unwrap_or_default()
}

/// `ui_language` from config.toml ("" = follow the desktop).
pub fn ui_language() -> String {
    std::fs::read_to_string(logic::config_path())
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| t.get("ui_language")?.as_str().map(String::from))
        .unwrap_or_default()
}

fn run_dir_file(name: &str) -> std::path::PathBuf {
    logic::run_dir().join(name)
}

impl SettingsApp {
    fn page(&self) -> Page {
        self.tabs
            .active_data::<Page>()
            .copied()
            .unwrap_or(Page::General)
    }

    fn labels(&mut self) {
        self.tabs = tabs(self.page());
        self.about = about();
        self.languages = vec![fl!("language-system"), "English".into(), "Русский".into()];
    }

    fn save(&mut self, key: &str, value: toml_edit::Value) {
        match save_setting(key, value) {
            Ok(()) => self.hint = None,
            Err(e) => self.hint = Some(fl!("config-error", error = e)),
        }
        if let Ok(text) = std::fs::read_to_string(logic::config_path())
            && let Ok(s) = logic::read_settings(&text)
        {
            self.settings = s;
        }
    }

    /// The daemon answered a capture with `combo` ("" = cancelled or timed out).
    fn captured(&mut self, slot: Slot, combo: String) {
        if combo.is_empty() {
            self.hint = None;
            return;
        }
        if slot == Slot::Paste {
            self.save("paste_keys", combo.into());
            return;
        }
        // The dictation combo also moves our COSMIC "swallow" shortcut, so a held Space
        // stays out of the apps. Both files are computed first, then written: a broken config
        // or a combo another shortcut (custom or system default) uses changes nothing.
        let read = |p: &std::path::Path| logic::read_or_empty(p);
        let custom_path = logic::shortcuts_path();
        let texts = read(&logic::config_path()).and_then(|config| {
            let custom = read(&custom_path)?;
            let custom = if custom.trim().is_empty() {
                "{\n}\n".to_string()
            } else {
                custom
            };
            Ok((config, custom, read(&logic::defaults_path())?))
        });
        let (config, custom, defaults) = match texts {
            Ok(t) => t,
            Err(e) => {
                self.hint = Some(fl!("config-error", error = e));
                return;
            }
        };
        match logic::plan_hotkey_change(&config, &custom, &defaults, &combo) {
            Ok((config, custom)) => {
                let written = logic::write_atomic(&logic::config_path(), &config)
                    .and_then(|()| logic::write_atomic(&custom_path, &custom));
                self.hint = written.err().map(|e| fl!("config-error", error = e));
                self.settings.hotkey = combo;
            }
            Err(HotkeyError::Config(e)) => self.hint = Some(fl!("config-error", error = e)),
            Err(HotkeyError::Shortcut(Swallow::Taken(who))) => {
                self.hint = Some(fl!("hotkey-taken", who = who));
            }
            Err(HotkeyError::Shortcut(Swallow::Unsupported)) => {
                self.hint = Some(fl!("hotkey-unsupported"));
            }
        }
    }

    fn hotkey_item(&self, title: String, slot: Slot, now: &str) -> Element<'_, Message> {
        let waiting = self.capturing.is_some_and(|(s, _)| s == slot);
        let shown = if waiting {
            fl!("press-keys")
        } else {
            now.to_string()
        };
        let mut button = widget::button::standard(fl!("change"));
        if self.capturing.is_none() {
            button = button.on_press(Message::Capture(slot));
        }
        settings::item_row(vec![
            widget::text::body(title).width(Length::Fill).into(),
            widget::text::body(shown).font(cosmic::font::mono()).into(),
            button.into(),
        ])
        .into()
    }

    fn general(&self) -> Vec<Element<'_, Message>> {
        let s = &self.settings;
        let mut keys = settings::section()
            .title(fl!("section-keys"))
            .add(self.hotkey_item(fl!("hotkey-dictation"), Slot::Dictation, &s.hotkey))
            .add(self.hotkey_item(fl!("hotkey-paste"), Slot::Paste, &s.paste_keys));
        if let Some(h) = &self.hint {
            keys = keys.add(settings::item_row(vec![
                widget::text::caption(h.as_str()).into(),
            ]));
        }
        let model = MODELS.iter().position(|m| *m == s.model);
        let duration = MIN_DURATIONS
            .iter()
            .position(|d| (d - s.min_duration).abs() < 1e-6);
        let recognition = settings::section()
            .title(fl!("section-recognition"))
            .add(settings::item(
                fl!("model"),
                widget::dropdown(&self.models, model, Message::SetModel),
            ))
            .add(settings::item_row(vec![
                widget::text::caption(fl!("model-download")).into(),
            ]))
            .add(settings::item(
                fl!("min-duration"),
                widget::dropdown(&self.durations, duration, Message::SetMinDuration),
            ))
            .add(settings::item(
                fl!("postprocess"),
                widget::toggler(s.postprocess_enabled).on_toggle(Message::SetPostprocessEnabled),
            ))
            .add(settings::item_row(vec![
                widget::text_input(fl!("postprocess-placeholder"), s.postprocess.as_str())
                    .on_input(Message::SetPostprocess)
                    .width(Length::Fill)
                    .into(),
            ]))
            .add(settings::item_row(vec![
                widget::text::caption(fl!("postprocess-hint")).into(),
            ]));
        let general = settings::section()
            .title(fl!("section-general"))
            .add(settings::item(
                fl!("language"),
                widget::dropdown(
                    &self.languages,
                    LANGUAGES.iter().position(|l| *l == self.language),
                    Message::SetLanguage,
                ),
            ))
            .add(settings::item(
                fl!("sounds"),
                widget::toggler(s.sounds).on_toggle(Message::SetSounds),
            ));
        let link = |text: String, icon: &'static str, msg: Message| {
            settings::section().add(
                widget::button::custom(settings::item_row(vec![
                    widget::text::body(text).width(Length::Fill).into(),
                    widget::icon::from_name(icon).size(16).into(),
                ]))
                .class(cosmic::theme::Button::Text)
                .width(Length::Fill)
                .on_press(msg),
            )
        };
        vec![
            keys.into(),
            recognition.into(),
            general.into(),
            link(
                fl!("donate-title"),
                "emblem-favorite-symbolic",
                Message::OpenUrl(DONATE_URL.to_string()),
            )
            .into(),
            link(fl!("about"), "go-next-symbolic", Message::ShowAbout).into(),
        ]
    }

    fn dictionary(&self) -> Vec<Element<'_, Message>> {
        let editor = text_editor::TextEditor::new(&self.dict)
            .on_action(Message::DictEdit)
            .font(cosmic::font::mono())
            .height(Length::Fixed(360.0));
        let mut save = widget::button::suggested(fl!("save"));
        if !self.dict_saved {
            save = save.on_press(Message::DictSave);
        }
        vec![
            widget::text::body(fl!("dictionary-intro")).into(),
            editor.into(),
            widget::row::with_capacity(3)
                .spacing(8)
                .push(widget::Space::new().width(Length::Fill))
                .push(widget::button::standard(fl!("open-in-editor")).on_press(Message::DictOpen))
                .push(save)
                .into(),
        ]
    }

    fn help(&self) -> Vec<Element<'_, Message>> {
        let section = |title: String, body: String| -> Element<'_, Message> {
            settings::section()
                .title(title)
                .add(settings::item_row(vec![widget::text::body(body).into()]))
                .into()
        };
        vec![
            section(
                fl!("help-dictate-title"),
                fl!("help-dictate", keys = self.settings.hotkey.clone()),
            ),
            section(fl!("help-dict-title"), fl!("help-dict")),
            section(fl!("help-postprocess-title"), fl!("help-postprocess")),
            section(fl!("help-swallow-title"), fl!("help-swallow")),
            section(fl!("help-logs-title"), fl!("help-logs")),
        ]
    }
}

impl Application for SettingsApp {
    type Executor = cosmic::executor::multi::Executor;
    type Flags = Flags;
    type Message = Message;
    const APP_ID: &'static str = SETTINGS_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, flags: Flags) -> (Self, Task<Message>) {
        let page = Page::from_arg(flags.page.as_deref().unwrap_or(""));
        let settings = std::fs::read_to_string(logic::config_path())
            .ok()
            .and_then(|t| logic::read_settings(&t).ok())
            .unwrap_or_default();
        let mut app = Self {
            core,
            settings,
            language: ui_language(),
            tabs: tabs(page),
            capturing: None,
            hint: None,
            dict: text_editor::Content::with_text(&read_dict()),
            dict_saved: true,
            about: about(),
            models: MODELS.iter().map(|m| (*m).to_string()).collect(),
            durations: MIN_DURATIONS.iter().map(|d| format!("{d} s")).collect(),
            languages: Vec::new(),
        };
        app.labels();
        // About and Donate open in the side drawer (both are in it).
        app.core.window.show_context = matches!(page, Page::About | Page::Donate);
        app.set_header_title(fl!("settings-title"));
        let task = match app.core.main_window_id() {
            Some(id) => app.set_window_title(fl!("settings-title"), id),
            None => Task::none(),
        };
        (app, task)
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.capturing.is_some() {
            cosmic::iced::time::every(Duration::from_millis(150)).map(|_| Message::Poll)
        } else {
            Subscription::none()
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tab(id) => self.tabs.activate(id),
            Message::Capture(slot) => {
                let _ = std::fs::remove_file(run_dir_file("captured"));
                let dir = logic::run_dir();
                if std::fs::create_dir_all(&dir).is_ok()
                    && std::fs::write(dir.join("request"), "capture").is_ok()
                {
                    self.capturing = Some((slot, Instant::now()));
                    self.hint = Some(fl!("press-keys-hint"));
                } else {
                    self.hint = Some(fl!("daemon-missing"));
                }
            }
            Message::Poll => {
                if let Some((slot, since)) = self.capturing {
                    if let Ok(combo) = std::fs::read_to_string(run_dir_file("captured")) {
                        let _ = std::fs::remove_file(run_dir_file("captured"));
                        self.capturing = None;
                        self.captured(slot, combo.trim().to_string());
                    } else if since.elapsed() > CAPTURE_WAIT {
                        let _ = std::fs::remove_file(run_dir_file("request"));
                        self.capturing = None;
                        self.hint = Some(fl!("daemon-missing"));
                    }
                }
            }
            Message::SetModel(i) => self.save("model", MODELS[i].into()),
            Message::SetMinDuration(i) => self.save("min_duration", MIN_DURATIONS[i].into()),
            Message::SetSounds(on) => self.save("sounds", on.into()),
            Message::SetPostprocessEnabled(on) => self.save("postprocess_enabled", on.into()),
            Message::SetPostprocess(cmd) => self.save("postprocess", cmd.into()),
            Message::SetLanguage(i) => {
                self.language = LANGUAGES[i].to_string();
                self.save("ui_language", self.language.clone().into());
                crate::i18n::init(&crate::i18n::requested(&self.language));
                self.labels();
                if let Some(id) = self.core.main_window_id() {
                    self.set_header_title(fl!("settings-title"));
                    return self.set_window_title(fl!("settings-title"), id);
                }
            }
            Message::DictEdit(action) => {
                if action.is_edit() {
                    self.dict_saved = false;
                }
                self.dict.perform(action);
            }
            Message::DictSave => {
                match logic::write_atomic(&logic::dict_path(), &self.dict.text()) {
                    Ok(()) => self.dict_saved = true,
                    Err(e) => self.hint = Some(fl!("config-error", error = e)),
                }
            }
            Message::DictOpen => {
                open_dict();
            }
            Message::ShowAbout => self.core.window.show_context = true,
            Message::CloseAbout => self.core.window.show_context = false,
            Message::OpenUrl(url) => {
                crate::panel::launch("xdg-open", &[url.as_str()]);
            }
        }
        Task::none()
    }

    fn context_drawer(&self) -> Option<cosmic::app::context_drawer::ContextDrawer<'_, Message>> {
        self.core.window.show_context.then(|| {
            let content = widget::column::with_children(vec![
                donate(),
                widget::about(&self.about, |url| Message::OpenUrl(url.to_string())),
            ])
            .spacing(24);
            cosmic::app::context_drawer::context_drawer(content, Message::CloseAbout)
                .title(fl!("about"))
        })
    }

    fn view(&self) -> Element<'_, Message> {
        let mut sections: Vec<Element<'_, Message>> = vec![
            widget::segmented_control::horizontal(&self.tabs)
                .on_activate(Message::Tab)
                .into(),
        ];
        sections.extend(match self.page() {
            Page::Dictionary => self.dictionary(),
            Page::Help => self.help(),
            _ => self.general(),
        });
        widget::scrollable(settings::view_column(sections).padding([8, 16])).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_id_is_a_valid_dbus_name() {
        // single-instance mode exits if the id isn't a valid D-Bus name / object path.
        assert!(!SETTINGS_ID.contains('-'));
        assert!(SETTINGS_ID.split('.').all(|p| !p.is_empty()
            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !p.starts_with(|c: char| c.is_ascii_digit())));
    }
}
