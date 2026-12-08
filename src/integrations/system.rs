use crate::core::state::{
    ClipKind, ClipboardEntry, HudKind, PrivacySensorState, SharedState, ShelfFile,
    TaskbarWindowInfo, TrayAppInfo, DIRTY_ISLAND, DIRTY_TASKBAR, DIRTY_WIDGETS, now_epoch,
};
use crate::core::theme::Rgba;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, PWSTR, HSTRING};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{BOOL, CloseHandle, FILETIME, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EnumDisplaySettingsW, GetDC, GetDIBits, GetMonitorInfoW, GetPixel, MonitorFromPoint,
    MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DEVMODEW,
    DIB_RGB_COLORS, ENUM_CURRENT_SETTINGS, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, AudioSessionStateExpired, EDataFlow, IAudioSessionControl2,
    IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    DEVICE_STATE_ACTIVE,
};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::{
    EnumProcesses, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcess, GetCurrentThreadId, GetSystemTimes, OpenProcess,
    QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEINPUT, VK_LWIN,
};
use windows::Win32::UI::Shell::{DragQueryFileW, ShellExecuteW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, EnumWindows, FindWindowW, GetCursorPos,
    GetForegroundWindow, GetLastActivePopup, GetSystemMetrics, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    IsZoomed, PostMessageW, SetForegroundWindow, ShowWindow, SwitchToThisWindow, ASFW_ANY,
    GWL_EXSTYLE, GWL_STYLE, GW_OWNER, MB_ICONASTERISK, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CLOSE,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_VISIBLE,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const COLOR_WORK_APPS: &[&str] = &[
    "photoshop.exe",
    "lightroom.exe",
    "adobe premiere pro.exe",
    "resolve.exe",
    "captureone.exe",
    "photo.exe",
    "designer.exe",
    "gimp-2.10.exe",
    "gimp.exe",
    "krita.exe",
    "blender.exe",
];

const KNOWN_GAME_HINTS: &[&str] = &[
    "valorant", "cs2.exe", "dota2.exe", "eldenring", "cyberpunk2077", "minecraft",
    "genshinimpact", "starrail", "fortnite", "apex", "overwatch", "league of legends",
    "helldivers", "baldursgate", "gta5", "rocketleague", "robloxplayerbeta",
];

/// Reads live Windows accent color from HKCU\Software\Microsoft\Windows\DWM\AccentColor
pub fn read_windows_accent() -> Rgba {
    unsafe {
        let mut hkey = HKEY::default();
        let sub = HSTRING::from(r"Software\Microsoft\Windows\DWM");
        if RegOpenKeyExW(HKEY_CURRENT_USER, &sub, 0, KEY_READ, &mut hkey).is_ok() {
            let mut val: u32 = 0;
            let mut sz = std::mem::size_of::<u32>() as u32;
            let name = HSTRING::from("AccentColor");
            let ok = RegQueryValueExW(
                hkey,
                &name,
                None,
                None,
                Some(&mut val as *mut u32 as *mut u8),
                Some(&mut sz),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok {
                // DWM AccentColor is ABGR
                let r = (val & 0xFF) as u8;
                let g = ((val >> 8) & 0xFF) as u8;
                let b = ((val >> 16) & 0xFF) as u8;
                return Rgba::rgb(r, g, b);
            }
        }
    }
    Rgba::hex(0x0a84ff)
}

/// Checks if Windows Night Light is currently enabled via registry CloudStore blob heuristic
pub fn is_night_light_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        let sub = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate");
        if RegOpenKeyExW(HKEY_CURRENT_USER, &sub, 0, KEY_READ, &mut hkey).is_ok() {
            let mut buf = [0u8; 64];
            let mut sz = buf.len() as u32;
            let name = HSTRING::from("Data");
            let ok = RegQueryValueExW(hkey, &name, None, None, Some(buf.as_mut_ptr()), Some(&mut sz)).is_ok();
            let _ = RegCloseKey(hkey);
            if ok && sz >= 25 {
                // Windows encodes active state with 0x15 0x00 0x10 0x00 at byte 18..24
                return buf[18] == 0x15 && buf[23] == 0x10 && buf[24] == 0x00;
            }
        }
    }
    false
}

/// Snapshots currently running process lowercase filenames and full paths via EnumProcesses + cached PID table.
fn snapshot_running_processes() -> (HashSet<String>, Vec<String>) {
    let mut names = HashSet::new();
    let mut paths = Vec::new();
    let mut pids = [0u32; 1024];
    let mut needed = 0u32;
    let count = unsafe {
        if EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut needed).is_ok() {
            (needed as usize / 4).min(pids.len())
        } else {
            0
        }
    };
    for &pid in &pids[..count] {
        if pid <= 4 {
            continue;
        }
        let (pname, exe_path) = process_info_for_pid(pid);
        if !pname.is_empty() {
            names.insert(pname.to_ascii_lowercase());
        }
        if !exe_path.is_empty() {
            paths.push(exe_path.to_ascii_lowercase());
        }
    }
    (names, paths)
}

/// Inspects Windows CapabilityAccessManager ConsentStore (BOTH NonPackaged & Packaged UWP apps!)
/// AND cross-references every `LastUsedTimeStop == 0` entry against ACTUALLY RUNNING processes
/// so orphaned/crashed registry entries (e.g. a dead Streamlabs `obs64.exe`) NEVER cause false 24/7 detections!
pub fn read_privacy_sensors() -> PrivacySensorState {
    let (running_names, running_paths) = snapshot_running_processes();

    let scan_consent_key = |sub_path: &str, skip_nonpackaged: bool| -> Option<String> {
        unsafe {
            let mut root = HKEY::default();
            let sub = HSTRING::from(sub_path);
            if RegOpenKeyExW(HKEY_CURRENT_USER, &sub, 0, KEY_READ, &mut root).is_err() {
                return None;
            }
            let mut idx = 0u32;
            let mut name_buf = [0u16; 320];
            let mut found = None;
            let val_stop = HSTRING::from("LastUsedTimeStop");
            let val_start = HSTRING::from("LastUsedTimeStart");
            loop {
                let mut len = name_buf.len() as u32;
                if RegEnumKeyExW(root, idx, PWSTR(name_buf.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None).is_err() {
                    break;
                }
                idx += 1;
                let sub_name = String::from_utf16_lossy(&name_buf[..len as usize]);
                if skip_nonpackaged && sub_name.eq_ignore_ascii_case("NonPackaged") {
                    continue;
                }
                let mut child = HKEY::default();
                let child_h = HSTRING::from(&sub_name);
                if RegOpenKeyExW(root, &child_h, 0, KEY_READ, &mut child).is_ok() {
                    let mut stop_val: u64 = 1;
                    let mut start_val: u64 = 0;
                    let mut sz_stop = 8u32;
                    let mut sz_start = 8u32;
                    let ok_stop = RegQueryValueExW(
                        child,
                        &val_stop,
                        None,
                        None,
                        Some(&mut stop_val as *mut u64 as *mut u8),
                        Some(&mut sz_stop),
                    )
                    .is_ok();
                    let _ = RegQueryValueExW(
                        child,
                        &val_start,
                        None,
                        None,
                        Some(&mut start_val as *mut u64 as *mut u8),
                        Some(&mut sz_start),
                    );
                    let _ = RegCloseKey(child);
                    if ok_stop && stop_val == 0 && start_val > 0 {
                        if sub_name.contains('#') {
                            // NonPackaged Win32 app path encoded with `#` separators (e.g. C:#Program Files#...#obs64.exe)
                            let exe_raw = sub_name.rsplit('#').next().unwrap_or(&sub_name);
                            let exe_low = exe_raw.to_ascii_lowercase();
                            // Ignore WinDock itself (e.g. during voice dictation) and any non-running/orphaned process!
                            if exe_low == "windock.exe" || !running_names.contains(&exe_low) {
                                continue;
                            }
                            let friendly = exe_raw
                                .trim_end_matches(".exe")
                                .trim_end_matches(".EXE")
                                .to_string();
                            found = Some(friendly);
                            break;
                        } else {
                            // Packaged UWP name like "5319275A.WhatsAppDesktop_cv1g1gvanyjgm"
                            let pkg_prefix = sub_name.split('_').next().unwrap_or(&sub_name).to_ascii_lowercase();
                            let short_stem = pkg_prefix.rsplit('.').next().unwrap_or(&pkg_prefix);
                            // Verify a process from this UWP package is genuinely running right now!
                            let is_live = running_paths.iter().any(|p| p.contains(&pkg_prefix))
                                || (!short_stem.is_empty()
                                    && short_stem.len() >= 4
                                    && running_names.iter().any(|n| n.contains(short_stem)));
                            if !is_live {
                                continue;
                            }
                            let base = sub_name.split('_').next().unwrap_or(&sub_name);
                            let friendly = base.rsplit('.').next().unwrap_or(base).to_string();
                            found = Some(friendly);
                            break;
                        }
                    }
                }
            }
            let _ = RegCloseKey(root);
            found
        }
    };

    let find_active_in = |capability: &str| -> Option<String> {
        let non_pkg = format!(
            r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{}\NonPackaged",
            capability
        );
        scan_consent_key(&non_pkg, false).or_else(|| {
            let pkg = format!(
                r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{}",
                capability
            );
            scan_consent_key(&pkg, true)
        })
    };

    PrivacySensorState {
        mic_app: find_active_in("microphone"),
        cam_app: find_active_in("webcam"),
        screen_app: None,
    }
}

pub fn set_master_volume(percent: f32) {
    let scalar = (percent / 100.0).clamp(0.0, 1.0);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(enm) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            if let Ok(dev) = enm.GetDefaultAudioEndpoint(eRender, eConsole) {
                if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    let _ = vol.SetMasterVolumeLevelScalar(scalar, std::ptr::null());
                    if scalar > 0.0 {
                        let _ = vol.SetMute(false, std::ptr::null());
                    }
                }
            }
        }
    }
}

pub fn toggle_master_mute() -> Option<bool> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(enm) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            if let Ok(dev) = enm.GetDefaultAudioEndpoint(eRender, eConsole) {
                if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    let cur = vol.GetMute().ok()?.as_bool();
                    let next = !cur;
                    let _ = vol.SetMute(next, std::ptr::null());
                    return Some(next);
                }
            }
        }
    }
    None
}

pub fn toggle_mic_mute() -> Option<bool> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(enm) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            if let Ok(dev) = enm.GetDefaultAudioEndpoint(eCapture, eConsole) {
                if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    let cur = vol.GetMute().ok()?.as_bool();
                    let next = !cur;
                    let _ = vol.SetMute(next, std::ptr::null());
                    return Some(next);
                }
            }
        }
    }
    None
}

/// Reads current Windows clipboard text cleanly (zero polling when driven by WM_CLIPBOARDUPDATE)
pub fn read_clipboard_text() -> Option<String> {
    unsafe {
        const CF_UNICODETEXT: u32 = 13;
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
            return None;
        }
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let mut out = None;
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
            let ptr = GlobalLock(windows::Win32::Foundation::HGLOBAL(h.0)) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 8192 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                out = Some(String::from_utf16_lossy(slice));
                let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(h.0));
            }
        }
        let _ = CloseClipboard();
        out
    }
}

pub fn write_clipboard_text(text: &str) -> bool {
    unsafe {
        const CF_UNICODETEXT: u32 = 13;
        if OpenClipboard(HWND::default()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * 2;
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(hmem);
                let _ = SetClipboardData(CF_UNICODETEXT, windows::Win32::Foundation::HANDLE(hmem.0));
                let _ = CloseClipboard();
                return true;
            }
        }
        let _ = CloseClipboard();
        false
    }
}

pub fn classify_clip(s: &str) -> ClipKind {
    let t = s.trim();
    if t.starts_with("http://") || t.starts_with("https://") {
        ClipKind::Link
    } else if (t.starts_with('#') && (t.len() == 4 || t.len() == 7 || t.len() == 9)) || t.starts_with("rgb(") {
        ClipKind::Color
    } else if (t.len() > 3 && t.as_bytes()[1] == b':' && (t.as_bytes()[2] == b'\\' || t.as_bytes()[2] == b'/'))
        || t.starts_with("\\\\")
    {
        ClipKind::Path
    } else if t.starts_with("git ") || t.starts_with("npm ") || t.starts_with("cargo ") || t.starts_with("curl ") {
        ClipKind::Command
    } else if t.contains('{') || t.contains("=>") || t.contains("fn ") || t.contains("const ") {
        ClipKind::Code
    } else {
        ClipKind::Text
    }
}

/// Reads copied files from Windows Explorer (`CF_HDROP`) so Clipboard `Files` filter works for real!
pub fn read_clipboard_files() -> Vec<String> {
    unsafe {
        const CF_HDROP: u32 = 15;
        if IsClipboardFormatAvailable(CF_HDROP).is_err() {
            return Vec::new();
        }
        if OpenClipboard(HWND::default()).is_err() {
            return Vec::new();
        }
        let mut files = Vec::new();
        if let Ok(h) = GetClipboardData(CF_HDROP) {
            let hdrop = HDROP(h.0);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            for i in 0..count.min(20) {
                let len = DragQueryFileW(hdrop, i, None);
                if len > 0 {
                    let mut buf = vec![0u16; len as usize + 1];
                    DragQueryFileW(hdrop, i, Some(&mut buf));
                    let path = String::from_utf16_lossy(&buf[..len as usize]);
                    if !path.is_empty() {
                        files.push(path);
                    }
                }
            }
        }
        let _ = CloseClipboard();
        files
    }
}

fn clipboard_store_path() -> PathBuf {
    crate::core::config::Settings::data_dir().join("clipboard.json")
}

/// Loads persisted clipboard history across restarts, pruning unpinned entries older than `clipboard_keep_hours`
pub fn load_clipboard_history(state: &SharedState) {
    let path = clipboard_store_path();
    let Ok(raw) = std::fs::read_to_string(&path) else { return };
    let Ok(items) = serde_json::from_str::<Vec<ClipboardEntry>>(&raw) else { return };
    if let Ok(mut st) = state.write() {
        let now = now_epoch();
        let ttl = (st.settings.clipboard_keep_hours.max(1) as i64) * 3600;
        let max_keep = st.settings.clipboard_history_size.max(8);
        st.clipboard.clear();
        for item in items {
            if item.pinned || now.saturating_sub(item.timestamp_secs) <= ttl {
                st.clipboard.push_back(item);
                if st.clipboard.len() >= max_keep {
                    break;
                }
            }
        }
        st.needs_redraw = true;
    }
}

pub fn save_clipboard_history(st: &crate::core::state::AppState) {
    let items: Vec<&ClipboardEntry> = st.clipboard.iter().collect();
    if let Ok(json) = serde_json::to_string(&items) {
        let _ = std::fs::write(clipboard_store_path(), json);
    }
}

pub fn record_clipboard_files(state: &SharedState, files: Vec<String>) {
    if files.is_empty() {
        return;
    }
    let display = if files.len() == 1 {
        Path::new(&files[0])
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| files[0].clone())
    } else {
        let first = Path::new(&files[0])
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| files[0].clone());
        format!("{} files · {}", files.len(), first)
    };
    if let Ok(mut st) = state.write() {
        if !st.settings.clipboard_enabled {
            return;
        }
        // If WinDock itself just copied an existing entry (<300ms ago), keep list order stable!
        if let Some((_, t)) = st.last_copied_clip {
            if t.elapsed().as_millis() < 300 {
                return;
            }
        }
        if st.clipboard.front().map(|c| c.text.as_str()) == Some(display.as_str()) {
            return;
        }
        st.hud_seq += 1;
        let id = st.hud_seq;
        st.clipboard.push_front(ClipboardEntry {
            id,
            text: display.clone(),
            kind: ClipKind::File,
            pinned: false,
            timestamp_secs: now_epoch(),
        });
        let max_keep = st.settings.clipboard_history_size.clamp(6, 100);
        while st.clipboard.iter().filter(|c| !c.pinned).count() > max_keep {
            if let Some(pos) = st.clipboard.iter().rposition(|c| !c.pinned) {
                st.clipboard.remove(pos);
            } else {
                break;
            }
        }
        save_clipboard_history(&st);
        st.push_hud(HudKind::Copied, "Copied files", display, None, Some(crate::core::theme::COLOR_AMBER), 1800);
    }
}

