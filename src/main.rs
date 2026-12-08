#![windows_subsystem = "windows"]

mod core;
mod integrations;
mod render;
mod ui;
mod windows_extra;

use crate::core::config::{
    AppRule, AppRuleBehaviour, DesktopWidgetPlacement, IslandPosition, IslandShape,
    PillVisualizer, ReminderItem, Settings, SurfaceLook, TodoItem, WebPin,
    WidgetKind, HOTKEY_ACTIONS,
};
use crate::core::spring::{target_frame_ms, IslandSprings, SpringValue, SPRING_SNAPPY};
use crate::core::state::{
    now_epoch, register_ui_wake, AgentSession, AgentStatus, AppState, AudioDropdown,
    DictationTarget, HudKind, IslandMode, SharedState, ShelfFile, DIRTY_ALL, DIRTY_ALTTAB,
    DIRTY_CHAT, DIRTY_CTXMENU, DIRTY_DICTATION, DIRTY_ISLAND, DIRTY_SETTINGS, DIRTY_STARTMENU,
    DIRTY_TASKBAR, DIRTY_WIDGETS,
};
use crate::core::theme::{COLOR_AMBER, COLOR_GREEN, COLOR_YELLOW};
use crate::integrations::agents::{
    connect_agent, custom_agent_snippet, disconnect_agent, fire_custom_agent_test,
    send_terminal_escape, send_terminal_reply, spawn_agent_session_scanner,
};
use crate::integrations::ai_agent::{
    cancel_ai_agent, default_base_url_for_provider, default_model_for_provider,
    fetch_live_models_async, is_ai_agent_running, start_ai_agent_task,
};
use crate::integrations::dictation::{
    cancel_dictation, is_dictation_active, toggle_dictation,
};
use crate::integrations::media::{
    probe_image_dimensions_wic, send_media_command, spawn_media_integration, MediaCmd,
};
use crate::integrations::network_feeds::{spawn_network_feeds, trigger_feeds_refresh};
use crate::integrations::servers::{
    send_obs_command, spawn_folder_watcher, spawn_notify_endpoint, spawn_obs_and_chat,
    spawn_phone_deck_server,
};
use crate::integrations::system::{
    activate_tray_app, capture_alttab_previews_async, capture_screenshot_to_shelf, close_window,
    commit_picked_color, cycle_audio_output, cycle_or_toggle_app_windows, cycle_power_mode,
    focus_window, load_clipboard_history, minimize_all_windows, open_windows_start_menu,
    read_clipboard_files, read_clipboard_image_info, read_clipboard_text, read_windows_accent,
    record_clipboard_entry, record_clipboard_files, record_clipboard_image, reveal_in_explorer,
    sample_screen_grid, save_clipboard_history, set_display_brightness, set_master_volume,
    set_run_at_startup, set_windows_taskbar_visible, shell_open, spawn_system_monitor, system_lock,
    system_sleep, terminate_process_by_name, toggle_focus_or_minimize_window, toggle_master_mute,
    toggle_mic_mute, trigger_fast_hw_poll, trim_working_set, write_clipboard_text,
};
use crate::integrations::updater::{
    check_for_updates_async, install_update_async, register_update_quit, spawn_update_checker,
};
use crate::render::canvas::Rect;
use crate::render::dcomp::{GpuCore, WindowSurface};
use crate::render::glass_shader::LiquidGlassPipeline;
use crate::ui::island::{
    active_tab_center_x, compute_target_geometry, enabled_tabs, render_island_frame, FrameHits,
    UiAction, OVERLAY_H, OVERLAY_W,
};
use crate::ui::settings_win::{
    render_settings_frame, SettingsAction, SettingsPage, SettingsUiState, SliderId, TextFieldId,
    SETTINGS_H, SETTINGS_W,
};
use crate::windows_extra::companions::{
    add_tray_icon, context_menu_logical_size, create_tray_hicon, desktop_widget_logical_size,
    load_app_hicon,
    remove_tray_icon, render_alttab_frame, render_chat_drawer_frame, render_color_picker_frame,
    render_context_menu_frame, render_desktop_widget_frame, render_dictation_pill_frame,
    render_start_menu_frame, render_taskbar_frame, ContextMenuAction, ContextMenuMode,
    DictationHit, StartMenuHit, TaskbarHit, ALTTAB_H, ALTTAB_W, CHAT_H, CHAT_W,
    CMD_DW_CYCLE_STYLE, CMD_DW_REMOVE, CMD_DW_SCALE_100, CMD_DW_SCALE_120, CMD_DW_SCALE_80,
    CMD_DW_TOGGLE_LOCK, CMD_OPEN_SETTINGS, CMD_PICK_COLOR, CMD_QUIT, CMD_SCREENSHOT,
    CMD_START_LOCK, CMD_START_RESTART, CMD_START_SHUTDOWN, CMD_START_SLEEP, CMD_START_SLOT_BASE,
    CMD_SURFACE_BASE, CMD_TB_CLOSE, CMD_TB_FOCUS, CMD_TB_NEW, CMD_TB_PIN, CMD_TOGGLE_ALTTAB,
    CMD_TOGGLE_CHAT, CMD_TOGGLE_DAYCLOCK, CMD_TOGGLE_DICTATION, CMD_TOGGLE_GAMESTRIP,
    CMD_TOGGLE_ISLAND, CMD_TOGGLE_SHAPE, CMD_TOGGLE_TASKBAR, CMD_TOUR, CTXMENU_MAX_H,
    CTXMENU_MAX_W, DICTATION_H, DICTATION_W, PICKER_H, PICKER_W, STARTMENU_H, STARTMENU_W,
    TASKBAR_H, TASKBAR_W, WM_TRAY_ICON,
};
use crate::windows_extra::wallpaper::spawn_live_wallpaper_engine;
use std::cell::RefCell;
use std::io::Write;
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey,
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_CAPITAL, VK_CONTROL, VK_LMENU,
    VK_LWIN, VK_MENU, VK_NUMLOCK, VK_RMENU, VK_RWIN, VK_SCROLL, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetMessageW, GetSystemMetrics, GetWindowRect, KillTimer, LoadCursorW, PostQuitMessage,
    RegisterClassExW, SendMessageW, SetLayeredWindowAttributes, SetTimer, SetWindowDisplayAffinity,
    SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage, UnhookWindowsHookEx, CS_HREDRAW,
    CS_VREDRAW, HHOOK, HICON, HTCAPTION, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, IDC_CROSS,
    KBDLLHOOKSTRUCT, LWA_ALPHA, MSG, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE,
    SW_SHOW, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WH_KEYBOARD_LL, WM_ACTIVATE,
    WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_COMMAND, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DROPFILES, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_NCLBUTTONDOWN,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const TIMER_FRAME: usize = 1;
const TIMER_HOVER_OPEN: usize = 2;
const TIMER_HOVER_CLOSE: usize = 3;
const TIMER_BACKDROP: usize = 4;

const HK_BASE: i32 = 100;
const HK_EXTRA_GAMESTRIP: i32 = 200;
const HK_EXTRA_ALTTAB: i32 = 201;

const WM_LOCKKEY_HUD: u32 = WM_APP + 20;
const WM_ALTTAB_STEP: u32 = WM_APP + 21;
const WM_ALTTAB_COMMIT: u32 = WM_APP + 22;
const WM_TASKBAR_NUM: u32 = WM_APP + 23;
const WM_WAKE_UI: u32 = WM_APP + 24;

static GLOBAL_MAIN_HWND: OnceLock<isize> = OnceLock::new();
static GLOBAL_HOOK_STATE: OnceLock<SharedState> = OnceLock::new();

fn post_ui_wake() {
    if let Some(&h) = GLOBAL_MAIN_HWND.get() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                HWND(h as _),
                WM_WAKE_UI,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

fn post_ui_quit() {
    if let Some(&h) = GLOBAL_MAIN_HWND.get() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                HWND(h as _),
                WM_COMMAND,
                WPARAM(CMD_QUIT),
                LPARAM(0),
            );
        }
    }
}

#[derive(Clone)]
enum IslandDrag {
    Volume(Rect),
    AppVolume(String, Rect),
    Brightness(Rect),
    Seek(Rect),
    WidgetToDesktop { kind: WidgetKind, start_screen: (i32, i32) },
}

struct DesktopWidgetWin {
    hwnd: HWND,
    surf: WindowSurface,
    kind: WidgetKind,
    scale: f32,
    hits: Vec<(Rect, UiAction)>,
}

struct DragGhostWin {
    hwnd: HWND,
    surf: WindowSurface,
    kind: WidgetKind,
}

struct Runtime {
    gpu: GpuCore,
    state: SharedState,
    main_hwnd: HWND,
    main_surf: WindowSurface,
    glass: Option<LiquidGlassPipeline>,
    springs: IslandSprings,
    last_frame: Instant,
    start_time: Instant,
    hits: FrameHits,
    hover_pt: Option<(f32, f32)>,
    island_drag: Option<IslandDrag>,
    drag_ghost: Option<DragGhostWin>,
    pet_hop: f32,
    last_lyric_track_key: String,
    exclude_capture_active: bool,
    screen_origin: (i32, i32),
    timer_interval_ms: u32,
    last_trim: Instant,
    did_startup_trim: bool,
    pending_settings_save: Option<Instant>,
    last_main_rgn: Option<(i32, i32, i32, i32, i32)>,

    // Companion Windows (lazily created on demand -> 0 MB RAM until opened!)
    settings_hwnd: Option<HWND>,
    settings_surf: Option<WindowSurface>,
    settings_ui: SettingsUiState,
    settings_hits: Vec<(Rect, SettingsAction)>,
    settings_hover: Option<(f32, f32)>,

    taskbar_hwnd: Option<HWND>,
    taskbar_surf: Option<WindowSurface>,
    taskbar_hits: Vec<(Rect, TaskbarHit)>,
    taskbar_start_rect: Rect,
    taskbar_tray_chev_rect: Rect,
    taskbar_hover_x: Option<f32>,
    taskbar_edge_revealed: bool,
    taskbar_ctx_target: Option<TaskbarHit>,
    last_taskbar_rgn: Option<((i32, i32, i32, i32, i32), Option<(i32, i32, i32, i32, i32)>)>,

    startmenu_hwnd: Option<HWND>,
    startmenu_surf: Option<WindowSurface>,
    startmenu_hits: Vec<(Rect, StartMenuHit)>,
    startmenu_hover: Option<(f32, f32)>,
    startmenu_opened_at: Instant,

    ctxmenu_hwnd: Option<HWND>,
    ctxmenu_surf: Option<WindowSurface>,
    ctxmenu_mode: Option<ContextMenuMode>,
    ctxmenu_hits: Vec<(Rect, ContextMenuAction)>,
    ctxmenu_hover: Option<(f32, f32)>,
    ctxmenu_open: bool,
    ctxmenu_opened_at: Instant,

    picker_catch_hwnd: Option<HWND>,
    picker_loupe_hwnd: Option<HWND>,
    picker_loupe_surf: Option<WindowSurface>,
    picker_active: bool,

    alttab_hwnd: Option<HWND>,
    alttab_surf: Option<WindowSurface>,
    alttab_hits: Vec<(Rect, isize)>,
    alttab_idx_spring: SpringValue,
    alttab_open_spring: SpringValue,

    dictation_hwnd: Option<HWND>,
    dictation_surf: Option<WindowSurface>,
    dictation_hits: Vec<(Rect, DictationHit)>,
    dictation_w_spring: SpringValue,
    dictation_hovered: bool,
    dictation_drag: Option<((i32, i32), (i32, i32), bool)>, // (cursor_start, win_start, moved)
    last_dictation_rgn: Option<(i32, i32, i32, i32, i32)>,

    desktop_widgets: Vec<DesktopWidgetWin>,

    chat_hwnd: Option<HWND>,
    chat_surf: Option<WindowSurface>,
}

thread_local! {
    static RT: RefCell<Option<Runtime>> = const { RefCell::new(None) };
}

fn install_crash_hook() {
    std::panic::set_hook(Box::new(|info| {
        // Always restore Windows taskbar on any unexpected panic so the user is NEVER stranded!
        set_windows_taskbar_visible(true);
        let dir = Settings::data_dir();
        let path = dir.join("crash.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "[epoch={}] PANIC: {}", now_epoch(), info);
        }
    }));
}

unsafe fn apply_round_rgn(hwnd: HWND, r: (i32, i32, i32, i32, i32)) {
    let w = (r.2 - r.0).max(1);
    let h = (r.3 - r.1).max(1);
    let rgn = CreateRoundRectRgn(r.0, r.1, r.0 + w, r.1 + h, r.4.max(0), r.4.max(0));
    if !rgn.is_invalid() {
        // SetWindowRgn takes ownership of rgn on success (non-zero return)
        if SetWindowRgn(hwnd, rgn, false) == 0 {
            let _ = DeleteObject(rgn);
        }
    }
}

unsafe fn apply_taskbar_rgn(
    hwnd: HWND,
    bar: (i32, i32, i32, i32, i32),
    prev: Option<(i32, i32, i32, i32, i32)>,
) {
    let r1 = CreateRoundRectRgn(bar.0, bar.1, bar.2.max(bar.0 + 1), bar.3.max(bar.1 + 1), bar.4.max(0), bar.4.max(0));
    if r1.is_invalid() {
        return;
    }
    if let Some(p) = prev {
        let r2 = CreateRoundRectRgn(p.0, p.1, p.2.max(p.0 + 1), p.3.max(p.1 + 1), p.4.max(0), p.4.max(0));
        if !r2.is_invalid() {
            let _ = CombineRgn(r1, r1, r2, RGN_OR);
            let _ = DeleteObject(r2);
        }
    }
    if SetWindowRgn(hwnd, r1, false) == 0 {
        let _ = DeleteObject(r1);
    }
}

fn rect_to_px_rgn(rect: Rect, dpi: f32, max_w: u32, max_h: u32, radius_dip: f32) -> (i32, i32, i32, i32, i32) {
    let x1 = (rect.x * dpi).floor().clamp(0.0, max_w as f32) as i32;
    let y1 = (rect.y * dpi).floor().clamp(0.0, max_h as f32) as i32;
    let x2 = ((rect.x + rect.w) * dpi).ceil().clamp((x1 + 1) as f32, max_w as f32) as i32;
    let y2 = ((rect.y + rect.h) * dpi).ceil().clamp((y1 + 1) as f32, max_h as f32) as i32;
    let rad = (radius_dip * 2.0 * dpi).round().clamp(0.0, (y2 - y1) as f32) as i32;
    (x1, y1, x2, y2, rad)
}

fn compute_main_window_rgn(
    st: &AppState,
    island_rect: Rect,
    flare: f32,
    radius: f32,
    dpi: f32,
    px_w: u32,
    px_h: u32,
) -> (i32, i32, i32, i32, i32) {
    let mode = st.current_mode();
    let is_side = matches!(st.settings.position, IslandPosition::LeftEdge | IslandPosition::RightEdge);
    if mode == IslandMode::Hidden {
        // Tiny 4px edge hover trigger strip so 99.99% of the screen is 100% click-through!
        return match st.settings.position {
            IslandPosition::LeftEdge => {
                let cy = (px_h as i32) / 2;
                (0, (cy - 56).max(0), 5, (cy + 56).min(px_h as i32), 2)
            }
            IslandPosition::RightEdge => {
                let cy = (px_h as i32) / 2;
                ((px_w as i32 - 5).max(0), (cy - 56).max(0), px_w as i32, (cy + 56).min(px_h as i32), 2)
            }
            _ => {
                let cx = (px_w as i32) / 2;
                ((cx - 80).max(0), 0, (cx + 80).min(px_w as i32), 5, 2)
            }
        };
    }
    let pad = 3.0;
    let left = (island_rect.x - if is_side { 0.0 } else { flare } - pad).max(0.0);
    let top = if !is_side && st.settings.shape == IslandShape::Notch {
        0.0
    } else {
        (island_rect.y - if is_side { flare } else { 0.0 } - pad).max(0.0)
    };
    let right = (island_rect.x + island_rect.w + if is_side { 0.0 } else { flare } + pad)
        .min(OVERLAY_W as f32);
    let bottom = (island_rect.y + island_rect.h + if is_side { flare } else { 0.0 } + pad)
        .min(OVERLAY_H as f32);
    rect_to_px_rgn(
        Rect::new(left, top, (right - left).max(8.0), (bottom - top).max(8.0)),
        dpi,
        px_w,
        px_h,
        radius.min(26.0),
    )
}

fn main() {
    install_crash_hook();
    if handle_cli_args() {
        return;
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let settings = Settings::load();
    let force_warp = settings.processor_drawing;
    let win_accent = read_windows_accent();
    let state: SharedState = Arc::new(RwLock::new(AppState::new(settings, win_accent)));
    let _ = GLOBAL_HOOK_STATE.set(state.clone());

    // Load persisted clipboard history & start lightweight background Windows integrations
    load_clipboard_history(&state);
    spawn_system_monitor(state.clone());
    spawn_media_integration(state.clone());
    spawn_network_feeds(state.clone());
    spawn_notify_endpoint(state.clone());
    spawn_phone_deck_server(state.clone());
    spawn_folder_watcher(state.clone());
    spawn_obs_and_chat(state.clone());
    spawn_agent_session_scanner(state.clone());
    spawn_live_wallpaper_engine(state.clone());
    spawn_update_checker(state.clone());

    let gpu = GpuCore::new_with_software(force_warp).expect("Direct3D11/Direct2D/DirectComposition init");
    let glass = if state.read().unwrap().settings.surface.is_glass_shader()
        || state.read().unwrap().settings.surface == SurfaceLook::Acrylic
    {
        LiquidGlassPipeline::new(&gpu).ok()
    } else {
        None
    };

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap();
        register_class(hinst, "WinDockOverlayCls", Some(overlay_wndproc));
        register_class(hinst, "WinDockSettingsCls", Some(settings_wndproc));
        register_class(hinst, "WinDockTaskbarCls", Some(taskbar_wndproc));
        register_class(hinst, "WinDockStartMenuCls", Some(startmenu_wndproc));
        register_class(hinst, "WinDockCtxMenuCls", Some(ctxmenu_wndproc));
        register_class(hinst, "WinDockAltTabCls", Some(alttab_wndproc));
        register_class(hinst, "WinDockDictationCls", Some(dictation_wndproc));
        register_class(hinst, "WinDockWidgetCls", Some(widget_wndproc));
        register_class(hinst, "WinDockChatCls", Some(chat_wndproc));
        register_class_cursor(hinst, "WinDockPickerCatchCls", Some(picker_catch_wndproc), IDC_CROSS);
        register_class(hinst, "WinDockPickerLoupeCls", Some(picker_loupe_wndproc));

        let sys_dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);
        let init_px_w = (OVERLAY_W as f32 * sys_dpi).round() as i32;
        let init_px_h = (OVERLAY_H as f32 * sys_dpi).round() as i32;
        let (ox, oy) = {
            let st = state.read().unwrap();
            overlay_origin(&st.settings, sys_dpi)
        };
        let cls = HSTRING::from("WinDockOverlayCls");
        let title = HSTRING::from("WinDock");
        let main_hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            &cls,
            &title,
            WS_POPUP,
            ox,
            oy,
            init_px_w,
            init_px_h,
            None,
            None,
            hinst,
            None,
        )
        .expect("CreateWindowExW overlay");

        let _ = GLOBAL_MAIN_HWND.set(main_hwnd.0 as isize);
        register_ui_wake(post_ui_wake);
        register_update_quit(post_ui_quit);
        let dpi = (GetDpiForWindow(main_hwnd) as f32 / 96.0).max(1.0);
        let px_w = (OVERLAY_W as f32 * dpi).round() as u32;
        let px_h = (OVERLAY_H as f32 * dpi).round() as u32;
        let (ox, oy) = {
            let st = state.read().unwrap();
            overlay_origin(&st.settings, dpi)
        };
        if (dpi - sys_dpi).abs() > 0.01 {
            let _ = SetWindowPos(main_hwnd, HWND_TOPMOST, ox, oy, px_w as i32, px_h as i32, SWP_NOACTIVATE);
        }
        let main_surf = WindowSurface::new(&gpu, main_hwnd, px_w, px_h, dpi).expect("WindowSurface");

        let _ = ShowWindow(main_hwnd, SW_SHOWNOACTIVATE);
        let _ = AddClipboardFormatListener(main_hwnd);
        DragAcceptFiles(main_hwnd, true);

        // Register ALL user-configured global hotkeys dynamically from Settings!
        if let Ok(st) = state.read() {
            sync_global_hotkeys(main_hwnd, &st.settings);
        }

        let tray_icon: HICON = create_tray_hicon();
        add_tray_icon(main_hwnd, tray_icon);

        let kb_hook: HHOOK =
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), hinst, 0).unwrap_or_default();

        if let Ok(mut st) = state.write() {
            st.push_hud(
                HudKind::Welcome,
                "WinDock is running",
                "Hover here to open · Settings in tray icon",
                None,
                None,
                3000,
            );
        }

        let (tw, th, tr, ty, tf) = compute_target_geometry(&state.read().unwrap());
        let mut settings_ui = SettingsUiState::default();
        settings_ui.refresh_agents();

        let rt = Runtime {
            gpu,
            state: state.clone(),
            main_hwnd,
            main_surf,
            glass,
            springs: IslandSprings::new(tw, th, tr, ty, tf),
            last_frame: Instant::now(),
            start_time: Instant::now(),
            hits: FrameHits {
                island_rect: Rect::new(0.0, 0.0, tw, th),
                flare: tf,
                actions: Vec::new(),
            },
            hover_pt: None,
            island_drag: None,
            drag_ghost: None,
            pet_hop: 0.0,
            last_lyric_track_key: String::new(),
            exclude_capture_active: false,
            screen_origin: (ox, oy),
            timer_interval_ms: 16,
            last_trim: Instant::now(),
            did_startup_trim: false,
            pending_settings_save: None,
            last_main_rgn: None,

            settings_hwnd: None,
            settings_surf: None,
            settings_ui,
            settings_hits: Vec::new(),
            settings_hover: None,

            taskbar_hwnd: None,
            taskbar_surf: None,
            taskbar_hits: Vec::new(),
            taskbar_start_rect: Rect::new(10.0, 44.0, 32.0, 32.0),
            taskbar_tray_chev_rect: Rect::new(900.0, 44.0, 20.0, 26.0),
            taskbar_hover_x: None,
            taskbar_edge_revealed: false,
            taskbar_ctx_target: None,
            last_taskbar_rgn: None,

            startmenu_hwnd: None,
            startmenu_surf: None,
            startmenu_hits: Vec::new(),
            startmenu_hover: None,
            startmenu_opened_at: Instant::now(),

            ctxmenu_hwnd: None,
            ctxmenu_surf: None,
            ctxmenu_mode: None,
            ctxmenu_hits: Vec::new(),
            ctxmenu_hover: None,
            ctxmenu_open: false,
            ctxmenu_opened_at: Instant::now(),

            picker_catch_hwnd: None,
            picker_loupe_hwnd: None,
            picker_loupe_surf: None,
            picker_active: false,

            alttab_hwnd: None,
            alttab_surf: None,
            alttab_hits: Vec::new(),
            alttab_idx_spring: SpringValue::new(0.0),
            alttab_open_spring: SpringValue::new(0.0),

            dictation_hwnd: None,
            dictation_surf: None,
            dictation_hits: Vec::new(),
            dictation_w_spring: SpringValue::new(44.0),
            dictation_hovered: false,
            dictation_drag: None,
            last_dictation_rgn: None,

            desktop_widgets: Vec::new(),

            chat_hwnd: None,
            chat_surf: None,
        };

        RT.with(|cell| *cell.borrow_mut() = Some(rt));

        SetTimer(main_hwnd, TIMER_FRAME, 16, None);
        SetTimer(main_hwnd, TIMER_BACKDROP, 1000, None);
        sync_companions();

        // Kernel-blocking GetMessageW loop -> 0.00% CPU when idle!
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        set_windows_taskbar_visible(true);
        if !kb_hook.is_invalid() {
            let _ = UnhookWindowsHookEx(kb_hook);
        }
        let _ = RemoveClipboardFormatListener(main_hwnd);
        unregister_all_hotkeys(main_hwnd);
        remove_tray_icon(main_hwnd);
    }
}

fn handle_cli_args() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        return false;
    }
    if args[1] == "--audit-render" {
        let dir = args.get(2).map(|s| s.as_str()).unwrap_or("audit_out");
        crate::ui::audit::run_visual_audit(dir);
        return true;
    }
    let port = Settings::load().notify_port;
    let send_post = |path: &str, body: String| {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            let req = format!(
                "POST {} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                path,
                body.len(),
                body
            );
            let _ = s.write_all(req.as_bytes());
        }
    };
    match args[1].as_str() {
        "--tile" if args.len() >= 4 => {
            let key = &args[2];
            let title = &args[3];
            let val = args.get(4).map(|s| s.as_str()).unwrap_or("ok");
            send_post("/tile", serde_json::json!({"key": key, "title": title, "value": val}).to_string());
            true
        }
        "--notice" if args.len() >= 3 => {
            let title = &args[2];
            let body = args.get(3).map(|s| s.as_str()).unwrap_or("");
            send_post("/notice", serde_json::json!({"title": title, "body": body}).to_string());
            true
        }
        "--shelf" if args.len() >= 3 => {
            send_post("/shelf", serde_json::json!({"path": &args[2]}).to_string());
            true
        }
        _ => false,
    }
}

fn cached_window_icons() -> (HICON, HICON) {
    static ICONS: OnceLock<(isize, isize)> = OnceLock::new();
    let (lg, sm) = *ICONS.get_or_init(|| {
        let large = load_app_hicon(32);
        let small = load_app_hicon(16);
        (large.0 as isize, small.0 as isize)
    });
    (HICON(lg as *mut _), HICON(sm as *mut _))
}

unsafe fn register_class(
    hinst: windows::Win32::Foundation::HMODULE,
    name: &str,
    wndproc: windows::Win32::UI::WindowsAndMessaging::WNDPROC,
) {
    let (h_icon, h_icon_sm) = cached_window_icons();
    let cls = HSTRING::from(name);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: wndproc,
        hInstance: hinst.into(),
        hIcon: h_icon,
        hIconSm: h_icon_sm,
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    let _ = RegisterClassExW(&wc);
}

unsafe fn register_class_cursor(
    hinst: windows::Win32::Foundation::HMODULE,
    name: &str,
    wndproc: windows::Win32::UI::WindowsAndMessaging::WNDPROC,
    cursor_id: PCWSTR,
) {
    let (h_icon, h_icon_sm) = cached_window_icons();
    let cls = HSTRING::from(name);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: wndproc,
        hInstance: hinst.into(),
        hIcon: h_icon,
        hIconSm: h_icon_sm,
        hCursor: LoadCursorW(None, cursor_id).unwrap_or_default(),
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    let _ = RegisterClassExW(&wc);
}

fn overlay_origin(s: &Settings, dpi: f32) -> (i32, i32) {
    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let px_w = (OVERLAY_W as f32 * dpi).round() as i32;
        let px_h = (OVERLAY_H as f32 * dpi).round() as i32;
        let margin = (s.edge_margin.clamp(0.0, 80.0) * dpi).round() as i32;
        match s.position {
            IslandPosition::Left => (margin, 0),
            IslandPosition::Right => (sw - px_w - margin).max(0).then_pair(0),
            IslandPosition::Center => ((sw - px_w) / 2, 0),
            IslandPosition::LeftEdge => {
                let pct = (s.side_position_percent / 100.0).clamp(0.1, 0.9);
                let y = ((sh - px_h) as f32 * pct).round() as i32;
                (0, y.max(0))
            }
            IslandPosition::RightEdge => {
                let pct = (s.side_position_percent / 100.0).clamp(0.1, 0.9);
                let y = ((sh - px_h) as f32 * pct).round() as i32;
                ((sw - px_w).max(0), y.max(0))
            }
        }
    }
}

