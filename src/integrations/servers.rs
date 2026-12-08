use crate::core::state::{
    ActiveDownload, ChatMessage, HudKind, ScriptTile, SharedState, ShelfFile, now_epoch,
};
use crate::core::theme::{
    COLOR_ANTIGRAVITY, COLOR_CLAUDE, COLOR_CODEX, COLOR_GREEN, COLOR_HERMES, COLOR_RED,
    COLOR_TWITCH, COLOR_YOUTUBE, Rgba,
};
use crate::integrations::media::{send_media_command, MediaCmd};
use crate::integrations::system::{record_clipboard_entry, write_clipboard_text};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

const MAX_HTTP_CONNS: usize = 16;
static NOTIFY_ACTIVE_CONNS: AtomicUsize = AtomicUsize::new(0);
static PHONE_ACTIVE_CONNS: AtomicUsize = AtomicUsize::new(0);

struct ConnGuard(&'static AtomicUsize);
impl ConnGuard {
    fn try_acquire(counter: &'static AtomicUsize) -> Option<Self> {
        let mut cur = counter.load(Ordering::Relaxed);
        loop {
            if cur >= MAX_HTTP_CONNS {
                return None;
            }
            match counter.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) => return Some(Self(counter)),
                Err(next) => cur = next,
            }
        }
    }
}
impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn is_allowed_localhost_host(host_val: &str) -> bool {
    let h = host_val.trim().to_ascii_lowercase();
    let bare = if h.starts_with('[') {
        h.split(']').next().unwrap_or("").trim_start_matches('[')
    } else {
        h.split(':').next().unwrap_or("")
    };
    matches!(bare, "127.0.0.1" | "localhost" | "::1")
}

fn is_private_lan_ip(ip: &str) -> bool {
    let clean = ip.trim().trim_start_matches("::ffff:");
    if clean == "127.0.0.1" || clean == "::1" || clean.starts_with("10.") || clean.starts_with("192.168.") {
        return true;
    }
    if let Some(rest) = clean.strip_prefix("172.") {
        if let Some(second) = rest.split('.').next().and_then(|x| x.parse::<u8>().ok()) {
            return (16..=31).contains(&second);
        }
    }
    let low = clean.to_ascii_lowercase();
    low.starts_with("fe80:") || low.starts_with("fc") || low.starts_with("fd")
}

fn header_ua_hash(hdr_str: &str) -> String {
    let ua = hdr_str
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("user-agent") {
                Some(v.trim())
            } else {
                None
            }
        })
        .unwrap_or("");
    let mut h = 14695981039346656037u64;
    for b in ua.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    format!("{:016x}", h)
}

fn has_windock_client_header(hdr_str: &str) -> bool {
    hdr_str.lines().any(|l| {
        if let Some((k, v)) = l.split_once(':') {
            k.trim().eq_ignore_ascii_case("x-windock-client") && v.trim() == "1"
        } else {
            false
        }
    })
}

fn sanitize_header_filename(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '\\' | '/' | ';' | '\r' | '\n'))
        .take(120)
        .collect();
    let trimmed = clean.trim().trim_start_matches('.');
    if trimmed.is_empty() { "file.bin".to_string() } else { trimmed.to_string() }
}

static OBS_CMD_TX: OnceLock<Sender<&'static str>> = OnceLock::new();

/// Sends a real OBS WebSocket v5 request (`"ToggleRecord"` or `"ToggleStream"`)
pub fn send_obs_command(request_type: &'static str) {
    if let Some(tx) = OBS_CMD_TX.get() {
        let _ = tx.send(request_type);
    }
}

/// Detects the machine's primary LAN IPv4 address for Phone Share & PC Deck QR codes
pub fn local_lan_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    Some(sock.local_addr().ok()?.ip().to_string())
}

/// 1. Local Notify & AI Agents HTTP Endpoint on 127.0.0.1:47823
///    Exact WinDock security model: rejects browser Origin headers; only local scripts/agents allowed!
pub fn spawn_notify_endpoint(state: SharedState) {
    thread::Builder::new()
        .name("np-notify-endpoint".into())
        .spawn(move || {
            let port = state.read().map(|s| s.settings.notify_port).unwrap_or(47823);
            let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) else {
                // If original WinDock already owns 47823, bind next available port cleanly
                let Ok(alt) = TcpListener::bind(("127.0.0.1", port.saturating_add(1))) else { return };
                serve_notify_loop(alt, state);
                return;
            };
            serve_notify_loop(listener, state);
        })
        .ok();
}

fn serve_notify_loop(listener: TcpListener, state: SharedState) {
    for mut stream in listener.incoming().flatten() {
        let Some(guard) = ConnGuard::try_acquire(&NOTIFY_ACTIVE_CONNS) else {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
            let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: 4\r\n\r\nBusy");
            continue;
        };
        let st = state.clone();
        if thread::Builder::new()
            .name("np-notify-req".into())
            .spawn(move || {
                let _g = guard;
                handle_notify_request(stream, st);
            })
            .is_err()
        {
            // guard dropped automatically on spawn error
        }
    }
}

