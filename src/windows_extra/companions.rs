use crate::core::config::{AltTabStyle, DayClockStyle, IslandShape, WidgetKind};
use crate::core::state::AppState;
use crate::core::theme::{resolve_palette, COLOR_GREEN, Rgba};
use crate::render::canvas::{
    build_notch_geometry, draw_line, draw_rounded_bitmap, draw_text_center, draw_text_left,
    fill_circle, fill_rrect, stroke_rrect, Rect,
};
use crate::render::dcomp::{GpuCore, WindowSurface};
use crate::render::icons::{draw_icon, draw_windock_logo_badge, Icon};
use crate::core::time::LocalTime;
use crate::ui::island::{draw_widget_card_content, FrameHits, UiAction};
use windows::core::{PCWSTR, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyMenu, GetCursorPos,
    LoadImageW, SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, IMAGE_ICON,
    LR_DEFAULTCOLOR, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, WM_APP,
};

pub const WM_TRAY_ICON: u32 = WM_APP + 10;

pub const CMD_TOGGLE_ISLAND: usize = 1001;
pub const CMD_OPEN_SETTINGS: usize = 1002;
pub const CMD_TOUR: usize = 1003;
pub const CMD_TOGGLE_SHAPE: usize = 1004;
pub const CMD_TOGGLE_GAMESTRIP: usize = 1005;
pub const CMD_TOGGLE_TASKBAR: usize = 1006;
pub const CMD_TOGGLE_ALTTAB: usize = 1007;
pub const CMD_TOGGLE_DAYCLOCK: usize = 1008;
pub const CMD_TOGGLE_CHAT: usize = 1009;
pub const CMD_SCREENSHOT: usize = 1010;
pub const CMD_PICK_COLOR: usize = 1011;
pub const CMD_TOGGLE_DICTATION: usize = 1012;
pub const CMD_QUIT: usize = 1099;
pub const CMD_SURFACE_BASE: usize = 1100; // 1100..1111

// WinDock Start Menu & Desktop Widget Context Menu command IDs
pub const CMD_START_SLOT_BASE: usize = 2000; // 2000..2005
pub const CMD_START_LOCK: usize = 2010;
pub const CMD_START_SLEEP: usize = 2011;
pub const CMD_START_RESTART: usize = 2012;
pub const CMD_START_SHUTDOWN: usize = 2013;
pub const CMD_DW_CYCLE_STYLE: usize = 2101;
pub const CMD_DW_SCALE_80: usize = 2102;
pub const CMD_DW_SCALE_100: usize = 2103;
pub const CMD_DW_SCALE_120: usize = 2104;
pub const CMD_DW_TOGGLE_LOCK: usize = 2105;
pub const CMD_DW_REMOVE: usize = 2106;
pub const CMD_TB_FOCUS: usize = 2201;
pub const CMD_TB_NEW: usize = 2202;
pub const CMD_TB_PIN: usize = 2203;
pub const CMD_TB_CLOSE: usize = 2204;

#[derive(Debug, Clone)]
pub enum TaskbarHit {
    Start,
    AppWindow {
        hwnd: isize,
        all_hwnds: Vec<isize>,
        proc_name: String,
        exe_path: String,
        title: String,
    },
    PinnedApp { target: String, label: String },
    MediaToggle,
    TimerToggle,
    TrayChevron,
    TrayWinDock,
    TrayApp { hwnd: isize, proc_name: String, exe_path: String, label: String },
    QuickSettings,
    Volume,
    Clock,
    Notifications,
    ShowDesktop,
}

/// Loads WinDock's multi-resolution Win32 HICON from the embedded executable icon resource `#1`,
/// falling back cleanly to decoding the embedded `windock-32.png` asset.
pub fn load_app_hicon(px_size: i32) -> HICON {
    unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            if let Ok(h) = LoadImageW(
                hinst,
                PCWSTR(1usize as *const u16),
                IMAGE_ICON,
                px_size,
                px_size,
                LR_DEFAULTCOLOR,
            ) {
                if !h.is_invalid() {
                    return HICON(h.0);
                }
            }
        }
    }
    create_embedded_png_hicon()
}

/// Decodes embedded `assets/logo/windock-32.png` into a 32x32 native Win32 HICON.
fn create_embedded_png_hicon() -> HICON {
    const PNG_32: &[u8] = include_bytes!("../../assets/logo/windock-32.png");
    let dec = png::Decoder::new(std::io::Cursor::new(PNG_32));
    if let Ok(mut reader) = dec.read_info() {
        let mut buf = vec![0u8; reader.output_buffer_size()];
        if let Ok(info) = reader.next_frame(&mut buf) {
            let w = info.width as usize;
            let h = info.height as usize;
            let mut bgra = vec![0u8; w * h * 4];
            for i in 0..(w * h) {
                let s = i * 4;
                if s + 3 < buf.len() {
                    bgra[s] = buf[s + 2];
                    bgra[s + 1] = buf[s + 1];
                    bgra[s + 2] = buf[s];
                    bgra[s + 3] = buf[s + 3];
                }
            }
            unsafe {
                let hcolor = CreateBitmap(w as i32, h as i32, 1, 32, Some(bgra.as_ptr() as _));
                let mask = vec![0u8; (w * h) / 8];
                let hmask = CreateBitmap(w as i32, h as i32, 1, 1, Some(mask.as_ptr() as _));
                let icon_info = ICONINFO {
                    fIcon: true.into(),
                    xHotspot: 0,
                    yHotspot: 0,
                    hbmMask: hmask,
                    hbmColor: hcolor,
                };
                let icon = CreateIconIndirect(&icon_info).unwrap_or_default();
                let _ = DeleteObject(hcolor);
                let _ = DeleteObject(hmask);
                return icon;
            }
        }
    }
    HICON::default()
}

/// Creates a crisp native Win32 HICON for the Windows system tray.
pub fn create_tray_hicon() -> HICON {
    load_app_hicon(32)
}

