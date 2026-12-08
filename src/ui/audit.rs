use crate::core::config::{
    CardPanel, IdleFaceKind, IslandShape, Settings, SurfaceLook, WidgetKind,
};
use crate::core::spring::IslandSprings;
use crate::core::state::{
    AgentSession, AgentStatus, AppState, AudioDropdown, AudioSessionItem, ClipKind, ClipboardEntry,
    HudKind, PendingPhonePair, TaskbarWindowInfo, now_epoch,
};
use crate::core::theme::{COLOR_AMBER, COLOR_GREEN, Rgba};
use crate::render::dcomp::{GpuCore, WindowSurface};
use crate::render::glass_shader::LiquidGlassPipeline;
use crate::ui::island::{compute_target_geometry, render_island_frame, OVERLAY_H, OVERLAY_W};
use crate::ui::settings_win::{
    render_settings_frame, SettingsPage, SettingsUiState, SETTINGS_H, SETTINGS_W,
};
use crate::windows_extra::companions::{
    render_alttab_frame, render_desktop_widget_frame, render_dictation_pill_frame,
    render_start_menu_frame, render_taskbar_frame, ALTTAB_H, ALTTAB_W, DICTATION_H, DICTATION_W,
    STARTMENU_H, STARTMENU_W, TASKBAR_H, TASKBAR_W, WIDGET_WIN_H, WIDGET_WIN_W,
};
use std::path::Path;