trait PairExt {
    fn then_pair(self, b: i32) -> (i32, i32);
}
impl PairExt for i32 {
    fn then_pair(self, b: i32) -> (i32, i32) {
        (self, b)
    }
}

fn parse_hotkey_gesture(gesture: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let g = gesture.trim();
    if g.is_empty() {
        return None;
    }
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut vk: Option<u32> = None;
    for part in g.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "super" => mods |= MOD_WIN,
            "space" => vk = Some(0x20),
            "tab" => vk = Some(VK_TAB.0 as u32),
            "esc" | "escape" => vk = Some(0x1B),
            "enter" | "return" => vk = Some(0x0D),
            other => {
                if let Some(fnum) = other.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
                    if (1..=12).contains(&fnum) {
                        vk = Some(0x6F + fnum);
                    }
                } else if other.len() == 1 {
                    let b = other.as_bytes()[0].to_ascii_uppercase();
                    if b.is_ascii_alphanumeric() {
                        vk = Some(b as u32);
                    }
                }
            }
        }
    }
    Some((mods, vk?))
}

unsafe fn unregister_all_hotkeys(hwnd: HWND) {
    for idx in 0..HOTKEY_ACTIONS.len() {
        let _ = UnregisterHotKey(hwnd, HK_BASE + idx as i32);
    }
    let _ = UnregisterHotKey(hwnd, HK_EXTRA_GAMESTRIP);
    let _ = UnregisterHotKey(hwnd, HK_EXTRA_ALTTAB);
}

unsafe fn sync_global_hotkeys(hwnd: HWND, settings: &Settings) {
    unregister_all_hotkeys(hwnd);
    for (idx, &(action, _, _)) in HOTKEY_ACTIONS.iter().enumerate() {
        let g = settings.hotkey_for(action);
        if let Some((mods, vk)) = parse_hotkey_gesture(g) {
            let _ = RegisterHotKey(hwnd, HK_BASE + idx as i32, mods, vk);
        }
    }
    let mods = MOD_CONTROL | MOD_ALT;
    let _ = RegisterHotKey(hwnd, HK_EXTRA_GAMESTRIP, mods, b'G' as u32);
    let _ = RegisterHotKey(hwnd, HK_EXTRA_ALTTAB, mods, VK_TAB.0 as u32);
}

unsafe fn guard_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    f: unsafe fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(hwnd, msg, wparam, lparam)))
        .unwrap_or_else(|_| DefWindowProcW(hwnd, msg, wparam, lparam))
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ll_keyboard_proc_inner(code, wparam, lparam)
    }))
    .unwrap_or_else(|_| CallNextHookEx(HHOOK::default(), code, wparam, lparam))
}

unsafe fn ll_keyboard_proc_inner(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let vk = kb.vkCode as u16;

        // 0. Instant <2ms hardware volume/mute wake & instant Esc stop for Desktop-Control AI Agent or Dictation!
        if (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) && matches!(vk, 0xAD | 0xAE | 0xAF) {
            trigger_fast_hw_poll();
        }
        if msg == WM_KEYDOWN && vk == 0x1B {
            if is_ai_agent_running() {
                cancel_ai_agent(GLOBAL_HOOK_STATE.get());
            }
            if is_dictation_active() {
                cancel_dictation(GLOBAL_HOOK_STATE.get());
            }
        }

        // 1. Lock keys HUD (Caps / Num / Scroll Lock)
        if msg == WM_KEYDOWN && (vk == VK_CAPITAL.0 || vk == VK_NUMLOCK.0 || vk == VK_SCROLL.0) {
            if let Some(&hwnd_raw) = GLOBAL_MAIN_HWND.get() {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    HWND(hwnd_raw as _),
                    WM_LOCKKEY_HUD,
                    WPARAM(vk as usize),
                    LPARAM(0),
                );
            }
        }

        // 2. Real Custom 3D Alt+Tab interception when enabled (never intercepts in fullscreen games!)
        if (msg == WM_SYSKEYDOWN || msg == WM_KEYDOWN) && vk == VK_TAB.0 {
            let alt_down = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
            let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            if alt_down && !ctrl_down {
                let intercept = GLOBAL_HOOK_STATE
                    .get()
                    .and_then(|s| s.read().ok())
                    .map(|st| st.settings.alt_tab_animation && !st.foreground_is_game)
                    .unwrap_or(false);
                if intercept {
                    let shift_down = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                    if let Some(&hwnd_raw) = GLOBAL_MAIN_HWND.get() {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            HWND(hwnd_raw as _),
                            WM_ALTTAB_STEP,
                            WPARAM(if shift_down { 1 } else { 0 }),
                            LPARAM(0),
                        );
                    }
                    return LRESULT(1);
                }
            }
        } else if (msg == WM_KEYUP || msg == WM_SYSKEYUP) && (vk == VK_LMENU.0 || vk == VK_RMENU.0) {
            let active = GLOBAL_HOOK_STATE
                .get()
                .and_then(|s| s.read().ok())
                .map(|st| st.alt_tab_active)
                .unwrap_or(false);
            if active {
                if let Some(&hwnd_raw) = GLOBAL_MAIN_HWND.get() {
                    let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        HWND(hwnd_raw as _),
                        WM_ALTTAB_COMMIT,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }

        // 3. Win+1..9 focuses apps on WinDock taskbar when enabled
        if msg == WM_KEYDOWN && (0x31..=0x39).contains(&vk) {
            let win_down = (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0
                || (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0;
            if win_down {
                let want = GLOBAL_HOOK_STATE
                    .get()
                    .and_then(|s| s.read().ok())
                    .map(|st| st.settings.custom_taskbar && st.settings.taskbar_number_keys)
                    .unwrap_or(false);
                if want {
                    if let Some(&hwnd_raw) = GLOBAL_MAIN_HWND.get() {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            HWND(hwnd_raw as _),
                            WM_TASKBAR_NUM,
                            WPARAM((vk - 0x31) as usize),
                            LPARAM(0),
                        );
                    }
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

/* ==================== MAIN OVERLAY WNDPROC ==================== */
unsafe extern "system" fn overlay_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, overlay_wndproc_inner)
}
unsafe fn overlay_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let inside = RT.with(|cell| {
                let Ok(b) = cell.try_borrow() else { return false };
                let Some(rt) = b.as_ref() else { return false };
                let lx = (sx - rt.screen_origin.0) as f32 / rt.main_surf.dpi_scale;
                let ly = (sy - rt.screen_origin.1) as f32 / rt.main_surf.dpi_scale;
                let r = rt.hits.island_rect;
                let pad = 8.0;
                lx >= r.x - rt.hits.flare - pad
                    && lx <= r.x + r.w + rt.hits.flare + pad
                    && ly >= (r.y - rt.hits.flare - pad).min(0.0)
                    && ly <= r.y + r.h + rt.hits.flare + pad
            });
            return LRESULT(if inside { HTCLIENT as isize } else { HTTRANSPARENT as isize });
        }

        WM_MOUSEMOVE => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let drag_action = RT.with(|cell| {
                let Ok(mut b) = cell.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                let dx = lx / rt.main_surf.dpi_scale;
                let dy = ly / rt.main_surf.dpi_scale;
                rt.hover_pt = Some((dx, dy));

                if let Some(drag) = rt.island_drag.clone() {
                    return match drag {
                        IslandDrag::Volume(r) => Some(UiAction::SetVolume((((dx - r.x) / r.w).clamp(0.0, 1.0)) * 100.0)),
                        IslandDrag::AppVolume(key, r) => Some(UiAction::SetAppVolume(key, (((dx - r.x) / r.w).clamp(0.0, 1.0)) * 100.0)),
                        IslandDrag::Brightness(r) => Some(UiAction::SetBrightness((((dx - r.x) / r.w).clamp(0.05, 1.0)) * 100.0)),
                        IslandDrag::Seek(r) => {
                            let ratio = ((dx - r.x) / r.w).clamp(0.0, 1.0);
                            if let Ok(mut st) = rt.state.write() {
                                st.media.seek_drag_ratio = Some(ratio);
                                st.mark_dirty(DIRTY_ISLAND);
                            }
                            None
                        }
                        IslandDrag::WidgetToDesktop { .. } => None,
                    };
                }

                let mut delay = 150u32;
                let mut trigger_open = false;
                if let Ok(mut st) = rt.state.write() {
                    if !st.hovered {
                        st.hovered = true;
                        delay = st.settings.hover_delay_ms;
                        // Extra dwell over browsers/games so island never pops open accidentally!
                        let low = st.foreground_process.to_ascii_lowercase();
                        if st.foreground_is_game || low.contains("chrome") || low.contains("msedge") || low.contains("firefox") || low.contains("brave") {
                            delay = delay.saturating_add(110);
                        }
                        trigger_open = !st.expanded;
                    }
                    st.needs_redraw = true;
                }
                let _ = KillTimer(hwnd, TIMER_HOVER_CLOSE);
                if rt.timer_interval_ms > 16 {
                    rt.timer_interval_ms = 16;
                    let _ = SetTimer(hwnd, TIMER_FRAME, 16, None);
                }
                if trigger_open {
                    let _ = SetTimer(hwnd, TIMER_HOVER_OPEN, delay.max(20), None);
                }
                None
            });
            if let Some(act) = drag_action {
                handle_ui_action(act);
            }
            return LRESULT(0);
        }

        WM_LBUTTONDOWN => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let (action, start_drag) = RT.with(|cell| {
                let Ok(b) = cell.try_borrow() else { return (None, None) };
                let Some(rt) = b.as_ref() else { return (None, None) };
                let dx = lx / rt.main_surf.dpi_scale;
                let dy = ly / rt.main_surf.dpi_scale;
                let mut found = rt.hits.actions.iter().find(|(r, _)| r.contains(dx, dy)).map(|(_, a)| a.clone());
                if found.is_none() {
                    if let Ok(st) = rt.state.read() {
                        let ir = rt.hits.island_rect;
                        if st.expanded && dy >= ir.y + 4.0 && dy <= ir.y + 38.0 {
                            let tabs = crate::ui::island::enabled_tabs(&st);
                            let (mut tx, slot_w, _) = crate::ui::island::tab_bar_metrics(&st, ir.x, ir.w);
                            for panel in tabs {
                                if dx >= tx && dx <= tx + slot_w {
                                    found = Some(UiAction::SelectTab(panel));
                                    break;
                                }
                                tx += slot_w;
                            }
                        }
                    }
                }
                match found {
                    Some(UiAction::DragVolume(r)) => {
                        let v = (((dx - r.x) / r.w).clamp(0.0, 1.0)) * 100.0;
                        (Some(UiAction::SetVolume(v)), Some(IslandDrag::Volume(r)))
                    }
                    Some(UiAction::DragAppVolume(key, r)) => {
                        let v = (((dx - r.x) / r.w).clamp(0.0, 1.0)) * 100.0;
                        (Some(UiAction::SetAppVolume(key.clone(), v)), Some(IslandDrag::AppVolume(key, r)))
                    }
                    Some(UiAction::DragBrightness(r)) => {
                        let v = (((dx - r.x) / r.w).clamp(0.05, 1.0)) * 100.0;
                        (Some(UiAction::SetBrightness(v)), Some(IslandDrag::Brightness(r)))
                    }
                    Some(UiAction::DragSeek(r)) => {
                        let ratio = ((dx - r.x) / r.w).clamp(0.0, 1.0);
                        if let Ok(mut st) = rt.state.write() {
                            st.media.seek_drag_ratio = Some(ratio);
                            st.mark_dirty(DIRTY_ISLAND);
                        }
                        (None, Some(IslandDrag::Seek(r)))
                    }
                    Some(UiAction::DragWidget(kind)) => {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        (None, Some(IslandDrag::WidgetToDesktop { kind, start_screen: (pt.x, pt.y) }))
                    }
                    other => (other, None),
                }
            });
            if let Some(d) = start_drag {
                let is_widget = matches!(d, IslandDrag::WidgetToDesktop { .. });
                SetCapture(hwnd);
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                        rt.island_drag = Some(d);
                        rt.timer_interval_ms = 8;
                        let _ = SetTimer(hwnd, TIMER_FRAME, 8, None);
                        if is_widget {
                            let _ = KillTimer(hwnd, TIMER_HOVER_CLOSE);
                        }
                    }
                });
            } else {
                // Clicking outside prompt/add/widget-edit boxes clears inline focus cleanly
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            if !matches!(action, Some(UiAction::FocusAiPrompt)) && st.ai_assistant.prompt_focused {
                                st.ai_assistant.prompt_focused = false;
                                st.needs_redraw = true;
                            }
                            if !matches!(action, Some(UiAction::FocusCalc)) && st.calc_focused {
                                st.calc_focused = false;
                                st.needs_redraw = true;
                            }
                            if !matches!(action, Some(UiAction::FocusNote)) && st.note_focused {
                                st.note_focused = false;
                                st.settings.save();
                                st.needs_redraw = true;
                            }
                        }
                    }
                });
            }
            if let Some(act) = action {
                handle_ui_action(act);
            }
            return LRESULT(0);
        }

        WM_LBUTTONUP => {
            finish_island_drag_if_any();
            return LRESULT(0);
        }

        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                if ch >= ' ' && ch != '\x7f' {
                    RT.with(|c| {
                        if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                            if let Ok(mut st) = rt.state.write() {
                                if st.ai_assistant.prompt_focused {
                                    st.ai_assistant.prompt.push(ch);
                                    st.needs_redraw = true;
                                } else if st.web_adding {
                                    st.web_input_buf.push(ch);
                                    st.needs_redraw = true;
                                } else if st.calc_focused {
                                    if st.calc_input.len() < 48 {
                                        st.calc_input.push(ch);
                                        st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                                    }
                                } else if st.note_focused {
                                    if st.settings.note_text.len() < 240 {
                                        st.settings.note_text.push(ch);
                                        st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                                    }
                                }
                            }
                        }
                    });
                    wake_render_loop();
                }
            }
            return LRESULT(0);
        }

        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let action_to_run: Option<UiAction> = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let mut st = rt.state.write().ok()?;
                if st.ai_assistant.prompt_focused {
                    if vk == 0x1B {
                        st.ai_assistant.prompt_focused = false;
                        st.needs_redraw = true;
                    } else if vk == 0x08 {
                        st.ai_assistant.prompt.pop();
                        st.needs_redraw = true;
                    } else if ctrl && vk == b'V' as u32 {
                        if let Some(clip) = read_clipboard_text() {
                            st.ai_assistant.prompt.push_str(&clip.replace(['\r', '\n'], " "));
                            st.needs_redraw = true;
                        }
                    } else if vk == 0x0D {
                        return Some(UiAction::RunAiPrompt);
                    }
                } else if st.web_adding {
                    if vk == 0x1B {
                        st.web_adding = false;
                        st.web_input_buf.clear();
                        st.needs_redraw = true;
                    } else if vk == 0x08 {
                        st.web_input_buf.pop();
                        st.needs_redraw = true;
                    } else if ctrl && vk == b'V' as u32 {
                        if let Some(clip) = read_clipboard_text() {
                            st.web_input_buf.push_str(clip.trim());
                            st.needs_redraw = true;
                        }
                    } else if vk == 0x0D {
                        return Some(UiAction::CommitAddWebPin);
                    }
                } else if st.calc_focused {
                    if vk == 0x1B {
                        st.calc_focused = false;
                        st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                    } else if vk == 0x08 {
                        st.calc_input.pop();
                        st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                    } else if ctrl && vk == b'V' as u32 {
                        if let Some(clip) = read_clipboard_text() {
                            st.calc_input = clip.trim().chars().take(48).collect();
                            st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                        }
                    } else if vk == 0x0D {
                        return Some(UiAction::CopyCalcAnswer);
                    }
                } else if st.note_focused {
                    if vk == 0x1B || vk == 0x0D {
                        st.note_focused = false;
                        st.settings.save();
                        st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                    } else if vk == 0x08 {
                        st.settings.note_text.pop();
                        st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                    } else if ctrl && vk == b'V' as u32 {
                        if let Some(clip) = read_clipboard_text() {
                            let rem = 240usize.saturating_sub(st.settings.note_text.len());
                            st.settings.note_text.push_str(&clip.replace(['\r', '\n'], " ").chars().take(rem).collect::<String>());
                            st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                        }
                    }
                }
                None
            });
            if let Some(act) = action_to_run {
                handle_ui_action(act);
            } else {
                wake_render_loop();
            }
            return LRESULT(0);
        }

        WM_RBUTTONUP => {
            open_context_menu(ContextMenuMode::WinDockOptions, None);
            return LRESULT(0);
        }

        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16 as i16) as i32;
            let mut pt = POINT::default();
            let has_pt = GetCursorPos(&mut pt).is_ok();
            RT.with(|cell| {
                if let Some(rt) = cell.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    let ly = if has_pt {
                        (pt.y - rt.screen_origin.1) as f32 / rt.main_surf.dpi_scale
                    } else {
                        0.0
                    };
                    let body_top = rt.hits.island_rect.y + 44.0;
                    let mut tab_dir: Option<f32> = None;
                    if let Ok(mut st) = rt.state.write() {
                        if st.expanded {
                            // When cursor is over the scrollable Clipboard or Notices body, scroll entries smoothly!
                            if ly > body_top && st.active_tab == crate::core::config::CardPanel::Clipboard && st.clipboard_filter != 5 {
                                let page_sz = if st.settings.clipboard_list_layout { 6usize } else { 3usize };
                                let total = st.clipboard.iter().filter(|e| match st.clipboard_filter {
                                    1 => matches!(e.kind, crate::core::state::ClipKind::Text | crate::core::state::ClipKind::Color | crate::core::state::ClipKind::Command | crate::core::state::ClipKind::Code),
                                    2 => e.kind == crate::core::state::ClipKind::Link,
                                    3 => e.kind == crate::core::state::ClipKind::Image,
                                    4 => matches!(e.kind, crate::core::state::ClipKind::File | crate::core::state::ClipKind::Path),
                                    _ => true,
                                }).count();
                                let max_off = total.saturating_sub(page_sz);
                                if delta < 0 {
                                    st.clipboard_scroll = (st.clipboard_scroll + 1).min(max_off);
                                } else {
                                    st.clipboard_scroll = st.clipboard_scroll.saturating_sub(1);
                                }
                                st.mark_dirty(DIRTY_ISLAND);
                                return;
                            }
                            if ly > body_top && st.active_tab == crate::core::config::CardPanel::Notifications && st.notices.len() > 3 {
                                let max_off = st.notices.len().saturating_sub(3);
                                if delta < 0 {
                                    st.notices_scroll = (st.notices_scroll + 1).min(max_off);
                                } else {
                                    st.notices_scroll = st.notices_scroll.saturating_sub(1);
                                }
                                st.mark_dirty(DIRTY_ISLAND);
                                return;
                            }
                            if ly > body_top && st.active_tab == crate::core::config::CardPanel::Call && st.telemetry.audio_sessions.len() > 3 {
                                let max_off = st.telemetry.audio_sessions.len().saturating_sub(3);
                                if delta < 0 {
                                    st.audio_sessions_scroll = (st.audio_sessions_scroll + 1).min(max_off);
                                } else {
                                    st.audio_sessions_scroll = st.audio_sessions_scroll.saturating_sub(1);
                                }
                                st.mark_dirty(DIRTY_ISLAND);
                                return;
                            }

                            let tabs = enabled_tabs(&st);
                            if tabs.len() > 1 {
                                let cur = tabs.iter().position(|t| *t == st.active_tab).unwrap_or(0);
                                let rev = if st.settings.reverse_island_scroll { -1 } else { 1 };
                                let step: isize = if delta * rev > 0 { -1 } else { 1 };
                                let next = ((cur as isize + step).rem_euclid(tabs.len() as isize)) as usize;
                                st.active_tab = tabs[next];
                                st.settings.last_panel = st.active_tab;
                                st.mark_dirty(DIRTY_ISLAND);
                                tab_dir = Some(step as f32);
                            }
                        }
                    }
                    if let Some(dir) = tab_dir {
                        rt.springs.trigger_tab_transition(dir);
                        rt.pending_settings_save = Some(Instant::now() + Duration::from_millis(650));
                    }
                }
            });
            wake_render_loop_mask(DIRTY_ISLAND);
            return LRESULT(0);
        }

        WM_CLIPBOARDUPDATE => {
            RT.with(|cell| {
                if let Some(rt) = cell.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    let files = read_clipboard_files();
                    if !files.is_empty() {
                        record_clipboard_files(&rt.state, files);
                    } else if let Some((w, h)) = read_clipboard_image_info() {
                        record_clipboard_image(&rt.state, w, h);
                    } else if let Some(txt) = read_clipboard_text() {
                        record_clipboard_entry(&rt.state, txt);
                    }
                }
            });
            return LRESULT(0);
        }

        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as _);
            let want_media_info = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok().map(|s| s.settings.media_info_on_drop))
                    .unwrap_or(true)
            });
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            let mut added = Vec::new();
            for i in 0..count {
                let mut buf = [0u16; 520];
                let len = DragQueryFileW(hdrop, i, Some(&mut buf));
                if len > 0 {
                    let path_s = String::from_utf16_lossy(&buf[..len as usize]);
                    let p = Path::new(&path_s);
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path_s.clone());
                    let ext = p.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| "FILE".into());
                    let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                    let media_info = if want_media_info {
                        probe_image_dimensions_wic(p)
                    } else {
                        None
                    };
                    added.push(ShelfFile { id: now_epoch() as u64 + i as u64, name, path: path_s, size_bytes: size, ext, media_info, selected: false });
                }
            }
            DragFinish(hdrop);
            if !added.is_empty() {
                RT.with(|cell| {
                    if let Some(rt) = cell.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            let first = added[0].name.clone();
                            let mi = added[0].media_info.clone().unwrap_or_else(|| "Files tab".into());
                            for item in added.into_iter().rev() {
                                st.shelf.insert(0, item);
                            }
                            st.expanded = true;
                            st.active_tab = crate::core::config::CardPanel::Shelf;
                            st.push_hud(HudKind::DownloadDone, format!("{} is on the shelf", first), mi, None, Some(COLOR_GREEN), 2600);
                        }
                    }
                });
            }
            return LRESULT(0);
        }

        WM_LOCKKEY_HUD => {
            let vk = wparam.0 as u16;
            let toggled = (GetKeyState(vk as i32) & 1) == 0;
            let label = match vk {
                x if x == VK_CAPITAL.0 => if toggled { "Caps Lock on" } else { "Caps Lock off" },
                x if x == VK_NUMLOCK.0 => if toggled { "Num Lock on" } else { "Num Lock off" },
                _ => if toggled { "Scroll Lock on" } else { "Scroll Lock off" },
            };
            RT.with(|cell| {
                if let Some(rt) = cell.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(mut st) = rt.state.write() {
                        if st.settings.show_lock_keys_hud {
                            st.push_hud(HudKind::LockKey, label, "Keyboard", None, None, 1600);
                        }
                    }
                }
            });
            return LRESULT(0);
        }

        WM_ALTTAB_STEP => {
            trigger_alttab_step(wparam.0 != 0);
            return LRESULT(0);
        }

        WM_ALTTAB_COMMIT => {
            commit_alttab_selection();
            return LRESULT(0);
        }

        WM_TASKBAR_NUM => {
            let idx = wparam.0;
            let target = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .and_then(|st| st.open_windows.get(idx).map(|w| w.hwnd))
            });
            if let Some(h) = target {
                toggle_focus_or_minimize_window(h);
            }
            return LRESULT(0);
        }

        WM_WAKE_UI => {
            tick_and_render_all();
            return LRESULT(0);
        }

        WM_HOTKEY => {
            let id = wparam.0 as i32;
            if id == HK_EXTRA_GAMESTRIP {
                handle_ui_action(UiAction::ToggleGameStrip);
            } else if id == HK_EXTRA_ALTTAB {
                trigger_alttab_step(false);
            } else if id >= HK_BASE && ((id - HK_BASE) as usize) < HOTKEY_ACTIONS.len() {
                let action = HOTKEY_ACTIONS[(id - HK_BASE) as usize].0;
                match action {
                    "toggle-card" => toggle_expand(),
                    "play-pause" => send_media_command(MediaCmd::TogglePlayPause),
                    "timer" => handle_ui_action(UiAction::ToggleTimer),
                    "hide" => apply_settings_change(|s| s.hidden_until_hover = !s.hidden_until_hover),
                    "mic-mute" => handle_ui_action(UiAction::ToggleMicMute),
                    "obs-record" => send_obs_command("ToggleRecord"),
                    "obs-stream" => send_obs_command("ToggleStream"),
                    "output" => handle_ui_action(UiAction::CycleAudioOutput),
                    "power-mode" => RT.with(|c| {
                        if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                            cycle_power_mode(&rt.state);
                        }
                    }),
                    "color-pick" => handle_ui_action(UiAction::PickColor),
                    "screenshot" => handle_ui_action(UiAction::TakeScreenshot),
                    "screen-record" => shell_open("ms-screenclip:"),
                    "new-reminder" => {
                        handle_ui_action(UiAction::AddQuickReminder("Quick 15m reminder".into()));
                        RT.with(|c| {
                            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                                if let Ok(mut st) = rt.state.write() {
                                    st.push_hud(HudKind::Reminder, "Reminder added", "Fires in 15 minutes", None, None, 2200);
                                }
                            }
                        });
                    }
                    "chat-drawer" => handle_ui_action(UiAction::ToggleChatDrawer),
                    "voice-dictation" => {
                        let st_arc = RT.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|rt| rt.state.clone())));
                        if let Some(arc) = st_arc {
                            toggle_dictation(arc, DictationTarget::ActiveInput);
                        }
                    }
                    "launch-slot-1" => handle_ui_action(UiAction::LaunchSlot(0)),
                    "launch-slot-2" => handle_ui_action(UiAction::LaunchSlot(1)),
                    "launch-slot-3" => handle_ui_action(UiAction::LaunchSlot(2)),
                    "launch-slot-4" => handle_ui_action(UiAction::LaunchSlot(3)),
                    "launch-slot-5" => handle_ui_action(UiAction::LaunchSlot(4)),
                    "launch-slot-6" => handle_ui_action(UiAction::LaunchSlot(5)),
                    _ => {}
                }
            }
            return LRESULT(0);
        }

        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP {
                open_context_menu(ContextMenuMode::WinDockOptions, None);
            } else if ev == WM_LBUTTONDOWN {
                toggle_expand();
            }
            return LRESULT(0);
        }

        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                CMD_TOGGLE_ISLAND => toggle_expand(),
                CMD_OPEN_SETTINGS => open_settings_window(),
                CMD_TOUR => RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            st.expanded = true;
                            st.tour_step = Some(0);
                            st.needs_redraw = true;
                        }
                    }
                }),
                CMD_TOGGLE_SHAPE => handle_ui_action(UiAction::ToggleShape),
                CMD_TOGGLE_GAMESTRIP => handle_ui_action(UiAction::ToggleGameStrip),
                CMD_TOGGLE_TASKBAR => handle_ui_action(UiAction::ToggleTaskbar),
                CMD_TOGGLE_ALTTAB => trigger_alttab_step(false),
                CMD_TOGGLE_DICTATION => handle_ui_action(UiAction::ToggleDictationPill),
                CMD_TOGGLE_DAYCLOCK => handle_ui_action(UiAction::SpawnDesktopWidget(WidgetKind::DayClock)),
                CMD_TOGGLE_CHAT => handle_ui_action(UiAction::ToggleChatDrawer),
                CMD_SCREENSHOT => handle_ui_action(UiAction::TakeScreenshot),
                CMD_PICK_COLOR => handle_ui_action(UiAction::PickColor),
                CMD_QUIT => PostQuitMessage(0),
                x if x >= CMD_SURFACE_BASE && x < CMD_SURFACE_BASE + SurfaceLook::ALL.len() => {
                    let look = SurfaceLook::ALL[x - CMD_SURFACE_BASE];
                    apply_settings_change(|s| s.surface = look);
                }
                _ => {}
            }
            return LRESULT(0);
        }

        WM_TIMER => {
            match wparam.0 {
                TIMER_HOVER_OPEN => {
                    let _ = KillTimer(hwnd, TIMER_HOVER_OPEN);
                    RT.with(|c| {
                        if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                            if let Ok(mut st) = rt.state.write() {
                                if st.hovered {
                                    st.expanded = true;
                                    if !st.settings.open_on_last {
                                        st.active_tab = if st.media.is_playing {
                                            crate::core::config::CardPanel::Media
                                        } else {
                                            crate::core::config::CardPanel::Widgets
                                        };
                                    }
                                    st.needs_redraw = true;
                                }
                            }
                        }
                    });
                }
                TIMER_HOVER_CLOSE => {
                    let _ = KillTimer(hwnd, TIMER_HOVER_CLOSE);
                    RT.with(|c| {
                        if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                            if let Ok(mut st) = rt.state.write() {
                                if !st.hovered
                                    && st.tour_step.is_none()
                                    && rt.island_drag.is_none()
                                    && !st.ai_assistant.prompt_focused
                                    && !st.web_adding
                                    && !st.calc_focused
                                    && !st.note_focused
                                {
                                    st.expanded = false;
                                    st.needs_redraw = true;
                                }
                            }
                        }
                    });
                }
                TIMER_BACKDROP => {
                    let aff_change = RT.with(|cell| {
                        let Ok(mut b) = cell.try_borrow_mut() else { return None };
                        let Some(rt) = b.as_mut() else { return None };
                        if rt.ctxmenu_open {
                            return None;
                        }
                        let (needs_glass, hide_cap, glass_in_rec, is_hidden) = rt
                            .state
                            .read()
                            .map(|s| {
                                (
                                    s.settings.surface.is_glass_shader()
                                        || s.settings.surface == SurfaceLook::Acrylic,
                                    s.settings.hide_from_captures,
                                    s.settings.glass_in_recordings,
                                    s.current_mode() == IslandMode::Hidden,
                                )
                            })
                            .unwrap_or((false, false, false, false));
                        let want_excl = hide_cap || (needs_glass && !glass_in_rec);
                        let aff = if want_excl != rt.exclude_capture_active {
                            rt.exclude_capture_active = want_excl;
                            Some((rt.main_hwnd, want_excl))
                        } else {
                            None
                        };
                        if needs_glass && !is_hidden {
                            if rt.glass.is_none() {
                                rt.glass = LiquidGlassPipeline::new(&rt.gpu).ok();
                            }
                            let mut changed = false;
                            if let Some(g) = rt.glass.as_mut() {
                                changed = g.update_backdrop(
                                    &rt.gpu,
                                    rt.screen_origin.0,
                                    rt.screen_origin.1,
                                    rt.main_surf.width,
                                    rt.main_surf.height,
                                );
                            }
                            if changed {
                                if let Ok(mut st) = rt.state.write() {
                                    st.mark_dirty(DIRTY_ISLAND);
                                }
                            }
                        }
                        aff
                    });
                    if let Some((mh, excl)) = aff_change {
                        let _ = SetWindowDisplayAffinity(
                            mh,
                            if excl { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE },
                        );
                    }
                }
                TIMER_FRAME => {
                    tick_and_render_all();
                }
                _ => {}
            }
            return LRESULT(0);
        }

        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            let move_pos = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                let dpi = (GetDpiForWindow(hwnd) as f32 / 96.0).max(1.0);
                rt.last_main_rgn = None;
                rt.last_taskbar_rgn = None;
                let (ox, oy) = rt.state.read().ok().map(|s| overlay_origin(&s.settings, dpi))?;
                rt.screen_origin = (ox, oy);
                Some((ox, oy))
            });
            if let Some((ox, oy)) = move_pos {
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, ox, oy, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            }
            sync_companions();
            wake_render_loop_mask(DIRTY_ALL);
            return LRESULT(0);
        }

        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }

        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn finish_island_drag_if_any() {
    let (finished, ghost_hwnd) = RT.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut() {
            if let Some(rt) = b.as_mut() {
                let d = rt.island_drag.take();
                let gh = rt.drag_ghost.take().map(|g| g.hwnd);
                return (d, gh);
            }
        }
        (None, None)
    });
    if let Some(gh) = ghost_hwnd {
        unsafe { let _ = DestroyWindow(gh); }
    }
    if let Some(drag) = finished {
        unsafe { let _ = ReleaseCapture(); }
        if let IslandDrag::Seek(_) = drag {
            let commit_sec = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let mut st = rt.state.write().ok()?;
                let ratio = st.media.seek_drag_ratio.take()?;
                let target = (ratio.clamp(0.0, 1.0) as f64) * st.media.duration_sec.max(1.0);
                st.media.position_sec = target;
                st.media.position_updated_at = Instant::now();
                st.media.seek_hold_until = Some(Instant::now() + Duration::from_millis(1400));
                st.mark_dirty(DIRTY_ISLAND);
                Some(target)
            });
            if let Some(sec) = commit_sec {
                send_media_command(MediaCmd::SeekSeconds(sec));
            }
        }
        if let IslandDrag::WidgetToDesktop { kind, start_screen } = drag {
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                let dist = (((pt.x - start_screen.0).pow(2) + (pt.y - start_screen.1).pow(2)) as f32).sqrt();
                if dist > 20.0 {
                    let dpi = unsafe { (GetDpiForSystem() as f32 / 96.0).max(1.0) };
                    let (lw, lh) = desktop_widget_logical_size(kind, 1.0);
                    let drop_x = (pt.x as f32 / dpi - lw as f32 * 0.5).max(8.0);
                    let drop_y = (pt.y as f32 / dpi - lh as f32 * 0.5).max(48.0);
                    apply_settings_change(|s| {
                        if s.desktop_widgets.len() >= 8 {
                            s.desktop_widgets.remove(0);
                        }
                        s.desktop_widgets.push(DesktopWidgetPlacement {
                            tile: kind,
                            x: drop_x,
                            y: drop_y,
                            scale: 1.0,
                        });
                    });
                    RT.with(|c| {
                        if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                            if let Ok(mut st) = rt.state.write() {
                                st.push_hud(HudKind::Notification, "Pinned to desktop", kind.label(), None, Some(COLOR_GREEN), 2000);
                            }
                        }
                    });
                }
            }
        }
    }
}