pub fn add_tray_icon(hwnd: HWND, icon: HICON) {
    unsafe {
        let mut tip = [0u16; 128];
        for (i, ch) in "WinDock (Rust Native)".encode_utf16().enumerate().take(127) {
            tip[i] = ch;
        }
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon,
            szTip: tip,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

pub fn remove_tray_icon(hwnd: HWND) {
    unsafe {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

#[allow(dead_code)]
pub fn show_tray_context_menu(hwnd: HWND, st: &AppState) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let Ok(looks) = CreatePopupMenu() else { return };

        for (i, &look) in crate::core::config::SurfaceLook::ALL.iter().enumerate() {
            let flags = MF_STRING | if st.settings.surface == look { MF_CHECKED } else { windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS(0) };
            let txt = HSTRING::from(look.label());
            let _ = AppendMenuW(looks, flags, CMD_SURFACE_BASE + i, &txt);
        }

        let add = |m, flags, id, s: &str| {
            let txt = HSTRING::from(s);
            let _ = AppendMenuW(m, flags, id, &txt);
        };
        let chk = |b: bool| if b { MF_STRING | MF_CHECKED } else { MF_STRING };

        add(menu, MF_STRING, CMD_TOGGLE_ISLAND, "Open / Close Island   (Ctrl+Alt+Space)");
        let looks_title = HSTRING::from("Look / Surface");
        let _ = AppendMenuW(menu, MF_POPUP, looks.0 as usize, &looks_title);
        add(menu, MF_STRING, CMD_TOGGLE_SHAPE, if st.settings.shape == IslandShape::Notch { "Switch to Island (floating pill)" } else { "Switch to Notch (attached)" });
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(menu, chk(st.settings.game_strip_everywhere), CMD_TOGGLE_GAMESTRIP, "Game Strip Overlay   (Ctrl+Alt+G)");
        add(menu, chk(st.settings.custom_taskbar), CMD_TOGGLE_TASKBAR, "WinDock Taskbar / Dock");
        add(menu, chk(st.settings.alt_tab_animation), CMD_TOGGLE_ALTTAB, "3D Alt+Tab Switcher");
        add(menu, chk(st.settings.voice_dictation_pill), CMD_TOGGLE_DICTATION, "Floating Voice Dictation Mic   (Ctrl+Alt+V)");
        add(menu, chk(!st.settings.desktop_widgets.is_empty()), CMD_TOGGLE_DAYCLOCK, "Desktop Day Clock Widget");
        add(menu, chk(st.settings.chat_overlay), CMD_TOGGLE_CHAT, "Stream Chat Drawer");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(menu, MF_STRING, CMD_SCREENSHOT, "Take Screenshot to Shelf   (Ctrl+Alt+S)");
        add(menu, MF_STRING, CMD_PICK_COLOR, "Colour Picker   (Ctrl+Alt+C)");
        add(menu, MF_STRING, CMD_TOUR, "Take the tour");
        add(menu, MF_STRING, CMD_OPEN_SETTINGS, "Settings…");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(menu, MF_STRING, CMD_QUIT, "Quit WinDock");

        let mut pt = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = DestroyMenu(looks);
        let _ = DestroyMenu(menu);
    }
}

/* ==================== 1. FULL WINDOWS TASKBAR REPLACEMENT ==================== */
pub const TASKBAR_W: u32 = 1480;
pub const TASKBAR_H: u32 = 86;

fn matches_pinned_target(pin: &str, proc_name: &str, exe_path: &str) -> bool {
    let p = pin.trim().trim_end_matches(".exe").to_ascii_lowercase();
    let pr = proc_name.trim_end_matches(".exe").trim_end_matches(".EXE").to_ascii_lowercase();
    let ep = exe_path.to_ascii_lowercase();
    if p.is_empty() {
        return false;
    }
    if p == "wt" && (pr == "windowsterminal" || pr == "wt") {
        return true;
    }
    pr == p || ep.ends_with(&format!("\\{}.exe", p)) || ep == pin.to_ascii_lowercase()
}

fn pin_display_name(pin: &str) -> String {
    let base = std::path::Path::new(pin)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| pin.to_string());
    friendly_app_label(&base)
}

fn friendly_app_label(proc_name: &str) -> String {
    let base = proc_name.trim_end_matches(".exe").trim_end_matches(".EXE");
    match base.to_ascii_lowercase().as_str() {
        "windowsterminal" | "wt" => "Terminal".into(),
        "code" => "VS Code".into(),
        "chrome" => "Chrome".into(),
        "msedge" => "Edge".into(),
        "firefox" => "Firefox".into(),
        "spotify" => "Spotify".into(),
        "discord" => "Discord".into(),
        "explorer" => "Files".into(),
        _ => {
            let mut chars = base.chars();
            match chars.next() {
                None => "App".into(),
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
            }
        }
    }
}

fn taskbar_app_style(proc_name: &str) -> (Icon, Rgba, Rgba) {
    let base = proc_name.trim_end_matches(".exe").trim_end_matches(".EXE").to_ascii_lowercase();
    match base.as_str() {
        "explorer" => (Icon::Folder, Rgba::hex(0xf6b93b), Rgba::hex(0x2a2008)),
        "msedge" | "chrome" | "firefox" | "brave" => (Icon::Globe, Rgba::hex(0x29a9e1), Rgba::rgb(255, 255, 255)),
        "code" => (Icon::Terminal, Rgba::hex(0x007acc), Rgba::rgb(255, 255, 255)),
        "windowsterminal" | "wt" | "powershell" => (Icon::Terminal, Rgba::hex(0x242428), Rgba::rgb(255, 255, 255)),
        "spotify" => (Icon::Music, Rgba::hex(0x1ed760), Rgba::hex(0x0c0c0e)),
        "discord" => (Icon::MessageSquare, Rgba::hex(0x5865f2), Rgba::rgb(255, 255, 255)),
        "notepad" => (Icon::File, Rgba::hex(0x4aa3df), Rgba::rgb(255, 255, 255)),
        "calc" | "calculatorapp" => (Icon::Plus, Rgba::hex(0x3a6df0), Rgba::rgb(255, 255, 255)),
        "ms-settings:" | "systemsettings" => (Icon::Settings, Rgba::hex(0x3a3a46), Rgba::rgb(245, 245, 250)),
        "taskmgr" => (Icon::Gauge, Rgba::hex(0x27ae60), Rgba::rgb(255, 255, 255)),
        _ => (Icon::AppGrid, Rgba::hex(0x2d2d34), Rgba::rgb(255, 255, 255)),
    }
}

struct TbItem {
    label: String,
    proc_name: String,
    icon_rgba: Option<std::sync::Arc<(u32, u32, Vec<u8>)>>,
    running: bool,
    window_count: usize,
    is_foreground: bool,
    hit: TaskbarHit,
}

pub struct TaskbarFrameResult {
    pub hits: Vec<(Rect, TaskbarHit)>,
    pub bar_rect: Rect,
    pub preview_rect: Option<Rect>,
    pub start_rect: Rect,
    pub tray_chevron_rect: Rect,
}

/// Draws WinDock's signature obsidian Liquid Glass badge with W + Dock pill bar.
fn draw_windock_tray_badge(gpu: &GpuCore, surf: &WindowSurface, r: Rect, accent: Rgba, hovered: bool) {
    draw_windock_logo_badge(gpu, surf, r, accent, hovered);
}

pub fn render_taskbar_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    hover_x: Option<f32>,
) -> TaskbarFrameResult {
    let mut hits = Vec::new();
    let pal = resolve_palette(st.settings.surface, st.settings.accent, st.windows_accent, st.settings.effective_higher_contrast());

    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    // Unified grouped list (Windows 11 style): pinned apps merged with ALL matching windows + other grouped open apps!
    let mut items: Vec<TbItem> = Vec::new();
    let mut matched_hwnds: Vec<isize> = Vec::new();

    for pin in &st.settings.taskbar_pinned_apps {
        let group: Vec<&crate::core::state::TaskbarWindowInfo> = st
            .open_windows
            .iter()
            .filter(|w| !matched_hwnds.contains(&w.hwnd) && matches_pinned_target(pin, &w.process_name, &w.exe_path))
            .collect();
        if !group.is_empty() {
            for w in &group {
                matched_hwnds.push(w.hwnd);
            }
            let primary = group.iter().find(|w| w.is_foreground).copied().unwrap_or(group[0]);
            let all_hwnds: Vec<isize> = group.iter().map(|w| w.hwnd).collect();
            let lbl = if group.len() > 1 {
                format!("{} ({} windows)", pin_display_name(pin), group.len())
            } else if primary.title.is_empty() {
                pin_display_name(pin)
            } else {
                primary.title.clone()
            };
            items.push(TbItem {
                label: lbl,
                proc_name: primary.process_name.clone(),
                icon_rgba: primary.icon_rgba.clone().or_else(|| crate::integrations::app_icons::get_cached_app_icon(pin, None)),
                running: true,
                window_count: group.len(),
                is_foreground: group.iter().any(|w| w.is_foreground),
                hit: TaskbarHit::AppWindow {
                    hwnd: primary.hwnd,
                    all_hwnds,
                    proc_name: primary.process_name.clone(),
                    exe_path: primary.exe_path.clone(),
                    title: primary.title.clone(),
                },
            });
        } else {
            let lbl = pin_display_name(pin);
            items.push(TbItem {
                label: lbl.clone(),
                proc_name: pin.clone(),
                icon_rgba: crate::integrations::app_icons::get_cached_app_icon(pin, None),
                running: false,
                window_count: 0,
                is_foreground: false,
                hit: TaskbarHit::PinnedApp { target: pin.clone(), label: lbl },
            });
        }
    }
    for win in &st.open_windows {
        if matched_hwnds.contains(&win.hwnd) {
            continue;
        }
        let group: Vec<&crate::core::state::TaskbarWindowInfo> = st
            .open_windows
            .iter()
            .filter(|w| !matched_hwnds.contains(&w.hwnd) && w.process_name.eq_ignore_ascii_case(&win.process_name))
            .collect();
        for w in &group {
            matched_hwnds.push(w.hwnd);
        }
        let primary = group.iter().find(|w| w.is_foreground).copied().unwrap_or(win);
        let all_hwnds: Vec<isize> = group.iter().map(|w| w.hwnd).collect();
        let lbl = if group.len() > 1 {
            format!("{} ({} windows)", friendly_app_label(&primary.process_name), group.len())
        } else if primary.title.is_empty() {
            friendly_app_label(&primary.process_name)
        } else {
            primary.title.clone()
        };
        items.push(TbItem {
            label: lbl,
            proc_name: primary.process_name.clone(),
            icon_rgba: primary.icon_rgba.clone(),
            running: true,
            window_count: group.len(),
            is_foreground: group.iter().any(|w| w.is_foreground),
            hit: TaskbarHit::AppWindow {
                hwnd: primary.hwnd,
                all_hwnds,
                proc_name: primary.process_name.clone(),
                exe_path: primary.exe_path.clone(),
                title: primary.title.clone(),
            },
        });
    }
    if items.len() > 18 {
        items.truncate(18);
    }

    // Inline System Tray apps (always includes WinDock + promoted live tray apps, or up to 6 when taskbar_all_tray_icons=true!)
    let inline_tray_max = if st.settings.taskbar_all_tray_icons { 6usize } else { 3usize };
    let inline_tray: Vec<&crate::core::state::TrayAppInfo> = if st.tray_apps.is_empty() {
        Vec::new()
    } else {
        st.tray_apps.iter().take(inline_tray_max).collect()
    };
    let inline_tray_count = inline_tray.len().max(1); // Always at least WinDock emblem!
    let tray_slot_w = 24.0f32;
    let tray_cluster_w = 22.0 + inline_tray_count as f32 * tray_slot_w + 8.0; // `^` chevron + tray icons + divider

    let slot_w = if items.len() > 14 { 34.0 } else if items.len() > 10 { 37.0 } else { 40.0 };
    let apps_w = items.len() as f32 * slot_w;
    let has_media = st.media.active || st.media.is_playing;
    let media_w = if has_media { 56.0 } else { 0.0 };
    let timer_w = if st.timer_running || st.timer_remaining_secs > 0 { 64.0 } else { 0.0 };
    let show_bat = !st.telemetry.battery_charging || st.telemetry.battery_percent < 100;
    let bat_w = if show_bat { 46.0 } else { 0.0 };
    let right_tray_w = 18.0 + media_w + timer_w + tray_cluster_w + bat_w + 52.0 + 72.0 + 36.0;
    let bar_w = (58.0 + apps_w + right_tray_w).clamp(420.0, TASKBAR_W as f32 - 20.0);
    let bar_h = 46.0;
    let bx = (TASKBAR_W as f32 - bar_w) * 0.5;
    let by = if st.settings.taskbar_style == IslandShape::Notch { TASKBAR_H as f32 - bar_h } else { TASKBAR_H as f32 - bar_h - 6.0 };

    if let Some(geo) = build_notch_geometry(gpu, bx, by, bar_w, bar_h, 16.0, 12.0, st.settings.taskbar_style, true) {
        unsafe {
            surf.d2d_ctx.FillGeometry(&geo, surf.set_color(pal.surface_bg.d2d()), None);
            surf.d2d_ctx.DrawGeometry(&geo, surf.set_color(pal.rim_stroke.d2d()), 1.0, None);
        }
    }

    // 1. Clean WinDock-styled Windows Start Button (subtle rounded glass capsule + hover/open glow!)
    let start_r = Rect::new(bx + 10.0, by + 7.0, 32.0, 32.0);
    let start_hov = hover_x
        .map(|hx| hx >= start_r.x - 2.0 && hx <= start_r.x + start_r.w + 2.0)
        .unwrap_or(false);
    let start_bg = if st.start_menu_open {
        pal.accent.with_alpha(0.24)
    } else if start_hov {
        pal.text_primary.with_alpha(0.14)
    } else {
        pal.chip_bg
    };
    fill_rrect(surf, start_r, 10.0, start_bg);
    stroke_rrect(
        surf,
        start_r,
        10.0,
        if st.start_menu_open { pal.accent.with_alpha(0.8) } else { pal.rim_stroke },
        if st.start_menu_open { 1.2 } else { 0.85 },
    );
    draw_icon(
        gpu,
        surf,
        Icon::WinLogo,
        Rect::new(start_r.x + 8.0, start_r.y + 8.0, 16.0, 16.0),
        if st.start_menu_open { pal.accent_text } else { pal.text_primary },
        1.5,
    );
    hits.push((start_r, TaskbarHit::Start));

    // 2. Real Windows App Logos for EVERY pinned & open window + macOS dock magnification + hover preview!
    let mut ix = bx + 50.0;
    let mut preview_win: Option<(f32, String)> = None;
    for item in &items {
        let center_x = ix + slot_w * 0.5;
        let hovered_icon = hover_x.map(|hx| (hx - center_x).abs() < slot_w * 0.52).unwrap_or(false);
        if hovered_icon && st.settings.taskbar_previews {
            preview_win = Some((center_x, item.label.clone()));
        }
        let scale = if st.settings.taskbar_dock {
            if let Some(hx) = hover_x {
                let dist = (hx - center_x).abs();
                let factor = (1.0 - dist / 90.0).max(0.0);
                1.0 + factor * ((st.settings.taskbar_dock_size / 100.0 - 1.0).clamp(0.12, 0.36))
            } else {
                1.0
            }
        } else {
            1.0
        };
        let sz = (26.0 * scale).min(34.0);
        let item_r = Rect::new(center_x - sz * 0.5, by + bar_h - sz - 9.0, sz, sz);

        // Subtle glass backdrop tile when focused or hovered
        if item.is_foreground || hovered_icon {
            let bg_r = Rect::new(item_r.x - 3.0, item_r.y - 3.0, item_r.w + 6.0, item_r.h + 6.0);
            fill_rrect(surf, bg_r, 9.0, pal.text_primary.with_alpha(if item.is_foreground { 0.13 } else { 0.08 }));
        }

        let mut drew_real_icon = false;
        if let Some(ref ic_data) = item.icon_rgba {
            if let Some(bmp) = surf.get_or_upload_arc_icon(ic_data) {
                draw_rounded_bitmap(gpu, surf, &bmp, item_r, 6.5 * scale.min(1.2));
                drew_real_icon = true;
            }
        }
        if !drew_real_icon {
            let (ic, bg, fg) = taskbar_app_style(&item.proc_name);
            fill_rrect(surf, item_r, 8.0 * scale.min(1.2), bg);
            draw_icon(gpu, surf, ic, Rect::new(item_r.x + sz * 0.22, item_r.y + sz * 0.22, sz * 0.56, sz * 0.56), fg, 1.7);
        }

        // Signature active pill under foreground app, dual-dot for grouped windows, subtle dot under background running apps
        if item.window_count > 1 {
            // Subtle crisp numeric badge in top-right corner of grouped app icon
            let bdg = Rect::new(item_r.x + item_r.w - 11.0, item_r.y - 3.0, 14.0, 13.0);
            fill_rrect(surf, bdg, 6.5, if item.is_foreground { pal.accent } else { pal.surface_bg.with_alpha(0.95) });
            stroke_rrect(surf, bdg, 6.5, pal.rim_stroke, 0.8);
            draw_text_center(
                surf,
                gpu,
                &format!("{}", item.window_count.min(9)),
                bdg,
                "GeistMono",
                8.2,
                700,
                if item.is_foreground { pal.on_accent } else { pal.text_primary },
            );
            if item.is_foreground {
                fill_rrect(surf, Rect::new(center_x - 8.5, by + bar_h - 4.5, 11.0, 2.8), 1.4, pal.accent);
                fill_rrect(surf, Rect::new(center_x + 4.5, by + bar_h - 4.5, 4.0, 2.8), 1.4, pal.accent.with_alpha(0.7));
            } else {
                fill_circle(surf, center_x - 3.0, by + bar_h - 3.2, 1.6, pal.text_secondary);
                fill_circle(surf, center_x + 3.0, by + bar_h - 3.2, 1.6, pal.text_secondary.with_alpha(0.7));
            }
        } else if item.is_foreground {
            fill_rrect(surf, Rect::new(center_x - 6.0, by + bar_h - 4.5, 12.0, 2.8), 1.4, pal.accent);
        } else if item.running {
            fill_circle(surf, center_x, by + bar_h - 3.2, 1.7, pal.text_secondary);
        }
        hits.push((Rect::new(ix, by + 2.0, slot_w, bar_h - 2.0), item.hit.clone()));
        ix += slot_w;
    }

    if start_hov && st.settings.taskbar_previews {
        preview_win = Some((start_r.x + start_r.w * 0.5, "Start · Right-click for Power Menu".into()));
    }

    // 3. Subtle vertical divider `|`
    draw_line(surf, ix + 6.0, by + 13.0, ix + 6.0, by + bar_h - 13.0, pal.text_primary.with_alpha(0.18), 1.0);
    let mut rx = ix + 16.0;

    // 4. Inline Mini Music Player
    if has_media {
        let art = Rect::new(rx, by + 10.0, 26.0, 26.0);
        if let Some((w, h, ref rgba)) = st.media.thumbnail_rgba {
            if let Some(bmp) = surf.get_or_upload_album_bitmap(w, h, rgba) {
                draw_rounded_bitmap(gpu, surf, &bmp, art, 7.0);
            } else {
                fill_rrect(surf, art, 7.0, st.media.album_color);
                fill_circle(surf, art.x + 13.0, art.y + 13.5, 6.5, Rgba::from_u8(255, 224, 130, 235));
            }
        } else {
            fill_rrect(surf, art, 7.0, st.media.album_color);
            fill_circle(surf, art.x + 13.0, art.y + 13.5, 6.5, Rgba::from_u8(255, 224, 130, 235));
        }
        draw_icon(
            gpu,
            surf,
            if st.media.is_playing { Icon::PauseBars } else { Icon::PlaySolid },
            Rect::new(rx + 32.0, by + 16.0, 14.0, 14.0),
            pal.text_primary,
            1.6,
        );
        hits.push((Rect::new(rx, by + 6.0, media_w - 4.0, bar_h - 12.0), TaskbarHit::MediaToggle));
        rx += media_w;
    }

    // 5. Inline Focus Timer
    if timer_w > 0.0 {
        draw_icon(gpu, surf, Icon::Stopwatch, Rect::new(rx, by + 16.0, 14.0, 14.0), pal.text_secondary, 1.5);
        let t = format!("{:02}:{:02}", st.timer_remaining_secs / 60, st.timer_remaining_secs % 60);
        draw_text_left(surf, gpu, &t, Rect::new(rx + 18.0, by, 44.0, bar_h), "GeistMono", 11.0, 600, pal.text_primary);
        hits.push((Rect::new(rx, by + 6.0, timer_w - 4.0, bar_h - 12.0), TaskbarHit::TimerToggle));
        rx += timer_w;
    }

    // 5.5 LIVE WINDOWS SYSTEM TRAY (`^` overflow chevron + WinDock emblem + real active tray app icons!)
    let tray_chev_r = Rect::new(rx, by + 10.0, 20.0, 26.0);
    let chev_hov = hover_x
        .map(|hx| hx >= tray_chev_r.x && hx <= tray_chev_r.x + tray_chev_r.w)
        .unwrap_or(false);
    if st.tray_overflow_open || chev_hov {
        fill_rrect(
            surf,
            tray_chev_r,
            7.0,
            if st.tray_overflow_open { pal.accent.with_alpha(0.24) } else { pal.text_primary.with_alpha(0.11) },
        );
    }
    draw_icon(
        gpu,
        surf,
        if st.tray_overflow_open { Icon::ChevronDown } else { Icon::ChevronUp },
        Rect::new(tray_chev_r.x + 3.5, tray_chev_r.y + 6.5, 13.0, 13.0),
        if st.tray_overflow_open { pal.accent_text } else { pal.text_secondary },
        1.65,
    );
    if chev_hov && st.settings.taskbar_previews {
        preview_win = Some((tray_chev_r.x + tray_chev_r.w * 0.5, format!("System Tray ({} active)", st.tray_apps.len().max(1))));
    }
    hits.push((tray_chev_r, TaskbarHit::TrayChevron));
    rx += 22.0;

    if inline_tray.is_empty() {
        let np_slot = Rect::new(rx, by + 10.0, tray_slot_w, 26.0);
        let np_hov = hover_x.map(|hx| hx >= np_slot.x && hx <= np_slot.x + np_slot.w).unwrap_or(false);
        if np_hov {
            fill_rrect(surf, np_slot, 7.0, pal.text_primary.with_alpha(0.10));
            if st.settings.taskbar_previews {
                preview_win = Some((np_slot.x + np_slot.w * 0.5, "WinDock · Right-click for options".into()));
            }
        }
        draw_windock_tray_badge(gpu, surf, Rect::new(rx + 3.0, by + 14.0, 18.0, 18.0), pal.accent, np_hov);
        hits.push((np_slot, TaskbarHit::TrayWinDock));
        rx += tray_slot_w;
    } else {
        for tapp in &inline_tray {
            let tslot = Rect::new(rx, by + 10.0, tray_slot_w, 26.0);
            let thov = hover_x.map(|hx| hx >= tslot.x && hx <= tslot.x + tslot.w).unwrap_or(false);
            if thov {
                fill_rrect(surf, tslot, 7.0, pal.text_primary.with_alpha(0.10));
                if st.settings.taskbar_previews {
                    let tip = if tapp.is_windock {
                        "WinDock · Right-click for options".to_string()
                    } else {
                        tapp.label.clone()
                    };
                    preview_win = Some((tslot.x + tslot.w * 0.5, tip));
                }
            }
            let ic_r = Rect::new(rx + 3.0, by + 14.0, 18.0, 18.0);
            if tapp.is_windock {
                draw_windock_tray_badge(gpu, surf, ic_r, pal.accent, thov);
                hits.push((tslot, TaskbarHit::TrayWinDock));
            } else {
                let mut drew = false;
                if let Some(ref ic_data) = tapp.icon_rgba {
                    if let Some(bmp) = surf.get_or_upload_arc_icon(ic_data) {
                        draw_rounded_bitmap(gpu, surf, &bmp, ic_r, 4.5);
                        drew = true;
                    }
                }
                if !drew {
                    let (ic, bg, fg) = taskbar_app_style(&tapp.proc_name);
                    fill_rrect(surf, ic_r, 5.0, bg);
                    draw_icon(gpu, surf, ic, Rect::new(ic_r.x + 3.5, ic_r.y + 3.5, 11.0, 11.0), fg, 1.5);
                }
                hits.push((
                    tslot,
                    TaskbarHit::TrayApp {
                        hwnd: tapp.hwnd,
                        proc_name: tapp.proc_name.clone(),
                        exe_path: tapp.exe_path.clone(),
                        label: tapp.label.clone(),
                    },
                ));
            }
            rx += tray_slot_w;
        }
    }
    draw_line(surf, rx + 2.0, by + 14.0, rx + 2.0, by + bar_h - 14.0, pal.text_primary.with_alpha(0.14), 1.0);
    rx += 8.0;

    // 6. Live Battery tray indicator (when on battery or charging < 100%)
    if show_bat {
        let bat_r = Rect::new(rx - 2.0, by + 8.0, bat_w, bar_h - 16.0);
        let bat_hov = hover_x.map(|hx| hx >= bat_r.x && hx <= bat_r.x + bat_r.w).unwrap_or(false);
        if bat_hov {
            fill_rrect(surf, bat_r, 7.0, pal.text_primary.with_alpha(0.10));
            if st.settings.taskbar_previews {
                let state_s = if st.telemetry.battery_charging { "Charging" } else { "On battery" };
                preview_win = Some((bat_r.x + bat_r.w * 0.5, format!("Battery {}% · {}", st.telemetry.battery_percent, state_s)));
            }
        }
        let bcol = if st.telemetry.battery_charging { COLOR_GREEN } else if st.telemetry.battery_percent <= 20 { crate::core::theme::COLOR_RED } else { pal.text_primary };
        let bic = if st.telemetry.battery_charging { Icon::BatteryCharging } else { Icon::Battery };
        draw_icon(gpu, surf, bic, Rect::new(rx, by + 16.0, 14.0, 14.0), bcol, 1.5);
        draw_text_left(surf, gpu, &format!("{}%", st.telemetry.battery_percent), Rect::new(rx + 16.0, by, 28.0, bar_h), "GeistMono", 9.8, 600, bcol);
        hits.push((bat_r, TaskbarHit::QuickSettings));
        rx += bat_w;
    }

    // 7. Quick Settings icons (Wi-Fi -> ms-actioncenter:, Volume -> click mute / scroll wheel adjust!)
    let wifi_r = Rect::new(rx + 1.0, by + 10.0, 22.0, 26.0);
    let vol_r = Rect::new(rx + 23.0, by + 10.0, 24.0, 26.0);
    let wifi_hov = hover_x.map(|hx| hx >= wifi_r.x && hx <= wifi_r.x + wifi_r.w).unwrap_or(false);
    let vol_hov = hover_x.map(|hx| hx >= vol_r.x && hx <= vol_r.x + vol_r.w).unwrap_or(false);
    if wifi_hov {
        fill_rrect(surf, wifi_r, 7.0, pal.text_primary.with_alpha(0.10));
        if st.settings.taskbar_previews {
            preview_win = Some((wifi_r.x + wifi_r.w * 0.5, "Quick Settings & Network".into()));
        }
    }
    if vol_hov {
        fill_rrect(surf, vol_r, 7.0, pal.text_primary.with_alpha(0.10));
        if st.settings.taskbar_previews {
            let vtip = if st.telemetry.muted {
                "Muted · Click unmute · Scroll volume".to_string()
            } else {
                format!("Volume {:.0}% · Click mute · Scroll adjust", st.telemetry.volume)
            };
            preview_win = Some((vol_r.x + vol_r.w * 0.5, vtip));
        }
    }
    draw_icon(gpu, surf, Icon::Wifi, Rect::new(rx + 4.0, by + 16.0, 14.0, 14.0), pal.text_primary, 1.55);
    draw_icon(gpu, surf, if st.telemetry.muted { Icon::VolumeX } else { Icon::Volume2 }, Rect::new(rx + 26.0, by + 16.0, 14.0, 14.0), pal.text_primary, 1.55);
    hits.push((wifi_r, TaskbarHit::QuickSettings));
    hits.push((vol_r, TaskbarHit::Volume));
    rx += 52.0;

    // 8. 2-Line Clock + Date
    let now = LocalTime::now();
    let clk = now.fmt_hhmm(st.settings.effective_24h());
    let dt = format!("{}/{}/{}", now.month, now.day, now.year);
    let clk_r = Rect::new(rx, by + 4.0, 68.0, bar_h - 8.0);
    let clk_hov = hover_x.map(|hx| hx >= clk_r.x && hx <= clk_r.x + clk_r.w).unwrap_or(false);
    if clk_hov {
        fill_rrect(surf, clk_r, 8.0, pal.text_primary.with_alpha(0.09));
        if st.settings.taskbar_previews {
            preview_win = Some((clk_r.x + clk_r.w * 0.5, format!("{}, {} {} · Calendar & Widgets", now.weekday_short(), now.month_short(), now.day)));
        }
    }
    draw_text_center(surf, gpu, &clk, Rect::new(rx, by + 7.0, 68.0, 16.0), "GeistMono", 11.0, 650, pal.text_primary);
    draw_text_center(surf, gpu, &dt, Rect::new(rx, by + 23.0, 68.0, 14.0), "GeistMono", 9.6, 450, pal.text_secondary);
    hits.push((clk_r, TaskbarHit::Clock));
    rx += 72.0;

    // 9. Notification Bell with live unread red dot + Far-right Show Desktop sliver
    let bell_r = Rect::new(rx - 2.0, by + 10.0, 24.0, 26.0);
    let bell_hov = hover_x.map(|hx| hx >= bell_r.x && hx <= bell_r.x + bell_r.w).unwrap_or(false);
    let unread_cnt = st.notices.iter().filter(|n| n.unread).count();
    if bell_hov {
        fill_rrect(surf, bell_r, 7.0, pal.text_primary.with_alpha(0.10));
        if st.settings.taskbar_previews {
            let btip = if unread_cnt > 0 {
                format!("Notifications ({} unread)", unread_cnt)
            } else {
                format!("Notifications ({})", st.notices.len())
            };
            preview_win = Some((bell_r.x + bell_r.w * 0.5, btip));
        }
    }
    draw_icon(gpu, surf, Icon::Bell, Rect::new(rx + 2.0, by + 16.0, 15.0, 15.0), pal.text_primary, 1.55);
    if unread_cnt > 0 {
        fill_circle(surf, rx + 16.0, by + 16.0, 3.0, crate::core::theme::COLOR_RED);
    }
    hits.push((bell_r, TaskbarHit::Notifications));

    let desk_r = Rect::new(bx + bar_w - 11.0, by + 10.0, 9.0, bar_h - 20.0);
    let desk_hov = hover_x.map(|hx| hx >= desk_r.x - 2.0 && hx <= desk_r.x + desk_r.w + 2.0).unwrap_or(false);
    if desk_hov && st.settings.taskbar_previews {
        preview_win = Some((desk_r.x, "Show Desktop (Win+D)".into()));
    }
    draw_line(
        surf,
        desk_r.x + 2.0,
        desk_r.y + 2.0,
        desk_r.x + 2.0,
        desk_r.y + desk_r.h - 2.0,
        pal.text_primary.with_alpha(if desk_hov { 0.72 } else { 0.22 }),
        if desk_hov { 1.8 } else { 1.2 },
    );
    hits.push((desk_r, TaskbarHit::ShowDesktop));

    // Floating hover tooltip pill above hovered taskbar or system tray icon!
    let mut preview_rect = None;
    if let Some((px, lbl)) = preview_win {
        let pw = (lbl.chars().count() as f32 * 6.3 + 24.0).clamp(90.0, 260.0);
        let ph = 24.0f32;
        let rx_p = (px - pw * 0.5).clamp(8.0, TASKBAR_W as f32 - pw - 8.0);
        let ry_p = (by - ph - 6.0).max(2.0);
        let pr = Rect::new(rx_p, ry_p, pw, ph);
        fill_rrect(surf, pr, 9.0, pal.surface_bg.with_alpha(0.96));
        stroke_rrect(surf, pr, 9.0, pal.rim_stroke, 1.0);
        draw_text_center(surf, gpu, &lbl, Rect::new(pr.x + 8.0, pr.y, pr.w - 16.0, pr.h), st.settings.font.as_str(), 10.2, 550, pal.text_primary);
        preview_rect = Some(pr);
    }

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
    TaskbarFrameResult {
        hits,
        bar_rect: Rect::new(bx - 12.0, by - 4.0, bar_w + 24.0, bar_h + 10.0),
        preview_rect,
        start_rect: start_r,
        tray_chevron_rect: tray_chev_r,
    }
}