/// Reads image dimensions from Windows clipboard (`CF_DIB`) when user copies a screenshot or image!
pub fn read_clipboard_image_info() -> Option<(u32, u32)> {
    unsafe {
        const CF_DIB: u32 = 8;
        if IsClipboardFormatAvailable(CF_DIB).is_err() {
            return None;
        }
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let mut dims = None;
        if let Ok(h) = GetClipboardData(CF_DIB) {
            let ptr = GlobalLock(windows::Win32::Foundation::HGLOBAL(h.0)) as *const BITMAPINFOHEADER;
            if !ptr.is_null() {
                let hdr = &*ptr;
                let w = hdr.biWidth.unsigned_abs();
                let h_px = hdr.biHeight.unsigned_abs();
                if w > 0 && h_px > 0 && w <= 16384 && h_px <= 16384 {
                    dims = Some((w, h_px));
                }
                let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(h.0));
            }
        }
        let _ = CloseClipboard();
        dims
    }
}

pub fn record_clipboard_image(state: &SharedState, w: u32, h: u32) {
    let label = format!("Image {}×{}", w, h);
    if let Ok(mut st) = state.write() {
        if !st.settings.clipboard_enabled {
            return;
        }
        // If WinDock itself just copied an existing entry (<300ms ago), keep list order stable!
        if let Some((_, t)) = st.last_copied_clip {
            if t.elapsed().as_millis() < 300 {
                return;
            }
        }
        st.hud_seq += 1;
        let id = st.hud_seq;
        st.clipboard.push_front(ClipboardEntry {
            id,
            text: label.clone(),
            kind: ClipKind::Image,
            pinned: false,
            timestamp_secs: now_epoch(),
        });
        let max_keep = st.settings.clipboard_history_size.clamp(6, 100);
        while st.clipboard.iter().filter(|c| !c.pinned).count() > max_keep {
            if let Some(pos) = st.clipboard.iter().rposition(|c| !c.pinned) {
                st.clipboard.remove(pos);
            } else {
                break;
            }
        }
        save_clipboard_history(&st);
        st.push_hud(HudKind::Copied, "Copied image", label, None, Some(crate::core::theme::COLOR_BLUE), 1800);
    }
}

pub fn record_clipboard_entry(state: &SharedState, text: String) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut st) = state.write() {
        if !st.settings.clipboard_enabled {
            return;
        }
        // If WinDock itself just copied an existing entry (<300ms ago), keep list order stable!
        if let Some((_, t)) = st.last_copied_clip {
            if t.elapsed().as_millis() < 300 {
                return;
            }
        }
        // Skip password managers so sensitive secrets are never stored in clipboard history!
        let fg = st.foreground_process.to_ascii_lowercase();
        if fg.contains("1password")
            || fg.contains("keepass")
            || fg.contains("bitwarden")
            || fg.contains("lastpass")
            || fg.contains("dashlane")
            || fg.contains("enpass")
        {
            return;
        }
        if st.clipboard.front().map(|c| c.text.as_str()) == Some(text.as_str()) {
            return;
        }
        let was_pinned = st.clipboard.iter().find(|c| c.text == text).map(|c| c.pinned).unwrap_or(false);
        st.clipboard.retain(|c| c.text != text);
        st.hud_seq += 1;
        let id = st.hud_seq;
        let kind = classify_clip(&text);
        st.clipboard.push_front(ClipboardEntry {
            id,
            text: text.clone(),
            kind,
            pinned: was_pinned,
            timestamp_secs: now_epoch(),
        });
        let max_keep = st.settings.clipboard_history_size.clamp(6, 100);
        while st.clipboard.iter().filter(|c| !c.pinned).count() > max_keep {
            if let Some(pos) = st.clipboard.iter().rposition(|c| !c.pinned) {
                st.clipboard.remove(pos);
            } else {
                break;
            }
        }
        let preview: String = trimmed.replace('\n', " ").chars().take(36).collect();
        save_clipboard_history(&st);
        st.push_hud(HudKind::Copied, "Copied", preview, None, Some(crate::core::theme::COLOR_GREEN), 1800);
    }
}

/// Captures the entire virtual screen across all monitors to `Pictures\Screenshots\WinDock_*.png`
pub fn capture_screenshot_to_shelf(state: &SharedState) -> Option<ShelfFile> {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) as u32;
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) as u32;

        let hdc_screen = GetDC(None);
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbmp = CreateCompatibleBitmap(hdc_screen, vw as i32, vh as i32);
        let old = SelectObject(hdc_mem, hbmp);
        let ok = BitBlt(hdc_mem, 0, 0, vw as i32, vh as i32, hdc_screen, vx, vy, SRCCOPY).is_ok();

        let mut bgra = vec![0u8; (vw * vh * 4) as usize];
        if ok {
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: vw as i32,
                    biHeight: -(vh as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let _ = GetDIBits(hdc_mem, hbmp, 0, vh, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        }
        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);

        if !ok {
            return None;
        }
        // Convert BGRA -> RGBA in place
        for chunk in bgra.chunks_exact_mut(4) {
            chunk.swap(0, 2);
            chunk[3] = 255;
        }

        let pics = std::env::var("USERPROFILE")
            .map(|u| PathBuf::from(u).join("Pictures").join("Screenshots"))
            .unwrap_or_else(|_| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&pics);
        let ts = crate::core::time::LocalTime::now().fmt_timestamp_file();
        let name = format!("WinDock_{}.png", ts);
        let path = pics.join(&name);

        let file = std::fs::File::create(&path).ok()?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), vw, vh);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&bgra).ok()?;
        drop(writer);

        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let sf = ShelfFile {
            id: now_epoch() as u64,
            name: name.clone(),
            path: path.to_string_lossy().into_owned(),
            size_bytes,
            ext: "PNG".into(),
            media_info: Some(format!("{}×{}", vw, vh)),
            selected: false,
        };
        if let Ok(mut st) = state.write() {
            if st.settings.captures_to_shelf {
                st.shelf.insert(0, sf.clone());
            }
            st.push_hud(
                HudKind::DownloadDone,
                "Screenshot saved",
                format!("{} · {}×{}", name, vw, vh),
                None,
                Some(crate::core::theme::COLOR_GREEN),
                2600,
            );
        }
        Some(sf)
    }
}

/// Samples an 11x11 pixel grid centered at screen coordinates `(cx, cy)` in <40 microseconds
/// via GDI BitBlt + GetDIBits for the interactive magnifying loupe colour picker.
pub fn sample_screen_grid(cx: i32, cy: i32) -> ([u32; 121], u8, u8, u8) {
    let mut grid = [0u32; 121];
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return (grid, 0, 0, 0);
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbmp = CreateCompatibleBitmap(hdc_screen, 11, 11);
        let old = SelectObject(hdc_mem, hbmp);
        let _ = BitBlt(hdc_mem, 0, 0, 11, 11, hdc_screen, cx - 5, cy - 5, SRCCOPY);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = 11;
        bi.bmiHeader.biHeight = -11; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB.0;
        let mut bgra = [0u8; 11 * 11 * 4];
        let _ = GetDIBits(hdc_mem, hbmp, 0, 11, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
        for i in 0..121 {
            let b = bgra[i * 4] as u32;
            let g = bgra[i * 4 + 1] as u32;
            let r = bgra[i * 4 + 2] as u32;
            grid[i] = (r << 16) | (g << 8) | b;
        }
    }
    let c = grid[60]; // (5, 5) center pixel
    (grid, ((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8)
}

/// Copies `#RRGGBB` to clipboard, records it in Clipboard History as a color swatch, and shows Colour HUD!
pub fn commit_picked_color(state: &SharedState, r: u8, g: u8, b: u8) -> String {
    let hex = format!("#{:02X}{:02X}{:02X}", r, g, b);
    write_clipboard_text(&hex);
    record_clipboard_entry(state, hex.clone());
    if let Ok(mut st) = state.write() {
        let sub = if st.telemetry.night_light_on {
            "Copied · Night light is on (warmer colour read)"
        } else {
            "Copied colour to clipboard"
        };
        st.push_hud(HudKind::Color, hex.clone(), sub, None, Some(Rgba::rgb(r, g, b)), 3000);
    }
    hex
}

/// Samples exact RGB color under the Windows cursor, copies `#RRGGBB`, and fires Colour HUD!
#[allow(dead_code)]
pub fn pick_color_under_cursor(state: &SharedState) -> Option<String> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let hdc = GetDC(None);
        let pixel = GetPixel(hdc, pt.x, pt.y);
        ReleaseDC(None, hdc);
        let raw = pixel.0;
        if raw == 0xFFFF_FFFF {
            return None;
        }
        let r = (raw & 0xFF) as u8;
        let g = ((raw >> 8) & 0xFF) as u8;
        let b = ((raw >> 16) & 0xFF) as u8;
        Some(commit_picked_color(state, r, g, b))
    }
}

/// Non-blocking ShellExecuteW on a dedicated STA thread so it NEVER pumps Win32 messages
/// re-entrantly on the UI thread (eliminates RefCell BorrowMut panics & UI stalls!).
pub fn shell_open(target: &str) {
    let target_owned = target.trim().to_string();
    if target_owned.is_empty() {
        return;
    }
    thread::Builder::new()
        .name("np-shell-open".into())
        .spawn(move || unsafe {
            let _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            let op = HSTRING::from("open");
            let file = HSTRING::from(&target_owned);
            ShellExecuteW(None, &op, &file, PCWSTR::null(), PCWSTR::null(), SW_SHOW);
        })
        .ok();
}

pub fn reveal_in_explorer(file_path: &str) {
    let path_owned = file_path.trim().to_string();
    if path_owned.is_empty() {
        return;
    }
    thread::Builder::new()
        .name("np-reveal".into())
        .spawn(move || unsafe {
            let _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            let op = HSTRING::from("open");
            let file = HSTRING::from("explorer.exe");
            let args = HSTRING::from(format!("/select,\"{}\"", path_owned));
            ShellExecuteW(None, &op, &file, &args, PCWSTR::null(), SW_SHOW);
        })
        .ok();
}

/// Hides or restores BOTH the primary Windows taskbar (`Shell_TrayWnd`) and all secondary
/// monitor taskbars (`Shell_SecondaryTrayWnd`) cleanly!
pub fn set_windows_taskbar_visible(visible: bool) {
    unsafe {
        let cmd = if visible { SW_SHOW } else { SW_HIDE };
        let cls = HSTRING::from("Shell_TrayWnd");
        if let Ok(hwnd) = FindWindowW(&cls, PCWSTR::null()) {
            let _ = ShowWindow(hwnd, cmd);
        }
        // Also hide/show secondary monitor taskbars
        let sec_cls = HSTRING::from("Shell_SecondaryTrayWnd");
        let mut prev = HWND::default();
        for _ in 0..8 {
            match windows::Win32::UI::WindowsAndMessaging::FindWindowExW(
                HWND::default(),
                prev,
                &sec_cls,
                PCWSTR::null(),
            ) {
                Ok(h) if !h.is_invalid() => {
                    let _ = ShowWindow(h, cmd);
                    prev = h;
                }
                _ => break,
            }
        }
    }
}

/// Triggers Show Desktop (`Win+D`) for the far-right taskbar sliver
pub fn minimize_all_windows() {
    send_key_combo("Win+D");
}

pub fn focus_window(hwnd_raw: isize) {
    unsafe {
        let hwnd = HWND(hwnd_raw as _);
        if !IsWindow(hwnd).as_bool() {
            return;
        }
        let target = {
            let pop = GetLastActivePopup(hwnd);
            if pop.is_invalid() || !IsWindowVisible(pop).as_bool() { hwnd } else { pop }
        };
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let cur_tid = GetCurrentThreadId();
        let fg = GetForegroundWindow();
        let fg_tid = if !fg.is_invalid() { GetWindowThreadProcessId(fg, None) } else { 0 };
        let target_tid = GetWindowThreadProcessId(target, None);

        let attached_fg = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
        let attached_target = target_tid != 0
            && target_tid != cur_tid
            && target_tid != fg_tid
            && AttachThreadInput(cur_tid, target_tid, true).as_bool();

        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);
        if GetForegroundWindow() != target {
            SwitchToThisWindow(target, true);
        }

        if attached_target {
            let _ = AttachThreadInput(cur_tid, target_tid, false);
        }
        if attached_fg {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
    }
}

pub fn toggle_focus_or_minimize_window(hwnd_raw: isize) {
    unsafe {
        let hwnd = HWND(hwnd_raw as _);
        if !IsWindow(hwnd).as_bool() {
            return;
        }
        let fg = GetForegroundWindow();
        if (fg == hwnd || GetLastActivePopup(hwnd) == fg) && !IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        } else {
            focus_window(hwnd_raw);
        }
    }
}

/// Focuses the first open top-level window matching `app_name` (used when clicking notifications).
pub fn focus_window_by_app_name(app_name: &str) -> bool {
    let needle = app_name.trim().to_ascii_lowercase();
    if needle.is_empty() || needle == "windock" || needle == "windows" {
        return false;
    }
    let wins = enumerate_open_windows();
    if let Some(w) = wins.iter().find(|w| {
        let p = w.process_name.trim_end_matches(".exe").to_ascii_lowercase();
        let t = w.title.to_ascii_lowercase();
        p == needle || p.contains(&needle) || needle.contains(&p) || t.contains(&needle)
    }) {
        focus_window(w.hwnd);
        return true;
    }
    false
}

/// Authentic Windows taskbar click: single window toggles focus/minimize; grouped multi-window app cycles windows!
pub fn cycle_or_toggle_app_windows(hwnds: &[isize]) {
    if hwnds.is_empty() {
        return;
    }
    if hwnds.len() == 1 {
        toggle_focus_or_minimize_window(hwnds[0]);
        return;
    }
    unsafe {
        let fg = GetForegroundWindow().0 as isize;
        if let Some(pos) = hwnds.iter().position(|&h| h == fg) {
            let next = hwnds[(pos + 1) % hwnds.len()];
            focus_window(next);
        } else {
            focus_window(hwnds[0]);
        }
    }
}

/// Gracefully closes or terminates a user-selected background tray app (never touches critical Windows services).
pub fn terminate_process_by_name(proc_name: &str, hwnd_hint: isize) {
    let target = proc_name.trim().to_ascii_lowercase();
    if target.is_empty() {
        return;
    }
    const PROTECTED: &[&str] = &[
        "explorer.exe", "csrss.exe", "winlogon.exe", "dwm.exe", "svchost.exe",
        "lsass.exe", "services.exe", "system", "windock.exe",
    ];
    if PROTECTED.iter().any(|&p| p == target) {
        return;
    }
    thread::Builder::new()
        .name("np-quit-proc".into())
        .spawn(move || unsafe {
            if hwnd_hint != 0 {
                let _ = PostMessageW(HWND(hwnd_hint as _), WM_CLOSE, windows::Win32::Foundation::WPARAM(0), LPARAM(0));
                thread::sleep(Duration::from_millis(260));
            }
            let mut pids = [0u32; 1024];
            let mut bytes = 0u32;
            if EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut bytes).is_ok() {
                let count = (bytes as usize) / 4;
                for &pid in &pids[..count] {
                    if pid <= 4 {
                        continue;
                    }
                    let (pname, _) = process_info_for_pid(pid);
                    if !pname.is_empty() && pname.eq_ignore_ascii_case(&target) {
                        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                            let _ = TerminateProcess(h, 0);
                            let _ = CloseHandle(h);
                        }
                    }
                }
            }
        })
        .ok();
}