fn tick_and_render_all() {
    // 1. Live Desktop Widget Drag Tracker (NEVER calls CreateWindowExW/SetWindowPos while holding RT borrow!)
    let drag_info = RT.with(|cell| {
        let Ok(b) = cell.try_borrow() else { return None };
        let rt = b.as_ref()?;
        if let Some(IslandDrag::WidgetToDesktop { kind, start_screen }) = rt.island_drag {
            Some((kind, start_screen, rt.drag_ghost.as_ref().map(|g| g.hwnd)))
        } else {
            None
        }
    });
    if let Some((kind, start_screen, existing_ghost)) = drag_info {
        unsafe {
            let lbtn_down = (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0;
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            if !lbtn_down {
                finish_island_drag_if_any();
            } else {
                let dist = (((pt.x - start_screen.0).pow(2) + (pt.y - start_screen.1).pow(2)) as f32).sqrt();
                if dist > 12.0 {
                    let dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);
                    let (lw, lh) = desktop_widget_logical_size(kind, 1.0);
                    let ww = (lw as f32 * dpi).round() as i32;
                    let wh = (lh as f32 * dpi).round() as i32;
                    let gx = pt.x - ww / 2;
                    let gy = pt.y - wh / 2;
                    if let Some(gh) = existing_ghost {
                        let _ = SetWindowPos(gh, HWND_TOPMOST, gx, gy, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                        RT.with(|c| {
                            if let Ok(mut b) = c.try_borrow_mut() {
                                if let Some(rt) = b.as_mut() {
                                    if let Some(g) = rt.drag_ghost.as_mut() {
                                        if let Ok(st) = rt.state.read() {
                                            let _ = render_desktop_widget_frame(&rt.gpu, &mut g.surf, &st, g.kind);
                                        }
                                        g.surf.present(false);
                                    }
                                }
                            }
                        });
                    } else if let Ok(hinst) = GetModuleHandleW(None) {
                        let cls = HSTRING::from("WinDockWidgetCls");
                        let title = HSTRING::from("WinDock Drag Preview");
                        let ex = WS_EX_NOREDIRECTIONBITMAP
                            | WS_EX_TOPMOST
                            | WS_EX_TOOLWINDOW
                            | WS_EX_NOACTIVATE
                            | windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0x0000_0020);
                        if let Ok(h) = CreateWindowExW(ex, &cls, &title, WS_POPUP, gx, gy, ww, wh, None, None, hinst, None) {
                            let attached = RT.with(|c| {
                                let Ok(mut b) = c.try_borrow_mut() else { return false };
                                let Some(rt) = b.as_mut() else { return false };
                                if let Ok(mut surf) = WindowSurface::new(&rt.gpu, h, ww as u32, wh as u32, dpi) {
                                    if let Ok(st) = rt.state.read() {
                                        let _ = render_desktop_widget_frame(&rt.gpu, &mut surf, &st, kind);
                                    }
                                    surf.present(false);
                                    rt.drag_ghost = Some(DragGhostWin { hwnd: h, surf, kind });
                                    true
                                } else {
                                    false
                                }
                            });
                            if attached {
                                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                            } else {
                                let _ = DestroyWindow(h);
                            }
                        }
                    }
                }
            }
        }
    }

    // Deferred Win32 region/visibility calls collected inside RT borrow and applied safely AFTER borrow drops!
    let mut deferred_main_rgn: Option<(HWND, (i32, i32, i32, i32, i32))> = None;
    let mut deferred_tb_rgn: Option<(HWND, (i32, i32, i32, i32, i32), Option<(i32, i32, i32, i32, i32)>)> = None;
    let mut deferred_dict_rgn: Option<(HWND, (i32, i32, i32, i32, i32))> = None;
    let mut deferred_tb_show: Option<(HWND, bool)> = None;

    RT.with(|cell| {
        let Ok(mut b) = cell.try_borrow_mut() else { return };
        let Some(rt) = b.as_mut() else { return };

        let now = Instant::now();
        let dt = now.duration_since(rt.last_frame).as_secs_f32().clamp(0.001, 0.05);

        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                let lx = (pt.x - rt.screen_origin.0) as f32 / rt.main_surf.dpi_scale;
                let ly = (pt.y - rt.screen_origin.1) as f32 / rt.main_surf.dpi_scale;
                let r = rt.hits.island_rect;
                let pad = if rt.state.read().map(|s| s.expanded).unwrap_or(false) { 18.0 } else { 10.0 };
                let inside = lx >= r.x - rt.hits.flare - pad
                    && lx <= r.x + r.w + rt.hits.flare + pad
                    && ly >= (r.y - rt.hits.flare - pad).min(0.0)
                    && ly <= r.y + r.h + rt.hits.flare + pad;
                let (tb_auto_check, tb_pos) = if let Ok(mut st) = rt.state.write() {
                    let typing_in_notch = st.ai_assistant.prompt_focused
                        || st.web_adding
                        || st.calc_focused
                        || st.note_focused
                        || (st.dictation.recording && st.dictation.target == DictationTarget::AiAgent);
                    if !inside && st.hovered && rt.island_drag.is_none() && !typing_in_notch {
                        st.hovered = false;
                        rt.hover_pt = None;
                        let _ = KillTimer(rt.main_hwnd, TIMER_HOVER_OPEN);
                        let _ = SetTimer(rt.main_hwnd, TIMER_HOVER_CLOSE, 260, None);
                    }
                    if let Some(h) = &st.active_hud {
                        if now >= h.expires_at {
                            st.active_hud = None;
                            st.needs_redraw = true;
                        }
                    }
                    if let Some((_, ct)) = st.last_copied_clip {
                        if now.duration_since(ct).as_millis() >= 1850 {
                            st.last_copied_clip = None;
                            st.mark_dirty(DIRTY_ISLAND);
                        }
                    }
                    (
                        st.settings.custom_taskbar && st.settings.taskbar_auto_hide && st.foreground_maximized,
                        st.settings.taskbar_position.clone(),
                    )
                } else {
                    (false, String::new())
                };

                // Clear taskbar hover preview once cursor leaves taskbar window
                if rt.taskbar_hover_x.is_some() {
                    if let Some(th) = rt.taskbar_hwnd {
                        let mut trc = RECT::default();
                        if GetWindowRect(th, &mut trc).is_ok() {
                            if pt.x < trc.left || pt.x > trc.right || pt.y < trc.top || pt.y > trc.bottom {
                                rt.taskbar_hover_x = None;
                                if let Ok(mut st) = rt.state.write() { st.mark_dirty(DIRTY_TASKBAR); }
                            }
                        }
                    }
                }

                // Clear dictation pill hover once cursor leaves dictation window
                if rt.dictation_hovered && rt.dictation_drag.is_none() {
                    if let Some(dh) = rt.dictation_hwnd {
                        let mut drc = RECT::default();
                        if GetWindowRect(dh, &mut drc).is_ok() {
                            if pt.x < drc.left || pt.x > drc.right || pt.y < drc.top || pt.y > drc.bottom {
                                rt.dictation_hovered = false;
                                if let Ok(mut st) = rt.state.write() { st.mark_dirty(DIRTY_DICTATION); }
                            }
                        }
                    }
                }

                // Bottom/side-edge cursor reveal when custom taskbar auto-hide is active
                if tb_auto_check {
                    let sw = GetSystemMetrics(SM_CXSCREEN);
                    let sh = GetSystemMetrics(SM_CYSCREEN);
                    let at_edge = match tb_pos.as_str() {
                        "left" => pt.x <= 8 || (rt.taskbar_edge_revealed && pt.x <= 96),
                        "right" => pt.x >= sw - 8 || (rt.taskbar_edge_revealed && pt.x >= sw - 96),
                        _ => pt.y >= sh - 8 || (rt.taskbar_edge_revealed && pt.y >= sh - 96),
                    };
                    if at_edge != rt.taskbar_edge_revealed {
                        rt.taskbar_edge_revealed = at_edge;
                        if let Some(th) = rt.taskbar_hwnd {
                            deferred_tb_show = Some((th, at_edge));
                        }
                        if let Ok(mut st) = rt.state.write() { st.mark_dirty(DIRTY_TASKBAR); }
                    }
                } else if rt.taskbar_edge_revealed {
                    rt.taskbar_edge_revealed = false;
                }
            }
        }

        let Ok(st_ro) = rt.state.read() else { return };
        let motion = st_ro.settings.motion;
        let speed = st_ro.settings.animation_speed;
        let reduce = st_ro.settings.effective_reduce_motion();
        let on_bat = !st_ro.telemetry.battery_charging;
        let expanding = st_ro.expanded;
        let target_g = compute_target_geometry(&st_ro);
        let target_x = match st_ro.settings.position {
            crate::core::config::IslandPosition::LeftEdge => {
                if st_ro.settings.shape == crate::core::config::IslandShape::Notch {
                    0.0
                } else {
                    st_ro.settings.top_gap.clamp(2.0, 24.0)
                }
            }
            crate::core::config::IslandPosition::RightEdge => {
                if st_ro.settings.shape == crate::core::config::IslandShape::Notch {
                    (OVERLAY_W as f32 - target_g.0).max(0.0)
                } else {
                    (OVERLAY_W as f32 - target_g.0 - st_ro.settings.top_gap.clamp(2.0, 24.0)).max(0.0)
                }
            }
            _ => (OVERLAY_W as f32 - target_g.0) * 0.5,
        };
        let want_tab_dot_x = active_tab_center_x(&st_ro, target_x, target_g.0);
        let eff_pos = st_ro.media.effective_position_sec();
        let want_lyric_idx = st_ro.media.active_lyric_index(eff_pos).unwrap_or(0) as f32;
        let lyric_track_key = st_ro.media.lyrics_track_key.clone();
        let hover_on_seek = rt.hover_pt.map(|(hx, hy)| {
            rt.hits.actions.iter().any(|(rect, act)| matches!(act, UiAction::DragSeek(_)) && rect.contains(hx, hy))
        }).unwrap_or(false);
        let want_scrub_hover = if matches!(rt.island_drag, Some(IslandDrag::Seek(_))) || hover_on_seek { 1.0 } else { 0.0 };
        let alttab_active = st_ro.alt_tab_active;
        let start_open = st_ro.start_menu_open;
        let dict_rec = st_ro.dictation.recording;
        let dict_tx = st_ro.dictation.transcribing;
        let music_smooth = st_ro.media.is_playing;
        let media_peak = st_ro.media.audio_peak;
        let media_spectrum = st_ro.media.spectrum;
        let audio_viz_active = music_smooth
            || (expanding && st_ro.active_tab == crate::core::config::CardPanel::Call);
        let has_ambient_pulse = st_ro.settings.idle_shows == crate::core::config::IdleFaceKind::Pet
            || rt.pet_hop > 0.01
            || st_ro.settings.surface == SurfaceLook::CandyGlass
            || st_ro.agents.iter().any(|a| a.status == AgentStatus::Working);
        let continuous_island = audio_viz_active || has_ambient_pulse;
        let pending_dirty = st_ro.dirty_mask | if st_ro.needs_redraw { DIRTY_ALL } else { 0 };
        drop(st_ro);

        rt.springs.tab_dot_x.target = want_tab_dot_x;
        rt.springs.scrub_hover.target = want_scrub_hover;
        rt.springs.art_scale.target = if music_smooth { 1.0 } else { 0.94 };
        if lyric_track_key != rt.last_lyric_track_key {
            rt.last_lyric_track_key = lyric_track_key;
            rt.springs.lyric_scroll.snap(want_lyric_idx);
        } else {
            rt.springs.lyric_scroll.target = want_lyric_idx;
        }

        let min_ms = target_frame_ms(motion, on_bat);
        let fast_interactive = rt.ctxmenu_open || start_open || alttab_active || rt.island_drag.is_some() || rt.springs.is_animating();
        let throttle_ms = if audio_viz_active || fast_interactive || pending_dirty != 0 {
            min_ms as u128
        } else if has_ambient_pulse {
            110
        } else {
            min_ms as u128
        };
        if now.duration_since(rt.last_frame).as_millis() < throttle_ms && pending_dirty == 0 && !fast_interactive {
            return;
        }
        rt.last_frame = now;

        rt.springs.set_target(target_g.0, target_g.1, target_g.2, target_g.3, target_g.4);
        let mut island_moved = rt.springs.step(dt, expanding, speed, reduce);
        let t_now = rt.start_time.elapsed().as_secs_f32();
        rt.springs.step_audio_bars(dt, t_now, music_smooth, media_peak, &media_spectrum);
        if rt.pet_hop > 0.0 {
            rt.pet_hop = (rt.pet_hop - dt * 3.0).max(0.0);
            island_moved = true;
        }

        // Step Alt+Tab 3D carousel springs at 60-120 FPS!
        let mut alttab_moved = false;
        if alttab_active {
            let sp_scale = crate::core::spring::speed_scale(speed);
            if rt.alttab_idx_spring.step(dt, SPRING_SNAPPY, sp_scale, reduce) {
                alttab_moved = true;
            }
            if rt.alttab_open_spring.step(dt, SPRING_SNAPPY, sp_scale, reduce) {
                alttab_moved = true;
            }
        }

        // Step Floating Voice Dictation Pill morph spring (`44 <-> 176 <-> 136`)!
        let want_dict_w = if dict_rec {
            176.0
        } else if dict_tx {
            136.0
        } else {
            44.0
        };
        rt.dictation_w_spring.target = want_dict_w;
        let dict_moved = rt.dictation_w_spring.step(dt, SPRING_SNAPPY, crate::core::spring::speed_scale(speed), reduce);

        let any_moved = island_moved || alttab_moved || dict_moved;
        let dragging_now = rt.island_drag.is_some() || rt.dictation_drag.is_some();
        let desired_ms = if dragging_now || alttab_moved || dict_moved || island_moved || audio_viz_active {
            min_ms.max(8).min(12) as u32
        } else if pending_dirty != 0 || dict_rec {
            min_ms.max(8).min(16) as u32
        } else if dict_tx {
            33
        } else if has_ambient_pulse {
            120
        } else {
            250
        };
        if desired_ms != rt.timer_interval_ms {
            rt.timer_interval_ms = desired_ms;
            unsafe {
                let _ = SetTimer(rt.main_hwnd, TIMER_FRAME, desired_ms, None);
            }
        }
        if let Some(save_at) = rt.pending_settings_save {
            if now >= save_at && !any_moved {
                rt.pending_settings_save = None;
                if let Ok(s) = rt.state.read().map(|st| st.settings.clone()) {
                    std::thread::spawn(move || s.save());
                }
            }
        }
        // Trim working set ONCE after startup (~12s) and at most every 180s when completely idle
        // (eliminates page-fault micro-stutters on hover/right-click that happened with 20s trimming!)
        if !any_moved && !alttab_active && !dict_rec && !rt.ctxmenu_open && !start_open {
            let should_trim = (!rt.did_startup_trim && rt.start_time.elapsed() > Duration::from_secs(12))
                || (rt.did_startup_trim && rt.last_trim.elapsed() > Duration::from_secs(180));
            if should_trim {
                rt.did_startup_trim = true;
                rt.last_trim = now;
                trim_working_set();
            }
        }

        let dirty_mask = if let Ok(mut st) = rt.state.write() {
            st.take_dirty()
        } else {
            0
        };

        // PER-WINDOW DIRTY DISPATCH: ONLY redraw & present windows that ACTUALLY changed!
        // (e.g. 60 FPS music wave ONLY draws Island; Taskbar/Menu hover ONLY draws that one window!)
        let draw_island = island_moved || continuous_island || (dirty_mask & DIRTY_ISLAND) != 0;
        let draw_settings = (dirty_mask & DIRTY_SETTINGS) != 0;
        let draw_taskbar = (dirty_mask & DIRTY_TASKBAR) != 0;
        let draw_startmenu = start_open && (dirty_mask & DIRTY_STARTMENU) != 0;
        let draw_ctxmenu = rt.ctxmenu_open && (dirty_mask & DIRTY_CTXMENU) != 0;
        let draw_alttab = alttab_active && (alttab_moved || (dirty_mask & DIRTY_ALTTAB) != 0);
        let draw_dictation = dict_moved || dict_rec || dict_tx || (dirty_mask & DIRTY_DICTATION) != 0;
        let draw_widgets = (dirty_mask & DIRTY_WIDGETS) != 0;
        let draw_chat = (dirty_mask & DIRTY_CHAT) != 0;

        if draw_island || draw_settings || draw_taskbar || draw_startmenu || draw_ctxmenu || draw_alttab || draw_dictation || draw_widgets || draw_chat {
            let t_sec = rt.start_time.elapsed().as_secs_f32();
            if let Ok(st) = rt.state.read() {
                if draw_island {
                    rt.hits = render_island_frame(
                        &rt.gpu,
                        &mut rt.main_surf,
                        rt.glass.as_ref(),
                        &st,
                        &rt.springs,
                        t_sec,
                        rt.pet_hop,
                        rt.hover_pt,
                    );
                    let mut want_rgn = compute_main_window_rgn(
                        &st,
                        rt.hits.island_rect,
                        rt.hits.flare,
                        rt.springs.radius.value,
                        rt.main_surf.dpi_scale,
                        rt.main_surf.width,
                        rt.main_surf.height,
                    );
                    if island_moved {
                        // During spring transitions, cover the union with target geometry once to avoid
                        // calling SetWindowRgn ~45 times per animation (eliminates DWM stutter).
                        let tgt_rect = Rect::new(target_x, target_g.3, target_g.0, target_g.1);
                        let tgt_rgn = compute_main_window_rgn(
                            &st,
                            tgt_rect,
                            target_g.4,
                            target_g.2,
                            rt.main_surf.dpi_scale,
                            rt.main_surf.width,
                            rt.main_surf.height,
                        );
                        want_rgn = (
                            want_rgn.0.min(tgt_rgn.0),
                            want_rgn.1.min(tgt_rgn.1),
                            want_rgn.2.max(tgt_rgn.2),
                            want_rgn.3.max(tgt_rgn.3),
                            want_rgn.4.max(tgt_rgn.4),
                        );
                        let covered = rt
                            .last_main_rgn
                            .map(|prev| {
                                prev.0 <= want_rgn.0
                                    && prev.1 <= want_rgn.1
                                    && prev.2 >= want_rgn.2
                                    && prev.3 >= want_rgn.3
                            })
                            .unwrap_or(false);
                        if !covered {
                            rt.last_main_rgn = Some(want_rgn);
                            deferred_main_rgn = Some((rt.main_hwnd, want_rgn));
                        }
                    } else if rt.last_main_rgn != Some(want_rgn) {
                        rt.last_main_rgn = Some(want_rgn);
                        deferred_main_rgn = Some((rt.main_hwnd, want_rgn));
                    }
                    rt.main_surf.present(false);
                }

                if draw_settings {
                    if let (Some(sh), Some(ss)) = (rt.settings_hwnd, rt.settings_surf.as_mut()) {
                        unsafe {
                            if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(sh).as_bool() {
                                rt.settings_hits = render_settings_frame(
                                    &rt.gpu,
                                    ss,
                                    &st,
                                    &mut rt.settings_ui,
                                    rt.settings_hover,
                                );
                                ss.present(false);
                            }
                        }
                    }
                }

                if draw_taskbar {
                    if let (Some(th), Some(ts)) = (rt.taskbar_hwnd, rt.taskbar_surf.as_mut()) {
                        unsafe {
                            if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(th).as_bool() {
                                let res = render_taskbar_frame(&rt.gpu, ts, &st, rt.taskbar_hover_x);
                                rt.taskbar_hits = res.hits;
                                rt.taskbar_start_rect = res.start_rect;
                                rt.taskbar_tray_chev_rect = res.tray_chevron_rect;
                                let bar_rgn = rect_to_px_rgn(res.bar_rect, ts.dpi_scale, ts.width, ts.height, 16.0);
                                let prev_rgn = res.preview_rect.map(|pr| rect_to_px_rgn(pr, ts.dpi_scale, ts.width, ts.height, 9.0));
                                let key = (bar_rgn, prev_rgn);
                                if rt.last_taskbar_rgn != Some(key) {
                                    rt.last_taskbar_rgn = Some(key);
                                    deferred_tb_rgn = Some((th, bar_rgn, prev_rgn));
                                }
                                ts.present(false);
                            }
                        }
                    }
                }

                if draw_startmenu {
                    if let (Some(smh), Some(sms)) = (rt.startmenu_hwnd, rt.startmenu_surf.as_mut()) {
                        unsafe {
                            if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(smh).as_bool() {
                                rt.startmenu_hits = render_start_menu_frame(&rt.gpu, sms, &st, rt.startmenu_hover, t_sec);
                                sms.present(false);
                            }
                        }
                    }
                }

                if draw_ctxmenu {
                    if let (Some(cmh), Some(cms), Some(mode)) = (rt.ctxmenu_hwnd, rt.ctxmenu_surf.as_mut(), rt.ctxmenu_mode.as_ref()) {
                        unsafe {
                            if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(cmh).as_bool() {
                                rt.ctxmenu_hits = render_context_menu_frame(&rt.gpu, cms, &st, mode, rt.ctxmenu_hover);
                                cms.present(false);
                            }
                        }
                    }
                }

                if draw_alttab {
                    if let (Some(ah), Some(asurf)) = (rt.alttab_hwnd, rt.alttab_surf.as_mut()) {
                        unsafe {
                            if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(ah).as_bool() {
                                rt.alttab_hits = render_alttab_frame(
                                    &rt.gpu,
                                    asurf,
                                    &st,
                                    rt.alttab_idx_spring.value,
                                    rt.alttab_open_spring.value,
                                );
                                asurf.present(false);
                            }
                        }
                    }
                }

                if draw_dictation {
                    if let (Some(dh), Some(ds)) = (rt.dictation_hwnd, rt.dictation_surf.as_mut()) {
                        unsafe {
                            if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(dh).as_bool() {
                                let (pill_r, hits) = render_dictation_pill_frame(
                                    &rt.gpu,
                                    ds,
                                    &st,
                                    rt.dictation_w_spring.value,
                                    rt.dictation_hovered,
                                    t_sec,
                                );
                                rt.dictation_hits = hits;
                                let pad_r = Rect::new(pill_r.x - 3.0, pill_r.y - 3.0, pill_r.w + 6.0, pill_r.h + 6.0);
                                let drgn = rect_to_px_rgn(pad_r, ds.dpi_scale, ds.width, ds.height, 24.0);
                                if rt.last_dictation_rgn != Some(drgn) {
                                    rt.last_dictation_rgn = Some(drgn);
                                    deferred_dict_rgn = Some((dh, drgn));
                                }
                                ds.present(false);
                            }
                        }
                    }
                }

                if draw_widgets {
                    for dw in &mut rt.desktop_widgets {
                        unsafe {
                            if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(dw.hwnd).as_bool() {
                                dw.hits = render_desktop_widget_frame(&rt.gpu, &mut dw.surf, &st, dw.kind);
                                dw.surf.present(false);
                            }
                        }
                    }
                }

                if draw_chat {
                    if let (Some(ch), Some(cs)) = (rt.chat_hwnd, rt.chat_surf.as_mut()) {
                        unsafe {
                            if windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(ch).as_bool() {
                                render_chat_drawer_frame(&rt.gpu, cs, &st);
                                cs.present(false);
                            }
                        }
                    }
                }
            }
        }
    });

    // Apply all deferred Win32 SetWindowRgn / ShowWindow calls cleanly OUTSIDE RT borrow!
    unsafe {
        if let Some((h, r)) = deferred_main_rgn {
            apply_round_rgn(h, r);
        }
        if let Some((h, bar, prev)) = deferred_tb_rgn {
            apply_taskbar_rgn(h, bar, prev);
        }
        if let Some((h, r)) = deferred_dict_rgn {
            apply_round_rgn(h, r);
        }
        if let Some((h, show)) = deferred_tb_show {
            let _ = ShowWindow(h, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

fn wake_render_loop_mask(mask: u32) {
    RT.with(|c| {
        if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
            if let Ok(mut st) = rt.state.write() {
                st.mark_dirty(mask);
            }
            if rt.timer_interval_ms > 16 {
                rt.timer_interval_ms = 16;
                unsafe { let _ = SetTimer(rt.main_hwnd, TIMER_FRAME, 16, None); }
            }
        }
    });
    post_ui_wake();
}

fn wake_render_loop() {
    wake_render_loop_mask(DIRTY_ALL);
}

fn toggle_expand() {
    RT.with(|c| {
        if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
            if let Ok(mut st) = rt.state.write() {
                st.expanded = !st.expanded;
                if st.expanded && !st.settings.open_on_last {
                    st.active_tab = if st.media.is_playing {
                        crate::core::config::CardPanel::Media
                    } else {
                        crate::core::config::CardPanel::Widgets
                    };
                }
                st.needs_redraw = true;
            }
            if rt.timer_interval_ms > 16 {
                rt.timer_interval_ms = 16;
                unsafe { let _ = SetTimer(rt.main_hwnd, TIMER_FRAME, 16, None); }
            }
        }
    });
}

fn browse_wallpaper_video_async() {
    let st_clone = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).map(|rt| rt.state.clone()));
    if let Some(st_arc) = st_clone {
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            let ps = r#"Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = 'Videos|*.mp4;*.mov;*.mkv;*.webm;*.wmv;*.avi'; if ($d.ShowDialog() -eq 'OK') { Write-Output $d.FileName }"#;
            if let Ok(out) = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", ps])
                .creation_flags(0x0800_0000)
                .output()
            {
                let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path.is_empty() {
                    if let Ok(mut st) = st_arc.write() {
                        st.settings.live_wallpaper_file = path;
                        st.settings.live_wallpaper = true;
                        st.settings.save();
                        st.mark_dirty(DIRTY_SETTINGS);
                    }
                    crate::core::state::notify_ui_wakeup();
                }
            }
        });
    }
}

