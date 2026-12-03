use crate::core::config::{
    AccentKind, AltTabStyle, AnimationSpeed, AppRuleBehaviour, DayClockStyle,
    IdleFaceKind, IslandPosition, IslandShape, MotionMode, PetKind, PillVisualizer,
    ProgressBarStyle, StripBackground, SurfaceLook, WidgetKind, HOTKEY_ACTIONS,
};
use crate::core::state::{AppState, HudKind, UpdateStatus};
use crate::core::theme::{accent_color, resolve_palette, COLOR_GREEN, Rgba};
use crate::integrations::agents::{
    custom_agent_snippet, detect_agent_status, AgentHookStatus, AgentProvider,
};
use crate::integrations::ai_agent::{models_for_provider, provider_label, AI_PROVIDERS};
use crate::render::canvas::{
    draw_line, draw_text_center, draw_text_left, draw_text_right, draw_text_wrap, fill_circle,
    fill_rrect, measure_wrap_height, stroke_rrect, Rect,
};
use crate::render::dcomp::{GpuCore, WindowSurface};
use crate::render::icons::{draw_icon, Icon};
use std::time::Instant;

pub const SETTINGS_W: u32 = 940;
pub const SETTINGS_H: u32 = 680;
const HEADER_H: f32 = 48.0;
const SIDEBAR_W: f32 = 226.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Accessibility,
    Appearance,
    Island,
    Taskbar,
    Panels,
    Widgets,
    Wallpaper,
    Calls,
    Streaming,
    Gaming,
    AiAgents,
    Tools,
    Keys,
    About,
}

