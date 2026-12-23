//! Google sign-in only unlocks Computer Use for this app session.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::Mutex,
    time::{Duration, Instant},
};
use url::Url;

#[derive(Default, Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub signed_in: bool,
    pub display_name: String,
    pub email: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CallbackOutcome {
    Success,
    Cancelled,
    Expired(&'static str),
    Error(&'static str),
}

const DESKTOP_ID: &str = "826365565854-mj0l4fbvp267jtplsbg45pbrg415hlk6.apps.googleusercontent.com";
static SESSION: Mutex<(u64, Option<AuthStatus>)> = Mutex::new((0, None));
const CANCELLED: &str = "Sign-in cancelled.";
const CONNECTION: &str = "Google sign-in failed. Check your connection and try again.";
const PROTOCOL_RETURN_URL: &str = "decibeat://auth-callback";

pub fn status() -> AuthStatus {
    SESSION
        .lock()
        .ok()
        .and_then(|s| s.1.clone())
        .unwrap_or_default()
}
pub fn is_signed_in() -> bool {
    status().signed_in
}
/// A new sign-in must never resume actions from the previous account.
pub(crate) fn control_session() -> Option<u64> {
    let session = SESSION.lock().ok()?;
    session
        .1
        .as_ref()
        .filter(|st| st.signed_in)
        .map(|_| session.0)
}

pub fn sign_out() -> AuthStatus {
    if let Ok(mut s) = SESSION.lock() {
        s.0 += 1;
        s.1 = None;
    }
    AuthStatus::default()
}

fn random_value() -> Result<String, String> {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).map_err(|_| "Cannot initialize Google sign-in.")?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Local response with no external requests or profile data.
fn render_callback_html(outcome: CallbackOutcome, nonce: &str) -> String {
    let (state_attr, eyebrow, title, subtitle, hint, signed_in) = match outcome {
        CallbackOutcome::Success => (
            "success",
            "Google sign-in complete",
            "You’re signed in.",
            "Decibeat opens automatically. You can close this tab.",
            "Select Decibeat on the taskbar or",
            true,
        ),
        CallbackOutcome::Cancelled => (
            "cancelled",
            "Control locked",
            "Sign-in cancelled.",
            "Control is still locked. You can keep using Dictate without signing in.",
            "To try again, go to Control in Decibeat.",
            false,
        ),
        CallbackOutcome::Expired(msg) => (
            "expired",
            "Control locked",
            "This sign-in link expired.",
            msg,
            "Computer Control remains locked. Close this tab and start sign-in again inside Decibeat.",
            false,
        ),
        CallbackOutcome::Error(msg) => (
            "error",
            "Control locked",
            "Couldn’t finish signing in.",
            msg,
            "Computer Control stays locked until sign-in completes. Close this tab and try again inside Decibeat.",
            false,
        ),
    };

    let safe_nonce = html_escape(nonce);
    let safe_title = html_escape(title);
    let safe_eyebrow = html_escape(eyebrow);
    let safe_subtitle = html_escape(subtitle);
    let safe_hint = html_escape(hint);

    let badge_svg = match outcome {
        CallbackOutcome::Success => {
            r#"<svg viewBox="0 0 32 32" width="30" height="30" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m8 16 5 5 11-11"/></svg>"#
        }
        CallbackOutcome::Cancelled => {
            r#"<svg viewBox="0 0 32 32" width="28" height="28" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect width="20" height="13" x="6" y="14" rx="3"/><path d="M10 14v-3.5a6 6 0 0 1 12 0V14"/></svg>"#
        }
        CallbackOutcome::Expired(_) => {
            r#"<svg viewBox="0 0 32 32" width="28" height="28" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="16" cy="16" r="10"/><path d="M16 10.5V16l3.5 2.2"/></svg>"#
        }
        CallbackOutcome::Error(_) => {
            r#"<svg viewBox="0 0 32 32" width="28" height="28" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="16" cy="16" r="10"/><path d="M16 10.5v6"/><path d="M16 21h.01"/></svg>"#
        }
    };

    // IPC already restores and focuses the window. Invoking the protocol as
    // well would prompt the browser to launch Decibeat a second time.
    let (help, footer) = if signed_in {
        (
            format!(
                r#"<details class="hint"><summary>Can’t see the app?</summary>{safe_hint} <a href="{PROTOCOL_RETURN_URL}">try opening it again</a>.</details>"#
            ),
            "Sign out in Decibeat or quit the app to end this session.",
        )
    } else {
        (
            format!(r#"<p class="hint">{safe_hint}</p>"#),
            "Only Computer Control needs Google sign-in.",
        )
    };
    let css = include_str!("auth-return.css");
    let artwork = include_str!("../../src/assets/voice-horizon.svg");
    let logo = base64::engine::general_purpose::STANDARD
        .encode(include_bytes!("../../src/assets/decibeat-wordmark-2x.png"));
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<title>{safe_title} — Decibeat</title>
<style>{css}</style>
</head>
<body>
<main data-state="{state_attr}">
  <div class="result">
    <header><img alt="Decibeat" src="data:image/png;base64,{logo}"></header>
    <section aria-labelledby="result-title">
      <div class="state">{badge_svg}{safe_eyebrow}</div>
      <h1 id="result-title">{safe_title}</h1>
      <p>{safe_subtitle}</p>
      {help}
    </section>
    <footer><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="M12 2 3 6v6q0 6 9 10 9-4 9-10V6Z"/><path d="m8 12 3 3 5-6"/></svg>{footer}</footer>
  </div>
  <div class="art" aria-hidden="true">{artwork}</div>
</main>
<script nonce="{safe_nonce}">
try {{ history.replaceState(null, "", location.pathname); }} catch {{ }}
</script>
</body>
</html>"#
    )
}

fn write_html_response(socket: &mut TcpStream, status: &str, outcome: CallbackOutcome) {
    let nonce = random_value().unwrap_or_else(|_| "decibeat".to_string());
    let body = render_callback_html(outcome, &nonce);
    let csp = format!(
        "default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: {csp}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = socket.write_all(response.as_bytes());
    let _ = socket.flush();
    let _ = socket.shutdown(Shutdown::Write);
}

fn is_favicon_request(request: &str) -> bool {
    request
        .strip_prefix("GET ")
        .and_then(|rest| rest.split_whitespace().next())
        .is_some_and(|path| path == "/favicon.ico")
}

fn callback(request: &str, state: &str) -> Option<Result<String, String>> {
    let path = request.strip_prefix("GET ")?.split_whitespace().next()?;
    if !path.starts_with("/?") {
        return None;
    }
    let url = Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let mut states = url.query_pairs().filter(|(k, _)| k == "state");
    if states.next()?.1 != state || states.next().is_some() {
        return None;
    }
    if url.query_pairs().any(|(k, _)| k == "error") {
        return Some(Err(CANCELLED.into()));
    }
    let mut codes = url.query_pairs().filter(|(k, _)| k == "code");
    match codes.next() {
        Some((_, value)) if !value.is_empty() && codes.next().is_none() => {
            Some(Ok(value.into_owned()))
        }
        _ => Some(Err(CANCELLED.into())),
    }
}

fn wait_code(
    listener: TcpListener,
    state: String,
    attempt: u64,
) -> Result<(String, TcpStream), String> {
    listener.set_nonblocking(true).map_err(|_| CONNECTION)?;
    let deadline = Instant::now() + Duration::from_secs(150);
    while Instant::now() < deadline {
        if !SESSION.lock().is_ok_and(|s| s.0 == attempt) {
            return Err(CANCELLED.into());
        }
        let (mut socket, _) = match listener.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            }
            Err(_) => return Err(CONNECTION.into()),
        };
        let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = socket.set_write_timeout(Some(Duration::from_secs(2)));
        let mut buf = [0; 8192];
        let mut end = 0;
        let read_until = deadline.min(Instant::now() + Duration::from_secs(3));
        while end < buf.len() && Instant::now() < read_until {
            match socket.read(&mut buf[end..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => end += n,
            }
            if buf[..end].windows(4).any(|p| p == b"\r\n\r\n") {
                break;
            }
        }
        if Instant::now() >= read_until || !buf[..end].windows(4).any(|p| p == b"\r\n\r\n") {
            continue;
        }
        let raw_req = String::from_utf8_lossy(&buf[..end]);
        if is_favicon_request(&raw_req) {
            let _ = write!(
                socket,
                "HTTP/1.1 204 No Content\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
            );
            continue;
        }
        match callback(&raw_req, &state) {
            Some(Ok(code)) => return Ok((code, socket)),
            Some(Err(err)) => {
                write_html_response(&mut socket, "200 OK", CallbackOutcome::Cancelled);
                return Err(err);
            }
            None => {
                write_html_response(
                    &mut socket,
                    "400 Bad Request",
                    CallbackOutcome::Expired("This sign-in link is invalid or expired."),
                );
            }
        }
    }
    Err("Google sign-in timed out. Try again.".into())
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
}
#[derive(Deserialize)]
struct Profile {
    sub: String,
    email: String,
    email_verified: bool,
    name: Option<String>,
}

fn exchange_body(
    client_id: &str,
    code: &str,
    redirect: &str,
    verifier: &str,
    credential: Option<&str>,
) -> String {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    form.extend_pairs([
        ("client_id", client_id),
        ("code", code),
        ("redirect_uri", redirect),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier),
    ]);
    if let Some(value) = credential.filter(|v| !v.is_empty()) {
        form.append_pair("client_secret", value);
    }
    form.finish()
}
async fn exchange_and_fetch_profile(
    client_id: &str,
    code: &str,
    redirect: &str,
    verifier: &str,
) -> Result<AuthStatus, &'static str> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| CONNECTION)?;
    let body = {
        let credential = crate::vault::desktop_credential(client_id)
            .map_err(|_| "Windows Credential Manager is unavailable. Unlock Windows and retry.")?;
        exchange_body(client_id, code, redirect, verifier, credential.as_deref())
    };
    submit_exchange(
        &client,
        body,
        #[cfg(test)]
        None,
    )
    .await
}