/// Triggers the real Windows Start Menu via `SendInput(VK_LWIN)`
pub fn open_windows_start_menu() {
    unsafe {
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VK_LWIN, ..Default::default() },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VK_LWIN, dwFlags: KEYEVENTF_KEYUP, ..Default::default() },
                },
            },
        ];
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Real relative mouse move for PC Deck phone trackpad via `SendInput`
pub fn send_mouse_move(dx: i32, dy: i32) {
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT { dx, dy, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() },
            },
        };
        let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Real left/right mouse click for PC Deck phone trackpad via `SendInput`
pub fn send_mouse_click(right: bool) {
    unsafe {
        let (down, up) = if right {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        let inputs = [
            INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: down, ..Default::default() } } },
            INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: up, ..Default::default() } } },
        ];
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Real mouse wheel scroll for 2-finger PC Deck phone trackpad via `SendInput`
pub fn send_mouse_scroll(delta: i32) {
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_WHEEL;
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    mouseData: delta as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    ..Default::default()
                },
            },
        };
        let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Real Unicode typing from phone keyboard directly into focused PC app via `SendInput`
pub fn send_unicode_text(text: &str) {
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::KEYEVENTF_UNICODE;
        let mut inputs: Vec<INPUT> = Vec::new();
        for unit in text.encode_utf16().take(512) {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        ..Default::default()
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            });
        }
        if !inputs.is_empty() {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

/// Real virtual key press (Arrows, Space, Enter, Backspace, Esc, F5, F11, etc.) for PC Deck Modes
pub fn send_vk_key(vk: u16) {
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), ..Default::default() },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: KEYEVENTF_KEYUP, ..Default::default() },
                },
            },
        ];
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Absolute mouse move using 0..=1000 normalized primary-screen coordinates (DPI-independent!)
pub fn send_mouse_abs_move(nx: f32, ny: f32) {
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_ABSOLUTE;
        let dx = ((nx.clamp(0.0, 1000.0) / 1000.0) * 65535.0).round() as i32;
        let dy = ((ny.clamp(0.0, 1000.0) / 1000.0) * 65535.0).round() as i32;
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
                    ..Default::default()
                },
            },
        };
        let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn send_mouse_abs_click(nx: f32, ny: f32, right: bool) {
    send_mouse_abs_move(nx, ny);
    thread::sleep(Duration::from_millis(25));
    send_mouse_click(right);
}

pub fn send_mouse_abs_double_click(nx: f32, ny: f32) {
    send_mouse_abs_move(nx, ny);
    thread::sleep(Duration::from_millis(20));
    send_mouse_click(false);
    thread::sleep(Duration::from_millis(45));
    send_mouse_click(false);
}

pub fn send_mouse_abs_drag(nx1: f32, ny1: f32, nx2: f32, ny2: f32) {
    send_mouse_abs_move(nx1, ny1);
    thread::sleep(Duration::from_millis(30));
    unsafe {
        let down = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: MOUSEEVENTF_LEFTDOWN, ..Default::default() } },
        };
        let _ = SendInput(&[down], std::mem::size_of::<INPUT>() as i32);
    }
    for step in 1..=10 {
        let t = step as f32 / 10.0;
        send_mouse_abs_move(nx1 + (nx2 - nx1) * t, ny1 + (ny2 - ny1) * t);
        thread::sleep(Duration::from_millis(12));
    }
    unsafe {
        let up = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: MOUSEEVENTF_LEFTUP, ..Default::default() } },
        };
        let _ = SendInput(&[up], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Sends a keyboard shortcut chord like `"Ctrl+L"`, `"Alt+Tab"`, `"Win+D"`, `"Ctrl+Shift+Esc"`, `"Enter"`
pub fn send_key_combo(combo: &str) {
    use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
    let mut vks: Vec<u16> = Vec::new();
    for raw in combo.split('+') {
        let tok = raw.trim().to_ascii_lowercase();
        let vk: Option<u16> = match tok.as_str() {
            "ctrl" | "control" => Some(0x11),
            "alt" | "menu" => Some(0x12),
            "shift" => Some(0x10),
            "win" | "windows" | "super" | "meta" | "cmd" => Some(0x5B),
            "enter" | "return" => Some(0x0D),
            "esc" | "escape" => Some(0x1B),
            "tab" => Some(0x09),
            "space" | "spacebar" => Some(0x20),
            "backspace" | "bksp" => Some(0x08),
            "delete" | "del" => Some(0x2E),
            "home" => Some(0x24),
            "end" => Some(0x23),
            "pageup" | "pgup" => Some(0x21),
            "pagedown" | "pgdn" => Some(0x22),
            "up" | "arrowup" => Some(0x26),
            "down" | "arrowdown" => Some(0x28),
            "left" | "arrowleft" => Some(0x25),
            "right" | "arrowright" => Some(0x27),
            other => {
                if let Some(n) = other.strip_prefix('f').and_then(|s| s.parse::<u16>().ok()) {
                    if (1..=12).contains(&n) { Some(0x6F + n) } else { None }
                } else if other.len() == 1 {
                    let b = other.as_bytes()[0].to_ascii_uppercase();
                    if b.is_ascii_alphanumeric() { Some(b as u16) } else { None }
                } else {
                    None
                }
            }
        };
        if let Some(k) = vk {
            vks.push(k);
        }
    }
    if vks.is_empty() {
        return;
    }
    unsafe {
        let mut inputs = Vec::with_capacity(vks.len() * 2);
        for &vk in &vks {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), ..Default::default() } },
            });
        }
        for &vk in vks.iter().rev() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: KEYEVENTF_KEYUP, ..Default::default() } },
            });
        }
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn system_lock() {
    let _ = std::process::Command::new("rundll32.exe")
        .args(["user32.dll,LockWorkStation"])
        .spawn();
}

pub fn system_sleep() {
    let _ = std::process::Command::new("rundll32.exe")
        .args(["powrprof.dll,SetSuspendState", "0,1,0"])
        .spawn();
}

/// Reads Windows Accessibility -> Text size scale (100..225%) for "Same as Windows"
pub fn read_windows_text_scale() -> f32 {
    unsafe {
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let sub = HSTRING::from(r"Software\Microsoft\Accessibility");
        if windows::Win32::System::Registry::RegOpenKeyExW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            &sub,
            0,
            windows::Win32::System::Registry::KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let name = HSTRING::from("TextScaleFactor");
            let mut val = 100u32;
            let mut sz = 4u32;
            let ok = windows::Win32::System::Registry::RegQueryValueExW(
                hkey,
                &name,
                None,
                None,
                Some(&mut val as *mut u32 as *mut u8),
                Some(&mut sz),
            )
            .is_ok();
            let _ = windows::Win32::System::Registry::RegCloseKey(hkey);
            if ok && (100..=225).contains(&val) {
                return (val as f32 / 100.0).clamp(1.0, 1.35);
            }
        }
    }
    1.0
}

/// Reads Windows High Contrast mode for Accessibility -> Higher contrast "Same as Windows"
pub fn read_windows_high_contrast() -> bool {
    unsafe {
        use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
        use windows::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        };
        let mut hc = HIGHCONTRASTW {
            cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(&mut hc as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            return (hc.dwFlags.0 & HCF_HIGHCONTRASTON.0) != 0;
        }
    }
    false
}

/// Reads Windows Animation Effects setting for Accessibility -> Reduce motion "Same as Windows"
pub fn read_windows_reduce_motion() -> bool {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        };
        let mut anim_on = windows::Win32::Foundation::BOOL(1);
        if SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut anim_on as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            return !anim_on.as_bool();
        }
    }
    false
}

/// Reads Windows system 12h/24h time format (`HKCU\Control Panel\International\sShortTime`)
pub fn read_windows_24h_time() -> bool {
    unsafe {
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let sub = HSTRING::from(r"Control Panel\International");
        if windows::Win32::System::Registry::RegOpenKeyExW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            &sub,
            0,
            windows::Win32::System::Registry::KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let name = HSTRING::from("sShortTime");
            let mut buf = [0u16; 32];
            let mut sz = (buf.len() * 2) as u32;
            let ok = windows::Win32::System::Registry::RegQueryValueExW(
                hkey,
                &name,
                None,
                None,
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut sz),
            )
            .is_ok();
            let _ = windows::Win32::System::Registry::RegCloseKey(hkey);
            if ok && sz >= 2 {
                let len = (sz as usize / 2).saturating_sub(1);
                let s = String::from_utf16_lossy(&buf[..len]);
                return s.contains('H');
            }
        }
    }
    true
}

#[repr(C)]
struct DisplayBrightnessIoctl {
    uc_display_policy: u8,
    uc_ac_brightness: u8,
    uc_dc_brightness: u8,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        lpfilename: *const u16,
        dwdesiredaccess: u32,
        dwsharemode: u32,
        lpsecurityattributes: *const std::ffi::c_void,
        dwcreationdisposition: u32,
        dwflagsandattributes: u32,
        htemplatefile: windows::Win32::Foundation::HANDLE,
    ) -> windows::Win32::Foundation::HANDLE;

    fn DeviceIoControl(
        hdevice: windows::Win32::Foundation::HANDLE,
        dwiocontrolcode: u32,
        lpinbuffer: *const std::ffi::c_void,
        ninbuffersize: u32,
        lpoutbuffer: *mut std::ffi::c_void,
        noutbuffersize: u32,
        lpbytesreturned: *mut u32,
        lpoverlapped: *mut std::ffi::c_void,
    ) -> i32;
}

/// Ultra-fast (<50us) native Windows kernel IOCTL read for laptop built-in LCD brightness (`\\.\LCD`)!
fn get_lcd_ioctl_brightness() -> Option<f32> {
    const IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS: u32 = 0x0023_0498;
    const GENERIC_READ_U32: u32 = 0x8000_0000;
    const FILE_SHARE_RW: u32 = 0x0000_0003;
    const OPEN_EXISTING_U32: u32 = 3;
    unsafe {
        let dev = HSTRING::from(r"\\.\LCD");
        let h = CreateFileW(
            dev.as_ptr(),
            GENERIC_READ_U32,
            FILE_SHARE_RW,
            std::ptr::null(),
            OPEN_EXISTING_U32,
            0,
            windows::Win32::Foundation::HANDLE::default(),
        );
        if h.is_invalid() {
            return None;
        }
        let mut out = DisplayBrightnessIoctl { uc_display_policy: 0, uc_ac_brightness: 0, uc_dc_brightness: 0 };
        let mut ret = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
            std::ptr::null(),
            0,
            &mut out as *mut _ as *mut _,
            std::mem::size_of::<DisplayBrightnessIoctl>() as u32,
            &mut ret,
            std::ptr::null_mut(),
        ) != 0;
        let _ = CloseHandle(h);
        if ok && ret >= 3 {
            let val = if out.uc_display_policy == 2 { out.uc_dc_brightness } else { out.uc_ac_brightness };
            return Some((val as f32).clamp(0.0, 100.0));
        }
    }
    None
}

fn set_lcd_ioctl_brightness(pct: u8) -> bool {
    const IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS: u32 = 0x0023_049C;
    const GENERIC_RW: u32 = 0xC000_0000;
    const FILE_SHARE_RW: u32 = 0x0000_0003;
    const OPEN_EXISTING_U32: u32 = 3;
    unsafe {
        let dev = HSTRING::from(r"\\.\LCD");
        let h = CreateFileW(
            dev.as_ptr(),
            GENERIC_RW,
            FILE_SHARE_RW,
            std::ptr::null(),
            OPEN_EXISTING_U32,
            0,
            windows::Win32::Foundation::HANDLE::default(),
        );
        if h.is_invalid() {
            return false;
        }
        let inp = DisplayBrightnessIoctl {
            uc_display_policy: 3, // apply to both AC and DC
            uc_ac_brightness: pct.min(100),
            uc_dc_brightness: pct.min(100),
        };
        let mut ret = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS,
            &inp as *const _ as *const _,
            std::mem::size_of::<DisplayBrightnessIoctl>() as u32,
            std::ptr::null_mut(),
            0,
            &mut ret,
            std::ptr::null_mut(),
        ) != 0;
        let _ = CloseHandle(h);
        ok
    }
}

/// Real display brightness via ultra-fast native `\\.\LCD` IOCTL, DDC/CI (`Dxva2`), or WMI fallback!
pub fn get_display_brightness() -> Option<f32> {
    if let Some(v) = get_lcd_ioctl_brightness() {
        return Some(v);
    }
    if let Some(v) = get_ddcci_brightness() {
        return Some(v);
    }
    let out = std::process::Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1).CurrentBrightness",
        ])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    s.parse::<f32>().ok().map(|v| v.clamp(0.0, 100.0))
}

fn get_ddcci_brightness() -> Option<f32> {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut count = 0u32;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
            return None;
        }
        let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons).is_err() {
            return None;
        }
        let mut min_b = 0u32;
        let mut cur_b = 0u32;
        let mut max_b = 0u32;
        let ok = GetMonitorBrightness(mons[0].hPhysicalMonitor, &mut min_b, &mut cur_b, &mut max_b) != 0;
        let _ = DestroyPhysicalMonitors(&mons);
        if ok && max_b > min_b {
            Some(((cur_b.saturating_sub(min_b)) as f32 / (max_b - min_b) as f32) * 100.0)
        } else {
            None
        }
    }
}

fn set_ddcci_brightness(percent: u32) -> bool {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut count = 0u32;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
            return false;
        }
        let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons).is_err() {
            return false;
        }
        let mut any_ok = false;
        for m in &mons {
            let mut min_b = 0u32;
            let mut cur_b = 0u32;
            let mut max_b = 100u32;
            if GetMonitorBrightness(m.hPhysicalMonitor, &mut min_b, &mut cur_b, &mut max_b) != 0 && max_b > min_b {
                let target = min_b + ((max_b - min_b) as f32 * (percent.min(100) as f32 / 100.0)).round() as u32;
                if SetMonitorBrightness(m.hPhysicalMonitor, target) != 0 {
                    any_ok = true;
                }
            }
        }
        let _ = DestroyPhysicalMonitors(&mons);
        any_ok
    }
}

static PENDING_WMI_BRIGHTNESS: AtomicI32 = AtomicI32::new(-1);
static WMI_BRIGHT_WORKER: OnceLock<()> = OnceLock::new();
static FAST_HW_WAKE: OnceLock<std::sync::mpsc::Sender<()>> = OnceLock::new();

/// Wakes the fast hardware Volume+Brightness+Mic watcher immediately (<2ms after volume/brightness keypress!)
pub fn trigger_fast_hw_poll() {
    if let Some(tx) = FAST_HW_WAKE.get() {
        let _ = tx.send(());
    }
}