fn apply_settings_change(mut f: impl FnMut(&mut Settings)) {
    let mut move_win: Option<(HWND, i32, i32)> = None;
    RT.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut() {
            if let Some(rt) = b.as_mut() {
                if let Ok(mut st) = rt.state.write() {
                    let prev = (st.settings.position, st.settings.edge_margin, st.settings.side_position_percent);
                    f(&mut st.settings);
                    st.settings.save();
                    st.needs_redraw = true;
                    if !st.settings.effective_reduce_motion() {
                        rt.springs.pulse.impulse(0.6);
                    }
                    let cur = (st.settings.position, st.settings.edge_margin, st.settings.side_position_percent);
                    if cur != prev {
                        let (ox, oy) = overlay_origin(&st.settings, rt.main_surf.dpi_scale);
                        rt.screen_origin = (ox, oy);
                        rt.last_main_rgn = None;
                        move_win = Some((rt.main_hwnd, ox, oy));
                    }
                }
                if rt.timer_interval_ms > 16 {
                    rt.timer_interval_ms = 16;
                    unsafe { let _ = SetTimer(rt.main_hwnd, TIMER_FRAME, 16, None); }
                }
            }
        }
    });
    if let Some((mh, ox, oy)) = move_win {
        unsafe {
            let _ = SetWindowPos(mh, HWND_TOPMOST, ox, oy, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    sync_companions();
}

fn handle_ui_action(act: UiAction) {
    match act {
        UiAction::Expand => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() { st.expanded = true; st.mark_dirty(DIRTY_ISLAND); }
            }
        }),
        UiAction::OpenTab(p) => {
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    let dir = if let Ok(mut st) = rt.state.write() {
                        let tabs = enabled_tabs(&st);
                        let old_i = tabs.iter().position(|t| *t == st.active_tab).unwrap_or(0) as isize;
                        let new_i = tabs.iter().position(|t| *t == p).unwrap_or(0) as isize;
                        let changed = st.active_tab != p;
                        st.expanded = true;
                        st.active_tab = p;
                        st.settings.last_panel = p;
                        st.audio_dropdown = AudioDropdown::None;
                        st.mark_dirty(DIRTY_ISLAND);
                        if changed { Some(if new_i >= old_i { 1.0 } else { -1.0 }) } else { None }
                    } else {
                        None
                    };
                    if let Some(d) = dir {
                        rt.springs.trigger_tab_transition(d);
                    }
                    if rt.timer_interval_ms > 16 {
                        rt.timer_interval_ms = 16;
                        unsafe { let _ = SetTimer(rt.main_hwnd, TIMER_FRAME, 16, None); }
                    }
                }
            });
        }
        UiAction::SelectTab(p) => {
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    let dir = if let Ok(mut st) = rt.state.write() {
                        let tabs = enabled_tabs(&st);
                        let old_i = tabs.iter().position(|t| *t == st.active_tab).unwrap_or(0) as isize;
                        let new_i = tabs.iter().position(|t| *t == p).unwrap_or(0) as isize;
                        let changed = st.active_tab != p;
                        st.expanded = true;
                        st.active_tab = p;
                        st.settings.last_panel = p;
                        st.audio_dropdown = AudioDropdown::None;
                        st.web_adding = false;
                        st.ai_assistant.prompt_focused = false;
                        st.calc_focused = false;
                        st.note_focused = false;
                        st.mark_dirty(DIRTY_ISLAND);
                        if changed { Some(if new_i >= old_i { 1.0 } else { -1.0 }) } else { None }
                    } else {
                        None
                    };
                    if let Some(d) = dir {
                        rt.springs.trigger_tab_transition(d);
                    }
                    rt.pending_settings_save = Some(Instant::now() + Duration::from_millis(650));
                    if rt.timer_interval_ms > 12 {
                        rt.timer_interval_ms = 8;
                        unsafe { let _ = SetTimer(rt.main_hwnd, TIMER_FRAME, 8, None); }
                    }
                }
            });
        }
        UiAction::OpenSettings => open_settings_window(),
        UiAction::MediaPrev => send_media_command(MediaCmd::Previous),
        UiAction::MediaPlayPause => send_media_command(MediaCmd::TogglePlayPause),
        UiAction::MediaNext => send_media_command(MediaCmd::Next),
        UiAction::MediaSeek(ratio) => {
            let sec = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return 0.0 };
                let Some(rt) = b.as_ref() else { return 0.0 };
                let target = if let Ok(mut st) = rt.state.write() {
                    let t = (ratio as f64 * st.media.duration_sec.max(1.0)).clamp(0.0, st.media.duration_sec.max(1.0));
                    st.media.position_sec = t;
                    st.media.position_updated_at = Instant::now();
                    st.media.seek_hold_until = Some(Instant::now() + Duration::from_millis(1400));
                    st.needs_redraw = true;
                    t
                } else {
                    0.0
                };
                target
            });
            send_media_command(MediaCmd::SeekSeconds(sec));
        }
        UiAction::DragSeek(_) | UiAction::DragVolume(_) | UiAction::DragAppVolume(_, _) | UiAction::DragBrightness(_) | UiAction::DragWidget(_) => {}
        UiAction::CyclePillVis => apply_settings_change(|s| {
            s.visualizer = if s.visualizer == PillVisualizer::Bars { PillVisualizer::Pixels } else { PillVisualizer::Bars };
        }),
        UiAction::OpenShelfFile(i) => {
            let path = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.state.read().ok().and_then(|s| s.shelf.get(i).map(|f| f.path.clone()))));
            if let Some(p) = path { shell_open(&p); }
        }
        UiAction::RevealShelfFile(i) => {
            let path = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.state.read().ok().and_then(|s| s.shelf.get(i).map(|f| f.path.clone()))));
            if let Some(p) = path { reveal_in_explorer(&p); }
        }
        UiAction::RemoveShelfFile(i) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    if i < st.shelf.len() {
                        st.shelf.remove(i);
                        st.mark_dirty(DIRTY_ISLAND);
                    }
                }
            }
        }),
        UiAction::ClearShelf => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() { st.shelf.clear(); st.needs_redraw = true; }
            }
        }),
        UiAction::CopyClip(i) => {
            let clip_info = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let st = rt.state.read().ok()?;
                st.clipboard.get(i).map(|x| (x.id, x.text.clone()))
            });
            if let Some((clip_id, txt)) = clip_info {
                write_clipboard_text(&txt);
                let preview: String = txt.trim().replace('\n', " ").chars().take(42).collect();
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            st.last_copied_clip = Some((clip_id, Instant::now()));
                            st.push_hud(HudKind::Copied, "Copied to clipboard", preview, None, Some(COLOR_GREEN), 2000);
                        }
                    }
                });
            }
        }
        UiAction::CopySnippet(i) => {
            let txt_opt = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let st = rt.state.read().ok()?;
                st.settings.snippets.get(i).cloned()
            });
            if let Some(txt) = txt_opt {
                write_clipboard_text(&txt);
                let preview: String = txt.trim().replace('\n', " ").chars().take(42).collect();
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            st.push_hud(HudKind::Copied, "Copied snippet", preview, None, Some(COLOR_GREEN), 2000);
                        }
                    }
                });
            }
        }
        UiAction::PinClip(i) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    if let Some(item) = st.clipboard.get_mut(i) {
                        item.pinned = !item.pinned;
                        let msg = if item.pinned { "Pinned entry" } else { "Unpinned entry" };
                        save_clipboard_history(&st);
                        st.push_hud(HudKind::Notification, msg, "", None, Some(COLOR_GREEN), 1400);
                    }
                }
            }
        }),
        UiAction::DeleteClip(i) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    if i < st.clipboard.len() {
                        st.clipboard.remove(i);
                        if st.clipboard_scroll > 0 && st.clipboard_scroll >= st.clipboard.len() {
                            st.clipboard_scroll = st.clipboard.len().saturating_sub(1);
                        }
                        save_clipboard_history(&st);
                        st.push_hud(HudKind::Notification, "Removed clipboard entry", "", None, Some(COLOR_AMBER), 1400);
                    }
                }
            }
        }),
        UiAction::ScrollClipboard(dir) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    let page_sz = if st.settings.clipboard_list_layout { 6usize } else { 3usize };
                    let max_off = st.clipboard.len().saturating_sub(page_sz);
                    if dir > 0 {
                        st.clipboard_scroll = (st.clipboard_scroll + page_sz).min(max_off);
                    } else {
                        st.clipboard_scroll = st.clipboard_scroll.saturating_sub(page_sz);
                    }
                    st.mark_dirty(DIRTY_ISLAND);
                }
            }
        }),
        UiAction::SetClipFilter(f) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.clipboard_filter = f;
                    st.clipboard_scroll = 0;
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::ClearClipboard => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    let before = st.clipboard.len();
                    st.clipboard.retain(|e| e.pinned);
                    if st.clipboard.len() == before {
                        st.clipboard.clear();
                    }
                    save_clipboard_history(&st);
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::ToggleClipLayout => apply_settings_change(|s| s.clipboard_list_layout = !s.clipboard_list_layout),
        UiAction::ToggleTimer => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() { st.timer_running = !st.timer_running; st.needs_redraw = true; }
            }
        }),
        UiAction::ResetTimer => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.timer_running = false;
                    st.timer_break = false;
                    st.timer_remaining_secs = st.settings.focus_minutes * 60;
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::AdjustTimer(delta_mins) => {
            RT.with(|c| {
                if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(mut st) = rt.state.write() {
                        if st.timer_break {
                            let next = (st.settings.break_minutes as i32 + delta_mins).clamp(1, 30) as u32;
                            st.settings.break_minutes = next;
                            if !st.timer_running {
                                st.timer_remaining_secs = next * 60;
                            } else {
                                st.timer_remaining_secs = (st.timer_remaining_secs as i32 + delta_mins * 60).clamp(60, 1800) as u32;
                            }
                        } else {
                            let next = (st.settings.focus_minutes as i32 + delta_mins).clamp(1, 90) as u32;
                            st.settings.focus_minutes = next;
                            if !st.timer_running {
                                st.timer_remaining_secs = next * 60;
                            } else {
                                st.timer_remaining_secs = (st.timer_remaining_secs as i32 + delta_mins * 60).clamp(60, 5400) as u32;
                            }
                        }
                        st.settings.save();
                        st.needs_redraw = true;
                    }
                }
            });
        }
        UiAction::ToggleTodo(id) => apply_settings_change(|s| {
            if let Some(td) = s.todos.iter_mut().find(|t| t.id == id) { td.done = !td.done; }
        }),
        UiAction::AddTodo => {
            let clip_text = read_clipboard_text()
                .map(|s| s.trim().replace(['\r', '\n'], " "))
                .filter(|s| !s.is_empty() && s.len() <= 80);
            apply_settings_change(|s| {
                let next_id = s.todos.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                let text = clip_text.clone().unwrap_or_else(|| format!("Task {}", next_id));
                s.todos.insert(0, TodoItem { id: next_id, text, done: false });
            });
        }
        UiAction::AddQuickReminder(title) => apply_settings_change(|s| {
            s.reminders.push(ReminderItem { id: now_epoch() as u64, title: title.clone(), due_epoch_secs: now_epoch() + 900, repeat: "once".into(), fired: false });
        }),
        UiAction::CycleWidgetSlot(slot) => apply_settings_change(|s| {
            if slot < s.chosen_widgets.len() {
                let cur = WidgetKind::ALL.iter().position(|w| *w == s.chosen_widgets[slot]).unwrap_or(0);
                s.chosen_widgets[slot] = WidgetKind::ALL[(cur + 1) % WidgetKind::ALL.len()];
            }
        }),
        UiAction::SpawnDesktopWidget(wk) => apply_settings_change(|s| {
            if s.desktop_widgets.iter().any(|d| d.tile == wk) {
                s.desktop_widgets.retain(|d| d.tile != wk);
            } else {
                let n = s.desktop_widgets.len();
                s.desktop_widgets.push(DesktopWidgetPlacement {
                    tile: wk,
                    x: 80.0 + (n % 4) as f32 * 284.0,
                    y: 120.0 + (n / 4) as f32 * 130.0,
                    scale: 1.0,
                });
            }
        }),
        UiAction::OpenPhoto => {
            let path_opt = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let mut st = rt.state.write().ok()?;
                if st.photo_paths.is_empty() {
                    return None;
                }
                let idx = st.photo_index % st.photo_paths.len();
                let p = st.photo_paths[idx].clone();
                st.photo_index = (idx + 1) % st.photo_paths.len();
                st.needs_redraw = true;
                Some(p)
            });
            if let Some(p) = path_opt {
                shell_open(&p);
            }
        }
        UiAction::FocusCalc => {
            let mh = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                if let Ok(mut st) = rt.state.write() {
                    st.calc_focused = true;
                    st.note_focused = false;
                    st.ai_assistant.prompt_focused = false;
                    st.web_adding = false;
                    st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                }
                Some(rt.main_hwnd)
            });
            if let Some(h) = mh {
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h); }
            }
        }
        UiAction::CopyCalcAnswer => {
            let ans = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let st = rt.state.read().ok()?;
                Some(crate::core::calc::evaluate_expression(&st.calc_input, &st.currency_rates))
            });
            if let Some(a) = ans.filter(|s| !s.is_empty() && s != "…") {
                write_clipboard_text(&a);
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            st.calc_focused = false;
                            st.push_hud(HudKind::Copied, "Copied answer", format!("= {}", a), None, Some(COLOR_GREEN), 1800);
                        }
                    }
                });
            }
        }
        UiAction::FocusNote => {
            let mh = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                if let Ok(mut st) = rt.state.write() {
                    st.note_focused = true;
                    st.calc_focused = false;
                    st.ai_assistant.prompt_focused = false;
                    st.web_adding = false;
                    st.mark_dirty(DIRTY_ISLAND | DIRTY_WIDGETS);
                }
                Some(rt.main_hwnd)
            });
            if let Some(h) = mh {
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h); }
            }
        }
        UiAction::SetVolume(v) => {
            set_master_volume(v);
            RT.with(|c| {
                if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(mut st) = rt.state.write() {
                        st.telemetry.volume = v;
                        st.telemetry.muted = v < 0.5;
                        st.needs_redraw = true;
                    }
                }
            });
        }
        UiAction::SetBrightness(v) => {
            set_display_brightness(v);
            RT.with(|c| {
                if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(mut st) = rt.state.write() {
                        st.telemetry.brightness = v;
                        if st.settings.show_brightness_hud {
                            st.push_hud(HudKind::Brightness, format!("Brightness {:.0}%", v), "Display", Some(v), Some(COLOR_YELLOW), 1600);
                        } else {
                            st.needs_redraw = true;
                        }
                    }
                }
            });
        }
        UiAction::ToggleMute => {
            let m = toggle_master_mute().unwrap_or(false);
            RT.with(|c| {
                if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(mut st) = rt.state.write() { st.telemetry.muted = m; st.needs_redraw = true; }
                }
            });
        }
        UiAction::ToggleMicMute => {
            let m = toggle_mic_mute().unwrap_or(false);
            RT.with(|c| {
                if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(mut st) = rt.state.write() { st.telemetry.mic_muted = m; st.needs_redraw = true; }
                }
            });
        }
        UiAction::CycleAudioOutput => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                cycle_audio_output(&rt.state);
            }
        }),
        UiAction::CycleAudioInput => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                crate::integrations::system::cycle_audio_input(&rt.state);
            }
        }),
        UiAction::ToggleAudioDropdown(dd) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.audio_dropdown = if st.audio_dropdown == dd { AudioDropdown::None } else { dd };
                    st.mark_dirty(DIRTY_ISLAND);
                }
            }
        }),
        UiAction::CloseAudioDropdown => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.audio_dropdown = AudioDropdown::None;
                    st.mark_dirty(DIRTY_ISLAND);
                }
            }
        }),
        UiAction::SelectAudioOutput(id) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                crate::integrations::system::select_audio_endpoint(&rt.state, id, false);
            }
        }),
        UiAction::SelectAudioInput(id) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                crate::integrations::system::select_audio_endpoint(&rt.state, id, true);
            }
        }),
        UiAction::SetAppVolume(key, vol) => {
            RT.with(|c| {
                if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(mut st) = rt.state.write() {
                        for s in &mut st.telemetry.audio_sessions {
                            if s.key == key {
                                s.volume = vol;
                                if vol >= 0.5 {
                                    s.muted = false;
                                }
                            }
                        }
                        st.mark_dirty(DIRTY_ISLAND);
                    }
                }
            });
            std::thread::spawn(move || {
                crate::integrations::system::set_app_session_volume(&key, vol);
            });
        }
        UiAction::ToggleAppMute(key) => {
            let new_m = crate::integrations::system::toggle_app_session_mute(&key);
            RT.with(|c| {
                if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(mut st) = rt.state.write() {
                        for s in &mut st.telemetry.audio_sessions {
                            if s.key == key {
                                s.muted = new_m.unwrap_or(!s.muted);
                            }
                        }
                        st.mark_dirty(DIRTY_ISLAND);
                    }
                }
            });
        }
        UiAction::ScrollAudioSessions(dir) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    let max_off = st.telemetry.audio_sessions.len().saturating_sub(3);
                    if dir > 0 {
                        st.audio_sessions_scroll = (st.audio_sessions_scroll + 1).min(max_off);
                    } else {
                        st.audio_sessions_scroll = st.audio_sessions_scroll.saturating_sub(1);
                    }
                    st.mark_dirty(DIRTY_ISLAND);
                }
            }
        }),
        UiAction::ToggleShape => apply_settings_change(|s| {
            s.shape = if s.shape == IslandShape::Notch { IslandShape::Island } else { IslandShape::Notch };
        }),
        UiAction::ToggleGameStrip => apply_settings_change(|s| s.game_strip_everywhere = !s.game_strip_everywhere),
        UiAction::ToggleTaskbar => apply_settings_change(|s| {
            s.custom_taskbar = !s.custom_taskbar;
            s.hide_windows_taskbar = s.custom_taskbar;
        }),
        UiAction::ToggleAltTab => apply_settings_change(|s| s.alt_tab_animation = !s.alt_tab_animation),
        UiAction::TakeScreenshot => {
            let st_arc = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                if let Ok(mut st) = rt.state.write() {
                    st.expanded = false;
                    st.mark_dirty(DIRTY_ISLAND);
                }
                Some(rt.state.clone())
            });
            if let Some(st) = st_arc {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(95));
                    let _ = capture_screenshot_to_shelf(&st);
                });
            }
        }
        UiAction::SnipArea => shell_open("ms-screenclip:"),
        UiAction::PickColor => start_color_picker(),
        UiAction::LaunchSlot(i) => {
            let target = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .and_then(|st| st.settings.launch_apps.get(i).cloned())
            });
            if let Some(t) = target.filter(|s| !s.is_empty()) {
                shell_open(&t);
            }
        }
        UiAction::ClearNotices => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.notices.clear();
                    st.notices_scroll = 0;
                    st.mark_dirty(DIRTY_ISLAND | DIRTY_TASKBAR);
                }
            }
        }),
        UiAction::DeleteNotice(i) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    if i < st.notices.len() {
                        st.notices.remove(i);
                        let max_off = st.notices.len().saturating_sub(3);
                        if st.notices_scroll > max_off {
                            st.notices_scroll = max_off;
                        }
                        st.mark_dirty(DIRTY_ISLAND | DIRTY_TASKBAR);
                    }
                }
            }
        }),
        UiAction::MarkAllNoticesRead => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    for n in &mut st.notices {
                        n.unread = false;
                    }
                    st.mark_dirty(DIRTY_ISLAND | DIRTY_TASKBAR);
                }
            }
        }),
        UiAction::ScrollNotices(dir) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    let max_off = st.notices.len().saturating_sub(3);
                    if dir > 0 {
                        st.notices_scroll = (st.notices_scroll + 1).min(max_off);
                    } else {
                        st.notices_scroll = st.notices_scroll.saturating_sub(1);
                    }
                    st.mark_dirty(DIRTY_ISLAND);
                }
            }
        }),
        UiAction::OpenNotice(i) => {
            let open_info = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let mut st = rt.state.write().ok()?;
                let n = st.notices.get_mut(i)?;
                n.unread = false;
                let res = (n.app.clone(), n.action_path.clone());
                st.mark_dirty(DIRTY_ISLAND | DIRTY_TASKBAR);
                Some(res)
            });
            if let Some((app_name, path_opt)) = open_info {
                if let Some(p) = path_opt.filter(|s| !s.is_empty()) {
                    shell_open(&p);
                } else {
                    crate::integrations::system::focus_window_by_app_name(&app_name);
                }
            }
        }
        UiAction::FocusAgent(i) => {
            let h_opt = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .and_then(|s| s.agents.get(i).map(|a| a.window_hwnd))
            });
            if let Some(h) = h_opt.filter(|&x| x != 0) {
                focus_window(h);
            }
        }
        UiAction::ReplyAgent(i, reply) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                let hwnd = rt.state.read().ok().and_then(|s| s.agents.get(i).map(|a| a.window_hwnd)).unwrap_or(0);
                let reply_c = reply.clone();
                if hwnd != 0 {
                    std::thread::spawn(move || { let _ = send_terminal_reply(hwnd, &reply_c); });
                }
                if let Ok(mut st) = rt.state.write() {
                    if let Some(ag) = st.agents.get_mut(i) {
                        ag.status = AgentStatus::Working;
                        ag.detail = format!("Replied: {}", reply);
                    }
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::StopAgent(i) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                let hwnd = rt.state.read().ok().and_then(|s| s.agents.get(i).map(|a| a.window_hwnd)).unwrap_or(0);
                if hwnd != 0 {
                    std::thread::spawn(move || { let _ = send_terminal_escape(hwnd); });
                }
                if let Ok(mut st) = rt.state.write() {
                    if let Some(ag) = st.agents.get_mut(i) {
                        ag.status = AgentStatus::Done;
                        ag.detail = "Stopped".into();
                    }
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::ClearAgents => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    let before = st.agents.len();
                    st.agents.retain(|a| a.status == AgentStatus::Working);
                    if st.agents.len() == before {
                        st.agents.clear();
                    }
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::TestAgent => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.agents.insert(0, AgentSession {
                        id: format!("ag-{}", now_epoch()),
                        kind: "antigravity".into(),
                        name: "Antigravity".into(),
                        title: "windock".into(),
                        status: AgentStatus::Waiting,
                        tool_label: "Asking".into(),
                        detail: "Ready to run release benchmark. Proceed?".into(),
                        cwd: String::new(),
                        transcript_path: None,
                        last_messages: Vec::new(),
                        files_edited: 14,
                        files_read: 26,
                        commands_run: 5,
                        searches: 4,
                        web_lookups: 0,
                        updated_epoch: now_epoch(),
                        window_hwnd: 0,
                    });
                    st.push_hud(HudKind::Notification, "Antigravity needs you", "Ready to run release benchmark", None, Some(COLOR_AMBER), 3400);
                }
            }
        }),
        UiAction::SetAgentsSubTab(sub) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.ai_assistant.sub_tab = sub;
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::FocusAiPrompt => {
            let hwnd_opt = RT.with(|c| {
                let b = c.try_borrow().ok()?;
                let rt = b.as_ref()?;
                if let Ok(mut st) = rt.state.write() {
                    st.ai_assistant.prompt_focused = true;
                    st.web_adding = false;
                    st.needs_redraw = true;
                }
                Some(rt.main_hwnd)
            });
            if let Some(h) = hwnd_opt {
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h); }
            }
        }
        UiAction::DictateAiPrompt => {
            let st_arc = RT.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|rt| rt.state.clone())));
            if let Some(arc) = st_arc {
                toggle_dictation(arc, DictationTarget::AiAgent);
            }
        }
        UiAction::ToggleDictationPill => apply_settings_change(|s| s.voice_dictation_pill = !s.voice_dictation_pill),
        UiAction::SetAiControlMode(ctl) => apply_settings_change(|s| s.ai_control_mode = ctl),
        UiAction::RunAiPrompt => {
            let task_info = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let st_arc = rt.state.clone();
                let (prompt, ctl) = {
                    let mut st = st_arc.write().ok()?;
                    let p = st.ai_assistant.prompt.trim().to_string();
                    if p.is_empty() {
                        return None;
                    }
                    st.ai_assistant.prompt_focused = false;
                    (p, st.settings.ai_control_mode)
                };
                Some((st_arc, prompt, ctl))
            });
            if let Some((st_arc, prompt, ctl)) = task_info {
                start_ai_agent_task(st_arc, prompt, ctl);
            }
        }
        UiAction::StopAiPrompt => {
            let st_arc = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).map(|rt| rt.state.clone()));
            cancel_ai_agent(st_arc.as_ref());
        }
        UiAction::CopyAiAnswer => {
            let ans = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .map(|s| s.ai_assistant.answer.clone())
                    .unwrap_or_default()
            });
            if !ans.is_empty() {
                write_clipboard_text(&ans);
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            st.push_hud(HudKind::Copied, "Copied AI answer", ans.chars().take(36).collect::<String>(), None, Some(COLOR_GREEN), 1600);
                        }
                    }
                });
            }
        }
        UiAction::OpenAiSettings => {
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    rt.settings_ui.page = SettingsPage::AiAgents;
                    rt.settings_ui.scroll_y = 0.0;
                }
            });
            open_settings_window();
        }
        UiAction::OpenWebPin(i) => {
            // CRITICAL: Extract URL string BEFORE calling shell_open so RT RefCell is NEVER borrowed re-entrantly!
            let url = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .and_then(|s| s.settings.web_pins.get(i).map(|w| w.url.clone()))
            });
            if let Some(u) = url {
                let normalized = if u.starts_with("http://") || u.starts_with("https://") {
                    u
                } else {
                    format!("https://{}", u)
                };
                shell_open(&normalized);
            }
        }
        UiAction::ToggleWebEdit => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.web_edit_mode = !st.web_edit_mode;
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::StartAddWebPin => {
            let hwnd_opt = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                if let Ok(mut st) = rt.state.write() {
                    st.web_adding = true;
                    st.ai_assistant.prompt_focused = false;
                    st.web_input_buf.clear();
                    st.needs_redraw = true;
                }
                Some(rt.main_hwnd)
            });
            if let Some(h) = hwnd_opt {
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h); }
            }
        }
        UiAction::CancelAddWebPin => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.web_adding = false;
                    st.web_input_buf.clear();
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::PasteWebPinUrl => {
            if let Some(clip) = read_clipboard_text() {
                let clean = clip.trim().replace(['\r', '\n'], "");
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            st.web_input_buf = clean;
                            st.needs_redraw = true;
                        }
                    }
                });
            }
        }
        UiAction::CommitAddWebPin => {
            let raw = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.write().ok())
                    .map(|mut st| {
                        let s = st.web_input_buf.trim().to_string();
                        st.web_input_buf.clear();
                        st.web_adding = false;
                        st.needs_redraw = true;
                        s
                    })
                    .unwrap_or_default()
            });
            if !raw.is_empty() {
                let (title, raw_url) = if let Some((t, u)) = raw.split_once('|') {
                    (t.trim().to_string(), u.trim().to_string())
                } else {
                    let host = raw
                        .trim_start_matches("https://")
                        .trim_start_matches("http://")
                        .trim_start_matches("www.")
                        .split('/')
                        .next()
                        .unwrap_or(&raw);
                    let base = host.split('.').next().unwrap_or(host);
                    let mut chars = base.chars();
                    let nice = match chars.next() {
                        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                        None => "Site".into(),
                    };
                    (nice, raw.clone())
                };
                let url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                    raw_url
                } else {
                    format!("https://{}", raw_url)
                };
                apply_settings_change(|s| {
                    s.web_pins.push(WebPin { title: title.clone(), url: url.clone(), color: String::new() });
                });
            }
        }
        UiAction::DeleteWebPin(i) => apply_settings_change(|s| {
            if i < s.web_pins.len() {
                s.web_pins.remove(i);
            }
        }),
        UiAction::MoveWebPinLeft(i) => apply_settings_change(|s| {
            if i > 0 && i < s.web_pins.len() {
                s.web_pins.swap(i - 1, i);
            }
        }),
        UiAction::CycleWebPinColor(i) => apply_settings_change(|s| {
            const COLORS: &[&str] = &["#0a84ff", "#ff375f", "#30d158", "#bf5af2", "#ff9f0a", "#64d2ff", "#ff6b81"];
            if let Some(p) = s.web_pins.get_mut(i) {
                let idx = COLORS.iter().position(|c| c.eq_ignore_ascii_case(&p.color)).unwrap_or(0);
                p.color = COLORS[(idx + 1) % COLORS.len()].to_string();
            }
        }),
        UiAction::ToggleChatDrawer => apply_settings_change(|s| s.chat_overlay = !s.chat_overlay),
        UiAction::ToggleDeck => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.phone_deck.deck_enabled = !st.phone_deck.deck_enabled;
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::RegeneratePhonePin => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    let salt = (now_epoch() as u64).wrapping_mul(6364136223846793005) ^ (st.phone_deck.paired_devices.len() as u64);
                    st.phone_deck.regenerate_pin(salt);
                    let pin_fmt = st.phone_deck.formatted_pin();
                    st.push_hud(HudKind::Notification, "New pairing PIN", format!("PIN: {} · expires in 5m", pin_fmt), None, Some(COLOR_GREEN), 3200);
                }
            }
        }),
        UiAction::ApprovePhonePair(pair_id) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    let salt = (now_epoch() as u64).wrapping_mul(6364136223846793005) ^ st.hud_seq;
                    if let Some(dev_name) = st.phone_deck.approve_pending_pair(&pair_id, salt) {
                        st.push_hud(HudKind::DeviceConnected, format!("{} paired", dev_name), "Phone remote connected", None, Some(COLOR_GREEN), 2400);
                    }
                    st.mark_dirty(DIRTY_ISLAND);
                }
            }
        }),
        UiAction::DenyPhonePair(pair_id) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.phone_deck.deny_pending_pair(&pair_id);
                    if st.active_hud.as_ref().map(|h| h.kind == HudKind::DeviceConnected).unwrap_or(false) {
                        st.active_hud = None;
                    }
                    st.mark_dirty(DIRTY_ISLAND);
                }
            }
        }),
        UiAction::CopyPhoneUrl => {
            let url_opt = RT.with(|c| {
                c.try_borrow().ok().as_deref().and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .and_then(|s| s.phone_deck.phone_server_url.clone())
            });
            if let Some(u) = url_opt {
                write_clipboard_text(&u);
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() {
                            st.push_hud(HudKind::Copied, "Phone URL copied", u, None, Some(COLOR_GREEN), 1800);
                        }
                    }
                });
            }
        }
        UiAction::RevokePhone(idx) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    if idx < st.phone_deck.paired_devices.len() {
                        let name = st.phone_deck.paired_devices.remove(idx).name;
                        st.mark_dirty(DIRTY_ISLAND);
                        st.push_hud(HudKind::Notification, "Phone disconnected", name, None, Some(COLOR_AMBER), 2200);
                    }
                }
            }
        }),
        UiAction::TogglePhoneClipShare => apply_settings_change(|s| s.phone_share_copied_text = !s.phone_share_copied_text),
        UiAction::DismissHud => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() { st.active_hud = None; st.needs_redraw = true; }
            }
        }),
        UiAction::SnoozeReminder => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    let title = st.active_hud.as_ref().map(|h| h.title.clone()).unwrap_or_else(|| "Reminder".into());
                    st.active_hud = None;
                    st.settings.reminders.push(ReminderItem { id: now_epoch() as u64, title, due_epoch_secs: now_epoch() + 600, repeat: "once".into(), fired: false });
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::PetClick => RT.with(|c| {
            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                rt.pet_hop = 1.0;
                if let Ok(mut st) = rt.state.write() { st.needs_redraw = true; }
            }
        }),
        UiAction::TourNext => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.tour_step = match st.tour_step { Some(n) if n < 2 => Some(n + 1), _ => None };
                    st.needs_redraw = true;
                }
            }
        }),
        UiAction::TourSkip => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() { st.tour_step = None; st.needs_redraw = true; }
            }
        }),
    }
    wake_render_loop();
}