// Production destinations are fixed. Only unit tests can substitute loopback fixtures.
async fn submit_exchange(
    client: &reqwest::Client,
    body: String,
    #[cfg(test)] fixture: Option<(&str, &str)>,
) -> Result<AuthStatus, &'static str> {
    let endpoints = (
        "https://oauth2.googleapis.com/token",
        "https://openidconnect.googleapis.com/v1/userinfo",
    );
    #[cfg(test)]
    let endpoints = fixture.unwrap_or(endpoints);
    let response = client
        .post(endpoints.0)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| CONNECTION)?;
    if !response.status().is_success() {
        let error = response
            .json::<serde_json::Value>()
            .await
            .unwrap_or_default();
        return Err(match error.get("error").and_then(|v| v.as_str()) {
            Some("invalid_request")
                if error["error_description"]
                    .as_str()
                    .is_some_and(|d| d.contains("client_secret")) =>
            {
                "This build needs a Google sign-in update. Go back to use Dictate, AI Action or Quick Notes. Your Gemini key won’t fix this."
            }
            Some("invalid_grant") => "That login has expired. Please sign in again.",
            Some("invalid_client") => "Google rejected the desktop OAuth client.",
            Some("redirect_uri_mismatch") => "Google rejected the return address.",
            _ => "Google could not complete sign-in. Please try again.",
        });
    }
    let token: Token = response.json().await.map_err(|_| CONNECTION)?;
    let profile: Profile = client
        .get(endpoints.1)
        .bearer_auth(token.access_token)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| CONNECTION)?
        .json()
        .await
        .map_err(|_| CONNECTION)?;
    if !profile.email_verified || profile.email.is_empty() || profile.sub.is_empty() {
        return Err("Use a verified Google account.");
    }
    Ok(AuthStatus {
        signed_in: true,
        display_name: profile.name.unwrap_or_else(|| profile.email.clone()),
        email: profile.email,
    })
}

