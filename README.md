<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/logo-light.svg">
  <img alt="Zem" src="docs/assets/logo-light.svg" height="48">
</picture>

A native, GPU-accelerated desktop email client written in Rust with [GPUI](https://www.gpui.rs/). No Electron, no embedded browser, and no WebView runtime.

![Zem inbox in Obsidian theme](docs/screenshots/inbox.png)

## Capabilities

- **Protocols and authentication**
  - IMAP (with IDLE push updates) and SMTP over TLS / STARTTLS.
  - Google OAuth 2.0 (Desktop PKCE) and Microsoft 365 / Outlook OAuth 2.0 (public-client PKCE with optional tenant override for custom-domain Exchange Online accounts).
  - Standard IMAP/SMTP password authentication backed by the OS keyring (Windows Credential Manager, macOS Keychain, Linux Secret Service).
  - Provider presets (Gmail, Outlook, iCloud, Fastmail, Proton Bridge, Custom) with DNS MX auto-detection for custom domains.
- **Offline-first local cache**
  - SQLite cache for folders, envelopes, message bodies, full-text search, drafts, and queued actions.
  - Pending deletes, archives, snoozes, and scheduled sends sync automatically when reconnected.
- **Reading and composing**
  - Native GPUI rich HTML email renderer (`scraper` / `html5ever`) with dark-mode surface adaptation, inline CID and remote images, attachment downloads, calendar invites, and collapsible quoted replies.
  - Native text selection (drag, double-click word, triple-click block, `Ctrl+C` / toolbar `Copy`) without a browser view.
  - Compose modal with formatting controls, attachments, templates, drafts, scheduled send, undo send, and reply / reply-all / forward.
- **Keyboard-driven workflow**
  - Command palette (`Ctrl+K`), Gmail-style single-key triage and `g` navigation chords, in-email search (`Ctrl+F`), and structured search queries.
  - Fully customizable keybinds via Settings or `keybinds.json`.
- **Theming**
  - Seven built-in presets (`Obsidian`, `Graphite`, `Default Dark`, `Default Light`, `Graphite Light`, `Midnight Blue`, `Nord`) plus live-reloaded custom JSON themes (`themes.json`).

## Screenshots

### Command Palette

![Command palette overlay](docs/screenshots/command-palette.png)

### Compose

![Compose modal](docs/screenshots/compose.png)

### Settings and Themes

![Settings view with theme presets and keybinds](docs/screenshots/settings.png)

## Installation

### Windows

Download `zem-setup-x86_64.exe` from the [GitHub Releases](https://github.com/LukeKappa/zem/releases) page.

### Building from source

Requires a current stable Rust toolchain (`edition = "2024"`).

On Linux, install the GPUI system libraries first:

```sh
sudo apt-get install -y libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libfontconfig1-dev libwayland-dev
```

Build and run:

```sh
cargo run --release
```

To launch the UI in isolated preview mode without reading your local configuration or connecting to a mail server:

```sh
cargo run -- --preview
```

## Configuration

Zem stores configuration in your platform config directory (`%APPDATA%\zem\config.toml` on Windows, `~/.config/zem/config.toml` on Linux, `~/Library/Application Support/zem/config.toml` on macOS). All account setup can also be done directly in **Settings -> Account & Connection**.

### Google OAuth 2.0

Credentials are resolved in the following order:

1. Explicit `[oauth]` section in `config.toml` (or imported via **Import Google OAuth JSON** in Settings).
2. Runtime environment variables: `ZEM_GOOGLE_CLIENT_ID` and `ZEM_GOOGLE_CLIENT_SECRET` (or `ZEM_GOOGLE_OAUTH_JSON`).
3. A `client_secret*.json` file placed in the Zem config directory.
4. Compile-time built-in credentials embedded by `build.rs` (via `.env`, build env vars, or a gitignored `client_secret*.json` in the repository root).

### Microsoft 365 / Outlook OAuth 2.0

Microsoft 365 and custom-domain Exchange Online mailboxes require OAuth 2.0 (XOAUTH2):

- Open **Settings -> Account & Connection -> Sign in with Microsoft**, enter your Microsoft Entra ID public-client Application (Client) ID (registered with Mobile/Desktop redirect URI `http://localhost`), and optionally specify a tenant ID or domain (defaults to `common`).
- Can also be provided via `ZEM_MICROSOFT_CLIENT_ID` and `ZEM_MICROSOFT_TENANT_ID` at runtime or build time.

### Custom IMAP / SMTP

Open **Settings -> Account & Connection -> Configure IMAP / SMTP**:

- Enter your email address and click **Auto-detect** to query DNS MX records and populate server settings automatically.
- Pick a preset or enter custom IMAP/SMTP hosts, ports, encryption (`TLS`, `STARTTLS`, or `None`), optional login username, and password / app password (saved in the OS keyring).

## Keyboard Shortcuts

All bindings can be rebound in Settings or `keybinds.json`.

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Open Command Palette |
| `Ctrl+N` / `c` | Compose new message |
| `Ctrl+F` | Find in email |
| `/` | Search all mail |
| `Ctrl+B` | Toggle sidebar |
| `Ctrl+R` | Sync mailbox |
| `Ctrl+,` | Open Settings |
| `j` / `k` | Next / previous message |
| `r` / `a` / `f` | Reply / Reply All / Forward |
| `e` / `#` / `!` | Archive / Delete / Report Spam |
| `s` / `+` / `m` | Rotate star / Important / Mute |
| `x` / `Shift+I` / `Shift+U` | Select / Mark Read / Mark Unread |
| `g` then `i` / `s` / `t` / `d` / `a` | Go to Inbox / Starred / Sent / Drafts / All Mail |
| `Ctrl+C` | Copy selected email text |
| `?` | Toggle keyboard shortcuts reference |

## Development

Run the test suite (unit, worker/cache, UI, and GPUI interaction tests):

```sh
cargo test
```

## Changelog

See [CHANGELOG.md](CHANGELOG.md).