/// Sets real OS monitor brightness asynchronously (0ms UI latency!) via `\\.\LCD` IOCTL, DDC/CI, or WMI!
pub fn set_display_brightness(percent: f32) {
    let pct = percent.round().clamp(1.0, 100.0) as i32;
    PENDING_WMI_BRIGHTNESS.store(pct, Ordering::SeqCst);
    WMI_BRIGHT_WORKER.get_or_init(|| {
        thread::Builder::new()
            .name("np-brightness-async".into())
            .spawn(|| loop {
                let target = PENDING_WMI_BRIGHTNESS.swap(-1, Ordering::SeqCst);
                if target >= 0 {
                    let p = target as u32;
                    if !set_lcd_ioctl_brightness(p as u8) && !set_ddcci_brightness(p) {
                        let cmd = format!(
                            "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction SilentlyContinue; if ($m) {{ $m | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness={}}} | Out-Null }}",
                            p
                        );
                        let _ = std::process::Command::new("powershell")
                            .creation_flags(CREATE_NO_WINDOW)
                            .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
                            .output();
                    }
                }
                thread::sleep(Duration::from_millis(25));
            })
            .ok();
    });
}

/// Real Windows GPU Engine utilization % via native PDH counters (exact same source as Task Manager!)
struct PdhGpuMonitor {
    query: isize,
    counter: isize,
}

impl PdhGpuMonitor {
    fn new() -> Option<Self> {
        unsafe {
            let mut query = 0isize;
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let path = HSTRING::from(r"\GPU Engine(*)\Utilization Percentage");
            let mut counter = 0isize;
            if PdhAddEnglishCounterW(query, &path, 0, &mut counter) != 0 {
                let _ = PdhCloseQuery(query);
                return None;
            }
            let _ = PdhCollectQueryData(query);
            Some(Self { query, counter })
        }
    }

    fn sample_percent(&self) -> Option<f32> {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let mut buf_size = 0u32;
            let mut item_count = 0u32;
            let _ = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                None,
            );
            if buf_size == 0 || item_count == 0 {
                return Some(0.0);
            }
            let mut raw = vec![0u8; buf_size as usize];
            let ptr = raw.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                Some(ptr),
            ) != 0
            {
                return None;
            }
            let items = std::slice::from_raw_parts(ptr, item_count as usize);
            let mut total = 0.0f64;
            for it in items {
                if it.FmtValue.CStatus == 0 {
                    let v = it.FmtValue.Anonymous.doubleValue;
                    if v.is_finite() && v > 0.0 {
                        total += v;
                    }
                }
            }
            Some((total as f32).clamp(0.0, 100.0))
        }
    }
}

impl Drop for PdhGpuMonitor {
    fn drop(&mut self) {
        unsafe {
            if self.query != 0 {
                let _ = PdhCloseQuery(self.query);
            }
        }
    }
}

/// Real primary monitor refresh rate (Hz) + live DWM composition FPS
fn display_refresh_hz() -> u32 {
    unsafe {
        let mut dm = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).as_bool()
            && dm.dmDisplayFrequency >= 24
        {
            return dm.dmDisplayFrequency;
        }
    }
    60
}

fn read_dwm_frames_displayed() -> Option<u64> {
    unsafe {
        let mut info = DWM_TIMING_INFO {
            cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
            ..Default::default()
        };
        if DwmGetCompositionTimingInfo(HWND::default(), &mut info).is_ok() {
            Some(info.cFramesDisplayed)
        } else {
            None
        }
    }
}

fn list_audio_endpoints(enm: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<(String, String, bool)> {
    unsafe {
        let default_id = enm
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()
            .and_then(|d| d.GetId().ok())
            .map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                s
            })
            .unwrap_or_default();

        let Ok(col) = enm.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
            return Vec::new();
        };
        let count = col.GetCount().unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..count {
            let Ok(dev) = col.Item(i) else { continue };
            let id = dev
                .GetId()
                .ok()
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as _));
                    s
                })
                .unwrap_or_default();
            let name = dev
                .OpenPropertyStore(STGM_READ)
                .ok()
                .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName).ok())
                .and_then(|pv| {
                    let pw = PropVariantToStringAlloc(&pv).ok()?;
                    let s = pw.to_string().ok()?;
                    CoTaskMemFree(Some(pw.0 as _));
                    Some(s)
                })
                .unwrap_or_else(|| "Audio Device".into());
            let is_def = !default_id.is_empty() && id == default_id;
            out.push((id, name, is_def));
        }
        out
    }
}

/// Enumerates real active Windows playback audio devices `(device_id, friendly_name, is_default)`
pub fn list_audio_outputs(enm: &IMMDeviceEnumerator) -> Vec<(String, String, bool)> {
    list_audio_endpoints(enm, eRender)
}

/// Enumerates real active Windows microphone/input audio devices `(device_id, friendly_name, is_default)`
pub fn list_audio_inputs(enm: &IMMDeviceEnumerator) -> Vec<(String, String, bool)> {
    list_audio_endpoints(enm, eCapture)
}

/// Selects a specific audio output or input device as default immediately.
pub fn select_audio_endpoint(state: &SharedState, device_id: String, is_input: bool) {
    let mut picked_name: Option<String> = None;
    if let Ok(mut st) = state.write() {
        let list = if is_input {
            &mut st.telemetry.audio_inputs
        } else {
            &mut st.telemetry.audio_outputs
        };
        for (id, name, def) in list.iter_mut() {
            *def = *id == device_id;
            if *def {
                picked_name = Some(name.clone());
            }
        }
        st.audio_dropdown = crate::core::state::AudioDropdown::None;
        st.mark_dirty(crate::core::state::DIRTY_ISLAND);
    }
    let st_c = state.clone();
    thread::spawn(move || {
        if set_default_audio_endpoint(&device_id) {
            if let Some(name) = picked_name {
                if let Ok(mut st) = st_c.write() {
                    st.push_hud(
                        if is_input { HudKind::MicLive } else { HudKind::DeviceConnected },
                        if is_input { "Microphone input" } else { "Audio output" },
                        name,
                        None,
                        None,
                        2000,
                    );
                }
            }
        }
    });
}

/// Cycles to the next active Windows microphone input device and fires a live HUD!
pub fn cycle_audio_input(state: &SharedState) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enm) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return;
        };
        let ins = list_audio_inputs(&enm);
        if ins.len() < 2 {
            if let Ok(mut st) = state.write() {
                let cur = ins.first().map(|(_, n, _)| n.clone()).unwrap_or_else(|| "Default Mic".into());
                st.push_hud(HudKind::MicLive, "Microphone input", cur, None, None, 2000);
            }
            return;
        }
        let cur_idx = ins.iter().position(|(_, _, is_def)| *is_def).unwrap_or(0);
        let (next_id, next_name, _) = &ins[(cur_idx + 1) % ins.len()];
        if set_default_audio_endpoint(next_id) {
            if let Ok(mut st) = state.write() {
                st.push_hud(HudKind::MicLive, "Microphone input", next_name.clone(), None, None, 2400);
            }
        }
    }
}

fn friendly_audio_app_name(proc_name: &str, raw_display: &str) -> String {
    let clean = proc_name.trim_end_matches(".exe").trim();
    if !clean.is_empty() {
        let low = clean.to_ascii_lowercase();
        if low == "chrome" { return "Chrome".into(); }
        if low == "msedge" { return "Edge".into(); }
        if low == "firefox" { return "Firefox".into(); }
        if low == "spotify" { return "Spotify".into(); }
        if low == "discord" { return "Discord".into(); }
        if low == "obs64" { return "OBS Studio".into(); }
        if low == "vlc" { return "VLC".into(); }
        if low == "steam" || low == "steamwebhelper" { return "Steam".into(); }
        let mut chs = clean.chars();
        if let Some(first) = chs.next() {
            return first.to_uppercase().collect::<String>() + chs.as_str();
        }
    }
    let trimmed = raw_display.trim();
    if trimmed.is_empty() || trimmed.starts_with('@') {
        "Audio App".into()
    } else {
        trimmed.to_string()
    }
}

/// Enumerates all per-app WASAPI audio playback sessions on the default render endpoint.
pub fn enumerate_audio_sessions(enm: &IMMDeviceEnumerator) -> Vec<crate::core::state::AudioSessionItem> {
    use windows::core::Interface;
    unsafe {
        let Ok(dev) = enm.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return Vec::new();
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return Vec::new();
        };
        let Ok(se) = mgr.GetSessionEnumerator() else {
            return Vec::new();
        };
        let count = se.GetCount().unwrap_or(0);
        let mut grouped: HashMap<String, crate::core::state::AudioSessionItem> = HashMap::new();

        for i in 0..count {
            let Ok(ctrl) = se.GetSession(i) else { continue };
            if ctrl.GetState().ok() == Some(AudioSessionStateExpired) {
                continue;
            }
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
            let is_sys = ctrl2.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK;
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            let (proc_name, exe_path) = if is_sys {
                (String::new(), String::new())
            } else {
                process_info_for_pid(pid)
            };
            if proc_name.eq_ignore_ascii_case("windock.exe") {
                continue;
            }
            let raw_disp = ctrl2
                .GetDisplayName()
                .ok()
                .map(|pw| {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as _));
                    s
                })
                .unwrap_or_default();

            let key = if is_sys {
                "system_sounds".to_string()
            } else if !proc_name.is_empty() {
                proc_name.to_ascii_lowercase()
            } else {
                format!("pid:{}", pid)
            };

            let Ok(sv) = ctrl.cast::<ISimpleAudioVolume>() else { continue };
            let volume = (sv.GetMasterVolume().unwrap_or(1.0) * 100.0).clamp(0.0, 100.0);
            let muted = sv.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let peak = ctrl
                .cast::<IAudioMeterInformation>()
                .ok()
                .and_then(|m| m.GetPeakValue().ok())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);

            if let Some(existing) = grouped.get_mut(&key) {
                existing.peak = existing.peak.max(peak);
                if peak > 0.01 {
                    existing.volume = volume;
                    existing.muted = muted;
                }
                continue;
            }

            let display_name = if is_sys {
                "System Sounds".to_string()
            } else {
                friendly_audio_app_name(&proc_name, &raw_disp)
            };
            let hint = if exe_path.is_empty() { None } else { Some(exe_path.as_str()) };
            let icon_rgba = if is_sys {
                None
            } else {
                crate::integrations::app_icons::resolve_app_icon(&display_name, hint)
            };
            grouped.insert(
                key.clone(),
                crate::core::state::AudioSessionItem {
                    pid,
                    key,
                    display_name,
                    exe_path,
                    icon_rgba,
                    volume,
                    muted,
                    peak,
                    is_system: is_sys,
                },
            );
        }

        let mut list: Vec<_> = grouped.into_values().collect();
        list.sort_by(|a, b| {
            a.is_system
                .cmp(&b.is_system)
                .then_with(|| (b.peak > 0.01).cmp(&(a.peak > 0.01)))
                .then_with(|| b.peak.total_cmp(&a.peak))
                .then_with(|| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()))
        });
        list
    }
}

fn with_matching_audio_sessions(app_key: &str, mut f: impl FnMut(&ISimpleAudioVolume)) {
    use windows::core::Interface;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enm) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return;
        };
        let Ok(dev) = enm.GetDefaultAudioEndpoint(eRender, eConsole) else { return };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { return };
        let Ok(se) = mgr.GetSessionEnumerator() else { return };
        let count = se.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = se.GetSession(i) else { continue };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
            let is_sys = ctrl2.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK;
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            let key = if is_sys {
                "system_sounds".to_string()
            } else {
                let (proc_name, _) = process_info_for_pid(pid);
                if !proc_name.is_empty() {
                    proc_name.to_ascii_lowercase()
                } else {
                    format!("pid:{}", pid)
                }
            };
            if key == app_key {
                if let Ok(sv) = ctrl.cast::<ISimpleAudioVolume>() {
                    f(&sv);
                }
            }
        }
    }
}

pub fn set_app_session_volume(app_key: &str, vol_0_100: f32) {
    let scalar = (vol_0_100 / 100.0).clamp(0.0, 1.0);
    with_matching_audio_sessions(app_key, |sv| unsafe {
        let _ = sv.SetMasterVolume(scalar, std::ptr::null());
    });
}

pub fn toggle_app_session_mute(app_key: &str) -> Option<bool> {
    let mut new_mute: Option<bool> = None;
    with_matching_audio_sessions(app_key, |sv| unsafe {
        let target = match new_mute {
            Some(m) => m,
            None => {
                let cur = sv.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                let next = !cur;
                new_mute = Some(next);
                next
            }
        };
        let _ = sv.SetMute(target, std::ptr::null());
    });
    new_mute
}

/// Switches Windows default audio output device natively via `IPolicyConfig` COM interface!
pub fn set_default_audio_endpoint(device_id: &str) -> bool {
    // Undocumented but stable since Windows Vista -> Windows 11 24H2:
    // CLSID_PolicyConfigClient = {870af99c-171d-4f9e-af0d-e63df40c2bc9}
    // IID_IPolicyConfig        = {f8679f50-850a-41cf-9c72-430f290290c8}
    const CLSID_POLICY_CONFIG: windows::core::GUID =
        windows::core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_IPOLICY_CONFIG: windows::core::GUID =
        windows::core::GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    #[repr(C)]
    struct IPolicyConfigVtbl {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
        _methods: [usize; 10], // slots 3..12
        set_default_endpoint:
            unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, i32) -> windows::core::HRESULT,
    }

    unsafe {
        use windows::core::{IUnknown, Interface};
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(unk) = CoCreateInstance::<_, IUnknown>(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL) else {
            return false;
        };
        let mut raw: *mut std::ffi::c_void = std::ptr::null_mut();
        if unk.query(&IID_IPOLICY_CONFIG, &mut raw).is_err() || raw.is_null() {
            return false;
        }
        let vtbl = *(raw as *const *const IPolicyConfigVtbl);
        let wide = HSTRING::from(device_id);
        let r0 = ((*vtbl).set_default_endpoint)(raw, PCWSTR(wide.as_ptr()), 0); // eConsole
        let _ = ((*vtbl).set_default_endpoint)(raw, PCWSTR(wide.as_ptr()), 1); // eMultimedia
        let _ = ((*vtbl).set_default_endpoint)(raw, PCWSTR(wide.as_ptr()), 2); // eCommunications
        ((*vtbl).release)(raw);
        r0.is_ok()
    }
}

/// Cycles to the next active Windows audio output device and fires a live HUD!
pub fn cycle_audio_output(state: &SharedState) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enm) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return;
        };
        let outs = list_audio_outputs(&enm);
        if outs.len() < 2 {
            if let Ok(mut st) = state.write() {
                let cur = outs.first().map(|(_, n, _)| n.clone()).unwrap_or_else(|| "Default".into());
                st.push_hud(HudKind::Volume, "Audio output", cur, None, None, 2000);
            }
            return;
        }
        let cur_idx = outs.iter().position(|(_, _, is_def)| *is_def).unwrap_or(0);
        let (next_id, next_name, _) = &outs[(cur_idx + 1) % outs.len()];
        if set_default_audio_endpoint(next_id) {
            if let Ok(mut st) = state.write() {
                st.push_hud(HudKind::DeviceConnected, "Audio output", next_name.clone(), None, None, 2400);
            }
        }
    }
}

/// Plays subtle Windows chime when a Reminder goes off
pub fn play_reminder_chime() {
    unsafe {
        let _ = MessageBeep(MB_ICONASTERISK);
    }
}

/// Reads newly appended Windows Toast XML entries from `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db-wal`
struct ToastMirrorWatcher {
    path: PathBuf,
    last_len: u64,
    seen_hashes: HashSet<u64>,
}

impl ToastMirrorWatcher {
    fn new() -> Self {
        let path = std::env::var("LOCALAPPDATA")
            .map(|l| PathBuf::from(l).join(r"Microsoft\Windows\Notifications\wpndatabase.db-wal"))
            .unwrap_or_default();
        let last_len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Self { path, last_len, seen_hashes: HashSet::new() }
    }