pub async fn sign_in() -> Result<AuthStatus, String> {
    // Desktop OAuth identifiers are public. Never embed a confidential client secret.
    let client_id = DESKTOP_ID;
    let attempt = {
        let mut s = SESSION.lock().map_err(|_| CONNECTION)?;
        if let Some(st) = &s.1 {
            return Ok(st.clone());
        }
        s.0 += 1;
        s.0
    };
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|_| "Windows blocked the local sign-in callback.")?;
    let redirect = format!("http://{}/", listener.local_addr().map_err(|_| CONNECTION)?);
    let state = random_value()?;
    let verifier = random_value()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut auth =
        Url::parse("https://accounts.google.com/o/oauth2/v2/auth").map_err(|_| CONNECTION)?;
    auth.query_pairs_mut().extend_pairs([
        ("client_id", client_id),
        ("response_type", "code"),
        ("scope", "openid email profile"),
        ("redirect_uri", &redirect),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("prompt", "select_account"),
    ]);
    crate::computer_use::apps::launch_custom_target(auth.as_str())
        .map_err(|_| "Could not open the sign-in browser.")?;
    let (code, mut socket) =
        tauri::async_runtime::spawn_blocking(move || wait_code(listener, state, attempt))
            .await
            .map_err(|_| CONNECTION)??;

    if !SESSION.lock().is_ok_and(|s| s.0 == attempt) {
        write_html_response(&mut socket, "200 OK", CallbackOutcome::Cancelled);
        return Err(CANCELLED.into());
    }
    // Verify token + profile before replying with the final HTML so the browser never shows a false success.
    match exchange_and_fetch_profile(client_id, &code, &redirect, &verifier).await {
        Ok(st) => {
            let mut session = match SESSION.lock() {
                Ok(guard) => guard,
                Err(_) => {
                    write_html_response(
                        &mut socket,
                        "500 Internal Server Error",
                        CallbackOutcome::Error(CONNECTION),
                    );
                    return Err(CONNECTION.into());
                }
            };
            if session.0 != attempt {
                drop(session);
                write_html_response(&mut socket, "200 OK", CallbackOutcome::Cancelled);
                return Err(CANCELLED.into());
            }
            session.1 = Some(st.clone());
            drop(session);
            write_html_response(&mut socket, "200 OK", CallbackOutcome::Success);
            Ok(st)
        }
        Err(msg) => {
            let outcome = if msg.contains("expired") {
                CallbackOutcome::Expired(msg)
            } else {
                CallbackOutcome::Error(msg)
            };
            write_html_response(&mut socket, "502 Bad Gateway", outcome);
            Err(msg.into())
        }
    }
}

