//! Real Windows application icon extractor (`HICON` -> 32x32 RGBA + WIC image loader)
//! Extracts authentic app logos for Windows notifications, mirrored toasts, and /notice payloads!

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

pub type IconBitmap = Arc<(u32, u32, Vec<u8>)>;

static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<IconBitmap>>>> = OnceLock::new();
static ICON_INFLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static ICON_QUEUE_TX: OnceLock<Sender<(String, Option<String>)>> = OnceLock::new();
static WINAPPS_CACHE: OnceLock<Vec<(String, PathBuf)>> = OnceLock::new();
static FAVICON_CACHE: OnceLock<Mutex<HashMap<String, Option<IconBitmap>>>> = OnceLock::new();
static FAVICON_INFLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static FAVICON_TX: OnceLock<Sender<String>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, Option<IconBitmap>>> {
    ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn inflight() -> &'static Mutex<HashSet<String>> {
    ICON_INFLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

fn icon_worker_tx() -> &'static Sender<(String, Option<String>)> {
    ICON_QUEUE_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(String, Option<String>)>();
        let _ = std::thread::Builder::new()
            .name("np-icon-loader".into())
            .spawn(move || {
                while let Ok((app_name, hint)) = rx.recv() {
                    let _ = resolve_app_icon(&app_name, hint.as_deref());
                    let k = cache_key_for(&app_name, hint.as_deref());
                    if let Ok(mut inf) = inflight().lock() {
                        inf.remove(&k);
                    }
                    crate::core::state::notify_ui_wakeup();
                }
            });
        tx
    })
}

fn cache_key_for(app_name: &str, icon_hint_path: Option<&str>) -> String {
    if let Some(h) = icon_hint_path {
        let cleaned = h.trim().trim_start_matches("file:///").replace('/', "\\");
        if !cleaned.is_empty() {
            return format!("path:{}", cleaned.to_ascii_lowercase());
        }
    }
    normalize_app_key(app_name)
}

/// Non-blocking O(1) cache lookup for UI render paths (Taskbar / Start Menu / Tray).
/// NEVER runs `EnumProcesses`, `SHGetFileInfoW`, or filesystem scans on the UI thread!
/// On a cache miss, queues a single background fetch that wakes the UI when ready.
pub fn get_cached_app_icon(app_name: &str, icon_hint_path: Option<&str>) -> Option<IconBitmap> {
    if let Some(hint) = icon_hint_path {
        let cleaned = hint.trim().trim_start_matches("file:///").replace('/', "\\");
        if !cleaned.is_empty() {
            let pkey = format!("path:{}", cleaned.to_ascii_lowercase());
            if let Ok(g) = cache().lock() {
                if let Some(hit) = g.get(&pkey) {
                    if hit.is_some() {
                        return hit.clone();
                    }
                }
            }
        }
    }
    let norm = normalize_app_key(app_name);
    if norm.is_empty() || norm == "windock" || norm == "script" {
        return None;
    }
    if let Ok(g) = cache().lock() {
        if let Some(hit) = g.get(&norm) {
            return hit.clone();
        }
    }
    let key = cache_key_for(app_name, icon_hint_path);
    let should_queue = inflight().lock().map(|mut s| s.insert(key)).unwrap_or(false);
    if should_queue {
        let _ = icon_worker_tx().send((app_name.to_string(), icon_hint_path.map(|s| s.to_string())));
    }
    None
}

