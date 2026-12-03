//! Native GitHub Releases Auto-Updater for WinDock (`Aetherials1/WinDock`)
//! Zero extra crates: uses native Windows WinHTTP + sha2 + serde_json to check for
//! new releases, stream-download `windock.exe` with live % progress, verify SHA-256
//! checksums, atomically swap the executable, and relaunch seamlessly!

use crate::core::config::Settings;
use crate::core::state::{
    notify_ui_wakeup, HudKind, SharedState, UpdateStatus, DIRTY_ALL, DIRTY_CTXMENU, DIRTY_ISLAND,
    DIRTY_SETTINGS,
};
use crate::core::theme::{COLOR_AMBER, COLOR_GREEN, COLOR_RED};
use crate::integrations::system::set_windows_taskbar_visible;
use sha2::{Digest, Sha256};
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;
use windows::core::{PCWSTR, HSTRING};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};

pub const GITHUB_REPO: &str = "Aetherials1/WinDock";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

static CHECK_BUSY: AtomicBool = AtomicBool::new(false);
static INSTALL_BUSY: AtomicBool = AtomicBool::new(false);
static QUIT_CALLBACK: OnceLock<fn()> = OnceLock::new();

pub fn register_update_quit(f: fn()) {
    let _ = QUIT_CALLBACK.set(f);
}

/// Compares semantic versions like `"1.0.0"` vs `"v1.0.2"` (returns true if `candidate > current`).
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let clean = s
            .trim()
            .trim_start_matches(['v', 'V'])
            .split(['-', '+'])
            .next()
            .unwrap_or("");
        let mut it = clean.split('.');
        let maj = it.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
        let min = it.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
        let pat = it.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
        (maj, min, pat)
    };
    parse(candidate) > parse(current)
}

/// Spawns silent background update checker (checks 5s after startup and every 6 hours thereafter).
pub fn spawn_update_checker(state: SharedState) {
    thread::Builder::new()
        .name("wd-update-loop".into())
        .spawn(move || {
            thread::sleep(Duration::from_secs(5));
            loop {
                check_for_updates_async(state.clone(), true);
                thread::sleep(Duration::from_secs(6 * 3600));
            }
        })
        .ok();
}