#[cfg(all(windows, any(test, feature = "local-setup")))]
mod local_setup {
    use super::*;
    pub(super) fn desktop_value(data: &serde_json::Value) -> Result<&str, &'static str> {
        let installed = &data["installed"];
        if installed["client_id"] != DESKTOP_ID
            || installed["token_uri"] != "https://oauth2.googleapis.com/token"
        {
            return Err("Wrong Desktop client");
        }
        installed["client_secret"]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= 2400 && v.bytes().all(|c| c.is_ascii_graphic()))
            .ok_or("Missing or invalid client credential")
    }

    // Developer setup only. The shipping app must never scan a customer's Downloads.
    pub(super) fn developer_download(source: &std::ffi::OsStr) -> Result<String, &'static str> {
        use std::os::windows::fs::MetadataExt;
        let files = if source == "@downloads" {
            let dir = dirs::download_dir().ok_or("Downloads unavailable")?;
            std::fs::read_dir(dir)
                .map_err(|_| "Cannot read Downloads")?
                .flatten()
                .filter(|e| {
                    let name = e.file_name();
                    let name = name.to_string_lossy();
                    name.starts_with("client_secret_")
                        && name.contains(DESKTOP_ID)
                        && name.ends_with(".json")
                })
                .map(|e| e.path())
                .collect::<Vec<_>>()
        } else {
            vec![std::path::PathBuf::from(source)]
        };
        let mut matched = None;
        for path in files {
            let Ok(info) = path.symlink_metadata() else {
                continue;
            };
            if !info.is_file() || info.file_attributes() & 0x400 != 0 || info.len() > 16384 {
                continue;
            }
            let Ok(file) = std::fs::File::open(path) else {
                continue;
            };
            let Ok(data) = serde_json::from_reader::<_, serde_json::Value>(file.take(16384)) else {
                continue;
            };
            if let Ok(value) = desktop_value(&data) {
                if matched.is_some() {
                    return Err("Multiple matching downloads. Specify the intended file.");
                }
                matched = Some(value.to_owned());
            }
        }
        matched.ok_or("No matching Decibeat Desktop JSON found")
    }
}

