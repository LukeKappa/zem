use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=.env");
    println!("cargo:rerun-if-env-changed=ZEM_GOOGLE_CLIENT_ID");
    println!("cargo:rerun-if-env-changed=ZEM_GOOGLE_CLIENT_SECRET");
    println!("cargo:rerun-if-env-changed=ZEM_GOOGLE_REDIRECT_URI");
    println!("cargo:rerun-if-env-changed=ZEM_GOOGLE_OAUTH_JSON");
    println!("cargo:rerun-if-env-changed=ZEM_MICROSOFT_CLIENT_ID");
    println!("cargo:rerun-if-env-changed=ZEM_MICROSOFT_CLIENT_SECRET");
    println!("cargo:rerun-if-env-changed=ZEM_MICROSOFT_TENANT_ID");
    println!("cargo:rerun-if-env-changed=ZEM_MICROSOFT_REDIRECT_URI");

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // GPUI's unoptimized dev builds exceed Windows' 1 MB default main-thread stack.
        println!("cargo:rustc-link-arg=/STACK:8388608");
    }

    embed_builtin_google_oauth();
    embed_builtin_microsoft_oauth();
}

/// Optionally embed default Google Desktop OAuth credentials at compile time so
/// users can click "Sign in with Google" without importing a JSON file on every machine.
///
/// Resolution order at build time:
/// 1. `ZEM_GOOGLE_CLIENT_ID` + `ZEM_GOOGLE_CLIENT_SECRET` (+ optional `ZEM_GOOGLE_REDIRECT_URI`)
/// 2. `.env` file in the crate root defining those same keys
/// 3. `ZEM_GOOGLE_OAUTH_JSON` path (or a gitignored `client_secret*.json` in the crate root)
fn embed_builtin_google_oauth() {
    let dotenv = load_dotenv(Path::new(".env"));

    let get_var = |key: &str| -> Option<String> {
        std::env::var(key)
            .ok()
            .or_else(|| dotenv.get(key).cloned())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };

    let mut client_id = get_var("ZEM_GOOGLE_CLIENT_ID");
    let mut client_secret = get_var("ZEM_GOOGLE_CLIENT_SECRET");
    let mut redirect_uri = get_var("ZEM_GOOGLE_REDIRECT_URI");

    if client_id.is_none() || client_secret.is_none() {
        let json_path = get_var("ZEM_GOOGLE_OAUTH_JSON")
            .map(PathBuf::from)
            .or_else(find_repo_client_secret_json);

        if let Some(path) = json_path {
            println!("cargo:rerun-if-changed={}", path.display());
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Some((id, secret, redir)) = extract_google_json_fields(&raw) {
                    client_id = Some(id);
                    client_secret = Some(secret);
                    if redirect_uri.is_none() {
                        redirect_uri = redir;
                    }
                }
            }
        }
    }

    if let (Some(id), Some(secret)) = (client_id, client_secret) {
        if !id.eq_ignore_ascii_case("YOUR_CLIENT_ID")
            && !secret.eq_ignore_ascii_case("YOUR_CLIENT_SECRET")
        {
            println!("cargo:rustc-env=ZEM_BUILTIN_GOOGLE_CLIENT_ID={id}");
            println!("cargo:rustc-env=ZEM_BUILTIN_GOOGLE_CLIENT_SECRET={secret}");
            if let Some(uri) = redirect_uri {
                println!("cargo:rustc-env=ZEM_BUILTIN_GOOGLE_REDIRECT_URI={uri}");
            }
        }
    }
}

/// Optionally embed default Microsoft 365 / Entra ID public-client OAuth credentials at compile time.
fn embed_builtin_microsoft_oauth() {
    let dotenv = load_dotenv(Path::new(".env"));

    let get_var = |key: &str| -> Option<String> {
        std::env::var(key)
            .ok()
            .or_else(|| dotenv.get(key).cloned())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };

    if let Some(id) = get_var("ZEM_MICROSOFT_CLIENT_ID") {
        if !id.eq_ignore_ascii_case("YOUR_CLIENT_ID") {
            println!("cargo:rustc-env=ZEM_BUILTIN_MICROSOFT_CLIENT_ID={id}");
            if let Some(secret) = get_var("ZEM_MICROSOFT_CLIENT_SECRET") {
                println!("cargo:rustc-env=ZEM_BUILTIN_MICROSOFT_CLIENT_SECRET={secret}");
            }
            if let Some(tenant) = get_var("ZEM_MICROSOFT_TENANT_ID") {
                println!("cargo:rustc-env=ZEM_BUILTIN_MICROSOFT_TENANT_ID={tenant}");
            }
            if let Some(uri) = get_var("ZEM_MICROSOFT_REDIRECT_URI") {
                println!("cargo:rustc-env=ZEM_BUILTIN_MICROSOFT_REDIRECT_URI={uri}");
            }
        }
    }
}

fn load_dotenv(path: &Path) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(content) = fs::read_to_string(path) else {
        return map;
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            let val = v
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

fn find_repo_client_secret_json() -> Option<PathBuf> {
    let entries = fs::read_dir(".").ok()?;
    let mut matches: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| {
                        let lower = n.to_ascii_lowercase();
                        lower.starts_with("client_secret") && lower.ends_with(".json")
                    })
                    .unwrap_or(false)
        })
        .collect();
    matches.sort();
    matches.into_iter().next()
}

/// Minimal dependency-free extractor for Google Cloud `client_secret_*.json`
/// (`{"installed": {"client_id": "...", "client_secret": "...", "redirect_uris": [...]}}`).
fn extract_google_json_fields(raw: &str) -> Option<(String, String, Option<String>)> {
    let id = extract_json_string_field(raw, "client_id")?;
    let secret = extract_json_string_field(raw, "client_secret")?;
    let is_web = raw.contains("\"web\"") && !raw.contains("\"installed\"");
    let redirect = if is_web {
        extract_first_loopback_redirect(raw)
    } else {
        None
    };
    Some((id, secret, redirect))
}

fn extract_json_string_field(raw: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = raw.find(&needle)?;
    let rest = &raw[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let inner = &after_colon[1..];
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
            }
            '"' => return (!out.trim().is_empty()).then_some(out),
            _ => out.push(c),
        }
    }
    None
}

fn extract_first_loopback_redirect(raw: &str) -> Option<String> {
    let pos = raw.find("\"redirect_uris\"")?;
    let rest = &raw[pos..];
    let open = rest.find('[')?;
    let close = rest[open..].find(']')?;
    let arr = &rest[open + 1..open + close];
    for part in arr.split(',') {
        let s = part.trim().trim_matches('"');
        if s.starts_with("http://localhost") || s.starts_with("http://127.0.0.1") {
            return Some(s.to_string());
        }
    }
    None
}
