mod app;
mod assets;
mod components;
mod dns;
mod elevation;
mod http;
mod i18n;
mod model;
mod ping;
mod processes;
mod settings;
mod storage;
mod theme;
mod tray;
mod tunnel;
mod window_actions;

#[path = "tunnel_parser.rs"]
mod parser;

use gpui::{App, AppContext as _, QuitMode};

use app::FlareVpnApp;
use assets::Assets;

fn main() {
    // gpui-kit re-exports the platform bootstrap that replaced
    // `Application::new()` in the snapshot releases.
    gpui_kit::application()
        .with_assets(Assets)
        .with_http_client(http::client())
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx: &mut App| {
            // Layer init: wires the gpui-base input engine (key bindings,
            // focus, IME) used by the settings text fields.
            gpui_kit::init(cx);

            let view = cx.new(FlareVpnApp::new);
            view.update(cx, |app, cx| app.start_tray(cx));
            FlareVpnApp::open_window(cx, view);
            cx.activate(true);
        });
}