#[cfg(all(windows, feature = "local-setup"))]
pub fn setup_local_desktop(check_only: bool) -> Result<(), &'static str> {
    let credential = local_setup::developer_download(std::ffi::OsStr::new("@downloads"))?;
    if !check_only {
        crate::vault::provision_desktop(DESKTOP_ID, &credential)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    use super::local_setup::desktop_value;

    #[cfg(windows)]
    fn developer_download() -> Result<String, &'static str> {
        let path = std::env::var_os("DECIBEAT_DESKTOP_JSON").ok_or("Missing file path")?;
        local_setup::developer_download(&path)
    }

    #[cfg(windows)]
    #[test]
    fn developer_import_rejects_mismatched_oauth_files() {
        let mut data = serde_json::json!({"installed":{
            "client_id":DESKTOP_ID,"token_uri":"https://oauth2.googleapis.com/token","client_secret":"fixture"
        }});
        assert!(desktop_value(&data).is_ok());
        for field in ["client_id", "token_uri", "client_secret"] {
            let mut wrong = data.clone();
            wrong["installed"][field] = serde_json::json!("");
            assert!(desktop_value(&wrong).is_err());
        }
        data["web"] = data["installed"].take();
        assert!(desktop_value(&data).is_err());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "explicit local validation only, does not access the vault"]
    fn validate_decibeat_download() -> Result<(), &'static str> {
        developer_download().map(|_| ())
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "explicit local developer provisioning only"]
    fn provision_decibeat_desktop() -> Result<(), &'static str> {
        crate::vault::provision_desktop(DESKTOP_ID, &developer_download()?)
    }

    #[test]
    fn desktop_form_preserves_pkce_and_optional_credential() {
        for value in [None, Some("fixture+&=")] {
            let form = exchange_body(
                "desktop",
                "sample",
                "http://127.0.0.1:4567/",
                "verifier",
                value,
            );
            let parsed: std::collections::HashMap<_, _> =
                url::form_urlencoded::parse(form.as_bytes()).collect();
            assert!(parsed.get("client_secret").map(|v| v.as_ref()) == value);
            assert!(
                parsed["code_verifier"] == "verifier"
                    && parsed["redirect_uri"] == "http://127.0.0.1:4567/"
            );
        }
    }

    #[test]
    fn loopback_rejects_truncated_and_wrong_state_before_accepting_valid_request() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let attempt = SESSION.lock().unwrap().0;
        let worker = std::thread::spawn(move || wait_code(listener, "test".into(), attempt));
        for req in [
            "GET /?state=test&code=partial HTTP/1.1\r\n",
            "GET /?state=wrong&code=wrong HTTP/1.1\r\n\r\n",
            "GET /?state=test&code=fixture HTTP/1.1\r\n\r\n",
        ] {
            let mut client = TcpStream::connect(addr).unwrap();
            client.write_all(req.as_bytes()).unwrap();
            client.shutdown(Shutdown::Write).unwrap();
        }
        let (v, _) = worker.join().unwrap().unwrap();
        assert!(v == "fixture" && !is_signed_in());
    }

    // All values are synthetic. Never read the real vault in this test.
    #[tokio::test]
    async fn credential_exchange_requires_verified_profile_and_binds_pkce() {
        for (credential, verified) in [(false, false), (true, false), (true, true)] {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = server.local_addr().unwrap();
            let mock = std::thread::spawn(move || {
                server.set_nonblocking(true).unwrap();
                let deadline = Instant::now() + Duration::from_secs(8);
                for step in 0..if credential { 2 } else { 1 } {
                    let mut s = loop {
                        if let Ok((socket, _)) = server.accept() {
                            break socket;
                        }
                        assert!(Instant::now() < deadline, "Missing loopback request");
                        std::thread::sleep(Duration::from_millis(5));
                    };
                    s.set_nonblocking(false).unwrap();
                    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 1024];
                    let (head, form) = loop {
                        let n = s.read(&mut chunk).unwrap();
                        assert!(n > 0 && buf.len() < 8192);
                        buf.extend_from_slice(&chunk[..n]);
                        let raw = std::str::from_utf8(&buf).unwrap();
                        if let Some((head, body)) = raw.split_once("\r\n\r\n") {
                            let len = head
                                .lines()
                                .find_map(|l| {
                                    l.to_ascii_lowercase()
                                        .strip_prefix("content-length:")?
                                        .trim()
                                        .parse::<usize>()
                                        .ok()
                                })
                                .unwrap_or(0);
                            if body.len() >= len {
                                break (head, body);
                            }
                        }
                    };
                    let (status, json) = if step == 0 {
                        assert!(head.starts_with("POST /token HTTP/1.1"));
                        let fields: std::collections::HashMap<_, _> =
                            url::form_urlencoded::parse(form.as_bytes()).collect();
                        assert!(
                            fields["code_verifier"] == "verifier"
                                && fields["redirect_uri"] == "http://127.0.0.1:4567/"
                                && fields["grant_type"] == "authorization_code"
                        );
                        assert!(
                            fields.get("client_secret").map(|v| v.as_ref())
                                == credential.then_some("fixture+&=")
                        );
                        if credential {
                            ("200 OK", serde_json::json!({"access_token":"fixture"}))
                        } else {
                            (
                                "400 Bad Request",
                                serde_json::json!({"error":"invalid_request","error_description":"client_secret missing"}),
                            )
                        }
                    } else {
                        assert!(head.starts_with("GET /profile HTTP/1.1"));
                        assert!(head
                            .to_lowercase()
                            .contains("authorization: bearer fixture"));
                        (
                            "200 OK",
                            serde_json::json!({"email_verified":verified,"sub":"fixture","email":"fixture@example.invalid"}),
                        )
                    };
                    let body = json.to_string();
                    write!(s,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
                }
            });
            let client = reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let form = exchange_body(
                "fixture",
                "example",
                "http://127.0.0.1:4567/",
                "verifier",
                credential.then_some("fixture+&="),
            );
            let result = submit_exchange(
                &client,
                form,
                Some((
                    &format!("http://{addr}/token"),
                    &format!("http://{addr}/profile"),
                )),
            )
            .await;
            mock.join().unwrap();
            if !credential {
                assert!(matches!(result,Err(msg) if msg.contains("sign-in update")));
            } else if !verified {
                assert!(matches!(result, Err("Use a verified Google account.")));
            } else {
                assert!(result.is_ok_and(|profile| profile.signed_in));
            }
            assert!(!is_signed_in());
        }
    }

    #[test]
    fn manual_open_is_not_a_google_callback() {
        assert!(callback("GET decibeat://auth-callback HTTP/1.1", "test").is_none());
    }

    #[test]
    fn callback_only_accepts_one_matching_state() {
        assert_eq!(
            callback("GET /?code=a%2Fb&state=x HTTP/1.1", "x"),
            Some(Ok("a/b".into()))
        );
        assert!(callback("GET /?code=a&state=x HTTP/1.1", "y").is_none());
        assert!(callback("GET /?code=a&state=x&state=y HTTP/1.1", "x").is_none());
        assert!(callback("GET /?code=a HTTP/1.1", "x").is_none());
    }

    #[test]
    fn cancelled_or_ambiguous_response_stays_locked() {
        for query in [
            "error=access_denied&code=a",
            "error=access_denied",
            "code=a&code=b",
            "code=",
        ] {
            assert_eq!(
                callback(&format!("GET /?state=x&{query} HTTP/1.1"), "x"),
                Some(Err(CANCELLED.into()))
            );
        }
    }

    #[test]
    fn favicon_request_is_ignored_cleanly() {
        assert!(is_favicon_request("GET /favicon.ico HTTP/1.1"));
        assert!(!is_favicon_request("GET /?code=a&state=x HTTP/1.1"));
    }

    #[test]
    #[ignore = "run independently because this exercises the process-wide session"]
    fn sign_out_invalidates_control_and_clears_profile() {
        let signed = AuthStatus {
            signed_in: true,
            display_name: "Test".into(),
            email: "test@example.invalid".into(),
        };
        SESSION.lock().unwrap().1 = Some(signed.clone());
        let original = control_session().unwrap();
        assert!(!sign_out().signed_in);
        assert!(control_session().is_none());
        assert!(status().email.is_empty() && status().display_name.is_empty());
        SESSION.lock().unwrap().1 = Some(signed);
        assert_ne!(control_session(), Some(original));
        sign_out();
    }

    #[test]
    #[ignore = "write synthetic browser previews only when explicitly requested"]
    fn preview_return_pages() {
        let dir = std::path::Path::new("../packaging/out/overnight");
        std::fs::create_dir_all(dir).unwrap();
        for (name, state) in [
            ("success", CallbackOutcome::Success),
            ("cancel", CallbackOutcome::Cancelled),
            (
                "expired",
                CallbackOutcome::Expired("The request timed out."),
            ),
            ("error", CallbackOutcome::Error(CONNECTION)),
        ] {
            std::fs::write(
                dir.join(format!("return-{name}.html")),
                render_callback_html(state, "preview"),
            )
            .unwrap();
        }
    }

    #[test]
    fn callback_html_states_and_protocol_return() {
        let ok_html = render_callback_html(CallbackOutcome::Success, "abc123");
        assert!(ok_html.contains("Decibeat opens automatically"));
        assert!(ok_html.contains(r#"<details class="hint"><summary>"#));
        assert_eq!(ok_html.matches(PROTOCOL_RETURN_URL).count(), 1);
        assert!(!ok_html.contains("location.assign"));
        assert!(ok_html.contains("decibeat://auth-callback"));
        assert!(!ok_html.contains(r#"http-equiv="refresh""#));
        assert!(ok_html.contains(r#"nonce="abc123""#));
        assert!(ok_html.contains("Sign out in Decibeat"));
        assert!(ok_html.contains("history.replaceState"));
        assert!(!ok_html.contains("https://"));
        assert!(!ok_html.contains("transition: all"));

        let cancel_html = render_callback_html(CallbackOutcome::Cancelled, "abc123");
        assert!(cancel_html.contains("Sign-in cancelled."));
        assert!(!cancel_html.contains("Open Decibeat"));
        assert!(!cancel_html.contains("decibeat://auth-callback"));
        assert!(!cancel_html.contains(r#"http-equiv="refresh""#));

        let expired_html = render_callback_html(
            CallbackOutcome::Expired("That login has expired. Please sign in again."),
            "abc123",
        );
        assert!(expired_html.contains("This sign-in link expired."));
        assert!(!expired_html.contains("Open Decibeat"));
        assert!(!expired_html.contains("decibeat://auth-callback"));
        assert!(!expired_html.contains(r#"http-equiv="refresh""#));

        let err_html = render_callback_html(
            CallbackOutcome::Error("<script>alert(1)</script>"),
            "abc\"123",
        );
        assert!(err_html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!err_html.contains("<script>alert(1)</script>"));
        assert!(!err_html.contains("Open Decibeat"));
        assert!(!err_html.contains("decibeat://auth-callback"));
        assert!(!err_html.contains(r#"http-equiv="refresh""#));
    }
}