/// Checks GitHub Releases (`Aetherials1/WinDock`) asynchronously for a newer version.
pub fn check_for_updates_async(state: SharedState, silent: bool) {
    if INSTALL_BUSY.load(Ordering::SeqCst) || CHECK_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    if !silent {
        if let Ok(mut st) = state.write() {
            st.updater.status = UpdateStatus::Checking;
            st.updater.message = "Checking GitHub Releases...".into();
            st.mark_dirty(DIRTY_SETTINGS | DIRTY_CTXMENU);
        }
        notify_ui_wakeup();
    }

    thread::Builder::new()
        .name("wd-update-check".into())
        .spawn(move || {
            let api_url = format!("https://api.github.com/repos/{}/releases/latest", GITHUB_REPO);
            let hdrs = "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
            let res = winhttp_get_bytes(&api_url, hdrs, 2 * 1024 * 1024, |_, _| {});

            match res {
                Ok((200, bytes)) => {
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        let tag = v
                            .get("tag_name")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let clean_ver = tag.trim_start_matches(['v', 'V']).to_string();
                        let release_url = v
                            .get("html_url")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string();
                        let notes_raw = v.get("body").and_then(|x| x.as_str()).unwrap_or("").trim();
                        let notes: String = notes_raw
                            .lines()
                            .map(|l| l.trim().trim_start_matches(['#', '-', '*', ' ']))
                            .filter(|l| !l.is_empty())
                            .take(2)
                            .collect::<Vec<_>>()
                            .join(" · ")
                            .chars()
                            .take(140)
                            .collect();

                        let mut exe_url = String::new();
                        let mut sha_url: Option<String> = None;
                        if let Some(assets) = v.get("assets").and_then(|x| x.as_array()) {
                            for a in assets {
                                let name = a
                                    .get("name")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_ascii_lowercase();
                                let dl = a
                                    .get("browser_download_url")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("");
                                if dl.is_empty() {
                                    continue;
                                }
                                if name == "windock.exe" || (exe_url.is_empty() && name.ends_with(".exe")) {
                                    exe_url = dl.to_string();
                                } else if name.contains("sha256") || name.ends_with(".sha256") {
                                    sha_url = Some(dl.to_string());
                                }
                            }
                        }

                        if !clean_ver.is_empty() && is_newer_version(CURRENT_VERSION, &clean_ver) && !exe_url.is_empty() {
                            if let Ok(mut st) = state.write() {
                                let newly_found = st.updater.latest_version.as_deref() != Some(clean_ver.as_str());
                                st.updater.status = UpdateStatus::Available;
                                st.updater.latest_version = Some(clean_ver.clone());
                                st.updater.release_notes = notes.clone();
                                st.updater.release_url = release_url;
                                st.updater.download_url = exe_url;
                                st.updater.sha256_url = sha_url;
                                st.updater.download_pct = 0;
                                st.updater.message = format!("WinDock v{} is ready to install", clean_ver);
                                st.mark_dirty(DIRTY_ALL);
                                if newly_found || !silent {
                                    let sub = if notes.is_empty() {
                                        "Open Settings -> About or Options menu to update".to_string()
                                    } else {
                                        notes
                                    };
                                    st.push_hud(
                                        HudKind::Notification,
                                        format!("WinDock v{} available", clean_ver),
                                        sub,
                                        None,
                                        Some(COLOR_GREEN),
                                        5000,
                                    );
                                }
                            }
                        } else if let Ok(mut st) = state.write() {
                            st.updater.status = UpdateStatus::UpToDate;
                            st.updater.latest_version = Some(CURRENT_VERSION.to_string());
                            st.updater.message = format!("Up to date (v{})", CURRENT_VERSION);
                            st.mark_dirty(DIRTY_SETTINGS | DIRTY_CTXMENU);
                            if !silent {
                                st.push_hud(
                                    HudKind::Notification,
                                    "WinDock is up to date",
                                    format!("Running v{}", CURRENT_VERSION),
                                    None,
                                    Some(COLOR_GREEN),
                                    2600,
                                );
                            }
                        }
                    } else if !silent {
                        set_update_err(&state, "Unexpected response from GitHub Releases.");
                    }
                }
                Ok((404, _)) => {
                    if let Ok(mut st) = state.write() {
                        st.updater.status = UpdateStatus::UpToDate;
                        st.updater.message = format!("Up to date (v{})", CURRENT_VERSION);
                        st.mark_dirty(DIRTY_SETTINGS | DIRTY_CTXMENU);
                        if !silent {
                            st.push_hud(
                                HudKind::Notification,
                                "No newer release published yet",
                                format!("Running v{}", CURRENT_VERSION),
                                None,
                                Some(COLOR_AMBER),
                                2800,
                            );
                        }
                    }
                }
                Ok((code, _)) => {
                    if !silent {
                        set_update_err(&state, &format!("GitHub returned HTTP {}. Try again shortly.", code));
                    }
                }
                Err(e) => {
                    if !silent {
                        set_update_err(&state, &e);
                    }
                }
            }
            CHECK_BUSY.store(false, Ordering::SeqCst);
            notify_ui_wakeup();
        })
        .ok();
}