    fn poll_new_toasts(&mut self) -> Vec<(String, String, String, Option<String>)> {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return Vec::new();
        };
        let len = meta.len();
        if len <= self.last_len || len == 0 {
            if len < self.last_len {
                self.last_len = len;
            }
            return Vec::new();
        }
        // Only inspect the newly appended bytes (cap at 256 KB to stay super lightweight!)
        let start = self.last_len.max(len.saturating_sub(262_144));
        self.last_len = len;
        let Ok(mut f) = std::fs::File::open(&self.path) else {
            return Vec::new();
        };
        use std::io::{Read, Seek, SeekFrom};
        if f.seek(SeekFrom::Start(start)).is_err() {
            return Vec::new();
        }
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() {
            return Vec::new();
        }
        let text = String::from_utf8_lossy(&buf);
        let mut out = Vec::new();
        let mut offset = 0usize;
        while let Some(rel_pos) = text[offset..].find("<toast") {
            let abs_pos = offset + rel_pos;
            let slice = &text[abs_pos..];
            let Some(end) = slice.find("</toast>") else { break };
            let xml = &slice[..end + 8];
            let mut ctx_start = abs_pos.saturating_sub(320);
            while ctx_start > 0 && !text.is_char_boundary(ctx_start) {
                ctx_start -= 1;
            }
            let ctx_before = &text[ctx_start..abs_pos];

            let mut texts = Vec::new();
            let mut cur = xml;
            while let Some(tp) = cur.find("<text") {
                let after = &cur[tp..];
                let Some(gt) = after.find('>') else { break };
                let body = &after[gt + 1..];
                let Some(cl) = body.find("</text>") else { break };
                let val = body[..cl]
                    .replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&apos;", "'")
                    .replace("&#39;", "'")
                    .trim()
                    .to_string();
                if !val.is_empty() {
                    texts.push(val);
                }
                cur = &body[cl + 7..];
            }

            // Prefer explicit appLogoOverride image over hero banner images for authentic app logos
            let icon_hint = extract_app_logo_hint(xml).or_else(|| extract_xml_attr(xml, "<image", "src"));
            let app_name = detect_toast_app_name(ctx_before, xml, icon_hint.as_deref());
            if app_name.eq_ignore_ascii_case("WinDock") {
                offset = abs_pos + end + 8;
                continue;
            }

            if !texts.is_empty() {
                let title = texts[0].clone();
                let body = texts.get(1).cloned().unwrap_or_default();
                let mut h = 1469598103934665603u64;
                for b in app_name.bytes().chain(title.bytes()).chain(body.bytes()) {
                    h ^= b as u64;
                    h = h.wrapping_mul(1099511628211);
                }
                if self.seen_hashes.insert(h) {
                    if self.seen_hashes.len() > 200 {
                        self.seen_hashes.clear();
                        self.seen_hashes.insert(h);
                    }
                    out.push((app_name, title, body, icon_hint));
                }
            }
            offset = abs_pos + end + 8;
        }
        out
    }
}

fn extract_app_logo_hint(xml: &str) -> Option<String> {
    let mut rest = xml;
    while let Some(idx) = rest.find("<image") {
        let after = &rest[idx..];
        let Some(close) = after.find('>') else { break };
        let tag = &after[..close];
        if tag.contains("appLogoOverride") {
            if let Some(src) = extract_xml_attr(tag, "<image", "src") {
                return Some(src);
            }
        }
        rest = &after[close + 1..];
    }
    None
}

fn extract_xml_attr(xml: &str, tag_prefix: &str, attr_name: &str) -> Option<String> {
    let idx = xml.find(tag_prefix)?;
    let rest = &xml[idx..];
    let close = rest.find('>')?;
    let tag = &rest[..close];
    let pat_dq = format!("{}=\"", attr_name);
    if let Some(p) = tag.find(&pat_dq) {
        let after = &tag[p + pat_dq.len()..];
        let end = after.find('"')?;
        return Some(after[..end].to_string());
    }
    let pat_sq = format!("{}='", attr_name);
    if let Some(p) = tag.find(&pat_sq) {
        let after = &tag[p + pat_sq.len()..];
        let end = after.find('\'')?;
        return Some(after[..end].to_string());
    }
    None
}

fn detect_toast_app_name(ctx_before: &str, xml: &str, icon_hint: Option<&str>) -> String {
    let combined = format!(
        "{} {} {}",
        ctx_before.to_ascii_lowercase(),
        xml.to_ascii_lowercase(),
        icon_hint.unwrap_or("").to_ascii_lowercase()
    );
    const KNOWN: &[(&str, &str)] = &[
        ("discord", "Discord"),
        ("whatsapp", "WhatsApp"),
        ("telegram", "Telegram"),
        ("slack", "Slack"),
        ("spotify", "Spotify"),
        ("ms-teams", "Microsoft Teams"),
        ("msteams", "Microsoft Teams"),
        ("teams", "Microsoft Teams"),
        ("outlook", "Outlook"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("firefox", "Firefox"),
        ("brave", "Brave"),
        ("opera", "Opera"),
        ("vivaldi", "Vivaldi"),
        ("vscode", "VS Code"),
        ("cursor", "Cursor"),
        ("steam", "Steam"),
        ("epicgames", "Epic Games"),
        ("notion", "Notion"),
        ("figma", "Figma"),
        ("antigravity", "Antigravity"),
        ("obs64", "OBS Studio"),
        ("obs-studio", "OBS Studio"),
        ("explorer", "File Explorer"),
        ("securityhealth", "Windows Security"),
        ("windowsdefender", "Windows Security"),
        ("yourphone", "Phone Link"),
        ("phoneexperience", "Phone Link"),
        ("powertoys", "PowerToys"),
        ("onedrive", "OneDrive"),
        ("windowsstore", "Microsoft Store"),
        ("xbox", "Xbox"),
        ("zoom", "Zoom"),
        ("signal", "Signal"),
        ("armourycrate", "Armoury Crate"),
        ("screensketch", "Snipping Tool"),
        ("snippingtool", "Snipping Tool"),
        ("nvidia", "NVIDIA"),
        ("chatgpt", "ChatGPT"),
        ("claude", "Claude"),
    ];
    for &(needle, label) in KNOWN {
        if combined.contains(needle) {
            return label.to_string();
        }
    }
    // Check explicit <header title="..."/> inside Windows toast XML
    if let Some(hdr) = extract_xml_attr(xml, "<header", "title") {
        if !hdr.trim().is_empty() {
            return hdr;
        }
    }
    // Extract real executable stem from icon_hint or WAL context before <toast (e.g. `...\MyApp.exe`)
    for src in [icon_hint.unwrap_or(""), ctx_before] {
        if let Some(exe_pos) = src.to_ascii_lowercase().rfind(".exe") {
            let prefix = &src[..exe_pos];
            let stem = prefix
                .rsplit(['\\', '/', '#', '\0', ' ', '"', '\'', ':', '!'])
                .next()
                .unwrap_or("")
                .trim();
            if stem.len() >= 2
                && stem.len() <= 28
                && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && !stem.eq_ignore_ascii_case("toast")
                && !stem.eq_ignore_ascii_case("svchost")
            {
                let mut chs = stem.chars();
                if let Some(first) = chs.next() {
                    return first.to_uppercase().collect::<String>() + chs.as_str();
                }
            }
        }
    }
    "Windows".into()
}

#[allow(dead_code)]
pub fn close_window(hwnd_raw: isize) {
    unsafe {
        let _ = PostMessageW(HWND(hwnd_raw as _), WM_CLOSE, windows::Win32::Foundation::WPARAM(0), LPARAM(0));
    }
}

#[allow(dead_code)]
pub fn terminate_window_process(hwnd_raw: isize) {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(HWND(hwnd_raw as _), Some(&mut pid));
        if pid != 0 {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(h, 1);
                let _ = CloseHandle(h);
            }
        }
    }
}

pub fn enumerate_open_windows() -> Vec<TaskbarWindowInfo> {
    struct Ctx {
        fg: HWND,
        out: Vec<TaskbarWindowInfo>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (style & WS_VISIBLE.0) == 0 || (ex & WS_EX_TOOLWINDOW.0) != 0 {
            return BOOL(1);
        }
        if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
            if !owner.is_invalid() && (ex & WS_EX_APPWINDOW.0) == 0 {
                return BOOL(1);
            }
        }
        // Skip cloaked UWP/background shell windows so taskbar shows ONLY real desktop apps!
        let mut cloaked: u32 = 0;
        let _ = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return BOOL(1);
        }
        let mut title_buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut title_buf);
        if len <= 0 {
            return BOOL(1);
        }
        let title = String::from_utf16_lossy(&title_buf[..len as usize]);
        if title == "Program Manager"
            || title == "Windows Input Experience"
            || title == "Microsoft Text Input Application"
            || title.starts_with("WinDock")
        {
            return BOOL(1);
        }
        let (proc_name, exe_path) = process_info_for_hwnd(hwnd);
        if proc_name.eq_ignore_ascii_case("TextInputHost.exe") {
            return BOOL(1);
        }
        let hint = if exe_path.is_empty() { None } else { Some(exe_path.as_str()) };
        let icon_rgba = crate::integrations::app_icons::resolve_app_icon(&proc_name, hint);
        ctx.out.push(TaskbarWindowInfo {
            hwnd: hwnd.0 as isize,
            title,
            process_name: proc_name,
            exe_path,
            icon_rgba,
            is_foreground: hwnd == ctx.fg,
            is_minimized: IsIconic(hwnd).as_bool(),
        });
        BOOL(1)
    }

    unsafe {
        let mut ctx = Ctx { fg: GetForegroundWindow(), out: Vec::new() };
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
        ctx.out
    }
}

/// Fast PID -> (proc_name, exe_path) cache so `enumerate_open_windows` & `enumerate_tray_apps`
/// avoid calling `OpenProcess` + `QueryFullProcessImageNameW` on every window every second!
static PID_INFO_CACHE: OnceLock<std::sync::Mutex<HashMap<u32, (String, String)>>> = OnceLock::new();

fn process_info_for_pid(pid: u32) -> (String, String) {
    if pid == 0 {
        return (String::new(), String::new());
    }
    let cache = PID_INFO_CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(hit) = g.get(&pid) {
            return hit.clone();
        }
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (String::new(), String::new());
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return (String::new(), String::new());
        }
        let full_str = OsString::from_wide(&buf[..len as usize]).to_string_lossy().into_owned();
        let name = Path::new(&full_str)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Ok(mut g) = cache.lock() {
            if g.len() > 256 {
                g.clear();
            }
            g.insert(pid, (name.clone(), full_str.clone()));
        }
        (name, full_str)
    }
}

fn process_info_for_hwnd(hwnd: HWND) -> (String, String) {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        process_info_for_pid(pid)
    }
}

/// Expands Windows Known Folder GUID prefixes stored in `HKCU\Control Panel\NotifyIconSettings`
fn expand_known_folder_guid(raw: &str) -> String {
    let up = raw.to_ascii_uppercase();
    if let Some(rest) = up.strip_prefix("{6D809377-6AF0-444B-8957-A3773F02200E}") {
        return format!("C:\\Program Files{}", &raw[raw.len() - rest.len()..]);
    }
    if let Some(rest) = up.strip_prefix("{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}") {
        return format!("C:\\Program Files (x86){}", &raw[raw.len() - rest.len()..]);
    }
    if let Some(rest) = up.strip_prefix("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}") {
        return format!("C:\\Windows\\System32{}", &raw[raw.len() - rest.len()..]);
    }
    if let Some(rest) = up.strip_prefix("{F38BF404-1D43-42F2-9305-67DE0B28FC23}") {
        return format!("C:\\Windows{}", &raw[raw.len() - rest.len()..]);
    }
    raw.to_string()
}

/// Reads Windows 11 `HKCU\Control Panel\NotifyIconSettings` registry metadata (exe_lower -> (tooltip, promoted))
fn read_notify_icon_settings_meta() -> HashMap<String, (String, bool)> {
    let mut map = HashMap::new();
    unsafe {
        let mut root = HKEY::default();
        let sub = HSTRING::from(r"Control Panel\NotifyIconSettings");
        if RegOpenKeyExW(HKEY_CURRENT_USER, &sub, 0, KEY_READ, &mut root).is_err() {
            return map;
        }
        let mut idx = 0u32;
        let mut key_buf = [0u16; 128];
        let v_exe = HSTRING::from("ExecutablePath");
        let v_tip = HSTRING::from("InitialTooltip");
        let v_pro = HSTRING::from("IsPromoted");
        loop {
            let mut klen = key_buf.len() as u32;
            if RegEnumKeyExW(root, idx, PWSTR(key_buf.as_mut_ptr()), &mut klen, None, PWSTR::null(), None, None).is_err() {
                break;
            }
            idx += 1;
            let kname = HSTRING::from(String::from_utf16_lossy(&key_buf[..klen as usize]));
            let mut child = HKEY::default();
            if RegOpenKeyExW(root, &kname, 0, KEY_READ, &mut child).is_ok() {
                let mut ebuf = [0u16; 520];
                let mut esz = (ebuf.len() * 2) as u32;
                let has_exe = RegQueryValueExW(child, &v_exe, None, None, Some(ebuf.as_mut_ptr() as *mut u8), Some(&mut esz)).is_ok();
                if has_exe && esz >= 4 {
                    let elen = (esz as usize / 2).saturating_sub(1);
                    let expanded = expand_known_folder_guid(&String::from_utf16_lossy(&ebuf[..elen]));
                    let base = Path::new(&expanded)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_ascii_lowercase())
                        .unwrap_or_default();
                    if !base.is_empty() {
                        let mut tbuf = [0u16; 260];
                        let mut tsz = (tbuf.len() * 2) as u32;
                        let tip = if RegQueryValueExW(child, &v_tip, None, None, Some(tbuf.as_mut_ptr() as *mut u8), Some(&mut tsz)).is_ok() && tsz >= 4 {
                            let tlen = (tsz as usize / 2).saturating_sub(1);
                            String::from_utf16_lossy(&tbuf[..tlen]).trim().to_string()
                        } else {
                            String::new()
                        };
                        let mut pro: u32 = 0;
                        let mut psz = 4u32;
                        let promoted = RegQueryValueExW(child, &v_pro, None, None, Some(&mut pro as *mut u32 as *mut u8), Some(&mut psz)).is_ok() && pro != 0;
                        let entry = map.entry(base).or_insert_with(|| (tip.clone(), promoted));
                        if entry.0.is_empty() && !tip.is_empty() {
                            entry.0 = tip;
                        }
                        if promoted {
                            entry.1 = true;
                        }
                    }
                }
                let _ = RegCloseKey(child);
            }
        }
        let _ = RegCloseKey(root);
    }
    map
}