/* ==================== PIXEL-EXACT 15-PAGE SETTINGS WINDOW ==================== */
fn open_settings_window() {
    let existing = RT.with(|cell| {
        let Ok(mut b) = cell.try_borrow_mut() else { return None };
        let rt = b.as_mut()?;
        rt.settings_ui.refresh_agents();
        if let Ok(mut st) = rt.state.write() {
            st.needs_redraw = true;
        }
        rt.settings_hwnd
    });
    if let Some(hwnd) = existing {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
        }
        wake_render_loop();
        return;
    }

    // Create settings HWND completely OUTSIDE any RT borrow so re-entrant WM_* messages can NEVER panic!
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let sys_dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);
        let spx_w = (SETTINGS_W as f32 * sys_dpi).round() as i32;
        let spx_h = (SETTINGS_H as f32 * sys_dpi).round() as i32;
        let cls = HSTRING::from("WinDockSettingsCls");
        let title = HSTRING::from("WinDock Settings");
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            &cls,
            &title,
            WS_POPUP,
            ((sw - spx_w) / 2).max(0),
            ((sh - spx_h) / 2).max(0),
            spx_w,
            spx_h,
            None,
            None,
            hinst,
            None,
        ) else {
            return;
        };
        let dpi = (GetDpiForWindow(hwnd) as f32 / 96.0).max(1.0);
        let px_w = (SETTINGS_W as f32 * dpi).round() as u32;
        let px_h = (SETTINGS_H as f32 * dpi).round() as u32;
        if (dpi - sys_dpi).abs() > 0.01 {
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                ((sw - px_w as i32) / 2).max(0),
                ((sh - px_h as i32) / 2).max(0),
                px_w as i32,
                px_h as i32,
                SWP_NOACTIVATE,
            );
        }
        let ok = RT.with(|cell| {
            let Ok(mut b) = cell.try_borrow_mut() else { return false };
            let Some(rt) = b.as_mut() else { return false };
            if let Ok(surf) = WindowSurface::new(&rt.gpu, hwnd, px_w, px_h, dpi) {
                rt.settings_hwnd = Some(hwnd);
                rt.settings_surf = Some(surf);
                if let Ok(mut st) = rt.state.write() {
                    st.needs_redraw = true;
                }
                true
            } else {
                false
            }
        });
        if ok {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
        } else {
            let _ = DestroyWindow(hwnd);
        }
    }
    wake_render_loop();
}

unsafe extern "system" fn settings_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, settings_wndproc_inner)
}
unsafe fn settings_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let slider_upd = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                let sc = rt.settings_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                let (dx, dy) = (x / sc, y / sc);
                rt.settings_hover = Some((dx, dy));
                if let Some((track, sid)) = rt.settings_ui.dragging_slider {
                    let frac = ((dx - track.x) / track.w).clamp(0.0, 1.0);
                    return Some((sid, frac));
                }
                None
            });
            if let Some((sid, frac)) = slider_upd {
                apply_slider_value(sid, frac);
            } else {
                wake_render_loop_mask(DIRTY_SETTINGS);
            }
            return LRESULT(0);
        }

        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16 as i16) as f32;
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    if rt.settings_ui.open_dropdown.is_some() && rt.settings_ui.dropdown_max_scroll > 0 {
                        if delta < 0.0 {
                            rt.settings_ui.dropdown_scroll = (rt.settings_ui.dropdown_scroll + 2).min(rt.settings_ui.dropdown_max_scroll);
                        } else {
                            rt.settings_ui.dropdown_scroll = rt.settings_ui.dropdown_scroll.saturating_sub(2);
                        }
                    } else {
                        rt.settings_ui.scroll_y =
                            (rt.settings_ui.scroll_y - delta * 0.45).clamp(0.0, rt.settings_ui.max_scroll);
                        rt.settings_ui.open_dropdown = None;
                    }
                }
            });
            wake_render_loop_mask(DIRTY_SETTINGS);
            return LRESULT(0);
        }

        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let (act, is_drag_bar, click_x) = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return (None, false, 0.0) };
                let Some(rt) = b.as_mut() else { return (None, false, 0.0) };
                let sc = rt.settings_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                let (dx, dy) = (x / sc, y / sc);
                let hit = rt.settings_hits.iter().find(|(r, _)| r.contains(dx, dy)).map(|(_, a)| a.clone());
                if hit.is_none() {
                    rt.settings_ui.open_dropdown = None;
                    rt.settings_ui.search_focused = false;
                    rt.settings_ui.recording_hotkey = None;
                }
                (hit, dy < 48.0, dx)
            });
            if let Some(a) = act {
                if let SettingsAction::SliderDrag(track, sid, _) = a {
                    let frac = ((click_x - track.x) / track.w).clamp(0.0, 1.0);
                    SetCapture(hwnd);
                    RT.with(|c| {
                        if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                            rt.settings_ui.dragging_slider = Some((track, sid));
                        }
                    });
                    apply_slider_value(sid, frac);
                } else {
                    handle_settings_action(hwnd, a);
                }
            } else if is_drag_bar {
                let _ = ReleaseCapture();
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            }
            wake_render_loop();
            return LRESULT(0);
        }

        WM_LBUTTONUP => {
            let was = RT.with(|c| {
                c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()).and_then(|rt| rt.settings_ui.dragging_slider.take()).is_some()
            });
            if was {
                let _ = ReleaseCapture();
            }
            return LRESULT(0);
        }

        WM_CHAR => {
            let ch = char::from_u32(wparam.0 as u32);
            if let Some(ch) = ch {
                if ch >= ' ' && ch != '\x7f' {
                    RT.with(|c| {
                        if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                            if rt.settings_ui.recording_hotkey.is_some() {
                                return;
                            }
                            if rt.settings_ui.search_focused {
                                rt.settings_ui.search_query.push(ch);
                                rt.settings_ui.scroll_y = 0.0;
                            } else if rt.settings_ui.active_field.is_some() {
                                rt.settings_ui.field_buf.push(ch);
                            }
                        }
                    });
                    wake_render_loop();
                }
            }
            return LRESULT(0);
        }

        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            // 1. Hotkey recorder mode
            let rec_action = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.settings_ui.recording_hotkey.clone()));
            if let Some(action_id) = rec_action {
                if vk == 0x1B {
                    RT.with(|c| { if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) { rt.settings_ui.recording_hotkey = None; } });
                } else if vk == 0x08 {
                    apply_settings_change(|s| s.set_hotkey(&action_id, String::new()));
                    RT.with(|c| {
                        if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                            rt.settings_ui.recording_hotkey = None;
                            if let Ok(st) = rt.state.read() {
                                sync_global_hotkeys(rt.main_hwnd, &st.settings);
                            }
                        }
                    });
                } else if let Some(key_name) = vk_to_key_name(vk) {
                    let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                    let alt = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                    let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                    if ctrl || alt || shift {
                        let mut parts = Vec::new();
                        if ctrl { parts.push("Ctrl"); }
                        if alt { parts.push("Alt"); }
                        if shift { parts.push("Shift"); }
                        parts.push(&key_name);
                        let gesture = parts.join("+");
                        apply_settings_change(|s| s.set_hotkey(&action_id, gesture.clone()));
                        RT.with(|c| {
                            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                                rt.settings_ui.recording_hotkey = None;
                                if let Ok(st) = rt.state.read() {
                                    sync_global_hotkeys(rt.main_hwnd, &st.settings);
                                }
                                rt.settings_ui.set_status(format!("Saved shortcut: {}", gesture));
                            }
                        });
                    }
                }
                wake_render_loop();
                return LRESULT(0);
            }

            // 2. Search box & active text field editing (Backspace, Enter, Escape, Ctrl+V)
            let commit_id: Option<TextFieldId> = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                if vk == 0x1B {
                    rt.settings_ui.search_focused = false;
                    rt.settings_ui.active_field = None;
                    rt.settings_ui.open_dropdown = None;
                    return None;
                }
                if vk == 0x08 {
                    if rt.settings_ui.search_focused {
                        rt.settings_ui.search_query.pop();
                    } else if rt.settings_ui.active_field.is_some() {
                        rt.settings_ui.field_buf.pop();
                    }
                    return None;
                }
                if ctrl && vk == b'V' as u32 {
                    if let Some(clip) = read_clipboard_text() {
                        let one_line = clip.replace(['\r', '\n'], " ");
                        if rt.settings_ui.search_focused {
                            rt.settings_ui.search_query.push_str(&one_line);
                        } else if rt.settings_ui.active_field.is_some() {
                            rt.settings_ui.field_buf.push_str(&one_line);
                        }
                    }
                    return None;
                }
                if vk == 0x0D {
                    return rt.settings_ui.active_field.take();
                }
                None
            });
            if let Some(fid) = commit_id {
                handle_settings_action(hwnd, SettingsAction::CommitTextField(fid));
            }
            wake_render_loop();
            return LRESULT(0);
        }

        WM_CLOSE => {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn vk_to_key_name(vk: u32) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some((vk as u8 as char).to_string()),
        0x20 => Some("Space".into()),
        0x09 => Some("Tab".into()),
        0x70..=0x7B => Some(format!("F{}", vk - 0x6F)),
        _ => None,
    }
}

fn apply_slider_value(sid: SliderId, frac: f32) {
    let lerp = |a: f32, b: f32| a + (b - a) * frac.clamp(0.0, 1.0);
    apply_settings_change(|s| match sid {
        SliderId::GlassBlur => s.glass_blur = lerp(0.0, 100.0).round(),
        SliderId::Corners => s.corner_roundness = lerp(0.0, 100.0).round(),
        SliderId::Size => s.size_percent = lerp(80.0, 140.0).round(),
        SliderId::OpenSize => s.open_size_percent = lerp(80.0, 140.0).round(),
        SliderId::TopGap => s.top_gap = lerp(0.0, 24.0).round(),
        SliderId::EdgeMargin => s.edge_margin = lerp(0.0, 80.0).round(),
        SliderId::SidePosition => s.side_position_percent = lerp(10.0, 90.0).round(),
        SliderId::HoverDelay => s.hover_delay_ms = (lerp(0.0, 600.0) / 10.0).round() as u32 * 10,
        SliderId::DockSize => s.taskbar_dock_size = lerp(100.0, 180.0).round(),
        SliderId::NotificationSeconds => s.notification_seconds = lerp(2.0, 15.0).round() as u32,
        SliderId::ClipboardSize => s.clipboard_history_size = lerp(6.0, 100.0).round() as usize,
        SliderId::ClipboardHours => s.clipboard_keep_hours = lerp(1.0, 48.0).round() as u32,
        SliderId::FocusMinutes => s.focus_minutes = lerp(5.0, 90.0).round() as u32,
        SliderId::BreakMinutes => s.break_minutes = lerp(1.0, 30.0).round() as u32,
        SliderId::DayClockSize => s.day_clock_size = lerp(60.0, 160.0).round(),
        SliderId::WallpaperHue => s.live_wallpaper_hue = lerp(-180.0, 180.0).round(),
        SliderId::WallpaperSat => s.live_wallpaper_saturation = lerp(0.0, 200.0).round(),
        SliderId::WallpaperBright => s.live_wallpaper_brightness = lerp(-50.0, 50.0).round(),
        SliderId::WallpaperContrast => s.live_wallpaper_contrast = lerp(50.0, 200.0).round(),
        SliderId::ChatOpacity => s.chat_opacity = lerp(0.0, 100.0).round() as u8,
        SliderId::ChatTextSize => s.chat_text_size = lerp(11.0, 22.0).round(),
        SliderId::AiMaxSteps => s.ai_max_steps = lerp(3.0, 25.0).round() as u32,
    });
    if matches!(sid, SliderId::FocusMinutes | SliderId::BreakMinutes) {
        RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    if !st.timer_running {
                        st.timer_remaining_secs = if st.timer_break {
                            st.settings.break_minutes * 60
                        } else {
                            st.settings.focus_minutes * 60
                        };
                        st.needs_redraw = true;
                    }
                }
            }
        });
    }
}

