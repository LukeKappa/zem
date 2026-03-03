mod auth;
mod backend;
mod config;
mod ui;

use gpui::*;
use config::Config;
use backend::BackendService;
use ui::{AppState, ZemApp};

fn main() {
    // Load config (or create example and exit gracefully)
    let config = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("\n{e}\n");
            std::process::exit(1);
        }
    };

    let service = BackendService::start(config.clone());

    Application::new().run(move |app: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), app);
        let config_clone = config.clone();
        app.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Zem — Email Client".into()),
                    appears_transparent: false,
                    ..Default::default()
                }),
                ..Default::default()
            },
            {
                move |_window, cx| {
                    cx.new(move |cx| {
                        let state = AppState::new(service, config_clone);
                        ZemApp::new(state, cx)
                    })
                }
            },
        )
        .unwrap();
    });
}