/// Enumerates real active Windows System Tray resident apps for the custom WinDock Taskbar!
/// Always places WinDock itself first, followed by live running system tray applications
/// cross-referenced with Windows 11 `NotifyIconSettings` + real extracted Windows icons.
pub fn enumerate_tray_apps(open_wins: &[TaskbarWindowInfo]) -> Vec<TrayAppInfo> {
    static NOTIFY_META: OnceLock<HashMap<String, (String, bool)>> = OnceLock::new();
    let meta = NOTIFY_META.get_or_init(read_notify_icon_settings_meta);

    // Well-known Windows System Tray resident executables -> friendly labels
    const KNOWN_TRAY_APPS: &[(&str, &str)] = &[
        ("securityhealthsystray.exe", "Windows Security"),
        ("discord.exe", "Discord"),
        ("whatsapp.root.exe", "WhatsApp"),
        ("whatsapp.exe", "WhatsApp"),
        ("telegram.exe", "Telegram"),
        ("spotify.exe", "Spotify"),
        ("steam.exe", "Steam"),
        ("onedrive.exe", "OneDrive"),
        ("powertoys.exe", "PowerToys"),
        ("powertoys.awake.exe", "PowerToys Awake"),
        ("obs64.exe", "OBS Studio"),
        ("nvcontainer.exe", "NVIDIA Settings"),
        ("nvtray.exe", "NVIDIA Settings"),
        ("armourycrate.exe", "Armoury Crate"),
        ("phoneexperiencehost.exe", "Phone Link"),
        ("ccxprocess.exe", "Creative Cloud"),
        ("wps.exe", "WPS Office"),
        ("jusched.exe", "Java Update"),
        ("everything.exe", "Everything"),
        ("sharex.exe", "ShareX"),
        ("slack.exe", "Slack"),
        ("ms-teams.exe", "Microsoft Teams"),
        ("rtkauduservice64.exe", "Realtek Audio"),
        ("wallpaper64.exe", "Wallpaper Engine"),
        ("epicgameslauncher.exe", "Epic Games"),
        ("vanguardtray.exe", "Riot Vanguard"),
        ("riotclientservices.exe", "Riot Client"),
        ("msi afterburner.exe", "MSI Afterburner"),
        ("parsec.exe", "Parsec"),
        ("tailscale-ipn.exe", "Tailscale"),
        ("nordvpn.exe", "NordVPN"),
        ("mullvad-gui.exe", "Mullvad VPN"),
        ("syncthing.exe", "Syncthing"),
        ("autohotkey64.exe", "AutoHotkey"),
    ];
    // System noise processes that should NEVER appear as user tray icons even if in registry
    const SKIP_TRAY_PROCS: &[&str] = &[
        "explorer.exe", "svchost.exe", "conhost.exe", "cmd.exe", "powershell.exe",
        "runtimebroker.exe", "sihost.exe", "taskhostw.exe", "searchhost.exe",
        "shellhost.exe", "textinputhost.exe", "lockapp.exe", "applicationframehost.exe",
        "windock.exe", "windock.exe", "msedgewebview2.exe", "node.exe",
        "language_server.exe", "dataexchangehost.exe", "widgetboard.exe", "widgetservice.exe",
    ];

    let mut out = Vec::with_capacity(12);
    // 1. Always pin WinDock itself first! (Left-click toggles Island, Right-click opens silky Options Menu!)
    out.push(TrayAppInfo {
        id: "windock".into(),
        label: "WinDock".into(),
        proc_name: "windock.exe".into(),
        exe_path: std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        hwnd: 0,
        icon_rgba: None,
        is_windock: true,
        promoted: true,
    });

    // 2. Snapshot currently running user processes via EnumProcesses + cached PID table
    let mut pids = [0u32; 512];
    let mut needed = 0u32;
    let count = unsafe {
        if EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut needed).is_ok() {
            (needed as usize / 4).min(pids.len())
        } else {
            0
        }
    };

    let mut seen_ids: HashSet<String> = HashSet::new();
    seen_ids.insert("windock".into());

    let mut found: Vec<TrayAppInfo> = Vec::new();
    for &pid in &pids[..count] {
        if pid == 0 {
            continue;
        }
        let (pname, exe_path) = process_info_for_pid(pid);
        if pname.is_empty() {
            continue;
        }
        let low = pname.to_ascii_lowercase();
        if SKIP_TRAY_PROCS.contains(&low.as_str()) {
            continue;
        }
        // Group PowerToys helper subprocesses under one single clean PowerToys tray icon
        let dedup_id = if low.starts_with("powertoys") {
            "powertoys".to_string()
        } else if low.starts_with("whatsapp") {
            "whatsapp".to_string()
        } else {
            low.clone()
        };
        if seen_ids.contains(&dedup_id) {
            continue;
        }

        let known_lbl = KNOWN_TRAY_APPS.iter().find(|(k, _)| *k == low).map(|(_, l)| *l);
        let reg_entry = meta.get(&low);
        if known_lbl.is_none() && reg_entry.is_none() {
            continue;
        }

        seen_ids.insert(dedup_id.clone());
        let reg_tip = reg_entry.map(|(t, _)| t.as_str()).unwrap_or("");
        let promoted = reg_entry.map(|(_, p)| *p).unwrap_or(false)
            || matches!(low.as_str(), "securityhealthsystray.exe" | "discord.exe" | "whatsapp.root.exe" | "spotify.exe" | "steam.exe" | "onedrive.exe");
        let label = if let Some(kl) = known_lbl {
            kl.to_string()
        } else if !reg_tip.is_empty() {
            reg_tip.lines().next().unwrap_or(reg_tip).chars().take(28).collect()
        } else {
            pname.trim_end_matches(".exe").trim_end_matches(".EXE").to_string()
        };

        let matching_hwnd = open_wins
            .iter()
            .find(|w| w.process_name.eq_ignore_ascii_case(&pname))
            .map(|w| w.hwnd)
            .unwrap_or(0);
        let hint = if exe_path.is_empty() { None } else { Some(exe_path.as_str()) };
        let icon_rgba = crate::integrations::app_icons::resolve_app_icon(&pname, hint);

        found.push(TrayAppInfo {
            id: dedup_id,
            label,
            proc_name: pname,
            exe_path,
            hwnd: matching_hwnd,
            icon_rgba,
            is_windock: false,
            promoted,
        });
    }

    // Sort promoted & icon-bearing apps first for a crisp, authentic Windows 11 tray bar
    found.sort_by(|a, b| {
        b.promoted
            .cmp(&a.promoted)
            .then_with(|| b.icon_rgba.is_some().cmp(&a.icon_rgba.is_some()))
            .then_with(|| a.label.cmp(&b.label))
    });
    found.truncate(14);
    out.extend(found);
    out
}

/// Activates/restores a System Tray resident app when clicked from the custom taskbar or tray overflow!
pub fn activate_tray_app(hwnd: isize, exe_path: &str, proc_name: &str) {
    if hwnd != 0 {
        focus_window(hwnd);
        return;
    }
    let low = proc_name.to_ascii_lowercase();
    if low == "securityhealthsystray.exe" {
        shell_open("windowsdefender:");
    } else if low == "phoneexperiencehost.exe" {
        shell_open("ms-phone:");
    } else if low.starts_with("whatsapp") {
        shell_open("whatsapp:");
    } else if !exe_path.is_empty() {
        shell_open(exe_path);
    } else if !proc_name.is_empty() {
        shell_open(proc_name);
    }
}

fn process_name_for_hwnd(hwnd: HWND) -> String {
    process_info_for_hwnd(hwnd).0
}

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn total_network_bytes() -> (u64, u64) {
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return (0, 0);
        }
        let count = (*table).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), count);
        let mut rx = 0u64;
        let mut tx = 0u64;
        for row in rows {
            // Skip software loopback (Type 24)
            if row.Type == 24 {
                continue;
            }
            rx = rx.saturating_add(row.InOctets);
            tx = tx.saturating_add(row.OutOctets);
        }
        FreeMibTable(table as _);
        (rx, tx)
    }
}

