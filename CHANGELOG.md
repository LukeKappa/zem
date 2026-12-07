# Changelog

All notable changes to Zem are documented in this file.

## [0.2.1] - 2026-12-07

### Added
- **Microsoft 365 / Outlook OAuth 2.0 (XOAUTH2)**: Public-client PKCE authentication for Outlook.com and custom-domain Microsoft 365 accounts (with optional tenant ID/domain, `login_hint`, OIDC `id_token` email extraction, and `ZEM_MICROSOFT_CLIENT_ID` / `ZEM_MICROSOFT_TENANT_ID` build-time and runtime support).
- **Custom-Domain Auto-Detection (DNS MX)**: Added an **Auto-detect** button in Settings → IMAP / SMTP Setup that queries DNS MX records to detect Microsoft 365, Google Workspace, iCloud, Fastmail, Proton Mail, Zoho, or custom servers and pre-fills hosts, ports, encryption, and OAuth recommendations.
- **Custom IMAP / SMTP Controls**: Added optional **Username / Login** field (defaults to email) and **TLS / STARTTLS / None** encryption toggles for IMAP and SMTP.
- **Built-in Google OAuth CI Support**: Wired `ZEM_GOOGLE_CLIENT_ID` and `ZEM_GOOGLE_CLIENT_SECRET` GitHub Actions secrets into the Windows release workflow.

### Fixed
- **Password vs. OAuth Auth Conflict**: Switching to a password-based custom IMAP/SMTP account now clears `[oauth]` and skips loading stale OAuth tokens so keyring passwords are used reliably.
- **Custom Provider Preset**: Clicking the **Custom** preset now clears previous host values instead of leaving stale server hostnames behind.
- **Microsoft 365 Special Folders**: Added `Sent Items` and `Junk Email` folder resolution candidates alongside Gmail and standard IMAP folder names.

## [0.2.0] - 2026-12-06

### Added
- Gmail parity features, attachments, rich MIME rendering, multi-provider setup presets, and UI polish.
- Linux keyring/window interaction fixes and compile-time/env Google OAuth support.
