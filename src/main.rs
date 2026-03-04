use zem::config::Config;
use zem::backend::BackendService;

fn main() {
    let config = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("\n{e}\n");
            std::process::exit(1);
        }
    };

    println!("Zem backend starting…");
    let service = BackendService::start(config);

    // Print events to stdout for now (headless mode)
    loop {
        match service.event_rx.recv() {
            Ok(event) => {
                println!("[event] {:?}", event);
            }
            Err(_) => {
                eprintln!("Backend channel closed, shutting down.");
                break;
            }
        }
    }
}