/// Resolves the REAL Windows app icon (`w, h, RGBA`) for an app name, AUMID, exe name, or direct icon path!
pub fn resolve_app_icon(app_name: &str, icon_hint_path: Option<&str>) -> Option<IconBitmap> {
    // 1. Direct icon/image path hint (e.g., toast `<image src="..."/>`, tray exe path, or `/notice` `"icon"` field)
    if let Some(hint) = icon_hint_path {
        let cleaned = hint.trim().trim_start_matches("file:///").replace('/', "\\");
        if !cleaned.is_empty() {
            let key = format!("path:{}", cleaned.to_ascii_lowercase());
            if let Ok(g) = cache().lock() {
                if let Some(hit) = g.get(&key) {
                    return hit.clone();
                }
            }
            if Path::new(&cleaned).exists() {
                let loaded = load_icon_from_path(Path::new(&cleaned)).map(Arc::new);
                if let Ok(mut g) = cache().lock() {
                    if g.len() > 512 { g.clear(); }
                    g.insert(key, loaded.clone());
                }
                if loaded.is_some() {
                    return loaded;
                }
            }
        }
    }

    let norm = normalize_app_key(app_name);
    if norm.is_empty() || norm == "windock" || norm == "script" {
        return None;
    }

    if let Ok(g) = cache().lock() {
        if let Some(hit) = g.get(&norm) {
            return hit.clone();
        }
    }

    // 2. Locate real executable, Start Menu shortcut, or UWP logo for this app on the user's PC
    let prefer_uwp = matches!(
        norm.as_str(),
        "windowsterminal" | "windowscalculator" | "windowsnotepad" | "systemsettings"
    );
    let extracted = if prefer_uwp {
        find_uwp_logo_for_app(&norm)
            .and_then(|p| decode_image_wic_rgba(&p))
            .or_else(|| find_exe_for_app(&norm).and_then(|p| extract_hicon_rgba(&p)))
            .or_else(|| find_start_menu_lnk_for_app(&norm).and_then(|p| extract_hicon_rgba(&p)))
    } else {
        find_exe_for_app(&norm)
            .and_then(|p| extract_hicon_rgba(&p))
            .or_else(|| find_uwp_logo_for_app(&norm).and_then(|p| decode_image_wic_rgba(&p)))
            .or_else(|| find_start_menu_lnk_for_app(&norm).and_then(|p| extract_hicon_rgba(&p)))
    }
    .map(Arc::new);

    if let Ok(mut g) = cache().lock() {
        if g.len() > 512 { g.clear(); }
        g.insert(norm, extracted.clone());
    }
    extracted
}

fn normalize_app_key(raw: &str) -> String {
    let low = raw.trim().to_ascii_lowercase();
    let tail = low.rsplit(['\\', '/', '!']).next().unwrap_or(&low);
    let clean = tail.trim_end_matches(".exe").trim();
    if clean.contains("discord") { return "discord".into(); }
    if clean.contains("spotify") { return "spotify".into(); }
    if clean.contains("chrome") { return "chrome".into(); }
    if clean.contains("msedge") || clean == "edge" || clean.contains("microsoft edge") { return "msedge".into(); }
    if clean.contains("firefox") { return "firefox".into(); }
    if clean.contains("brave") { return "brave".into(); }
    if clean.contains("opera") { return "opera".into(); }
    if clean.contains("vivaldi") { return "vivaldi".into(); }
    if clean.contains("whatsapp") { return "whatsapp".into(); }
    if clean.contains("telegram") { return "telegram".into(); }
    if clean.contains("slack") { return "slack".into(); }
    if clean.contains("teams") { return "ms-teams".into(); }
    if clean.contains("outlook") || clean == "olk" { return "olk".into(); }
    if clean.contains("vscode") || clean == "code" || clean.contains("visual studio code") { return "code".into(); }
    if clean.contains("cursor") { return "cursor".into(); }
    if clean.contains("steam") { return "steam".into(); }
    if clean.contains("explorer") || clean.contains("file explorer") { return "explorer".into(); }
    if clean.contains("windowsterminal") || clean == "wt" || clean.contains("terminal") { return "windowsterminal".into(); }
    if clean == "calc" || clean.contains("calculator") { return "windowscalculator".into(); }
    if clean.starts_with("ms-settings") || clean.contains("systemsettings") || clean == "settings" { return "systemsettings".into(); }
    if clean == "notepad" || clean.contains("windowsnotepad") { return "windowsnotepad".into(); }
    if clean == "taskmgr" || clean.contains("task manager") { return "taskmgr".into(); }
    if clean.contains("antigravity") { return "antigravity".into(); }
    if clean.contains("obs") { return "obs64".into(); }
    if clean.contains("notion") { return "notion".into(); }
    if clean.contains("figma") { return "figma".into(); }
    if clean.contains("security") || clean.contains("defender") || clean.contains("securityhealth") { return "securityhealthsystray".into(); }
    if clean.contains("phone link") || clean.contains("yourphone") || clean.contains("phoneexperience") { return "yourphone".into(); }
    if clean.contains("powertoys") { return "powertoys".into(); }
    if clean.contains("onedrive") { return "onedrive".into(); }
    if clean.contains("zoom") { return "zoom".into(); }
    if clean.contains("xbox") { return "xbox".into(); }
    if clean.contains("store") { return "windowsstore".into(); }
    if clean.contains("armoury") { return "armourycrate".into(); }
    if clean.contains("nvidia") { return "nvcontainer".into(); }
    if clean.contains("snipping") || clean.contains("screensketch") { return "screensketch".into(); }
    if clean.contains("signal") { return "signal".into(); }
    if clean.contains("line") && clean.len() <= 6 { return "line".into(); }
    if clean == "windows" || clean == "system" { return "windows_system".into(); }
    clean.to_string()
}