fn handle_settings_action(hwnd: HWND, act: SettingsAction) {
    // Close dropdown automatically when picking anything other than ToggleDropdown
    if !matches!(act, SettingsAction::ToggleDropdown(_)) {
        RT.with(|c| {
            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                rt.settings_ui.open_dropdown = None;
            }
        });
    }

    match act {
        SettingsAction::Close => unsafe { let _ = ShowWindow(hwnd, SW_HIDE); },
        SettingsAction::FocusSearch => RT.with(|c| {
            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                rt.settings_ui.search_focused = true;
                rt.settings_ui.active_field = None;
                rt.settings_ui.recording_hotkey = None;
            }
        }),
        SettingsAction::ClearSearch => RT.with(|c| {
            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                rt.settings_ui.search_query.clear();
                rt.settings_ui.scroll_y = 0.0;
            }
        }),
        SettingsAction::SelectPage(pg) => {
            let fetch_st = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                rt.settings_ui.page = pg;
                rt.settings_ui.scroll_y = 0.0;
                rt.settings_ui.search_query.clear();
                rt.settings_ui.search_focused = false;
                rt.settings_ui.active_field = None;
                rt.settings_ui.recording_hotkey = None;
                if pg == SettingsPage::AiAgents {
                    rt.settings_ui.refresh_agents();
                    let need_fetch = rt.state.read().ok().map(|st| {
                        st.ai_assistant.fetched_models.is_empty()
                            && !st.ai_assistant.models_fetching
                            && (!st.settings.ai_api_key.trim().is_empty()
                                || matches!(st.settings.ai_provider.as_str(), "9router" | "ollama" | "custom")
                                || !st.settings.ai_base_url.trim().is_empty())
                    }).unwrap_or(false);
                    if need_fetch {
                        return Some(rt.state.clone());
                    }
                }
                None
            });
            if let Some(st_arc) = fetch_st {
                fetch_live_models_async(st_arc);
            }
        }
        SettingsAction::ToggleDropdown(dd) => RT.with(|c| {
            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                rt.settings_ui.open_dropdown = if rt.settings_ui.open_dropdown == Some(dd) { None } else { Some(dd) };
                rt.settings_ui.dropdown_scroll = 0;
            }
        }),
        SettingsAction::PickLanguage(lang) => apply_settings_change(|s| s.language = lang.clone()),
        SettingsAction::PickWindowTextSize(sz) => apply_settings_change(|s| s.window_text_size = sz),
        SettingsAction::PickFont(f) => apply_settings_change(|s| s.font = f.clone()),
        SettingsAction::PickIdleShows(k) => apply_settings_change(|s| s.idle_shows = k),
        SettingsAction::PickMonitor(m) => apply_settings_change(|s| s.all_monitors = m == "every"),
        SettingsAction::SliderDrag(_, _, _) => {}
        SettingsAction::FocusTextField(fid, cur) => RT.with(|c| {
            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                rt.settings_ui.search_focused = false;
                rt.settings_ui.recording_hotkey = None;
                let init_buf = if fid == TextFieldId::AiApiKey { String::new() } else { cur };
                rt.settings_ui.active_field = Some(fid);
                rt.settings_ui.field_buf = init_buf;
            }
        }),
        SettingsAction::CommitTextField(fid) => {
            let val = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).map(|rt| rt.settings_ui.field_buf.trim().to_string()).unwrap_or_default());
            if fid == TextFieldId::NewCustomAgent {
                handle_settings_action(hwnd, SettingsAction::AddCustomAgent);
                return;
            }
            apply_settings_change(|s| match &fid {
                TextFieldId::WeatherLocation => s.weather_location = val.clone(),
                TextFieldId::CalendarIcs => s.calendar_ics_url = val.clone(),
                TextFieldId::WorldClock(i) if *i < 3 => s.world_clock_cities[*i] = val.clone(),
                TextFieldId::CountdownTitle => s.countdown_title = val.clone(),
                TextFieldId::CountdownDate => s.countdown_date = val.clone(),
                TextFieldId::Currencies => s.currency_watch = val.clone(),
                TextFieldId::SitesWatch => s.sites_watch = val.clone(),
                TextFieldId::PingHost => if !val.is_empty() { s.ping_host = val.clone(); },
                TextFieldId::PhotosFolder => s.photos_folder = val.clone(),
                TextFieldId::ObsPort => if let Ok(p) = val.parse::<u16>() { s.obs_port = p; },
                TextFieldId::ObsPassword => s.obs_password = val.clone(),
                TextFieldId::ChatTwitch => s.chat_twitch = val.clone(),
                TextFieldId::ChatYouTube => s.chat_youtube = val.clone(),
                TextFieldId::ExportFolders => s.export_folders = val.clone(),
                TextFieldId::TickerSymbols => s.ticker_symbols = val.clone(),
                TextFieldId::LaunchSlot(i) if *i < 6 => s.launch_apps[*i] = val.clone(),
                TextFieldId::WallpaperFile => s.live_wallpaper_file = val.clone(),
                TextFieldId::AiApiKey => if !val.is_empty() { s.ai_api_key = val.clone(); },
                TextFieldId::AiModel => s.ai_model = val.clone(),
                TextFieldId::AiBaseUrl => s.ai_base_url = val.clone(),
                _ => {}
            });
            if matches!(
                fid,
                TextFieldId::WeatherLocation
                    | TextFieldId::CalendarIcs
                    | TextFieldId::Currencies
                    | TextFieldId::SitesWatch
                    | TextFieldId::PingHost
                    | TextFieldId::PhotosFolder
                    | TextFieldId::TickerSymbols
            ) {
                trigger_feeds_refresh();
            }
            if matches!(fid, TextFieldId::AiApiKey | TextFieldId::AiBaseUrl) {
                let st_arc = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).map(|rt| rt.state.clone()));
                if let Some(st_arc) = st_arc {
                    if let Ok(mut st) = st_arc.write() {
                        st.ai_assistant.fetched_models.clear();
                    }
                    fetch_live_models_async(st_arc);
                }
            }
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    rt.settings_ui.set_status("Saved");
                }
            });
        }

        // General & Accessibility
        SettingsAction::ToggleRunAtStartup => apply_settings_change(|s| {
            s.run_at_startup = !s.run_at_startup;
            set_run_at_startup(s.run_at_startup);
        }),
        SettingsAction::ToggleSlimCovered => apply_settings_change(|s| s.slim_when_covered = !s.slim_when_covered),
        SettingsAction::SetOpenOnLast(v) => apply_settings_change(|s| s.open_on_last = v),
        SettingsAction::ToggleProcessorDrawing => apply_settings_change(|s| s.processor_drawing = !s.processor_drawing),
        SettingsAction::SetHigherContrastMode(m) => apply_settings_change(|s| {
            s.higher_contrast_mode = m;
            s.higher_contrast = m.unwrap_or(false);
        }),
        SettingsAction::SetReduceMotionMode(m) => apply_settings_change(|s| {
            s.reduce_motion_mode = m;
            s.reduce_motion = m.unwrap_or(false);
        }),
        SettingsAction::ToggleLongerNotices => apply_settings_change(|s| s.longer_notices = !s.longer_notices),

        // Appearance
        SettingsAction::SetSurface(v) => apply_settings_change(|s| s.surface = v),
        SettingsAction::SetAccent(v) => apply_settings_change(|s| s.accent = v),
        SettingsAction::SetShape(v) => apply_settings_change(|s| s.shape = v),
        SettingsAction::SetPet(v) => apply_settings_change(|s| { s.idle_pet = v; s.idle_shows = crate::core::config::IdleFaceKind::Pet; }),
        SettingsAction::SetMotion(v) => apply_settings_change(|s| s.motion = v),
        SettingsAction::SetVisualizer(v) => apply_settings_change(|s| s.visualizer = v),
        SettingsAction::SetMusicAlbumBg(v) => apply_settings_change(|s| s.music_album_bg = v),

        // Island
        SettingsAction::SetPosition(v) => apply_settings_change(|s| s.position = v),
        SettingsAction::ToggleHiddenUntilHover => apply_settings_change(|s| s.hidden_until_hover = !s.hidden_until_hover),
        SettingsAction::SetSpeed(v) => apply_settings_change(|s| s.animation_speed = v),
        SettingsAction::ToggleReverseScroll => apply_settings_change(|s| s.reverse_island_scroll = !s.reverse_island_scroll),
        SettingsAction::ToggleHideFromCaptures => apply_settings_change(|s| s.hide_from_captures = !s.hide_from_captures),
        SettingsAction::ToggleGlassInRecordings => apply_settings_change(|s| s.glass_in_recordings = !s.glass_in_recordings),
        SettingsAction::AddAppRule(proc_name, beh) => apply_settings_change(|s| {
            if !s.app_rules.iter().any(|r| r.process_name.eq_ignore_ascii_case(&proc_name)) {
                s.app_rules.push(AppRule { process_name: proc_name.clone(), behaviour: beh });
            }
        }),
        SettingsAction::CycleAppRule(idx) => apply_settings_change(|s| {
            if let Some(r) = s.app_rules.get_mut(idx) {
                r.behaviour = match r.behaviour {
                    AppRuleBehaviour::Normal => AppRuleBehaviour::Slim,
                    AppRuleBehaviour::Slim => AppRuleBehaviour::Hide,
                    AppRuleBehaviour::Hide => AppRuleBehaviour::Game,
                    AppRuleBehaviour::Game => AppRuleBehaviour::Normal,
                };
            }
        }),
        SettingsAction::RemoveAppRule(idx) => apply_settings_change(|s| {
            if idx < s.app_rules.len() { s.app_rules.remove(idx); }
        }),

        // Taskbar (turning WinDock Taskbar ON automatically replaces the Windows Taskbar!)
        SettingsAction::ToggleTaskbar => apply_settings_change(|s| {
            s.custom_taskbar = !s.custom_taskbar;
            s.hide_windows_taskbar = s.custom_taskbar;
        }),
        SettingsAction::SetTaskbarStyle(v) => apply_settings_change(|s| s.taskbar_style = v),
        SettingsAction::SetTaskbarPos(v) => apply_settings_change(|s| s.taskbar_position = v.clone()),
        SettingsAction::ToggleTaskbarAutoHide => apply_settings_change(|s| s.taskbar_auto_hide = !s.taskbar_auto_hide),
        SettingsAction::ToggleTaskbarEveryScreen => apply_settings_change(|s| s.taskbar_every_screen = !s.taskbar_every_screen),
        SettingsAction::ToggleTaskbarOwnScreen => apply_settings_change(|s| s.taskbar_apps_on_own_screen = !s.taskbar_apps_on_own_screen),
        SettingsAction::ToggleTaskbarDock => apply_settings_change(|s| s.taskbar_dock = !s.taskbar_dock),
        SettingsAction::ToggleTaskbarPreviews => apply_settings_change(|s| s.taskbar_previews = !s.taskbar_previews),
        SettingsAction::ToggleTaskbarNumKeys => apply_settings_change(|s| s.taskbar_number_keys = !s.taskbar_number_keys),
        SettingsAction::ToggleOwnStart => apply_settings_change(|s| s.own_start = !s.own_start),
        SettingsAction::ToggleAllTrayIcons => apply_settings_change(|s| s.taskbar_all_tray_icons = !s.taskbar_all_tray_icons),
        SettingsAction::OpenWinTaskbarSettings => shell_open("ms-settings:taskbar"),
        SettingsAction::ToggleHideWinTaskbar => apply_settings_change(|s| {
            s.hide_windows_taskbar = !s.hide_windows_taskbar;
            set_windows_taskbar_visible(!s.hide_windows_taskbar);
        }),
        SettingsAction::ToggleAutoHideTaskbarOnSide => apply_settings_change(|s| s.auto_hide_taskbar_on_side = !s.auto_hide_taskbar_on_side),
        SettingsAction::ToggleAltTab => apply_settings_change(|s| s.alt_tab_animation = !s.alt_tab_animation),
        SettingsAction::SetAltTabStyle(v) => apply_settings_change(|s| s.alt_tab_style = v),

        // Panels
        SettingsAction::ToggleVolumeHud => apply_settings_change(|s| s.show_volume_hud = !s.show_volume_hud),
        SettingsAction::ToggleReplaceVolumeFlyout => apply_settings_change(|s| s.replace_volume_flyout = !s.replace_volume_flyout),
        SettingsAction::ToggleBrightnessHud => apply_settings_change(|s| s.show_brightness_hud = !s.show_brightness_hud),
        SettingsAction::ToggleBatteryHud => apply_settings_change(|s| s.show_battery_hud = !s.show_battery_hud),
        SettingsAction::ToggleBatteryEstimate => apply_settings_change(|s| s.show_battery_estimate = !s.show_battery_estimate),
        SettingsAction::ToggleBluetoothHud => apply_settings_change(|s| s.show_bluetooth_hud = !s.show_bluetooth_hud),
        SettingsAction::ToggleLockKeysHud => apply_settings_change(|s| s.show_lock_keys_hud = !s.show_lock_keys_hud),
        SettingsAction::ToggleMirrorNotices => apply_settings_change(|s| s.mirror_notifications = !s.mirror_notifications),
        SettingsAction::ToggleNoticesTab => apply_settings_change(|s| s.notifications_panel = !s.notifications_panel),
        SettingsAction::ToggleNoticeClockTime => apply_settings_change(|s| s.notice_clock_time = !s.notice_clock_time),
        SettingsAction::ToggleLyrics => apply_settings_change(|s| s.show_lyrics = !s.show_lyrics),
        SettingsAction::ToggleTitleInPill => apply_settings_change(|s| s.title_in_pill = !s.title_in_pill),
        SettingsAction::SetMediaSourceMode(v) => apply_settings_change(|s| s.media_source_mode = v.clone()),
        SettingsAction::ToggleShelf => apply_settings_change(|s| s.shelf_enabled = !s.shelf_enabled),
        SettingsAction::ToggleCapturesToShelf => apply_settings_change(|s| s.captures_to_shelf = !s.captures_to_shelf),
        SettingsAction::TogglePhoneShare => apply_settings_change(|s| s.phone_share = !s.phone_share),
        SettingsAction::TogglePhoneCopiedText => apply_settings_change(|s| s.phone_share_copied_text = !s.phone_share_copied_text),
        SettingsAction::ToggleClipboard => apply_settings_change(|s| s.clipboard_enabled = !s.clipboard_enabled),
        SettingsAction::SetClipboardList(v) => apply_settings_change(|s| s.clipboard_list_layout = v),
        SettingsAction::AddSnippet => {
            if let Some(txt) = read_clipboard_text().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                apply_settings_change(|s| {
                    if !s.snippets.contains(&txt) {
                        s.snippets.insert(0, txt.clone());
                    }
                });
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                        rt.settings_ui.set_status("Saved clipboard text as snippet");
                    }
                });
            }
        }
        SettingsAction::RemoveSnippet(i) => apply_settings_change(|s| { if i < s.snippets.len() { s.snippets.remove(i); } }),
        SettingsAction::TogglePrivacyIndicator => apply_settings_change(|s| s.show_privacy_indicator = !s.show_privacy_indicator),
        SettingsAction::ToggleDownloads => apply_settings_change(|s| s.show_download_activity = !s.show_download_activity),
        SettingsAction::ToggleControlsTab => apply_settings_change(|s| s.controls_panel = !s.controls_panel),
        SettingsAction::ToggleWebTab => apply_settings_change(|s| s.web_panel = !s.web_panel),
        SettingsAction::ToggleDeckTab => apply_settings_change(|s| s.deck_panel = !s.deck_panel),
        SettingsAction::ToggleLauncherTab => apply_settings_change(|s| s.launcher_panel = !s.launcher_panel),
        SettingsAction::ToggleRecordMic => apply_settings_change(|s| s.record_microphone = !s.record_microphone),
        SettingsAction::ToggleRecordPcSound => apply_settings_change(|s| s.record_pc_sound = !s.record_pc_sound),

        // Widgets
        SettingsAction::ToggleWidget(w) => apply_settings_change(|s| {
            if let Some(pos) = s.chosen_widgets.iter().position(|x| *x == w) {
                if s.chosen_widgets.len() > 1 { s.chosen_widgets.remove(pos); }
            } else {
                if s.chosen_widgets.len() >= 4 { s.chosen_widgets.remove(0); }
                s.chosen_widgets.push(w);
            }
        }),
        SettingsAction::ToggleDesktopWidget(w) => apply_settings_change(|s| {
            if s.desktop_widgets.iter().any(|d| d.tile == w) {
                s.desktop_widgets.retain(|d| d.tile != w);
            } else {
                let n = s.desktop_widgets.len();
                s.desktop_widgets.push(DesktopWidgetPlacement {
                    tile: w,
                    x: 80.0 + (n % 4) as f32 * 284.0,
                    y: 120.0 + (n / 4) as f32 * 130.0,
                    scale: 1.0,
                });
            }
        }),
        SettingsAction::ToggleLockDesktopWidgets => apply_settings_change(|s| s.lock_desktop_widgets = !s.lock_desktop_widgets),
        SettingsAction::ClearDesktopWidgets => apply_settings_change(|s| s.desktop_widgets.clear()),
        SettingsAction::SetDayClockStyle(v) => apply_settings_change(|s| s.day_clock_style = v),
        SettingsAction::SetDayClockColor(v) => apply_settings_change(|s| s.day_clock_color = v.clone()),
        SettingsAction::ToggleWeatherFahrenheit => apply_settings_change(|s| s.weather_fahrenheit = !s.weather_fahrenheit),
        SettingsAction::SetWeatherColourful(v) => apply_settings_change(|s| s.weather_colourful = v),
        SettingsAction::SetTimeFormat(v) => apply_settings_change(|s| {
            s.time_format_mode = v.clone();
            s.time_format_24h = s.effective_24h();
        }),
        SettingsAction::SetNetworkBits(v) => apply_settings_change(|s| s.network_in_bits = v),
        SettingsAction::SetStatsTempUnit(f) => apply_settings_change(|s| s.stats_fahrenheit = Some(f)),

        // Wallpaper
        SettingsAction::ToggleLiveWallpaper => {
            let need_pick = RT.with(|c| {
                c.try_borrow().ok().as_deref().and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .map(|s| !s.settings.live_wallpaper && s.settings.live_wallpaper_file.trim().is_empty())
                    .unwrap_or(false)
            });
            if need_pick {
                browse_wallpaper_video_async();
            } else {
                apply_settings_change(|s| s.live_wallpaper = !s.live_wallpaper);
            }
        }
        SettingsAction::BrowseWallpaperVideo => {
            browse_wallpaper_video_async();
        }
        SettingsAction::ResetWallpaperColors => apply_settings_change(|s| {
            s.live_wallpaper_hue = 0.0;
            s.live_wallpaper_saturation = 100.0;
            s.live_wallpaper_brightness = 0.0;
            s.live_wallpaper_contrast = 100.0;
        }),

        // Calls
        SettingsAction::ToggleCallTimer => apply_settings_change(|s| s.show_call_activity = !s.show_call_activity),
        SettingsAction::ToggleMicHud => apply_settings_change(|s| s.show_mic_hud = !s.show_mic_hud),
        SettingsAction::ToggleCallTab => apply_settings_change(|s| s.call_tab = !s.call_tab),
        SettingsAction::ToggleMeetingClock => apply_settings_change(|s| s.meeting_countdown = !s.meeting_countdown),

        // Streaming
        SettingsAction::ToggleObs => apply_settings_change(|s| s.obs_enabled = !s.obs_enabled),
        SettingsAction::ToggleObsAuto => apply_settings_change(|s| s.obs_auto = !s.obs_auto),
        SettingsAction::ToggleChatOverlay => apply_settings_change(|s| s.chat_overlay = !s.chat_overlay),
        SettingsAction::ToggleChatPopups => apply_settings_change(|s| s.chat_popups = !s.chat_popups),

        // Gaming
        SettingsAction::ToggleGamerOverlay => apply_settings_change(|s| s.gamer_overlay = !s.gamer_overlay),
        SettingsAction::ToggleHideFullscreen => apply_settings_change(|s| s.hide_in_fullscreen = !s.hide_in_fullscreen),
        SettingsAction::ToggleGameStripEverywhere => apply_settings_change(|s| s.game_strip_everywhere = !s.game_strip_everywhere),
        SettingsAction::ToggleGameStripFullscreen => apply_settings_change(|s| s.game_strip_fullscreen = !s.game_strip_fullscreen),
        SettingsAction::ToggleOverlayFps => apply_settings_change(|s| s.overlay_fps = !s.overlay_fps),
        SettingsAction::ToggleOverlayCpu => apply_settings_change(|s| s.overlay_cpu = !s.overlay_cpu),
        SettingsAction::ToggleOverlayGpu => apply_settings_change(|s| s.overlay_gpu = !s.overlay_gpu),
        SettingsAction::ToggleOverlayRam => apply_settings_change(|s| s.overlay_ram = !s.overlay_ram),
        SettingsAction::ToggleOverlayNet => apply_settings_change(|s| s.overlay_network = !s.overlay_network),
        SettingsAction::ToggleOverlayUp => apply_settings_change(|s| s.overlay_upload = !s.overlay_upload),
        SettingsAction::ToggleOverlayClock => apply_settings_change(|s| s.overlay_clock = !s.overlay_clock),
        SettingsAction::ToggleOverlayBars => apply_settings_change(|s| s.overlay_bars = !s.overlay_bars),
        SettingsAction::SetStripBg(v) => apply_settings_change(|s| s.game_strip_background = v),

        // AI Agents (BYOK Vision/Control + REAL CLI hook writing + .windock-backup + live Test!)
        SettingsAction::ToggleAgents => apply_settings_change(|s| s.agents_enabled = !s.agents_enabled),
        SettingsAction::ToggleAgentsNotifyDone => apply_settings_change(|s| s.agents_notify_done = !s.agents_notify_done),
        SettingsAction::SetAiProvider(prov) => {
            apply_settings_change(|s| {
                s.ai_provider = prov.clone();
                s.ai_model = default_model_for_provider(&prov).to_string();
                let def_url = default_base_url_for_provider(&prov);
                if !def_url.is_empty() || matches!(prov.as_str(), "openai" | "gemini" | "anthropic") {
                    s.ai_base_url = def_url.to_string();
                }
            });
            let st_arc = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                rt.settings_ui.dropdown_scroll = 0;
                rt.settings_ui.set_status(format!("Provider switched to {}", crate::integrations::ai_agent::provider_label(&prov)));
                Some(rt.state.clone())
            });
            if let Some(st_arc) = st_arc {
                if let Ok(mut st) = st_arc.write() {
                    st.ai_assistant.fetched_models.clear();
                }
                fetch_live_models_async(st_arc);
            }
        }
        SettingsAction::SetAiModel(model) => {
            apply_settings_change(|s| s.ai_model = model.clone());
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    rt.settings_ui.set_status(format!("Model: {}", model));
                }
            });
        }
        SettingsAction::RefreshAiModels => {
            let st_arc = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                rt.settings_ui.set_status("Fetching live models from endpoint...");
                Some(rt.state.clone())
            });
            if let Some(st_arc) = st_arc {
                fetch_live_models_async(st_arc);
            }
        }
        SettingsAction::ToggleAiIncludeScreen => apply_settings_change(|s| s.ai_include_screen = !s.ai_include_screen),
        SettingsAction::ConnectAgent(prov) => {
            let port = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.state.read().ok().map(|s| s.settings.notify_port)).unwrap_or(47823));
            let res = connect_agent(prov, port);
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    rt.settings_ui.refresh_agents();
                    match res {
                        Ok(m) => rt.settings_ui.set_status(format!("{} (backup saved to .windock-backup)", m)),
                        Err(e) => rt.settings_ui.set_status(format!("Could not connect: {}", e)),
                    }
                }
            });
        }
        SettingsAction::DisconnectAgent(prov) => {
            let res = disconnect_agent(prov);
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    rt.settings_ui.refresh_agents();
                    match res {
                        Ok(m) => rt.settings_ui.set_status(m),
                        Err(e) => rt.settings_ui.set_status(format!("Error: {}", e)),
                    }
                }
            });
        }
        SettingsAction::AddCustomAgent => {
            let name = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                if rt.settings_ui.active_field == Some(TextFieldId::NewCustomAgent) {
                    let s = rt.settings_ui.field_buf.trim().to_string();
                    rt.settings_ui.field_buf.clear();
                    rt.settings_ui.active_field = None;
                    Some(s)
                } else {
                    None
                }
            });
            if let Some(n) = name.filter(|s| !s.is_empty()) {
                apply_settings_change(|s| {
                    if !s.custom_agents.iter().any(|a| a.eq_ignore_ascii_case(&n)) && s.custom_agents.len() < 8 {
                        s.custom_agents.push(n.clone());
                    }
                });
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                        rt.settings_ui.expanded_custom_setup = Some(n);
                    }
                });
            }
        }
        SettingsAction::ToggleCustomSetup(name) => RT.with(|c| {
            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                rt.settings_ui.expanded_custom_setup =
                    if rt.settings_ui.expanded_custom_setup.as_deref() == Some(name.as_str()) { None } else { Some(name) };
            }
        }),
        SettingsAction::CopyCustomSnippet(name) => {
            let port = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.state.read().ok().map(|s| s.settings.notify_port)).unwrap_or(47823));
            write_clipboard_text(&custom_agent_snippet(&name, port));
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    rt.settings_ui.set_status("Copied. Paste it into your agent.");
                }
            });
        }
        SettingsAction::TestCustomAgent(name) => {
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    rt.settings_ui.set_status("Look at the island… (working → done)");
                    fire_custom_agent_test(rt.state.clone(), name);
                }
            });
        }
        SettingsAction::RemoveCustomAgent(name) => {
            apply_settings_change(|s| s.custom_agents.retain(|a| a != &name));
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    rt.settings_ui.set_status(format!("Removed {}.", name));
                }
            });
        }

        // Tools
        SettingsAction::ToggleVoiceDictationPill => apply_settings_change(|s| s.voice_dictation_pill = !s.voice_dictation_pill),
        SettingsAction::ToggleNightLightWarning => apply_settings_change(|s| s.color_work_warning = !s.color_work_warning),
        SettingsAction::ToggleMediaInfoOnDrop => apply_settings_change(|s| s.media_info_on_drop = !s.media_info_on_drop),
        SettingsAction::ToggleNotifyEndpoint => apply_settings_change(|s| s.notify_endpoint = !s.notify_endpoint),
        SettingsAction::SetReminderSound(v) => apply_settings_change(|s| s.reminder_sound = v.clone()),
        SettingsAction::AddQuickReminder => {
            apply_settings_change(|s| {
                s.reminders.push(ReminderItem { id: now_epoch() as u64, title: "Reminder".into(), due_epoch_secs: now_epoch() + 900, repeat: "once".into(), fired: false });
            });
            RT.with(|c| { if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) { rt.settings_ui.set_status("Reminder set for 15 min from now"); } });
        }
        SettingsAction::AddTickerPreset(sym) => {
            apply_settings_change(|s| {
                if !s.ticker_symbols.to_ascii_uppercase().contains(&sym) {
                    if !s.ticker_symbols.trim().is_empty() { s.ticker_symbols.push_str(", "); }
                    s.ticker_symbols.push_str(&sym);
                }
            });
            trigger_feeds_refresh();
        }

        // Keys
        SettingsAction::StartRecordHotkey(action_id) => RT.with(|c| {
            if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                rt.settings_ui.recording_hotkey = Some(action_id);
                rt.settings_ui.search_focused = false;
                rt.settings_ui.active_field = None;
            }
        }),
        SettingsAction::ClearHotkey(action_id) => {
            apply_settings_change(|s| s.set_hotkey(&action_id, String::new()));
            RT.with(|c| {
                if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                    if let Ok(st) = rt.state.read() {
                        unsafe { sync_global_hotkeys(rt.main_hwnd, &st.settings); }
                    }
                }
            });
        }

        // About
        SettingsAction::StartTour => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.expanded = true;
                    st.tour_step = Some(0);
                    st.needs_redraw = true;
                }
            }
        }),
        SettingsAction::OpenSettingsFolder => {
            let dir = Settings::data_dir();
            shell_open(&dir.to_string_lossy());
        }
        SettingsAction::CheckForUpdates => {
            let st_arc = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                rt.settings_ui.set_status("Checking GitHub Releases for updates...");
                Some(rt.state.clone())
            });
            if let Some(arc) = st_arc {
                check_for_updates_async(arc, false);
            }
        }
        SettingsAction::InstallUpdate => {
            let st_arc = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                rt.settings_ui.set_status("Downloading and verifying update...");
                Some(rt.state.clone())
            });
            if let Some(arc) = st_arc {
                install_update_async(arc);
            }
        }
        SettingsAction::TestHud(hk) => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    match hk {
                        HudKind::Volume => st.push_hud(hk, "Volume 72%", "Audio", Some(72.0), None, 2200),
                        HudKind::Brightness => st.push_hud(hk, "Brightness 85%", "Display", Some(85.0), Some(COLOR_YELLOW), 2200),
                        HudKind::Charging => st.push_hud(hk, "Charging", "88% · 1h 12m left", Some(88.0), Some(COLOR_GREEN), 2500),
                        HudKind::DeviceConnected => st.push_hud(hk, "AirPods Pro", "Connected · 94%", None, None, 2500),
                        HudKind::MicMuted => st.push_hud(hk, "Microphone muted", "Ctrl+Alt+M", None, Some(crate::core::theme::COLOR_RED), 2200),
                        HudKind::Copied => st.push_hud(hk, "Copied", "Pure Rust Liquid Glass", None, Some(COLOR_GREEN), 2000),
                        HudKind::TimerDone => st.push_hud(hk, "Focus done, take a break", "25 min complete", None, Some(COLOR_AMBER), 3000),
                        HudKind::Reminder => st.push_hud(hk, "Stand-up meeting", "Reminder · now", None, None, 6000),
                        _ => st.push_hud(hk, "Caps Lock on", "Keyboard", None, None, 2000),
                    }
                }
            }
        }),
    }
    wake_render_loop();
}