fn handle_notify_request(mut stream: TcpStream, state: SharedState) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut header_end: Option<usize> = None;
    let mut content_len: usize = 0;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let hdr_txt = String::from_utf8_lossy(&raw[..pos]);
                        let mut wants_continue = false;
                        for l in hdr_txt.lines() {
                            let low = l.to_ascii_lowercase();
                            if let Some(v) = low.strip_prefix("content-length:") {
                                content_len = v.trim().parse::<usize>().unwrap_or(0).min(1024 * 1024);
                            } else if low.starts_with("expect:") && low.contains("100-continue") {
                                wants_continue = true;
                            }
                        }
                        if wants_continue && raw.len() < pos + 4 + content_len {
                            let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                        }
                    }
                }
                if let Some(he) = header_end {
                    if raw.len() >= he + content_len {
                        break;
                    }
                }
                if raw.len() > 1024 * 1024 {
                    break;
                }
            }
        }
    }
    let Some(he) = header_end else { return };
    let hdr_str = String::from_utf8_lossy(&raw[..he]);
    let first = hdr_str.lines().next().unwrap_or("");
    let path = first.split_whitespace().nth(1).unwrap_or("/");

    // Refuse browser requests (Origin / Sec-Fetch-Site: cross-site) AND DNS rebinding (non-localhost Host)
    let mut bad_client = false;
    for l in hdr_str.lines() {
        let low = l.to_ascii_lowercase();
        if low.starts_with("origin:") {
            bad_client = true;
            break;
        }
        if let Some(sfs) = low.strip_prefix("sec-fetch-site:") {
            if sfs.trim() == "cross-site" {
                bad_client = true;
                break;
            }
        }
        if let Some(host_val) = low.strip_prefix("host:") {
            if !is_allowed_localhost_host(host_val) {
                bad_client = true;
                break;
            }
        }
    }
    if bad_client {
        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\nContent-Length: 15\r\n\r\nBrowser refused");
        return;
    }

    let body_slice = &raw[he..raw.len().min(he + content_len)];
    let body_owned = String::from_utf8_lossy(body_slice);
    let body = body_owned.trim();
    let json: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);

    let (notify_on, agents_on) = state
        .read()
        .map(|s| (s.settings.notify_endpoint, s.settings.agents_enabled))
        .unwrap_or((true, true));

    if path.starts_with("/agent") {
        if !agents_on {
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 15\r\n\r\nAgents disabled");
            return;
        }
        let query_source = path
            .split_once('?')
            .and_then(|(_, q)| {
                q.split('&')
                    .find_map(|kv| kv.strip_prefix("source="))
                    .map(|s| s.replace("%20", " "))
            });
        crate::integrations::agents::ingest_agent_hook_payload(
            &state,
            query_source.as_deref(),
            body,
        );
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{}");
        return;
    } else if !notify_on {
        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 17\r\n\r\nEndpoint disabled");
        return;
    } else if path.starts_with("/tile") {
        let key = json.get("key").and_then(|x| x.as_str()).unwrap_or("script").to_string();
        let title = json.get("title").and_then(|x| x.as_str()).unwrap_or(&key).to_string();
        let value = json.get("value").and_then(|x| x.as_str()).unwrap_or("ok").to_string();
        let status = json.get("status").and_then(|x| x.as_str()).unwrap_or("ok").to_string();
        if let Ok(mut st) = state.write() {
            st.tiles.retain(|t| t.key != key);
            st.tiles.insert(0, ScriptTile { key, title, value, status, updated_epoch: now_epoch() });
            st.needs_redraw = true;
        }
        crate::core::state::notify_ui_wakeup();
    } else if path.starts_with("/shelf") {
        if let Some(fp) = json.get("path").and_then(|x| x.as_str()) {
            let p = PathBuf::from(fp);
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| fp.to_string());
            let ext = p.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| "FILE".into());
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if let Ok(mut st) = state.write() {
                st.shelf.insert(0, ShelfFile { id: now_epoch() as u64, name: name.clone(), path: fp.to_string(), size_bytes: size, ext, media_info: None, selected: false });
                st.push_hud(HudKind::DownloadDone, format!("{} is on the shelf", name), "From script", None, Some(COLOR_GREEN), 2400);
            }
        }
    } else {
        let app = json.get("app").and_then(|x| x.as_str()).unwrap_or("Script").to_string();
        let title = json.get("title").and_then(|x| x.as_str()).unwrap_or(&app).to_string();
        let sub = json.get("body").or_else(|| json.get("message")).and_then(|x| x.as_str()).unwrap_or(body).to_string();
        let icon_hint = json.get("icon").and_then(|x| x.as_str());
        let icon = crate::integrations::app_icons::resolve_app_icon(&app, icon_hint);
        if let Ok(mut st) = state.write() {
            let ms = (st.settings.notification_seconds.max(2) as u64) * 1000;
            st.push_app_notification(app, title, sub, icon, COLOR_ANTIGRAVITY, None, ms);
        }
    }

    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: 11\r\n\r\n{\"ok\":true}");
}

/// 2. LAN Phone Share & PC Deck HTTP Server (scan QR from phone on same Wi-Fi!)
pub fn spawn_phone_deck_server(state: SharedState) {
    thread::Builder::new()
        .name("np-phone-deck".into())
        .spawn(move || {
            let Some(ip) = local_lan_ip() else { return };
            let Ok(listener) = TcpListener::bind(("0.0.0.0", 0)) else { return };
            let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
            if let Ok(mut st) = state.write() {
                st.phone_deck.phone_server_url = Some(format!("http://{}:{}/phone", ip, port));
                st.phone_deck.deck_server_url = Some(format!("http://{}:{}/deck", ip, port));
            }
            for mut stream in listener.incoming().flatten() {
                let Some(guard) = ConnGuard::try_acquire(&PHONE_ACTIVE_CONNS) else {
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                    let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: 4\r\n\r\nBusy");
                    continue;
                };
                let st = state.clone();
                let _ = thread::Builder::new()
                    .name("np-phone-req".into())
                    .spawn(move || {
                        let _g = guard;
                        handle_phone_deck_http(stream, st);
                    });
            }
        })
        .ok();
}

fn extract_session_token(hdr_str: &str) -> String {
    for line in hdr_str.lines() {
        let low = line.to_ascii_lowercase();
        if let Some(rest) = low.strip_prefix("cookie:") {
            let raw_val = &line[line.len() - rest.len()..];
            for part in raw_val.split(';') {
                let p = part.trim();
                if let Some(tok) = p.strip_prefix("np_session=") {
                    return tok.trim().to_string();
                }
            }
        } else if let Some(rest) = low.strip_prefix("x-np-token:") {
            return line[line.len() - rest.len()..].trim().to_string();
        }
    }
    String::new()
}

fn friendly_slot_label(cmd: &str, idx: usize) -> String {
    match cmd.trim() {
        "" => format!("Slot {}", idx + 1),
        "wt" => "Terminal".into(),
        "explorer" => "Explorer".into(),
        "notepad" => "Notepad".into(),
        "calc" => "Calculator".into(),
        "ms-settings:" => "Settings".into(),
        "taskmgr" => "Task Mgr".into(),
        other => std::path::Path::new(other)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| other.to_string()),
    }
}