#[allow(dead_code)]
pub fn show_taskbar_app_menu(hwnd: HWND, label: &str, is_running: bool, is_pinned: bool) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let add = |flags, id, s: &str| {
            let txt = HSTRING::from(s);
            let _ = AppendMenuW(menu, flags, id, &txt);
        };
        if is_running {
            add(MF_STRING, CMD_TB_FOCUS, &format!("Switch to {}", label));
            add(MF_STRING, CMD_TB_NEW, "Open new window");
        } else {
            add(MF_STRING, CMD_TB_NEW, &format!("Open {}", label));
        }
        add(MF_STRING, CMD_TB_PIN, if is_pinned { "Unpin from taskbar" } else { "Pin to taskbar" });
        if is_running {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add(MF_STRING, CMD_TB_CLOSE, "Close window");
        }
        let mut pt = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
    }
}

/* ==================== 2. 3D ALT+TAB SWITCHER (LIVE PREVIEWS + SMOOTH SPRING ANIMATION!) ==================== */
pub const ALTTAB_W: u32 = 960;
pub const ALTTAB_H: u32 = 380;

pub fn render_alttab_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    anim_idx: f32,
    open_t: f32,
) -> Vec<(Rect, isize)> {
    let mut hits = Vec::new();
    let pal = resolve_palette(
        st.settings.surface,
        st.settings.accent,
        st.windows_accent,
        st.settings.effective_higher_contrast(),
    );
    let font = st.settings.font.as_str();
    let ot = open_t.clamp(0.05, 1.0);
    let enter_sc = 0.86 + 0.14 * ot;

    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    let count = st.open_windows.len();
    if count == 0 {
        unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
        return hits;
    }

    let shown_count = count.min(9);
    let sel_i = st.alt_tab_index % shown_count;
    let cx = ALTTAB_W as f32 * 0.5;
    let cy = ALTTAB_H as f32 * 0.48;
    let n_f = shown_count as f32;

    // Continuous shortest-arc circular distance helper so wrap-around glides smoothly!
    let circ_rel = |idx: usize| -> f32 {
        let mut d = idx as f32 - anim_idx;
        if n_f > 1.0 {
            d = (d + n_f * 100.5).rem_euclid(n_f) - n_f * 0.5;
        }
        d
    };

    // Sort draw order back-to-front by continuous distance from anim_idx!
    let mut order: Vec<(usize, f32)> = (0..shown_count).map(|i| (i, circ_rel(i))).collect();
    order.sort_by(|a, b| {
        b.1.abs()
            .partial_cmp(&a.1.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for (idx, r_f) in order {
        let win = &st.open_windows[idx];
        let abs_r = r_f.abs();

        let (x, y, w, h, alpha) = match st.settings.alt_tab_style {
            AltTabStyle::Ring => {
                let ang = r_f * 0.56;
                let depth = (ang.cos() + 1.0) * 0.5;
                let scale = (0.62 + depth * 0.44) * enter_sc;
                let cw = 292.0 * scale;
                let ch = 198.0 * scale;
                (
                    cx + ang.sin() * 310.0 * enter_sc - cw * 0.5,
                    cy - ch * 0.5 - (1.0 - depth) * 28.0 + (1.0 - ot) * 18.0,
                    cw,
                    ch,
                    (0.45 + depth * 0.55) * ot,
                )
            }
            AltTabStyle::Fan => {
                let scale = (1.0 - abs_r * 0.11).clamp(0.62, 1.06) * enter_sc;
                let cw = 278.0 * scale;
                let ch = 190.0 * scale;
                (
                    cx + r_f * 124.0 * enter_sc - cw * 0.5,
                    cy - ch * 0.5 + abs_r * 20.0 + (1.0 - ot) * 18.0,
                    cw,
                    ch,
                    (1.0 - abs_r * 0.14).clamp(0.42, 1.0) * ot,
                )
            }
            AltTabStyle::Flip3d => {
                let scale = (1.0 - abs_r * 0.13).clamp(0.55, 1.06) * enter_sc;
                let cw = 304.0 * scale;
                let ch = 204.0 * scale;
                (
                    cx + r_f * 86.0 * enter_sc - cw * 0.5,
                    cy + r_f * 20.0 * enter_sc - ch * 0.5 + (1.0 - ot) * 18.0,
                    cw,
                    ch,
                    (1.0 - abs_r * 0.17).clamp(0.35, 1.0) * ot,
                )
            }
        };

        let card = Rect::new(x, y, w, h);
        let is_sel = idx == sel_i;
        let focus_t = (1.0 - abs_r.min(1.0)).clamp(0.0, 1.0);

        // Soft accent halo behind selected front card
        if focus_t > 0.25 {
            let glow_r = Rect::new(card.x - 4.0, card.y - 4.0, card.w + 8.0, card.h + 8.0);
            fill_rrect(surf, glow_r, 19.0, pal.accent.with_alpha(0.16 * focus_t * ot));
        }

        // Solid dark glass shell so back cards never bleed through front cards
        let bg_dim = if is_sel { 1.0 } else { 0.80 + alpha * 0.20 };
        let card_shell = Rgba {
            r: pal.surface_bg.r * bg_dim,
            g: pal.surface_bg.g * bg_dim,
            b: pal.surface_bg.b * bg_dim,
            a: (0.98 * ot).clamp(0.1, 0.99),
        };
        let card_inner = Rgba {
            r: pal.card_bg.r * bg_dim,
            g: pal.card_bg.g * bg_dim,
            b: pal.card_bg.b * bg_dim,
            a: (0.98 * ot).clamp(0.1, 0.99),
        };
        fill_rrect(surf, card, 16.0, card_shell);
        stroke_rrect(
            surf,
            card,
            16.0,
            if focus_t > 0.5 {
                pal.accent.with_alpha(0.55 + 0.45 * focus_t)
            } else {
                pal.rim_stroke.with_alpha(alpha)
            },
            1.0 + 1.3 * focus_t,
        );

        // Header strip: REAL extracted app icon + app label + live/minimized badge
        let hdr_h = (28.0 * (card.h / 198.0)).clamp(20.0, 30.0);
        let ic_sz = (hdr_h - 10.0).clamp(13.0, 18.0);
        let ic_r = Rect::new(card.x + 10.0, card.y + (hdr_h - ic_sz) * 0.5 + 2.0, ic_sz, ic_sz);
        let mut drew_hdr_icon = false;
        if let Some(ref ic_data) = win.icon_rgba {
            let (iw, ih, ref rgba) = **ic_data;
            if let Some(bmp) = surf.get_or_upload_icon_bitmap(iw, ih, rgba) {
                draw_rounded_bitmap(gpu, surf, &bmp, ic_r, 4.0);
                drew_hdr_icon = true;
            }
        }
        if !drew_hdr_icon {
            let (ic, bg, fg) = taskbar_app_style(&win.process_name);
            fill_rrect(surf, ic_r, 4.5, bg.with_alpha(alpha));
            draw_icon(gpu, surf, ic, Rect::new(ic_r.x + 2.5, ic_r.y + 2.5, ic_sz - 5.0, ic_sz - 5.0), fg.with_alpha(alpha), 1.4);
        }

        let app_lbl = friendly_app_label(&win.process_name);
        let title_x = ic_r.x + ic_sz + 7.0;
        let title_w = (card.w - (title_x - card.x) - 10.0).max(30.0);
        let title_txt = if win.title.is_empty() { app_lbl.clone() } else { win.title.clone() };
        draw_text_left(
            surf,
            gpu,
            &title_txt,
            Rect::new(title_x, card.y + 3.0, title_w, hdr_h),
            font,
            (11.0 * (card.h / 198.0)).clamp(9.2, 12.2),
            if is_sel { 650 } else { 550 },
            pal.text_primary.with_alpha((alpha.max(0.68)) * ot),
        );

        // Live Window Preview Viewport!
        let pad_x = 9.0;
        let inner = Rect::new(
            card.x + pad_x,
            card.y + hdr_h + 4.0,
            (card.w - pad_x * 2.0).max(20.0),
            (card.h - hdr_h - 13.0).max(20.0),
        );
        fill_rrect(surf, inner, 10.0, card_inner);

        let mut drew_preview = false;
        if let Some(prev) = st.window_previews.get(&win.hwnd) {
            let (pw, ph, ref rgba) = **prev;
            if let Some(bmp) = surf.get_or_upload_preview_bitmap(pw, ph, rgba) {
                // Aspect-fit preview neatly inside the rounded glass frame
                let src_ar = (pw as f32) / (ph.max(1) as f32);
                let dst_ar = inner.w / inner.h.max(1.0);
                let draw_r = if src_ar > dst_ar {
                    let h_fit = inner.w / src_ar;
                    Rect::new(inner.x, inner.y + (inner.h - h_fit) * 0.5, inner.w, h_fit)
                } else {
                    let w_fit = inner.h * src_ar;
                    Rect::new(inner.x + (inner.w - w_fit) * 0.5, inner.y, w_fit, inner.h)
                };
                draw_rounded_bitmap(gpu, surf, &bmp, draw_r, 9.0);
                stroke_rrect(surf, inner, 10.0, pal.rim_stroke.with_alpha(0.5 * alpha), 0.8);
                drew_preview = true;
            }
        }
        if !drew_preview {
            // Crisp WinDock fallback card for minimized windows: centered real app logo + app label!
            let big = (inner.h * 0.38).clamp(24.0, 44.0);
            let lr = Rect::new(
                inner.x + (inner.w - big) * 0.5,
                inner.y + (inner.h - big) * 0.36,
                big,
                big,
            );
            let mut drew_big = false;
            if let Some(ref ic_data) = win.icon_rgba {
                let (iw, ih, ref rgba) = **ic_data;
                if let Some(bmp) = surf.get_or_upload_icon_bitmap(iw, ih, rgba) {
                    draw_rounded_bitmap(gpu, surf, &bmp, lr, 10.0);
                    drew_big = true;
                }
            }
            if !drew_big {
                let (ic, bg, fg) = taskbar_app_style(&win.process_name);
                fill_rrect(surf, lr, 11.0, bg.with_alpha(alpha));
                draw_icon(gpu, surf, ic, Rect::new(lr.x + big * 0.22, lr.y + big * 0.22, big * 0.56, big * 0.56), fg.with_alpha(alpha), 1.8);
            }
            let sub = if win.is_minimized {
                format!("{} · Minimized", app_lbl)
            } else {
                app_lbl
            };
            draw_text_center(
                surf,
                gpu,
                &sub,
                Rect::new(inner.x + 8.0, lr.y + big + 8.0, inner.w - 16.0, 18.0),
                font,
                10.5,
                550,
                pal.text_secondary.with_alpha(alpha),
            );
        }

        hits.push((card, win.hwnd));
    }

    // Bottom pill: Active Window Name + Style Hint
    let sel_title = st
        .open_windows
        .get(sel_i)
        .map(|w| {
            let name = friendly_app_label(&w.process_name);
            if w.title.is_empty() { name } else { format!("{} · {}", name, w.title.chars().take(36).collect::<String>()) }
        })
        .unwrap_or_default();
    let hint_w = (sel_title.chars().count() as f32 * 6.8 + 44.0).clamp(240.0, 520.0);
    let hint_r = Rect::new(cx - hint_w * 0.5, ALTTAB_H as f32 - 36.0, hint_w, 26.0);
    fill_rrect(surf, hint_r, 13.0, pal.surface_bg.with_alpha(0.94 * ot));
    stroke_rrect(surf, hint_r, 13.0, pal.rim_stroke.with_alpha(ot), 1.0);
    draw_text_center(surf, gpu, &sel_title, Rect::new(hint_r.x + 12.0, hint_r.y, hint_r.w - 24.0, hint_r.h), font, 10.8, 600, pal.text_primary.with_alpha(ot));

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
    hits
}

/* ==================== 3. DESKTOP WIDGETS (EXACT REFERENCE store_07 / web_03 + ALL 24 WIDGETS!) ==================== */
pub const WIDGET_WIN_W: u32 = 420;
pub const WIDGET_WIN_H: u32 = 160;

/// Exact logical size matching real WinDock desktop widgets (`store_07` & `web_03`!)
pub fn desktop_widget_logical_size(kind: WidgetKind, scale: f32) -> (u32, u32) {
    let sc = scale.clamp(0.75, 1.5);
    let (bw, bh) = match kind {
        WidgetKind::DayClock => (420.0, 148.0),
        WidgetKind::AnalogClock => (164.0, 164.0),
        _ => (268.0, 108.0),
    };
    ((bw * sc).round() as u32, (bh * sc).round() as u32)
}

pub fn render_desktop_widget_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    kind: WidgetKind,
) -> Vec<(Rect, UiAction)> {
    let pal = resolve_palette(
        st.settings.surface,
        st.settings.accent,
        st.windows_accent,
        st.settings.effective_higher_contrast(),
    );
    let font = st.settings.font.as_str();
    let now = LocalTime::now();
    let log_w = (surf.width as f32 / surf.dpi_scale).max(120.0);
    let log_h = (surf.height as f32 / surf.dpi_scale).max(80.0);

    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    let full = Rect::new(6.0, 6.0, log_w - 12.0, log_h - 12.0);
    let dc_scale = (st.settings.day_clock_size / 100.0).clamp(0.6, 1.45);
    let ink = parse_named_or_hex_color(&st.settings.day_clock_color, pal.accent);
    let shadow = Rgba::from_u8(0, 0, 0, 140);
    let mut hits = FrameHits {
        island_rect: full,
        flare: 0.0,
        actions: Vec::new(),
    };

    match kind {
        WidgetKind::DayClock => {
            // Exact 5 WinDock Day Clock styles: Classic, Big date, Stacked words, Outline, Mono time
            let weekday_spaced: String = now.weekday_name().to_uppercase().chars().map(|c| format!("{} ", c)).collect();
            let date_line = format!("{} {:02}, {}", now.month_name().to_uppercase(), now.day, now.year);
            let time_line = now.fmt_hhmm(st.settings.effective_24h());

            match st.settings.day_clock_style {
                DayClockStyle::Classic | DayClockStyle::Outline => {
                    let col = if st.settings.day_clock_style == DayClockStyle::Outline { ink.with_alpha(0.65) } else { ink };
                    draw_text_center(surf, gpu, &weekday_spaced, Rect::new(full.x + 1.0, full.y + 13.0, full.w, 50.0), font, 34.0 * dc_scale, 700, shadow);
                    draw_text_center(surf, gpu, &weekday_spaced, Rect::new(full.x, full.y + 12.0, full.w, 50.0), font, 34.0 * dc_scale, 700, col);
                    let sub = format!("{}   ·   {}", date_line, time_line);
                    draw_text_center(surf, gpu, &sub, Rect::new(full.x + 1.0, full.y + 67.0, full.w, 30.0), "GeistMono", 14.0 * dc_scale, 550, shadow);
                    draw_text_center(surf, gpu, &sub, Rect::new(full.x, full.y + 66.0, full.w, 30.0), "GeistMono", 14.0 * dc_scale, 550, ink.with_alpha(0.92));
                }
                DayClockStyle::BigDate => {
                    draw_text_left(surf, gpu, &format!("{:02}", now.day), Rect::new(full.x + 20.0, full.y + 12.0, 120.0, 94.0), "GeistMono", 60.0 * dc_scale, 700, ink);
                    draw_text_left(surf, gpu, now.weekday_name(), Rect::new(full.x + 132.0, full.y + 24.0, 240.0, 34.0), font, 22.0 * dc_scale, 650, ink);
                    draw_text_left(surf, gpu, &format!("{} {} · {}", now.month_name(), now.year, time_line), Rect::new(full.x + 132.0, full.y + 58.0, 240.0, 28.0), "GeistMono", 14.0 * dc_scale, 500, ink.with_alpha(0.82));
                }
                DayClockStyle::StackedWords => {
                    draw_text_center(surf, gpu, &now.weekday_name().to_uppercase(), Rect::new(full.x, full.y + 10.0, full.w, 36.0), font, 24.0 * dc_scale, 700, ink);
                    draw_text_center(surf, gpu, &date_line, Rect::new(full.x, full.y + 48.0, full.w, 26.0), font, 14.0 * dc_scale, 550, ink.with_alpha(0.85));
                    draw_text_center(surf, gpu, &time_line, Rect::new(full.x, full.y + 76.0, full.w, 38.0), "GeistMono", 26.0 * dc_scale, 700, pal.accent);
                }
                DayClockStyle::MonoTime => {
                    draw_text_center(surf, gpu, &time_line, Rect::new(full.x, full.y + 10.0, full.w, 68.0), "GeistMono", 52.0 * dc_scale, 700, ink);
                    draw_text_center(surf, gpu, &format!("{} · {}", now.weekday_name(), date_line), Rect::new(full.x, full.y + 82.0, full.w, 26.0), font, 13.0 * dc_scale, 550, ink.with_alpha(0.85));
                }
            }
        }
        WidgetKind::AnalogClock => {
            let cx = log_w * 0.5;
            let cy = log_h * 0.5;
            let rad = (log_w.min(log_h) * 0.5 - 10.0).max(40.0);
            fill_circle(surf, cx, cy, rad, pal.surface_bg.with_alpha(0.88));
            stroke_rrect(surf, Rect::new(cx - rad, cy - rad, rad * 2.0, rad * 2.0), rad, pal.rim_stroke, 1.2);
            let h_ang = ((now.hour % 12) as f32 + now.minute as f32 / 60.0) * std::f32::consts::TAU / 12.0 - std::f32::consts::FRAC_PI_2;
            let m_ang = now.minute as f32 * std::f32::consts::TAU / 60.0 - std::f32::consts::FRAC_PI_2;
            draw_line(surf, cx, cy, cx + h_ang.cos() * (rad * 0.52), cy + h_ang.sin() * (rad * 0.52), ink, 3.4);
            draw_line(surf, cx, cy, cx + m_ang.cos() * (rad * 0.76), cy + m_ang.sin() * (rad * 0.76), pal.accent, 2.2);
            fill_circle(surf, cx, cy, 4.0, pal.accent);
        }
        _ => {
            // Exact store_07 & web_03 floating rounded card - 100% identical to the Island 2x2 widget!
            fill_rrect(surf, full, 16.0, pal.surface_bg.with_alpha(0.92));
            stroke_rrect(surf, full, 16.0, pal.rim_stroke, 1.1);
            let inner = Rect::new(full.x + 14.0, full.y + 10.0, full.w - 28.0, full.h - 20.0);
            draw_widget_card_content(gpu, surf, st, kind, inner, &pal, font, 0.0, 0.0, Some(&mut hits));
        }
    }

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
    hits.actions
}

/// Legacy fallback popup menu (kept unused now that WinDock has a native Liquid Glass Start Menu popup)
#[allow(dead_code)]
pub fn show_start_menu(hwnd: HWND, st: &AppState) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let add = |id: usize, txt: &str| {
            let s = HSTRING::from(txt);
            let _ = AppendMenuW(menu, MF_STRING, id, &s);
        };
        for (i, app) in st.settings.launch_apps.iter().enumerate() {
            if !app.trim().is_empty() {
                let lbl = match app.as_str() {
                    "wt" => "Terminal",
                    "explorer" => "File Explorer",
                    "notepad" => "Notepad",
                    "calc" => "Calculator",
                    "ms-settings:" => "Windows Settings",
                    "taskmgr" => "Task Manager",
                    other => other,
                };
                add(CMD_START_SLOT_BASE + i, lbl);
            }
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(CMD_OPEN_SETTINGS, "WinDock Settings…");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(CMD_START_LOCK, "Lock PC");
        add(CMD_START_SLEEP, "Sleep");
        add(CMD_START_RESTART, "Restart");
        add(CMD_START_SHUTDOWN, "Shut down");

        let mut pt = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
    }
}

/// Right-click context menu on any Desktop Widget (Style / Scale / Lock / Remove)
#[allow(dead_code)]
pub fn show_desktop_widget_menu(hwnd: HWND, kind: WidgetKind, locked: bool) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let add = |id: usize, txt: &str, checked: bool| {
            let s = HSTRING::from(txt);
            let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
            let _ = AppendMenuW(menu, flags, id, &s);
        };
        if kind == WidgetKind::DayClock {
            add(CMD_DW_CYCLE_STYLE, "Next Day Clock style", false);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        add(CMD_DW_SCALE_80, "Size: Compact (85%)", false);
        add(CMD_DW_SCALE_100, "Size: Normal (100%)", false);
        add(CMD_DW_SCALE_120, "Size: Large (120%)", false);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(CMD_DW_TOGGLE_LOCK, "Lock desktop widgets", locked);
        add(CMD_DW_REMOVE, "Remove from desktop", false);

        let mut pt = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
    }
}