/* ==================== COMPANION WINDOWS SYNC (ZERO RE-ENTRANT BORROWS!) ==================== */
fn sync_companions() {
    let snap = RT.with(|cell| {
        let Ok(b) = cell.try_borrow() else { return None };
        let rt = b.as_ref()?;
        let st = rt.state.read().ok()?;
        let is_side = matches!(st.settings.position, IslandPosition::LeftEdge | IslandPosition::RightEdge);
        let auto_hide_tb = st.settings.custom_taskbar
            && st.settings.taskbar_auto_hide
            && st.foreground_maximized
            && !rt.taskbar_edge_revealed;
        let same_widgets = rt.desktop_widgets.len() == st.settings.desktop_widgets.len()
            && rt.desktop_widgets.iter().zip(st.settings.desktop_widgets.iter()).all(|(dw, p)| {
                dw.kind == p.tile && (dw.scale - p.scale).abs() < 0.01
            });
        Some((
            st.settings.custom_taskbar && !auto_hide_tb,
            st.settings.taskbar_position.clone(),
            rt.taskbar_hwnd,
            rt.taskbar_surf.as_ref().map(|s| (s.width as i32, s.height as i32, s.dpi_scale)),
            st.settings.desktop_widgets.clone(),
            same_widgets,
            st.settings.chat_overlay && (!st.settings.chat_twitch.is_empty() || !st.settings.chat_youtube.is_empty()),
            rt.chat_hwnd,
            st.settings.voice_dictation_pill,
            (st.settings.dictation_x, st.settings.dictation_y),
            rt.dictation_hwnd,
            st.settings.hide_windows_taskbar || (st.settings.auto_hide_taskbar_on_side && is_side),
        ))
    });

    let Some((
        want_tb,
        tb_pos,
        mut tb_hwnd,
        mut tb_dims,
        desired_widgets,
        same_widgets,
        want_chat,
        mut chat_hwnd,
        want_dict,
        dict_pos,
        mut dict_hwnd,
        hide_win_tb,
    )) = snap
    else {
        return;
    };

    set_windows_taskbar_visible(!hide_win_tb);

    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let sys_dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);

        // 1. Custom WinDock Taskbar (created & shown OUTSIDE RT borrow!)
        if want_tb {
            if tb_hwnd.is_none() {
                let cls = HSTRING::from("WinDockTaskbarCls");
                let t = HSTRING::from("WinDock Taskbar");
                let tw = (TASKBAR_W as f32 * sys_dpi).round() as i32;
                let th = (TASKBAR_H as f32 * sys_dpi).round() as i32;
                if let Ok(h) = CreateWindowExW(
                    WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    &cls, &t, WS_POPUP,
                    (sw - tw) / 2, sh - th,
                    tw, th, None, None, hinst, None,
                ) {
                    let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
                    let px_w = (TASKBAR_W as f32 * dpi).round() as u32;
                    let px_h = (TASKBAR_H as f32 * dpi).round() as u32;
                    let ok = RT.with(|c| {
                        let Ok(mut b) = c.try_borrow_mut() else { return false };
                        let Some(rt) = b.as_mut() else { return false };
                        if let Ok(s) = WindowSurface::new(&rt.gpu, h, px_w, px_h, dpi) {
                            rt.taskbar_hwnd = Some(h);
                            rt.taskbar_surf = Some(s);
                            rt.last_taskbar_rgn = None;
                            true
                        } else {
                            false
                        }
                    });
                    if ok {
                        tb_hwnd = Some(h);
                        tb_dims = Some((px_w as i32, px_h as i32, dpi));
                    } else {
                        let _ = DestroyWindow(h);
                    }
                }
            }
            if let (Some(h), Some((px_w, px_h, dpi))) = (tb_hwnd, tb_dims) {
                let margin = (8.0 * dpi).round() as i32;
                let (tx, ty) = match tb_pos.as_str() {
                    "left" => (margin, sh - px_h),
                    "right" => (sw - px_w - margin, sh - px_h),
                    _ => ((sw - px_w) / 2, sh - px_h),
                };
                let _ = SetWindowPos(h, HWND_TOPMOST, tx, ty, px_w, px_h, SWP_NOACTIVATE);
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        } else if let Some(h) = tb_hwnd {
            let _ = ShowWindow(h, SW_HIDE);
        }

        // 2. Floating Liquid Glass Voice Dictation Mic Pill (WS_EX_NOACTIVATE -> never steals focus!)
        if want_dict {
            if dict_hwnd.is_none() {
                let cls = HSTRING::from("WinDockDictationCls");
                let t = HSTRING::from("WinDock Dictation");
                let dw = (DICTATION_W as f32 * sys_dpi).round() as i32;
                let dh = (DICTATION_H as f32 * sys_dpi).round() as i32;
                let (dx, dy) = if dict_pos.0 >= 0.0 && dict_pos.1 >= 0.0 {
                    (
                        (dict_pos.0 * sys_dpi).round().clamp(0.0, (sw - dw).max(0) as f32) as i32,
                        (dict_pos.1 * sys_dpi).round().clamp(0.0, (sh - dh).max(0) as f32) as i32,
                    )
                } else {
                    (
                        (sw - dw - (22.0 * sys_dpi).round() as i32).max(0),
                        (sh - dh - (74.0 * sys_dpi).round() as i32).max(0),
                    )
                };
                if let Ok(h) = CreateWindowExW(
                    WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    &cls, &t, WS_POPUP,
                    dx, dy, dw, dh, None, None, hinst, None,
                ) {
                    let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
                    let px_w = (DICTATION_W as f32 * dpi).round() as u32;
                    let px_h = (DICTATION_H as f32 * dpi).round() as u32;
                    let ok = RT.with(|c| {
                        let Ok(mut b) = c.try_borrow_mut() else { return false };
                        let Some(rt) = b.as_mut() else { return false };
                        if let Ok(s) = WindowSurface::new(&rt.gpu, h, px_w, px_h, dpi) {
                            rt.dictation_hwnd = Some(h);
                            rt.dictation_surf = Some(s);
                            rt.last_dictation_rgn = None;
                            true
                        } else {
                            false
                        }
                    });
                    if ok {
                        dict_hwnd = Some(h);
                    } else {
                        let _ = DestroyWindow(h);
                    }
                }
            }
            if let Some(h) = dict_hwnd {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        } else if let Some(h) = dict_hwnd {
            let _ = ShowWindow(h, SW_HIDE);
        }

        // 3. Reconcile Multi-Desktop Widgets (DestroyWindow & CreateWindowExW completely OUTSIDE RT borrow!)
        if !same_widgets {
            let old_hwnds: Vec<HWND> = RT.with(|c| {
                c.try_borrow_mut()
                    .ok()
                    .and_then(|mut b| b.as_mut().map(|rt| rt.desktop_widgets.drain(..).map(|w| w.hwnd).collect()))
                    .unwrap_or_default()
            });
            for oh in old_hwnds {
                let _ = DestroyWindow(oh);
            }
            let cls = HSTRING::from("WinDockWidgetCls");
            let title = HSTRING::from("WinDock Widget");
            for p in &desired_widgets {
                let (lw, lh) = desktop_widget_logical_size(p.tile, p.scale);
                let ww = (lw as f32 * sys_dpi).round() as i32;
                let wh = (lh as f32 * sys_dpi).round() as i32;
                let wx = ((p.x * sys_dpi).round() as i32).clamp(0, (sw - ww).max(0));
                let wy = ((p.y * sys_dpi).round() as i32).clamp(0, (sh - wh).max(0));
                if let Ok(h) = CreateWindowExW(
                    WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    &cls, &title, WS_POPUP,
                    wx, wy, ww, wh, None, None, hinst, None,
                ) {
                    let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
                    let px_w = (lw as f32 * dpi).round() as u32;
                    let px_h = (lh as f32 * dpi).round() as u32;
                    if (dpi - sys_dpi).abs() > 0.01 {
                        let fx = ((p.x * dpi).round() as i32).clamp(0, (sw - px_w as i32).max(0));
                        let fy = ((p.y * dpi).round() as i32).clamp(0, (sh - px_h as i32).max(0));
                        let _ = SetWindowPos(h, HWND::default(), fx, fy, px_w as i32, px_h as i32, SWP_NOACTIVATE);
                    }
                    let attached = RT.with(|c| {
                        let Ok(mut b) = c.try_borrow_mut() else { return false };
                        let Some(rt) = b.as_mut() else { return false };
                        if let Ok(mut surf) = WindowSurface::new(&rt.gpu, h, px_w, px_h, dpi) {
                            let hits = if let Ok(st) = rt.state.read() {
                                render_desktop_widget_frame(&rt.gpu, &mut surf, &st, p.tile)
                            } else {
                                Vec::new()
                            };
                            surf.present(false);
                            rt.desktop_widgets.push(DesktopWidgetWin {
                                hwnd: h,
                                surf,
                                kind: p.tile,
                                scale: p.scale,
                                hits,
                            });
                            true
                        } else {
                            false
                        }
                    });
                    if attached {
                        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                    } else {
                        let _ = DestroyWindow(h);
                    }
                }
            }
        } else {
            let dw_hwnds: Vec<HWND> = RT.with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|b| b.as_ref().map(|rt| rt.desktop_widgets.iter().map(|w| w.hwnd).collect()))
                    .unwrap_or_default()
            });
            for h in dw_hwnds {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        }

        // 4. Floating Stream Chat Drawer
        if want_chat {
            if chat_hwnd.is_none() {
                let cls = HSTRING::from("WinDockChatCls");
                let t = HSTRING::from("WinDock Chat");
                let cw = (CHAT_W as f32 * sys_dpi).round() as i32;
                let ch = (CHAT_H as f32 * sys_dpi).round() as i32;
                if let Ok(h) = CreateWindowExW(
                    WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    &cls, &t, WS_POPUP,
                    sw - cw - (20.0 * sys_dpi).round() as i32, (120.0 * sys_dpi).round() as i32,
                    cw, ch, None, None, hinst, None,
                ) {
                    let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
                    let px_w = (CHAT_W as f32 * dpi).round() as u32;
                    let px_h = (CHAT_H as f32 * dpi).round() as u32;
                    let ok = RT.with(|c| {
                        let Ok(mut b) = c.try_borrow_mut() else { return false };
                        let Some(rt) = b.as_mut() else { return false };
                        if let Ok(s) = WindowSurface::new(&rt.gpu, h, px_w, px_h, dpi) {
                            rt.chat_hwnd = Some(h);
                            rt.chat_surf = Some(s);
                            true
                        } else {
                            false
                        }
                    });
                    if ok {
                        chat_hwnd = Some(h);
                    } else {
                        let _ = DestroyWindow(h);
                    }
                }
            }
            if let Some(h) = chat_hwnd {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        } else if let Some(h) = chat_hwnd {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
    wake_render_loop();
}

/* ==================== WINDOCK LIQUID GLASS START MENU POPUP ==================== */
fn toggle_start_menu() {
    let info = RT.with(|c| {
        let Ok(b) = c.try_borrow() else { return None };
        let rt = b.as_ref()?;
        let is_open = rt.state.read().map(|s| s.start_menu_open).unwrap_or(false);
        Some((is_open, rt.startmenu_hwnd, rt.taskbar_hwnd, rt.taskbar_start_rect))
    });
    let Some((was_open, mut sm_hwnd, tb_hwnd, start_r)) = info else { return };

    if was_open {
        close_start_menu();
        return;
    }

    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let sys_dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);

        if sm_hwnd.is_none() {
            let sm_w = (STARTMENU_W as f32 * sys_dpi).round() as i32;
            let sm_h = (STARTMENU_H as f32 * sys_dpi).round() as i32;
            let cls = HSTRING::from("WinDockStartMenuCls");
            let t = HSTRING::from("WinDock Start");
            if let Ok(h) = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                &cls, &t, WS_POPUP,
                (sw - sm_w) / 2, (sh - sm_h - 60).max(0),
                sm_w, sm_h, None, None, hinst, None,
            ) {
                let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
                let px_w = (STARTMENU_W as f32 * dpi).round() as u32;
                let px_h = (STARTMENU_H as f32 * dpi).round() as u32;
                let ok = RT.with(|c| {
                    let Ok(mut b) = c.try_borrow_mut() else { return false };
                    let Some(rt) = b.as_mut() else { return false };
                    if let Ok(s) = WindowSurface::new(&rt.gpu, h, px_w, px_h, dpi) {
                        rt.startmenu_hwnd = Some(h);
                        rt.startmenu_surf = Some(s);
                        true
                    } else {
                        false
                    }
                });
                if ok {
                    sm_hwnd = Some(h);
                } else {
                    let _ = DestroyWindow(h);
                }
            }
        }

        if let Some(h) = sm_hwnd {
            let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
            let px_w = (STARTMENU_W as f32 * dpi).round() as i32;
            let px_h = (STARTMENU_H as f32 * dpi).round() as i32;

            // Anchor cleanly right above the Windows Start button on the custom taskbar!
            let (ax, ay) = if let Some(th) = tb_hwnd {
                let mut trc = RECT::default();
                if GetWindowRect(th, &mut trc).is_ok() {
                    let sx = trc.left + (start_r.x * dpi).round() as i32 - (12.0 * dpi).round() as i32;
                    let sy = trc.top + (start_r.y * dpi).round() as i32 - px_h - (10.0 * dpi).round() as i32;
                    (sx.clamp(12, (sw - px_w - 12).max(12)), sy.clamp(12, (sh - px_h - 12).max(12)))
                } else {
                    (((sw - px_w) / 2).max(12), (sh - px_h - 68).max(12))
                }
            } else {
                (((sw - px_w) / 2).max(12), (sh - px_h - 68).max(12))
            };

            RT.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    if let Some(rt) = b.as_mut() {
                        rt.startmenu_hover = None;
                        rt.startmenu_opened_at = Instant::now();
                        if let Ok(mut st) = rt.state.write() {
                            st.start_menu_open = true;
                            st.start_search.clear();
                            st.needs_redraw = true;
                        }
                    }
                }
            });

            let _ = SetWindowPos(h, HWND_TOPMOST, ax, ay, px_w, px_h, windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(0));
            let _ = ShowWindow(h, SW_SHOW);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h);
        }
    }
    wake_render_loop();
}

fn close_start_menu() {
    let sm_hwnd = RT.with(|c| {
        let Ok(b) = c.try_borrow() else { return None };
        let rt = b.as_ref()?;
        if let Ok(mut st) = rt.state.write() {
            st.start_menu_open = false;
            st.start_search.clear();
            st.needs_redraw = true;
        }
        rt.startmenu_hwnd
    });
    if let Some(h) = sm_hwnd {
        unsafe { let _ = ShowWindow(h, SW_HIDE); }
    }
    wake_render_loop();
}

fn trigger_alttab_step(reverse: bool) {
    let existing = RT.with(|c| {
        let Ok(b) = c.try_borrow() else { return None };
        let rt = b.as_ref()?;
        Some((rt.alttab_hwnd, rt.state.clone()))
    });
    let Some((mut at_hwnd, st_arc)) = existing else { return };

    unsafe {
        if at_hwnd.is_none() {
            if let Ok(hinst) = GetModuleHandleW(None) {
                let sw = GetSystemMetrics(SM_CXSCREEN);
                let sh = GetSystemMetrics(SM_CYSCREEN);
                let sys_dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);
                let aw = (ALTTAB_W as f32 * sys_dpi).round() as i32;
                let ah = (ALTTAB_H as f32 * sys_dpi).round() as i32;
                let cls = HSTRING::from("WinDockAltTabCls");
                let t = HSTRING::from("WinDock Switcher");
                if let Ok(h) = CreateWindowExW(
                    WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    &cls, &t, WS_POPUP,
                    (sw - aw) / 2, (sh - ah) / 2,
                    aw, ah, None, None, hinst, None,
                ) {
                    let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
                    let px_w = (ALTTAB_W as f32 * dpi).round() as u32;
                    let px_h = (ALTTAB_H as f32 * dpi).round() as u32;
                    let ok = RT.with(|c| {
                        let Ok(mut b) = c.try_borrow_mut() else { return false };
                        let Some(rt) = b.as_mut() else { return false };
                        if let Ok(s) = WindowSurface::new(&rt.gpu, h, px_w, px_h, dpi) {
                            rt.alttab_hwnd = Some(h);
                            rt.alttab_surf = Some(s);
                            true
                        } else {
                            false
                        }
                    });
                    if ok {
                        at_hwnd = Some(h);
                    } else {
                        let _ = DestroyWindow(h);
                    }
                }
            }
        }
    }

    // Update target index + smoothly drive spring + kick off async live window preview capture!
    let hwnds_to_capture: Vec<isize> = RT.with(|cell| {
        let Ok(mut b) = cell.try_borrow_mut() else { return Vec::new() };
        let Some(rt) = b.as_mut() else { return Vec::new() };
        let Ok(mut st) = rt.state.write() else { return Vec::new() };
        let n = st.open_windows.len().min(9).max(1);
        let was_active = st.alt_tab_active;
        if !was_active {
            st.alt_tab_active = true;
            st.alt_tab_index = if reverse { n.saturating_sub(1) } else { 1 % n };
            // Smooth entrance animation: start carousel at 0.0 -> target & scale 0.0 -> 1.0!
            rt.alttab_idx_spring.snap(0.0);
            rt.alttab_idx_spring.target = if reverse { -1.0 } else { (1 % n) as f32 };
            rt.alttab_open_spring.snap(0.0);
            rt.alttab_open_spring.target = 1.0;
        } else if reverse {
            st.alt_tab_index = (st.alt_tab_index + n - 1) % n;
            rt.alttab_idx_spring.target -= 1.0;
        } else {
            st.alt_tab_index = (st.alt_tab_index + 1) % n;
            rt.alttab_idx_spring.target += 1.0;
        }
        st.needs_redraw = true;
        if rt.timer_interval_ms > 8 {
            rt.timer_interval_ms = 8;
            unsafe { let _ = SetTimer(rt.main_hwnd, TIMER_FRAME, 8, None); }
        }
        if !was_active {
            st.open_windows.iter().take(9).map(|w| w.hwnd).collect()
        } else {
            Vec::new()
        }
    });

    if !hwnds_to_capture.is_empty() {
        capture_alttab_previews_async(st_arc, hwnds_to_capture);
    }
    if let Some(h) = at_hwnd {
        unsafe {
            let _ = ShowWindow(h, SW_SHOW);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h);
        }
    }
    wake_render_loop();
}

fn commit_alttab_selection() {
    let (at_hwnd, target) = RT.with(|cell| {
        let Ok(b) = cell.try_borrow() else { return (None, None) };
        let Some(rt) = b.as_ref() else { return (None, None) };
        let tgt = if let Ok(mut st) = rt.state.write() {
            st.alt_tab_active = false;
            let len = st.open_windows.len();
            if len == 0 {
                None
            } else {
                st.open_windows.get(st.alt_tab_index % len).map(|w| w.hwnd)
            }
        } else {
            None
        };
        (rt.alttab_hwnd, tgt)
    });
    if let Some(h) = at_hwnd {
        unsafe { let _ = ShowWindow(h, SW_HIDE); }
    }
    if let Some(h) = target {
        focus_window(h);
    }
}

unsafe extern "system" fn taskbar_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, taskbar_wndproc_inner)
}
unsafe fn taskbar_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            RT.with(|c| {
                if let Some(rt) = c.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    let sc = rt.taskbar_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                    rt.taskbar_hover_x = Some(x / sc);
                }
            });
            wake_render_loop_mask(DIRTY_TASKBAR);
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16 as i16) as f32;
            let cur_vol = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .map(|s| s.telemetry.volume)
                    .unwrap_or(50.0)
            });
            let next = (cur_vol + if delta > 0.0 { 4.0 } else { -4.0 }).clamp(0.0, 100.0);
            handle_ui_action(UiAction::SetVolume(next));
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let (target, own_start, chev_r, dpi_sc, was_tray_open) = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return (None, true, Rect::new(0.0, 0.0, 0.0, 0.0), 1.0, false) };
                let Some(rt) = b.as_ref() else { return (None, true, Rect::new(0.0, 0.0, 0.0, 0.0), 1.0, false) };
                let sc = rt.taskbar_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                let hit = rt.taskbar_hits.iter().find(|(r, _)| r.contains(x / sc, y / sc)).map(|(_, h)| h.clone());
                let (own, to) = rt.state.read().map(|s| (s.settings.own_start, s.tray_overflow_open)).unwrap_or((true, false));
                (hit, own, rt.taskbar_tray_chev_rect, sc, to)
            });
            if let Some(hit) = target {
                match hit {
                    TaskbarHit::Start => {
                        close_context_menu();
                        if own_start {
                            toggle_start_menu();
                        } else {
                            open_windows_start_menu();
                        }
                    }
                    TaskbarHit::AppWindow { all_hwnds, .. } => {
                        close_context_menu();
                        cycle_or_toggle_app_windows(&all_hwnds);
                        wake_render_loop_mask(DIRTY_TASKBAR);
                    }
                    TaskbarHit::PinnedApp { target, .. } => shell_open(&target),
                    TaskbarHit::MediaToggle => send_media_command(MediaCmd::TogglePlayPause),
                    TaskbarHit::TimerToggle => handle_ui_action(UiAction::ToggleTimer),
                    TaskbarHit::TrayChevron => {
                        if was_tray_open {
                            close_context_menu();
                        } else {
                            let mut trc = RECT::default();
                            let anchor = if GetWindowRect(hwnd, &mut trc).is_ok() {
                                let cx = trc.left + ((chev_r.x + chev_r.w * 0.5) * dpi_sc).round() as i32;
                                let cy = trc.top + (chev_r.y * dpi_sc).round() as i32;
                                Some((cx, cy))
                            } else {
                                None
                            };
                            open_context_menu(ContextMenuMode::TrayOverflow, anchor);
                        }
                    }
                    TaskbarHit::TrayWinDock => toggle_expand(),
                    TaskbarHit::TrayApp { hwnd: wh, exe_path, proc_name, .. } => {
                        activate_tray_app(wh, &exe_path, &proc_name);
                    }
                    TaskbarHit::QuickSettings => shell_open("ms-actioncenter:"),
                    TaskbarHit::Volume => handle_ui_action(UiAction::ToggleMute),
                    TaskbarHit::Clock => {
                        handle_ui_action(UiAction::SelectTab(crate::core::config::CardPanel::Widgets));
                        handle_ui_action(UiAction::Expand);
                    }
                    TaskbarHit::Notifications => {
                        handle_ui_action(UiAction::SelectTab(crate::core::config::CardPanel::Notifications));
                        handle_ui_action(UiAction::Expand);
                    }
                    TaskbarHit::ShowDesktop => minimize_all_windows(),
                }
            }
            return LRESULT(0);
        }
        WM_MBUTTONUP => {
            // Authentic Windows middle-click on any taskbar app opens a brand-new window!
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let launch = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let sc = rt.taskbar_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                let hit = rt.taskbar_hits.iter().find(|(r, _)| r.contains(x / sc, y / sc)).map(|(_, h)| h.clone());
                match hit {
                    Some(TaskbarHit::AppWindow { exe_path, proc_name, .. }) => {
                        Some(if !exe_path.is_empty() { exe_path } else { proc_name })
                    }
                    Some(TaskbarHit::PinnedApp { target, .. }) => Some(target),
                    _ => None,
                }
            });
            if let Some(cmd) = launch {
                shell_open(&cmd);
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mode = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return ContextMenuMode::TaskbarMenu };
                let Some(rt) = b.as_ref() else { return ContextMenuMode::TaskbarMenu };
                let sc = rt.taskbar_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                let hit = rt.taskbar_hits.iter().find(|(r, _)| r.contains(x / sc, y / sc)).map(|(_, h)| h.clone());
                let pinned_list = rt.state.read().map(|s| s.settings.taskbar_pinned_apps.clone()).unwrap_or_default();
                let is_app_pinned = |proc_name: &str, exe_path: &str| {
                    let base = proc_name.trim_end_matches(".exe").to_ascii_lowercase();
                    pinned_list.iter().any(|p| {
                        let pl = p.trim().trim_end_matches(".exe").to_ascii_lowercase();
                        pl == base || (pl == "wt" && base == "windowsterminal") || (!exe_path.is_empty() && p.eq_ignore_ascii_case(exe_path))
                    })
                };
                match hit {
                    Some(TaskbarHit::Start) => ContextMenuMode::StartPowerMenu,
                    Some(TaskbarHit::TrayWinDock) => ContextMenuMode::WinDockOptions,
                    Some(TaskbarHit::TrayApp { hwnd: wh, proc_name, exe_path, label }) => {
                        let is_pinned = is_app_pinned(&proc_name, &exe_path);
                        ContextMenuMode::TrayAppMenu {
                            hwnd: wh,
                            proc_name,
                            exe_path,
                            label,
                            is_pinned,
                        }
                    }
                    Some(TaskbarHit::AppWindow { hwnd: wh, all_hwnds, proc_name, exe_path, title }) => {
                        let is_pinned = is_app_pinned(&proc_name, &exe_path);
                        let lbl = if title.is_empty() { proc_name.clone() } else { title.chars().take(24).collect() };
                        ContextMenuMode::TaskbarApp {
                            hwnd: wh,
                            all_hwnds,
                            proc_name,
                            exe_path,
                            target: String::new(),
                            label: lbl,
                            is_running: true,
                            is_pinned,
                        }
                    }
                    Some(TaskbarHit::PinnedApp { target, label }) => ContextMenuMode::TaskbarApp {
                        hwnd: 0,
                        all_hwnds: Vec::new(),
                        proc_name: target.clone(),
                        exe_path: String::new(),
                        target,
                        label,
                        is_running: false,
                        is_pinned: true,
                    },
                    _ => ContextMenuMode::TaskbarMenu,
                }
            });
            open_context_menu(mode, None);
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            RT.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    if let Some(rt) = b.as_mut() {
                        rt.last_taskbar_rgn = None;
                    }
                }
            });
            sync_companions();
            wake_render_loop_mask(DIRTY_TASKBAR);
            return LRESULT(0);
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                c if (CMD_START_SLOT_BASE..CMD_START_SLOT_BASE + 6).contains(&c) => {
                    handle_ui_action(UiAction::LaunchSlot(c - CMD_START_SLOT_BASE));
                }
                CMD_OPEN_SETTINGS => open_settings_window(),
                CMD_START_LOCK => system_lock(),
                CMD_START_SLEEP => system_sleep(),
                CMD_START_RESTART => {
                    let _ = std::process::Command::new("shutdown").args(["/r", "/t", "0"]).spawn();
                }
                CMD_START_SHUTDOWN => {
                    let _ = std::process::Command::new("shutdown").args(["/s", "/t", "0"]).spawn();
                }
                CMD_TB_FOCUS => {
                    let target = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.taskbar_ctx_target.clone()));
                    if let Some(TaskbarHit::AppWindow { hwnd: wh, .. }) = target {
                        focus_window(wh);
                    }
                }
                CMD_TB_NEW => {
                    let target = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.taskbar_ctx_target.clone()));
                    match target {
                        Some(TaskbarHit::AppWindow { exe_path, proc_name, .. }) => {
                            let launch = if !exe_path.is_empty() { exe_path } else { proc_name };
                            shell_open(&launch);
                        }
                        Some(TaskbarHit::PinnedApp { target: t, .. }) => shell_open(&t),
                        _ => {}
                    }
                }
                CMD_TB_PIN => {
                    let target = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.taskbar_ctx_target.clone()));
                    match target {
                        Some(TaskbarHit::PinnedApp { target: t, .. }) => {
                            apply_settings_change(|s| s.taskbar_pinned_apps.retain(|p| !p.eq_ignore_ascii_case(&t)));
                        }
                        Some(TaskbarHit::AppWindow { proc_name, exe_path, .. }) => {
                            let key = if !exe_path.is_empty() { exe_path } else { proc_name.clone() };
                            let base = proc_name.trim_end_matches(".exe").to_ascii_lowercase();
                            apply_settings_change(|s| {
                                let before = s.taskbar_pinned_apps.len();
                                s.taskbar_pinned_apps.retain(|p| {
                                    let pl = p.trim().trim_end_matches(".exe").to_ascii_lowercase();
                                    pl != base && !(pl == "wt" && base == "windowsterminal") && !p.eq_ignore_ascii_case(&key)
                                });
                                if s.taskbar_pinned_apps.len() == before {
                                    s.taskbar_pinned_apps.push(key.clone());
                                }
                            });
                        }
                        _ => {}
                    }
                }
                CMD_TB_CLOSE => {
                    let target = RT.with(|c| c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| rt.taskbar_ctx_target.clone()));
                    if let Some(TaskbarHit::AppWindow { hwnd: wh, .. }) = target {
                        close_window(wh);
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn alttab_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, alttab_wndproc_inner)
}
unsafe fn alttab_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let target = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                if let Ok(mut st) = rt.state.write() { st.alt_tab_active = false; }
                let sc = rt.alttab_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                rt.alttab_hits.iter().find(|(r, _)| r.contains(x / sc, y / sc)).map(|(_, h)| *h)
            });
            let _ = ShowWindow(hwnd, SW_HIDE);
            if let Some(h) = target { focus_window(h); }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            if vk == 0x1B {
                RT.with(|c| {
                    if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                        if let Ok(mut st) = rt.state.write() { st.alt_tab_active = false; }
                    }
                });
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else if vk == 0x0D {
                commit_alttab_selection();
            } else if vk == VK_TAB.0 as u32 || vk == 0x27 {
                trigger_alttab_step(false);
            } else if vk == 0x25 {
                trigger_alttab_step(true);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn widget_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, widget_wndproc_inner)
}
unsafe fn widget_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_LBUTTONDOWN {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        let (idx_opt, hit_act, dpi, locked) = RT.with(|c| {
            let Ok(b) = c.try_borrow() else { return (None, None, 1.0, false) };
            let Some(rt) = b.as_ref() else { return (None, None, 1.0, false) };
            let locked = rt.state.read().map(|s| s.settings.lock_desktop_widgets).unwrap_or(false);
            if let Some((idx, dw)) = rt.desktop_widgets.iter().enumerate().find(|(_, d)| d.hwnd == hwnd) {
                let sc = dw.surf.dpi_scale.max(1.0);
                let (lx, ly) = (x / sc, y / sc);
                let act = dw.hits.iter().find(|(r, _)| r.contains(lx, ly)).map(|(_, a)| a.clone());
                (Some(idx), act, sc, locked)
            } else {
                (None, None, 1.0, locked)
            }
        });
        if let Some(act) = hit_act {
            handle_ui_action(act);
            return LRESULT(0);
        }
        if !locked {
            let _ = ReleaseCapture();
            let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_ok() {
                if let Some(idx) = idx_opt {
                    let nx = (rc.left as f32 / dpi).max(0.0);
                    let ny = (rc.top as f32 / dpi).max(0.0);
                    RT.with(|c| {
                        if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                            if let Ok(mut st) = rt.state.write() {
                                if let Some(p) = st.settings.desktop_widgets.get_mut(idx) {
                                    p.x = nx;
                                    p.y = ny;
                                    st.settings.save();
                                }
                            }
                        }
                    });
                }
            }
        }
        return LRESULT(0);
    }
    if msg == WM_RBUTTONUP {
        let info = RT.with(|c| {
            let Ok(b) = c.try_borrow() else { return None };
            let rt = b.as_ref()?;
            let locked = rt.state.read().map(|s| s.settings.lock_desktop_widgets).unwrap_or(false);
            let (idx, dw) = rt.desktop_widgets.iter().enumerate().find(|(_, d)| d.hwnd == hwnd)?;
            Some((idx, dw.kind, locked, dw.scale))
        });
        if let Some((widget_idx, kind, locked, scale)) = info {
            open_context_menu(ContextMenuMode::DesktopWidget { widget_idx, kind, locked, scale }, None);
        }
        return LRESULT(0);
    }
    if msg == WM_COMMAND {
        let cmd = wparam.0 & 0xFFFF;
        let idx_opt = RT.with(|c| {
            c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()).and_then(|rt| {
                rt.desktop_widgets.iter().position(|d| d.hwnd == hwnd)
            })
        });
        match cmd {
            CMD_DW_CYCLE_STYLE => apply_settings_change(|s| {
                s.day_clock_style = match s.day_clock_style {
                    crate::core::config::DayClockStyle::Classic => crate::core::config::DayClockStyle::BigDate,
                    crate::core::config::DayClockStyle::BigDate => crate::core::config::DayClockStyle::StackedWords,
                    crate::core::config::DayClockStyle::StackedWords => crate::core::config::DayClockStyle::Outline,
                    crate::core::config::DayClockStyle::Outline => crate::core::config::DayClockStyle::MonoTime,
                    crate::core::config::DayClockStyle::MonoTime => crate::core::config::DayClockStyle::Classic,
                };
            }),
            CMD_DW_SCALE_80 => {
                if let Some(i) = idx_opt {
                    apply_settings_change(|s| { if let Some(p) = s.desktop_widgets.get_mut(i) { p.scale = 0.85; } });
                }
            }
            CMD_DW_SCALE_100 => {
                if let Some(i) = idx_opt {
                    apply_settings_change(|s| { if let Some(p) = s.desktop_widgets.get_mut(i) { p.scale = 1.0; } });
                }
            }
            CMD_DW_SCALE_120 => {
                if let Some(i) = idx_opt {
                    apply_settings_change(|s| { if let Some(p) = s.desktop_widgets.get_mut(i) { p.scale = 1.2; } });
                }
            }
            CMD_DW_TOGGLE_LOCK => apply_settings_change(|s| s.lock_desktop_widgets = !s.lock_desktop_widgets),
            CMD_DW_REMOVE => {
                if let Some(i) = idx_opt {
                    apply_settings_change(|s| {
                        if i < s.desktop_widgets.len() { s.desktop_widgets.remove(i); }
                    });
                }
            }
            _ => {}
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn startmenu_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, startmenu_wndproc_inner)
}
unsafe fn startmenu_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                let too_soon = RT.with(|c| {
                    c.try_borrow().ok().and_then(|b| b.as_ref().map(|rt| rt.startmenu_opened_at.elapsed() < Duration::from_millis(150))).unwrap_or(false)
                });
                if !too_soon {
                    close_start_menu();
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            RT.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    if let Some(rt) = b.as_mut() {
                        let sc = rt.startmenu_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                        rt.startmenu_hover = Some((x / sc, y / sc));
                    }
                }
            });
            wake_render_loop_mask(DIRTY_STARTMENU);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let (hit, st_arc) = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return (None, None) };
                let Some(rt) = b.as_ref() else { return (None, None) };
                let sc = rt.startmenu_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                let h = rt.startmenu_hits.iter().find(|(r, _)| r.contains(x / sc, y / sc)).map(|(_, a)| a.clone());
                (h, Some(rt.state.clone()))
            });
            if let Some(act) = hit {
                close_start_menu();
                match act {
                    StartMenuHit::LaunchApp(cmd) => shell_open(&cmd),
                    StartMenuHit::FocusWindow(wh) => focus_window(wh),
                    StartMenuHit::OpenSettings => open_settings_window(),
                    StartMenuHit::OpenWinSettings => shell_open("ms-settings:"),
                    StartMenuHit::StartDictation => {
                        if let Some(arc) = st_arc {
                            toggle_dictation(arc, DictationTarget::ActiveInput);
                        }
                    }
                    StartMenuHit::PowerLock => system_lock(),
                    StartMenuHit::PowerSleep => system_sleep(),
                    StartMenuHit::PowerRestart => {
                        let _ = std::process::Command::new("shutdown").args(["/r", "/t", "0"]).spawn();
                    }
                    StartMenuHit::PowerShutdown => {
                        let _ = std::process::Command::new("shutdown").args(["/s", "/t", "0"]).spawn();
                    }
                }
            }
            return LRESULT(0);
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                if ch >= ' ' && ch != '\x7f' {
                    RT.with(|c| {
                        if let Ok(b) = c.try_borrow() {
                            if let Some(rt) = b.as_ref() {
                                if let Ok(mut st) = rt.state.write() {
                                    st.start_search.push(ch);
                                    st.needs_redraw = true;
                                }
                            }
                        }
                    });
                    wake_render_loop();
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            if vk == 0x1B {
                close_start_menu();
            } else if vk == 0x08 {
                RT.with(|c| {
                    if let Ok(b) = c.try_borrow() {
                        if let Some(rt) = b.as_ref() {
                            if let Ok(mut st) = rt.state.write() {
                                st.start_search.pop();
                                st.needs_redraw = true;
                            }
                        }
                    }
                });
                wake_render_loop();
            } else if vk == 0x0D {
                let (top_hit, raw_q) = RT.with(|c| {
                    let Ok(b) = c.try_borrow() else { return (None, String::new()) };
                    let Some(rt) = b.as_ref() else { return (None, String::new()) };
                    let first = rt.startmenu_hits.iter().find_map(|(_, h)| match h {
                        StartMenuHit::LaunchApp(_) | StartMenuHit::FocusWindow(_) => Some(h.clone()),
                        _ => None,
                    });
                    let q = rt.state.read().map(|s| s.start_search.trim().to_string()).unwrap_or_default();
                    (first, q)
                });
                close_start_menu();
                match top_hit {
                    Some(StartMenuHit::LaunchApp(cmd)) => shell_open(&cmd),
                    Some(StartMenuHit::FocusWindow(wh)) => focus_window(wh),
                    _ if !raw_q.is_empty() => shell_open(&raw_q),
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn dictation_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, dictation_wndproc_inner)
}
unsafe fn dictation_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let drag_move = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return None };
                let rt = b.as_mut()?;
                if !rt.dictation_hovered {
                    rt.dictation_hovered = true;
                    if let Ok(mut st) = rt.state.write() {
                        st.needs_redraw = true;
                    }
                }
                if let Some((start_cur, start_win, ref mut moved)) = rt.dictation_drag {
                    let dx = pt.x - start_cur.0;
                    let dy = pt.y - start_cur.1;
                    if *moved || dx.abs() > 5 || dy.abs() > 5 {
                        *moved = true;
                        return Some((start_win.0 + dx, start_win.1 + dy));
                    }
                }
                None
            });
            if let Some((nx, ny)) = drag_move {
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, nx, ny, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            }
            wake_render_loop();
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut rc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rc);
            SetCapture(hwnd);
            RT.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    if let Some(rt) = b.as_mut() {
                        rt.dictation_drag = Some(((pt.x, pt.y), (rc.left, rc.top), false));
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let (was_drag, hit, dpi, st_arc) = RT.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return (false, None, 1.0, None) };
                let Some(rt) = b.as_mut() else { return (false, None, 1.0, None) };
                let moved = rt.dictation_drag.take().map(|(_, _, m)| m).unwrap_or(false);
                let sc = rt.dictation_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                let h = rt.dictation_hits.iter().find(|(r, _)| r.contains(x / sc, y / sc)).map(|(_, a)| *a);
                (moved, h, sc, Some(rt.state.clone()))
            });
            if was_drag {
                let mut rc = RECT::default();
                if GetWindowRect(hwnd, &mut rc).is_ok() {
                    let nx = (rc.left as f32 / dpi).max(0.0);
                    let ny = (rc.top as f32 / dpi).max(0.0);
                    apply_settings_change(|s| {
                        s.dictation_x = nx;
                        s.dictation_y = ny;
                    });
                }
            } else if let Some(arc) = st_arc {
                match hit {
                    Some(DictationHit::Cancel) => cancel_dictation(Some(&arc)),
                    _ => toggle_dictation(arc, DictationTarget::ActiveInput),
                }
            }
            wake_render_loop();
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            // Right-clicking floating mic quickly toggles AI Agent voice dictation directly!
            let st_arc = RT.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|rt| rt.state.clone())));
            if let Some(arc) = st_arc {
                toggle_dictation(arc, DictationTarget::AiAgent);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn chat_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, chat_wndproc_inner)
}
unsafe fn chat_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_LBUTTONDOWN {
        let _ = ReleaseCapture();
        let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/* ==================== SILKY 120 FPS GPU LIQUID GLASS CONTEXT MENU & TRAY POPOVER ==================== */
fn open_context_menu(mode: ContextMenuMode, anchor_screen: Option<(i32, i32)>) {
    close_start_menu();

    let (mut cm_hwnd, lw, lh, is_tray_ov) = RT.with(|c| {
        let Ok(b) = c.try_borrow() else { return (None, 296u32, 488u32, false) };
        let Some(rt) = b.as_ref() else { return (None, 296, 488, false) };
        let (w, h) = rt
            .state
            .read()
            .map(|s| context_menu_logical_size(&mode, &s))
            .unwrap_or((296, 488));
        let ov = matches!(mode, ContextMenuMode::TrayOverflow);
        (rt.ctxmenu_hwnd, w, h, ov)
    });

    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let sys_dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);

        if cm_hwnd.is_none() {
            let max_w = (CTXMENU_MAX_W as f32 * sys_dpi).round() as i32;
            let max_h = (CTXMENU_MAX_H as f32 * sys_dpi).round() as i32;
            let cls = HSTRING::from("WinDockCtxMenuCls");
            let title = HSTRING::from("WinDock Menu");
            if let Ok(h) = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                &cls,
                &title,
                WS_POPUP,
                0,
                0,
                max_w,
                max_h,
                None,
                None,
                hinst,
                None,
            ) {
                let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
                let px_w = (CTXMENU_MAX_W as f32 * dpi).round() as u32;
                let px_h = (CTXMENU_MAX_H as f32 * dpi).round() as u32;
                let ok = RT.with(|c| {
                    let Ok(mut b) = c.try_borrow_mut() else { return false };
                    let Some(rt) = b.as_mut() else { return false };
                    if let Ok(s) = WindowSurface::new(&rt.gpu, h, px_w, px_h, dpi) {
                        rt.ctxmenu_hwnd = Some(h);
                        rt.ctxmenu_surf = Some(s);
                        true
                    } else {
                        false
                    }
                });
                if ok {
                    cm_hwnd = Some(h);
                } else {
                    let _ = DestroyWindow(h);
                }
            }
        }

        if let Some(h) = cm_hwnd {
            let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
            let px_w = (lw as f32 * dpi).round() as i32;
            let px_h = (lh as f32 * dpi).round() as i32;

            let (cx, cy) = if let Some(a) = anchor_screen {
                a
            } else {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                (pt.x, pt.y)
            };

            let gap = (8.0 * dpi).round() as i32;
            let mut ax = if is_tray_ov { cx - px_w / 2 } else { cx - px_w / 2 };
            let mut ay = if cy > sh / 2 {
                cy - px_h - gap
            } else {
                cy + gap
            };
            ax = ax.clamp(10, (sw - px_w - 10).max(10));
            ay = ay.clamp(10, (sh - px_h - 10).max(10));

            // Render first frame BEFORE showing so it appears in <1ms with ZERO flicker or blank flash!
            RT.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    if let Some(rt) = b.as_mut() {
                        rt.ctxmenu_mode = Some(mode);
                        rt.ctxmenu_hover = None;
                        rt.ctxmenu_open = true;
                        rt.ctxmenu_opened_at = Instant::now();
                        if let Ok(mut st) = rt.state.write() {
                            st.tray_overflow_open = is_tray_ov;
                            st.mark_dirty(DIRTY_TASKBAR);
                        }
                        if let (Some(surf), Some(m)) = (rt.ctxmenu_surf.as_mut(), rt.ctxmenu_mode.as_ref()) {
                            if let Ok(st) = rt.state.read() {
                                rt.ctxmenu_hits = render_context_menu_frame(&rt.gpu, surf, &st, m, None);
                            }
                            surf.present(false);
                        }
                    }
                }
            });

            let _ = SetWindowPos(
                h,
                HWND_TOPMOST,
                ax,
                ay,
                px_w,
                px_h,
                windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(0),
            );
            let _ = ShowWindow(h, SW_SHOW);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h);
        }
    }
    wake_render_loop_mask(DIRTY_TASKBAR | DIRTY_CTXMENU);
}