fn handle_phone_deck_http(mut stream: TcpStream, state: SharedState) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut header_end: Option<usize> = None;
    let mut content_len: usize = 0;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let hdr_txt = String::from_utf8_lossy(&raw[..pos]);
                        let mut wants_continue = false;
                        for l in hdr_txt.lines() {
                            let low = l.to_ascii_lowercase();
                            if let Some(v) = low.strip_prefix("content-length:") {
                                content_len = v.trim().parse::<usize>().unwrap_or(0).min(16 * 1024 * 1024);
                            } else if low.starts_with("expect:") && low.contains("100-continue") {
                                wants_continue = true;
                            }
                        }
                        if wants_continue && raw.len() < pos + 4 + content_len {
                            let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                        }
                    }
                }
                if let Some(he) = header_end {
                    if raw.len() >= he + content_len {
                        break;
                    }
                }
                if raw.len() > 16 * 1024 * 1024 {
                    break;
                }
            }
        }
    }
    let Some(he) = header_end else { return };
    let hdr_str = String::from_utf8_lossy(&raw[..he]);
    let body_bytes = &raw[he..raw.len().min(he + content_len)];
    let first = hdr_str.lines().next().unwrap_or("");
    let path = first.split_whitespace().nth(1).unwrap_or("/");
    let body = String::from_utf8_lossy(body_bytes);
    let token = extract_session_token(&hdr_str);

    let peer_ip = stream
        .peer_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "unknown".into());
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    if !is_private_lan_ip(&peer_ip) {
        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden");
        return;
    }
    let ua_hash = header_ua_hash(&hdr_str);
    let is_post = first.starts_with("POST ");

    // 1. Public PIN Authentication Endpoint (`POST /api/auth`) with exponential lockout + PC confirmation!
    if path.starts_with("/api/auth") {
        let j: serde_json::Value = serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
        let pin = j.get("pin").and_then(|x| x.as_str()).unwrap_or("");
        let dev = j.get("device").and_then(|x| x.as_str()).unwrap_or("Phone").chars().take(32).collect::<String>();
        let res = if let Ok(mut st) = state.write() {
            let salt = st.hud_seq.wrapping_add(17);
            match st.phone_deck.request_pin_pair(pin, &dev, salt, &peer_ip, &ua_hash) {
                Ok(pair_id) => {
                    st.push_hud(
                        HudKind::DeviceConnected,
                        format!("Pair {}?", dev),
                        format!("{} wants to connect", peer_ip),
                        None,
                        Some(COLOR_GREEN),
                        12_000,
                    );
                    Ok(pair_id)
                }
                Err(msg) => Err(msg),
            }
        } else {
            Err("Busy".to_string())
        };
        match res {
            Ok(pair_id) => {
                let b = serde_json::json!({"ok": true, "pending": true, "pair_id": pair_id}).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                    b.len(), b
                );
                let _ = stream.write_all(resp.as_bytes());
            }
            Err(err) => {
                let code = if err.contains("Too many") || err.contains("Locked") { "429 Too Many Requests" } else { "401 Unauthorized" };
                let b = serde_json::json!({"ok": false, "error": err}).to_string();
                let resp = format!(
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                    code, b.len(), b
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        }
        return;
    }

    // 1b. Pairing Approval Polling Endpoint (`GET /api/pair-status?id=...`)
    if path.starts_with("/api/pair-status") {
        let pair_id = path.split("id=").nth(1).unwrap_or("").split('&').next().unwrap_or("");
        let (status, tok_opt) = state
            .write()
            .map(|mut st| st.phone_deck.take_pair_status(pair_id, &peer_ip, &ua_hash))
            .unwrap_or((2, None));
        let (status_s, extra_hdr) = match (status, tok_opt) {
            (1, Some(tok)) => (
                "approved",
                format!("Set-Cookie: np_session={}; HttpOnly; SameSite=Strict; Max-Age=86400; Path=/\r\n", tok),
            ),
            (0, _) => ("pending", String::new()),
            _ => ("denied", String::new()),
        };
        let b = serde_json::json!({"status": status_s}).to_string();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Content-Type-Options: nosniff\r\n{}Cache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            extra_hdr, b.len(), b
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    // 2. Logout / Revoke Endpoint
    if path.starts_with("/api/logout") {
        if let Ok(mut st) = state.write() {
            st.phone_deck.revoke_token(&token);
            st.mark_dirty(crate::core::state::DIRTY_ISLAND);
        }
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nSet-Cookie: np_session=; HttpOnly; SameSite=Strict; Max-Age=0; Path=/\r\nContent-Length: 2\r\n\r\nok");
        return;
    }

    let (authed, pc_name, deck_on, phone_on) = state
        .read()
        .map(|s| {
            let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Desk PC".into());
            (
                s.phone_deck.validate_token_for(&token, &peer_ip, &ua_hash),
                host,
                s.phone_deck.deck_enabled,
                s.settings.phone_share,
            )
        })
        .unwrap_or((false, "Desk PC".into(), true, true));

    // HTML routes: show PIN Lock Screen until paired, then modernized 5-tab Liquid Glass Phone Control UI!
    let is_html_route = path == "/" || path.starts_with("/deck") || path.starts_with("/phone");
    if is_html_route {
        let default_tab = if path.starts_with("/phone") { "pc" } else { "now" };
        let html = if authed {
            crate::integrations::phone_ui::render_phone_control_html(&pc_name, default_tab)
        } else {
            crate::integrations::phone_ui::render_pin_lock_html(&pc_name, if path.starts_with("/phone") { "phone" } else { "deck" })
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            html.len(),
            html
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    // Enforce PIN-paired session token (+ custom CSRF header on POSTs) on EVERY control/API endpoint!
    if !authed || (is_post && !has_windock_client_header(&hdr_str)) {
        let err_body = if !authed { r#"{"error":"PIN required"}"# } else { r#"{"error":"Missing client header"}"# };
        let resp = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            err_body.len(),
            err_body
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    // 3. Live PC State JSON (`GET /api/state`)
    if path.starts_with("/api/state") {
        let payload = if let Ok(st) = state.read() {
            let c = st.media.album_color;
            let rgb = format!("{},{},{}", (c.r * 255.0) as u8, (c.g * 255.0) as u8, (c.b * 255.0) as u8);
            let slots: Vec<String> = st
                .settings
                .launch_apps
                .iter()
                .enumerate()
                .map(|(i, cmd)| friendly_slot_label(cmd, i))
                .collect();
            let shelf: Vec<serde_json::Value> = st
                .shelf
                .iter()
                .take(12)
                .map(|f| serde_json::json!({"name": f.name, "kb": (f.size_bytes / 1024).max(1)}))
                .collect();
            let clips: Vec<String> = if st.settings.phone_share_copied_text {
                st.clipboard.iter().take(8).map(|c| c.text.clone()).collect()
            } else {
                Vec::new()
            };
            serde_json::json!({
                "media": {
                    "title": st.media.title,
                    "artist": st.media.artist,
                    "playing": st.media.is_playing,
                    "pos": st.media.position_sec,
                    "dur": st.media.duration_sec,
                    "has_art": st.media.thumbnail_rgba.is_some(),
                    "rgb": rgb,
                },
                "volume": st.telemetry.volume,
                "muted": st.telemetry.muted,
                "mic_muted": st.telemetry.mic_muted,
                "timer_running": st.timer_running,
                "timer_secs": st.timer_remaining_secs,
                "obs_recording": st.obs.recording,
                "slots": slots,
                "shelf": shelf,
                "clips": clips,
            })
            .to_string()
        } else {
            "{}".into()
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    // 4. Live GSMTC Album Cover PNG (`GET /api/art`)
    if path.starts_with("/api/art") {
        let thumb_opt = state.read().ok().and_then(|s| s.media.thumbnail_rgba.clone());
        if let Some((w, h, rgba)) = thumb_opt {
            let mut png_bytes = Vec::new();
            let ok = {
                let mut enc = png::Encoder::new(&mut png_bytes, w, h);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().and_then(|mut wr| wr.write_image_data(&rgba)).is_ok()
            };
            if ok && !png_bytes.is_empty() {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: no-store\r\nContent-Length: {}\r\n\r\n",
                    png_bytes.len()
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.write_all(&png_bytes);
                return;
            }
        }
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        return;
    }

    if path.starts_with("/api/upload") {
        if !phone_on {
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 8\r\n\r\ndisabled");
            return;
        }
        let raw_name = path
            .split_once("name=")
            .map(|(_, r)| r.split('&').next().unwrap_or("phone_file.bin"))
            .unwrap_or("phone_file.bin");
        let clean_name: String = raw_name
            .replace("%20", " ")
            .replace("..", "_")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' '))
            .take(120)
            .collect();
        let trimmed_name = clean_name.trim().trim_start_matches('.');
        let fname = if trimmed_name.is_empty() || trimmed_name == "." || trimmed_name == ".." {
            format!("phone_{}.bin", now_epoch())
        } else {
            trimmed_name.to_string()
        };
        let dl_dir = std::env::var("USERPROFILE")
            .map(|u| PathBuf::from(u).join("Downloads").join("WinDock"))
            .unwrap_or_else(|_| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&dl_dir);
        let dest = dl_dir.join(&fname);
        if dest.parent() != Some(dl_dir.as_path()) {
            let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 8\r\n\r\nbad name");
            return;
        }
        if std::fs::write(&dest, body_bytes).is_ok() {
            let ext = dest.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| "FILE".into());
            let sz = body_bytes.len() as u64;
            if let Ok(mut st) = state.write() {
                st.phone_deck.received_count += 1;
                st.shelf.insert(
                    0,
                    ShelfFile {
                        id: now_epoch() as u64,
                        name: fname.clone(),
                        path: dest.to_string_lossy().into_owned(),
                        size_bytes: sz,
                        ext,
                        media_info: crate::integrations::media::probe_image_dimensions_wic(&dest),
                        selected: false,
                    },
                );
                st.push_hud(HudKind::DownloadDone, "From your phone", format!("{} is on the shelf", fname), None, Some(COLOR_GREEN), 2800);
            }
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        } else {
            let _ = stream.write_all(b"HTTP/1.1 500 Error\r\nContent-Length: 3\r\n\r\nerr");
        }
        return;
    }

    if path.starts_with("/clips") {
        let clips_json: Vec<String> = state
            .read()
            .map(|s| {
                if s.settings.phone_share_copied_text {
                    s.clipboard.iter().take(8).map(|c| c.text.clone()).collect()
                } else {
                    Vec::new()
                }
            })
            .unwrap_or_default();
        let body_out = serde_json::to_string(&clips_json).unwrap_or_else(|_| "[]".into());
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\n\r\n{}",
            body_out.len(),
            body_out
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    if path.starts_with("/api/send-text") {
        let text = body.trim().to_string();
        if !text.is_empty() {
            write_clipboard_text(&text);
            record_clipboard_entry(&state, text.clone());
            if let Ok(mut st) = state.write() {
                st.phone_deck.received_count += 1;
                st.push_hud(
                    HudKind::Copied,
                    "From your phone",
                    format!("On the clipboard: {}", text.chars().take(40).collect::<String>()),
                    None,
                    Some(COLOR_GREEN),
                    2400,
                );
            }
        }
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        return;
    }

    if path.starts_with("/api/deck/") {
        if !deck_on {
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 8\r\n\r\ndisabled");
            return;
        }
        let cmd = &path["/api/deck/".len()..];
        if let Some(q) = cmd.strip_prefix("move?") {
            let (mut dx, mut dy) = (0i32, 0i32);
            for kv in q.split('&') {
                if let Some(v) = kv.strip_prefix("dx=") { dx = v.parse().unwrap_or(0); }
                if let Some(v) = kv.strip_prefix("dy=") { dy = v.parse().unwrap_or(0); }
            }
            crate::integrations::system::send_mouse_move(dx.clamp(-120, 120), dy.clamp(-120, 120));
        } else if let Some(q) = cmd.strip_prefix("scroll?") {
            let mut dy = 0i32;
            for kv in q.split('&') {
                if let Some(v) = kv.strip_prefix("dy=") { dy = v.parse().unwrap_or(0); }
            }
            crate::integrations::system::send_mouse_scroll(dy.clamp(-480, 480));
        } else if let Some(q) = cmd.strip_prefix("seek?") {
            if let Some(r_str) = q.strip_prefix("ratio=") {
                if let Ok(ratio) = r_str.parse::<f64>() {
                    let dur = state.read().map(|s| s.media.duration_sec).unwrap_or(180.0);
                    send_media_command(MediaCmd::SeekSeconds(ratio.clamp(0.0, 1.0) * dur));
                }
            }
        } else if let Some(q) = cmd.strip_prefix("vol?") {
            if let Some(v_str) = q.strip_prefix("v=") {
                if let Ok(v) = v_str.parse::<f32>() {
                    let v = v.clamp(0.0, 100.0);
                    crate::integrations::system::set_master_volume(v);
                    if let Ok(mut st) = state.write() {
                        st.telemetry.volume = v;
                        st.telemetry.muted = v < 0.5;
                    }
                }
            }
        } else if cmd == "type" {
            if !body.is_empty() {
                crate::integrations::system::send_unicode_text(&body);
            }
        } else if let Some(k) = cmd.strip_prefix("key/") {
            let vk: Option<u16> = match k {
                "enter" => Some(0x0D),
                "backspace" => Some(0x08),
                "space" => Some(0x20),
                "esc" => Some(0x1B),
                "left" => Some(0x25),
                "up" => Some(0x26),
                "right" => Some(0x27),
                "down" => Some(0x28),
                "f5" => Some(0x74),
                "f11" => Some(0x7A),
                "pgup" => Some(0x21),
                "pgdn" => Some(0x22),
                _ => None,
            };
            if let Some(code) = vk {
                crate::integrations::system::send_vk_key(code);
            }
        } else if let Some(slot_s) = cmd.strip_prefix("slot/") {
            if let Ok(idx) = slot_s.parse::<usize>() {
                let target = state.read().ok().and_then(|s| s.settings.launch_apps.get(idx).cloned());
                if let Some(t) = target.filter(|s| !s.is_empty()) {
                    crate::integrations::system::shell_open(&t);
                }
            }
        } else {
            match cmd {
                "playpause" | "media:play-pause" | "movie:play" => send_media_command(MediaCmd::TogglePlayPause),
                "next" | "media:next" => send_media_command(MediaCmd::Next),
                "prev" | "media:prev" => send_media_command(MediaCmd::Previous),
                "vol-up" => {
                    let cur = state.read().map(|s| s.telemetry.volume).unwrap_or(50.0);
                    crate::integrations::system::set_master_volume((cur + 6.0).min(100.0));
                }
                "vol-down" => {
                    let cur = state.read().map(|s| s.telemetry.volume).unwrap_or(50.0);
                    crate::integrations::system::set_master_volume((cur - 6.0).max(0.0));
                }
                "mute" => { crate::integrations::system::toggle_master_mute(); }
                "click/left" => crate::integrations::system::send_mouse_click(false),
                "click/right" => crate::integrations::system::send_mouse_click(true),
                "pc:mic" => { crate::integrations::system::toggle_mic_mute(); }
                "pc:output" => crate::integrations::system::cycle_audio_output(&state),
                "pc:timer" => {
                    if let Ok(mut st) = state.write() {
                        st.timer_running = !st.timer_running;
                        st.needs_redraw = true;
                    }
                }
                "obs:rec" => send_obs_command("ToggleRecord"),
                "game:shot" => { crate::integrations::system::capture_screenshot_to_shelf(&state); }
                "sys:lock" => crate::integrations::system::system_lock(),
                "sys:sleep" => crate::integrations::system::system_sleep(),
                _ => {}
            }
        }
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        return;
    }

    if path.starts_with("/download/") {
        if let Ok(idx) = path["/download/".len()..].parse::<usize>() {
            let file_opt = state.read().ok().and_then(|s| s.shelf.get(idx).cloned());
            if let Some(f) = file_opt {
                if let Ok(mut file) = std::fs::File::open(&f.path) {
                    const MAX_DL_BYTES: u64 = 64 * 1024 * 1024;
                    let file_len = file.metadata().map(|m| m.len()).unwrap_or(0);
                    if file_len > MAX_DL_BYTES {
                        let _ = stream.write_all(b"HTTP/1.1 413 Payload Too Large\r\nConnection: close\r\nContent-Length: 14\r\n\r\nFile > 64 MiB.");
                        return;
                    }
                    let safe_fn = sanitize_header_filename(&f.name);
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nX-Content-Type-Options: nosniff\r\nContent-Disposition: attachment; filename=\"{}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        safe_fn, file_len
                    );
                    if stream.write_all(hdr.as_bytes()).is_ok() {
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                        let mut buf = [0u8; 65536];
                        let mut sent_total = 0u64;
                        while sent_total < file_len {
                            let Ok(n) = file.read(&mut buf) else { break };
                            if n == 0 {
                                break;
                            }
                            if stream.write_all(&buf[..n]).is_err() {
                                break;
                            }
                            sent_total += n as u64;
                        }
                        if let Ok(mut st) = state.write() {
                            st.phone_deck.sent_count += 1;
                        }
                    }
                    return;
                }
            }
        }
    }

    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\n\r\nNot Found");
}

/// 3. Downloads & Video/Photo Export Folder Watcher
pub fn spawn_folder_watcher(state: SharedState) {
    thread::Builder::new()
        .name("np-folder-watch".into())
        .spawn(move || {
            let mut sizes: HashMap<PathBuf, (u64, Instant)> = HashMap::new();
            let dl_dir = std::env::var("USERPROFILE")
                .map(|u| PathBuf::from(u).join("Downloads"))
                .unwrap_or_default();

            loop {
                let (watch_dl, export_cfg) = state
                    .read()
                    .map(|s| (s.settings.show_download_activity, s.settings.export_folders.clone()))
                    .unwrap_or((true, String::new()));

                let mut dirs: Vec<(PathBuf, bool)> = Vec::new();
                if watch_dl && dl_dir.exists() {
                    dirs.push((dl_dir.clone(), false));
                }
                for raw in export_cfg.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    dirs.push((PathBuf::from(raw), true));
                }

                let mut growing: Option<ActiveDownload> = None;
                for (dir, is_export) in dirs {
                    if let Ok(entries) = std::fs::read_dir(&dir) {
                        for e in entries.flatten() {
                            let p = e.path();
                            let Ok(meta) = e.metadata() else { continue };
                            if !meta.is_file() { continue; }
                            let sz = meta.len();
                            let now = Instant::now();
                            if let Some((prev_sz, prev_t)) = sizes.get(&p) {
                                if sz > *prev_sz {
                                    let dt = now.duration_since(*prev_t).as_secs_f64().max(0.2);
                                    let speed = (sz - *prev_sz) as f64 / dt;
                                    growing = Some(ActiveDownload {
                                        filename: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                                        size_bytes: sz,
                                        speed_bps: speed,
                                        is_export,
                                        last_seen: now,
                                    });
                                }
                            }
                            sizes.insert(p, (sz, now));
                        }
                    }
                }

                if let Ok(mut st) = state.write() {
                    let was = st.active_download.clone();
                    if let Some(g) = growing {
                        st.active_download = Some(g);
                        st.needs_redraw = true;
                    } else if let Some(prev) = was {
                        if prev.last_seen.elapsed() > Duration::from_secs(3) {
                            let title = if prev.is_export { "Export done" } else { "Download finished" };
                            st.active_download = None;
                            st.push_hud(HudKind::DownloadDone, title, prev.filename, None, Some(COLOR_GREEN), 3200);
                        }
                    }
                }

                thread::sleep(Duration::from_millis(1200));
            }
        })
        .ok();
}

/// 4. OBS Studio WebSocket v5 Client + Twitch Read-Only IRC Stream Chat Client
pub fn spawn_obs_and_chat(state: SharedState) {
    // OBS WebSocket v5 monitor + real command dispatch (ToggleRecord / ToggleStream)
    let (obs_tx, obs_rx): (Sender<&'static str>, Receiver<&'static str>) = mpsc::channel();
    let _ = OBS_CMD_TX.set(obs_tx);
    let st_obs = state.clone();
    thread::Builder::new()
        .name("np-obs-ws".into())
        .spawn(move || loop {
            // Drain any stale commands when disconnected
            while obs_rx.try_recv().is_ok() {}
            let (enabled, auto, mut port, mut pass) = st_obs
                .read()
                .map(|s| (s.settings.obs_enabled, s.settings.obs_auto, s.settings.obs_port, s.settings.obs_password.clone()))
                .unwrap_or((false, true, 4455, String::new()));

            if enabled {
                if auto {
                    if let Ok(appdata) = std::env::var("APPDATA") {
                        let cfg = PathBuf::from(appdata).join(r"obs-studio\plugin_config\obs-websocket\config.json");
                        if let Ok(raw) = std::fs::read_to_string(cfg) {
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                                if let Some(p) = v.get("server_port").and_then(|x| x.as_u64()) {
                                    port = p as u16;
                                }
                                if let Some(pw) = v.get("server_password").and_then(|x| x.as_str()) {
                                    pass = pw.to_string();
                                }
                            }
                        }
                    }
                }
                let _ = run_obs_session(port, &pass, &st_obs, &obs_rx);
                if let Ok(mut s) = st_obs.write() {
                    s.obs.connected = false;
                    s.obs.recording = false;
                    s.obs.streaming = false;
                }
            }
            thread::sleep(Duration::from_secs(5));
        })
        .ok();

    // Twitch anonymous read-only IRC chat reader
    let st_chat = state.clone();
    thread::Builder::new()
        .name("np-twitch-chat".into())
        .spawn(move || {
            let mut active_chan = String::new();
            loop {
                let chan: String = st_chat
                    .read()
                    .map(|s| {
                        s.settings
                            .chat_twitch
                            .trim()
                            .trim_start_matches("https://www.twitch.tv/")
                            .trim_start_matches("twitch.tv/")
                            .trim_start_matches('#')
                            .chars()
                            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                            .take(32)
                            .collect::<String>()
                            .to_lowercase()
                    })
                    .unwrap_or_default();

                if chan.is_empty() {
                    active_chan.clear();
                    thread::sleep(Duration::from_secs(3));
                    continue;
                }

                if chan != active_chan {
                    active_chan = chan.clone();
                    if let Ok(mut s) = st_chat.write() {
                        s.chat_status = format!("{}: connecting…", chan);
                    }
                    if let Ok(mut stream) = TcpStream::connect("irc.chat.twitch.tv:6667") {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                        let _ = write!(
                            stream,
                            "CAP REQ :twitch.tv/tags\r\nPASS SCHMOOPIIE\r\nNICK justinfan47823\r\nJOIN #{}\r\n",
                            chan
                        );
                        if let Ok(mut s) = st_chat.write() {
                            s.chat_status = format!("{}: connected", chan);
                        }
                        let Ok(cloned) = stream.try_clone() else {
                            thread::sleep(Duration::from_secs(3));
                            continue;
                        };
                        let reader = BufReader::new(cloned);
                        for line in reader.lines().flatten() {
                            if line.starts_with("PING") {
                                let _ = stream.write_all(b"PONG :tmi.twitch.tv\r\n");
                                continue;
                            }
                            if line.contains(" PRIVMSG #") {
                                if let Some((author, col, msg)) = parse_twitch_privmsg(&line) {
                                    if let Ok(mut s) = st_chat.write() {
                                        s.hud_seq += 1;
                                        let id = s.hud_seq;
                                        s.chat_messages.push_front(ChatMessage {
                                            id,
                                            platform: "Twitch",
                                            author: author.clone(),
                                            color: col,
                                            text: msg.clone(),
                                        });
                                        while s.chat_messages.len() > 40 {
                                            s.chat_messages.pop_back();
                                        }
                                        if s.settings.chat_popups && !s.settings.chat_overlay {
                                            s.push_hud(HudKind::Notification, author, msg, None, Some(col), 2800);
                                        }
                                        s.needs_redraw = true;
                                    }
                                }
                            }
                            // Stop if user changed channel
                            let cur = st_chat.read().map(|s| s.settings.chat_twitch.to_lowercase()).unwrap_or_default();
                            if !cur.contains(&chan) {
                                break;
                            }
                        }
                    }
                }
                thread::sleep(Duration::from_secs(4));
            }
        })
        .ok();

    // YouTube Live Chat poller (when user enters a YouTube @handle, channel, or live video link)
    let st_yt = state.clone();
    thread::Builder::new()
        .name("np-youtube-chat".into())
        .spawn(move || {
            let mut active_yt = String::new();
            let mut continuation = String::new();
            loop {
                let raw = st_yt
                    .read()
                    .map(|s| s.settings.chat_youtube.trim().to_string())
                    .unwrap_or_default();
                if raw.is_empty() {
                    active_yt.clear();
                    continuation.clear();
                    thread::sleep(Duration::from_secs(5));
                    continue;
                }
                if raw != active_yt {
                    active_yt = raw.clone();
                    continuation.clear();
                    let url = if raw.starts_with("http") {
                        raw.clone()
                    } else if raw.starts_with('@') {
                        format!("https://www.youtube.com/{}/live", raw)
                    } else {
                        format!("https://www.youtube.com/@{}/live", raw)
                    };
                    if let Some(html) = crate::integrations::network_feeds::http_get_url(&url) {
                        if let Some(idx) = html.find("\"continuation\":\"") {
                            let rest = &html[idx + 16..];
                            if let Some(end) = rest.find('"') {
                                continuation = rest[..end].to_string();
                                if let Ok(mut s) = st_yt.write() {
                                    s.chat_status = format!("YouTube: connected");
                                }
                            }
                        } else if let Ok(mut s) = st_yt.write() {
                            s.chat_status = "YouTube: not live right now".into();
                        }
                    }
                }
                if !continuation.is_empty() {
                    let payload = serde_json::json!({
                        "context": {"client": {"clientName": "WEB", "clientVersion": "2.20250101.00.00"}},
                        "continuation": continuation
                    })
                    .to_string();
                    if let Some(resp) = crate::integrations::network_feeds::http_post_json(
                        "https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?prettyPrint=false",
                        &payload,
                    ) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&resp) {
                            if let Some(actions) = v.pointer("/continuationContents/liveChatContinuation/actions").and_then(|x| x.as_array()) {
                                for a in actions {
                                    if let Some(r) = a.pointer("/addChatItemAction/item/liveChatTextMessageRenderer") {
                                        let author = r.pointer("/authorName/simpleText").and_then(|x| x.as_str()).unwrap_or("Viewer").to_string();
                                        let text: String = r.pointer("/message/runs").and_then(|x| x.as_array())
                                            .map(|runs| runs.iter().filter_map(|run| run.get("text").and_then(|t| t.as_str())).collect())
                                            .unwrap_or_default();
                                        if !text.is_empty() {
                                            if let Ok(mut s) = st_yt.write() {
                                                s.hud_seq += 1;
                                                let id = s.hud_seq;
                                                s.chat_messages.push_front(ChatMessage {
                                                    id,
                                                    platform: "YouTube",
                                                    author: author.clone(),
                                                    color: COLOR_YOUTUBE,
                                                    text: text.clone(),
                                                });
                                                while s.chat_messages.len() > 40 { s.chat_messages.pop_back(); }
                                                if s.settings.chat_popups && !s.settings.chat_overlay {
                                                    s.push_hud(HudKind::Notification, author, text, None, Some(COLOR_YOUTUBE), 2800);
                                                }
                                                s.needs_redraw = true;
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(next_c) = v.pointer("/continuationContents/liveChatContinuation/continuations/0/invalidationContinuationData/continuation")
                                .or_else(|| v.pointer("/continuationContents/liveChatContinuation/continuations/0/timedContinuationData/continuation"))
                                .and_then(|x| x.as_str())
                            {
                                continuation = next_c.to_string();
                            }
                        }
                    }
                    thread::sleep(Duration::from_secs(4));
                } else {
                    thread::sleep(Duration::from_secs(30));
                }
            }
        })
        .ok();
}

fn parse_twitch_privmsg(line: &str) -> Option<(String, Rgba, String)> {
    let mut color = COLOR_TWITCH;
    let mut display_name = String::new();
    let rest = if let Some(after_at) = line.strip_prefix('@') {
        let (tags, r) = after_at.split_once(' ')?;
        for kv in tags.split(';') {
            if let Some((k, v)) = kv.split_once('=') {
                if k == "color" && v.len() == 7 && v.starts_with('#') {
                    if let Ok(hex) = u32::from_str_radix(&v[1..], 16) {
                        color = Rgba::hex(hex);
                    }
                } else if k == "display-name" && !v.is_empty() {
                    display_name = v.to_string();
                }
            }
        }
        r
    } else {
        line
    };
    let (_, after_priv) = rest.split_once(" PRIVMSG #")?;
    let (_, msg) = after_priv.split_once(" :")?;
    if display_name.is_empty() {
        display_name = rest.trim_start_matches(':').split('!').next().unwrap_or("viewer").to_string();
    }
    Some((display_name, color, msg.to_string()))
}

/// Minimal pure-Rust RFC 6455 WebSocket handshake + OBS WebSocket v5 auth & bidirectional commands
fn run_obs_session(
    port: u16,
    password: &str,
    state: &SharedState,
    cmd_rx: &Receiver<&'static str>,
) -> std::io::Result<()> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_millis(400)))?;
    let req = format!(
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        port
    );
    stream.write_all(req.as_bytes())?;
    let mut hdr = [0u8; 1024];
    let n = stream.read(&mut hdr)?;
    if !String::from_utf8_lossy(&hdr[..n]).contains("101") {
        return Ok(());
    }
    if let Ok(mut s) = state.write() {
        s.obs.connected = true;
    }

    // Read Hello (op=0) & send Identify (op=1) with OBS v5 SHA256 challenge auth
    if let Some(hello) = ws_read_text(&mut stream) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&hello) {
            let auth = if let (Some(chal), Some(salt)) = (
                v.pointer("/d/authentication/challenge").and_then(|x| x.as_str()),
                v.pointer("/d/authentication/salt").and_then(|x| x.as_str()),
            ) {
                let b64 = base64::engine::general_purpose::STANDARD;
                let s1 = b64.encode(Sha256::digest(format!("{}{}", password, salt).as_bytes()));
                Some(b64.encode(Sha256::digest(format!("{}{}", s1, chal).as_bytes())))
            } else {
                None
            };
            let identify = match auth {
                Some(a) => serde_json::json!({"op": 1, "d": {"rpcVersion": 1, "authentication": a}}),
                None => serde_json::json!({"op": 1, "d": {"rpcVersion": 1}}),
            };
            ws_send_text(&mut stream, &identify.to_string())?;
        }
    }

    let mut req_seq = 1u64;
    loop {
        // 1. Send any queued OBS requests (ToggleRecord / ToggleStream)
        while let Ok(req_type) = cmd_rx.try_recv() {
            req_seq += 1;
            let payload = serde_json::json!({
                "op": 6,
                "d": { "requestType": req_type, "requestId": format!("np-{}", req_seq) }
            });
            if ws_send_text(&mut stream, &payload.to_string()).is_err() {
                return Ok(());
            }
        }
        // 2. Poll incoming OBS events (400ms read timeout keeps commands responsive)
        match ws_read_text_status(&mut stream) {
            WsRead::Msg(msg) => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&msg) {
                    let ev_type = v.pointer("/d/eventType").and_then(|x| x.as_str()).unwrap_or("");
                    if ev_type == "RecordStateChanged" {
                        let active = v.pointer("/d/eventData/outputActive").and_then(|x| x.as_bool()).unwrap_or(false);
                        if let Ok(mut s) = state.write() {
                            s.obs.recording = active;
                            s.obs.elapsed_secs = 0;
                            s.needs_redraw = true;
                        }
                    } else if ev_type == "StreamStateChanged" {
                        let active = v.pointer("/d/eventData/outputActive").and_then(|x| x.as_bool()).unwrap_or(false);
                        if let Ok(mut s) = state.write() {
                            s.obs.streaming = active;
                            s.needs_redraw = true;
                        }
                    } else if ev_type == "CurrentProgramSceneChanged" {
                        if let Some(sc) = v.pointer("/d/eventData/sceneName").and_then(|x| x.as_str()) {
                            if let Ok(mut s) = state.write() {
                                s.obs.scene = sc.to_string();
                                s.needs_redraw = true;
                            }
                        }
                    }
                }
            }
            WsRead::Timeout => continue,
            WsRead::Closed => break,
        }
    }
    Ok(())
}

