// SPDX-License-Identifier: GPL-3.0-only
mod i18n;
mod logic;
mod panel;
mod settings;

/// `holas-applet --check`: each thing the applet relies on, ok or MISSING (first step of a bug report).
fn check() {
    let row = |what: &str, ok: bool| println!("{} {what}", if ok { "ok     " } else { "MISSING" });
    let bin = logic::daemon_bin();
    row(&format!("daemon {}", bin.display()), bin.exists());
    let state = std::fs::read_to_string(logic::run_dir().join("state")).ok();
    row(
        "daemon running (state file + lock held)",
        logic::parse_state(state.as_deref(), logic::daemon_alive()) != logic::State::Off,
    );
    row(
        "~/.config/holas/config.toml (optional)",
        logic::config_path().exists(),
    );
    row(
        "COSMIC custom shortcuts file",
        logic::shortcuts_path().exists(),
    );
}

fn main() -> cosmic::iced::Result {
    simple_logger::SimpleLogger::new()
        .with_level(log::LevelFilter::Info)
        .with_module_level("zbus", log::LevelFilter::Warn)
        .with_module_level("tracing", log::LevelFilter::Warn)
        .env()
        .init()
        .ok();
    if std::env::args().any(|a| a == "--check") {
        check();
        return Ok(());
    }
    i18n::init(&i18n::requested(&settings::ui_language()));
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--settings") {
        let window = cosmic::app::Settings::default()
            .size(cosmic::iced::Size::new(600.0, 720.0))
            .size_limits(
                cosmic::iced::Limits::NONE
                    .min_width(480.0)
                    .min_height(560.0),
            );
        let flags = settings::Flags {
            page: args.get(i + 1).cloned(),
        };
        return cosmic::app::run_single_instance::<settings::SettingsApp>(window, flags);
    }
    cosmic::applet::run::<panel::Applet>(())
}
