#![allow(dead_code, clippy::too_many_arguments, clippy::collapsible_if)]

use std::sync::atomic::{AtomicBool, Ordering};

pub mod auth;
pub mod backend;
pub mod config;
pub mod ui;

static EXTERNAL_OPEN_DISABLED: AtomicBool = AtomicBool::new(false);

/// Disable launching external browsers/apps via `open::that` (for automated tests).
pub fn set_external_open_disabled(disabled: bool) {
    EXTERNAL_OPEN_DISABLED.store(disabled, Ordering::Relaxed);
}

/// Open a URL or file path with the OS default handler unless disabled for tests.
pub fn open_external<P: AsRef<std::ffi::OsStr>>(target: P) -> std::io::Result<()> {
    if EXTERNAL_OPEN_DISABLED.load(Ordering::Relaxed)
        || std::env::var_os("ZEM_DISABLE_EXTERNAL_OPEN").is_some()
    {
        return Ok(());
    }
    open::that(target)
}