/* ==================== 5. WINDOCK-STYLED LIQUID GLASS START MENU POPUP ==================== */
pub const STARTMENU_W: u32 = 420;
pub const STARTMENU_H: u32 = 436;

#[derive(Debug, Clone)]
pub enum StartMenuHit {
    LaunchApp(String),
    FocusWindow(isize),
    OpenSettings,
    OpenWinSettings,
    StartDictation,
    PowerLock,
    PowerSleep,
    PowerRestart,
    PowerShutdown,
}

pub fn render_start_menu_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    hover_pt: Option<(f32, f32)>,
    time_sec: f32,
) -> Vec<(Rect, StartMenuHit)> {
    let mut hits = Vec::new();
    let pal = resolve_palette(
        st.settings.surface,
        st.settings.accent,
        st.windows_accent,
        st.settings.effective_higher_contrast(),
    );
    let font = st.settings.font.as_str();

    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    let full = Rect::new(6.0, 6.0, STARTMENU_W as f32 - 12.0, STARTMENU_H as f32 - 12.0);
    fill_rrect(surf, full, 20.0, pal.surface_bg.with_alpha(0.97));
    stroke_rrect(surf, full, 20.0, pal.rim_stroke, 1.15);

    // 1. Live Search Pill at top
    let search_r = Rect::new(full.x + 16.0, full.y + 16.0, full.w - 32.0, 36.0);
    fill_rrect(surf, search_r, 12.0, pal.card_bg);
    stroke_rrect(
        surf,
        search_r,
        12.0,
        if !st.start_search.is_empty() { pal.accent } else { pal.rim_stroke },
        1.0,
    );
    draw_icon(gpu, surf, Icon::Search, Rect::new(search_r.x + 12.0, search_r.y + 11.0, 14.0, 14.0), pal.text_muted, 1.65);
    let caret = if (time_sec * 2.0) as u32 % 2 == 0 { "|" } else { "" };
    let search_disp = if st.start_search.is_empty() {
        format!("Type to search apps & windows…{}", caret)
    } else {
        format!("{}{}", st.start_search, caret)
    };
    draw_text_left(
        surf,
        gpu,
        &search_disp,
        Rect::new(search_r.x + 34.0, search_r.y, search_r.w - 46.0, search_r.h),
        font,
        11.6,
        500,
        if st.start_search.is_empty() { pal.text_muted } else { pal.text_primary },
    );

    let q = st.start_search.trim().to_ascii_lowercase();

    // Build deduplicated list of Pinned Apps (launch_apps + taskbar_pinned_apps + defaults)
    let mut apps: Vec<(String, String)> = Vec::new();
    let push_app = |apps: &mut Vec<(String, String)>, cmd: &str| {
        let c = cmd.trim();
        if c.is_empty() {
            return;
        }
        let lbl = match c {
            "wt" => "Terminal".into(),
            "explorer" => "Files".into(),
            "notepad" => "Notepad".into(),
            "calc" => "Calculator".into(),
            "ms-settings:" => "Win Settings".into(),
            "taskmgr" => "Task Mgr".into(),
            other => pin_display_name(other),
        };
        if !apps.iter().any(|(_, l)| l.eq_ignore_ascii_case(&lbl)) {
            apps.push((c.to_string(), lbl));
        }
    };
    for a in &st.settings.taskbar_pinned_apps {
        push_app(&mut apps, a);
    }
    for a in &st.settings.launch_apps {
        push_app(&mut apps, a);
    }
    for fallback in ["wt", "explorer", "msedge", "notepad", "calc", "taskmgr", "ms-settings:"] {
        if apps.len() < 8 {
            push_app(&mut apps, fallback);
        }
    }

    let filtered_apps: Vec<(String, String)> = apps
        .into_iter()
        .filter(|(c, l)| q.is_empty() || l.to_ascii_lowercase().contains(&q) || c.to_ascii_lowercase().contains(&q))
        .take(8)
        .collect();

    // 2. Pinned Apps 4x2 Grid with REAL extracted Windows App Logos!
    let mut y = search_r.y + search_r.h + 14.0;
    draw_text_left(
        surf,
        gpu,
        if q.is_empty() { "PINNED" } else { "APPS" },
        Rect::new(full.x + 18.0, y, 120.0, 15.0),
        "GeistMono",
        9.4,
        650,
        pal.text_muted,
    );
    y += 20.0;

    let grid_w = full.w - 32.0;
    let gap = 8.0;
    let tw = (grid_w - gap * 3.0) / 4.0;
    let th = 74.0;
    if filtered_apps.is_empty() {
        let emp = Rect::new(full.x + 16.0, y, grid_w, 58.0);
        fill_rrect(surf, emp, 12.0, pal.card_bg);
        draw_text_center(surf, gpu, "Press Enter to run command", emp, font, 11.2, 500, pal.text_muted);
        y += 66.0;
    } else {
        let rows = (filtered_apps.len() + 3) / 4;
        for (i, (cmd, lbl)) in filtered_apps.iter().enumerate() {
            let col = i % 4;
            let row = i / 4;
            let tr = Rect::new(full.x + 16.0 + col as f32 * (tw + gap), y + row as f32 * (th + gap), tw, th);
            let hov = hover_pt.map(|(hx, hy)| tr.contains(hx, hy)).unwrap_or(false);
            fill_rrect(surf, tr, 13.0, if hov { pal.chip_bg } else { pal.card_bg });
            stroke_rrect(surf, tr, 13.0, if hov { pal.accent.with_alpha(0.6) } else { pal.rim_stroke }, 0.9);

            let ic_sz = 30.0;
            let ic_r = Rect::new(tr.x + (tr.w - ic_sz) * 0.5, tr.y + 11.0, ic_sz, ic_sz);
            let mut drew_real = false;
            if let Some(ic_data) = crate::integrations::app_icons::get_cached_app_icon(cmd, None) {
                if let Some(bmp) = surf.get_or_upload_arc_icon(&ic_data) {
                    draw_rounded_bitmap(gpu, surf, &bmp, ic_r, 7.5);
                    drew_real = true;
                }
            }
            if !drew_real {
                let (ic, bg, fg) = taskbar_app_style(cmd);
                fill_rrect(surf, ic_r, 8.5, bg);
                draw_icon(gpu, surf, ic, Rect::new(ic_r.x + 6.5, ic_r.y + 6.5, 17.0, 17.0), fg, 1.7);
            }
            draw_text_center(surf, gpu, lbl, Rect::new(tr.x + 4.0, tr.y + 47.0, tr.w - 8.0, 18.0), font, 10.6, 550, pal.text_primary);
            hits.push((tr, StartMenuHit::LaunchApp(cmd.clone())));
        }
        y += rows as f32 * (th + gap) + 6.0;
    }

    // 3. Running Windows (when searching) OR Quick Actions Strip!
    draw_text_left(
        surf,
        gpu,
        if q.is_empty() { "QUICK ACTIONS" } else { "OPEN WINDOWS" },
        Rect::new(full.x + 18.0, y, 140.0, 15.0),
        "GeistMono",
        9.4,
        650,
        pal.text_muted,
    );
    y += 20.0;

    if !q.is_empty() {
        let matching_wins: Vec<&crate::core::state::TaskbarWindowInfo> = st
            .open_windows
            .iter()
            .filter(|w| {
                w.title.to_ascii_lowercase().contains(&q)
                    || w.process_name.to_ascii_lowercase().contains(&q)
            })
            .take(3)
            .collect();
        for (i, w) in matching_wins.iter().enumerate() {
            let wr = Rect::new(full.x + 16.0, y + i as f32 * 34.0, grid_w, 30.0);
            let hov = hover_pt.map(|(hx, hy)| wr.contains(hx, hy)).unwrap_or(false);
            fill_rrect(surf, wr, 9.0, if hov { pal.chip_bg } else { pal.card_bg });
            draw_text_left(surf, gpu, &w.title, Rect::new(wr.x + 10.0, wr.y, wr.w - 20.0, wr.h), font, 10.8, 550, pal.text_primary);
            hits.push((wr, StartMenuHit::FocusWindow(w.hwnd)));
        }
    } else {
        let actions: [(&str, Icon, StartMenuHit); 3] = [
            ("WinDock", Icon::Settings, StartMenuHit::OpenSettings),
            ("Win Settings", Icon::Sliders, StartMenuHit::OpenWinSettings),
            ("Dictate Mic", Icon::Mic, StartMenuHit::StartDictation),
        ];
        let aw = (grid_w - 16.0) / 3.0;
        for (i, (lbl, ic, act)) in actions.into_iter().enumerate() {
            let ar = Rect::new(full.x + 16.0 + i as f32 * (aw + 8.0), y, aw, 36.0);
            let hov = hover_pt.map(|(hx, hy)| ar.contains(hx, hy)).unwrap_or(false);
            fill_rrect(surf, ar, 11.0, if hov { pal.chip_bg } else { pal.card_bg });
            stroke_rrect(surf, ar, 11.0, if hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, 0.9);
            draw_icon(gpu, surf, ic, Rect::new(ar.x + 10.0, ar.y + 10.5, 15.0, 15.0), pal.accent_text, 1.6);
            draw_text_left(surf, gpu, lbl, Rect::new(ar.x + 30.0, ar.y, ar.w - 34.0, ar.h), font, 10.6, 600, pal.text_primary);
            hits.push((ar, act));
        }
    }

    // 4. Clean WinDock Footer Bar (User Badge left + Circular Power Controls right!)
    let foot_y = full.y + full.h - 54.0;
    draw_line(surf, full.x + 16.0, foot_y, full.x + full.w - 16.0, foot_y, pal.rim_stroke, 1.0);

    let user = std::env::var("USERNAME").unwrap_or_else(|_| "User".into());
    let av_r = Rect::new(full.x + 16.0, foot_y + 11.0, 32.0, 32.0);
    fill_rrect(surf, av_r, 16.0, pal.accent.with_alpha(0.22));
    stroke_rrect(surf, av_r, 16.0, pal.accent.with_alpha(0.65), 1.0);
    let init = user.chars().next().unwrap_or('U').to_ascii_uppercase().to_string();
    draw_text_center(surf, gpu, &init, av_r, font, 13.0, 700, pal.accent_text);
    draw_text_left(surf, gpu, &user, Rect::new(av_r.x + 42.0, foot_y + 11.0, 140.0, 32.0), font, 12.2, 600, pal.text_primary);

    let pbtns: [(Icon, StartMenuHit, bool); 4] = [
        (Icon::Lock, StartMenuHit::PowerLock, false),
        (Icon::Moon, StartMenuHit::PowerSleep, false),
        (Icon::Refresh, StartMenuHit::PowerRestart, false),
        (Icon::Power, StartMenuHit::PowerShutdown, true),
    ];
    for (i, (ic, act, is_danger)) in pbtns.into_iter().enumerate() {
        let bx = full.x + full.w - 16.0 - (4 - i) as f32 * 36.0 + 4.0;
        let br = Rect::new(bx, foot_y + 11.0, 30.0, 30.0);
        let hov = hover_pt.map(|(hx, hy)| br.contains(hx, hy)).unwrap_or(false);
        let bg = if hov && is_danger {
            crate::core::theme::COLOR_RED.with_alpha(0.28)
        } else if hov {
            pal.chip_bg
        } else {
            pal.card_bg
        };
        let fg = if is_danger && hov {
            crate::core::theme::COLOR_RED
        } else {
            pal.text_primary
        };
        fill_rrect(surf, br, 15.0, bg);
        stroke_rrect(surf, br, 15.0, if hov { pal.rim_stroke } else { pal.rim_stroke.with_alpha(0.55) }, 0.9);
        draw_icon(gpu, surf, ic, Rect::new(br.x + 7.5, br.y + 7.5, 15.0, 15.0), fg, 1.65);
        hits.push((br, act));
    }

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
    hits
}