fn load_icon_from_path(p: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif") {
        decode_image_wic_rgba(p)
    } else {
        extract_hicon_rgba(p)
    }
}

/// Finds the executable path for an app from running processes, Registry App Paths, or common install folders
fn find_exe_for_app(app_key: &str) -> Option<PathBuf> {
    let candidates: Vec<&str> = match app_key {
        "discord" => vec!["discord.exe"],
        "spotify" => vec!["spotify.exe"],
        "chrome" => vec!["chrome.exe"],
        "msedge" => vec!["msedge.exe"],
        "firefox" => vec!["firefox.exe"],
        "brave" => vec!["brave.exe"],
        "telegram" => vec!["telegram.exe"],
        "slack" => vec!["slack.exe"],
        "code" => vec!["code.exe"],
        "steam" => vec!["steam.exe"],
        "explorer" => vec!["explorer.exe"],
        "obs64" => vec!["obs64.exe"],
        "notion" => vec!["notion.exe"],
        "figma" => vec!["figma.exe"],
        "antigravity" => vec!["antigravity.exe"],
        _ => vec![],
    };

    // A. Check currently running processes first (instant and exact!)
    if let Some(p) = find_running_process_exe(app_key, &candidates) {
        return Some(p);
    }

    // B. Check Windows Registry App Paths (HKLM & HKCU)
    let mut exe_names: Vec<String> = candidates.iter().map(|s| (*s).to_string()).collect();
    if exe_names.is_empty() {
        exe_names.push(format!("{}.exe", app_key));
    }
    for exe in &exe_names {
        if let Some(p) = query_app_path_reg(HKEY_CURRENT_USER, exe)
            .or_else(|| query_app_path_reg(HKEY_LOCAL_MACHINE, exe))
        {
            if p.exists() {
                return Some(p);
            }
        }
    }

    // C. Common user install folders (Discord/Slack/Telegram/VSCode/Spotify in LocalAppData / Roaming)
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let roaming = std::env::var("APPDATA").unwrap_or_default();
    let probe_paths: Vec<PathBuf> = match app_key {
        "discord" => vec![
            PathBuf::from(&local).join(r"Discord\app.ico"),
            PathBuf::from(&local).join(r"Discord\Update.exe"),
        ],
        "spotify" => vec![PathBuf::from(&roaming).join(r"Spotify\Spotify.exe")],
        "telegram" => vec![PathBuf::from(&roaming).join(r"Telegram Desktop\Telegram.exe")],
        "code" => vec![PathBuf::from(&local).join(r"Programs\Microsoft VS Code\Code.exe")],
        "cursor" => vec![PathBuf::from(&local).join(r"Programs\cursor\Cursor.exe")],
        "slack" => vec![PathBuf::from(&local).join(r"slack\slack.exe")],
        "notion" => vec![PathBuf::from(&local).join(r"Programs\Notion\Notion.exe")],
        "figma" => vec![PathBuf::from(&local).join(r"Figma\Figma.exe")],
        "zoom" => vec![PathBuf::from(&roaming).join(r"Zoom\bin\Zoom.exe")],
        "onedrive" => vec![
            PathBuf::from(&local).join(r"Microsoft\OneDrive\OneDrive.exe"),
            PathBuf::from(r"C:\Program Files\Microsoft OneDrive\OneDrive.exe"),
        ],
        "securityhealthsystray" => vec![PathBuf::from(r"C:\Windows\System32\SecurityHealthSystray.exe")],
        "explorer" => vec![PathBuf::from(r"C:\Windows\explorer.exe")],
        "windowsnotepad" => vec![PathBuf::from(r"C:\Windows\System32\notepad.exe")],
        "windowscalculator" => vec![PathBuf::from(r"C:\Windows\System32\calc.exe")],
        "systemsettings" => vec![PathBuf::from(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe")],
        "windowsterminal" => vec![PathBuf::from(&local).join(r"Microsoft\WindowsApps\wt.exe")],
        "taskmgr" => vec![PathBuf::from(r"C:\Windows\System32\Taskmgr.exe")],
        "windows_system" => vec![PathBuf::from(r"C:\Windows\System32\SecurityHealthSystray.exe")],
        _ => Vec::new(),
    };
    for p in probe_paths {
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn find_running_process_exe(app_key: &str, candidates: &[&str]) -> Option<PathBuf> {
    unsafe {
        let mut pids = [0u32; 512];
        let mut needed = 0u32;
        if EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut needed).is_err() {
            return None;
        }
        let count = (needed as usize / 4).min(pids.len());
        let mut buf = [0u16; 520];
        for &pid in &pids[..count] {
            if pid == 0 { continue; }
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            if !ok || len == 0 { continue; }
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            let fname = Path::new(&full)
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if candidates.iter().any(|c| fname == *c) || fname.trim_end_matches(".exe") == app_key {
                return Some(PathBuf::from(full));
            }
        }
        None
    }
}

fn query_app_path_reg(root: HKEY, exe_name: &str) -> Option<PathBuf> {
    unsafe {
        let sub = HSTRING::from(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{}", exe_name));
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, &sub, 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut sz = (buf.len() * 2) as u32;
        let ok = RegQueryValueExW(hkey, PCWSTR::null(), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut sz)).is_ok();
        let _ = RegCloseKey(hkey);
        if ok && sz >= 4 {
            let len = (sz as usize / 2).saturating_sub(1);
            let s = String::from_utf16_lossy(&buf[..len]).trim_matches('"').to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        None
    }
}

/// Searches cached Windows AppModel Registry packages & WindowsApps dirs for UWP/Store app logos
fn find_uwp_logo_for_app(app_key: &str) -> Option<PathBuf> {
    if app_key == "systemsettings" {
        for cand in [
            r"C:\Windows\ImmersiveControlPanel\images\logo.scale-200.png",
            r"C:\Windows\ImmersiveControlPanel\images\logo.scale-150.png",
            r"C:\Windows\ImmersiveControlPanel\images\logo.contrast-black_scale-200.png",
            r"C:\Windows\ImmersiveControlPanel\images\logo.contrast-black_scale-100.png",
        ] {
            let p = PathBuf::from(cand);
            if p.exists() {
                return Some(p);
            }
        }
    }
    let entries = WINAPPS_CACHE.get_or_init(|| {
        let mut out: Vec<(String, PathBuf)> = Vec::new();
        let mut seen = HashSet::new();
        unsafe {
            let sub = HSTRING::from(r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages");
            let mut hroot = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, &sub, 0, KEY_READ, &mut hroot).is_ok() {
                let val_name = HSTRING::from("PackageRootFolder");
                let mut idx = 0u32;
                let mut name_buf = [0u16; 260];
                loop {
                    let mut nlen = name_buf.len() as u32;
                    if RegEnumKeyExW(hroot, idx, PWSTR(name_buf.as_mut_ptr()), &mut nlen, None, PWSTR::null(), None, None).is_err() {
                        break;
                    }
                    idx += 1;
                    let pkg_name = String::from_utf16_lossy(&name_buf[..nlen as usize]);
                    let pkg_w = HSTRING::from(pkg_name.as_str());
                    let mut hpkg = HKEY::default();
                    if RegOpenKeyExW(hroot, &pkg_w, 0, KEY_READ, &mut hpkg).is_ok() {
                        let mut pbuf = [0u16; 520];
                        let mut psz = (pbuf.len() * 2) as u32;
                        if RegQueryValueExW(hpkg, &val_name, None, None, Some(pbuf.as_mut_ptr() as *mut u8), Some(&mut psz)).is_ok() && psz >= 4 {
                            let plen = (psz as usize / 2).saturating_sub(1);
                            let root_s = String::from_utf16_lossy(&pbuf[..plen]).trim_end_matches('\0').to_string();
                            let low = pkg_name.to_ascii_lowercase();
                            if !root_s.is_empty() && seen.insert(low.clone()) {
                                out.push((low, PathBuf::from(root_s)));
                            }
                        }
                        let _ = RegCloseKey(hpkg);
                    }
                }
                let _ = RegCloseKey(hroot);
            }
        }
        let winapps = PathBuf::from(r"C:\Program Files\WindowsApps");
        if let Ok(rd) = std::fs::read_dir(&winapps) {
            for e in rd.flatten() {
                let low = e.file_name().to_string_lossy().to_ascii_lowercase();
                if seen.insert(low.clone()) {
                    out.push((low, e.path()));
                }
            }
        }
        out
    });
    for (name, path) in entries {
        if !name.contains(app_key) {
            continue;
        }
        for sub in ["Assets", "Images", "Assets\\Images"] {
            let assets = path.join(sub);
            if let Ok(ae) = std::fs::read_dir(&assets) {
                let mut best: Option<(i32, PathBuf)> = None;
                for f in ae.flatten() {
                    let fn_low = f.file_name().to_string_lossy().to_ascii_lowercase();
                    if !fn_low.ends_with(".png") || fn_low.contains("splash") {
                        continue;
                    }
                    let mut prio = if fn_low.contains("targetsize-48") || fn_low.contains("targetsize-32") {
                        50
                    } else if fn_low.contains("square44x44logo") || fn_low.contains("applist") {
                        40
                    } else if fn_low.contains("storelogo") || fn_low.contains("appicon") {
                        30
                    } else if fn_low.contains("medtile") || fn_low.contains("square150x150logo") || fn_low.contains("logo") {
                        20
                    } else {
                        0
                    };
                    if prio <= 0 {
                        continue;
                    }
                    if fn_low.contains("contrast") {
                        prio -= 15;
                    }
                    if fn_low.contains("scale-200") {
                        prio += 6;
                    } else if fn_low.contains("unplated") {
                        prio += 4;
                    }
                    if best.as_ref().map(|(bp, _)| prio > *bp).unwrap_or(true) {
                        best = Some((prio, f.path()));
                    }
                }
                if let Some((_, p)) = best {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Scans cached Start Menu `.lnk` shortcuts once so ANY installed desktop app gets its authentic Windows logo!
fn find_start_menu_lnk_for_app(app_key: &str) -> Option<PathBuf> {
    if app_key.len() < 3 {
        return None;
    }
    static LNK_CACHE: OnceLock<Vec<(String, PathBuf)>> = OnceLock::new();
    let entries = LNK_CACHE.get_or_init(|| {
        let mut out = Vec::new();
        let mut dirs = vec![PathBuf::from(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs")];
        if let Ok(roaming) = std::env::var("APPDATA") {
            dirs.push(PathBuf::from(roaming).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        fn walk(dir: &Path, depth: u8, out: &mut Vec<(String, PathBuf)>) {
            if depth > 2 || out.len() > 400 {
                return;
            }
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, depth + 1, out);
                    } else if p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false) {
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                            let norm = stem.to_ascii_lowercase().replace([' ', '-', '_'], "");
                            out.push((norm, p));
                        }
                    }
                }
            }
        }
        for d in dirs {
            walk(&d, 0, &mut out);
        }
        out
    });
    let needle = app_key.replace([' ', '-', '_'], "");
    entries
        .iter()
        .find(|(name, _)| name == &needle || name.contains(&needle))
        .map(|(_, p)| p.clone())
}

/// Extracts real Windows HICON from an `.exe` / `.ico` via `SHGetFileInfoW` -> 32x32 straight RGBA
fn extract_hicon_rgba(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let wide = HSTRING::from(path.as_os_str());
        let mut sfi = SHFILEINFOW::default();
        let ok = SHGetFileInfoW(
            &wide,
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if ok == 0 || sfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = sfi.hIcon;
        let mut ii = ICONINFO::default();
        let got = GetIconInfo(hicon, &mut ii).is_ok();
        let _ = DestroyIcon(hicon);
        if !got {
            return None;
        }

        let res = read_hicon_bitmaps(&ii);
        if !ii.hbmColor.is_invalid() { let _ = DeleteObject(ii.hbmColor); }
        if !ii.hbmMask.is_invalid() { let _ = DeleteObject(ii.hbmMask); }
        res
    }
}

unsafe fn read_hicon_bitmaps(ii: &ICONINFO) -> Option<(u32, u32, Vec<u8>)> {
    if ii.hbmColor.is_invalid() {
        return None;
    }
    let hdc = CreateCompatibleDC(None);
    if hdc.is_invalid() {
        return None;
    }

    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    if GetDIBits(hdc, ii.hbmColor, 0, 0, None, &mut bi, DIB_RGB_COLORS) == 0 {
        let _ = DeleteDC(hdc);
        return None;
    }
    let w = bi.bmiHeader.biWidth.unsigned_abs().clamp(1, 256);
    let h = bi.bmiHeader.biHeight.unsigned_abs().clamp(1, 256);
    bi.bmiHeader.biWidth = w as i32;
    bi.bmiHeader.biHeight = -(h as i32); // top-down
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB.0;
    bi.bmiHeader.biSizeImage = w * h * 4;

    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let lines = GetDIBits(hdc, ii.hbmColor, 0, h, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);

    // Check whether the color bitmap has a real alpha channel; if all-zero, apply hbmMask!
    let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
    if !has_alpha && !ii.hbmMask.is_invalid() {
        let mut mask = vec![0u8; (w * h * 4) as usize];
        let mut mbi = bi;
        let _ = GetDIBits(hdc, ii.hbmMask, 0, h, Some(mask.as_mut_ptr() as _), &mut mbi, DIB_RGB_COLORS);
        for i in 0..(w * h) as usize {
            bgra[i * 4 + 3] = if mask[i * 4] == 0 { 255 } else { 0 };
        }
    }
    let _ = DeleteDC(hdc);

    if lines == 0 {
        return None;
    }
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2); // BGRA -> RGBA
    }
    Some((w, h, bgra))
}

fn decode_image_wic_rgba(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() == 0 || meta.len() > 8 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    decode_image_bytes_wic_rgba(&bytes)
}

fn decode_image_bytes_wic_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 1024 || h > 1024 {
            return None;
        }
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut rgba).ok()?;
        Some((w, h, rgba))
    }
}

fn extract_favicon_host(url: &str) -> String {
    let trimmed = url.trim();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let host_port = without_scheme.split('/').next().unwrap_or("").split('?').next().unwrap_or("");
    let host = host_port.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
    host
}

fn favicon_worker_tx() -> &'static Sender<String> {
    FAVICON_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<String>();
        let _ = std::thread::Builder::new()
            .name("wd-favicon-loader".into())
            .spawn(move || {
                while let Ok(host) = rx.recv() {
                    let fav_dir = crate::core::config::Settings::data_dir().join("favicons");
                    let _ = std::fs::create_dir_all(&fav_dir);
                    let safe_name: String = host
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
                        .collect();
                    let cache_file = fav_dir.join(format!("{}.img", safe_name));

                    let mut decoded = std::fs::read(&cache_file)
                        .ok()
                        .and_then(|b| decode_image_bytes_wic_rgba(&b));

                    if decoded.is_none() {
                        let path = format!("/s2/favicons?domain={}&sz=64", host);
                        let raw_bytes = crate::integrations::network_feeds::http_get_bytes("www.google.com", 443, &path, true)
                            .or_else(|| crate::integrations::network_feeds::http_get_bytes(&host, 443, "/favicon.ico", true));
                        if let Some(bytes) = raw_bytes {
                            if let Some(img) = decode_image_bytes_wic_rgba(&bytes) {
                                let _ = std::fs::write(&cache_file, &bytes);
                                decoded = Some(img);
                            }
                        }
                    }

                    if let Ok(mut g) = FAVICON_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
                        if g.len() > 256 {
                            g.clear();
                        }
                        g.insert(host.clone(), decoded.map(Arc::new));
                    }
                    if let Ok(mut inf) = FAVICON_INFLIGHT.get_or_init(|| Mutex::new(HashSet::new())).lock() {
                        inf.remove(&host);
                    }
                    crate::core::state::notify_ui_wakeup();
                }
            });
        tx
    })
}

/// Non-blocking O(1) website favicon lookup with async WinHTTP download + disk caching.
pub fn get_cached_favicon(url: &str) -> Option<IconBitmap> {
    let host = extract_favicon_host(url);
    if host.is_empty() || !host.contains('.') {
        return None;
    }
    if let Ok(g) = FAVICON_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        if let Some(hit) = g.get(&host) {
            return hit.clone();
        }
    }
    let should_queue = FAVICON_INFLIGHT
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map(|mut s| s.insert(host.clone()))
        .unwrap_or(false);
    if should_queue {
        let _ = favicon_worker_tx().send(host);
    }
    None
}
