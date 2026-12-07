pub mod oauth;
pub mod provider;
pub mod token_store;

use crate::config::Config;

/// Events sent from the auth worker back to the UI.
#[derive(Clone, Debug)]
pub enum AuthEvent {
    /// Progress status update.
    Status(String),
    /// Authentication succeeded — tokens stored in keyring / token store.
    Success {
        email: String,
        tokens: token_store::Tokens,
    },
    /// Authentication failed.
    Failed(String),
}

/// Channel-based auth service. Runs OAuth on a dedicated background thread
/// with its own tokio runtime to avoid nested-runtime panics.
pub struct AuthService {
    pub event_rx: flume::Receiver<AuthEvent>,
}

impl AuthService {
    /// Start the OAuth flow in the background and return a receiver for events.
    pub fn start(config: &Config) -> Option<Self> {
        let oauth_cfg = config.oauth.as_ref()?;
        let client_id = oauth_cfg.client_id.clone();
        let client_secret = oauth_cfg.client_secret.clone();
        let provider = oauth_cfg.provider.clone();
        let redirect_uri = oauth_cfg.redirect_uri.clone();
        let tenant_id = oauth_cfg.tenant_id.clone();
        let email = config.account.email.clone();
        let login_hint = email.clone();

        let (event_tx, event_rx) = flume::unbounded::<AuthEvent>();

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio runtime for auth");

            let tokens_result = rt.block_on(async {
                oauth::run_oauth_flow(
                    &client_id,
                    &client_secret,
                    &provider,
                    redirect_uri.as_deref(),
                    tenant_id.as_deref(),
                    Some(login_hint.as_str()),
                    &event_tx,
                )
                .await
            });

            // Save tokens synchronously outside any async runtime
            match tokens_result {
                Ok(tokens) => {
                    let real_email = tokens.email.clone().unwrap_or(email);

                    let _ = event_tx.send(AuthEvent::Status("Saving credentials…".into()));
                    match token_store::save_tokens(&real_email, &tokens) {
                        Ok(()) => {
                            let _ = event_tx.send(AuthEvent::Success {
                                email: real_email,
                                tokens,
                            });
                        }
                        Err(e) => {
                            let _ = event_tx.send(AuthEvent::Failed(format!(
                                "Tokens received but failed to save: {e}"
                            )));
                        }
                    }
                }
                Err(e) => {
                    let _ = event_tx.send(AuthEvent::Failed(e));
                }
            }
        });

        Some(Self { event_rx })
    }
}