/* ==================== 6. FLOATING LIQUID GLASS VOICE DICTATION MIC PILL ==================== */
pub const DICTATION_W: u32 = 196;
pub const DICTATION_H: u32 = 54;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictationHit {
    Toggle,
    Cancel,
}

pub fn render_dictation_pill_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    pill_w: f32,
    hovered: bool,
    time_sec: f32,
) -> (Rect, Vec<(Rect, DictationHit)>) {
    let mut hits = Vec::new();
    let pal = resolve_palette(
        st.settings.surface,
        st.settings.accent,
        st.windows_accent,
        st.settings.effective_higher_contrast(),
    );
    let font = st.settings.font.as_str();

    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    let h = 44.0;
    let w = pill_w.clamp(44.0, DICTATION_W as f32 - 8.0);
    // Anchor right-aligned inside the 196px canvas so it expands smoothly leftward without jumping!
    let px = (DICTATION_W as f32 - 4.0 - w).max(4.0);
    let py = (DICTATION_H as f32 - h) * 0.5;
    let pill = Rect::new(px, py, w, h);

    let rec = st.dictation.recording;
    let tx = st.dictation.transcribing;
    let active = rec || tx;

    // Subtle glow rim when listening or hovered
    if rec {
        let pulse = 0.25 + 0.22 * (time_sec * 5.0).sin().abs();
        fill_rrect(surf, Rect::new(pill.x - 2.5, pill.y - 2.5, pill.w + 5.0, pill.h + 5.0), 24.5, crate::core::theme::COLOR_RED.with_alpha(pulse));
    } else if hovered || tx {
        fill_rrect(surf, Rect::new(pill.x - 2.0, pill.y - 2.0, pill.w + 4.0, pill.h + 4.0), 24.0, pal.accent.with_alpha(0.22));
    }

    fill_rrect(surf, pill, 22.0, pal.surface_bg.with_alpha(0.95));
    stroke_rrect(
        surf,
        pill,
        22.0,
        if rec {
            crate::core::theme::COLOR_RED.with_alpha(0.85)
        } else if hovered || tx {
            pal.accent.with_alpha(0.8)
        } else {
            pal.rim_stroke
        },
        if active || hovered { 1.35 } else { 1.0 },
    );

    if w < 72.0 {
        // Clean compact 44x44 floating Voice Dictation icon!
        let ic_col = if rec {
            crate::core::theme::COLOR_RED
        } else if hovered {
            pal.accent_text
        } else {
            pal.text_primary
        };
        draw_icon(
            gpu,
            surf,
            Icon::Mic,
            Rect::new(pill.x + (pill.w - 19.0) * 0.5, pill.y + (pill.h - 19.0) * 0.5, 19.0, 19.0),
            ic_col,
            1.8,
        );
        hits.push((pill, DictationHit::Toggle));
    } else if rec {
        // Expanded Listening Pill: [Cancel X] [Live Waveform Bars] [Red Stop/Send Mic]
        let cancel_r = Rect::new(pill.x + 8.0, pill.y + 8.0, 28.0, 28.0);
        fill_rrect(surf, cancel_r, 14.0, pal.chip_bg);
        draw_icon(gpu, surf, Icon::Close, Rect::new(cancel_r.x + 7.5, cancel_r.y + 7.5, 13.0, 13.0), pal.text_secondary, 1.65);
        hits.push((cancel_r, DictationHit::Cancel));

        // 8 Live audio waveform bars!
        let mut bx = cancel_r.x + cancel_r.w + 10.0;
        for &bar in &st.dictation.bars {
            let bh = (bar * 22.0).clamp(4.0, 22.0);
            fill_rrect(surf, Rect::new(bx, pill.y + (pill.h - bh) * 0.5, 3.5, bh), 1.75, pal.accent);
            bx += 6.8;
        }

        // Right circular red Stop button (stops & types immediately!)
        let stop_r = Rect::new(pill.x + pill.w - 38.0, pill.y + 6.0, 32.0, 32.0);
        fill_rrect(surf, stop_r, 16.0, crate::core::theme::COLOR_RED);
        fill_rrect(surf, Rect::new(stop_r.x + 11.0, stop_r.y + 11.0, 10.0, 10.0), 2.5, Rgba::rgb(255, 255, 255));
        hits.push((stop_r, DictationHit::Toggle));
        hits.push((pill, DictationHit::Toggle));
    } else {
        // Transcribing shimmer state
        for i in 0..3 {
            let bounce = (time_sec * 6.0 + i as f32 * 0.9).sin() * 3.0;
            fill_circle(surf, pill.x + 18.0 + i as f32 * 9.0, pill.y + 22.0 + bounce, 2.8, pal.accent);
        }
        draw_text_left(surf, gpu, "Typing…", Rect::new(pill.x + 48.0, pill.y, pill.w - 56.0, pill.h), font, 11.4, 600, pal.text_primary);
        hits.push((pill, DictationHit::Toggle));
    }

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
    (pill, hits)
}