/// Spawns the lightweight background telemetry + instant HW volume/brightness + foreground window + privacy sensor threads
pub fn spawn_system_monitor(state: SharedState) {
    // 1. Ultra-low-latency Volume + Brightness + Mic watcher (<5ms on keypress, <=70ms external!)
    let (hw_tx, hw_rx) = std::sync::mpsc::channel::<()>();
    let _ = FAST_HW_WAKE.set(hw_tx);
    let st_hw = state.clone();
    thread::Builder::new()
        .name("np-fast-hw".into())
        .spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            let audio_enum: Option<IMMDeviceEnumerator> = unsafe {
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
            };
            let mut render_epv: Option<IAudioEndpointVolume> = None;
            let mut render_meter: Option<IAudioMeterInformation> = None;
            let mut mic_epv: Option<IAudioEndpointVolume> = None;
            let mut mic_meter: Option<IAudioMeterInformation> = None;
            let mut prev_vol: Option<(f32, bool)> = None;
            let mut prev_mic: Option<bool> = None;
            let mut prev_bright: Option<f32> = get_lcd_ioctl_brightness().or_else(get_ddcci_brightness);
            if let Some(b0) = prev_bright {
                if let Ok(mut st) = st_hw.write() { st.telemetry.brightness = b0; }
            }
            let has_lcd_ioctl = get_lcd_ioctl_brightness().is_some();
            let mut tick: u64 = 0;

            loop {
                tick = tick.wrapping_add(1);
                // Re-acquire COM endpoint every ~3.5s or if missing (handles headphone plug/unplug cleanly!)
                if render_epv.is_none() || render_meter.is_none() || mic_meter.is_none() || tick % 50 == 0 {
                    unsafe {
                        if let Some(enm) = audio_enum.as_ref() {
                            if let Ok(d) = enm.GetDefaultAudioEndpoint(eRender, eConsole) {
                                render_epv = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok();
                                render_meter = d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok();
                            }
                            if let Ok(d) = enm.GetDefaultAudioEndpoint(eCapture, eConsole) {
                                mic_epv = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok();
                                mic_meter = d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok();
                            }
                        }
                    }
                }

                let mut vol_sample: Option<(f32, bool)> = None;
                let mut mic_sample: Option<bool> = None;
                unsafe {
                    if let Some(epv) = render_epv.as_ref() {
                        if let (Ok(v), Ok(m)) = (epv.GetMasterVolumeLevelScalar(), epv.GetMute()) {
                            vol_sample = Some(((v * 100.0).round(), m.as_bool()));
                        } else {
                            render_epv = None;
                        }
                    }
                    if let Some(epv) = mic_epv.as_ref() {
                        if let Ok(m) = epv.GetMute() {
                            mic_sample = Some(m.as_bool());
                        } else {
                            mic_epv = None;
                        }
                    }
                }

                // Read brightness: <50us via \\.\LCD on laptops every tick; DDC/CI every ~500ms on external monitors
                let bright_sample = if has_lcd_ioctl {
                    get_lcd_ioctl_brightness()
                } else if tick % 7 == 0 {
                    get_ddcci_brightness()
                } else {
                    None
                };

                let vol_changed = match (prev_vol, vol_sample) {
                    (Some((pv, pm)), Some((cv, cm))) => (pv - cv).abs() >= 1.0 || pm != cm,
                    _ => false,
                };
                let mic_changed = match (prev_mic, mic_sample) {
                    (Some(pm), Some(cm)) => pm != cm,
                    _ => false,
                };
                let bright_changed = match (prev_bright, bright_sample) {
                    (Some(pb), Some(cb)) => (pb - cb).abs() >= 1.0,
                    _ => false,
                };

                if vol_changed || mic_changed || bright_changed || prev_vol.is_none() {
                    if let Ok(mut st) = st_hw.write() {
                        if let Some((cv, cm)) = vol_sample {
                            let ui_diff = (st.telemetry.volume - cv).abs() >= 1.0 || st.telemetry.muted != cm;
                            st.telemetry.volume = cv;
                            st.telemetry.muted = cm;
                            if vol_changed && ui_diff {
                                if st.settings.show_volume_hud {
                                    if st.settings.replace_volume_flyout {
                                        hide_windows_volume_flyout();
                                    }
                                    let label = if cm || cv < 0.5 { "Muted".to_string() } else { format!("Volume {:.0}%", cv) };
                                    st.push_hud(HudKind::Volume, label, "Audio", Some(if cm { 0.0 } else { cv }), None, 1800);
                                } else {
                                    st.needs_redraw = true;
                                    crate::core::state::notify_ui_wakeup();
                                }
                            }
                        }
                        if let Some(cm) = mic_sample {
                            let ui_diff = st.telemetry.mic_muted != cm;
                            st.telemetry.mic_muted = cm;
                            if mic_changed && ui_diff && st.settings.show_mic_hud {
                                st.push_hud(
                                    if cm { HudKind::MicMuted } else { HudKind::MicLive },
                                    if cm { "Microphone muted" } else { "Microphone on" },
                                    "Audio input",
                                    None,
                                    Some(if cm { crate::core::theme::COLOR_RED } else { crate::core::theme::COLOR_GREEN }),
                                    1800,
                                );
                            }
                        }
                        if let Some(cb) = bright_sample {
                            let ui_diff = (st.telemetry.brightness - cb).abs() >= 1.0;
                            st.telemetry.brightness = cb;
                            if bright_changed && ui_diff {
                                if st.settings.show_brightness_hud {
                                    st.push_hud(
                                        HudKind::Brightness,
                                        format!("Brightness {:.0}%", cb),
                                        "Display",
                                        Some(cb),
                                        Some(crate::core::theme::COLOR_YELLOW),
                                        1800,
                                    );
                                } else {
                                    st.needs_redraw = true;
                                    crate::core::state::notify_ui_wakeup();
                                }
                            }
                        }
                    }
                }
                if vol_sample.is_some() { prev_vol = vol_sample; }
                if mic_sample.is_some() { prev_mic = mic_sample; }
                if bright_sample.is_some() { prev_bright = bright_sample; }

                let audio_active = st_hw
                    .read()
                    .map(|s| {
                        s.media.is_playing
                            || (s.expanded && s.active_tab == crate::core::config::CardPanel::Call)
                    })
                    .unwrap_or(false);
                if audio_active {
                    let mut pk_out: Option<f32> = None;
                    let mut pk_mic: Option<f32> = None;
                    unsafe {
                        if let Some(rm) = render_meter.as_ref() {
                            if let Ok(pk) = rm.GetPeakValue() {
                                pk_out = Some(pk.clamp(0.0, 1.0));
                            } else {
                                render_meter = None;
                            }
                        }
                        if let Some(mm) = mic_meter.as_ref() {
                            if let Ok(pk) = mm.GetPeakValue() {
                                pk_mic = Some(pk.clamp(0.0, 1.0));
                            } else {
                                mic_meter = None;
                            }
                        }
                    }
                    if pk_out.is_some() || pk_mic.is_some() {
                        if let Ok(mut st) = st_hw.write() {
                            if let Some(p) = pk_out { st.media.audio_peak = p; }
                            if let Some(m) = pk_mic { st.telemetry.mic_level = m; }
                        }
                    }
                }

                // Drain queued wake signals: 33ms when audio is live/mixer open, 180ms idle (0% idle CPU)
                let _ = hw_rx.recv_timeout(Duration::from_millis(if audio_active { 33 } else { 180 }));
                while hw_rx.try_recv().is_ok() {}
            }
        })
        .ok();

    thread::Builder::new()
        .name("np-system-monitor".into())
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mut prev_idle = 0u64;
            let mut prev_kernel = 0u64;
            let mut prev_user = 0u64;
            let mut prev_proc_k = 0u64;
            let mut prev_proc_u = 0u64;
            let mut prev_proc_t = Instant::now();
            let (mut prev_rx, mut prev_tx) = total_network_bytes();
            let mut prev_net_t = Instant::now();
            let mut prev_charging: Option<bool> = None;
            let mut prev_audio_names: Option<HashSet<String>> = None;
            let mut prev_nl_warn_app: Option<String> = None;
            let mut prev_win_sig: Vec<(isize, bool, usize)> = Vec::new();
            let mut prev_tray_sig: Vec<String> = Vec::new();
            let mut prev_minute: u16 = 999;
            let mut screen_times: HashMap<String, u64> = HashMap::new();
            let mut play_times: HashMap<String, u64> = HashMap::new();
            let mut tick_count: u64 = 0;
            // Create WASAPI enumerator, cached audio meters & PDH GPU monitor ONCE (zero per-second COM churn!)
            let audio_enum: Option<IMMDeviceEnumerator> = unsafe {
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
            };
            let mut render_meter: Option<IAudioMeterInformation> = None;
            let mut capture_meter: Option<IAudioMeterInformation> = None;
            let gpu_mon = PdhGpuMonitor::new();
            let mut last_gpu_pct = 0.0f32;
            let refresh_hz = display_refresh_hz();
            let mut prev_dwm_frames = read_dwm_frames_displayed();
            let mut prev_dwm_t = Instant::now();
            let mut toast_watcher = ToastMirrorWatcher::new();
            // Seed initial display brightness once at startup
            if let Some(b0) = get_display_brightness() {
                if let Ok(mut st) = state.write() {
                    st.telemetry.brightness = b0;
                }
            }

            loop {
                tick_count += 1;
                // Snapshot lightweight flags once per second so idle paths skip heavy OS polling!
                let (want_tb, want_alttab, media_playing, mic_in_use, expanded_now, game_strip_on, has_dw, mirror_notif) = state
                    .read()
                    .map(|s| {
                        (
                            s.settings.custom_taskbar,
                            s.settings.alt_tab_animation || s.alt_tab_active,
                            s.media.is_playing,
                            s.privacy.mic_app.is_some() || s.active_tab == crate::core::config::CardPanel::Call,
                            s.expanded,
                            s.settings.game_strip_everywhere || s.foreground_is_game,
                            !s.settings.desktop_widgets.is_empty(),
                            s.settings.mirror_notifications,
                        )
                    })
                    .unwrap_or((true, true, false, false, false, false, false, false));
                // 1. CPU %
                let mut idle = FILETIME::default();
                let mut kernel = FILETIME::default();
                let mut user = FILETIME::default();
                let mut cpu_pct = 8.0f32;
                unsafe {
                    if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
                        let i = ft_to_u64(idle);
                        let k = ft_to_u64(kernel);
                        let u = ft_to_u64(user);
                        if prev_kernel > 0 {
                            let di = i.saturating_sub(prev_idle);
                            let dt = k.saturating_sub(prev_kernel) + u.saturating_sub(prev_user);
                            if dt > 0 {
                                cpu_pct = ((1.0 - (di as f64 / dt as f64)) * 100.0).clamp(0.0, 100.0) as f32;
                            }
                        }
                        prev_idle = i;
                        prev_kernel = k;
                        prev_user = u;
                    }
                }

                // 2. RAM
                let mut mem = MEMORYSTATUSEX {
                    dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                    ..Default::default()
                };
                let (mut ram_pct, mut ram_used_gb, mut ram_total_gb) = (40.0, 12.0, 32.0);
                unsafe {
                    if GlobalMemoryStatusEx(&mut mem).is_ok() {
                        ram_pct = mem.dwMemoryLoad as f32;
                        ram_total_gb = (mem.ullTotalPhys as f64 / 1073741824.0) as f32;
                        ram_used_gb = ((mem.ullTotalPhys - mem.ullAvailPhys) as f64 / 1073741824.0) as f32;
                    }
                }

                // 3. Own process memory footprint + REAL CPU % (exact readout in Settings -> About -> Footprint!)
                let mut proc_mem_mb = 12.0f32;
                let mut proc_cpu_pct = 0.0f32;
                unsafe {
                    let hproc = GetCurrentProcess();
                    let mut pmc = PROCESS_MEMORY_COUNTERS::default();
                    if GetProcessMemoryInfo(
                        hproc,
                        &mut pmc,
                        std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                    )
                    .is_ok()
                    {
                        proc_mem_mb = (pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)) as f32;
                    }
                    let (mut c_t, mut e_t, mut k_t, mut u_t) = (
                        FILETIME::default(),
                        FILETIME::default(),
                        FILETIME::default(),
                        FILETIME::default(),
                    );
                    if windows::Win32::System::Threading::GetProcessTimes(
                        hproc, &mut c_t, &mut e_t, &mut k_t, &mut u_t,
                    )
                    .is_ok()
                    {
                        let pk = ft_to_u64(k_t);
                        let pu = ft_to_u64(u_t);
                        let elapsed_100ns = (prev_proc_t.elapsed().as_secs_f64() * 10_000_000.0).max(1.0);
                        if prev_proc_k + prev_proc_u > 0 {
                            let dproc = pk.saturating_sub(prev_proc_k) + pu.saturating_sub(prev_proc_u);
                            let cores = std::thread::available_parallelism().map(|n| n.get() as f64).unwrap_or(8.0);
                            proc_cpu_pct = ((dproc as f64 / (elapsed_100ns * cores)) * 100.0).clamp(0.0, 100.0) as f32;
                        }
                        prev_proc_k = pk;
                        prev_proc_u = pu;
                        prev_proc_t = Instant::now();
                    }
                }

                // 4. Battery
                let mut pwr = SYSTEM_POWER_STATUS::default();
                let (mut bat_pct, mut charging, mut bat_mins) = (100u8, true, None);
                unsafe {
                    if GetSystemPowerStatus(&mut pwr).is_ok() {
                        if pwr.BatteryLifePercent <= 100 {
                            bat_pct = pwr.BatteryLifePercent;
                        }
                        charging = pwr.ACLineStatus == 1;
                        if pwr.BatteryLifeTime != u32::MAX && pwr.BatteryLifeTime > 60 {
                            bat_mins = Some(pwr.BatteryLifeTime / 60);
                        }
                    }
                }

                // 5. Network Down / Up speed (sample every 2s when idle, 1s when viewing widgets!)
                let (down_bps, up_bps) = if expanded_now || has_dw || tick_count % 2 == 1 {
                    let (rx, tx) = total_network_bytes();
                    let dt_net = prev_net_t.elapsed().as_secs_f64().max(0.2);
                    let d = rx.saturating_sub(prev_rx) as f64 / dt_net;
                    let u = tx.saturating_sub(prev_tx) as f64 / dt_net;
                    prev_rx = rx;
                    prev_tx = tx;
                    prev_net_t = Instant::now();
                    (Some(d), Some(u))
                } else {
                    (None, None)
                };

                // 6. Cached WASAPI Audio/Mic Peak Meters ONLY (volume/mute/brightness already handled by np-fast-hw!)
                let (mut audio_peak, mut mic_peak) = (0.0f32, 0.0f32);
                if media_playing || mic_in_use {
                    unsafe {
                        if let Some(enm) = audio_enum.as_ref() {
                            if media_playing {
                                if render_meter.is_none() || tick_count % 20 == 0 {
                                    render_meter = enm
                                        .GetDefaultAudioEndpoint(eRender, eConsole)
                                        .ok()
                                        .and_then(|d| d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok());
                                }
                                if let Some(m) = render_meter.as_ref() {
                                    match m.GetPeakValue() {
                                        Ok(pk) => audio_peak = pk.clamp(0.0, 1.0),
                                        Err(_) => render_meter = None,
                                    }
                                }
                            }
                            if mic_in_use {
                                if capture_meter.is_none() || tick_count % 20 == 0 {
                                    capture_meter = enm
                                        .GetDefaultAudioEndpoint(eCapture, eConsole)
                                        .ok()
                                        .and_then(|d| d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok());
                                }
                                if let Some(m) = capture_meter.as_ref() {
                                    match m.GetPeakValue() {
                                        Ok(pk) => mic_peak = pk.clamp(0.0, 1.0),
                                        Err(_) => capture_meter = None,
                                    }
                                }
                            }
                        }
                    }
                }

                // 7. Foreground Window, Maximized, Fullscreen, Game & Colour-Work Night Light check
                let mut fg_proc = String::new();
                let mut fg_max = false;
                let mut fg_full = false;
                let mut fg_game = false;
                unsafe {
                    let fg = GetForegroundWindow();
                    if !fg.is_invalid() {
                        fg_proc = process_name_for_hwnd(fg);
                        fg_max = IsZoomed(fg).as_bool();
                        let mut wr = RECT::default();
                        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
                        let mut mi = MONITORINFO {
                            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if GetWindowRect(fg, &mut wr).is_ok() && GetMonitorInfoW(mon, &mut mi).as_bool() {
                            let mr = mi.rcMonitor;
                            fg_full = wr.left <= mr.left
                                && wr.top <= mr.top
                                && wr.right >= mr.right
                                && wr.bottom >= mr.bottom
                                && !fg_proc.eq_ignore_ascii_case("explorer.exe");
                        }
                        let low = fg_proc.to_lowercase();
                        fg_game = fg_full && KNOWN_GAME_HINTS.iter().any(|h| low.contains(h));
                    }
                }

                if !fg_proc.is_empty() && !fg_proc.eq_ignore_ascii_case("windock.exe") {
                    let label = fg_proc.trim_end_matches(".exe").to_string();
                    *screen_times.entry(label.clone()).or_insert(0) += 1;
                    if fg_game {
                        *play_times.entry(label).or_insert(0) += 1;
                    }
                }

                let night_light = if tick_count % 5 == 1 { Some(is_night_light_enabled()) } else { None };
                let privacy = if tick_count % 3 == 1 { Some(read_privacy_sensors()) } else { None };
                let open_wins = if (want_tb || want_alttab) && (tick_count == 1 || tick_count % 2 == 0) {
                    Some(enumerate_open_windows())
                } else {
                    None
                };
                let tray_apps = if want_tb && (tick_count == 1 || tick_count % 5 == 0) {
                    let ref_wins = open_wins.as_deref().unwrap_or(&[]);
                    Some(enumerate_tray_apps(ref_wins))
                } else {
                    None
                };

                // REAL GPU Engine % via Windows PDH counters: 1s when stats visible, else every 5s (huge CPU win!)
                if expanded_now || game_strip_on || has_dw || tick_count % 5 == 1 {
                    if let Some(gm) = gpu_mon.as_ref() {
                        if let Some(g) = gm.sample_percent() {
                            last_gpu_pct = g;
                        }
                    }
                }

                // REAL DWM live FPS (clamped cleanly up to monitor refresh rate)
                let cur_fps = if let Some(cur_f) = read_dwm_frames_displayed() {
                    let dt = prev_dwm_t.elapsed().as_secs_f64().max(0.2);
                    let fps_val = if let Some(pf) = prev_dwm_frames {
                        let df = cur_f.saturating_sub(pf);
                        let calc = (df as f64 / dt).round() as u32;
                        if calc > 0 { calc.min(refresh_hz) } else { refresh_hz }
                    } else {
                        refresh_hz
                    };
                    prev_dwm_frames = Some(cur_f);
                    prev_dwm_t = Instant::now();
                    fps_val
                } else {
                    refresh_hz
                };

                // REAL active audio endpoints & per-app mixer sessions
                let audio_tab_open = state
                    .read()
                    .map(|s| s.expanded && s.active_tab == crate::core::config::CardPanel::Call)
                    .unwrap_or(false);
                let audio_outs = if tick_count % 4 == 1 || audio_tab_open {
                    audio_enum.as_ref().map(list_audio_outputs)
                } else {
                    None
                };
                let audio_ins = if tick_count % 4 == 1 || audio_tab_open {
                    audio_enum.as_ref().map(list_audio_inputs)
                } else {
                    None
                };
                let audio_sessions = if audio_tab_open || tick_count % 3 == 1 {
                    audio_enum.as_ref().map(enumerate_audio_sessions)
                } else {
                    None
                };

                // REAL Windows Toast notification mirroring (`wpndatabase.db-wal` delta scan every 2s)
                let resolved_toasts: Vec<_> = if mirror_notif && tick_count % 2 == 1 {
                    toast_watcher
                        .poll_new_toasts()
                        .into_iter()
                        .map(|(app_name, title, body, icon_hint)| {
                            let icon = crate::integrations::app_icons::resolve_app_icon(&app_name, icon_hint.as_deref());
                            (app_name, title, body, icon)
                        })
                        .collect()
                } else {
                    Vec::new()
                };

                let mut should_wake_ui = false;
                let cur_min = crate::core::time::LocalTime::now().minute;
                let minute_changed = cur_min != prev_minute;
                prev_minute = cur_min;

                // Commit to shared state & fire live HUD events on hardware state changes!
                if let Ok(mut st) = state.write() {
                    st.telemetry.cpu_percent = cpu_pct;
                    st.telemetry.gpu_percent = last_gpu_pct;
                    st.telemetry.fps = cur_fps;
                    st.telemetry.ram_percent = ram_pct;
                    st.telemetry.cpu_hist.rotate_left(1);
                    st.telemetry.cpu_hist[23] = cpu_pct;
                    st.telemetry.gpu_hist.rotate_left(1);
                    st.telemetry.gpu_hist[23] = last_gpu_pct;
                    st.telemetry.ram_hist.rotate_left(1);
                    st.telemetry.ram_hist[23] = ram_pct;
                    st.telemetry.ram_used_gb = ram_used_gb;
                    st.telemetry.ram_total_gb = ram_total_gb;
                    let bat_changed = st.telemetry.battery_percent != bat_pct || st.telemetry.battery_charging != charging;
                    st.telemetry.battery_percent = bat_pct;
                    st.telemetry.battery_charging = charging;
                    st.telemetry.battery_minutes_left = bat_mins;
                    if let (Some(d), Some(u)) = (down_bps, up_bps) {
                        st.telemetry.net_down_mbps = (d * 8.0 / 1_000_000.0) as f32;
                        st.telemetry.net_up_mbps = (u * 8.0 / 1_000_000.0) as f32;
                    }
                    st.telemetry.mic_level = mic_peak;
                    st.telemetry.process_mem_mb = proc_mem_mb;
                    st.telemetry.process_cpu_pct = proc_cpu_pct;

                    if let Some(ins) = audio_ins {
                        st.telemetry.audio_inputs = ins;
                    }
                    if let Some(sessions) = audio_sessions {
                        st.telemetry.audio_sessions = sessions;
                        let max_off = st.telemetry.audio_sessions.len().saturating_sub(3);
                        if st.audio_sessions_scroll > max_off {
                            st.audio_sessions_scroll = max_off;
                        }
                        if audio_tab_open {
                            st.mark_dirty(crate::core::state::DIRTY_ISLAND);
                            should_wake_ui = true;
                        }
                    }
                    if let Some(outs) = audio_outs {
                        let cur_names: HashSet<String> = outs.iter().map(|(_, n, _)| n.clone()).collect();
                        if let Some(prev) = &prev_audio_names {
                            if st.settings.show_bluetooth_hud {
                                for added in cur_names.difference(prev) {
                                    st.push_hud(HudKind::DeviceConnected, added.clone(), "Connected", None, Some(crate::core::theme::COLOR_GREEN), 2800);
                                }
                                for removed in prev.difference(&cur_names) {
                                    st.push_hud(HudKind::DeviceDisconnected, removed.clone(), "Disconnected", None, None, 2400);
                                }
                            }
                        }
                        prev_audio_names = Some(cur_names);
                        st.telemetry.audio_outputs = outs;
                    }

                    for (app_name, title, body, icon) in resolved_toasts {
                        let ms = (st.settings.notification_seconds.max(2) as u64) * 1000;
                        let accent = st.windows_accent;
                        st.push_app_notification(app_name, title, body, icon, accent, None, ms);
                    }
                    st.media.audio_peak = audio_peak;
                    if audio_peak > 0.01 {
                        // Drive spectrum bars organically from live WASAPI audio peak
                        let t = tick_count as f32 * 0.7;
                        for (i, slot) in st.media.spectrum.iter_mut().enumerate() {
                            let target = (audio_peak * (0.6 + 0.6 * (t + i as f32 * 0.45).sin().abs())).clamp(0.05, 1.0);
                            *slot = *slot * 0.45 + target * 0.55;
                        }
                    }

                    st.foreground_process = fg_proc.clone();
                    let fg_changed = st.foreground_maximized != fg_max || st.foreground_fullscreen != fg_full || st.foreground_is_game != fg_game;
                    st.foreground_maximized = fg_max;
                    st.foreground_fullscreen = fg_full;
                    st.foreground_is_game = fg_game;
                    if fg_changed || st.settings.game_strip_everywhere || fg_game || st.expanded {
                        st.mark_dirty(DIRTY_ISLAND);
                        should_wake_ui = true;
                    }
                    if has_dw && (minute_changed || tick_count % 2 == 0) {
                        st.mark_dirty(DIRTY_WIDGETS);
                    }
                    if minute_changed || bat_changed {
                        st.mark_dirty(DIRTY_ISLAND | DIRTY_TASKBAR | DIRTY_WIDGETS);
                        should_wake_ui = true;
                    }

                    if let Some(nl) = night_light {
                        st.telemetry.night_light_on = nl;
                    }
                    let low_fg = fg_proc.to_lowercase();
                    if st.settings.color_work_warning && st.telemetry.night_light_on && COLOR_WORK_APPS.iter().any(|a| low_fg == *a) {
                        let app_clean = fg_proc.trim_end_matches(".exe").to_string();
                        if prev_nl_warn_app.as_deref() != Some(app_clean.as_str()) {
                            prev_nl_warn_app = Some(app_clean.clone());
                            st.push_hud(
                                HudKind::Color,
                                "Night light is on",
                                format!("{} colours may look warmer", app_clean),
                                None,
                                Some(crate::core::theme::COLOR_AMBER),
                                3600,
                            );
                        }
                        st.night_light_color_app = Some(app_clean);
                    } else {
                        prev_nl_warn_app = None;
                        st.night_light_color_app = None;
                    }

                    if let Some(mut pr) = privacy {
                        // Filter any apps the user chose to ignore for privacy sensors
                        let ignored = &st.settings.privacy_ignored_apps;
                        let is_ign = |opt: &Option<String>| {
                            opt.as_ref().map(|a| {
                                let lo = a.to_ascii_lowercase();
                                ignored.iter().any(|ig| lo.contains(&ig.to_ascii_lowercase()))
                            }).unwrap_or(false)
                        };
                        if is_ign(&pr.mic_app) { pr.mic_app = None; }
                        if is_ign(&pr.cam_app) { pr.cam_app = None; }
                        if is_ign(&pr.screen_app) { pr.screen_app = None; }
                        if pr.mic_app.is_some() {
                            st.call_active_secs = st.call_active_secs.saturating_add(3);
                        } else {
                            st.call_active_secs = 0;
                        }
                        st.privacy = pr;
                    }
                    // Periodically prune expired unpinned clipboard entries according to `clipboard_keep_hours`
                    if tick_count % 60 == 0 && !st.clipboard.is_empty() {
                        let now = now_epoch();
                        let ttl = (st.settings.clipboard_keep_hours.max(1) as i64) * 3600;
                        let before = st.clipboard.len();
                        st.clipboard.retain(|c| c.pinned || now.saturating_sub(c.timestamp_secs) <= ttl);
                        if st.clipboard.len() != before {
                            save_clipboard_history(&st);
                            st.mark_dirty(DIRTY_ISLAND);
                        }
                    }
                    if let Some(wins) = open_wins {
                        let sig: Vec<(isize, bool, usize)> = wins.iter().map(|w| (w.hwnd, w.is_foreground, w.title.len())).collect();
                        if sig != prev_win_sig {
                            prev_win_sig = sig;
                            st.mark_dirty(DIRTY_TASKBAR);
                            should_wake_ui = true;
                        }
                        st.open_windows = wins;
                    }
                    if let Some(tapps) = tray_apps {
                        let sig: Vec<String> = tapps.iter().map(|t| t.id.clone()).collect();
                        if sig != prev_tray_sig {
                            prev_tray_sig = sig;
                            st.mark_dirty(DIRTY_TASKBAR);
                            should_wake_ui = true;
                        }
                        st.tray_apps = tapps;
                    }

                    // Top screen time & play time
                    let mut st_vec: Vec<(String, u64)> = screen_times.iter().map(|(k, v)| (k.clone(), *v)).collect();
                    st_vec.sort_by(|a, b| b.1.cmp(&a.1));
                    st_vec.truncate(6);
                    st.screen_time_secs = st_vec;

                    let mut pt_vec: Vec<(String, u64)> = play_times.iter().map(|(k, v)| (k.clone(), *v)).collect();
                    pt_vec.sort_by(|a, b| b.1.cmp(&a.1));
                    pt_vec.truncate(5);
                    st.play_time_secs = pt_vec;

                    // Battery Charging / Unplugged HUD trigger!
                    if let Some(pc) = prev_charging {
                        if pc != charging && st.settings.show_battery_hud {
                            let sub = match bat_mins {
                                Some(m) if st.settings.show_battery_estimate && !charging => {
                                    format!("{}h {}m left", m / 60, m % 60)
                                }
                                _ => if charging { "Plugged in".into() } else { "On battery".into() },
                            };
                            st.push_hud(
                                if charging { HudKind::Charging } else { HudKind::Unplugged },
                                if charging { "Charging" } else { "On battery" },
                                sub,
                                Some(bat_pct as f32),
                                Some(crate::core::theme::COLOR_GREEN),
                                2600,
                            );
                        }
                    }
                    prev_charging = Some(charging);

                    // Focus Timer 1s tick
                    if st.timer_running {
                        if st.timer_remaining_secs > 1 {
                            st.timer_remaining_secs -= 1;
                            st.mark_dirty(DIRTY_ISLAND | DIRTY_TASKBAR | DIRTY_WIDGETS);
                            should_wake_ui = true;
                        } else {
                            st.timer_running = false;
                            st.timer_break = !st.timer_break;
                            let mins = if st.timer_break { st.settings.break_minutes } else { st.settings.focus_minutes };
                            st.timer_remaining_secs = mins * 60;
                            let title = if st.timer_break { "Focus done, take a break" } else { "Break over" };
                            st.push_hud(HudKind::TimerDone, title, format!("{} min", mins), None, Some(crate::core::theme::COLOR_AMBER), 4200);
                        }
                    }

                    // Due Reminders check
                    let now_ep = now_epoch();
                    let mut due_titles = Vec::new();
                    for rem in &mut st.settings.reminders {
                        if !rem.fired && rem.due_epoch_secs <= now_ep {
                            rem.fired = true;
                            due_titles.push(rem.title.clone());
                        }
                    }
                    let sound_on = st.settings.reminder_sound != "off";
                    for title in due_titles {
                        if sound_on {
                            play_reminder_chime();
                        }
                        st.push_hud(HudKind::Reminder, title, "Reminder · now", None, None, 60000);
                    }
                    // Repeat chime every 4 seconds while Reminder HUD is active when "Until I answer" is selected!
                    if tick_count % 4 == 0
                        && st.settings.reminder_sound == "repeat"
                        && st.active_hud.as_ref().map(|h| h.kind == HudKind::Reminder).unwrap_or(false)
                    {
                        play_reminder_chime();
                    }
                }
                if should_wake_ui {
                    crate::core::state::notify_ui_wakeup();
                }

                thread::sleep(Duration::from_millis(1000));
            }
        })
        .ok();
}