impl SettingsPage {
    pub const ALL: &'static [SettingsPage] = &[
        Self::General,
        Self::Accessibility,
        Self::Appearance,
        Self::Island,
        Self::Taskbar,
        Self::Panels,
        Self::Widgets,
        Self::Wallpaper,
        Self::Calls,
        Self::Streaming,
        Self::Gaming,
        Self::AiAgents,
        Self::Tools,
        Self::Keys,
        Self::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Accessibility => "Accessibility",
            Self::Appearance => "Appearance",
            Self::Island => "Island",
            Self::Taskbar => "Taskbar",
            Self::Panels => "Panels",
            Self::Widgets => "Widgets",
            Self::Wallpaper => "Wallpaper",
            Self::Calls => "Calls",
            Self::Streaming => "Streaming",
            Self::Gaming => "Gaming",
            Self::AiAgents => "AI agents",
            Self::Tools => "Tools",
            Self::Keys => "Keys",
            Self::About => "About",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::General => Icon::Sliders,
            Self::Accessibility => Icon::Eye,
            Self::Appearance => Icon::Palette,
            Self::Island => Icon::Island,
            Self::Taskbar => Icon::Taskbar,
            Self::Panels => Icon::Panels,
            Self::Widgets => Icon::Gauge,
            Self::Wallpaper => Icon::Image,
            Self::Calls => Icon::Mic,
            Self::Streaming => Icon::Radio,
            Self::Gaming => Icon::Gamepad,
            Self::AiAgents => Icon::Terminal,
            Self::Tools => Icon::Zap,
            Self::Keys => Icon::Keyboard,
            Self::About => Icon::Info,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropdownId {
    Language,
    WindowTextSize,
    Font,
    IdleShows,
    Monitor,
    AiProvider,
    AiModel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderId {
    GlassBlur,
    Corners,
    Size,
    OpenSize,
    TopGap,
    EdgeMargin,
    SidePosition,
    HoverDelay,
    DockSize,
    NotificationSeconds,
    ClipboardSize,
    ClipboardHours,
    FocusMinutes,
    BreakMinutes,
    DayClockSize,
    WallpaperHue,
    WallpaperSat,
    WallpaperBright,
    WallpaperContrast,
    ChatOpacity,
    ChatTextSize,
    AiMaxSteps,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextFieldId {
    WeatherLocation,
    CalendarIcs,
    WorldClock(usize),
    CountdownTitle,
    CountdownDate,
    Currencies,
    SitesWatch,
    PingHost,
    PhotosFolder,
    ObsPort,
    ObsPassword,
    ChatTwitch,
    ChatYouTube,
    NewCustomAgent,
    ExportFolders,
    TickerSymbols,
    NewSnippet,
    NewReminder,
    LaunchSlot(usize),
    WallpaperFile,
    AiApiKey,
    AiModel,
    AiBaseUrl,
}

pub struct SettingsUiState {
    pub page: SettingsPage,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub search_query: String,
    pub search_focused: bool,
    pub open_dropdown: Option<DropdownId>,
    pub dropdown_scroll: usize,
    pub dropdown_max_scroll: usize,
    pub active_field: Option<TextFieldId>,
    pub field_buf: String,
    pub recording_hotkey: Option<String>,
    pub expanded_custom_setup: Option<String>,
    pub dragging_slider: Option<(Rect, SliderId)>,
    pub status_msg: Option<(String, Instant)>,
    pub agent_statuses: [(AgentProvider, AgentHookStatus); 4],
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            page: SettingsPage::General,
            scroll_y: 0.0,
            max_scroll: 0.0,
            search_query: String::new(),
            search_focused: false,
            open_dropdown: None,
            dropdown_scroll: 0,
            dropdown_max_scroll: 0,
            active_field: None,
            field_buf: String::new(),
            recording_hotkey: None,
            expanded_custom_setup: None,
            dragging_slider: None,
            status_msg: None,
            agent_statuses: [
                (AgentProvider::Claude, AgentHookStatus::NotConnected),
                (AgentProvider::Codex, AgentHookStatus::NotConnected),
                (AgentProvider::Antigravity, AgentHookStatus::NotConnected),
                (AgentProvider::Hermes, AgentHookStatus::NotFound),
            ],
        }
    }
}

impl SettingsUiState {
    pub fn refresh_agents(&mut self) {
        for (prov, slot) in &mut self.agent_statuses {
            *slot = detect_agent_status(*prov);
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_msg = Some((msg.into(), Instant::now()));
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum SettingsAction {
    Close,
    FocusSearch,
    ClearSearch,
    SelectPage(SettingsPage),
    ToggleDropdown(DropdownId),
    PickLanguage(String),
    PickWindowTextSize(u8),
    PickFont(String),
    PickIdleShows(IdleFaceKind),
    PickMonitor(String),
    SliderDrag(Rect, SliderId, f32),
    FocusTextField(TextFieldId, String),
    CommitTextField(TextFieldId),

    // General & Accessibility
    ToggleRunAtStartup,
    ToggleSlimCovered,
    SetOpenOnLast(bool),
    ToggleProcessorDrawing,
    SetHigherContrastMode(Option<bool>),
    SetReduceMotionMode(Option<bool>),
    ToggleLongerNotices,

    // Appearance
    SetSurface(SurfaceLook),
    SetAccent(AccentKind),
    SetShape(IslandShape),
    SetPet(PetKind),
    SetMotion(MotionMode),
    SetVisualizer(PillVisualizer),
    SetMusicAlbumBg(bool),
    SetProgress(ProgressBarStyle),

    // Island
    SetPosition(IslandPosition),
    ToggleHiddenUntilHover,
    SetSpeed(AnimationSpeed),
    ToggleReverseScroll,
    ToggleHideFromCaptures,
    ToggleGlassInRecordings,
    AddAppRule(String, AppRuleBehaviour),
    CycleAppRule(usize),
    RemoveAppRule(usize),

    // Taskbar
    ToggleTaskbar,
    SetTaskbarStyle(IslandShape),
    SetTaskbarPos(String),
    ToggleTaskbarAutoHide,
    ToggleTaskbarEveryScreen,
    ToggleTaskbarOwnScreen,
    ToggleTaskbarDock,
    ToggleTaskbarPreviews,
    ToggleTaskbarNumKeys,
    ToggleOwnStart,
    ToggleAllTrayIcons,
    OpenWinTaskbarSettings,
    ToggleHideWinTaskbar,
    ToggleAutoHideTaskbarOnSide,
    ToggleAltTab,
    SetAltTabStyle(AltTabStyle),

    // Panels
    ToggleVolumeHud,
    ToggleReplaceVolumeFlyout,
    ToggleBrightnessHud,
    ToggleBatteryHud,
    ToggleBatteryEstimate,
    ToggleBluetoothHud,
    ToggleLockKeysHud,
    ToggleMirrorNotices,
    ToggleNoticesTab,
    ToggleNoticeClockTime,
    ToggleLyrics,
    ToggleTitleInPill,
    SetMediaSourceMode(String),
    ToggleShelf,
    ToggleCapturesToShelf,
    TogglePhoneShare,
    TogglePhoneCopiedText,
    ToggleClipboard,
    SetClipboardList(bool),
    AddSnippet,
    RemoveSnippet(usize),
    TogglePrivacyIndicator,
    ToggleDownloads,
    ToggleControlsTab,
    ToggleWebTab,
    ToggleDeckTab,
    ToggleLauncherTab,
    ToggleRecordMic,
    ToggleRecordPcSound,

    // Widgets
    ToggleWidget(WidgetKind),
    ToggleDesktopWidget(WidgetKind),
    ToggleLockDesktopWidgets,
    ClearDesktopWidgets,
    SetDayClockStyle(DayClockStyle),
    SetDayClockColor(String),
    ToggleWeatherFahrenheit,
    SetWeatherColourful(bool),
    SetTimeFormat(String),
    SetNetworkBits(bool),
    SetStatsTempUnit(bool),

    // Wallpaper
    ToggleLiveWallpaper,
    BrowseWallpaperVideo,
    ResetWallpaperColors,

    // Calls
    ToggleCallTimer,
    ToggleMicHud,
    ToggleCallTab,
    ToggleMeetingClock,

    // Streaming
    ToggleObs,
    ToggleObsAuto,
    ToggleChatOverlay,
    ToggleChatPopups,

    // Gaming
    ToggleGamerOverlay,
    ToggleHideFullscreen,
    ToggleGameStripEverywhere,
    ToggleGameStripFullscreen,
    ToggleOverlayFps,
    ToggleOverlayCpu,
    ToggleOverlayGpu,
    ToggleOverlayRam,
    ToggleOverlayNet,
    ToggleOverlayUp,
    ToggleOverlayClock,
    ToggleOverlayBars,
    SetStripBg(StripBackground),

    // AI Agents
    ToggleAgents,
    ToggleAgentsNotifyDone,
    SetAiProvider(String),
    SetAiModel(String),
    RefreshAiModels,
    ToggleAiIncludeScreen,
    ConnectAgent(AgentProvider),
    DisconnectAgent(AgentProvider),
    AddCustomAgent,
    ToggleCustomSetup(String),
    CopyCustomSnippet(String),
    TestCustomAgent(String),
    RemoveCustomAgent(String),

    // Tools
    ToggleVoiceDictationPill,
    ToggleNightLightWarning,
    ToggleMediaInfoOnDrop,
    ToggleNotifyEndpoint,
    SetReminderSound(String),
    AddQuickReminder,
    AddTickerPreset(String),

    // Keys
    StartRecordHotkey(String),
    ClearHotkey(String),

    // About
    StartTour,
    TestHud(HudKind),
    OpenSettingsFolder,
    CheckForUpdates,
    InstallUpdate,
}

/// Static search index covering every single setting across all 15 pages
const SEARCH_INDEX: &[(&str, &str, SettingsPage)] = &[
    ("Language", "The island, its notices and this window.", SettingsPage::General),
    ("Run at startup", "Start WinDock when you sign in to Windows.", SettingsPage::General),
    ("Slim strip under maximized windows", "Collapse to a thin line so the island never covers browser tabs.", SettingsPage::General),
    ("When the island opens", "Last tab or Music card.", SettingsPage::General),
    ("Draw with the processor", "Software WARP rendering fallback for GPU driver black box.", SettingsPage::General),
    ("Text size", "Text in Settings and WinDock windows.", SettingsPage::Accessibility),
    ("Higher contrast text", "Descriptions and secondary text drawn brighter.", SettingsPage::Accessibility),
    ("Reduce motion", "Opens and closes without bouncing.", SettingsPage::Accessibility),
    ("Keep notices longer", "Notices and reminders stay twice as long.", SettingsPage::Accessibility),
    ("Surface", "Black, Pure black, Graphite, Glass, Acrylic, White, Rosé, Lavender, Peach, Sakura, Candy glass.", SettingsPage::Appearance),
    ("Accent", "Windows accent, Blue, Purple, Pink, Orange, Green, Teal, Blush, Lilac, Sakura pink.", SettingsPage::Appearance),
    ("Glass blur", "How softly Glass and Candy glass blur behind the island.", SettingsPage::Appearance),
    ("Font", "Geist, Inter, Manrope, Nunito, Quicksand, Roboto.", SettingsPage::Appearance),
    ("Shape", "Notch or floating Island.", SettingsPage::Appearance),
    ("Corners", "How round the corners are.", SettingsPage::Appearance),
    ("Size", "Scale pill, card and text together.", SettingsPage::Appearance),
    ("Open size", "How big the island grows when it opens.", SettingsPage::Appearance),
    ("Distance from top", "Space between the screen edge and the island.", SettingsPage::Appearance),
    ("When resting, show", "Nothing, Time, Date, Weather, Battery, CPU, Next event, Pet.", SettingsPage::Appearance),
    ("Pet", "Cat, Dog or Bunny companion on the resting island.", SettingsPage::Appearance),
    ("Motion", "Fluid 120Hz, Balanced, Battery saver.", SettingsPage::Appearance),
    ("Visualizer", "Bars or Pixels beside album art.", SettingsPage::Appearance),
    ("Music card", "Album colours ambient streaks or Plain.", SettingsPage::Appearance),
    ("Progress bar", "Wave, Pixels, Comet, Song shape, Simple, Hearts.", SettingsPage::Appearance),
    ("Position", "Left, Center, Right, Left side, Right side.", SettingsPage::Island),
    ("Monitor", "Main display or every screen.", SettingsPage::Island),
    ("Edge margin", "Distance from the side along the top.", SettingsPage::Island),
    ("Height on the side", "Vertical position on Left side or Right side.", SettingsPage::Island),
    ("Hidden until hover", "Nothing on screen until cursor touches the edge.", SettingsPage::Island),
    ("Open delay", "Hover dwell milliseconds before opening.", SettingsPage::Island),
    ("Animation speed", "Relaxed, Normal, Quick.", SettingsPage::Island),
    ("Reverse scrolling on the island", "Reverse mouse wheel direction.", SettingsPage::Island),
    ("Hide from screenshots and recordings", "Exclude island from capture and screen sharing.", SettingsPage::Island),
    ("Per-app rules", "Normal, Slim, Hide or Game strip per application.", SettingsPage::Island),
    ("WinDock taskbar", "Bottom or side notch/island taskbar replacement.", SettingsPage::Taskbar),
    ("Dock effect", "Icons grow smoothly as the pointer passes over them.", SettingsPage::Taskbar),
    ("WinDock Start", "Custom Start menu with search and power controls.", SettingsPage::Taskbar),
    ("Hide the taskbar", "Hide Windows taskbar while WinDock runs.", SettingsPage::Taskbar),
    ("Custom Alt+Tab animation", "3D Ring, Fan or Flip 3D window switcher.", SettingsPage::Taskbar),
    ("Volume HUD", "Show volume changes in the island and hide Windows popup.", SettingsPage::Panels),
    ("Brightness HUD", "Show screen brightness changes.", SettingsPage::Panels),
    ("Battery HUD", "Charging, unplugged, low battery and time left.", SettingsPage::Panels),
    ("Bluetooth devices", "Connect and disconnect with battery level.", SettingsPage::Panels),
    ("Caps Lock and Num Lock", "Lock keys HUD indicator.", SettingsPage::Panels),
    ("Mirror notifications", "Show notifications in the island and Notifications tab.", SettingsPage::Panels),
    ("Lyrics", "LRCLIB synced lyrics under the progress bar.", SettingsPage::Panels),
    ("Show the song title in the closed island", "Show song title in the collapsed pill.", SettingsPage::Panels),
    ("Files tab", "Drag-and-drop shelf and Send to phone over Wi-Fi.", SettingsPage::Panels),
    ("Clipboard history", "Keep copied text, pinned clips and reusable snippets.", SettingsPage::Panels),
    ("Sensor indicator", "Privacy dot for microphone, camera and screen capture.", SettingsPage::Panels),
    ("Downloads", "Live download speed and finished readout.", SettingsPage::Panels),
    ("Controls tab", "Sliders and quick toggles for Wi-Fi, Bluetooth, Night light.", SettingsPage::Panels),
    ("Web tab", "YouTube Music, YouTube, Spotify quick web pins.", SettingsPage::Panels),
    ("Deck tab", "Phone trackpad, media remote and launcher.", SettingsPage::Panels),
    ("Launcher tab", "Screenshot, snip, recording and 6 app slots.", SettingsPage::Panels),
    ("Widgets", "Pick up to 4 of 24 widgets + pin Day clock to desktop.", SettingsPage::Widgets),
    ("Day clock on the desktop", "Classic, Big date, Stacked words, Outline, Mono time.", SettingsPage::Widgets),
    ("Weather", "City, Fahrenheit, Minimal or Colourful look.", SettingsPage::Widgets),
    ("Calendar feed", "Private .ics link for upcoming meetings and events.", SettingsPage::Widgets),
    ("Focus timer", "Pomodoro focus and break minutes.", SettingsPage::Widgets),
    ("Live wallpaper", "Play an MP4/MOV/MKV/WebM video behind desktop icons with Hue/Sat/Bright/Contrast.", SettingsPage::Wallpaper),
    ("Call timer", "Show live talk duration and quick mute when mic is open.", SettingsPage::Calls),
    ("Microphone HUD", "Mute/unmute readout.", SettingsPage::Calls),
    ("Meeting clock", "Remaining time for overlapping calendar meetings.", SettingsPage::Calls),
    ("OBS Studio", "REC / LIVE pill status, scene and hotkeys via WebSocket v5.", SettingsPage::Streaming),
    ("Stream chat", "Twitch and YouTube read-only floating transparent chat drawer.", SettingsPage::Streaming),
    ("Gamer overlay", "Slim FPS, CPU, GPU, RAM, network and clock strip in games.", SettingsPage::Gaming),
    ("Show AI agents", "Claude Code, Codex, Antigravity, Hermes and custom agents.", SettingsPage::AiAgents),
    ("Claude Code / Codex / Antigravity / Hermes", "Connect / Disconnect local agent hooks safely with backup.", SettingsPage::AiAgents),
    ("Export folders", "Watch Premiere/Resolve/Blender render folders.", SettingsPage::Tools),
    ("Night light warning", "Warn when Night light is on in colour-critical creative apps.", SettingsPage::Tools),
    ("Notify endpoint", "Local HTTP endpoint on 127.0.0.1:47823 for scripts and builds.", SettingsPage::Tools),
    ("Reminders", "Quick reminders with repeat and chime sound.", SettingsPage::Tools),
    ("Ticker", "Live stocks, crypto and price alerts (BTC>100000).", SettingsPage::Tools),
    ("Hotkeys", "All 18 customizable global keyboard shortcuts.", SettingsPage::Keys),
    ("Footprint", "Live RAM MB and CPU % usage readout.", SettingsPage::About),
];

/// Colors matching the exact WinDock obsidian Settings screenshot
struct Chrome {
    bg: Rgba,
    divider: Rgba,
    row_line: Rgba,
    nav_active: Rgba,
    nav_hover: Rgba,
    ctrl_bg: Rgba,
    ctrl_border: Rgba,
    white: Rgba,
    t_pri: Rgba,
    t_sec: Rgba,
    t_mut: Rgba,
    accent: Rgba,
}

pub fn render_settings_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    ui: &mut SettingsUiState,
    hover_pt: Option<(f32, f32)>,
) -> Vec<(Rect, SettingsAction)> {
    let mut hits: Vec<(Rect, SettingsAction)> = Vec::new();
    let acc = accent_color(st.settings.accent, st.settings.surface, st.windows_accent);
    let hc = st.settings.effective_higher_contrast();
    let ts = st.settings.window_text_scale();
    let font = st.settings.font.as_str();

    let c = Chrome {
        bg: Rgba::hex(0x0c0c0e),
        divider: Rgba::hex(0x1f1f24),
        row_line: Rgba::hex(0x19191e),
        nav_active: Rgba::hex(0x1a1a1f),
        nav_hover: Rgba::hex(0x141418),
        ctrl_bg: Rgba::hex(0x151519),
        ctrl_border: Rgba::hex(0x2c2c34),
        white: Rgba::rgb(255, 255, 255),
        t_pri: Rgba::hex(0xf2f2f5),
        t_sec: if hc { Rgba::hex(0xb8b8c2) } else { Rgba::hex(0x888892) },
        t_mut: if hc { Rgba::hex(0x9696a2) } else { Rgba::hex(0x6e6e78) },
        accent: acc,
    };

    surf.clear_transparent(gpu);
    unsafe { surf.d2d_ctx.BeginDraw(); }

    let full = Rect::new(0.0, 0.0, SETTINGS_W as f32, SETTINGS_H as f32);
    fill_rrect(surf, full, 12.0, c.bg);
    stroke_rrect(surf, Rect::new(0.5, 0.5, SETTINGS_W as f32 - 1.0, SETTINGS_H as f32 - 1.0), 12.0, Rgba::hex(0x282830), 1.0);

    // ─── TOP BAR (exact match to WinDock screenshot) ───
    let logo_r = Rect::new(22.0, 14.0, 22.0, 22.0);
    fill_rrect(surf, logo_r, 5.0, Rgba::hex(0x18181d));
    stroke_rrect(surf, logo_r, 5.0, Rgba::hex(0x2e2e36), 1.0);
    draw_icon(gpu, surf, Icon::NotchLogo, Rect::new(25.0, 17.0, 16.0, 16.0), Rgba::hex(0xd8d8df), 1.6);

    draw_text_left(surf, gpu, "WinDock", Rect::new(54.0, 12.0, 100.0, 26.0), font, 14.0, 650, c.t_pri);
    draw_text_left(surf, gpu, concat!("v", env!("CARGO_PKG_VERSION")), Rect::new(124.0, 13.0, 80.0, 24.0), "GeistMono", 11.0, 450, c.t_mut);

    let close_r = Rect::new(SETTINGS_W as f32 - 38.0, 11.0, 26.0, 26.0);
    let close_hov = hover_pt.map(|(x, y)| close_r.contains(x, y)).unwrap_or(false);
    if close_hov {
        fill_rrect(surf, close_r, 6.0, Rgba::hex(0x222228));
    }
    draw_icon(
        gpu,
        surf,
        Icon::Close,
        Rect::new(close_r.x + 6.0, close_r.y + 6.0, 14.0, 14.0),
        if close_hov { c.white } else { c.t_sec },
        1.5,
    );
    hits.push((close_r, SettingsAction::Close));

    // Vertical divider separating Sidebar and Content pane
    draw_line(surf, SIDEBAR_W, HEADER_H + 4.0, SIDEBAR_W, SETTINGS_H as f32 - 14.0, c.divider, 1.0);

    // ─── LEFT SIDEBAR: Search pill + exact 15 navigation pages ───
    let search_r = Rect::new(14.0, HEADER_H + 6.0, SIDEBAR_W - 28.0, 34.0);
    fill_rrect(surf, search_r, 17.0, Rgba::hex(0x131317));
    stroke_rrect(
        surf,
        search_r,
        17.0,
        if ui.search_focused { acc } else { Rgba::hex(0x282830) },
        1.0,
    );
    draw_icon(
        gpu,
        surf,
        Icon::Search,
        Rect::new(search_r.x + 11.0, search_r.y + 9.0, 15.0, 15.0),
        c.t_mut,
        1.55,
    );
    if ui.search_query.is_empty() && !ui.search_focused {
        draw_text_left(
            surf,
            gpu,
            crate::core::i18n::tr(&st.settings.language, "Search settings"),
            Rect::new(search_r.x + 32.0, search_r.y, search_r.w - 40.0, search_r.h),
            font,
            12.5,
            450,
            c.t_mut,
        );
    } else {
        let disp = if ui.search_focused {
            format!("{}|", ui.search_query)
        } else {
            ui.search_query.clone()
        };
        draw_text_left(
            surf,
            gpu,
            &disp,
            Rect::new(search_r.x + 32.0, search_r.y, search_r.w - 54.0, search_r.h),
            font,
            12.5,
            500,
            c.t_pri,
        );
        if !ui.search_query.is_empty() {
            let clr = Rect::new(search_r.x + search_r.w - 24.0, search_r.y + 7.0, 20.0, 20.0);
            draw_icon(gpu, surf, Icon::Close, Rect::new(clr.x + 4.0, clr.y + 4.0, 12.0, 12.0), c.t_sec, 1.5);
            hits.push((clr, SettingsAction::ClearSearch));
        }
    }
    hits.push((search_r, SettingsAction::FocusSearch));

    let nav_y0 = HEADER_H + 52.0;
    let nav_h = 34.0;
    let nav_gap = 2.0;
    for (i, &pg) in SettingsPage::ALL.iter().enumerate() {
        let nr = Rect::new(12.0, nav_y0 + i as f32 * (nav_h + nav_gap), SIDEBAR_W - 24.0, nav_h);
        let active = ui.search_query.is_empty() && ui.page == pg;
        let hov = hover_pt.map(|(x, y)| nr.contains(x, y)).unwrap_or(false);
        if active {
            fill_rrect(surf, nr, 8.0, c.nav_active);
        } else if hov {
            fill_rrect(surf, nr, 8.0, c.nav_hover);
        }
        let ic_col = if active { c.t_pri } else { c.t_sec };
        draw_icon(
            gpu,
            surf,
            pg.icon(),
            Rect::new(nr.x + 12.0, nr.y + 9.0, 16.0, 16.0),
            ic_col,
            1.5,
        );
        draw_text_left(
            surf,
            gpu,
            crate::core::i18n::tr(&st.settings.language, pg.label()),
            Rect::new(nr.x + 38.0, nr.y, nr.w - 56.0, nr.h),
            font,
            13.0,
            if active { 600 } else { 450 },
            if active { c.white } else { Rgba::hex(0xccccd4) },
        );
        // Signature right-aligned tiny rounded accent square on the active nav item (or green update dot on About!)
        if pg == SettingsPage::About && st.updater.status == UpdateStatus::Available {
            fill_circle(surf, nr.x + nr.w - 13.5, nr.y + nr.h * 0.5, 3.8, COLOR_GREEN);
        } else if active {
            fill_rrect(surf, Rect::new(nr.x + nr.w - 16.0, nr.y + (nr.h - 5.0) * 0.5, 5.0, 5.0), 1.5, acc);
        }
        hits.push((nr, SettingsAction::SelectPage(pg)));
    }

    // ─── RIGHT SCROLLABLE CONTENT PANE ───
    let pane_x = SIDEBAR_W + 38.0;
    let pane_w = SETTINGS_W as f32 - pane_x - 36.0;
    let clip_rect = Rect::new(SIDEBAR_W + 1.0, HEADER_H, SETTINGS_W as f32 - SIDEBAR_W - 2.0, SETTINGS_H as f32 - HEADER_H - 8.0);

    unsafe {
        surf.d2d_ctx.PushAxisAlignedClip(
            &clip_rect.d2d(),
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }

    let mut content_hits: Vec<(Rect, SettingsAction)> = Vec::new();
    let mut y = HEADER_H + 18.0 - ui.scroll_y;
    let start_y = y;

    // Status toast banner if recently triggered (e.g. "Connected Claude Code", "Copied")
    if let Some((ref msg, when)) = ui.status_msg {
        if when.elapsed().as_secs() < 4 {
            let tr = Rect::new(pane_x, y, pane_w, 30.0);
            fill_rrect(surf, tr, 8.0, acc.with_alpha(0.18));
            stroke_rrect(surf, tr, 8.0, acc.with_alpha(0.45), 1.0);
            draw_text_left(surf, gpu, msg, Rect::new(tr.x + 12.0, tr.y, tr.w - 24.0, tr.h), font, 12.0, 550, c.t_pri);
            y += 40.0;
        }
    }

    let mut dropdown_overlay: Option<(Rect, Vec<(String, SettingsAction, bool)>)> = None;

    if !ui.search_query.trim().is_empty() {
        let q = ui.search_query.trim().to_ascii_lowercase();
        let matches: Vec<_> = SEARCH_INDEX
            .iter()
            .filter(|(t, d, p)| {
                t.to_ascii_lowercase().contains(&q)
                    || d.to_ascii_lowercase().contains(&q)
                    || p.label().to_ascii_lowercase().contains(&q)
            })
            .collect();
        draw_text_left(surf, gpu, "SEARCH", Rect::new(pane_x, y, pane_w, 16.0), font, 10.5, 600, c.t_mut);
        y += 18.0;
        let heading = if matches.is_empty() {
            format!("Nothing matches “{}”", ui.search_query.trim())
        } else if matches.len() == 1 {
            format!("1 setting for “{}”", ui.search_query.trim())
        } else {
            format!("{} settings for “{}”", matches.len(), ui.search_query.trim())
        };
        draw_text_left(surf, gpu, &heading, Rect::new(pane_x, y, pane_w, 34.0), font, 24.0 * ts, 700, c.white);
        y += 46.0;
        if matches.is_empty() {
            draw_text_wrap(
                surf,
                gpu,
                "Try another word: a feature (lyrics, clipboard), a thing it does (mute, hide), or a page's name.",
                Rect::new(pane_x, y, pane_w, 48.0),
                font,
                12.5 * ts,
                400,
                c.t_sec,
            );
            y += 60.0;
        } else {
            for &(title, desc, pg) in &matches {
                let row_r = Rect::new(pane_x, y, pane_w, 58.0);
                let hov = hover_pt.map(|(x, yy)| row_r.contains(x, yy)).unwrap_or(false);
                if hov {
                    fill_rrect(surf, Rect::new(row_r.x - 8.0, row_r.y, row_r.w + 16.0, row_r.h), 8.0, c.nav_hover);
                }
                draw_text_left(surf, gpu, title, Rect::new(pane_x, y + 6.0, pane_w - 110.0, 20.0), font, 13.5 * ts, 600, c.t_pri);
                draw_text_left(surf, gpu, desc, Rect::new(pane_x, y + 28.0, pane_w - 110.0, 20.0), font, 12.0 * ts, 400, c.t_sec);
                let badge = Rect::new(pane_x + pane_w - 94.0, y + 16.0, 94.0, 24.0);
                fill_rrect(surf, badge, 12.0, c.nav_active);
                draw_text_center(surf, gpu, pg.label(), badge, font, 11.0, 550, c.t_sec);
                draw_line(surf, pane_x, y + 58.0, pane_x + pane_w, y + 58.0, c.row_line, 1.0);
                content_hits.push((row_r, SettingsAction::SelectPage(*pg)));
                y += 60.0;
            }
        }
    } else {
        // Eyebrow + Page Heading (matches screenshot pixel-for-pixel + live Language i18n!)
        draw_text_left(surf, gpu, crate::core::i18n::tr(&st.settings.language, "SETTINGS"), Rect::new(pane_x, y, pane_w, 16.0), font, 10.5, 600, c.t_mut);
        y += 18.0;
        draw_text_left(surf, gpu, crate::core::i18n::tr(&st.settings.language, ui.page.label()), Rect::new(pane_x, y, pane_w, 36.0), font, 26.0 * ts, 700, c.white);
        y += 52.0;

        let mut ctx = PageDrawCtx {
            gpu,
            surf,
            c: &c,
            font,
            ts,
            x: pane_x,
            w: pane_w,
            y: &mut y,
            hits: &mut content_hits,
            hover_pt,
            dropdown_overlay: &mut dropdown_overlay,
            open_dropdown: ui.open_dropdown,
            active_field: &ui.active_field,
            field_buf: &ui.field_buf,
        };

        match ui.page {
            SettingsPage::General => render_page_general(&mut ctx, st),
            SettingsPage::Accessibility => render_page_accessibility(&mut ctx, st),
            SettingsPage::Appearance => render_page_appearance(&mut ctx, st),
            SettingsPage::Island => render_page_island(&mut ctx, st),
            SettingsPage::Taskbar => render_page_taskbar(&mut ctx, st),
            SettingsPage::Panels => render_page_panels(&mut ctx, st),
            SettingsPage::Widgets => render_page_widgets(&mut ctx, st),
            SettingsPage::Wallpaper => render_page_wallpaper(&mut ctx, st),
            SettingsPage::Calls => render_page_calls(&mut ctx, st),
            SettingsPage::Streaming => render_page_streaming(&mut ctx, st),
            SettingsPage::Gaming => render_page_gaming(&mut ctx, st),
            SettingsPage::AiAgents => render_page_ai_agents(&mut ctx, st, ui),
            SettingsPage::Tools => render_page_tools(&mut ctx, st),
            SettingsPage::Keys => render_page_keys(&mut ctx, st, ui),
            SettingsPage::About => render_page_about(&mut ctx, st),
        }
    }

    let total_content_h = (y - start_y) + 42.0;
    let visible_h = SETTINGS_H as f32 - HEADER_H - 24.0;
    ui.max_scroll = (total_content_h - visible_h).max(0.0);
    if ui.scroll_y > ui.max_scroll {
        ui.scroll_y = ui.max_scroll;
    }

    // Thin unobtrusive scrollbar when content scrolls
    if ui.max_scroll > 2.0 {
        let track_y = HEADER_H + 12.0;
        let track_h = visible_h - 8.0;
        let thumb_h = (track_h * (visible_h / total_content_h)).clamp(28.0, track_h);
        let thumb_y = track_y + (ui.scroll_y / ui.max_scroll) * (track_h - thumb_h);
        fill_rrect(
            surf,
            Rect::new(SETTINGS_W as f32 - 10.0, thumb_y, 4.0, thumb_h),
            2.0,
            Rgba::from_u8(255, 255, 255, 42),
        );
    }

    // Only accept content hits that lie inside the visible scroll clip area
    for (r, act) in content_hits {
        if r.y + r.h >= clip_rect.y && r.y <= clip_rect.y + clip_rect.h {
            hits.push((r, act));
        }
    }

    // Draw open dropdown popup ABOVE scrolled content (clipped to window, not row)
    unsafe { surf.d2d_ctx.PopAxisAlignedClip(); }

    if let Some((anchor, options)) = dropdown_overlay {
        let item_h = 30.0;
        let max_visible = 10usize;
        let total_opts = options.len();
        let max_scroll = total_opts.saturating_sub(max_visible);
        ui.dropdown_max_scroll = max_scroll;
        if ui.dropdown_scroll > max_scroll {
            ui.dropdown_scroll = max_scroll;
        }
        let vis_count = total_opts.min(max_visible);
        let pop_h = (vis_count as f32 * item_h + 10.0).min(320.0);
        let pop_y = if anchor.y + anchor.h + 4.0 + pop_h > SETTINGS_H as f32 - 12.0 {
            (anchor.y - pop_h - 4.0).max(HEADER_H + 4.0)
        } else {
            anchor.y + anchor.h + 4.0
        };
        let pop_r = Rect::new(anchor.x, pop_y, anchor.w.max(200.0), pop_h);
        fill_rrect(surf, pop_r, 10.0, Rgba::hex(0x18181d));
        stroke_rrect(surf, pop_r, 10.0, Rgba::hex(0x363640), 1.0);
        // Prepend dropdown item hits so they win hit-testing over rows underneath!
        let mut pop_hits = Vec::new();
        let is_mono_dd = ui.open_dropdown == Some(DropdownId::AiModel);
        let dd_font = if is_mono_dd { "GeistMono" } else { font };
        let dd_size = if is_mono_dd { 11.2 } else { 12.5 };
        for (vis_idx, (lbl, act, selected)) in options.into_iter().skip(ui.dropdown_scroll).take(vis_count).enumerate() {
            let ir = Rect::new(
                pop_r.x + 5.0,
                pop_r.y + 5.0 + vis_idx as f32 * item_h,
                pop_r.w - if max_scroll > 0 { 16.0 } else { 10.0 },
                item_h - 2.0,
            );
            let hov = hover_pt.map(|(x, yy)| ir.contains(x, yy)).unwrap_or(false);
            if selected || hov {
                fill_rrect(surf, ir, 6.0, if selected { Rgba::hex(0x272730) } else { Rgba::hex(0x202027) });
            }
            draw_text_left(surf, gpu, &lbl, Rect::new(ir.x + 10.0, ir.y, ir.w - 30.0, ir.h), dd_font, dd_size, if selected { 600 } else { 450 }, c.t_pri);
            if selected {
                draw_icon(gpu, surf, Icon::Check, Rect::new(ir.x + ir.w - 22.0, ir.y + 7.0, 14.0, 14.0), acc, 1.8);
            }
            pop_hits.push((ir, act));
        }
        // Thin scrollbar when dropdown has more than max_visible entries
        if max_scroll > 0 {
            let track_h = (pop_r.h - 14.0).max(16.0);
            let thumb_h = (track_h * (vis_count as f32 / total_opts as f32)).clamp(20.0, track_h);
            let thumb_y = pop_r.y + 7.0 + (ui.dropdown_scroll as f32 / max_scroll as f32) * (track_h - thumb_h);
            fill_rrect(surf, Rect::new(pop_r.x + pop_r.w - 7.0, thumb_y, 3.5, thumb_h), 2.0, Rgba::from_u8(255, 255, 255, 68));
        }
        pop_hits.extend(hits);
        hits = pop_hits;
    } else {
        ui.dropdown_max_scroll = 0;
    }

    unsafe { let _ = surf.d2d_ctx.EndDraw(None, None); }
    hits
}

/* ==================== REUSABLE WINDOCK EDITORIAL ROW CONTROLS ==================== */

struct PageDrawCtx<'a> {
    gpu: &'a GpuCore,
    surf: &'a mut WindowSurface,
    c: &'a Chrome,
    font: &'a str,
    ts: f32,
    x: f32,
    w: f32,
    y: &'a mut f32,
    hits: &'a mut Vec<(Rect, SettingsAction)>,
    hover_pt: Option<(f32, f32)>,
    dropdown_overlay: &'a mut Option<(Rect, Vec<(String, SettingsAction, bool)>)>,
    open_dropdown: Option<DropdownId>,
    active_field: &'a Option<TextFieldId>,
    field_buf: &'a str,
}

impl<'a> PageDrawCtx<'a> {
    fn section(&mut self, title: &str) {
        draw_text_left(
            self.surf,
            self.gpu,
            title,
            Rect::new(self.x, *self.y, self.w, 16.0),
            self.font,
            10.5,
            600,
            self.c.t_mut,
        );
        *self.y += 22.0;
        draw_line(self.surf, self.x, *self.y, self.x + self.w, *self.y, self.c.divider, 1.0);
        *self.y += 14.0;
    }

    fn section_gap(&mut self) {
        *self.y += 20.0;
    }

    /// Computes exact vertical height for a title + wrapped description row
    fn row_text(&mut self, title: &str, desc: &str, left_w: f32) -> (f32, f32) {
        let top = *self.y;
        let title_h = 20.0 * self.ts;
        draw_text_left(
            self.surf,
            self.gpu,
            title,
            Rect::new(self.x, top, left_w, title_h),
            self.font,
            13.5 * self.ts,
            600,
            self.c.t_pri,
        );
        let desc_h = if desc.is_empty() {
            0.0
        } else {
            let h = measure_wrap_height(self.surf, self.gpu, desc, self.font, 12.0 * self.ts, 400, left_w).max(16.0);
            draw_text_wrap(
                self.surf,
                self.gpu,
                desc,
                Rect::new(self.x, top + title_h + 3.0, left_w, h + 4.0),
                self.font,
                12.0 * self.ts,
                400,
                self.c.t_sec,
            );
            h + 4.0
        };
        let row_h = (title_h + desc_h).max(34.0);
        (top, row_h)
    }

    fn finish_row(&mut self, row_h: f32) {
        *self.y += row_h + 16.0;
        draw_line(self.surf, self.x, *self.y, self.x + self.w, *self.y, self.c.row_line, 1.0);
        *self.y += 16.0;
    }

    /// Exact WinDock white-pill toggle switch (`46x26`, ON = white pill + dark knob)
    fn toggle_row(&mut self, title: &str, desc: &str, on: bool, act: SettingsAction) {
        let left_w = self.w - 76.0;
        let (top, row_h) = self.row_text(title, desc, left_w);
        let sw = Rect::new(self.x + self.w - 46.0, top + (row_h - 26.0) * 0.5, 46.0, 26.0);
        if on {
            fill_rrect(self.surf, sw, 13.0, self.c.white);
            fill_circle(self.surf, sw.x + sw.w - 13.0, sw.y + 13.0, 9.2, Rgba::hex(0x0c0c0e));
        } else {
            fill_rrect(self.surf, sw, 13.0, Rgba::hex(0x1b1b20));
            stroke_rrect(self.surf, sw, 13.0, Rgba::hex(0x34343d), 1.0);
            fill_circle(self.surf, sw.x + 13.0, sw.y + 13.0, 8.8, Rgba::hex(0x6e6e78));
        }
        self.hits.push((sw, act));
        self.finish_row(row_h);
    }

    /// Exact WinDock white-pill segmented control with proportional segment widths (zero truncation!)
    fn segmented_row(&mut self, title: &str, desc: &str, items: &[(&str, bool, SettingsAction)]) {
        let raw_widths: Vec<f32> = items
            .iter()
            .map(|(l, _, _)| (l.len() as f32 * 7.4 + 26.0).max(52.0))
            .collect();
        let raw_sum: f32 = raw_widths.iter().sum();
        let max_seg_w = (self.w * 0.56).min(360.0);
        let seg_w = (raw_sum + 6.0).min(max_seg_w);
        let scale = (seg_w - 6.0) / raw_sum.max(1.0);
        let left_w = (self.w - seg_w - 20.0).max(180.0);
        let (top, row_h) = self.row_text(title, desc, left_w);
        let track = Rect::new(self.x + self.w - seg_w, top + (row_h - 32.0) * 0.5, seg_w, 32.0);
        fill_rrect(self.surf, track, 16.0, self.c.ctrl_bg);
        stroke_rrect(self.surf, track, 16.0, self.c.ctrl_border, 1.0);

        let mut cx = track.x + 3.0;
        for (i, (lbl, active, act)) in items.iter().enumerate() {
            let cw = raw_widths[i] * scale;
            let ir = Rect::new(cx, track.y + 3.0, cw, track.h - 6.0);
            if *active {
                fill_rrect(self.surf, ir, 13.0, self.c.white);
            }
            draw_text_center(
                self.surf,
                self.gpu,
                lbl,
                ir,
                self.font,
                12.0,
                if *active { 650 } else { 500 },
                if *active { Rgba::hex(0x0c0c0e) } else { Rgba::hex(0xa2a2ae) },
            );
            self.hits.push((ir, act.clone()));
            cx += cw;
        }
        self.finish_row(row_h);
    }

    /// Exact WinDock dark rounded dropdown with chevron (matches "Same as Windows v" in screenshot!)
    fn dropdown_row(
        &mut self,
        id: DropdownId,
        title: &str,
        desc: &str,
        current_label: &str,
        options: Vec<(String, SettingsAction, bool)>,
    ) {
        let dd_w = if matches!(id, DropdownId::AiProvider | DropdownId::AiModel) { 274.0 } else { 210.0 };
        let left_w = self.w - dd_w - 24.0;
        let (top, row_h) = self.row_text(title, desc, left_w);
        let box_r = Rect::new(self.x + self.w - dd_w, top + (row_h - 34.0) * 0.5, dd_w, 34.0);
        let open = self.open_dropdown == Some(id);
        fill_rrect(self.surf, box_r, 8.0, self.c.ctrl_bg);
        stroke_rrect(self.surf, box_r, 8.0, if open { self.c.accent } else { self.c.ctrl_border }, 1.0);
        let lbl_font = if id == DropdownId::AiModel { "GeistMono" } else { self.font };
        let lbl_size = if id == DropdownId::AiModel { 11.2 } else { 12.5 };
        draw_text_left(
            self.surf,
            self.gpu,
            current_label,
            Rect::new(box_r.x + 12.0, box_r.y, box_r.w - 34.0, box_r.h),
            lbl_font,
            lbl_size,
            500,
            self.c.t_pri,
        );
        draw_icon(
            self.gpu,
            self.surf,
            Icon::ChevronDown,
            Rect::new(box_r.x + box_r.w - 24.0, box_r.y + 10.0, 14.0, 14.0),
            self.c.t_sec,
            1.6,
        );
        self.hits.push((box_r, SettingsAction::ToggleDropdown(id)));
        if open {
            *self.dropdown_overlay = Some((box_r, options));
        }
        self.finish_row(row_h);
    }

    fn slider_row(
        &mut self,
        id: SliderId,
        title: &str,
        desc: &str,
        val: f32,
        min: f32,
        max: f32,
        unit_label: &str,
    ) {
        let ctrl_w = 216.0;
        let left_w = self.w - ctrl_w - 24.0;
        let (top, row_h) = self.row_text(title, desc, left_w);
        let cy = top + row_h * 0.5;
        let val_r = Rect::new(self.x + self.w - ctrl_w, cy - 10.0, 56.0, 20.0);
        draw_text_right(self.surf, self.gpu, unit_label, val_r, "GeistMono", 11.5, 550, self.c.t_sec);

        let track = Rect::new(self.x + self.w - 150.0, cy - 2.0, 144.0, 4.0);
        let frac = ((val - min) / (max - min).max(0.001)).clamp(0.0, 1.0);
        fill_rrect(self.surf, track, 2.0, Rgba::hex(0x2a2a33));
        fill_rrect(self.surf, Rect::new(track.x, track.y, (track.w * frac).max(4.0), track.h), 2.0, self.c.white);
        fill_circle(self.surf, track.x + track.w * frac, cy, 7.0, self.c.white);
        let hit_r = Rect::new(track.x - 8.0, cy - 14.0, track.w + 16.0, 28.0);
        self.hits.push((hit_r, SettingsAction::SliderDrag(track, id, frac)));
        self.finish_row(row_h);
    }

    fn text_row(
        &mut self,
        id: TextFieldId,
        title: &str,
        desc: &str,
        current: &str,
        placeholder: &str,
    ) {
        let ctrl_w = 230.0;
        let left_w = self.w - ctrl_w - 24.0;
        let (top, row_h) = self.row_text(title, desc, left_w);
        let box_r = Rect::new(self.x + self.w - ctrl_w, top + (row_h - 34.0) * 0.5, ctrl_w, 34.0);
        let focused = self.active_field.as_ref() == Some(&id);
        fill_rrect(self.surf, box_r, 8.0, Rgba::hex(0x131317));
        stroke_rrect(self.surf, box_r, 8.0, if focused { self.c.accent } else { self.c.ctrl_border }, 1.0);
        let val = if focused { self.field_buf } else { current };
        if val.is_empty() && !focused {
            draw_text_left(self.surf, self.gpu, placeholder, Rect::new(box_r.x + 10.0, box_r.y, box_r.w - 20.0, box_r.h), self.font, 12.0, 400, self.c.t_mut);
        } else {
            let show = if focused { format!("{}|", val) } else { val.to_string() };
            draw_text_left(self.surf, self.gpu, &show, Rect::new(box_r.x + 10.0, box_r.y, box_r.w - 20.0, box_r.h), "GeistMono", 11.5, 500, self.c.t_pri);
        }
        self.hits.push((box_r, SettingsAction::FocusTextField(id, current.to_string())));
        self.finish_row(row_h);
    }

    fn button_row(&mut self, title: &str, desc: &str, btn_label: &str, primary: bool, act: SettingsAction) {
        let bw = (btn_label.len() as f32 * 7.6 + 32.0).clamp(96.0, 210.0);
        let left_w = self.w - bw - 24.0;
        let (top, row_h) = self.row_text(title, desc, left_w);
        let br = Rect::new(self.x + self.w - bw, top + (row_h - 32.0) * 0.5, bw, 32.0);
        let hov = self.hover_pt.map(|(x, y)| br.contains(x, y)).unwrap_or(false);
        if primary {
            fill_rrect(self.surf, br, 8.0, if hov { Rgba::hex(0xe4e4ec) } else { self.c.white });
            draw_text_center(self.surf, self.gpu, btn_label, br, self.font, 12.0, 650, Rgba::hex(0x0c0c0e));
        } else {
            fill_rrect(self.surf, br, 8.0, if hov { Rgba::hex(0x222229) } else { self.c.ctrl_bg });
            stroke_rrect(self.surf, br, 8.0, self.c.ctrl_border, 1.0);
            draw_text_center(self.surf, self.gpu, btn_label, br, self.font, 12.0, 550, self.c.t_pri);
        }
        self.hits.push((br, act));
        self.finish_row(row_h);
    }

    fn pill_button(&mut self, r: Rect, label: &str, active: bool, act: SettingsAction) {
        let hov = self.hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false);
        if active {
            fill_rrect(self.surf, r, 8.0, self.c.white);
            draw_text_center(self.surf, self.gpu, label, r, self.font, 11.5, 650, Rgba::hex(0x0c0c0e));
        } else {
            fill_rrect(self.surf, r, 8.0, if hov { Rgba::hex(0x202028) } else { self.c.ctrl_bg });
            stroke_rrect(self.surf, r, 8.0, self.c.ctrl_border, 1.0);
            draw_text_center(self.surf, self.gpu, label, r, self.font, 11.5, 500, Rgba::hex(0xb8b8c4));
        }
        self.hits.push((r, act));
    }

    fn hint(&mut self, text: &str) {
        let h = measure_wrap_height(self.surf, self.gpu, text, self.font, 11.5 * self.ts, 400, self.w).max(16.0);
        draw_text_wrap(self.surf, self.gpu, text, Rect::new(self.x, *self.y, self.w, h + 4.0), self.font, 11.5 * self.ts, 400, self.c.t_mut);
        *self.y += h + 14.0;
    }
}

/* ==================== ALL 15 SETTINGS PAGES ==================== */

fn render_page_general(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("LANGUAGE");
    let langs = [
        ("auto", "Same as Windows"),
        ("en", "English"),
        ("es", "Español"),
        ("fr", "Français"),
        ("de", "Deutsch"),
        ("ja", "日本語"),
        ("ko", "한국어"),
        ("zh", "中文"),
    ];
    let cur_lbl = langs.iter().find(|(k, _)| *k == st.settings.language).map(|(_, l)| *l).unwrap_or("Same as Windows");
    let opts = langs.iter().map(|(k, l)| ((*l).to_string(), SettingsAction::PickLanguage((*k).into()), st.settings.language == *k)).collect();
    ctx.dropdown_row(
        DropdownId::Language,
        "Language",
        "The island, its notices and this window. Changes apply straight away.",
        cur_lbl,
        opts,
    );

    ctx.section_gap();
    ctx.section("GENERAL");
    ctx.toggle_row(
        "Run at startup",
        "Start WinDock when you sign in to Windows.",
        st.settings.run_at_startup,
        SettingsAction::ToggleRunAtStartup,
    );
    ctx.toggle_row(
        "Slim strip under maximized windows",
        "Collapse to a thin line so the island never covers browser tabs. Rest the cursor on it to open.",
        st.settings.slim_when_covered,
        SettingsAction::ToggleSlimCovered,
    );
    ctx.segmented_row(
        "When the island opens",
        "Last tab opens the card on the tab you were on when it closed, even after a restart. Music always opens on the music card, or on the widgets while nothing is playing. A tab you have turned off is skipped.",
        &[
            ("Last tab", st.settings.open_on_last, SettingsAction::SetOpenOnLast(true)),
            ("Music", !st.settings.open_on_last, SettingsAction::SetOpenOnLast(false)),
        ],
    );
    ctx.toggle_row(
        "Draw with the processor",
        "If a black box shows around the island, or it flickers, your graphics card's driver is the likely cause: the processor draws WinDock instead. It uses a little more of the processor. Takes effect the next time WinDock starts (quit it from the tray and open it again).",
        st.settings.processor_drawing,
        SettingsAction::ToggleProcessorDrawing,
    );
}

fn render_page_accessibility(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("READABILITY");
    let sizes = [
        (0u8, "Same as Windows"),
        (1, "Default"),
        (2, "Large"),
        (3, "Larger"),
        (4, "Largest"),
        (5, "Extra large"),
    ];
    let cur = sizes.iter().find(|(k, _)| *k == st.settings.window_text_size).map(|(_, l)| *l).unwrap_or("Same as Windows");
    let opts = sizes.iter().map(|(k, l)| ((*l).to_string(), SettingsAction::PickWindowTextSize(*k), st.settings.window_text_size == *k)).collect();
    ctx.dropdown_row(
        DropdownId::WindowTextSize,
        "Text size",
        "Text in Settings and WinDock's other windows. Same as Windows follows Text size in Windows' Accessibility settings.",
        cur,
        opts,
    );
    ctx.segmented_row(
        "Higher contrast text",
        "Descriptions and other secondary text are drawn brighter, in these windows and on the island. Same as Windows turns it on with a Windows contrast theme.",
        &[
            ("Same as Windows", st.settings.higher_contrast_mode.is_none(), SettingsAction::SetHigherContrastMode(None)),
            ("On", st.settings.higher_contrast_mode == Some(true), SettingsAction::SetHigherContrastMode(Some(true))),
            ("Off", st.settings.higher_contrast_mode == Some(false), SettingsAction::SetHigherContrastMode(Some(false))),
        ],
    );

    ctx.section_gap();
    ctx.section("MOTION AND TIMING");
    ctx.segmented_row(
        "Reduce motion",
        "The island opens and closes without bouncing, and does not pulse when something changes. Same as Windows follows Animation effects in Windows settings.",
        &[
            ("Same as Windows", st.settings.reduce_motion_mode.is_none(), SettingsAction::SetReduceMotionMode(None)),
            ("On", st.settings.reduce_motion_mode == Some(true), SettingsAction::SetReduceMotionMode(Some(true))),
            ("Off", st.settings.reduce_motion_mode == Some(false), SettingsAction::SetReduceMotionMode(Some(false))),
        ],
    );
    ctx.toggle_row(
        "Keep notices longer",
        "Notices, reminders and other messages stay on the island twice as long, so there is time to read them.",
        st.settings.longer_notices,
        SettingsAction::ToggleLongerNotices,
    );
    ctx.hint("To make the island and its text bigger, use Size under Appearance. Everything the island does also has a keyboard shortcut (see and change them under Keys).");
}

fn render_page_appearance(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("SURFACE");
    draw_text_left(ctx.surf, ctx.gpu, "Surface", Rect::new(ctx.x, *ctx.y, ctx.w, 20.0), ctx.font, 13.5, 600, ctx.c.t_pri);
    *ctx.y += 24.0;
    let cols = 4;
    let gap = 8.0;
    let sw = (ctx.w - gap * (cols - 1) as f32) / cols as f32;
    for (i, &look) in SurfaceLook::ALL.iter().enumerate() {
        let r = Rect::new(ctx.x + (i % cols) as f32 * (sw + gap), *ctx.y + (i / cols) as f32 * 52.0, sw, 44.0);
        let active = st.settings.surface == look;
        let lp = resolve_palette(look, st.settings.accent, st.windows_accent, false);
        fill_rrect(ctx.surf, r, 9.0, lp.surface_bg.with_alpha(1.0));
        stroke_rrect(
            ctx.surf,
            r,
            9.0,
            if active { ctx.c.white } else { lp.rim_stroke },
            if active { 2.0 } else { 1.0 },
        );
        draw_text_center(ctx.surf, ctx.gpu, look.label(), r, ctx.font, 11.5, 600, lp.text_primary);
        ctx.hits.push((r, SettingsAction::SetSurface(look)));
    }
    *ctx.y += 3.0 * 52.0 + 4.0;
    ctx.hint("Glass bends and softly blurs what's behind the island, like liquid glass. Pure black is true black for OLED screens. Rosé, Lavender, Peach, Sakura and Candy glass bring their own accent and edge colour.");

    // 10 Accents grid
    draw_text_left(ctx.surf, ctx.gpu, "Accent", Rect::new(ctx.x, *ctx.y, ctx.w, 20.0), ctx.font, 13.5, 600, ctx.c.t_pri);
    *ctx.y += 24.0;
    let acols = 5;
    let aw = (ctx.w - gap * (acols - 1) as f32) / acols as f32;
    for (i, &ak) in AccentKind::ALL.iter().enumerate() {
        let ar = Rect::new(ctx.x + (i % acols) as f32 * (aw + gap), *ctx.y + (i / acols) as f32 * 34.0, aw, 28.0);
        let col = accent_color(ak, st.settings.surface, st.windows_accent);
        let active = st.settings.accent == ak;
        fill_rrect(ctx.surf, ar, 14.0, if active { col.with_alpha(0.24) } else { ctx.c.ctrl_bg });
        stroke_rrect(ctx.surf, ar, 14.0, if active { col } else { ctx.c.ctrl_border }, 1.0);
        fill_circle(ctx.surf, ar.x + 12.0, ar.y + 14.0, 5.0, col);
        draw_text_left(ctx.surf, ctx.gpu, ak.label(), Rect::new(ar.x + 22.0, ar.y, ar.w - 26.0, ar.h), ctx.font, 10.8, 550, ctx.c.t_pri);
        ctx.hits.push((ar, SettingsAction::SetAccent(ak)));
    }
    *ctx.y += 2.0 * 34.0 + 16.0;
    draw_line(ctx.surf, ctx.x, *ctx.y, ctx.x + ctx.w, *ctx.y, ctx.c.row_line, 1.0);
    *ctx.y += 16.0;

    ctx.slider_row(
        SliderId::GlassBlur,
        "Glass blur",
        "How softly Glass and Candy glass blur what's behind the island, its drawers and desktop widgets.",
        st.settings.glass_blur,
        0.0,
        100.0,
        &format!("{:.0}%", st.settings.glass_blur),
    );

    let fonts = ["Geist", "Inter", "Manrope", "Nunito", "Quicksand", "Roboto"];
    let fopts = fonts.iter().map(|f| ((*f).to_string(), SettingsAction::PickFont((*f).into()), st.settings.font == *f)).collect();
    ctx.dropdown_row(
        DropdownId::Font,
        "Font",
        "The letters the island, the taskbar and this window write in. Numbers keep their own even-width font.",
        &st.settings.font,
        fopts,
    );

    ctx.section_gap();
    ctx.section("SHAPE AND SIZE");
    ctx.segmented_row(
        "Shape",
        "Island floats just below the top edge, round all over. Notch hangs from the edge and curves into it, like a MacBook's.",
        &[
            ("Notch", st.settings.shape == IslandShape::Notch, SettingsAction::SetShape(IslandShape::Notch)),
            ("Island", st.settings.shape == IslandShape::Island, SettingsAction::SetShape(IslandShape::Island)),
        ],
    );
    ctx.slider_row(SliderId::Corners, "Corners", "How round the corners are, from square to fully round.", st.settings.corner_roundness, 0.0, 100.0, &format!("{:.0}%", st.settings.corner_roundness));
    ctx.slider_row(SliderId::Size, "Size", "The pill, the card and its text scale together.", st.settings.size_percent, 80.0, 140.0, &format!("{:.0}%", st.settings.size_percent));
    ctx.slider_row(SliderId::OpenSize, "Open size", "How big the island grows when it opens. The resting pill stays the same.", st.settings.open_size_percent, 80.0, 140.0, &format!("{:.0}%", st.settings.open_size_percent));
    ctx.slider_row(SliderId::TopGap, "Distance from top", "Space between the top of the screen and the island. The Notch shape always hangs from the edge.", st.settings.top_gap, 0.0, 24.0, &format!("{:.0} px", st.settings.top_gap));

    ctx.section_gap();
    ctx.section("RESTING & MUSIC");
    let idle_opts = IdleFaceKind::ALL.iter().map(|&k| (k.label().to_string(), SettingsAction::PickIdleShows(k), st.settings.idle_shows == k)).collect();
    ctx.dropdown_row(
        DropdownId::IdleShows,
        "When resting, show",
        "What the island shows while nothing plays and nothing is going on. Music, calls, downloads and timers still take it over.",
        st.settings.idle_shows.label(),
        idle_opts,
    );
    ctx.segmented_row(
        "Pet",
        "Who lives on the resting island. It walks about, sits, blinks and naps.",
        &[
            ("Cat", st.settings.idle_pet == PetKind::Cat, SettingsAction::SetPet(PetKind::Cat)),
            ("Dog", st.settings.idle_pet == PetKind::Dog, SettingsAction::SetPet(PetKind::Dog)),
            ("Bunny", st.settings.idle_pet == PetKind::Bunny, SettingsAction::SetPet(PetKind::Bunny)),
        ],
    );
    ctx.segmented_row(
        "Motion",
        "Fluid moves at your screen's full refresh rate. Battery saver keeps it under 60 FPS, Balanced does that on battery. Draws nothing while still.",
        &[
            ("Fluid", st.settings.motion == MotionMode::Fluid, SettingsAction::SetMotion(MotionMode::Fluid)),
            ("Balanced", st.settings.motion == MotionMode::Balanced, SettingsAction::SetMotion(MotionMode::Balanced)),
            ("Saver", st.settings.motion == MotionMode::Saver, SettingsAction::SetMotion(MotionMode::Saver)),
        ],
    );
    ctx.segmented_row(
        "Visualizer",
        "What plays beside the artwork on the pill while music plays: square pixels, or smooth rounded bars.",
        &[
            ("Pixels", st.settings.visualizer == PillVisualizer::Pixels, SettingsAction::SetVisualizer(PillVisualizer::Pixels)),
            ("Bars", st.settings.visualizer == PillVisualizer::Bars, SettingsAction::SetVisualizer(PillVisualizer::Bars)),
        ],
    );
    ctx.segmented_row(
        "Music card",
        "Behind the music card: the cover's colours in soft streaks, or the island's plain surface.",
        &[
            ("Album colours", st.settings.music_album_bg, SettingsAction::SetMusicAlbumBg(true)),
            ("Plain", !st.settings.music_album_bg, SettingsAction::SetMusicAlbumBg(false)),
        ],
    );

    // 6 Progress bar styles
    draw_text_left(ctx.surf, ctx.gpu, "Progress bar", Rect::new(ctx.x, *ctx.y, ctx.w, 20.0), ctx.font, 13.5, 600, ctx.c.t_pri);
    *ctx.y += 24.0;
    let pw = (ctx.w - 5.0 * 6.0) / 6.0;
    for (i, &ps) in ProgressBarStyle::ALL.iter().enumerate() {
        let r = Rect::new(ctx.x + i as f32 * (pw + 6.0), *ctx.y, pw, 30.0);
        ctx.pill_button(r, ps.label(), st.settings.progress_bar == ps, SettingsAction::SetProgress(ps));
    }
    *ctx.y += 42.0;
}

fn render_page_island(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("PLACEMENT");
    draw_text_left(ctx.surf, ctx.gpu, "Position", Rect::new(ctx.x, *ctx.y, ctx.w, 20.0), ctx.font, 13.5, 600, ctx.c.t_pri);
    *ctx.y += 22.0;
    let pos_items = [
        ("Left", IslandPosition::Left),
        ("Center", IslandPosition::Center),
        ("Right", IslandPosition::Right),
        ("Left side", IslandPosition::LeftEdge),
        ("Right side", IslandPosition::RightEdge),
    ];
    let pw = (ctx.w - 4.0 * 6.0) / 5.0;
    for (i, (lbl, pos)) in pos_items.iter().enumerate() {
        ctx.pill_button(Rect::new(ctx.x + i as f32 * (pw + 6.0), *ctx.y, pw, 30.0), lbl, st.settings.position == *pos, SettingsAction::SetPosition(*pos));
    }
    *ctx.y += 38.0;
    ctx.hint("Where the island sits: along the top edge, or upright against the left or right side, where it opens sideways into the same card.");

    let mon_lbl = if st.settings.all_monitors { "Every screen" } else { "Main display" };
    let mon_opts = vec![
        ("Main display".into(), SettingsAction::PickMonitor("main".into()), !st.settings.all_monitors),
        ("Every screen".into(), SettingsAction::PickMonitor("every".into()), st.settings.all_monitors),
    ];
    ctx.dropdown_row(
        DropdownId::Monitor,
        "Monitor",
        "The screen the island shows on. Main display follows Windows' main display.",
        mon_lbl,
        mon_opts,
    );
    ctx.slider_row(SliderId::EdgeMargin, "Edge margin", "Distance from the side of the screen when the island is left or right along the top.", st.settings.edge_margin, 0.0, 80.0, &format!("{:.0} px", st.settings.edge_margin));
    ctx.slider_row(SliderId::SidePosition, "Height on the side", "Where the island sits on the left or right side, from top to bottom.", st.settings.side_position_percent, 10.0, 90.0, &format!("{:.0}%", st.settings.side_position_percent));

    ctx.section_gap();
    ctx.section("BEHAVIOUR");
    ctx.toggle_row("Hidden until hover", "Nothing on screen until you rest the pointer on the island's edge; then the card opens as usual. Volume, notifications and calls still show.", st.settings.hidden_until_hover, SettingsAction::ToggleHiddenUntilHover);
    ctx.slider_row(SliderId::HoverDelay, "Open delay", "How long the pointer rests on the island before it opens. Over browser tabs and games it waits a little longer.", st.settings.hover_delay_ms as f32, 0.0, 600.0, &format!("{} ms", st.settings.hover_delay_ms));
    ctx.segmented_row(
        "Animation speed",
        "How fast the island and WinDock's taskbar open, close and change shape once they start. Quick takes about a third less time.",
        &[
            ("Relaxed", st.settings.animation_speed == AnimationSpeed::Relaxed, SettingsAction::SetSpeed(AnimationSpeed::Relaxed)),
            ("Normal", st.settings.animation_speed == AnimationSpeed::Normal, SettingsAction::SetSpeed(AnimationSpeed::Normal)),
            ("Quick", st.settings.animation_speed == AnimationSpeed::Quick, SettingsAction::SetSpeed(AnimationSpeed::Quick)),
        ],
    );
    ctx.toggle_row("Reverse scrolling on the island", "The wheel turns the island's tabs, lists and music volume the other way.", st.settings.reverse_island_scroll, SettingsAction::ToggleReverseScroll);

    ctx.section_gap();
    ctx.section("SCREENSHOTS AND RECORDINGS");
    ctx.toggle_row("Hide from screenshots and recordings", "You still see the island; screenshots, screen recordings, streams and screen sharing do not.", st.settings.hide_from_captures, SettingsAction::ToggleHideFromCaptures);
    ctx.toggle_row("Glass in screenshots and recordings", "Keep Glass visible in screenshots and recordings when supported by Windows.", st.settings.glass_in_recordings, SettingsAction::ToggleGlassInRecordings);

    ctx.section_gap();
    ctx.section("PER-APP RULES");
    if st.settings.app_rules.is_empty() {
        ctx.hint("No per-app rules yet. Click an open app below to choose what the island does while it is in front.");
    } else {
        for (idx, rule) in st.settings.app_rules.iter().enumerate() {
            let rr = Rect::new(ctx.x, *ctx.y, ctx.w, 36.0);
            fill_rrect(ctx.surf, rr, 8.0, ctx.c.ctrl_bg);
            draw_text_left(ctx.surf, ctx.gpu, &rule.process_name, Rect::new(rr.x + 12.0, rr.y, rr.w - 190.0, rr.h), "GeistMono", 12.0, 550, ctx.c.t_pri);
            let beh = format!("{:?}", rule.behaviour);
            ctx.pill_button(Rect::new(rr.x + rr.w - 166.0, rr.y + 4.0, 82.0, 28.0), &beh, true, SettingsAction::CycleAppRule(idx));
            ctx.pill_button(Rect::new(rr.x + rr.w - 76.0, rr.y + 4.0, 70.0, 28.0), "Remove", false, SettingsAction::RemoveAppRule(idx));
            *ctx.y += 42.0;
        }
    }
    // Quick-add chips from currently open apps!
    let mut open_procs: Vec<String> = Vec::new();
    for w in &st.open_windows {
        if !w.process_name.is_empty() && !open_procs.iter().any(|p| p.eq_ignore_ascii_case(&w.process_name)) && !st.settings.app_rules.iter().any(|r| r.process_name.eq_ignore_ascii_case(&w.process_name)) {
            open_procs.push(w.process_name.clone());
            if open_procs.len() >= 6 { break; }
        }
    }
    if !open_procs.is_empty() {
        draw_text_left(ctx.surf, ctx.gpu, "Add rule for an open app:", Rect::new(ctx.x, *ctx.y, ctx.w, 18.0), ctx.font, 11.5, 500, ctx.c.t_mut);
        *ctx.y += 22.0;
        let cw = (ctx.w - 16.0) / 3.0;
        for (i, proc_name) in open_procs.into_iter().enumerate() {
            let r = Rect::new(ctx.x + (i % 3) as f32 * (cw + 8.0), *ctx.y + (i / 3) as f32 * 34.0, cw, 28.0);
            let lbl = format!("+ {}", proc_name.trim_end_matches(".exe"));
            ctx.pill_button(r, &lbl, false, SettingsAction::AddAppRule(proc_name, AppRuleBehaviour::Slim));
        }
        *ctx.y += 72.0;
    }
}

fn render_page_taskbar(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("WINDOCK TASKBAR");
    ctx.toggle_row(
        "WinDock taskbar",
        "A notch along the bottom of your main screen in place of Windows' taskbar, in the island's look: Start, pinned and open apps, song, timer, tray and clock.",
        st.settings.custom_taskbar,
        SettingsAction::ToggleTaskbar,
    );
    ctx.segmented_row(
        "Shape",
        "Notch hangs from the bottom edge of the screen; Island floats above the edge as a rounded pill.",
        &[
            ("Notch", st.settings.taskbar_style == IslandShape::Notch, SettingsAction::SetTaskbarStyle(IslandShape::Notch)),
            ("Island", st.settings.taskbar_style == IslandShape::Island, SettingsAction::SetTaskbarStyle(IslandShape::Island)),
        ],
    );
    ctx.segmented_row(
        "Position",
        "Along the bottom of the screen, or down its left or right side.",
        &[
            ("Bottom", st.settings.taskbar_position == "bottom", SettingsAction::SetTaskbarPos("bottom".into())),
            ("Left", st.settings.taskbar_position == "left", SettingsAction::SetTaskbarPos("left".into())),
            ("Right", st.settings.taskbar_position == "right", SettingsAction::SetTaskbarPos("right".into())),
        ],
    );
    ctx.toggle_row("Hide over maximized windows", "Maximized windows get the whole screen; push the pointer to the bottom edge to bring the taskbar back.", st.settings.taskbar_auto_hide, SettingsAction::ToggleTaskbarAutoHide);
    ctx.toggle_row("On every screen", "Show a taskbar along the bottom of each screen.", st.settings.taskbar_every_screen, SettingsAction::ToggleTaskbarEveryScreen);
    ctx.toggle_row("Each screen's own apps", "Each taskbar shows the apps open on its own screen.", st.settings.taskbar_apps_on_own_screen, SettingsAction::ToggleTaskbarOwnScreen);
    ctx.toggle_row("Dock effect", "Icons grow as the pointer passes over them and make room for each other.", st.settings.taskbar_dock, SettingsAction::ToggleTaskbarDock);
    ctx.slider_row(SliderId::DockSize, "Dock size", "How big the icon under the pointer grows.", st.settings.taskbar_dock_size, 100.0, 180.0, &format!("{:.0}%", st.settings.taskbar_dock_size));
    ctx.toggle_row("Window previews", "Rest the pointer on an app to see each of its windows live with its title.", st.settings.taskbar_previews, SettingsAction::ToggleTaskbarPreviews);
    ctx.toggle_row("Windows key + number opens the taskbar's apps", "Win+1 to Win+9 bring forward the app at that place on WinDock's taskbar.", st.settings.taskbar_number_keys, SettingsAction::ToggleTaskbarNumKeys);
    ctx.toggle_row("WinDock Start", "The Start button opens WinDock's own Start menu in the island's look: pinned apps, search and power.", st.settings.own_start, SettingsAction::ToggleOwnStart);

    ctx.section_gap();
    ctx.section("SYSTEM TRAY");
    ctx.toggle_row("Show every tray icon", "All tray icons sit on the taskbar, none behind the arrow.", st.settings.taskbar_all_tray_icons, SettingsAction::ToggleAllTrayIcons);
    ctx.button_row("Choose which icons show", "With the setting above off, follows Other system tray icons in Windows settings.", "Open Windows settings", false, SettingsAction::OpenWinTaskbarSettings);

    ctx.section_gap();
    ctx.section("WINDOWS' TASKBAR");
    ctx.toggle_row("Hide the taskbar", "Takes Windows' taskbar off the screen so windows get full height. Automatically restored when WinDock closes.", st.settings.hide_windows_taskbar, SettingsAction::ToggleHideWinTaskbar);
    ctx.toggle_row("Auto-hide it while the island is on a side", "With the island on the left or right side, slide the taskbar away until you push to the bottom edge.", st.settings.auto_hide_taskbar_on_side, SettingsAction::ToggleAutoHideTaskbarOnSide);

    ctx.section_gap();
    ctx.section("ALT+TAB");
    ctx.toggle_row("Custom Alt+Tab animation", "Shows open windows in 3D with the chosen one in front. Never takes over in a game.", st.settings.alt_tab_animation, SettingsAction::ToggleAltTab);
    ctx.segmented_row(
        "Style",
        "Ring: 3D carousel. Fan: spread like playing cards. Flip 3D: tilted stack.",
        &[
            ("Ring", st.settings.alt_tab_style == AltTabStyle::Ring, SettingsAction::SetAltTabStyle(AltTabStyle::Ring)),
            ("Fan", st.settings.alt_tab_style == AltTabStyle::Fan, SettingsAction::SetAltTabStyle(AltTabStyle::Fan)),
            ("Flip 3D", st.settings.alt_tab_style == AltTabStyle::Flip3d, SettingsAction::SetAltTabStyle(AltTabStyle::Flip3d)),
        ],
    );
}

fn render_page_panels(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("HUDS");
    ctx.toggle_row("Volume", "Show volume changes in the island.", st.settings.show_volume_hud, SettingsAction::ToggleVolumeHud);
    ctx.toggle_row("Hide the Windows volume popup", "Keeps Windows' own volume and brightness popup from appearing; the island is the only readout.", st.settings.replace_volume_flyout, SettingsAction::ToggleReplaceVolumeFlyout);
    ctx.toggle_row("Brightness", "Show screen brightness changes.", st.settings.show_brightness_hud, SettingsAction::ToggleBrightnessHud);
    ctx.toggle_row("Battery", "Charging, unplugged and low battery.", st.settings.show_battery_hud, SettingsAction::ToggleBatteryHud);
    ctx.toggle_row("Time left", "Windows' estimate under the percentage in the battery HUD.", st.settings.show_battery_estimate, SettingsAction::ToggleBatteryEstimate);
    ctx.toggle_row("Bluetooth devices", "Connect and disconnect, with battery level when the device reports one.", st.settings.show_bluetooth_hud, SettingsAction::ToggleBluetoothHud);
    ctx.toggle_row("Caps Lock and Num Lock", "Show when Caps Lock, Num Lock or Scroll Lock is turned on or off.", st.settings.show_lock_keys_hud, SettingsAction::ToggleLockKeysHud);

    ctx.section_gap();
    ctx.section("NOTIFICATIONS");
    ctx.toggle_row("Mirror notifications", "New notifications appear in the island. Click one to open the app.", st.settings.mirror_notifications, SettingsAction::ToggleMirrorNotices);
    ctx.slider_row(SliderId::NotificationSeconds, "Notification time", "How long a new notification shows on the closed island before it goes.", st.settings.notification_seconds as f32, 2.0, 15.0, &format!("{} s", st.settings.notification_seconds));
    ctx.toggle_row("Notifications tab", "A tab in the card that keeps up to 60 recent notifications, with per-item delete and scrolling.", st.settings.notifications_panel, SettingsAction::ToggleNoticesTab);
    ctx.toggle_row("Clock times", "Show when each notification came, like 14:32, instead of how long ago, like 22m.", st.settings.notice_clock_time, SettingsAction::ToggleNoticeClockTime);

    ctx.section_gap();
    ctx.section("NOW PLAYING");
    ctx.toggle_row("Lyrics", "The line being sung, under the progress bar via LRCLIB (lrclib.net).", st.settings.show_lyrics, SettingsAction::ToggleLyrics);
    ctx.toggle_row("Show the song title in the closed island", "While music plays, show the song title between the cover and the bars.", st.settings.title_in_pill, SettingsAction::ToggleTitleInPill);
    ctx.segmented_row(
        "Music from",
        "Which apps the music card shows so videos or games never take over.",
        &[
            ("Every app", st.settings.media_source_mode == "all", SettingsAction::SetMediaSourceMode("all".into())),
            ("Only these", st.settings.media_source_mode == "only", SettingsAction::SetMediaSourceMode("only".into())),
            ("All but", st.settings.media_source_mode == "except", SettingsAction::SetMediaSourceMode("except".into())),
        ],
    );

    ctx.section_gap();
    ctx.section("FILES AND CLIPBOARD");
    ctx.toggle_row("Files tab", "Drop files on the island to park them, drag them out, or send them to your phone.", st.settings.shelf_enabled, SettingsAction::ToggleShelf);
    ctx.toggle_row("Captures on the shelf", "Screenshots, snips and recordings go onto the shelf as they are saved.", st.settings.captures_to_shelf, SettingsAction::ToggleCapturesToShelf);
    ctx.toggle_row("Send to phone", "Scan a QR code on the same Wi-Fi to transfer files and text with no account.", st.settings.phone_share, SettingsAction::TogglePhoneShare);
    ctx.toggle_row("Copied text on the phone", "The phone page also shows recent clipboard text with Copy buttons.", st.settings.phone_share_copied_text, SettingsAction::TogglePhoneCopiedText);
    ctx.toggle_row("Clipboard history", "Keeps copied text in the island across restarts; password managers skipped.", st.settings.clipboard_enabled, SettingsAction::ToggleClipboard);
    ctx.segmented_row(
        "Clipboard layout",
        "Cards in a strip that scrolls sideways, or a list in two columns.",
        &[
            ("Cards", !st.settings.clipboard_list_layout, SettingsAction::SetClipboardList(false)),
            ("List", st.settings.clipboard_list_layout, SettingsAction::SetClipboardList(true)),
        ],
    );
    ctx.slider_row(SliderId::ClipboardSize, "Entries to keep", "Pinned entries do not count and stay until removed.", st.settings.clipboard_history_size as f32, 6.0, 100.0, &format!("{}", st.settings.clipboard_history_size));
    ctx.slider_row(SliderId::ClipboardHours, "Hours to keep them", "Copied text is kept this long across restarts.", st.settings.clipboard_keep_hours as f32, 1.0, 48.0, &format!("{} h", st.settings.clipboard_keep_hours));
    ctx.button_row("Reusable snippets", "Save what is currently on your clipboard as a permanent snippet.", "+ Add from clipboard", false, SettingsAction::AddSnippet);
    for (i, snip) in st.settings.snippets.iter().take(6).enumerate() {
        let rr = Rect::new(ctx.x, *ctx.y, ctx.w, 32.0);
        fill_rrect(ctx.surf, rr, 8.0, ctx.c.ctrl_bg);
        draw_text_left(ctx.surf, ctx.gpu, snip, Rect::new(rr.x + 12.0, rr.y, rr.w - 92.0, rr.h), "GeistMono", 11.2, 500, ctx.c.t_pri);
        ctx.pill_button(Rect::new(rr.x + rr.w - 76.0, rr.y + 3.0, 70.0, 26.0), "Remove", false, SettingsAction::RemoveSnippet(i));
        *ctx.y += 38.0;
    }

    ctx.section_gap();
    ctx.section("LIVE ACTIVITIES & TABS");
    ctx.toggle_row("Sensor indicator", "A dot on the island while the microphone, camera or screen capture is live.", st.settings.show_privacy_indicator, SettingsAction::TogglePrivacyIndicator);
    ctx.toggle_row("Downloads", "Show files arriving in your Downloads folder and a readout when one finishes.", st.settings.show_download_activity, SettingsAction::ToggleDownloads);
    ctx.toggle_row("Controls tab", "Brightness and volume sliders, switches for Wi-Fi, Bluetooth, night light, focus assist and mute.", st.settings.controls_panel, SettingsAction::ToggleControlsTab);
    ctx.toggle_row("Web tab", "YouTube Music, YouTube and Spotify one click away.", st.settings.web_panel, SettingsAction::ToggleWebTab);
    ctx.toggle_row("Deck tab", "Turn your phone into a trackpad, remote and app launcher for this PC.", st.settings.deck_panel, SettingsAction::ToggleDeckTab);
    ctx.toggle_row("Launcher tab", "Screenshot, snip, screen recording chips and six quick app slots.", st.settings.launcher_panel, SettingsAction::ToggleLauncherTab);
    for slot in 0..6 {
        ctx.text_row(
            TextFieldId::LaunchSlot(slot),
            &format!("Launcher slot {}", slot + 1),
            "App command, executable path or URI (e.g. wt, code, explorer, ms-settings:).",
            &st.settings.launch_apps[slot],
            "e.g. wt, notepad, calc",
        );
    }
    ctx.toggle_row("Record your microphone", "Screen recordings include your voice from the default microphone.", st.settings.record_microphone, SettingsAction::ToggleRecordMic);
    ctx.toggle_row("Record the PC's sound", "Screen recordings include what your PC plays.", st.settings.record_pc_sound, SettingsAction::ToggleRecordPcSound);
}

fn render_page_widgets(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("ON THE ISLAND");
    ctx.hint(&format!(
        "{} of 4 on the island. Click a widget to add or remove it; click the pin icon to place it on your desktop.",
        st.settings.chosen_widgets.len()
    ));
    let cols = 3;
    let gap = 8.0;
    let cw = (ctx.w - gap * (cols - 1) as f32) / cols as f32;
    for (i, &wk) in WidgetKind::ALL.iter().enumerate() {
        let r = Rect::new(ctx.x + (i % cols) as f32 * (cw + gap), *ctx.y + (i / cols) as f32 * 40.0, cw, 34.0);
        let on_island = st.settings.chosen_widgets.contains(&wk);
        let on_desk = st.settings.desktop_widgets.iter().any(|d| d.tile == wk);
        fill_rrect(ctx.surf, r, 8.0, if on_island { Rgba::hex(0x23232c) } else { ctx.c.ctrl_bg });
        stroke_rrect(ctx.surf, r, 8.0, if on_island { ctx.c.accent } else { ctx.c.ctrl_border }, 1.0);
        draw_text_left(ctx.surf, ctx.gpu, wk.label(), Rect::new(r.x + 10.0, r.y, r.w - 40.0, r.h), ctx.font, 11.8, if on_island { 600 } else { 450 }, if on_island { ctx.c.white } else { ctx.c.t_sec });
        let pin_r = Rect::new(r.x + r.w - 28.0, r.y + 5.0, 24.0, 24.0);
        if on_desk {
            fill_rrect(ctx.surf, pin_r, 6.0, ctx.c.accent.with_alpha(0.25));
        }
        draw_icon(ctx.gpu, ctx.surf, Icon::Pin, Rect::new(pin_r.x + 5.0, pin_r.y + 5.0, 14.0, 14.0), if on_desk { ctx.c.accent } else { ctx.c.t_mut }, 1.5);
        ctx.hits.push((pin_r, SettingsAction::ToggleDesktopWidget(wk)));
        ctx.hits.push((Rect::new(r.x, r.y, r.w - 30.0, r.h), SettingsAction::ToggleWidget(wk)));
    }
    *ctx.y += (WidgetKind::ALL.len().div_ceil(cols)) as f32 * 40.0 + 16.0;

    ctx.section("DESKTOP WIDGETS & DAY CLOCK");
    ctx.toggle_row("Lock desktop widgets", "Widgets on the desktop stay where they are; dragging does nothing.", st.settings.lock_desktop_widgets, SettingsAction::ToggleLockDesktopWidgets);
    ctx.button_row("Day clock on the desktop", "Big spaced day, date and time on your wallpaper.", "Take all off desktop", false, SettingsAction::ClearDesktopWidgets);
    ctx.slider_row(SliderId::DayClockSize, "Day clock size", "Scale the desktop Day clock lettering.", st.settings.day_clock_size, 60.0, 160.0, &format!("{:.0}%", st.settings.day_clock_size));
    let dc_styles = [
        ("Classic", DayClockStyle::Classic),
        ("Big date", DayClockStyle::BigDate),
        ("Stacked", DayClockStyle::StackedWords),
        ("Outline", DayClockStyle::Outline),
        ("Mono time", DayClockStyle::MonoTime),
    ];
    let sw = (ctx.w - 24.0) / 5.0;
    for (i, (lbl, ds)) in dc_styles.iter().enumerate() {
        ctx.pill_button(Rect::new(ctx.x + i as f32 * (sw + 6.0), *ctx.y, sw, 30.0), lbl, st.settings.day_clock_style == *ds, SettingsAction::SetDayClockStyle(*ds));
    }
    *ctx.y += 38.0;
    let dc_cols = [("White", "white"), ("Accent", "accent"), ("Gold", "gold"), ("Pink", "pink"), ("Mint", "mint"), ("Sky", "sky")];
    let cw2 = (ctx.w - 30.0) / 6.0;
    for (i, (lbl, key)) in dc_cols.iter().enumerate() {
        ctx.pill_button(Rect::new(ctx.x + i as f32 * (cw2 + 6.0), *ctx.y, cw2, 28.0), lbl, st.settings.day_clock_color.eq_ignore_ascii_case(key), SettingsAction::SetDayClockColor((*key).into()));
    }
    *ctx.y += 40.0;

    ctx.section("WIDGET CONFIGURATION");
    ctx.text_row(TextFieldId::WeatherLocation, "Weather city", "Leave empty to auto-locate, or type a city name.", &st.settings.weather_location, "e.g. Tokyo, London");
    ctx.toggle_row("Fahrenheit", "Show weather temperature in °F instead of °C.", st.settings.weather_fahrenheit, SettingsAction::ToggleWeatherFahrenheit);
    ctx.segmented_row(
        "Weather look",
        "Minimal draws line icons and plain type; Colourful tints the tile with the sky.",
        &[
            ("Minimal", !st.settings.weather_colourful, SettingsAction::SetWeatherColourful(false)),
            ("Colourful", st.settings.weather_colourful, SettingsAction::SetWeatherColourful(true)),
        ],
    );
    ctx.segmented_row(
        "Time format",
        "System follows Windows; every clock, reminder and game strip follows this.",
        &[
            ("System", st.settings.time_format_mode == "system", SettingsAction::SetTimeFormat("system".into())),
            ("12-hour", st.settings.time_format_mode == "12h", SettingsAction::SetTimeFormat("12h".into())),
            ("24-hour", st.settings.time_format_mode == "24h", SettingsAction::SetTimeFormat("24h".into())),
        ],
    );
    ctx.text_row(TextFieldId::WorldClock(0), "World clock city", "Second timezone shown in the World Clock widget.", &st.settings.world_clock_cities[0], "Tokyo, London, New York");
    ctx.text_row(TextFieldId::CountdownTitle, "Countdown title", "Event name for the Countdown widget.", &st.settings.countdown_title, "Launch");
    ctx.text_row(TextFieldId::CountdownDate, "Countdown date", "Target date in YYYY-MM-DD format.", &st.settings.countdown_date, "2026-12-31");
    ctx.text_row(TextFieldId::PhotosFolder, "Photos folder", "Leave empty for Windows Pictures, or enter a folder path.", &st.settings.photos_folder, r"C:\Users\...\Pictures");
    ctx.slider_row(SliderId::FocusMinutes, "Focus minutes", "Pomodoro focus length.", st.settings.focus_minutes as f32, 5.0, 90.0, &format!("{} min", st.settings.focus_minutes));
    ctx.slider_row(SliderId::BreakMinutes, "Break minutes", "Pomodoro break length.", st.settings.break_minutes as f32, 1.0, 30.0, &format!("{} min", st.settings.break_minutes));
    ctx.text_row(TextFieldId::CalendarIcs, "Calendar feed", "A private .ics link from Google Calendar, Outlook or iCloud.", &st.settings.calendar_ics_url, "https://...basic.ics");
    ctx.text_row(TextFieldId::Currencies, "Currencies", "Base currency and up to three others, like USD: EUR, INR.", &st.settings.currency_watch, "USD: EUR, JPY");
    ctx.text_row(TextFieldId::SitesWatch, "Sites to watch", "Up to three domains checked once a minute.", &st.settings.sites_watch, "github.com, cloudflare.com");
    ctx.text_row(TextFieldId::PingHost, "Ping host", "Address or server name to ping live.", &st.settings.ping_host, "1.1.1.1");
    ctx.segmented_row(
        "Network speed",
        "In megabytes/s (MB/s) or megabits/s (Mbps) across widgets and game strip.",
        &[
            ("MB/s", !st.settings.network_in_bits, SettingsAction::SetNetworkBits(false)),
            ("Mbps", st.settings.network_in_bits, SettingsAction::SetNetworkBits(true)),
        ],
    );
}

fn render_page_wallpaper(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("LIVE WALLPAPER");
    ctx.toggle_row(
        "Play a live wallpaper",
        "A video of your own plays behind the desktop icons. Pauses automatically under maximized windows and in games.",
        st.settings.live_wallpaper,
        SettingsAction::ToggleLiveWallpaper,
    );
    let vid_desc = if st.settings.live_wallpaper_file.is_empty() {
        "MP4, MOV, MKV, WebM, WMV or AVI from your own files. No video chosen yet."
    } else {
        st.settings.live_wallpaper_file.as_str()
    };
    ctx.button_row("Video", vid_desc, "Choose a video…", false, SettingsAction::BrowseWallpaperVideo);

    ctx.section_gap();
    ctx.section("COLOURS");
    ctx.slider_row(SliderId::WallpaperHue, "Hue", "Turns every colour of the video around the colour wheel.", st.settings.live_wallpaper_hue, -180.0, 180.0, &format!("{:.0}°", st.settings.live_wallpaper_hue));
    ctx.slider_row(SliderId::WallpaperSat, "Saturation", "Less colour to the left, more to the right. 100 is as made.", st.settings.live_wallpaper_saturation, 0.0, 200.0, &format!("{:.0}%", st.settings.live_wallpaper_saturation));
    ctx.slider_row(SliderId::WallpaperBright, "Brightness", "Darker below 0, lighter above it.", st.settings.live_wallpaper_brightness, -50.0, 50.0, &format!("{:.0}", st.settings.live_wallpaper_brightness));
    ctx.slider_row(SliderId::WallpaperContrast, "Contrast", "100 is the video as it was made.", st.settings.live_wallpaper_contrast, 50.0, 200.0, &format!("{:.0}%", st.settings.live_wallpaper_contrast));
    ctx.button_row("Reset colours", "All four back to the video's own colours.", "As made", false, SettingsAction::ResetWallpaperColors);
}

fn render_page_calls(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("CALLS");
    ctx.toggle_row("Call timer", "While the microphone is open, the island shows how long you have been talking and a mute switch.", st.settings.show_call_activity, SettingsAction::ToggleCallTimer);
    ctx.toggle_row("Microphone HUD", "Show a readout whenever the microphone is muted or unmuted, including by other apps.", st.settings.show_mic_hud, SettingsAction::ToggleMicHud);
    ctx.toggle_row("Call tab", "A tab for calls: call timer, meeting clock, mute, speaker/microphone and camera mirror preview.", st.settings.call_tab, SettingsAction::ToggleCallTab);
    ctx.toggle_row("Meeting clock", "In a call that overlaps a calendar event, the pill shows how long the meeting has left.", st.settings.meeting_countdown, SettingsAction::ToggleMeetingClock);
}

fn render_page_streaming(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("OBS STUDIO");
    ctx.toggle_row("Connect to OBS", "REC or LIVE with the elapsed time and scene in the pill, plus hotkeys to toggle them.", st.settings.obs_enabled, SettingsAction::ToggleObs);
    ctx.toggle_row("Use OBS's own settings", "On: port and password are read directly from OBS on this PC. Off: type them below.", st.settings.obs_auto, SettingsAction::ToggleObsAuto);
    ctx.text_row(TextFieldId::ObsPort, "Port", "Only used with the switch above off.", &st.settings.obs_port.to_string(), "4455");
    ctx.text_row(TextFieldId::ObsPassword, "Password", "Leave empty if authentication is off in OBS.", &st.settings.obs_password, "OBS WebSocket password");

    ctx.section_gap();
    ctx.section("STREAM CHAT");
    ctx.toggle_row("Chat overlay", "Shows your stream's chat in its own floating drawer.", st.settings.chat_overlay, SettingsAction::ToggleChatOverlay);
    ctx.text_row(TextFieldId::ChatTwitch, "Twitch channel", "The channel name or twitch.tv link. Read only, no sign-in.", &st.settings.chat_twitch, "channel_name");
    ctx.text_row(TextFieldId::ChatYouTube, "YouTube channel", "Your @handle, channel link or live video link. Shows while live.", &st.settings.chat_youtube, "@handle or video link");
    ctx.toggle_row("Show new messages on the island", "Each new message shows for a few seconds while the chat drawer is closed.", st.settings.chat_popups, SettingsAction::ToggleChatPopups);
    ctx.slider_row(SliderId::ChatOpacity, "Background opacity", "0 is fully transparent: only outlined messages show over a game.", st.settings.chat_opacity as f32, 0.0, 100.0, &format!("{}%", st.settings.chat_opacity));
    ctx.slider_row(SliderId::ChatTextSize, "Text size", "Font size inside the floating chat drawer.", st.settings.chat_text_size, 11.0, 22.0, &format!("{:.0} px", st.settings.chat_text_size));
}

fn render_page_gaming(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("WHILE A GAME IS RUNNING");
    ctx.toggle_row("Gamer overlay", "In fullscreen games show a slim FPS, CPU, GPU, RAM and network strip instead of hiding. Set games to borderless or windowed fullscreen.", st.settings.gamer_overlay, SettingsAction::ToggleGamerOverlay);
    ctx.toggle_row("Hide in fullscreen apps and games", "The island disappears while a game, video or presentation is fullscreen.", st.settings.hide_in_fullscreen, SettingsAction::ToggleHideFullscreen);
    ctx.toggle_row("Show it everywhere", "Keep the strip up all the time, on the desktop and in every window.", st.settings.game_strip_everywhere, SettingsAction::ToggleGameStripEverywhere);
    ctx.toggle_row("Every fullscreen app", "Show the strip over any app in fullscreen, browsers and videos too.", st.settings.game_strip_fullscreen, SettingsAction::ToggleGameStripFullscreen);

    ctx.section_gap();
    ctx.section("WHAT THE OVERLAY SHOWS");
    ctx.toggle_row("FPS", "Frames per second of the game in front.", st.settings.overlay_fps, SettingsAction::ToggleOverlayFps);
    ctx.toggle_row("CPU", "Processor load percentage.", st.settings.overlay_cpu, SettingsAction::ToggleOverlayCpu);
    ctx.toggle_row("GPU", "Graphics load percentage.", st.settings.overlay_gpu, SettingsAction::ToggleOverlayGpu);
    ctx.toggle_row("RAM", "Memory usage percentage.", st.settings.overlay_ram, SettingsAction::ToggleOverlayRam);
    ctx.toggle_row("Network", "Download rate.", st.settings.overlay_network, SettingsAction::ToggleOverlayNet);
    ctx.toggle_row("Upload", "Upload rate, for streaming and big uploads.", st.settings.overlay_upload, SettingsAction::ToggleOverlayUp);
    ctx.toggle_row("Clock", "Current time on the strip.", st.settings.overlay_clock, SettingsAction::ToggleOverlayClock);
    ctx.toggle_row("Usage bars", "A small load bar next to CPU, GPU and RAM.", st.settings.overlay_bars, SettingsAction::ToggleOverlayBars);
    ctx.segmented_row(
        "Strip background",
        "Black reads over any game. Glass keeps the island's glass over the game. None shows only the numbers.",
        &[
            ("Black", st.settings.game_strip_background == StripBackground::Black, SettingsAction::SetStripBg(StripBackground::Black)),
            ("Glass", st.settings.game_strip_background == StripBackground::Glass, SettingsAction::SetStripBg(StripBackground::Glass)),
            ("None", st.settings.game_strip_background == StripBackground::None, SettingsAction::SetStripBg(StripBackground::None)),
        ],
    );
}

fn render_page_ai_agents(ctx: &mut PageDrawCtx, st: &AppState, ui: &SettingsUiState) {
    ctx.section("SCREEN VISION & DESKTOP CONTROL (BYOK)");
    let prov_id = st.settings.ai_provider.trim().to_ascii_lowercase();
    let prov_opts: Vec<(String, SettingsAction, bool)> = AI_PROVIDERS
        .iter()
        .map(|&(id, label, _)| (label.to_string(), SettingsAction::SetAiProvider(id.into()), prov_id == id))
        .collect();
    ctx.dropdown_row(
        DropdownId::AiProvider,
        "AI provider",
        "Supports OpenAI, Gemini, Claude, NVIDIA NIM, 9Router, OpenRouter, Ollama and any OpenAI-compatible endpoint.",
        provider_label(&prov_id),
        prov_opts,
    );

    let key_chars: Vec<char> = st.settings.ai_api_key.chars().collect();
    let masked_key = if key_chars.is_empty() {
        String::new()
    } else if key_chars.len() > 8 {
        let head: String = key_chars.iter().take(4).collect();
        let tail: String = key_chars.iter().skip(key_chars.len() - 4).collect();
        format!("{}••••••{}", head, tail)
    } else {
        "••••••••".to_string()
    };
    let key_placeholder = match prov_id.as_str() {
        "nvidia" => "nvapi-...",
        "gemini" => "AIza...",
        "anthropic" => "sk-ant-...",
        "9router" | "ollama" => "Optional (local router)",
        _ => "sk-... or nvapi-...",
    };
    ctx.text_row(
        TextFieldId::AiApiKey,
        "API key",
        "Click to focus, press Ctrl+V to paste your key, then press Enter. Local 9Router/Ollama can leave this blank.",
        &masked_key,
        key_placeholder,
    );

    // Combine live fetched models + provider curated presets (deduplicated, preserving order)
    let mut model_list: Vec<String> = Vec::new();
    for m in &st.ai_assistant.fetched_models {
        if !model_list.iter().any(|x| x == m) {
            model_list.push(m.clone());
        }
    }
    for &m in models_for_provider(&prov_id) {
        if !model_list.iter().any(|x| x == m) {
            model_list.push(m.to_string());
        }
    }
    let cur_model = st.settings.ai_model.trim();
    if !cur_model.is_empty() && !model_list.iter().any(|x| x == cur_model) {
        model_list.insert(0, cur_model.to_string());
    }
    let model_opts: Vec<(String, SettingsAction, bool)> = model_list
        .iter()
        .map(|m| (m.clone(), SettingsAction::SetAiModel(m.clone()), m == cur_model))
        .collect();
    let model_desc = if st.ai_assistant.fetched_models.is_empty() {
        "Pick a model from the dropdown (scroll inside the menu for more), or fetch live models from your endpoint."
    } else {
        "Showing live models from your endpoint plus recommended presets. Scroll inside the dropdown to browse all."
    };
    ctx.dropdown_row(
        DropdownId::AiModel,
        "Model",
        model_desc,
        if cur_model.is_empty() { "Select a model..." } else { cur_model },
        model_opts,
    );

    let fetch_lbl = if st.ai_assistant.models_fetching {
        "Fetching..."
    } else if !st.ai_assistant.fetched_models.is_empty() {
        "Refresh models"
    } else {
        "Fetch live models"
    };
    let fetch_desc = if !st.ai_assistant.fetched_models.is_empty() {
        format!(
            "{} live models loaded from your endpoint. Click to refresh from /v1/models.",
            st.ai_assistant.fetched_models.len()
        )
    } else {
        "Queries your provider's /v1/models endpoint (works great with NVIDIA NIM, 9Router, OpenRouter & Ollama).".to_string()
    };
    ctx.button_row("Endpoint models", &fetch_desc, fetch_lbl, false, SettingsAction::RefreshAiModels);

    ctx.text_row(
        TextFieldId::AiModel,
        "Custom model ID",
        "Or type/paste any exact model slug directly and press Enter.",
        &st.settings.ai_model,
        "meta/llama-3.2-90b-vision-instruct",
    );

    if matches!(prov_id.as_str(), "nvidia" | "9router" | "openrouter" | "ollama" | "custom") || !st.settings.ai_base_url.is_empty() {
        let url_ph = match prov_id.as_str() {
            "nvidia" => "https://integrate.api.nvidia.com/v1",
            "9router" => "http://localhost:20128/v1",
            "openrouter" => "https://openrouter.ai/api/v1",
            "ollama" => "http://localhost:11434/v1",
            _ => "https://integrate.api.nvidia.com/v1",
        };
        ctx.text_row(
            TextFieldId::AiBaseUrl,
            "Base URL (OpenAI-compatible)",
            "Base URL ending in /v1 (e.g. https://integrate.api.nvidia.com/v1 or http://localhost:20128/v1 for 9Router).",
            &st.settings.ai_base_url,
            url_ph,
        );
    }
    ctx.toggle_row(
        "Include live screenshot in Ask mode",
        "Captures your primary screen when asking questions so the AI sees what you see.",
        st.settings.ai_include_screen,
        SettingsAction::ToggleAiIncludeScreen,
    );
    ctx.slider_row(
        SliderId::AiMaxSteps,
        "Max desktop-control steps",
        "Maximum autonomous mouse/keyboard steps per Control PC task. Press Esc anytime to stop immediately.",
        st.settings.ai_max_steps as f32,
        3.0,
        25.0,
        &format!("{} steps", st.settings.ai_max_steps),
    );

    ctx.section_gap();
    ctx.section("CLI AGENTS ON THE ISLAND");
    ctx.toggle_row(
        "Show AI agents",
        "Claude Code, Codex, Antigravity, Hermes and your own agents on the island: the pill shows what an agent is doing, a notice says when it needs you, and the Agents tab lists every session. Click one to bring its terminal forward.",
        st.settings.agents_enabled,
        SettingsAction::ToggleAgents,
    );
    ctx.toggle_row(
        "Tell me when one finishes",
        "A notice when an agent ends its turn, not only when it needs you.",
        st.settings.agents_notify_done,
        SettingsAction::ToggleAgentsNotifyDone,
    );

    ctx.section_gap();
    ctx.section("AGENTS");
    ctx.hint("Connect writes only WinDock's entries into that agent's own file, after keeping a copy beside the file (.windock-backup). Disconnect removes exactly those entries. Nothing leaves 127.0.0.1.");

    for &(prov, status) in &ui.agent_statuses {
        let row = Rect::new(ctx.x, *ctx.y, ctx.w, 50.0);
        fill_rrect(ctx.surf, row, 10.0, ctx.c.ctrl_bg);
        stroke_rrect(ctx.surf, row, 10.0, ctx.c.ctrl_border, 1.0);
        fill_circle(ctx.surf, row.x + 18.0, row.y + 25.0, 5.0, prov.color());
        draw_text_left(ctx.surf, ctx.gpu, prov.display_name(), Rect::new(row.x + 32.0, row.y + 7.0, 220.0, 18.0), ctx.font, 13.5, 600, ctx.c.t_pri);
        let (st_lbl, st_col) = match status {
            AgentHookStatus::Connected => ("Connected", COLOR_GREEN),
            AgentHookStatus::NotConnected => ("Not connected", ctx.c.t_sec),
            AgentHookStatus::NotFound => ("Not found on this PC", ctx.c.t_mut),
        };
        draw_text_left(ctx.surf, ctx.gpu, st_lbl, Rect::new(row.x + 32.0, row.y + 26.0, 240.0, 16.0), ctx.font, 11.5, 450, st_col);

        let btn = Rect::new(row.x + row.w - 110.0, row.y + 10.0, 98.0, 30.0);
        if status == AgentHookStatus::Connected {
            ctx.pill_button(btn, "Disconnect", false, SettingsAction::DisconnectAgent(prov));
        } else {
            ctx.pill_button(btn, "Connect", true, SettingsAction::ConnectAgent(prov));
        }
        *ctx.y += 58.0;
    }

    // Codex trust callout (exact WinDock help text!)
    let codex_box = Rect::new(ctx.x, *ctx.y, ctx.w, 72.0);
    fill_rrect(ctx.surf, codex_box, 10.0, Rgba::hex(0x131318));
    stroke_rrect(ctx.surf, codex_box, 10.0, ctx.c.divider, 1.0);
    draw_text_left(ctx.surf, ctx.gpu, "One more step in Codex", Rect::new(codex_box.x + 12.0, codex_box.y + 8.0, codex_box.w - 24.0, 18.0), ctx.font, 12.0, 600, ctx.c.t_pri);
    draw_text_wrap(
        ctx.surf,
        ctx.gpu,
        "Codex only runs hooks you have trusted. Start a session and choose \"Trust all and continue\" (or type /hooks in Codex and press T).",
        Rect::new(codex_box.x + 12.0, codex_box.y + 28.0, codex_box.w - 24.0, 38.0),
        ctx.font,
        11.2,
        400,
        ctx.c.t_sec,
    );
    *ctx.y += 88.0;

    ctx.section("YOUR OWN AGENTS");
    ctx.hint("A harness or a script of your own: add it by name, paste its line into it, and it shows on the island like Claude Code does.");
    let inp_r = Rect::new(ctx.x, *ctx.y, ctx.w - 92.0, 34.0);
    let focused = ctx.active_field.as_ref() == Some(&TextFieldId::NewCustomAgent);
    fill_rrect(ctx.surf, inp_r, 8.0, Rgba::hex(0x131317));
    stroke_rrect(ctx.surf, inp_r, 8.0, if focused { ctx.c.accent } else { ctx.c.ctrl_border }, 1.0);
    let inp_txt = if focused {
        format!("{}|", ctx.field_buf)
    } else {
        "Add an agent name (e.g. Aider, Devin)…".to_string()
    };
    draw_text_left(ctx.surf, ctx.gpu, &inp_txt, Rect::new(inp_r.x + 10.0, inp_r.y, inp_r.w - 20.0, inp_r.h), ctx.font, 12.0, 450, if focused { ctx.c.t_pri } else { ctx.c.t_mut });
    ctx.hits.push((inp_r, SettingsAction::FocusTextField(TextFieldId::NewCustomAgent, String::new())));
    ctx.pill_button(Rect::new(ctx.x + ctx.w - 82.0, *ctx.y, 82.0, 34.0), "Add", true, SettingsAction::AddCustomAgent);
    *ctx.y += 46.0;

    if st.settings.custom_agents.is_empty() {
        ctx.hint("None yet.");
    } else {
        for name in &st.settings.custom_agents {
            let expanded = ui.expanded_custom_setup.as_deref() == Some(name.as_str());
            let box_h = if expanded { 104.0 } else { 44.0 };
            let r = Rect::new(ctx.x, *ctx.y, ctx.w, box_h);
            fill_rrect(ctx.surf, r, 9.0, ctx.c.ctrl_bg);
            stroke_rrect(ctx.surf, r, 9.0, ctx.c.ctrl_border, 1.0);
            draw_text_left(ctx.surf, ctx.gpu, name, Rect::new(r.x + 12.0, r.y + 12.0, 220.0, 20.0), ctx.font, 13.0, 600, ctx.c.t_pri);
            ctx.pill_button(Rect::new(r.x + r.w - 230.0, r.y + 8.0, 74.0, 28.0), if expanded { "Hide" } else { "Setup" }, false, SettingsAction::ToggleCustomSetup(name.clone()));
            ctx.pill_button(Rect::new(r.x + r.w - 150.0, r.y + 8.0, 66.0, 28.0), "Test", true, SettingsAction::TestCustomAgent(name.clone()));
            ctx.pill_button(Rect::new(r.x + r.w - 78.0, r.y + 8.0, 68.0, 28.0), "Remove", false, SettingsAction::RemoveCustomAgent(name.clone()));
            if expanded {
                let snip = custom_agent_snippet(name, st.settings.notify_port);
                let sr = Rect::new(r.x + 12.0, r.y + 44.0, r.w - 92.0, 48.0);
                fill_rrect(ctx.surf, sr, 6.0, Rgba::hex(0x0c0c0f));
                draw_text_wrap(ctx.surf, ctx.gpu, &snip, Rect::new(sr.x + 8.0, sr.y + 6.0, sr.w - 16.0, 36.0), "GeistMono", 10.0, 450, ctx.c.t_sec);
                ctx.pill_button(Rect::new(r.x + r.w - 72.0, r.y + 52.0, 62.0, 30.0), "Copy", false, SettingsAction::CopyCustomSnippet(name.clone()));
            }
            *ctx.y += box_h + 10.0;
        }
    }
}

fn render_page_tools(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("VOICE DICTATION");
    ctx.toggle_row(
        "Floating voice dictation icon",
        "Shows a clean draggable Liquid Glass mic icon on screen that dictates straight into any active text input (Ctrl+Alt+V). You can also dictate directly to the AI Agent inside the island.",
        st.settings.voice_dictation_pill,
        SettingsAction::ToggleVoiceDictationPill,
    );

    ctx.section_gap();
    ctx.section("VIDEO AND PHOTO");
    ctx.text_row(TextFieldId::ExportFolders, "Export folders", "Where your editor writes its renders, separated by semicolons. Growing files show in the pill.", &st.settings.export_folders, r"C:\Renders;D:\Exports");
    ctx.toggle_row("Night light warning", "When Photoshop, Lightroom, Premiere, Resolve, Affinity, GIMP, Krita or Blender is in front with Night light on, the island warns you.", st.settings.color_work_warning, SettingsAction::ToggleNightLightWarning);
    ctx.toggle_row("Media info on drop", "Drop a photo or video on the shelf and the island shows its resolution, length and size.", st.settings.media_info_on_drop, SettingsAction::ToggleMediaInfoOnDrop);

    ctx.section_gap();
    ctx.section("SCRIPTS AND BUILDS");
    ctx.toggle_row(
        "Notify endpoint",
        &format!("Local HTTP endpoint on http://127.0.0.1:{} for scripts and CI builds. Browsers are refused. CLI: --tile, --notice, --shelf.", st.settings.notify_port),
        st.settings.notify_endpoint,
        SettingsAction::ToggleNotifyEndpoint,
    );

    ctx.section_gap();
    ctx.section("REMINDERS");
    ctx.segmented_row(
        "Reminder sound",
        "When a reminder goes off, the island shows it with Snooze and Done.",
        &[
            ("Until I answer", st.settings.reminder_sound == "repeat", SettingsAction::SetReminderSound("repeat".into())),
            ("Once", st.settings.reminder_sound == "once", SettingsAction::SetReminderSound("once".into())),
            ("Off", st.settings.reminder_sound == "off", SettingsAction::SetReminderSound("off".into())),
        ],
    );
    ctx.button_row("Quick reminder", "Add a reminder 15 minutes from now directly to the island.", "+15 min reminder", false, SettingsAction::AddQuickReminder);

    ctx.section_gap();
    ctx.section("PRICES");
    ctx.text_row(TextFieldId::TickerSymbols, "Ticker", "Stocks, currency pairs and coins, e.g. BTC, ETH, AAPL, BTC>100000.", &st.settings.ticker_symbols, "BTC, ETH, AAPL");
    let presets = ["BTC", "ETH", "SOL", "AAPL", "NVDA", "EURUSD"];
    let pw = (ctx.w - 30.0) / 6.0;
    for (i, sym) in presets.iter().enumerate() {
        ctx.pill_button(Rect::new(ctx.x + i as f32 * (pw + 6.0), *ctx.y, pw, 28.0), &format!("+ {}", sym), false, SettingsAction::AddTickerPreset((*sym).into()));
    }
    *ctx.y += 40.0;
}

fn render_page_keys(ctx: &mut PageDrawCtx, st: &AppState, ui: &SettingsUiState) {
    ctx.section("HOTKEYS");
    ctx.hint("Click a box and press the combination, then Enter; Backspace clears it. Launcher slots work in fullscreen games too.");

    for &(action, desc, _) in HOTKEY_ACTIONS {
        let recording = ui.recording_hotkey.as_deref() == Some(action);
        let cur = st.settings.hotkey_for(action);
        let top = *ctx.y;
        draw_text_left(ctx.surf, ctx.gpu, desc, Rect::new(ctx.x, top + 6.0, ctx.w - 210.0, 22.0), ctx.font, 13.0, 500, ctx.c.t_pri);

        let key_r = Rect::new(ctx.x + ctx.w - 196.0, top, 158.0, 32.0);
        fill_rrect(ctx.surf, key_r, 8.0, if recording { ctx.c.accent.with_alpha(0.22) } else { ctx.c.ctrl_bg });
        stroke_rrect(ctx.surf, key_r, 8.0, if recording { ctx.c.accent } else { ctx.c.ctrl_border }, 1.0);
        let lbl = if recording {
            "Press keys…"
        } else if cur.is_empty() {
            "Not set"
        } else {
            cur
        };
        draw_text_center(
            ctx.surf,
            ctx.gpu,
            lbl,
            key_r,
            "GeistMono",
            11.2,
            if recording || !cur.is_empty() { 600 } else { 450 },
            if recording { ctx.c.accent } else if cur.is_empty() { ctx.c.t_mut } else { ctx.c.t_pri },
        );
        ctx.hits.push((key_r, SettingsAction::StartRecordHotkey(action.to_string())));

        let clr = Rect::new(ctx.x + ctx.w - 32.0, top + 2.0, 28.0, 28.0);
        if !cur.is_empty() {
            draw_icon(ctx.gpu, ctx.surf, Icon::Close, Rect::new(clr.x + 7.0, clr.y + 7.0, 14.0, 14.0), ctx.c.t_mut, 1.5);
            ctx.hits.push((clr, SettingsAction::ClearHotkey(action.to_string())));
        }

        *ctx.y += 42.0;
        draw_line(ctx.surf, ctx.x, *ctx.y, ctx.x + ctx.w, *ctx.y, ctx.c.row_line, 1.0);
        *ctx.y += 10.0;
    }
}

fn render_page_about(ctx: &mut PageDrawCtx, st: &AppState) {
    ctx.section("WINDOCK");
    let hero = Rect::new(ctx.x, *ctx.y, ctx.w, 84.0);
    fill_rrect(ctx.surf, hero, 12.0, ctx.c.ctrl_bg);
    stroke_rrect(ctx.surf, hero, 12.0, ctx.c.ctrl_border, 1.0);
    let badge = Rect::new(hero.x + 18.0, hero.y + 18.0, 48.0, 48.0);
    fill_rrect(ctx.surf, badge, 12.0, Rgba::hex(0x0c0c0e));
    stroke_rrect(ctx.surf, badge, 12.0, ctx.c.accent.with_alpha(0.6), 1.0);
    draw_icon(ctx.gpu, ctx.surf, Icon::NotchLogo, Rect::new(badge.x + 11.0, badge.y + 11.0, 26.0, 26.0), ctx.c.white, 2.0);
    draw_text_left(ctx.surf, ctx.gpu, concat!("WinDock v", env!("CARGO_PKG_VERSION"), " (Native Rust)"), Rect::new(hero.x + 80.0, hero.y + 18.0, hero.w - 100.0, 22.0), ctx.font, 15.0, 700, ctx.c.white);
    draw_text_left(ctx.surf, ctx.gpu, "Direct3D 11 · Direct2D · DirectWrite · DirectComposition · Zero WebView/Electron", Rect::new(hero.x + 80.0, hero.y + 44.0, hero.w - 100.0, 20.0), ctx.font, 12.0, 450, ctx.c.t_sec);
    *ctx.y += 104.0;

    ctx.section("UPDATES");
    let up = &st.updater;
    let is_avail = up.status == UpdateStatus::Available;
    let is_busy = matches!(up.status, UpdateStatus::Checking | UpdateStatus::Downloading | UpdateStatus::Installing);
    let has_notes = is_avail && !up.release_notes.is_empty();
    let card_h = if matches!(up.status, UpdateStatus::Downloading | UpdateStatus::Installing) || has_notes { 84.0 } else { 66.0 };
    let up_r = Rect::new(ctx.x, *ctx.y, ctx.w, card_h);
    let up_bg = if is_avail { Rgba::hex(0x131d17) } else { ctx.c.ctrl_bg };
    let up_border = if is_avail { COLOR_GREEN.with_alpha(0.55) } else { ctx.c.ctrl_border };
    fill_rrect(ctx.surf, up_r, 12.0, up_bg);
    stroke_rrect(ctx.surf, up_r, 12.0, up_border, 1.0);

    let title_str = match up.status {
        UpdateStatus::Available => format!(
            "WinDock v{} available",
            up.latest_version.as_deref().unwrap_or("new")
        ),
        UpdateStatus::Checking => "Checking for updates...".into(),
        UpdateStatus::Downloading => format!("Downloading update... {}%", up.download_pct),
        UpdateStatus::Installing => "Installing update and restarting...".into(),
        UpdateStatus::UpToDate => format!("WinDock v{} is up to date", up.current_version),
        UpdateStatus::Error => "Update check paused".into(),
        UpdateStatus::Idle => format!("WinDock v{}", up.current_version),
    };
    let sub_str = if has_notes {
        up.release_notes.clone()
    } else if !up.message.is_empty() {
        up.message.clone()
    } else {
        format!("GitHub Releases · {}", crate::integrations::updater::GITHUB_REPO)
    };
    let title_col = if is_avail { COLOR_GREEN } else { ctx.c.t_pri };
    draw_text_left(ctx.surf, ctx.gpu, &title_str, Rect::new(up_r.x + 16.0, up_r.y + 12.0, up_r.w - 196.0, 20.0), ctx.font, 13.5, 650, title_col);
    draw_text_left(ctx.surf, ctx.gpu, &sub_str, Rect::new(up_r.x + 16.0, up_r.y + 35.0, up_r.w - 196.0, 18.0), ctx.font, 11.4, 450, ctx.c.t_sec);

    if matches!(up.status, UpdateStatus::Downloading | UpdateStatus::Installing) {
        let bar_r = Rect::new(up_r.x + 16.0, up_r.y + 62.0, up_r.w - 32.0, 6.0);
        fill_rrect(ctx.surf, bar_r, 3.0, Rgba::hex(0x262630));
        let frac = (up.download_pct as f32 / 100.0).clamp(0.05, 1.0);
        fill_rrect(ctx.surf, Rect::new(bar_r.x, bar_r.y, bar_r.w * frac, bar_r.h), 3.0, COLOR_GREEN);
    } else {
        let (btn_lbl, primary, act) = if is_avail {
            (
                format!("Update to v{}", up.latest_version.as_deref().unwrap_or("new")),
                true,
                SettingsAction::InstallUpdate,
            )
        } else if is_busy {
            ("Checking...".into(), false, SettingsAction::CheckForUpdates)
        } else {
            ("Check for updates".into(), false, SettingsAction::CheckForUpdates)
        };
        let btn_w = (btn_lbl.len() as f32 * 7.2 + 28.0).clamp(124.0, 168.0);
        let br = Rect::new(up_r.x + up_r.w - btn_w - 14.0, up_r.y + (up_r.h - 32.0) * 0.5, btn_w, 32.0);
        ctx.pill_button(br, &btn_lbl, primary, act);
    }
    *ctx.y += card_h + 20.0;

    ctx.section("FOOTPRINT");
    let fp = Rect::new(ctx.x, *ctx.y, ctx.w, 64.0);
    fill_rrect(ctx.surf, fp, 12.0, Rgba::hex(0x111814));
    stroke_rrect(ctx.surf, fp, 12.0, COLOR_GREEN.with_alpha(0.35), 1.0);
    let readout = format!(
        "Using {:.1} MB · {:.2}% CPU right now",
        st.telemetry.process_mem_mb, st.telemetry.process_cpu_pct
    );
    draw_text_left(ctx.surf, ctx.gpu, &readout, Rect::new(fp.x + 16.0, fp.y + 12.0, fp.w - 32.0, 22.0), "GeistMono", 14.0, 650, COLOR_GREEN);
    draw_text_left(ctx.surf, ctx.gpu, "Measured with this window open; closed, WinDock uses less.", Rect::new(fp.x + 16.0, fp.y + 36.0, fp.w - 32.0, 18.0), ctx.font, 11.5, 450, ctx.c.t_sec);
    *ctx.y += 84.0;

    ctx.section("TOUR & QUICK TESTS");
    ctx.button_row("Take the tour", "Walk through the island, shelf, clipboard, gaming strip and settings.", "Take the tour", true, SettingsAction::StartTour);
    ctx.button_row("Settings folder", "Open where WinDock stores settings.json.", "Open folder", false, SettingsAction::OpenSettingsFolder);

    draw_text_left(ctx.surf, ctx.gpu, "Preview HUD animations on the island", Rect::new(ctx.x, *ctx.y, ctx.w, 20.0), ctx.font, 13.0, 600, ctx.c.t_pri);
    *ctx.y += 28.0;
    let huds = [
        ("Volume", HudKind::Volume),
        ("Brightness", HudKind::Brightness),
        ("Charging", HudKind::Charging),
        ("Bluetooth", HudKind::DeviceConnected),
        ("Mic muted", HudKind::MicMuted),
        ("Copied", HudKind::Copied),
        ("Timer done", HudKind::TimerDone),
        ("Reminder", HudKind::Reminder),
        ("Caps Lock", HudKind::LockKey),
    ];
    let hw = (ctx.w - 16.0) / 3.0;
    for (i, (lbl, hk)) in huds.iter().enumerate() {
        ctx.pill_button(Rect::new(ctx.x + (i % 3) as f32 * (hw + 8.0), *ctx.y + (i / 3) as f32 * 36.0, hw, 30.0), lbl, false, SettingsAction::TestHud(*hk));
    }
    *ctx.y += 120.0;
    ctx.hint("Not affiliated with Apple Inc. Dynamic Island is a trademark of Apple Inc.");
}