/* ==================== 4. FLOATING STREAM CHAT DRAWER ==================== */
pub const CHAT_W: u32 = 320;
pub const CHAT_H: u32 = 380;

pub fn render_chat_drawer_frame(gpu: &GpuCore, surf: &mut WindowSurface, st: &AppState) {
    let font = st.settings.font.as_str();
    let alpha = (st.settings.chat_opacity as f32 / 100.0).clamp(0.0, 1.0);
    let bg_base = parse_hex_color(&st.settings.chat_background).unwrap_or_else(|| Rgba::rgb(11, 11, 12));
    let txt_col = parse_hex_color(&st.settings.chat_text_color).unwrap_or_else(|| Rgba::rgb(245, 245, 247));
    let fs = st.settings.chat_text_size.clamp(10.0, 22.0);
    let row_h = (fs * 1.9).clamp(22.0, 38.0);
    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    let full = Rect::new(4.0, 4.0, CHAT_W as f32 - 8.0, CHAT_H as f32 - 8.0);
    if alpha > 0.02 {
        fill_rrect(surf, full, 14.0, bg_base.with_alpha(alpha));
        stroke_rrect(surf, full, 14.0, Rgba::from_u8(255, 255, 255, 26), 1.0);
    }

    draw_text_left(surf, gpu, &format!("Stream Chat · {}", st.chat_status), Rect::new(16.0, 12.0, full.w - 24.0, 20.0), font, 11.5, 650, Rgba::hex(0x9146ff));

    if st.chat_messages.is_empty() {
        draw_text_center(surf, gpu, "Waiting for live chat messages…", full, font, 11.5, 500, Rgba::rgb(180, 180, 190));
    } else {
        let max_rows = ((CHAT_H as f32 - 52.0) / row_h).floor().max(1.0) as usize;
        for (i, msg) in st.chat_messages.iter().take(max_rows).enumerate() {
            let y = 40.0 + i as f32 * row_h;
            // Subtle dark outline shadow so opacity=0 remains readable over games!
            draw_text_left(surf, gpu, &msg.author, Rect::new(17.0, y + 1.0, 96.0, row_h), font, fs * 0.88, 700, Rgba::from_u8(0, 0, 0, 200));
            draw_text_left(surf, gpu, &msg.author, Rect::new(16.0, y, 96.0, row_h), font, fs * 0.88, 700, msg.color);
            draw_text_left(surf, gpu, &msg.text, Rect::new(115.0, y + 1.0, full.w - 124.0, row_h), font, fs * 0.88, 500, Rgba::from_u8(0, 0, 0, 200));
            draw_text_left(surf, gpu, &msg.text, Rect::new(114.0, y, full.w - 124.0, row_h), font, fs * 0.88, 500, txt_col);
        }
    }

    // Green live indicator dot
    fill_circle(surf, full.x + full.w - 14.0, 22.0, 4.0, COLOR_GREEN);

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
}

fn parse_hex_color(s: &str) -> Option<Rgba> {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() == 6 {
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some(Rgba::hex(v))
    } else {
        None
    }
}

fn parse_named_or_hex_color(s: &str, accent: Rgba) -> Rgba {
    match s.trim().to_ascii_lowercase().as_str() {
        "accent" => accent,
        "gold" | "yellow" => Rgba::hex(0xffd60a),
        "pink" | "sakura" => Rgba::hex(0xff8fb1),
        "mint" | "green" => Rgba::hex(0x30d158),
        "sky" | "blue" => Rgba::hex(0x64d2ff),
        other => parse_hex_color(other).unwrap_or_else(|| Rgba::rgb(255, 255, 255)),
    }
}

/* ==================== 7. SILKY 120 FPS GPU-RENDERED LIQUID GLASS CONTEXT MENUS & TRAY FLYOUT ==================== */
pub const CTXMENU_MAX_W: u32 = 304;
pub const CTXMENU_MAX_H: u32 = 548;

#[derive(Debug, Clone)]
pub enum ContextMenuMode {
    WinDockOptions,
    TrayOverflow,
    TrayAppMenu {
        hwnd: isize,
        proc_name: String,
        exe_path: String,
        label: String,
        is_pinned: bool,
    },
    StartPowerMenu,
    TaskbarMenu,
    TaskbarApp {
        hwnd: isize,
        all_hwnds: Vec<isize>,
        proc_name: String,
        exe_path: String,
        target: String,
        label: String,
        is_running: bool,
        is_pinned: bool,
    },
    DesktopWidget {
        widget_idx: usize,
        kind: WidgetKind,
        locked: bool,
        scale: f32,
    },
}

#[derive(Debug, Clone)]
pub enum ContextMenuAction {
    // WinDock Options
    ToggleIsland,
    ToggleShape,
    SetSurface(crate::core::config::SurfaceLook),
    ToggleTaskbar,
    ToggleGameStrip,
    ToggleAltTab,
    ToggleDictation,
    ToggleDayClock,
    ToggleChat,
    TakeScreenshot,
    PickColor,
    #[allow(dead_code)]
    StartTour,
    CheckForUpdates,
    InstallUpdate,
    OpenSettings,
    Quit,
    // System Tray Flyout & Tray App Right-Click
    TrayOpenApp { hwnd: isize, exe_path: String, proc_name: String, label: String },
    TrayOpenWinDockOptions,
    RevealPath(String),
    QuitProcess { proc_name: String, hwnd: isize },
    // Start Power Menu & Taskbar Menu
    ShellOpen(String),
    ToggleTaskbarAutoHide,
    ToggleAllTrayIcons,
    ToggleHideWinTaskbar,
    PowerLock,
    PowerSleep,
    PowerRestart,
    PowerShutdown,
    // Taskbar App Right-Click
    TaskbarFocus(isize),
    TaskbarNew(String),
    TaskbarTogglePin { proc_name: String, exe_path: String, target: String, is_running: bool },
    TaskbarClose(isize),
    TaskbarCloseAll(Vec<isize>),
    // Desktop Widget Right-Click
    WidgetCycleStyle,
    WidgetScale(usize, f32),
    WidgetToggleLock,
    WidgetRemove(usize),
}

impl ContextMenuAction {
    /// Returns true if clicking this item should keep the menu open for rapid toggling/live preview!
    pub fn keep_open(&self) -> bool {
        matches!(
            self,
            Self::SetSurface(_)
                | Self::ToggleShape
                | Self::ToggleTaskbar
                | Self::ToggleGameStrip
                | Self::ToggleDictation
                | Self::ToggleDayClock
                | Self::ToggleChat
                | Self::CheckForUpdates
                | Self::ToggleTaskbarAutoHide
                | Self::ToggleAllTrayIcons
                | Self::ToggleHideWinTaskbar
                | Self::WidgetCycleStyle
                | Self::WidgetScale(_, _)
                | Self::WidgetToggleLock
        )
    }
}

pub fn context_menu_logical_size(mode: &ContextMenuMode, st: &AppState) -> (u32, u32) {
    match mode {
        ContextMenuMode::WinDockOptions => (296, 518),
        ContextMenuMode::TrayOverflow => {
            let count = st.tray_apps.len().max(1).min(16);
            let rows = ((count + 3) / 4).max(1) as u32;
            (284, (78 + rows * 68 + 26).min(CTXMENU_MAX_H))
        }
        ContextMenuMode::TrayAppMenu { exe_path, .. } => {
            (248, if exe_path.is_empty() { 202 } else { 236 })
        }
        ContextMenuMode::StartPowerMenu => (248, 396),
        ContextMenuMode::TaskbarMenu => (268, 326),
        ContextMenuMode::TaskbarApp { is_running, all_hwnds, .. } => {
            if !*is_running {
                (244, 132)
            } else if all_hwnds.len() > 1 {
                (248, 230)
            } else {
                (244, 196)
            }
        }
        ContextMenuMode::DesktopWidget { kind, .. } => {
            (248, if *kind == WidgetKind::DayClock { 202 } else { 170 })
        }
    }
}

fn draw_mini_toggle(surf: &WindowSurface, x: f32, y: f32, on: bool, accent: Rgba) {
    let w = 28.0;
    let h = 16.0;
    let track = Rect::new(x, y, w, h);
    fill_rrect(surf, track, 8.0, if on { accent } else { Rgba::from_u8(255, 255, 255, 34) });
    let kx = if on { x + w - 13.5 } else { x + 2.5 };
    fill_circle(surf, kx + 5.5, y + 8.0, 5.5, Rgba::rgb(255, 255, 255));
}