/// Writes or removes WinDock from HKCU\Software\Microsoft\Windows\CurrentVersion\Run
pub fn set_run_at_startup(enabled: bool) {
    unsafe {
        let sub = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        if windows::Win32::System::Registry::RegOpenKeyExW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            &sub,
            0,
            windows::Win32::System::Registry::KEY_SET_VALUE,
            &mut hkey,
        )
        .is_ok()
        {
            let name = HSTRING::from("WinDock");
            if enabled {
                if let Ok(exe) = std::env::current_exe() {
                    let cmd = format!("\"{}\"", exe.to_string_lossy());
                    let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                    let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                    let _ = windows::Win32::System::Registry::RegSetValueExW(
                        hkey,
                        &name,
                        0,
                        windows::Win32::System::Registry::REG_SZ,
                        Some(bytes),
                    );
                }
            } else {
                let _ = windows::Win32::System::Registry::RegDeleteValueW(hkey, &name);
            }
            let _ = windows::Win32::System::Registry::RegCloseKey(hkey);
        }
    }
}

/// Hides Windows' native top-left volume/brightness OSD flyout when ReplaceVolumeFlyout is on
pub fn hide_windows_volume_flyout() {
    unsafe {
        let cls = HSTRING::from("NativeHWNDHost");
        let empty = HSTRING::from("");
        let mut prev = HWND::default();
        for _ in 0..8 {
            let Ok(h) = windows::Win32::UI::WindowsAndMessaging::FindWindowExW(
                HWND::default(),
                prev,
                &cls,
                &empty,
            ) else {
                break;
            };
            if h.is_invalid() {
                break;
            }
            let child_cls = HSTRING::from("DirectUIHWND");
            if windows::Win32::UI::WindowsAndMessaging::FindWindowExW(
                h,
                HWND::default(),
                &child_cls,
                PCWSTR::null(),
            )
            .is_ok()
            {
                let _ = ShowWindow(h, SW_HIDE);
            }
            prev = h;
        }
    }
}

/// Cycles Windows power plans (Best power efficiency -> Balanced -> Best performance)
pub fn cycle_power_mode(state: &SharedState) {
    let next = {
        let cur = state.read().map(|s| s.telemetry.power_mode.clone()).unwrap_or_default();
        match cur.as_str() {
            "Best power efficiency" => ("Balanced", "381b4222-f694-41f0-9685-ff5bb260df2e"),
            "Balanced" => ("Best performance", "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"),
            _ => ("Best power efficiency", "a1841308-3541-4fab-bc81-f71556f20b4a"),
        }
    };
    let _ = std::process::Command::new("powercfg")
        .args(["/setactive", next.1])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if let Ok(mut st) = state.write() {
        st.telemetry.power_mode = next.0.to_string();
        st.push_hud(
            HudKind::Notification,
            "Windows power mode",
            next.0,
            None,
            None,
            2400,
        );
    }
}

/// Trims idle committed working set so the resident overlay stays ultra-lightweight!
pub fn trim_working_set() {
    unsafe {
        let _ = windows::Win32::System::ProcessStatus::EmptyWorkingSet(GetCurrentProcess());
    }
}

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdc_blt: windows::Win32::Graphics::Gdi::HDC, n_flags: u32) -> i32;
}

/// Captures a crisp downscaled RGBA live thumbnail of any non-minimized top-level window
/// via `PrintWindow(..., PW_RENDERFULLCONTENT)` so Custom 3D Alt+Tab shows real live window previews!
pub fn capture_window_preview_rgba(
    hwnd_raw: isize,
    max_w: u32,
    max_h: u32,
) -> Option<std::sync::Arc<(u32, u32, Vec<u8>)>> {
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
        ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
    if hwnd_raw == 0 {
        return None;
    }
    unsafe {
        let hwnd = HWND(hwnd_raw as _);
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err() {
            return None;
        }
        let sw = (rc.right - rc.left).max(0) as u32;
        let sh = (rc.bottom - rc.top).max(0) as u32;
        if sw < 40 || sh < 40 || sw > 8192 || sh > 8192 {
            return None;
        }

        let hdc_scr = GetDC(None);
        if hdc_scr.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_scr);
        let hbmp = CreateCompatibleBitmap(hdc_scr, sw as i32, sh as i32);
        let old = SelectObject(hdc_mem, hbmp);

        let mut ok = PrintWindow(hwnd, hdc_mem, PW_RENDERFULLCONTENT) != 0;
        if !ok {
            ok = PrintWindow(hwnd, hdc_mem, 0) != 0;
        }

        let mut bgra = vec![0u8; (sw * sh * 4) as usize];
        if ok {
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: sw as i32,
                    biHeight: -(sh as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let lines = GetDIBits(
                hdc_mem,
                hbmp,
                0,
                sh,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            );
            if lines == 0 {
                ok = false;
            }
        }
        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_scr);

        if !ok {
            return None;
        }

        // Reject completely black blank frames (e.g. hardware-protected/cloaked windows)
        let mut non_black = 0usize;
        for px in bgra.chunks_exact(4).step_by((bgra.len() / 512).max(1)) {
            if px[0] > 4 || px[1] > 4 || px[2] > 4 {
                non_black += 1;
            }
        }
        if non_black < 3 {
            return None;
        }

        // Aspect-preserving crisp downscale into max_w x max_h
        let scale = (max_w as f32 / sw as f32).min(max_h as f32 / sh as f32).min(1.0);
        let dw = ((sw as f32 * scale).round() as u32).max(16);
        let dh = ((sh as f32 * scale).round() as u32).max(12);
        let mut rgba = vec![0u8; (dw * dh * 4) as usize];
        for y in 0..dh {
            let sy = ((y as u64 * sh as u64) / dh as u64).min(sh as u64 - 1) as usize;
            let sy2 = (sy + 1).min(sh as usize - 1);
            for x in 0..dw {
                let sx = ((x as u64 * sw as u64) / dw as u64).min(sw as u64 - 1) as usize;
                let sx2 = (sx + 1).min(sw as usize - 1);
                // 2x2 box sample for crisp downscaled text & UI!
                let i00 = (sy * sw as usize + sx) * 4;
                let i10 = (sy * sw as usize + sx2) * 4;
                let i01 = (sy2 * sw as usize + sx) * 4;
                let i11 = (sy2 * sw as usize + sx2) * 4;
                let di = (y as usize * dw as usize + x as usize) * 4;
                let r = (bgra[i00 + 2] as u32 + bgra[i10 + 2] as u32 + bgra[i01 + 2] as u32 + bgra[i11 + 2] as u32) >> 2;
                let g = (bgra[i00 + 1] as u32 + bgra[i10 + 1] as u32 + bgra[i01 + 1] as u32 + bgra[i11 + 1] as u32) >> 2;
                let b = (bgra[i00] as u32 + bgra[i10] as u32 + bgra[i01] as u32 + bgra[i11] as u32) >> 2;
                rgba[di] = r as u8;
                rgba[di + 1] = g as u8;
                rgba[di + 2] = b as u8;
                rgba[di + 3] = 255;
            }
        }
        Some(std::sync::Arc::new((dw, dh, rgba)))
    }
}

/// Captures live Alt+Tab thumbnails asynchronously off the UI thread (zero stutter!)
pub fn capture_alttab_previews_async(state: SharedState, hwnds: Vec<isize>) {
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::Builder::new()
        .name("np-alttab-prev".into())
        .spawn(move || {
            let mut captured = Vec::new();
            for h in hwnds.into_iter().take(9) {
                if let Some(img) = capture_window_preview_rgba(h, 300, 188) {
                    captured.push((h, img));
                }
            }
            if !captured.is_empty() {
                if let Ok(mut st) = state.write() {
                    for (h, img) in captured {
                        st.window_previews.insert(h, img);
                    }
                    // Keep map lean
                    if st.window_previews.len() > 24 {
                        let valid: std::collections::HashSet<isize> =
                            st.open_windows.iter().map(|w| w.hwnd).collect();
                        st.window_previews.retain(|k, _| valid.contains(k));
                    }
                    st.needs_redraw = true;
                }
                crate::core::state::notify_ui_wakeup();
            }
            BUSY.store(false, Ordering::SeqCst);
        })
        .ok();
}