/// Downloads the verified update binary, verifies SHA-256 (if published), atomically replaces
/// the running `windock.exe`, and relaunches into the new version automatically!
pub fn install_update_async(state: SharedState) {
    let (dl_url, sha_url, ver) = {
        let Ok(st) = state.read() else { return };
        if st.updater.download_url.is_empty() {
            drop(st);
            check_for_updates_async(state, false);
            return;
        }
        (
            st.updater.download_url.clone(),
            st.updater.sha256_url.clone(),
            st.updater.latest_version.clone().unwrap_or_else(|| "latest".into()),
        )
    };
    if INSTALL_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }

    if let Ok(mut st) = state.write() {
        st.updater.status = UpdateStatus::Downloading;
        st.updater.download_pct = 0;
        st.updater.message = format!("Downloading v{}...", ver);
        st.mark_dirty(DIRTY_SETTINGS | DIRTY_CTXMENU | DIRTY_ISLAND);
    }
    notify_ui_wakeup();

    thread::Builder::new()
        .name("wd-update-install".into())
        .spawn(move || {
            let st_prog = state.clone();
            let mut last_pct: u8 = 255;
            let hdrs = "Accept: application/octet-stream\r\n";
            let dl_res = winhttp_get_bytes(&dl_url, hdrs, 64 * 1024 * 1024, |got, total| {
                let pct = if total > 0 {
                    ((got as f64 / total as f64) * 100.0).clamp(0.0, 99.0) as u8
                } else {
                    50
                };
                if pct != last_pct && (last_pct == 255 || pct.abs_diff(last_pct) >= 3) {
                    last_pct = pct;
                    if let Ok(mut st) = st_prog.write() {
                        st.updater.download_pct = pct;
                        st.updater.message = format!("Downloading v{}... {}%", ver, pct);
                        st.mark_dirty(DIRTY_SETTINGS | DIRTY_CTXMENU);
                    }
                    notify_ui_wakeup();
                }
            });

            let bytes = match dl_res {
                Ok((200, b)) => b,
                Ok((code, _)) => {
                    set_update_err(&state, &format!("Download failed (HTTP {}).", code));
                    INSTALL_BUSY.store(false, Ordering::SeqCst);
                    return;
                }
                Err(e) => {
                    set_update_err(&state, &format!("Download failed: {}", e));
                    INSTALL_BUSY.store(false, Ordering::SeqCst);
                    return;
                }
            };

            // Sanity-check PE header ("MZ") & reasonable size
            if bytes.len() < 256 * 1024 || &bytes[..2] != b"MZ" {
                set_update_err(&state, "Downloaded file is not a valid Windows executable.");
                INSTALL_BUSY.store(false, Ordering::SeqCst);
                return;
            }

            // Verify SHA-256 checksum if SHA256SUMS.txt was published alongside the release!
            if let Some(ref s_url) = sha_url {
                if let Ok(mut st) = state.write() {
                    st.updater.download_pct = 99;
                    st.updater.message = "Verifying SHA-256 checksum...".into();
                    st.mark_dirty(DIRTY_SETTINGS | DIRTY_CTXMENU);
                }
                notify_ui_wakeup();
                match winhttp_get_bytes(s_url, "Accept: text/plain\r\n", 128 * 1024, |_, _| {}) {
                    Ok((200, sum_bytes)) => {
                        let sum_txt = String::from_utf8_lossy(&sum_bytes);
                        if let Some(expected_hex) = extract_expected_sha256(&sum_txt) {
                            let actual_hex = format!("{:x}", Sha256::digest(&bytes));
                            if !actual_hex.eq_ignore_ascii_case(&expected_hex) {
                                set_update_err(&state, "SHA-256 verification failed! Update aborted for safety.");
                                INSTALL_BUSY.store(false, Ordering::SeqCst);
                                return;
                            }
                        }
                    }
                    _ => {
                        set_update_err(&state, "Could not fetch SHA-256 checksum file. Update aborted.");
                        INSTALL_BUSY.store(false, Ordering::SeqCst);
                        return;
                    }
                }
            }

            // Stage verified binary in `%LOCALAPPDATA%\WinDock\updates\windock_new.exe`
            let upd_dir = Settings::data_dir().join("updates");
            let _ = std::fs::create_dir_all(&upd_dir);
            let staged = upd_dir.join("windock_new.exe");
            if let Err(e) = std::fs::write(&staged, &bytes) {
                set_update_err(&state, &format!("Could not write staged update: {}", e));
                INSTALL_BUSY.store(false, Ordering::SeqCst);
                return;
            }

            let Ok(cur_exe) = std::env::current_exe() else {
                set_update_err(&state, "Could not determine current executable path.");
                INSTALL_BUSY.store(false, Ordering::SeqCst);
                return;
            };

            if let Ok(mut st) = state.write() {
                st.updater.status = UpdateStatus::Installing;
                st.updater.download_pct = 100;
                st.updater.message = format!("Installing v{} and restarting...", ver);
                st.mark_dirty(DIRTY_ALL);
            }
            notify_ui_wakeup();

            // Write clean PowerShell atomic-swap script with automatic `.old` rollback
            let script_path = upd_dir.join("apply_update.ps1");
            let pid = std::process::id();
            let esc = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
            let ps_body = format!(
                "$ErrorActionPreference = 'Stop'\r\n\
                 $target = '{target}'\r\n\
                 $staged = '{staged}'\r\n\
                 $backup = '{target}.old'\r\n\
                 Wait-Process -Id {pid} -Timeout 15 -ErrorAction SilentlyContinue\r\n\
                 Start-Sleep -Milliseconds 350\r\n\
                 try {{\r\n\
                   if (Test-Path -LiteralPath $backup) {{ Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue }}\r\n\
                   Move-Item -LiteralPath $target -Destination $backup -Force\r\n\
                   Move-Item -LiteralPath $staged -Destination $target -Force\r\n\
                   Start-Process -FilePath $target\r\n\
                   Start-Sleep -Seconds 2\r\n\
                   Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue\r\n\
                 }} catch {{\r\n\
                   if ((Test-Path -LiteralPath $backup) -and (-not (Test-Path -LiteralPath $target))) {{\r\n\
                     Move-Item -LiteralPath $backup -Destination $target -Force -ErrorAction SilentlyContinue\r\n\
                   }}\r\n\
                   if (Test-Path -LiteralPath $target) {{ Start-Process -FilePath $target }}\r\n\
                 }} finally {{\r\n\
                   Remove-Item -LiteralPath '{script}' -Force -ErrorAction SilentlyContinue\r\n\
                 }}\r\n",
                target = esc(&cur_exe),
                staged = esc(&staged),
                pid = pid,
                script = esc(&script_path),
            );
            if let Err(e) = std::fs::write(&script_path, ps_body) {
                set_update_err(&state, &format!("Could not stage updater helper: {}", e));
                INSTALL_BUSY.store(false, Ordering::SeqCst);
                return;
            }

            // Restore Windows taskbar before exiting so user is never left without a taskbar during restart
            set_windows_taskbar_visible(true);

            let spawned = std::process::Command::new("powershell.exe")
                .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-WindowStyle",
                    "Hidden",
                    "-File",
                    &script_path.to_string_lossy(),
                ])
                .spawn();

            if spawned.is_ok() {
                if let Some(quit) = QUIT_CALLBACK.get() {
                    quit();
                } else {
                    std::process::exit(0);
                }
            } else {
                set_update_err(&state, "Failed to launch update helper process.");
                INSTALL_BUSY.store(false, Ordering::SeqCst);
            }
        })
        .ok();
}