pub fn render_context_menu_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    mode: &ContextMenuMode,
    hover_pt: Option<(f32, f32)>,
) -> Vec<(Rect, ContextMenuAction)> {
    let mut hits = Vec::new();
    let pal = resolve_palette(
        st.settings.surface,
        st.settings.accent,
        st.windows_accent,
        st.settings.effective_higher_contrast(),
    );
    let font = st.settings.font.as_str();
    let (lw, lh) = context_menu_logical_size(mode, st);

    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    let card = Rect::new(4.0, 4.0, lw as f32 - 8.0, lh as f32 - 8.0);
    // Crisp obsidian/Liquid Glass floating panel with subtle top highlight rim
    fill_rrect(surf, card, 16.0, pal.surface_bg.with_alpha(0.97));
    stroke_rrect(surf, card, 16.0, pal.rim_stroke, 1.0);
    draw_line(
        surf,
        card.x + 18.0,
        card.y + 1.0,
        card.x + card.w - 18.0,
        card.y + 1.0,
        Rgba::from_u8(255, 255, 255, 42),
        1.0,
    );

    match mode {
        ContextMenuMode::WinDockOptions => {
            let mut y = card.y + 10.0;
            // 1. Brand Header (WinDock badge + title + live RAM footprint pill)
            draw_windock_tray_badge(gpu, surf, Rect::new(card.x + 12.0, y + 3.0, 22.0, 22.0), pal.accent, false);
            draw_text_left(surf, gpu, "WinDock", Rect::new(card.x + 42.0, y + 2.0, 120.0, 24.0), font, 12.6, 700, pal.text_primary);
            let mem_txt = format!("{:.0} MB", st.telemetry.process_mem_mb.max(1.0));
            let badge_r = Rect::new(card.x + card.w - 64.0, y + 5.0, 52.0, 18.0);
            fill_rrect(surf, badge_r, 9.0, pal.chip_bg);
            draw_text_center(surf, gpu, &mem_txt, badge_r, "GeistMono", 9.2, 600, pal.text_secondary);
            y += 32.0;

            // 2. Instant Surface Look Swatch Strip (ZERO slow cascading submenu!)
            draw_text_left(surf, gpu, "SURFACE LOOK", Rect::new(card.x + 14.0, y, 120.0, 14.0), "GeistMono", 8.8, 650, pal.text_muted);
            let cur_lbl = st.settings.surface.label();
            crate::render::canvas::draw_text_right(surf, gpu, cur_lbl, Rect::new(card.x + card.w - 134.0, y, 120.0, 14.0), font, 9.4, 550, pal.accent_text);
            y += 17.0;

            use crate::core::config::SurfaceLook;
            let swatches: [(SurfaceLook, Rgba, Rgba); 7] = [
                (SurfaceLook::Black, Rgba::rgb(12, 12, 14), Rgba::rgb(70, 70, 80)),
                (SurfaceLook::Glass, Rgba::rgb(38, 44, 58), Rgba::rgb(160, 195, 255)),
                (SurfaceLook::Acrylic, Rgba::rgb(68, 76, 94), Rgba::rgb(215, 225, 245)),
                (SurfaceLook::CandyGlass, Rgba::rgb(165, 118, 220), Rgba::rgb(255, 190, 230)),
                (SurfaceLook::Sakura, Rgba::rgb(235, 150, 185), Rgba::rgb(255, 225, 235)),
                (SurfaceLook::Lavender, Rgba::rgb(148, 126, 225), Rgba::rgb(220, 205, 255)),
                (SurfaceLook::White, Rgba::rgb(242, 242, 246), Rgba::rgb(190, 190, 200)),
            ];
            let sw_w = (card.w - 24.0 - 6.0 * 5.0) / 7.0;
            for (i, (look, fill, rim)) in swatches.into_iter().enumerate() {
                let sr = Rect::new(card.x + 12.0 + i as f32 * (sw_w + 5.0), y, sw_w, 22.0);
                let active = st.settings.surface == look;
                let hov = hover_pt.map(|(hx, hy)| sr.contains(hx, hy)).unwrap_or(false);
                fill_rrect(surf, sr, 7.0, fill);
                stroke_rrect(
                    surf,
                    sr,
                    7.0,
                    if active { pal.accent } else if hov { pal.text_primary } else { rim.with_alpha(0.6) },
                    if active { 2.0 } else { 1.0 },
                );
                if active {
                    fill_circle(surf, sr.x + sr.w * 0.5, sr.y + sr.h * 0.5, 2.8, if look == SurfaceLook::White { Rgba::rgb(20, 20, 24) } else { Rgba::rgb(255, 255, 255) });
                }
                hits.push((sr, ContextMenuAction::SetSurface(look)));
            }
            y += 30.0;
            draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
            y += 6.0;

            // Helper closure for crisp interactive menu rows
            enum RightBadge {
                None,
                Shortcut(String),
                Toggle(bool),
                NewBadge(String),
            }
            let upd_row = match st.updater.status {
                crate::core::state::UpdateStatus::Available => {
                    let v = st.updater.latest_version.as_deref().unwrap_or("new");
                    (Icon::Refresh, format!("Update to v{}", v), RightBadge::NewBadge("UPDATE".into()), ContextMenuAction::InstallUpdate)
                }
                crate::core::state::UpdateStatus::Downloading => (
                    Icon::Refresh,
                    format!("Downloading... {}%", st.updater.download_pct),
                    RightBadge::None,
                    ContextMenuAction::InstallUpdate,
                ),
                crate::core::state::UpdateStatus::Installing => (
                    Icon::Refresh,
                    "Installing update...".into(),
                    RightBadge::None,
                    ContextMenuAction::InstallUpdate,
                ),
                crate::core::state::UpdateStatus::Checking => (
                    Icon::Refresh,
                    "Checking for updates...".into(),
                    RightBadge::None,
                    ContextMenuAction::CheckForUpdates,
                ),
                crate::core::state::UpdateStatus::UpToDate => (
                    Icon::Refresh,
                    "Check for updates".into(),
                    RightBadge::Shortcut(format!("v{} ok", env!("CARGO_PKG_VERSION"))),
                    ContextMenuAction::CheckForUpdates,
                ),
                _ => (
                    Icon::Refresh,
                    "Check for updates".into(),
                    RightBadge::Shortcut(format!("v{}", env!("CARGO_PKG_VERSION"))),
                    ContextMenuAction::CheckForUpdates,
                ),
            };
            let rows: Vec<Option<(Icon, String, RightBadge, ContextMenuAction, bool)>> = vec![
                Some((Icon::Island, if st.expanded { "Close Island".into() } else { "Open Island".into() }, RightBadge::Shortcut("Ctrl+Alt+Space".into()), ContextMenuAction::ToggleIsland, false)),
                Some((Icon::Sparkles, if st.settings.shape == IslandShape::Notch { "Switch to Floating Pill".into() } else { "Switch to Top Notch".into() }, RightBadge::None, ContextMenuAction::ToggleShape, false)),
                None,
                Some((Icon::Taskbar, "WinDock Taskbar".into(), RightBadge::Toggle(st.settings.custom_taskbar), ContextMenuAction::ToggleTaskbar, false)),
                Some((Icon::Gamepad, "Game Strip Overlay".into(), RightBadge::Toggle(st.settings.game_strip_everywhere), ContextMenuAction::ToggleGameStrip, false)),
                Some((Icon::Panels, "3D Alt+Tab Switcher".into(), RightBadge::Toggle(st.settings.alt_tab_animation), ContextMenuAction::ToggleAltTab, false)),
                Some((Icon::Mic, "Voice Dictation Mic".into(), RightBadge::Toggle(st.settings.voice_dictation_pill), ContextMenuAction::ToggleDictation, false)),
                Some((Icon::Clock, "Desktop Day Clock".into(), RightBadge::Toggle(!st.settings.desktop_widgets.is_empty()), ContextMenuAction::ToggleDayClock, false)),
                Some((Icon::MessageSquare, "Stream Chat Drawer".into(), RightBadge::Toggle(st.settings.chat_overlay), ContextMenuAction::ToggleChat, false)),
                None,
                Some((Icon::Scissors, "Screenshot to Shelf".into(), RightBadge::Shortcut("Ctrl+Alt+S".into()), ContextMenuAction::TakeScreenshot, false)),
                Some((Icon::Pipette, "Colour Picker".into(), RightBadge::Shortcut("Ctrl+Alt+C".into()), ContextMenuAction::PickColor, false)),
                Some((upd_row.0, upd_row.1, upd_row.2, upd_row.3, false)),
                Some((Icon::Settings, "Settings…".into(), RightBadge::None, ContextMenuAction::OpenSettings, false)),
                None,
                Some((Icon::Power, "Quit WinDock".into(), RightBadge::None, ContextMenuAction::Quit, true)),
            ];

            for entry in rows {
                let Some((ic, lbl, right, act, is_danger)) = entry else {
                    y += 3.0;
                    draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
                    y += 4.0;
                    continue;
                };
                let is_update_avail = matches!(right, RightBadge::NewBadge(_));
                let rr = Rect::new(card.x + 8.0, y, card.w - 16.0, 28.0);
                let hov = hover_pt.map(|(hx, hy)| rr.contains(hx, hy)).unwrap_or(false);
                if hov || is_update_avail {
                    let hbg = if is_danger {
                        crate::core::theme::COLOR_RED.with_alpha(0.22)
                    } else if is_update_avail {
                        COLOR_GREEN.with_alpha(if hov { 0.28 } else { 0.16 })
                    } else {
                        pal.text_primary.with_alpha(0.11)
                    };
                    fill_rrect(surf, rr, 8.0, hbg);
                }
                let fg = if is_danger {
                    if hov { crate::core::theme::COLOR_RED } else { Rgba::hex(0xff6b6b) }
                } else if is_update_avail {
                    COLOR_GREEN
                } else {
                    pal.text_primary
                };
                let ic_col = if is_danger || is_update_avail {
                    fg
                } else if hov {
                    pal.accent_text
                } else {
                    pal.text_secondary
                };
                draw_icon(gpu, surf, ic, Rect::new(rr.x + 9.0, rr.y + 7.0, 14.0, 14.0), ic_col, 1.6);
                draw_text_left(surf, gpu, &lbl, Rect::new(rr.x + 30.0, rr.y, rr.w - 110.0, rr.h), font, 11.4, if hov || is_update_avail { 650 } else { 520 }, fg);
                match right {
                    RightBadge::None => {}
                    RightBadge::Shortcut(ref sc) => {
                        draw_text_center(surf, gpu, sc, Rect::new(rr.x + rr.w - 92.0, rr.y, 86.0, rr.h), "GeistMono", 8.8, 500, pal.text_muted);
                    }
                    RightBadge::Toggle(on) => {
                        draw_mini_toggle(surf, rr.x + rr.w - 36.0, rr.y + 6.0, on, pal.accent);
                    }
                    RightBadge::NewBadge(ref txt) => {
                        let br = Rect::new(rr.x + rr.w - 58.0, rr.y + 5.0, 50.0, 18.0);
                        fill_rrect(surf, br, 9.0, COLOR_GREEN);
                        draw_text_center(surf, gpu, txt, br, "GeistMono", 8.5, 750, Rgba::hex(0x0b0b0c));
                    }
                }
                hits.push((rr, act));
                y += 29.0;
            }
        }

        ContextMenuMode::TrayOverflow => {
            // Sleek Windows 11-style WinDock Liquid Glass System Tray Popover Grid!
            draw_text_left(surf, gpu, "SYSTEM TRAY", Rect::new(card.x + 14.0, card.y + 11.0, 130.0, 16.0), "GeistMono", 9.4, 700, pal.text_muted);
            let cnt = format!("{} active", st.tray_apps.len().max(1));
            let pill = Rect::new(card.x + card.w - 72.0, card.y + 10.0, 58.0, 18.0);
            fill_rrect(surf, pill, 9.0, pal.chip_bg);
            draw_text_center(surf, gpu, &cnt, pill, "GeistMono", 9.0, 600, pal.accent_text);
            draw_line(surf, card.x + 12.0, card.y + 34.0, card.x + card.w - 12.0, card.y + 34.0, pal.rim_stroke, 1.0);

            let cols = 4usize;
            let pad = 12.0;
            let gap = 6.0;
            let cell_w = (card.w - pad * 2.0 - gap * (cols as f32 - 1.0)) / cols as f32;
            let cell_h = 62.0;
            let start_y = card.y + 42.0;

            let list: Vec<crate::core::state::TrayAppInfo> = if st.tray_apps.is_empty() {
                vec![crate::core::state::TrayAppInfo {
                    id: "windock".into(),
                    label: "WinDock".into(),
                    proc_name: "windock.exe".into(),
                    exe_path: String::new(),
                    hwnd: 0,
                    icon_rgba: None,
                    is_windock: true,
                    promoted: true,
                }]
            } else {
                st.tray_apps.iter().take(16).cloned().collect()
            };

            for (i, tapp) in list.iter().enumerate() {
                let col = i % cols;
                let row = i / cols;
                let tr = Rect::new(
                    card.x + pad + col as f32 * (cell_w + gap),
                    start_y + row as f32 * (cell_h + gap),
                    cell_w,
                    cell_h,
                );
                let hov = hover_pt.map(|(hx, hy)| tr.contains(hx, hy)).unwrap_or(false);
                fill_rrect(surf, tr, 11.0, if hov { pal.chip_bg } else { pal.card_bg });
                if hov {
                    stroke_rrect(surf, tr, 11.0, pal.accent.with_alpha(0.55), 0.9);
                }

                let ic_r = Rect::new(tr.x + (tr.w - 26.0) * 0.5, tr.y + 9.0, 26.0, 26.0);
                if tapp.is_windock {
                    draw_windock_tray_badge(gpu, surf, ic_r, pal.accent, hov);
                } else {
                    let mut drew = false;
                    if let Some(ref ic_data) = tapp.icon_rgba {
                        if let Some(bmp) = surf.get_or_upload_arc_icon(ic_data) {
                            draw_rounded_bitmap(gpu, surf, &bmp, ic_r, 6.0);
                            drew = true;
                        }
                    }
                    if !drew {
                        let (ic, bg, fg) = taskbar_app_style(&tapp.proc_name);
                        fill_rrect(surf, ic_r, 7.0, bg);
                        draw_icon(gpu, surf, ic, Rect::new(ic_r.x + 5.5, ic_r.y + 5.5, 15.0, 15.0), fg, 1.6);
                    }
                }
                let short_lbl: String = tapp.label.chars().take(10).collect();
                draw_text_center(surf, gpu, &short_lbl, Rect::new(tr.x + 2.0, tr.y + 40.0, tr.w - 4.0, 16.0), font, 9.4, 550, pal.text_primary);

                let act = if tapp.is_windock {
                    ContextMenuAction::TrayOpenWinDockOptions
                } else {
                    ContextMenuAction::TrayOpenApp {
                        hwnd: tapp.hwnd,
                        exe_path: tapp.exe_path.clone(),
                        proc_name: tapp.proc_name.clone(),
                        label: tapp.label.clone(),
                    }
                };
                hits.push((tr, act));
            }

            draw_text_center(
                surf,
                gpu,
                "Click open · Right-click for app menu",
                Rect::new(card.x + 8.0, card.y + card.h - 24.0, card.w - 16.0, 18.0),
                font,
                8.8,
                480,
                pal.text_muted,
            );
        }

        ContextMenuMode::TrayAppMenu { hwnd, proc_name, exe_path, label, is_pinned } => {
            let mut y = card.y + 10.0;
            let short_lbl: String = label.chars().take(24).collect();
            draw_text_left(surf, gpu, &short_lbl, Rect::new(card.x + 14.0, y, card.w - 28.0, 20.0), font, 12.0, 700, pal.text_primary);
            y += 24.0;
            draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
            y += 6.0;

            let mut rows: Vec<Option<(Icon, String, ContextMenuAction, bool)>> = vec![
                Some((
                    Icon::ExternalLink,
                    format!("Open {}", short_lbl),
                    ContextMenuAction::TrayOpenApp {
                        hwnd: *hwnd,
                        exe_path: exe_path.clone(),
                        proc_name: proc_name.clone(),
                        label: label.clone(),
                    },
                    false,
                )),
            ];
            if !exe_path.is_empty() {
                rows.push(Some((
                    Icon::Folder,
                    "Open file location".into(),
                    ContextMenuAction::RevealPath(exe_path.clone()),
                    false,
                )));
            }
            rows.push(Some((
                Icon::Pin,
                if *is_pinned { "Unpin from taskbar".into() } else { "Pin to taskbar".into() },
                ContextMenuAction::TaskbarTogglePin {
                    proc_name: proc_name.clone(),
                    exe_path: exe_path.clone(),
                    target: String::new(),
                    is_running: true,
                },
                false,
            )));
            rows.push(Some((
                Icon::Close,
                "Quit process".into(),
                ContextMenuAction::QuitProcess { proc_name: proc_name.clone(), hwnd: *hwnd },
                true,
            )));
            rows.push(None);
            rows.push(Some((
                Icon::Settings,
                "WinDock Options".into(),
                ContextMenuAction::TrayOpenWinDockOptions,
                false,
            )));

            for entry in rows {
                let Some((ic, lbl, act, is_danger)) = entry else {
                    y += 3.0;
                    draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
                    y += 4.0;
                    continue;
                };
                let rr = Rect::new(card.x + 8.0, y, card.w - 16.0, 31.0);
                let hov = hover_pt.map(|(hx, hy)| rr.contains(hx, hy)).unwrap_or(false);
                if hov {
                    fill_rrect(surf, rr, 9.0, if is_danger { crate::core::theme::COLOR_RED.with_alpha(0.22) } else { pal.text_primary.with_alpha(0.11) });
                }
                let fg = if is_danger { crate::core::theme::COLOR_RED } else { pal.text_primary };
                draw_icon(gpu, surf, ic, Rect::new(rr.x + 10.0, rr.y + 8.5, 14.0, 14.0), if is_danger { fg } else { pal.text_secondary }, 1.6);
                draw_text_left(surf, gpu, &lbl, Rect::new(rr.x + 32.0, rr.y, rr.w - 40.0, rr.h), font, 11.4, 550, fg);
                hits.push((rr, act));
                y += 33.0;
            }
        }

        ContextMenuMode::StartPowerMenu => {
            let mut y = card.y + 10.0;
            draw_text_left(surf, gpu, "POWER USER MENU", Rect::new(card.x + 14.0, y, card.w - 28.0, 18.0), "GeistMono", 9.4, 700, pal.text_muted);
            y += 22.0;
            draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
            y += 6.0;

            let rows: Vec<Option<(Icon, &str, ContextMenuAction, bool)>> = vec![
                Some((Icon::Terminal, "Terminal", ContextMenuAction::ShellOpen("wt".into()), false)),
                Some((Icon::Gauge, "Task Manager", ContextMenuAction::ShellOpen("taskmgr".into()), false)),
                Some((Icon::Folder, "File Explorer", ContextMenuAction::ShellOpen("explorer".into()), false)),
                Some((Icon::Sliders, "Windows Settings", ContextMenuAction::ShellOpen("ms-settings:".into()), false)),
                Some((Icon::Cpu, "Device Manager", ContextMenuAction::ShellOpen("devmgmt.msc".into()), false)),
                Some((Icon::Zap, "Run...", ContextMenuAction::ShellOpen("shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}".into()), false)),
                None,
                Some((Icon::Settings, "WinDock Settings", ContextMenuAction::OpenSettings, false)),
                None,
                Some((Icon::Lock, "Lock PC", ContextMenuAction::PowerLock, false)),
                Some((Icon::Moon, "Sleep", ContextMenuAction::PowerSleep, false)),
                Some((Icon::Refresh, "Restart", ContextMenuAction::PowerRestart, false)),
                Some((Icon::Power, "Shut down", ContextMenuAction::PowerShutdown, true)),
            ];
            for entry in rows {
                let Some((ic, lbl, act, is_danger)) = entry else {
                    y += 3.0;
                    draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
                    y += 4.0;
                    continue;
                };
                let rr = Rect::new(card.x + 8.0, y, card.w - 16.0, 27.0);
                let hov = hover_pt.map(|(hx, hy)| rr.contains(hx, hy)).unwrap_or(false);
                if hov {
                    fill_rrect(surf, rr, 8.0, if is_danger { crate::core::theme::COLOR_RED.with_alpha(0.22) } else { pal.text_primary.with_alpha(0.11) });
                }
                let fg = if is_danger { crate::core::theme::COLOR_RED } else { pal.text_primary };
                draw_icon(gpu, surf, ic, Rect::new(rr.x + 10.0, rr.y + 6.5, 14.0, 14.0), if is_danger { fg } else { pal.text_secondary }, 1.6);
                draw_text_left(surf, gpu, lbl, Rect::new(rr.x + 32.0, rr.y, rr.w - 40.0, rr.h), font, 11.4, 550, fg);
                hits.push((rr, act));
                y += 28.5;
            }
        }

        ContextMenuMode::TaskbarMenu => {
            let mut y = card.y + 10.0;
            draw_text_left(surf, gpu, "TASKBAR", Rect::new(card.x + 14.0, y, card.w - 28.0, 18.0), "GeistMono", 9.4, 700, pal.text_muted);
            y += 22.0;
            draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
            y += 6.0;

            let rows: Vec<Option<(Icon, &str, Option<bool>, ContextMenuAction)>> = vec![
                Some((Icon::Gauge, "Task Manager", None, ContextMenuAction::ShellOpen("taskmgr".into()))),
                Some((Icon::Sun, "Display Settings", None, ContextMenuAction::ShellOpen("ms-settings:display".into()))),
                Some((Icon::Volume2, "Sound Settings", None, ContextMenuAction::ShellOpen("ms-settings:sound".into()))),
                Some((Icon::Wifi, "Network & Wi-Fi", None, ContextMenuAction::ShellOpen("ms-settings:network-wifi".into()))),
                None,
                Some((Icon::Eye, "Auto-hide taskbar", Some(st.settings.taskbar_auto_hide), ContextMenuAction::ToggleTaskbarAutoHide)),
                Some((Icon::AppGrid, "Show all tray icons", Some(st.settings.taskbar_all_tray_icons), ContextMenuAction::ToggleAllTrayIcons)),
                Some((Icon::Taskbar, "Hide Windows taskbar", Some(st.settings.hide_windows_taskbar), ContextMenuAction::ToggleHideWinTaskbar)),
                None,
                Some((Icon::Settings, "WinDock Options...", None, ContextMenuAction::TrayOpenWinDockOptions)),
            ];
            for entry in rows {
                let Some((ic, lbl, tog, act)) = entry else {
                    y += 3.0;
                    draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
                    y += 4.0;
                    continue;
                };
                let rr = Rect::new(card.x + 8.0, y, card.w - 16.0, 29.0);
                let hov = hover_pt.map(|(hx, hy)| rr.contains(hx, hy)).unwrap_or(false);
                if hov {
                    fill_rrect(surf, rr, 8.0, pal.text_primary.with_alpha(0.11));
                }
                draw_icon(gpu, surf, ic, Rect::new(rr.x + 10.0, rr.y + 7.5, 14.0, 14.0), if hov { pal.accent_text } else { pal.text_secondary }, 1.6);
                draw_text_left(surf, gpu, lbl, Rect::new(rr.x + 32.0, rr.y, rr.w - 76.0, rr.h), font, 11.4, 550, pal.text_primary);
                if let Some(on) = tog {
                    draw_mini_toggle(surf, rr.x + rr.w - 36.0, rr.y + 6.5, on, pal.accent);
                }
                hits.push((rr, act));
                y += 30.5;
            }
        }

        ContextMenuMode::TaskbarApp { hwnd, all_hwnds, proc_name, exe_path, target, label, is_running, is_pinned } => {
            let mut y = card.y + 10.0;
            let short_lbl: String = label.chars().take(24).collect();
            draw_text_left(surf, gpu, &short_lbl, Rect::new(card.x + 14.0, y, card.w - 28.0, 20.0), font, 12.0, 700, pal.text_primary);
            y += 24.0;
            draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
            y += 6.0;

            let launch_cmd = if !exe_path.is_empty() {
                exe_path.clone()
            } else if !target.is_empty() {
                target.clone()
            } else {
                proc_name.clone()
            };

            let mut rows: Vec<(Icon, String, ContextMenuAction, bool)> = Vec::new();
            if *is_running {
                rows.push((Icon::ExternalLink, "Switch to window".into(), ContextMenuAction::TaskbarFocus(*hwnd), false));
                rows.push((Icon::Plus, "Open new window".into(), ContextMenuAction::TaskbarNew(launch_cmd), false));
            } else {
                rows.push((Icon::ExternalLink, format!("Open {}", short_lbl), ContextMenuAction::TaskbarNew(launch_cmd), false));
            }
            rows.push((
                Icon::Pin,
                if *is_pinned { "Unpin from taskbar".into() } else { "Pin to taskbar".into() },
                ContextMenuAction::TaskbarTogglePin {
                    proc_name: proc_name.clone(),
                    exe_path: exe_path.clone(),
                    target: target.clone(),
                    is_running: *is_running,
                },
                false,
            ));
            if *is_running {
                rows.push((Icon::Close, "Close window".into(), ContextMenuAction::TaskbarClose(*hwnd), true));
                if all_hwnds.len() > 1 {
                    rows.push((
                        Icon::Trash,
                        format!("Close all {} windows", all_hwnds.len()),
                        ContextMenuAction::TaskbarCloseAll(all_hwnds.clone()),
                        true,
                    ));
                }
            }

            for (ic, lbl, act, is_danger) in rows {
                let rr = Rect::new(card.x + 8.0, y, card.w - 16.0, 32.0);
                let hov = hover_pt.map(|(hx, hy)| rr.contains(hx, hy)).unwrap_or(false);
                if hov {
                    fill_rrect(surf, rr, 9.0, if is_danger { crate::core::theme::COLOR_RED.with_alpha(0.22) } else { pal.text_primary.with_alpha(0.11) });
                }
                let fg = if is_danger { crate::core::theme::COLOR_RED } else { pal.text_primary };
                draw_icon(gpu, surf, ic, Rect::new(rr.x + 10.0, rr.y + 9.0, 14.0, 14.0), if is_danger { fg } else { pal.text_secondary }, 1.6);
                draw_text_left(surf, gpu, &lbl, Rect::new(rr.x + 32.0, rr.y, rr.w - 40.0, rr.h), font, 11.6, 550, fg);
                hits.push((rr, act));
                y += 35.0;
            }
        }

        ContextMenuMode::DesktopWidget { widget_idx, kind, locked, scale } => {
            let mut y = card.y + 10.0;
            draw_text_left(surf, gpu, kind.label(), Rect::new(card.x + 14.0, y, card.w - 28.0, 20.0), font, 12.0, 700, pal.text_primary);
            y += 24.0;
            draw_line(surf, card.x + 12.0, y, card.x + card.w - 12.0, y, pal.rim_stroke, 1.0);
            y += 8.0;

            // Inline Size Segmented Pills (85% / 100% / 120%)
            draw_text_left(surf, gpu, "SIZE", Rect::new(card.x + 14.0, y, 42.0, 24.0), "GeistMono", 9.0, 650, pal.text_muted);
            let sizes: [(&str, f32); 3] = [("85%", 0.85), ("100%", 1.0), ("120%", 1.2)];
            let sw = (card.w - 70.0) / 3.0;
            for (i, (slbl, sval)) in sizes.into_iter().enumerate() {
                let sr = Rect::new(card.x + 56.0 + i as f32 * (sw + 4.0), y, sw - 2.0, 24.0);
                let active = (*scale - sval).abs() < 0.05;
                let hov = hover_pt.map(|(hx, hy)| sr.contains(hx, hy)).unwrap_or(false);
                fill_rrect(surf, sr, 8.0, if active { pal.accent } else if hov { pal.chip_bg } else { pal.card_bg });
                draw_text_center(surf, gpu, slbl, sr, "GeistMono", 9.8, 650, if active { pal.on_accent } else { pal.text_primary });
                hits.push((sr, ContextMenuAction::WidgetScale(*widget_idx, sval)));
            }
            y += 32.0;

            let mut rows: Vec<(Icon, String, Option<bool>, ContextMenuAction, bool)> = Vec::new();
            if *kind == WidgetKind::DayClock {
                rows.push((Icon::Sparkles, "Next Day Clock style".into(), None, ContextMenuAction::WidgetCycleStyle, false));
            }
            rows.push((Icon::Lock, "Lock desktop widgets".into(), Some(*locked), ContextMenuAction::WidgetToggleLock, false));
            rows.push((Icon::Trash, "Remove from desktop".into(), None, ContextMenuAction::WidgetRemove(*widget_idx), true));

            for (ic, lbl, tog, act, is_danger) in rows {
                let rr = Rect::new(card.x + 8.0, y, card.w - 16.0, 30.0);
                let hov = hover_pt.map(|(hx, hy)| rr.contains(hx, hy)).unwrap_or(false);
                if hov {
                    fill_rrect(surf, rr, 9.0, if is_danger { crate::core::theme::COLOR_RED.with_alpha(0.22) } else { pal.text_primary.with_alpha(0.11) });
                }
                let fg = if is_danger { crate::core::theme::COLOR_RED } else { pal.text_primary };
                draw_icon(gpu, surf, ic, Rect::new(rr.x + 10.0, rr.y + 8.0, 14.0, 14.0), if is_danger { fg } else { pal.text_secondary }, 1.6);
                draw_text_left(surf, gpu, &lbl, Rect::new(rr.x + 32.0, rr.y, rr.w - 76.0, rr.h), font, 11.4, 550, fg);
                if let Some(on) = tog {
                    draw_mini_toggle(surf, rr.x + rr.w - 36.0, rr.y + 7.0, on, pal.accent);
                }
                hits.push((rr, act));
                y += 32.0;
            }
        }
    }

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
    hits
}

