pub mod cache;
pub mod connection;
pub mod gmail_api;
pub mod search_query;
pub mod types;
pub mod worker;

pub use types::{BackendCommand, BackendEvent, EnvelopeSummary};

use crate::auth::token_store;
use crate::config::Config;

/// Channel-based async backend service.
/// Runs a dedicated tokio runtime in a background thread.
pub struct BackendService {
    pub cmd_tx: flume::Sender<BackendCommand>,
    pub event_rx: flume::Receiver<BackendEvent>,
}

impl BackendService {
    /// Inert backend channel for `--preview` / demo mode (no network or keyring access).
    pub fn disconnected() -> Self {
        let (cmd_tx, _cmd_rx) = flume::unbounded::<BackendCommand>();
        let (_event_tx, event_rx) = flume::unbounded::<BackendEvent>();
        Self { cmd_tx, event_rx }
    }

    pub fn start(config: Config) -> Self {
        let (cmd_tx, cmd_rx) = flume::unbounded::<BackendCommand>();
        let (event_tx, event_rx) = flume::unbounded::<BackendEvent>();

        std::thread::spawn(move || {
            // Load keyring tokens SYNCHRONOUSLY on this thread,
            // BEFORE creating the tokio runtime — avoids the zbus
            // "cannot start a runtime from within a runtime" panic.
            //
            // Prefer the configured account email when set; fall back to the
            // stored OAuth email only when the config has no account yet.
            let initial_tokens = if config.has_account() {
                token_store::load_tokens(&config.account.email)
            } else {
                token_store::load_stored_email().and_then(|e| token_store::load_tokens(&e))
            };

            // Open the local SQLite cache
            let email_cache = cache::EmailCache::open().ok();
            if email_cache.is_none() {
                eprintln!("Warning: could not open email cache DB");
            }

            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");

            rt.block_on(async move {
                worker::worker_loop(config, cmd_rx, event_tx, initial_tokens, email_cache).await;
            });
        });

        Self { cmd_tx, event_rx }
    }
}