fn set_update_err(state: &SharedState, msg: &str) {
    if let Ok(mut st) = state.write() {
        st.updater.status = UpdateStatus::Error;
        st.updater.message = msg.to_string();
        st.mark_dirty(DIRTY_SETTINGS | DIRTY_CTXMENU | DIRTY_ISLAND);
        st.push_hud(
            HudKind::Notification,
            "Update check failed",
            msg.chars().take(60).collect::<String>(),
            None,
            Some(COLOR_RED),
            3400,
        );
    }
    notify_ui_wakeup();
}

fn extract_expected_sha256(content: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(first) = parts.next() else { continue };
        if first.len() == 64 && first.chars().all(|c| c.is_ascii_hexdigit()) {
            let fname = parts.next().unwrap_or("").trim_start_matches('*').to_ascii_lowercase();
            if fname.is_empty() || fname.contains("windock.exe") {
                return Some(first.to_string());
            }
            if fallback.is_none() {
                fallback = Some(first.to_string());
            }
        }
    }
    fallback
}

/// Native WinHTTP GET with automatic redirect handling and streaming progress callback.
fn winhttp_get_bytes(
    url: &str,
    headers: &str,
    max_bytes: usize,
    mut on_progress: impl FnMut(usize, usize),
) -> Result<(u32, Vec<u8>), String> {
    let trimmed = url.trim();
    let https = trimmed.starts_with("https://");
    let rest = trimmed
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let (host_port, path) = rest
        .split_once('/')
        .map(|(h, p)| (h, format!("/{}", p)))
        .unwrap_or((rest, "/".into()));
    let (host, port) = if let Some((h, p)) = host_port.rsplit_once(':') {
        (h, p.parse::<u16>().unwrap_or(if https { 443 } else { 80 }))
    } else {
        (host_port, if https { 443 } else { 80 })
    };
    if host.is_empty() {
        return Err("Invalid update URL".into());
    }

    unsafe {
        let ua = HSTRING::from(format!("WinDock/{}", CURRENT_VERSION));
        let h_session = WinHttpOpen(&ua, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if h_session.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        let _ = WinHttpSetTimeouts(h_session, 10_000, 15_000, 30_000, 120_000);
        let h_host = HSTRING::from(host);
        let h_conn = WinHttpConnect(h_session, &h_host, port, 0);
        if h_conn.is_null() {
            let _ = WinHttpCloseHandle(h_session);
            return Err(format!("Could not reach {}", host));
        }
        let verb = HSTRING::from("GET");
        let h_path = HSTRING::from(path);
        let flags = if https { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let h_req = WinHttpOpenRequest(h_conn, &verb, &h_path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags);
        if h_req.is_null() {
            let _ = WinHttpCloseHandle(h_conn);
            let _ = WinHttpCloseHandle(h_session);
            return Err("WinHttpOpenRequest failed".into());
        }
        let hdr = HSTRING::from(headers);
        let ok = WinHttpSendRequest(
            h_req,
            if headers.is_empty() { None } else { Some(hdr.as_wide()) },
            None,
            0,
            0,
            0,
        )
        .is_ok()
            && WinHttpReceiveResponse(h_req, std::ptr::null_mut()).is_ok();

        let mut status_code = 0u32;
        let mut body = Vec::new();
        if ok {
            let mut st_sz = std::mem::size_of::<u32>() as u32;
            let _ = WinHttpQueryHeaders(
                h_req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status_code as *mut u32 as *mut _),
                &mut st_sz,
                std::ptr::null_mut(),
            );
            let mut content_len = 0u32;
            let mut cl_sz = std::mem::size_of::<u32>() as u32;
            let _ = WinHttpQueryHeaders(
                h_req,
                WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut content_len as *mut u32 as *mut _),
                &mut cl_sz,
                std::ptr::null_mut(),
            );
            let total = content_len as usize;
            loop {
                let mut avail = 0u32;
                if WinHttpQueryDataAvailable(h_req, &mut avail).is_err() || avail == 0 {
                    break;
                }
                let mut chunk = vec![0u8; avail.min(32768) as usize];
                let mut read = 0u32;
                if WinHttpReadData(h_req, chunk.as_mut_ptr() as _, chunk.len() as u32, &mut read).is_err() || read == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..read as usize]);
                on_progress(body.len(), total);
                if body.len() > max_bytes {
                    break;
                }
            }
        }
        let _ = WinHttpCloseHandle(h_req);
        let _ = WinHttpCloseHandle(h_conn);
        let _ = WinHttpCloseHandle(h_session);
        if !ok {
            Err("No internet connection or GitHub is unreachable.".into())
        } else {
            Ok((status_code, body))
        }
    }
}