/* ==================== 8. INTERACTIVE MAGNIFYING LOUPE COLOUR PICKER ==================== */
pub const PICKER_W: u32 = 166;
pub const PICKER_H: u32 = 204;

pub fn render_color_picker_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    grid: &[u32; 121],
    r: u8,
    g: u8,
    b: u8,
) {
    let pal = resolve_palette(
        st.settings.surface,
        st.settings.accent,
        st.windows_accent,
        st.settings.effective_higher_contrast(),
    );
    let font = st.settings.font.as_str();
    let card = Rect::new(4.0, 4.0, PICKER_W as f32 - 8.0, PICKER_H as f32 - 8.0);

    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    // Outer ambient shadow & Liquid Glass shell
    fill_rrect(surf, Rect::new(card.x - 1.5, card.y + 1.5, card.w + 3.0, card.h + 3.0), 17.0, Rgba::from_u8(0, 0, 0, 120));
    fill_rrect(surf, card, 16.0, pal.surface_bg.with_alpha(0.96));
    stroke_rrect(surf, card, 16.0, pal.rim_stroke.with_alpha(0.95), 1.1);

    // 11x11 Magnified Pixel Grid (11x11 cells of 11.0 DIP = 121x121 DIP)
    let cell = 11.0f32;
    let gx = card.x + (card.w - cell * 11.0) * 0.5;
    let gy = card.y + 10.0;
    let grid_r = Rect::new(gx, gy, cell * 11.0, cell * 11.0);
    fill_rrect(surf, Rect::new(grid_r.x - 1.5, grid_r.y - 1.5, grid_r.w + 3.0, grid_r.h + 3.0), 10.0, Rgba::rgb(0, 0, 0));

    for row in 0..11 {
        for col in 0..11 {
            let px = grid[row * 11 + col];
            let pr = ((px >> 16) & 0xFF) as u8;
            let pg = ((px >> 8) & 0xFF) as u8;
            let pb = (px & 0xFF) as u8;
            let cr = Rect::new(gx + col as f32 * cell, gy + row as f32 * cell, cell, cell);
            fill_rrect(surf, cr, 0.0, Rgba::rgb(pr, pg, pb));
        }
    }

    // Subtle crisp pixel grid lines
    let grid_col = Rgba::from_u8(255, 255, 255, 26);
    for i in 1..11 {
        let lx = gx + i as f32 * cell;
        let ly = gy + i as f32 * cell;
        draw_line(surf, lx, gy, lx, gy + grid_r.h, grid_col, 0.6);
        draw_line(surf, gx, ly, gx + grid_r.w, ly, grid_col, 0.6);
    }
    stroke_rrect(surf, Rect::new(grid_r.x - 1.0, grid_r.y - 1.0, grid_r.w + 2.0, grid_r.h + 2.0), 8.0, pal.rim_stroke, 1.2);

    // High-contrast dual crosshair box around the center (5, 5) sampled pixel
    let center_r = Rect::new(gx + 5.0 * cell, gy + 5.0 * cell, cell, cell);
    stroke_rrect(surf, Rect::new(center_r.x - 1.5, center_r.y - 1.5, center_r.w + 3.0, center_r.h + 3.0), 2.5, Rgba::from_u8(0, 0, 0, 220), 2.0);
    stroke_rrect(surf, Rect::new(center_r.x - 0.5, center_r.y - 0.5, center_r.w + 1.0, center_r.h + 1.0), 2.0, Rgba::rgb(255, 255, 255), 1.4);

    // Live Swatch + HEX + RGB readout
    let info_y = gy + grid_r.h + 10.0;
    let sw_r = Rect::new(card.x + 12.0, info_y, 28.0, 28.0);
    fill_rrect(surf, sw_r, 8.0, Rgba::rgb(r, g, b));
    stroke_rrect(surf, sw_r, 8.0, Rgba::from_u8(255, 255, 255, 110), 1.1);

    let hex = format!("#{:02X}{:02X}{:02X}", r, g, b);
    draw_text_left(surf, gpu, &hex, Rect::new(sw_r.x + 36.0, info_y - 1.0, card.w - 56.0, 16.0), "GeistMono", 12.6, 700, pal.text_primary);
    let rgb_str = format!("rgb({}, {}, {})", r, g, b);
    draw_text_left(surf, gpu, &rgb_str, Rect::new(sw_r.x + 36.0, info_y + 15.0, card.w - 56.0, 13.0), "GeistMono", 9.0, 500, pal.text_secondary);

    draw_text_center(
        surf,
        gpu,
        "Click to pick · Esc cancel",
        Rect::new(card.x + 6.0, card.y + card.h - 21.0, card.w - 12.0, 15.0),
        font,
        9.2,
        550,
        pal.text_muted,
    );

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
}