enum WsRead {
    Msg(String),
    Timeout,
    Closed,
}

fn ws_read_text_status(stream: &mut TcpStream) -> WsRead {
    let mut h = [0u8; 2];
    match stream.read_exact(&mut h) {
        Ok(()) => {}
        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
            return WsRead::Timeout;
        }
        Err(_) => return WsRead::Closed,
    }
    let mut len = (h[1] & 0x7f) as usize;
    if len == 126 {
        let mut ext = [0u8; 2];
        if stream.read_exact(&mut ext).is_err() { return WsRead::Closed; }
        len = u16::from_be_bytes(ext) as usize;
    } else if len == 127 {
        let mut ext = [0u8; 8];
        if stream.read_exact(&mut ext).is_err() { return WsRead::Closed; }
        len = u64::from_be_bytes(ext) as usize;
    }
    if len > 256 * 1024 {
        return WsRead::Closed;
    }
    let mut payload = vec![0u8; len];
    if stream.read_exact(&mut payload).is_err() {
        return WsRead::Closed;
    }
    match String::from_utf8(payload) {
        Ok(s) => WsRead::Msg(s),
        Err(_) => WsRead::Timeout,
    }
}

fn ws_read_text(stream: &mut TcpStream) -> Option<String> {
    let mut h = [0u8; 2];
    stream.read_exact(&mut h).ok()?;
    let mut len = (h[1] & 0x7f) as usize;
    if len == 126 {
        let mut ext = [0u8; 2];
        stream.read_exact(&mut ext).ok()?;
        len = u16::from_be_bytes(ext) as usize;
    } else if len == 127 {
        let mut ext = [0u8; 8];
        stream.read_exact(&mut ext).ok()?;
        len = u64::from_be_bytes(ext) as usize;
    }
    if len > 256 * 1024 {
        return None;
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).ok()?;
    String::from_utf8(payload).ok()
}

fn ws_send_text(stream: &mut TcpStream, text: &str) -> std::io::Result<()> {
    let bytes = text.as_bytes();
    let mask = [0x37u8, 0xfa, 0x21, 0x3d];
    let mut frame = Vec::with_capacity(bytes.len() + 14);
    frame.push(0x81); // FIN + text
    if bytes.len() < 126 {
        frame.push(0x80 | bytes.len() as u8);
    } else {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, b) in bytes.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    stream.write_all(&frame)
}

/// Helper to seed default AI Agents + color mapping (matches WinDock theme specs 0x8b6dfb)
pub fn agent_brand_color(name: &str) -> Rgba {
    let l = name.to_lowercase();
    if l.contains("claude") { COLOR_CLAUDE }
    else if l.contains("codex") || l.contains("openai") { COLOR_CODEX }
    else if l.contains("hermes") { COLOR_HERMES }
    else if l.contains("antigravity") { COLOR_ANTIGRAVITY }
    else if l.contains("error") { COLOR_RED }
    else { COLOR_ANTIGRAVITY }
}