/// Renders every Settings page, Island state, Theme, and Companion window offscreen via Direct3D11 + Direct2D
/// to crisp RGBA PNGs so every single pixel can be visually audited with zero UI/UX bugs!
pub fn run_visual_audit(out_dir: &str) {
    let dir = Path::new(out_dir);
    let _ = std::fs::create_dir_all(dir);
    let gpu = GpuCore::new().expect("GpuCore audit");
    let glass = LiquidGlassPipeline::new(&gpu).ok();

    let mut st = AppState::new(Settings::default(), Rgba::hex(0xc3a6ff));
    st.settings.surface = SurfaceLook::Black;
    st.settings.accent = crate::core::config::AccentKind::Lilac;
    st.settings.shape = IslandShape::Notch;
    st.settings.idle_shows = IdleFaceKind::Empty;
    st.telemetry.process_mem_mb = 28.4;
    st.telemetry.process_cpu_pct = 0.08;
    st.telemetry.volume = 68.0;
    st.telemetry.brightness = 82.0;
    st.telemetry.cpu_percent = 18.0;
    st.telemetry.gpu_percent = 24.0;
    st.telemetry.ram_percent = 46.0;
    st.telemetry.fps = 144;
    st.telemetry.net_down_mbps = 42.5;
    st.telemetry.net_up_mbps = 8.4;
    st.telemetry.audio_outputs = vec![
        ("out1".into(), "Speakers (Realtek Audio)".into(), true),
        ("out2".into(), "Headphones (WH-1000XM5)".into(), false),
    ];
    st.telemetry.audio_inputs = vec![
        ("in1".into(), "Microphone Array (AMD Audio)".into(), true),
    ];
    st.telemetry.audio_sessions = vec![
        AudioSessionItem {
            pid: 1001,
            key: "spotify.exe".into(),
            display_name: "Spotify".into(),
            exe_path: String::new(),
            icon_rgba: crate::integrations::app_icons::resolve_app_icon("Spotify", None),
            volume: 86.0,
            muted: false,
            peak: 0.72,
            is_system: false,
        },
        AudioSessionItem {
            pid: 1002,
            key: "chrome.exe".into(),
            display_name: "Chrome".into(),
            exe_path: String::new(),
            icon_rgba: crate::integrations::app_icons::resolve_app_icon("Chrome", None),
            volume: 64.0,
            muted: false,
            peak: 0.18,
            is_system: false,
        },
        AudioSessionItem {
            pid: 1003,
            key: "discord.exe".into(),
            display_name: "Discord".into(),
            exe_path: String::new(),
            icon_rgba: crate::integrations::app_icons::resolve_app_icon("Discord", None),
            volume: 100.0,
            muted: true,
            peak: 0.0,
            is_system: false,
        },
        AudioSessionItem {
            pid: 0,
            key: "system_sounds".into(),
            display_name: "System Sounds".into(),
            exe_path: String::new(),
            icon_rgba: None,
            volume: 52.0,
            muted: false,
            peak: 0.0,
            is_system: true,
        },
    ];
    for app in &st.settings.launch_apps {
        let _ = crate::integrations::app_icons::resolve_app_icon(app, None);
    }

    st.media.active = true;
    st.media.is_playing = true;
    st.media.title = "Midnight City".into();
    st.media.artist = "M83".into();
    st.media.source_app = "Spotify".into();
    st.media.position_sec = 98.0;
    st.media.duration_sec = 243.0;
    st.media.album_color = Rgba::hex(0x9b4dff);
    for (i, slot) in st.media.spectrum.iter_mut().enumerate() {
        *slot = 0.25 + 0.65 * ((i as f32 * 0.55).sin().abs());
    }

    st.clipboard.push_front(ClipboardEntry {
        id: 1,
        text: "cargo build --release --target x86_64-pc-windows-gnu".into(),
        kind: ClipKind::Command,
        pinned: true,
        timestamp_secs: now_epoch() - 120,
    });
    st.clipboard.push_front(ClipboardEntry {
        id: 2,
        text: "https://github.com/rust-lang/rust".into(),
        kind: ClipKind::Link,
        pinned: false,
        timestamp_secs: now_epoch() - 45,
    });
    st.clipboard.push_front(ClipboardEntry {
        id: 3,
        text: "#C3A6FF".into(),
        kind: ClipKind::Color,
        pinned: false,
        timestamp_secs: now_epoch() - 18,
    });
    st.clipboard.push_front(ClipboardEntry {
        id: 4,
        text: "Invoice_October.pdf".into(),
        kind: ClipKind::File,
        pinned: false,
        timestamp_secs: now_epoch() - 12,
    });
    st.clipboard.push_front(ClipboardEntry {
        id: 5,
        text: "Meeting notes: ship v10 liquid glass colour picker & 9Router support".into(),
        kind: ClipKind::Text,
        pinned: false,
        timestamp_secs: now_epoch() - 5,
    });

    st.shelf = vec![
        crate::core::state::ShelfFile { id: 1, name: "lightfall.png".into(), path: "lightfall.png".into(), size_bytes: 1_240_000, ext: "png".into(), media_info: None, selected: false },
        crate::core::state::ShelfFile { id: 2, name: "Invoice.pdf".into(), path: "Invoice.pdf".into(), size_bytes: 284_000, ext: "pdf".into(), media_info: None, selected: false },
        crate::core::state::ShelfFile { id: 3, name: "Launch.mp4".into(), path: "Launch.mp4".into(), size_bytes: 18_400_000, ext: "mp4".into(), media_info: None, selected: false },
        crate::core::state::ShelfFile { id: 4, name: "Project files".into(), path: "Project files".into(), size_bytes: 4096, ext: "".into(), media_info: None, selected: false },
        crate::core::state::ShelfFile { id: 5, name: "Lightfall.mp3".into(), path: "Lightfall.mp3".into(), size_bytes: 5_200_000, ext: "mp3".into(), media_info: None, selected: false },
    ];
    let real_logo = crate::integrations::app_icons::resolve_app_icon("explorer", None);
    let sec_logo = crate::integrations::app_icons::resolve_app_icon("SecurityHealthSystray.exe", Some(r"C:\Windows\System32\SecurityHealthSystray.exe"));
    let chrome_logo = crate::integrations::app_icons::resolve_app_icon("chrome", None);
    st.notices.push_front(crate::core::state::NoticeItem {
        id: 1,
        app: "Windows Security".into(),
        title: "Quick scan complete".into(),
        body: "No threats found across 18,412 files.".into(),
        timestamp_secs: now_epoch() - 240,
        accent: Rgba::hex(0x30d158),
        icon_rgba: sec_logo,
        action_path: None,
        unread: false,
    });
    st.notices.push_front(crate::core::state::NoticeItem {
        id: 2,
        app: "Chrome".into(),
        title: "Download finished".into(),
        body: "windock-release.zip saved to Downloads.".into(),
        timestamp_secs: now_epoch() - 65,
        accent: Rgba::hex(0x4285f4),
        icon_rgba: chrome_logo,
        action_path: None,
        unread: true,
    });
    st.notices.push_front(crate::core::state::NoticeItem {
        id: 3,
        app: "File Explorer".into(),
        title: "Downloads ready".into(),
        body: "Shipping the new liquid glass update tonight!".into(),
        timestamp_secs: now_epoch() - 20,
        accent: Rgba::hex(0x5865f2),
        icon_rgba: real_logo,
        action_path: None,
        unread: true,
    });
    st.notices.push_front(crate::core::state::NoticeItem {
        id: 4,
        app: "WinDock".into(),
        title: "Native Rust Engine Ready".into(),
        body: "Direct3D 11 + Direct2D + DirectComposition · Hover the notch or press Ctrl+Alt+Space".into(),
        timestamp_secs: now_epoch() - 5,
        accent: Rgba::hex(0xc3a6ff),
        icon_rgba: None,
        action_path: None,
        unread: true,
    });
    st.settings.chosen_widgets = vec![WidgetKind::Clock, WidgetKind::Todo, WidgetKind::Weather, WidgetKind::Battery];

    st.agents.push(AgentSession {
        id: "ag-1".into(),
        kind: "claude".into(),
        name: "Claude Code".into(),
        title: "windock".into(),
        status: AgentStatus::Waiting,
        tool_label: "Asking".into(),
        detail: "Ready to run release verification?".into(),
        cwd: r"C:\Projects\WinDock".into(),
        transcript_path: None,
        last_messages: Vec::new(),
        files_edited: 6,
        files_read: 14,
        commands_run: 3,
        searches: 4,
        web_lookups: 0,
        updated_epoch: now_epoch(),
        window_hwnd: 0,
    });
    st.agents.push(AgentSession {
        id: "ag-2".into(),
        kind: "antigravity".into(),
        name: "Antigravity".into(),
        title: "UI Audit".into(),
        status: AgentStatus::Working,
        tool_label: "Editing".into(),
        detail: "Editing · settings_win.rs".into(),
        cwd: String::new(),
        transcript_path: None,
        last_messages: Vec::new(),
        files_edited: 9,
        files_read: 22,
        commands_run: 7,
        searches: 5,
        web_lookups: 1,
        updated_epoch: now_epoch(),
        window_hwnd: 0,
    });

    st.open_windows = vec![
        TaskbarWindowInfo { hwnd: 1, title: "File Explorer".into(), process_name: "explorer.exe".into(), exe_path: String::new(), icon_rgba: crate::integrations::app_icons::resolve_app_icon("explorer", None), is_foreground: true, is_minimized: false },
        TaskbarWindowInfo { hwnd: 2, title: "Windows Terminal".into(), process_name: "WindowsTerminal.exe".into(), exe_path: String::new(), icon_rgba: crate::integrations::app_icons::resolve_app_icon("wt", None), is_foreground: false, is_minimized: false },
        TaskbarWindowInfo { hwnd: 3, title: "Spotify Premium".into(), process_name: "Spotify.exe".into(), exe_path: String::new(), icon_rgba: crate::integrations::app_icons::resolve_app_icon("spotify", None), is_foreground: false, is_minimized: false },
        TaskbarWindowInfo { hwnd: 4, title: "Google Chrome".into(), process_name: "chrome.exe".into(), exe_path: String::new(), icon_rgba: crate::integrations::app_icons::resolve_app_icon("chrome", None), is_foreground: false, is_minimized: false },
        TaskbarWindowInfo { hwnd: 5, title: "Notepad".into(), process_name: "notepad.exe".into(), exe_path: String::new(), icon_rgba: crate::integrations::app_icons::resolve_app_icon("notepad", None), is_foreground: false, is_minimized: false },
    ];
    st.phone_deck.phone_server_url = Some("http://192.168.1.42:51234/phone".into());
    st.phone_deck.deck_server_url = Some("http://192.168.1.42:51234/deck".into());
    st.phone_deck.deck_enabled = true;

    // 1. Render key Settings pages (all 15 pages + live search!)
    let mut set_surf = WindowSurface::new_offscreen(&gpu, SETTINGS_W, SETTINGS_H, 1.0).expect("set offscreen");
    let mut ui = SettingsUiState::default();
    ui.refresh_agents();
    for &pg in SettingsPage::ALL {
        ui.page = pg;
        ui.scroll_y = 0.0;
        let _ = render_settings_frame(&gpu, &mut set_surf, &st, &mut ui, None);
        let slug = pg.label().to_ascii_lowercase().replace(' ', "_");
        let _ = set_surf.save_png(&gpu, &dir.join(format!("settings_{}.png", slug)));
    }
    // v10 AI Agents NVIDIA NIM + open Model Dropdown audit snapshot!
    st.settings.ai_provider = "nvidia".into();
    st.settings.ai_base_url = "https://integrate.api.nvidia.com/v1".into();
    st.settings.ai_model = "meta/llama-3.2-90b-vision-instruct".into();
    st.ai_assistant.fetched_models = vec![
        "meta/llama-3.2-90b-vision-instruct".into(),
        "meta/llama-4-maverick-17b-128e-instruct".into(),
        "qwen/qwen2.5-vl-72b-instruct".into(),
        "deepseek-ai/deepseek-r1".into(),
    ];
    ui.page = SettingsPage::AiAgents;
    ui.scroll_y = 0.0;
    ui.open_dropdown = Some(crate::ui::settings_win::DropdownId::AiModel);
    let _ = render_settings_frame(&gpu, &mut set_surf, &st, &mut ui, None);
    let _ = set_surf.save_png(&gpu, &dir.join("settings_ai_agents_nvidia_dropdown.png"));
    ui.open_dropdown = None;

    // WinDock About page with Update Available state!
    st.updater.status = crate::core::state::UpdateStatus::Available;
    st.updater.latest_version = Some("1.0.1".into());
    st.updater.release_notes = "Faster Liquid Glass shader, new animations & bug fixes".into();
    ui.page = SettingsPage::About;
    ui.scroll_y = 0.0;
    let _ = render_settings_frame(&gpu, &mut set_surf, &st, &mut ui, None);
    let _ = set_surf.save_png(&gpu, &dir.join("settings_about_update_available.png"));
    ui.search_query = "glass".into();
    ui.search_focused = true;
    let _ = render_settings_frame(&gpu, &mut set_surf, &st, &mut ui, None);
    let _ = set_surf.save_png(&gpu, &dir.join("settings_search.png"));

    // 2. Render Island states (Idle, Compact, Game Strip, HUDs, Expanded Tabs, Themes)
    let mut isl_surf = WindowSurface::new_offscreen(&gpu, OVERLAY_W, OVERLAY_H, 1.0).expect("isl offscreen");
    let snap_island = |surf: &mut WindowSurface, st: &AppState, name: &str| {
        let (w, h, r, y, f) = compute_target_geometry(st);
        let mut sp = IslandSprings::new(w, h, r, y, f);
        let eff_pos = st.media.effective_position_sec();
        if let Some(li) = st.media.active_lyric_index(eff_pos) {
            sp.lyric_scroll.snap(li as f32);
        }
        for step_i in 0..8 {
            sp.step_audio_bars(0.03, 1.2 + step_i as f32 * 0.03, st.media.is_playing, st.media.audio_peak.max(0.65), &st.media.spectrum);
        }
        let _ = render_island_frame(&gpu, surf, glass.as_ref(), st, &sp, 1.5, 0.0, None);
        let _ = surf.save_png(&gpu, &dir.join(name));
    };

    // Idle variants
    st.media.is_playing = false;
    st.expanded = false;
    st.agents.iter_mut().for_each(|a| a.status = AgentStatus::Listening);
    st.settings.idle_shows = IdleFaceKind::Empty;
    snap_island(&mut isl_surf, &st, "island_idle_empty.png");

    st.settings.idle_shows = IdleFaceKind::TimeWeather;
    snap_island(&mut isl_surf, &st, "island_idle_timeweather.png");

    st.settings.idle_shows = IdleFaceKind::Pet;
    snap_island(&mut isl_surf, &st, "island_idle_pet.png");

    // Compact music pill
    st.media.is_playing = true;
    st.settings.title_in_pill = true;
    snap_island(&mut isl_surf, &st, "island_compact_music.png");

    // Game strip
    st.settings.game_strip_everywhere = true;
    st.settings.overlay_bars = true;
    snap_island(&mut isl_surf, &st, "island_gamestrip.png");
    st.settings.game_strip_everywhere = false;

    // HUDs
    st.push_hud(HudKind::Volume, "Volume 68%", "Audio", Some(68.0), None, 5000);
    snap_island(&mut isl_surf, &st, "island_hud_volume.png");
    st.push_hud(HudKind::Reminder, "Stand-up meeting", "Reminder · now", None, Some(COLOR_AMBER), 5000);
    snap_island(&mut isl_surf, &st, "island_hud_reminder.png");
    st.active_hud = None;

    // Expanded Tabs
    st.expanded = true;
    st.agents[0].status = AgentStatus::Waiting;
    st.agents[1].status = AgentStatus::Working;
    for (tab, fname) in [
        (CardPanel::Media, "island_tab_music.png"),
        (CardPanel::Web, "island_tab_web.png"),
        (CardPanel::Widgets, "island_tab_widgets.png"),
        (CardPanel::Controls, "island_tab_controls.png"),
        (CardPanel::Launcher, "island_tab_launcher.png"),
        (CardPanel::Agents, "island_tab_agents.png"),
        (CardPanel::Clipboard, "island_tab_clipboard.png"),
        (CardPanel::Shelf, "island_tab_shelf.png"),
        (CardPanel::Deck, "island_tab_deck.png"),
        (CardPanel::Phone, "island_tab_phone.png"),
        (CardPanel::Notifications, "island_tab_notices.png"),
        (CardPanel::Call, "island_tab_call.png"),
    ] {
        st.active_tab = tab;
        snap_island(&mut isl_surf, &st, fname);
    }

    // Music Tab deep audit: word-by-word lyrics, sentence lyrics, zero-jitter scrub tooltip, SongShape bar
    st.active_tab = CardPanel::Media;
    st.settings.show_lyrics = true;
    let saved_pos = st.media.position_sec;
    let saved_play = st.media.is_playing;
    st.media.is_playing = false; // keep deterministic position_sec

    // 1) Enhanced word-by-word LRC snapshot mid-word
    st.media.synced_lyrics = crate::integrations::media::parse_lrc_lyrics(
        "[01:34.00]Waiting in a car\n[01:36.80]<01:36.80>Waiting <01:37.30>for <01:37.65>a <01:37.90>ride <01:38.45>in <01:38.80>the <01:39.10>dark\n[01:41.50]The night city grows",
        243.0,
    );
    st.media.position_sec = 98.15;
    snap_island(&mut isl_surf, &st, "island_tab_music_lyrics_word.png");

    // 2) Sentence-by-sentence LRC snapshot with progressive word illumination
    st.media.synced_lyrics = crate::integrations::media::parse_lrc_lyrics(
        "[01:34.00]Waiting in a car\n[01:37.00]Waiting for a ride in the dark\n[01:41.50]The night city grows",
        243.0,
    );
    st.media.position_sec = 98.7;
    snap_island(&mut isl_surf, &st, "island_tab_music_lyrics_sentence.png");

    // 3) Zero-jitter active scrub drag snapshot (floating timestamp tooltip pill)
    st.media.seek_drag_ratio = Some(0.62);
    snap_island(&mut isl_surf, &st, "island_tab_music_scrubbing.png");
    st.media.seek_drag_ratio = None;

    st.settings.show_lyrics = false;
    st.media.position_sec = saved_pos;
    st.media.synced_lyrics.clear();
    st.media.is_playing = saved_play;
    // v10 Clipboard Copied! inline badge + bottom floating action toast audit snapshot!
    st.active_tab = CardPanel::Clipboard;
    st.last_copied_clip = Some((3, std::time::Instant::now()));
    st.push_hud(HudKind::Copied, "Copied to clipboard", "#C3A6FF", None, Some(COLOR_GREEN), 5000);
    snap_island(&mut isl_surf, &st, "island_tab_clipboard_copied.png");
    st.last_copied_clip = None;
    st.active_hud = None;

    // v11 Audits: Audio Studio Output Selector Dropdown + Phone Pairing Approval + Verbose Antigravity Mini Pill
    st.active_tab = CardPanel::Call;
    st.audio_dropdown = AudioDropdown::Output;
    snap_island(&mut isl_surf, &st, "island_tab_call_dropdown.png");
    st.audio_dropdown = AudioDropdown::None;

    st.active_tab = CardPanel::Phone;
    st.phone_deck.pending_pairs.push(PendingPhonePair {
        id: "demo1234".into(),
        device_name: "Pixel 9 Pro".into(),
        peer_ip: "192.168.1.42".into(),
        ua_hash: "deadbeef".into(),
        token: String::new(),
        requested_epoch: now_epoch(),
        status: 0,
    });
    snap_island(&mut isl_surf, &st, "island_tab_phone_approval.png");
    st.phone_deck.pending_pairs.clear();

    st.expanded = false;
    let saved_play2 = st.media.is_playing;
    st.media.is_playing = false;
    if let Some(ag) = st.agents.first_mut() {
        ag.name = "Antigravity".into();
        ag.status = AgentStatus::Working;
        ag.tool_label = "Editing".into();
        ag.detail = "Editing island.rs · Smooth audio dropdown".into();
    }
    snap_island(&mut isl_surf, &st, "island_compact_agent_verbose.png");
    st.media.is_playing = saved_play2;
    st.expanded = true;

    // Vertical Left-Edge Side Notch showcase (Compact Music + Vertical Volume HUD)
    st.expanded = false;
    st.settings.position = crate::core::config::IslandPosition::LeftEdge;
    st.media.is_playing = true;
    snap_island(&mut isl_surf, &st, "island_vertical_left_compact.png");
    st.push_hud(HudKind::Volume, "Volume 68%", "Audio", Some(68.0), None, 5000);
    snap_island(&mut isl_surf, &st, "island_vertical_left_hud.png");
    st.active_hud = None;
    st.settings.position = crate::core::config::IslandPosition::Center;
    st.expanded = true;

    // Verify 125% DPI (120 DPI) rendering produces zero clipping!
    let mut isl_125 = WindowSurface::new_offscreen(
        &gpu,
        (OVERLAY_W as f32 * 1.25).round() as u32,
        (OVERLAY_H as f32 * 1.25).round() as u32,
        1.25,
    )
    .expect("isl 125");
    st.active_tab = CardPanel::Media;
    snap_island(&mut isl_125, &st, "island_dpi125_music.png");
    st.active_tab = CardPanel::Notifications;
    snap_island(&mut isl_125, &st, "island_dpi125_notices.png");

    // Surface Theme showcase (Glass, Candy glass, Sakura, Lavender, White)
    st.active_tab = CardPanel::Media;
    for (look, fname) in [
        (SurfaceLook::Glass, "theme_glass.png"),
        (SurfaceLook::CandyGlass, "theme_candy_glass.png"),
        (SurfaceLook::Sakura, "theme_sakura.png"),
        (SurfaceLook::Lavender, "theme_lavender.png"),
        (SurfaceLook::White, "theme_white.png"),
    ] {
        st.settings.surface = look;
        snap_island(&mut isl_surf, &st, fname);
    }
    st.settings.surface = SurfaceLook::Black;

    // 3. Companion Windows (with synthetic live window preview thumbnails for Alt+Tab!)
    for (idx, win) in st.open_windows.iter().enumerate() {
        let (pw, ph) = (240u32, 148u32);
        let mut rgba = vec![0u8; (pw * ph * 4) as usize];
        let accents: [(u8, u8, u8); 5] = [(32, 44, 72), (24, 52, 46), (56, 30, 68), (28, 48, 66), (48, 44, 34)];
        let (br, bg, bb) = accents[idx % accents.len()];
        for y in 0..ph {
            for x in 0..pw {
                let di = (y * pw + x) as usize * 4;
                let hdr = y < 18;
                let side = x < 42 && y >= 18;
                let card = x >= 54 && x < 224 && ((y >= 30 && y < 74) || (y >= 86 && y < 130));
                let (r, g, b) = if hdr {
                    (20, 22, 28)
                } else if side {
                    (br.saturating_sub(10), bg.saturating_sub(10), bb.saturating_sub(10))
                } else if card {
                    (br.saturating_add(24), bg.saturating_add(24), bb.saturating_add(26))
                } else {
                    (br, bg, bb)
                };
                rgba[di] = r;
                rgba[di + 1] = g;
                rgba[di + 2] = b;
                rgba[di + 3] = 255;
            }
        }
        st.window_previews.insert(win.hwnd, std::sync::Arc::new((pw, ph, rgba)));
    }

    // Populate realistic live System Tray apps so we visually audit the custom taskbar tray & GPU options menu!
    st.tray_apps = vec![
        crate::core::state::TrayAppInfo { id: "windock".into(), label: "WinDock".into(), proc_name: "windock.exe".into(), exe_path: String::new(), hwnd: 0, icon_rgba: None, is_windock: true, promoted: true },
        crate::core::state::TrayAppInfo { id: "securityhealthsystray.exe".into(), label: "Windows Security".into(), proc_name: "SecurityHealthSystray.exe".into(), exe_path: String::new(), hwnd: 0, icon_rgba: crate::integrations::app_icons::resolve_app_icon("SecurityHealthSystray.exe", Some(r"C:\Windows\System32\SecurityHealthSystray.exe")), is_windock: false, promoted: true },
        crate::core::state::TrayAppInfo { id: "discord.exe".into(), label: "Discord".into(), proc_name: "Discord.exe".into(), exe_path: String::new(), hwnd: 0, icon_rgba: crate::integrations::app_icons::resolve_app_icon("Discord", None), is_windock: false, promoted: true },
        crate::core::state::TrayAppInfo { id: "whatsapp".into(), label: "WhatsApp".into(), proc_name: "WhatsApp.Root.exe".into(), exe_path: String::new(), hwnd: 0, icon_rgba: crate::integrations::app_icons::resolve_app_icon("WhatsApp", None), is_windock: false, promoted: true },
        crate::core::state::TrayAppInfo { id: "powertoys".into(), label: "PowerToys".into(), proc_name: "PowerToys.Awake.exe".into(), exe_path: String::new(), hwnd: 0, icon_rgba: crate::integrations::app_icons::resolve_app_icon("PowerToys.Awake", None), is_windock: false, promoted: false },
        crate::core::state::TrayAppInfo { id: "steam.exe".into(), label: "Steam".into(), proc_name: "steam.exe".into(), exe_path: String::new(), hwnd: 0, icon_rgba: crate::integrations::app_icons::resolve_app_icon("steam", None), is_windock: false, promoted: false },
    ];
    st.telemetry.process_mem_mb = 18.4;

    let mut tb_surf = WindowSurface::new_offscreen(&gpu, TASKBAR_W, TASKBAR_H, 1.0).expect("tb");
    let _ = render_taskbar_frame(&gpu, &mut tb_surf, &st, Some(300.0));
    let _ = tb_surf.save_png(&gpu, &dir.join("companion_taskbar.png"));

    st.settings.taskbar_all_tray_icons = true;
    let _ = render_taskbar_frame(&gpu, &mut tb_surf, &st, None);
    let _ = tb_surf.save_png(&gpu, &dir.join("companion_taskbar_tray.png"));
    st.settings.taskbar_all_tray_icons = false;

    // GPU-rendered 120 FPS Liquid Glass Options Menu + System Tray Popover + Taskbar App Menu!
    {
        use crate::windows_extra::companions::{
            context_menu_logical_size, render_context_menu_frame, ContextMenuMode,
        };
        let np_mode = ContextMenuMode::WinDockOptions;
        let (nw, nh) = context_menu_logical_size(&np_mode, &st);
        let mut cm_np = WindowSurface::new_offscreen(&gpu, nw, nh, 1.0).expect("cm_np");
        let _ = render_context_menu_frame(&gpu, &mut cm_np, &st, &np_mode, Some((140.0, 210.0)));
        let _ = cm_np.save_png(&gpu, &dir.join("companion_ctx_windock.png"));

        let ov_mode = ContextMenuMode::TrayOverflow;
        let (ow, oh) = context_menu_logical_size(&ov_mode, &st);
        let mut cm_ov = WindowSurface::new_offscreen(&gpu, ow, oh, 1.0).expect("cm_ov");
        let _ = render_context_menu_frame(&gpu, &mut cm_ov, &st, &ov_mode, Some((48.0, 68.0)));
        let _ = cm_ov.save_png(&gpu, &dir.join("companion_ctx_tray_overflow.png"));

        let app_mode = ContextMenuMode::TaskbarApp {
            hwnd: 1,
            all_hwnds: vec![1, 2],
            proc_name: "chrome.exe".into(),
            exe_path: String::new(),
            target: String::new(),
            label: "Google Chrome".into(),
            is_running: true,
            is_pinned: true,
        };
        let (aw, ah) = context_menu_logical_size(&app_mode, &st);
        let mut cm_app = WindowSurface::new_offscreen(&gpu, aw, ah, 1.0).expect("cm_app");
        let _ = render_context_menu_frame(&gpu, &mut cm_app, &st, &app_mode, Some((110.0, 56.0)));
        let _ = cm_app.save_png(&gpu, &dir.join("companion_ctx_app.png"));

        let tray_app_mode = ContextMenuMode::TrayAppMenu {
            hwnd: 0,
            proc_name: "Discord.exe".into(),
            exe_path: r"C:\Apps\Discord\Discord.exe".into(),
            label: "Discord".into(),
            is_pinned: false,
        };
        let (tw, th) = context_menu_logical_size(&tray_app_mode, &st);
        let mut cm_ta = WindowSurface::new_offscreen(&gpu, tw, th, 1.0).expect("cm_ta");
        let _ = render_context_menu_frame(&gpu, &mut cm_ta, &st, &tray_app_mode, Some((110.0, 56.0)));
        let _ = cm_ta.save_png(&gpu, &dir.join("companion_ctx_tray_app.png"));

        let sp_mode = ContextMenuMode::StartPowerMenu;
        let (sw, sh) = context_menu_logical_size(&sp_mode, &st);
        let mut cm_sp = WindowSurface::new_offscreen(&gpu, sw, sh, 1.0).expect("cm_sp");
        let _ = render_context_menu_frame(&gpu, &mut cm_sp, &st, &sp_mode, Some((110.0, 52.0)));
        let _ = cm_sp.save_png(&gpu, &dir.join("companion_ctx_start_power.png"));

        let tb_mode = ContextMenuMode::TaskbarMenu;
        let (tbw, tbh) = context_menu_logical_size(&tb_mode, &st);
        let mut cm_tb = WindowSurface::new_offscreen(&gpu, tbw, tbh, 1.0).expect("cm_tb");
        let _ = render_context_menu_frame(&gpu, &mut cm_tb, &st, &tb_mode, Some((110.0, 52.0)));
        let _ = cm_tb.save_png(&gpu, &dir.join("companion_ctx_taskbar_menu.png"));

        // Interactive Magnifying Loupe Colour Picker snapshot!
        use crate::windows_extra::companions::{render_color_picker_frame, PICKER_H, PICKER_W};
        let mut grid = [0u32; 121];
        for row in 0..11 {
            for col in 0..11 {
                let r = (120 + col * 12).min(255) as u32;
                let g = (90 + row * 14).min(255) as u32;
                let b = (210 + (col + row) * 2).min(255) as u32;
                grid[row * 11 + col] = (r << 16) | (g << 8) | b;
            }
        }
        grid[60] = 0xC3A6FF;
        let mut pk_surf = WindowSurface::new_offscreen(&gpu, PICKER_W, PICKER_H, 1.0).expect("picker");
        render_color_picker_frame(&gpu, &mut pk_surf, &st, &grid, 0xC3, 0xA6, 0xFF);
        let _ = pk_surf.save_png(&gpu, &dir.join("companion_color_picker.png"));
    }

    let mut at_surf = WindowSurface::new_offscreen(&gpu, ALTTAB_W, ALTTAB_H, 1.0).expect("at");
    st.alt_tab_index = 1;
    let _ = render_alttab_frame(&gpu, &mut at_surf, &st, 1.0, 1.0);
    let _ = at_surf.save_png(&gpu, &dir.join("companion_alttab_ring.png"));

    let mut sm_surf = WindowSurface::new_offscreen(&gpu, STARTMENU_W, STARTMENU_H, 1.0).expect("sm");
    let _ = render_start_menu_frame(&gpu, &mut sm_surf, &st, Some((100.0, 120.0)), 1.0);
    let _ = sm_surf.save_png(&gpu, &dir.join("companion_start_menu.png"));

    let mut dp_surf = WindowSurface::new_offscreen(&gpu, DICTATION_W, DICTATION_H, 1.0).expect("dp");
    st.dictation.recording = false;
    st.dictation.transcribing = false;
    let _ = render_dictation_pill_frame(&gpu, &mut dp_surf, &st, 44.0, true, 1.0);
    let _ = dp_surf.save_png(&gpu, &dir.join("companion_dictation_idle.png"));

    st.dictation.recording = true;
    st.dictation.bars = [0.22, 0.48, 0.82, 0.95, 0.64, 0.78, 0.42, 0.30];
    let _ = render_dictation_pill_frame(&gpu, &mut dp_surf, &st, 176.0, false, 1.2);
    let _ = dp_surf.save_png(&gpu, &dir.join("companion_dictation_listening.png"));

    // Also audit Island Agents tab in active AI Voice Dictation state!
    st.dictation.target = crate::core::state::DictationTarget::AiAgent;
    st.active_tab = CardPanel::Agents;
    st.expanded = true;
    snap_island(&mut isl_surf, &st, "island_tab_agents_dictating.png");
    st.dictation.recording = false;

    let mut dw_surf = WindowSurface::new_offscreen(&gpu, WIDGET_WIN_W, WIDGET_WIN_H, 1.0).expect("dw");
    let _ = render_desktop_widget_frame(&gpu, &mut dw_surf, &st, WidgetKind::DayClock);
    let _ = dw_surf.save_png(&gpu, &dir.join("companion_dayclock.png"));

    let (cw, ch) = crate::windows_extra::companions::desktop_widget_logical_size(WidgetKind::Clock, 1.0);
    let mut dw_clk = WindowSurface::new_offscreen(&gpu, cw, ch, 1.0).expect("dw_clk");
    let _ = render_desktop_widget_frame(&gpu, &mut dw_clk, &st, WidgetKind::Clock);
    let _ = dw_clk.save_png(&gpu, &dir.join("companion_widget_clock.png"));

    let (sw, sh) = crate::windows_extra::companions::desktop_widget_logical_size(WidgetKind::Stats, 1.0);
    let mut dw_st = WindowSurface::new_offscreen(&gpu, sw, sh, 1.0).expect("dw_st");
    let _ = render_desktop_widget_frame(&gpu, &mut dw_st, &st, WidgetKind::Stats);
    let _ = dw_st.save_png(&gpu, &dir.join("companion_widget_stats.png"));

    let _ = COLOR_GREEN;
}
