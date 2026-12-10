#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use zem::backend::BackendService;
use zem::config::Config;

fn main() {
    let preview = std::env::args().any(|arg| arg == "--preview");
    let config = if preview {
        Config::preview_default()
    } else {
        match Config::load() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("\n{e}\n");
                std::process::exit(1);
            }
        }
    };

    let headless = std::env::args().any(|arg| arg == "--headless");
    let service = if preview {
        BackendService::disconnected()
    } else {
        BackendService::start(config.clone())
    };

    if headless {
        println!("Zem backend starting in headless mode…");
        loop {
            match service.event_rx.recv() {
                Ok(event) => println!("[event] {event:?}"),
                Err(_) => {
                    eprintln!("Backend channel closed, shutting down.");
                    break;
                }
            }
        }
        return;
    }

    zem::ui::run_app(config, service);
}
