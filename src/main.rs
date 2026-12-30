#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod autostart;
mod components;
mod diagnostics;
mod dns;
mod elevation;
mod http;
mod i18n;
mod instance;
mod journal;
mod json_highlight;
mod management;
mod model;
mod ping;
mod processes;
mod settings;
mod share;
mod storage;
mod system_proxy;
mod theme;
mod traffic;
mod tray;
mod tunnel;
mod updater;
mod window_actions;

#[path = "tunnel_parser.rs"]
mod parser;

use gpui::{App, AppContext as _, QuitMode};

use app::FlareVpnApp;
use assets::Assets;

#[derive(Clone, Copy, Debug, Default)]
struct LaunchOptions {
    hidden: bool,
    connect: bool,
}

impl LaunchOptions {
    fn from_args() -> Self {
        let mut options = Self::default();
        for argument in std::env::args().skip(1) {
            match argument.as_str() {
                "--hidden" => options.hidden = true,
                "--elevated-connect" => options.connect = true,
                _ => {}
            }
        }
        options
    }
}

fn main() {
    settings::migrate_legacy_data_dir();
    diagnostics::install_panic_hook();
    if !instance::acquire() {
        return;
    }
    system_proxy::restore();
    let options = LaunchOptions::from_args();
    diagnostics::log_info(
        "app",
        &format!(
            "starting Flare VPN {} ({}/{}, hidden={}, connect={})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            options.hidden,
            options.connect
        ),
    );
    if settings::load().autostart {
        let _ = autostart::apply(true);
    }

    // gpui-kit re-exports the platform bootstrap that replaced
    // `Application::new()` in the snapshot releases.
    gpui_kit::application()
        .with_assets(Assets)
        .with_http_client(http::client())
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            // Layer init: wires the gpui-base input engine (key bindings,
            // focus, IME) used by the settings text fields.
            gpui_kit::init(cx);

            let view = cx.new(FlareVpnApp::new);
            view.update(cx, |app, cx| {
                app.set_launched_hidden(options.hidden);
                app.start_tray(cx);
            });
            if !options.hidden {
                FlareVpnApp::open_window(cx, view.clone());
                cx.activate(true);
            }
            if options.connect || view.read(cx).settings.auto_connect {
                view.update(cx, |app, cx| app.connect_on_launch(cx));
            }
        });
}