fn close_context_menu() {
    let cm_hwnd = RT.with(|c| {
        let Ok(mut b) = c.try_borrow_mut() else { return None };
        let rt = b.as_mut()?;
        if !rt.ctxmenu_open {
            return None;
        }
        rt.ctxmenu_open = false;
        rt.ctxmenu_hover = None;
        if let Ok(mut st) = rt.state.write() {
            if st.tray_overflow_open {
                st.tray_overflow_open = false;
                st.mark_dirty(DIRTY_TASKBAR);
            }
        }
        rt.ctxmenu_hwnd
    });
    if let Some(h) = cm_hwnd {
        unsafe { let _ = ShowWindow(h, SW_HIDE); }
        wake_render_loop_mask(DIRTY_TASKBAR);
    }
}

fn execute_ctxmenu_action(act: ContextMenuAction) {
    let stay_open = act.keep_open();
    if !stay_open {
        close_context_menu();
    }
    match act {
        ContextMenuAction::ToggleIsland => toggle_expand(),
        ContextMenuAction::ToggleShape => handle_ui_action(UiAction::ToggleShape),
        ContextMenuAction::SetSurface(look) => apply_settings_change(|s| s.surface = look),
        ContextMenuAction::ToggleTaskbar => handle_ui_action(UiAction::ToggleTaskbar),
        ContextMenuAction::ToggleGameStrip => handle_ui_action(UiAction::ToggleGameStrip),
        ContextMenuAction::ToggleAltTab => apply_settings_change(|s| s.alt_tab_animation = !s.alt_tab_animation),
        ContextMenuAction::ToggleDictation => handle_ui_action(UiAction::ToggleDictationPill),
        ContextMenuAction::ToggleDayClock => {
            let has_any = RT.with(|c| {
                c.try_borrow().ok().as_deref()
                    .and_then(|o| o.as_ref())
                    .and_then(|rt| rt.state.read().ok())
                    .map(|s| !s.settings.desktop_widgets.is_empty())
                    .unwrap_or(false)
            });
            if has_any {
                apply_settings_change(|s| s.desktop_widgets.clear());
            } else {
                handle_ui_action(UiAction::SpawnDesktopWidget(WidgetKind::DayClock));
            }
        }
        ContextMenuAction::ToggleChat => handle_ui_action(UiAction::ToggleChatDrawer),
        ContextMenuAction::TakeScreenshot => handle_ui_action(UiAction::TakeScreenshot),
        ContextMenuAction::PickColor => handle_ui_action(UiAction::PickColor),
        ContextMenuAction::StartTour => RT.with(|c| {
            if let Some(rt) = c.try_borrow().ok().as_deref().and_then(|o| o.as_ref()) {
                if let Ok(mut st) = rt.state.write() {
                    st.expanded = true;
                    st.tour_step = Some(0);
                    st.mark_dirty(DIRTY_ISLAND);
                }
            }
        }),
        ContextMenuAction::CheckForUpdates => {
            let st_arc = RT.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|rt| rt.state.clone())));
            if let Some(arc) = st_arc {
                check_for_updates_async(arc, false);
            }
        }
        ContextMenuAction::InstallUpdate => {
            let st_arc = RT.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|rt| rt.state.clone())));
            if let Some(arc) = st_arc {
                install_update_async(arc);
            }
        }
        ContextMenuAction::OpenSettings => open_settings_window(),
        ContextMenuAction::Quit => unsafe { PostQuitMessage(0); },

        ContextMenuAction::TrayOpenApp { hwnd, exe_path, proc_name, .. } => {
            activate_tray_app(hwnd, &exe_path, &proc_name);
        }
        ContextMenuAction::TrayOpenWinDockOptions => {
            open_context_menu(ContextMenuMode::WinDockOptions, None);
            return;
        }
        ContextMenuAction::RevealPath(path) => reveal_in_explorer(&path),
        ContextMenuAction::QuitProcess { proc_name, hwnd } => {
            terminate_process_by_name(&proc_name, hwnd);
        }
        ContextMenuAction::ShellOpen(cmd) => shell_open(&cmd),
        ContextMenuAction::ToggleTaskbarAutoHide => apply_settings_change(|s| s.taskbar_auto_hide = !s.taskbar_auto_hide),
        ContextMenuAction::ToggleAllTrayIcons => apply_settings_change(|s| s.taskbar_all_tray_icons = !s.taskbar_all_tray_icons),
        ContextMenuAction::ToggleHideWinTaskbar => apply_settings_change(|s| s.hide_windows_taskbar = !s.hide_windows_taskbar),
        ContextMenuAction::PowerLock => system_lock(),
        ContextMenuAction::PowerSleep => system_sleep(),
        ContextMenuAction::PowerRestart => {
            let _ = std::process::Command::new("shutdown").args(["/r", "/t", "0"]).spawn();
        }
        ContextMenuAction::PowerShutdown => {
            let _ = std::process::Command::new("shutdown").args(["/s", "/t", "0"]).spawn();
        }

        ContextMenuAction::TaskbarFocus(wh) => focus_window(wh),
        ContextMenuAction::TaskbarNew(cmd) => shell_open(&cmd),
        ContextMenuAction::TaskbarTogglePin { proc_name, exe_path, target, is_running } => {
            if !is_running && !target.is_empty() {
                apply_settings_change(|s| s.taskbar_pinned_apps.retain(|p| !p.eq_ignore_ascii_case(&target)));
            } else {
                let key = if !exe_path.is_empty() { exe_path } else { proc_name.clone() };
                let base = proc_name.trim_end_matches(".exe").to_ascii_lowercase();
                apply_settings_change(|s| {
                    let before = s.taskbar_pinned_apps.len();
                    s.taskbar_pinned_apps.retain(|p| {
                        let pl = p.trim().trim_end_matches(".exe").to_ascii_lowercase();
                        pl != base && !(pl == "wt" && base == "windowsterminal") && !p.eq_ignore_ascii_case(&key)
                    });
                    if s.taskbar_pinned_apps.len() == before {
                        s.taskbar_pinned_apps.push(key.clone());
                    }
                });
            }
        }
        ContextMenuAction::TaskbarClose(wh) => close_window(wh),
        ContextMenuAction::TaskbarCloseAll(hwnds) => {
            for wh in hwnds {
                close_window(wh);
            }
        }

        ContextMenuAction::WidgetCycleStyle => apply_settings_change(|s| {
            s.day_clock_style = match s.day_clock_style {
                crate::core::config::DayClockStyle::Classic => crate::core::config::DayClockStyle::BigDate,
                crate::core::config::DayClockStyle::BigDate => crate::core::config::DayClockStyle::StackedWords,
                crate::core::config::DayClockStyle::StackedWords => crate::core::config::DayClockStyle::Outline,
                crate::core::config::DayClockStyle::Outline => crate::core::config::DayClockStyle::MonoTime,
                crate::core::config::DayClockStyle::MonoTime => crate::core::config::DayClockStyle::Classic,
            };
        }),
        ContextMenuAction::WidgetScale(idx, val) => {
            apply_settings_change(|s| {
                if let Some(p) = s.desktop_widgets.get_mut(idx) {
                    p.scale = val;
                }
            });
            RT.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    if let Some(rt) = b.as_mut() {
                        if let Some(ContextMenuMode::DesktopWidget { ref mut scale, .. }) = rt.ctxmenu_mode {
                            *scale = val;
                        }
                    }
                }
            });
        }
        ContextMenuAction::WidgetToggleLock => {
            apply_settings_change(|s| s.lock_desktop_widgets = !s.lock_desktop_widgets);
            RT.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    if let Some(rt) = b.as_mut() {
                        if let Some(ContextMenuMode::DesktopWidget { ref mut locked, .. }) = rt.ctxmenu_mode {
                            *locked = !*locked;
                        }
                    }
                }
            });
        }
        ContextMenuAction::WidgetRemove(idx) => {
            apply_settings_change(|s| {
                if idx < s.desktop_widgets.len() {
                    s.desktop_widgets.remove(idx);
                }
            });
        }
    }
    if stay_open {
        wake_render_loop_mask(DIRTY_ALL);
    }
}

unsafe extern "system" fn ctxmenu_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, ctxmenu_wndproc_inner)
}
unsafe fn ctxmenu_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                let too_soon = RT.with(|c| {
                    c.try_borrow().ok().and_then(|b| b.as_ref().map(|rt| rt.ctxmenu_opened_at.elapsed() < Duration::from_millis(150))).unwrap_or(false)
                });
                if !too_soon {
                    close_context_menu();
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            RT.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    if let Some(rt) = b.as_mut() {
                        let sc = rt.ctxmenu_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                        let pt = Some((x / sc, y / sc));
                        if rt.ctxmenu_hover != pt {
                            rt.ctxmenu_hover = pt;
                        }
                    }
                }
            });
            wake_render_loop_mask(DIRTY_CTXMENU);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let hit = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let sc = rt.ctxmenu_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                rt.ctxmenu_hits
                    .iter()
                    .find(|(r, _)| r.contains(x / sc, y / sc))
                    .map(|(_, a)| a.clone())
            });
            if let Some(act) = hit {
                execute_ctxmenu_action(act);
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            // Right-clicking ANY tray app inside the Tray Overflow popover opens its dedicated TrayAppMenu!
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let next_mode = RT.with(|c| {
                let Ok(b) = c.try_borrow() else { return None };
                let rt = b.as_ref()?;
                let sc = rt.ctxmenu_surf.as_ref().map(|s| s.dpi_scale).unwrap_or(1.0);
                let hit = rt.ctxmenu_hits.iter().find(|(r, _)| r.contains(x / sc, y / sc)).map(|(_, a)| a.clone());
                match hit {
                    Some(ContextMenuAction::TrayOpenWinDockOptions) => Some(ContextMenuMode::WinDockOptions),
                    Some(ContextMenuAction::TrayOpenApp { hwnd: wh, exe_path, proc_name, label }) => {
                        let base = proc_name.trim_end_matches(".exe").to_ascii_lowercase();
                        let is_pinned = rt.state.read().ok().map(|s| {
                            s.settings.taskbar_pinned_apps.iter().any(|p| {
                                let pl = p.trim().trim_end_matches(".exe").to_ascii_lowercase();
                                pl == base || (!exe_path.is_empty() && p.eq_ignore_ascii_case(&exe_path))
                            })
                        }).unwrap_or(false);
                        Some(ContextMenuMode::TrayAppMenu {
                            hwnd: wh,
                            proc_name,
                            exe_path,
                            label,
                            is_pinned,
                        })
                    }
                    _ => None,
                }
            });
            if let Some(mode) = next_mode {
                open_context_menu(mode, None);
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if (wparam.0 as u32) == 0x1B {
                close_context_menu();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/* ==================== INTERACTIVE 120 FPS MAGNIFYING LOUPE COLOUR PICKER ==================== */

fn start_color_picker() {
    close_context_menu();
    close_start_menu();

    // Collapse Island so the user can pick any pixel on the entire screen cleanly!
    let (existing_catch, existing_loupe) = RT.with(|c| {
        let Ok(mut b) = c.try_borrow_mut() else { return (None, None) };
        let Some(rt) = b.as_mut() else { return (None, None) };
        if let Ok(mut st) = rt.state.write() {
            st.expanded = false;
            st.mark_dirty(DIRTY_ISLAND);
        }
        rt.picker_active = true;
        (rt.picker_catch_hwnd, rt.picker_loupe_hwnd)
    });

    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(GetSystemMetrics(SM_CXSCREEN)).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(GetSystemMetrics(SM_CYSCREEN)).max(1);

        let catch_hwnd = if let Some(h) = existing_catch {
            let _ = SetWindowPos(h, HWND_TOPMOST, vx, vy, vw, vh, windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(0));
            Some(h)
        } else {
            let cls = HSTRING::from("WinDockPickerCatchCls");
            let title = HSTRING::from("WinDock Color Picker");
            if let Ok(h) = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                &cls,
                &title,
                WS_POPUP,
                vx,
                vy,
                vw,
                vh,
                None,
                None,
                hinst,
                None,
            ) {
                // Alpha = 1/255: completely invisible to the eye yet captures mouse clicks + crosshair cursor!
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA);
                // Exclude from BitBlt/capture so sampled RGB values are 100% pure screen pixels!
                let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
                RT.with(|c| {
                    if let Ok(mut b) = c.try_borrow_mut() {
                        if let Some(rt) = b.as_mut() {
                            rt.picker_catch_hwnd = Some(h);
                        }
                    }
                });
                Some(h)
            } else {
                None
            }
        };

        let loupe_hwnd = if let Some(h) = existing_loupe {
            Some(h)
        } else {
            let cls = HSTRING::from("WinDockPickerLoupeCls");
            let title = HSTRING::from("WinDock Color Loupe");
            let sys_dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);
            let lw = (PICKER_W as f32 * sys_dpi).round() as i32;
            let lh = (PICKER_H as f32 * sys_dpi).round() as i32;
            if let Ok(h) = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                &cls,
                &title,
                WS_POPUP,
                0,
                0,
                lw,
                lh,
                None,
                None,
                hinst,
                None,
            ) {
                let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
                let dpi = (GetDpiForWindow(h) as f32 / 96.0).max(1.0);
                let px_w = (PICKER_W as f32 * dpi).round() as u32;
                let px_h = (PICKER_H as f32 * dpi).round() as u32;
                let ok = RT.with(|c| {
                    let Ok(mut b) = c.try_borrow_mut() else { return false };
                    let Some(rt) = b.as_mut() else { return false };
                    if let Ok(s) = WindowSurface::new(&rt.gpu, h, px_w, px_h, dpi) {
                        rt.picker_loupe_hwnd = Some(h);
                        rt.picker_loupe_surf = Some(s);
                        true
                    } else {
                        false
                    }
                });
                if ok { Some(h) } else { let _ = DestroyWindow(h); None }
            } else {
                None
            }
        };

        if let Some(ch) = catch_hwnd {
            let _ = ShowWindow(ch, SW_SHOW);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(ch);
            SetCapture(ch);
        }
        if let Some(lh) = loupe_hwnd {
            let _ = ShowWindow(lh, SW_SHOWNOACTIVATE);
        }
    }
    update_color_picker_loupe();
    wake_render_loop_mask(DIRTY_ISLAND);
}

fn close_color_picker() {
    let (ch, lh) = RT.with(|c| {
        let Ok(mut b) = c.try_borrow_mut() else { return (None, None) };
        let Some(rt) = b.as_mut() else { return (None, None) };
        if !rt.picker_active {
            return (None, None);
        }
        rt.picker_active = false;
        (rt.picker_catch_hwnd, rt.picker_loupe_hwnd)
    });
    unsafe {
        let _ = ReleaseCapture();
        if let Some(h) = lh {
            let _ = ShowWindow(h, SW_HIDE);
        }
        if let Some(h) = ch {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
    wake_render_loop_mask(DIRTY_ISLAND);
}

fn update_color_picker_loupe() {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            return;
        }
        let (grid, r, g, b) = sample_screen_grid(pt.x, pt.y);
        let move_loupe: Option<(HWND, i32, i32, i32, i32)> = RT.with(|c| {
            let Ok(mut br) = c.try_borrow_mut() else { return None };
            let rt = br.as_mut()?;
            if !rt.picker_active {
                return None;
            }
            let lh = rt.picker_loupe_hwnd?;
            let surf = rt.picker_loupe_surf.as_mut()?;
            let dpi = surf.dpi_scale;
            if let Ok(st) = rt.state.read() {
                render_color_picker_frame(&rt.gpu, surf, &st, &grid, r, g, b);
                surf.present(false);
            }
            let lw = (PICKER_W as f32 * dpi).round() as i32;
            let lh_px = (PICKER_H as f32 * dpi).round() as i32;
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(GetSystemMetrics(SM_CXSCREEN));
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(GetSystemMetrics(SM_CYSCREEN));
            let off = (22.0 * dpi).round() as i32;
            let lx = if pt.x + off + lw > vx + vw - 8 { pt.x - off - lw } else { pt.x + off };
            let ly = if pt.y + off + lh_px > vy + vh - 8 { pt.y - off - lh_px } else { pt.y + off };
            Some((lh, lx.max(vx + 4), ly.max(vy + 4), lw, lh_px))
        });
        if let Some((lh, x, y, w, h)) = move_loupe {
            let _ = SetWindowPos(lh, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
        }
    }
}

unsafe extern "system" fn picker_loupe_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn picker_catch_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guard_wndproc(hwnd, msg, wparam, lparam, picker_catch_wndproc_inner)
}
unsafe fn picker_catch_wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            update_color_picker_loupe();
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            let got = GetCursorPos(&mut pt).is_ok();
            let (_, r, g, b) = if got { sample_screen_grid(pt.x, pt.y) } else { ([0u32; 121], 0, 0, 0) };
            close_color_picker();
            if got {
                let st_arc = RT.with(|c| c.try_borrow().ok().and_then(|br| br.as_ref().map(|rt| rt.state.clone())));
                if let Some(arc) = st_arc {
                    let _ = commit_picked_color(&arc, r, g, b);
                }
            }
            wake_render_loop_mask(DIRTY_ISLAND);
            return LRESULT(0);
        }
        WM_RBUTTONDOWN | WM_RBUTTONUP => {
            close_color_picker();
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if (wparam.0 as u32) == 0x1B {
                close_color_picker();
            }
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            let active = RT.with(|c| c.try_borrow().ok().and_then(|br| br.as_ref().map(|rt| rt.picker_active)).unwrap_or(false));
            if active && lparam.0 != hwnd.0 as isize {
                close_color_picker();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
