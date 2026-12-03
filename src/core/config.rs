use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceLook {
    Black,
    PureBlack,
    Graphite,
    Glass,
    Acrylic,
    White,
    PureWhite,
    Rose,
    Lavender,
    Peach,
    Sakura,
    CandyGlass,
}

impl SurfaceLook {
    pub const ALL: &'static [SurfaceLook] = &[
        SurfaceLook::Black,
        SurfaceLook::PureBlack,
        SurfaceLook::Graphite,
        SurfaceLook::Glass,
        SurfaceLook::Acrylic,
        SurfaceLook::White,
        SurfaceLook::PureWhite,
        SurfaceLook::Rose,
        SurfaceLook::Lavender,
        SurfaceLook::Peach,
        SurfaceLook::Sakura,
        SurfaceLook::CandyGlass,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Black => "Black",
            Self::PureBlack => "Pure black",
            Self::Graphite => "Graphite",
            Self::Glass => "Glass",
            Self::Acrylic => "Acrylic",
            Self::White => "White",
            Self::PureWhite => "Pure white",
            Self::Rose => "Rosé",
            Self::Lavender => "Lavender",
            Self::Peach => "Peach",
            Self::Sakura => "Sakura",
            Self::CandyGlass => "Candy glass",
        }
    }

    pub fn is_glass_shader(self) -> bool {
        matches!(self, Self::Glass | Self::CandyGlass)
    }

    #[allow(dead_code)]
    pub fn is_light(self) -> bool {
        matches!(self, Self::White | Self::PureWhite)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccentKind {
    Windows,
    Blue,
    Purple,
    Pink,
    Orange,
    Green,
    Teal,
    Blush,
    Lilac,
    SakuraPink,
}

impl AccentKind {
    pub const ALL: &'static [AccentKind] = &[
        AccentKind::Windows,
        AccentKind::Blue,
        AccentKind::Purple,
        AccentKind::Pink,
        AccentKind::Orange,
        AccentKind::Green,
        AccentKind::Teal,
        AccentKind::Blush,
        AccentKind::Lilac,
        AccentKind::SakuraPink,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Windows => "Windows accent",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Orange => "Orange",
            Self::Green => "Green",
            Self::Teal => "Teal",
            Self::Blush => "Blush",
            Self::Lilac => "Lilac",
            Self::SakuraPink => "Sakura pink",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IslandShape {
    Notch,
    Island,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IslandPosition {
    Center,
    Left,
    Right,
    LeftEdge,
    RightEdge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionMode {
    Fluid,
    Balanced,
    Saver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimationSpeed {
    Relaxed,
    Normal,
    Quick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PillVisualizer {
    Bars,
    Pixels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProgressBarStyle {
    Wave,
    Pixels,
    Comet,
    SongShape,
    Simple,
    Hearts,
}

impl ProgressBarStyle {
    pub const ALL: &'static [ProgressBarStyle] = &[
        Self::Wave,
        Self::Pixels,
        Self::Comet,
        Self::SongShape,
        Self::Simple,
        Self::Hearts,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Wave => "Wave",
            Self::Pixels => "Pixels",
            Self::Comet => "Comet",
            Self::SongShape => "Song shape",
            Self::Simple => "Simple",
            Self::Hearts => "Hearts",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IdleFaceKind {
    Empty,
    Time,
    Date,
    Weather,
    TimeWeather,
    Battery,
    Computer,
    NextEvent,
    Pet,
}

impl IdleFaceKind {
    pub const ALL: &'static [IdleFaceKind] = &[
        Self::Empty,
        Self::Time,
        Self::Date,
        Self::Weather,
        Self::TimeWeather,
        Self::Battery,
        Self::Computer,
        Self::NextEvent,
        Self::Pet,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Empty => "Nothing, just the island",
            Self::Time => "Time",
            Self::Date => "Date",
            Self::Weather => "Weather",
            Self::TimeWeather => "Time and weather",
            Self::Battery => "Battery",
            Self::Computer => "CPU and temperature",
            Self::NextEvent => "Next event",
            Self::Pet => "A pet",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PetKind {
    Cat,
    Dog,
    Bunny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardPanel {
    Media,
    Shelf,
    Clipboard,
    Widgets,
    Call,
    Tiles,
    Phone,
    Controls,
    Launcher,
    Notifications,
    Web,
    Chat,
    Agents,
    Deck,
}

impl CardPanel {
    #[allow(dead_code)]
    pub const ALL: &'static [CardPanel] = &[
        Self::Media,
        Self::Shelf,
        Self::Clipboard,
        Self::Widgets,
        Self::Controls,
        Self::Launcher,
        Self::Call,
        Self::Notifications,
        Self::Agents,
        Self::Tiles,
        Self::Phone,
        Self::Web,
        Self::Chat,
        Self::Deck,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Media => "Music",
            Self::Shelf => "Files",
            Self::Clipboard => "Clipboard",
            Self::Widgets => "Widgets",
            Self::Call => "Calls",
            Self::Tiles => "Tiles",
            Self::Phone => "Phone",
            Self::Controls => "Controls",
            Self::Launcher => "Apps",
            Self::Notifications => "Notices",
            Self::Web => "Web",
            Self::Chat => "Chat",
            Self::Agents => "Agents",
            Self::Deck => "Deck",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetKind {
    Date,
    Timer,
    Weather,
    Stats,
    Clock,
    Todo,
    Photos,
    Battery,
    DayClock,
    AnalogClock,
    PlainWeather,
    Note,
    Countdown,
    Calculator,
    Currency,
    Website,
    Ping,
    PlayTime,
    ScreenTime,
    Air,
    Sun,
    Progress,
    MusicCover,
    MusicRecord,
}

impl WidgetKind {
    pub const ALL: &'static [WidgetKind] = &[
        Self::Date,
        Self::Timer,
        Self::Weather,
        Self::Stats,
        Self::Clock,
        Self::Todo,
        Self::Photos,
        Self::Battery,
        Self::DayClock,
        Self::AnalogClock,
        Self::PlainWeather,
        Self::Note,
        Self::Countdown,
        Self::Calculator,
        Self::Currency,
        Self::Website,
        Self::Ping,
        Self::PlayTime,
        Self::ScreenTime,
        Self::Air,
        Self::Sun,
        Self::Progress,
        Self::MusicCover,
        Self::MusicRecord,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Date => "Date & Events",
            Self::Timer => "Focus Timer",
            Self::Weather => "Weather",
            Self::Stats => "System Stats",
            Self::Clock => "World Clock",
            Self::Todo => "To Do",
            Self::Photos => "Photos",
            Self::Battery => "Batteries",
            Self::DayClock => "Day Clock",
            Self::AnalogClock => "Analog Clock",
            Self::PlainWeather => "Plain Weather",
            Self::Note => "Sticky Note",
            Self::Countdown => "Countdown",
            Self::Calculator => "Calculator",
            Self::Currency => "Currency Rates",
            Self::Website => "Website Check",
            Self::Ping => "Ping",
            Self::PlayTime => "Play Time",
            Self::ScreenTime => "Screen Time",
            Self::Air => "Air Quality",
            Self::Sun => "Sun & Moon",
            Self::Progress => "Progress",
            Self::MusicCover => "Music Cover",
            Self::MusicRecord => "Spinning Record",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DayClockStyle {
    Classic,
    BigDate,
    StackedWords,
    Outline,
    MonoTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AltTabStyle {
    Ring,
    Fan,
    Flip3d,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StripBackground {
    Black,
    Glass,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppRuleBehaviour {
    Normal,
    Slim,
    Hide,
    Game,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRule {
    pub process_name: String,
    pub behaviour: AppRuleBehaviour,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopWidgetPlacement {
    pub tile: WidgetKind,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: u64,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderItem {
    pub id: u64,
    pub title: String,
    pub due_epoch_secs: i64,
    pub repeat: String, // "once" | "daily" | "weekdays" | "weekly"
    pub fired: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebPin {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub action: String,
    pub gesture: String,
}

pub const HOTKEY_ACTIONS: &[(&str, &str, &str)] = &[
    ("toggle-card", "Open or close the island", "Ctrl+Alt+Space"),
    ("play-pause", "Play / pause", "Ctrl+Alt+P"),
    ("timer", "Start, pause or resume the timer", "Ctrl+Alt+T"),
    ("hide", "Hide or show WinDock", "Ctrl+Alt+H"),
    ("mic-mute", "Mute or unmute the microphone", "Ctrl+Alt+M"),
    ("obs-record", "OBS: start or stop recording", "Ctrl+Alt+R"),
    ("obs-stream", "OBS: start or stop streaming", ""),
    ("output", "Switch to the next audio output", "Ctrl+Alt+O"),
    ("power-mode", "Cycle the Windows power mode", ""),
    ("color-pick", "Copy the colour under the cursor", "Ctrl+Alt+C"),
    ("screenshot", "Screenshot of every monitor, to Pictures and the shelf", "Ctrl+Alt+S"),
    ("screen-record", "Start or stop recording the screen", "Ctrl+Alt+Shift+R"),
    ("new-reminder", "New reminder…", ""),
    ("chat-drawer", "Open or close the stream chat", "Ctrl+Alt+Shift+C"),
    ("voice-dictation", "Start or stop voice dictation", "Ctrl+Alt+V"),
    ("launch-slot-1", "Open launcher slot 1", ""),
    ("launch-slot-2", "Open launcher slot 2", ""),
    ("launch-slot-3", "Open launcher slot 3", ""),
    ("launch-slot-4", "Open launcher slot 4", ""),
    ("launch-slot-5", "Open launcher slot 5", ""),
    ("launch-slot-6", "Open launcher slot 6", ""),
];

pub fn default_hotkeys() -> Vec<HotkeyBinding> {
    HOTKEY_ACTIONS
        .iter()
        .filter(|(_, _, g)| !g.is_empty())
        .map(|(a, _, g)| HotkeyBinding {
            action: (*a).to_string(),
            gesture: (*g).to_string(),
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // General & Accessibility
    pub language: String,
    pub run_at_startup: bool,
    pub processor_drawing: bool,
    pub window_text_size: u8, // 0=Same as Windows, 1=Default, 2=Large, 3=Larger, 4=Largest, 5=Extra large
    pub higher_contrast_mode: Option<bool>,
    pub reduce_motion_mode: Option<bool>,

    // Appearance
    pub surface: SurfaceLook,
    pub accent: AccentKind,
    pub shape: IslandShape,
    pub position: IslandPosition,
    pub font: String,
    pub corner_roundness: f32, // 0..100
    pub size_percent: f32,     // 80..140
    pub open_size_percent: f32,
    pub glass_blur: f32,       // 0..100
    pub top_gap: f32,          // DIP
    pub edge_margin: f32,
    pub side_position_percent: f32,
    pub higher_contrast: bool,
    pub all_monitors: bool,
    pub monitor: String,

    // Motion & timing
    pub motion: MotionMode,
    pub animation_speed: AnimationSpeed,
    pub reduce_motion: bool,
    pub hover_delay_ms: u32,
    pub hidden_until_hover: bool,
    pub reverse_island_scroll: bool,
    pub longer_notices: bool,

    // Window behaviour & Gaming
    pub slim_when_covered: bool,
    pub hide_in_fullscreen: bool,
    pub hide_from_captures: bool,
    pub glass_in_recordings: bool,
    pub gamer_overlay: bool,
    pub game_strip_everywhere: bool,
    pub game_strip_fullscreen: bool,
    pub overlay_fps: bool,
    pub overlay_cpu: bool,
    pub overlay_gpu: bool,
    pub overlay_ram: bool,
    pub overlay_network: bool,
    pub overlay_upload: bool,
    pub overlay_clock: bool,
    pub overlay_bars: bool,
    pub game_strip_background: StripBackground,
    pub network_in_bits: bool,
    pub stats_fahrenheit: Option<bool>,
    pub app_rules: Vec<AppRule>,

    // Music
    pub visualizer: PillVisualizer,
    pub progress_bar: ProgressBarStyle,
    pub music_album_bg: bool,
    pub show_lyrics: bool,
    pub title_in_pill: bool,
    pub media_source_mode: String, // "all" | "only" | "except"
    pub media_source_apps: Vec<String>,

    // Idle & Pet
    pub idle_shows: IdleFaceKind,
    pub idle_pet: PetKind,

    // Panels & Tabs
    pub open_on_last: bool,
    pub last_panel: CardPanel,
    pub shelf_enabled: bool,
    pub captures_to_shelf: bool,
    pub clipboard_enabled: bool,
    pub clipboard_list_layout: bool,
    pub clipboard_history_size: usize,
    pub clipboard_keep_hours: u32,
    pub snippets: Vec<String>,
    pub phone_share: bool,
    pub phone_share_copied_text: bool,
    pub controls_panel: bool,
    pub launcher_panel: bool,
    pub record_microphone: bool,
    pub record_pc_sound: bool,
    pub launch_apps: [String; 6],
    pub notifications_panel: bool,
    pub mirror_notifications: bool,
    pub notification_seconds: u32,
    pub notice_clock_time: bool,
    pub web_panel: bool,
    pub web_pins: Vec<WebPin>,
    pub deck_panel: bool,
    pub call_tab: bool,
    pub show_call_activity: bool,
    pub meeting_countdown: bool,
    pub camera_enabled: bool,

    // Widgets & Desktop Widgets
    pub chosen_widgets: Vec<WidgetKind>,
    pub desktop_widgets: Vec<DesktopWidgetPlacement>,
    pub lock_desktop_widgets: bool,
    pub focus_minutes: u32,
    pub break_minutes: u32,
    pub weather_location: String,
    pub weather_fahrenheit: bool,
    pub weather_colourful: bool,
    pub time_format_24h: bool,
    pub time_format_mode: String, // "system" | "12h" | "24h"
    pub calendar_ics_url: String,
    pub world_clock_cities: [String; 3],
    pub note_text: String,
    pub countdown_title: String,
    pub countdown_date: String,
    pub currency_watch: String,
    pub sites_watch: String,
    pub ping_host: String,
    pub photos_folder: String,
    pub day_clock_style: DayClockStyle,
    pub day_clock_size: f32,
    pub day_clock_color: String,
    pub todos: Vec<TodoItem>,
    pub reminders: Vec<ReminderItem>,
    pub reminder_sound: String, // "repeat" | "once" | "off"
    pub ticker_symbols: String,

    // HUDs & Privacy
    pub show_volume_hud: bool,
    pub replace_volume_flyout: bool,
    pub show_brightness_hud: bool,
    pub show_battery_hud: bool,
    pub show_battery_estimate: bool,
    pub show_bluetooth_hud: bool,
    pub show_lock_keys_hud: bool,
    pub show_mic_hud: bool,
    pub show_download_activity: bool,
    pub show_privacy_indicator: bool,
    pub privacy_ignored_apps: Vec<String>,
    pub color_work_warning: bool,
    pub media_info_on_drop: bool,
    pub export_folders: String,

    // Streaming, OBS, Chat
    pub obs_enabled: bool,
    pub obs_port: u16,
    pub obs_auto: bool,
    pub obs_password: String,
    pub chat_twitch: String,
    pub chat_youtube: String,
    pub chat_overlay: bool,
    pub chat_popups: bool,
    pub chat_opacity: u8,
    pub chat_background: String,
    pub chat_text_color: String,
    pub chat_text_size: f32,

    // AI Agents & Built-in Vision/Control AI Assistant (BYOK)
    pub agents_enabled: bool,
    pub agents_notify_done: bool,
    pub custom_agents: Vec<String>,
    pub notify_endpoint: bool,
    pub notify_port: u16,
    pub ai_provider: String, // "openai" | "anthropic" | "gemini" | "custom"
    pub ai_api_key: String,
    pub ai_model: String,
    pub ai_base_url: String,
    pub ai_max_steps: u32,
    pub ai_include_screen: bool,
    pub ai_control_mode: bool,

    // Floating Voice Dictation Pill
    pub voice_dictation_pill: bool,
    pub dictation_x: f32,
    pub dictation_y: f32,

    // Taskbar, Start & Alt+Tab
    pub custom_taskbar: bool,
    pub hide_windows_taskbar: bool,
    pub auto_hide_taskbar_on_side: bool,
    pub taskbar_every_screen: bool,
    pub taskbar_apps_on_own_screen: bool,
    pub taskbar_all_tray_icons: bool,
    pub taskbar_style: IslandShape,
    pub taskbar_position: String, // "bottom" | "left" | "right"
    pub taskbar_auto_hide: bool,
    pub taskbar_dock: bool,
    pub taskbar_dock_size: f32,
    pub taskbar_previews: bool,
    pub taskbar_number_keys: bool,
    pub taskbar_pinned_apps: Vec<String>,
    pub own_start: bool,
    pub alt_tab_animation: bool,
    pub alt_tab_style: AltTabStyle,

    // Live Wallpaper
    pub live_wallpaper: bool,
    pub live_wallpaper_file: String,
    pub live_wallpaper_hue: f32,
    pub live_wallpaper_saturation: f32,
    pub live_wallpaper_brightness: f32,
    pub live_wallpaper_contrast: f32,

    // Global Hotkeys (all 18 WinDock actions)
    pub hotkeys: Vec<HotkeyBinding>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // Matched to the user's active WinDock settings.json!
            language: "auto".to_string(),
            run_at_startup: false,
            processor_drawing: false,
            window_text_size: 0,
            higher_contrast_mode: None,
            reduce_motion_mode: None,

            surface: SurfaceLook::Black,
            accent: AccentKind::Lilac,
            shape: IslandShape::Notch,
            position: IslandPosition::Center,
            font: "Geist".to_string(),
            corner_roundness: 100.0,
            size_percent: 100.0,
            open_size_percent: 100.0,
            glass_blur: 50.0,
            top_gap: 6.0,
            edge_margin: 24.0,
            side_position_percent: 50.0,
            higher_contrast: false,
            all_monitors: false,
            monitor: String::new(),

            motion: MotionMode::Balanced,
            animation_speed: AnimationSpeed::Normal,
            reduce_motion: false,
            hover_delay_ms: 150,
            hidden_until_hover: false,
            reverse_island_scroll: false,
            longer_notices: false,

            slim_when_covered: true,
            hide_in_fullscreen: false,
            hide_from_captures: false,
            glass_in_recordings: false,
            gamer_overlay: true,
            game_strip_everywhere: false,
            game_strip_fullscreen: false,
            overlay_fps: true,
            overlay_cpu: true,
            overlay_gpu: true,
            overlay_ram: true,
            overlay_network: true,
            overlay_upload: true,
            overlay_clock: true,
            overlay_bars: false,
            game_strip_background: StripBackground::Black,
            network_in_bits: false,
            stats_fahrenheit: None,
            app_rules: Vec::new(),

            visualizer: PillVisualizer::Bars,
            progress_bar: ProgressBarStyle::Wave,
            music_album_bg: true,
            show_lyrics: false,
            title_in_pill: false,
            media_source_mode: "all".to_string(),
            media_source_apps: Vec::new(),

            idle_shows: IdleFaceKind::Empty,
            idle_pet: PetKind::Cat,

            open_on_last: true,
            last_panel: CardPanel::Media,
            shelf_enabled: true,
            captures_to_shelf: true,
            clipboard_enabled: true,
            clipboard_list_layout: false,
            clipboard_history_size: 50,
            clipboard_keep_hours: 24,
            snippets: vec![
                "https://github.com/".to_string(),
                "Best regards,".to_string(),
            ],
            phone_share: true,
            phone_share_copied_text: true,
            controls_panel: true,
            launcher_panel: true,
            record_microphone: true,
            record_pc_sound: true,
            launch_apps: [
                "wt".to_string(),
                "explorer".to_string(),
                "notepad".to_string(),
                "calc".to_string(),
                "ms-settings:".to_string(),
                "taskmgr".to_string(),
            ],
            notifications_panel: true,
            mirror_notifications: true,
            notification_seconds: 5,
            notice_clock_time: false,
            web_panel: true,
            web_pins: vec![
                WebPin { title: "YouTube Music".into(), url: "https://music.youtube.com".into(), color: "#ff375f".into() },
                WebPin { title: "YouTube".into(), url: "https://www.youtube.com".into(), color: "#ff2d20".into() },
                WebPin { title: "Spotify".into(), url: "https://open.spotify.com".into(), color: "#1ed760".into() },
                WebPin { title: "GitHub".into(), url: "https://github.com".into(), color: "#8e8e98".into() },
                WebPin { title: "ChatGPT".into(), url: "https://chatgpt.com".into(), color: "#10a37f".into() },
                WebPin { title: "Gmail".into(), url: "https://mail.google.com".into(), color: "#4285f4".into() },
            ],
            deck_panel: true,
            call_tab: true,
            show_call_activity: true,
            meeting_countdown: true,
            camera_enabled: true,

            chosen_widgets: vec![
                WidgetKind::Date,
                WidgetKind::Timer,
                WidgetKind::Weather,
                WidgetKind::Stats,
            ],
            desktop_widgets: Vec::new(),
            lock_desktop_widgets: false,
            focus_minutes: 25,
            break_minutes: 5,
            weather_location: String::new(),
            weather_fahrenheit: false,
            weather_colourful: false,
            time_format_24h: true,
            time_format_mode: "system".to_string(),
            calendar_ics_url: String::new(),
            world_clock_cities: ["Tokyo".into(), "London".into(), "New York".into()],
            note_text: String::new(),
            countdown_title: "Launch".into(),
            countdown_date: "2026-12-31".into(),
            currency_watch: "USD: EUR, INR".into(),
            sites_watch: "github.com, cloudflare.com".into(),
            ping_host: "1.1.1.1".into(),
            photos_folder: String::new(),
            day_clock_style: DayClockStyle::Classic,
            day_clock_size: 100.0,
            day_clock_color: "white".into(),
            todos: vec![
                TodoItem { id: 1, text: "Try Liquid Glass & Sakura themes".into(), done: false },
                TodoItem { id: 2, text: "Drop a file on the shelf".into(), done: false },
            ],
            reminders: Vec::new(),
            reminder_sound: "repeat".to_string(),
            ticker_symbols: String::new(),

            show_volume_hud: true,
            replace_volume_flyout: true,
            show_brightness_hud: true,
            show_battery_hud: true,
            show_battery_estimate: true,
            show_bluetooth_hud: true,
            show_lock_keys_hud: true,
            show_mic_hud: true,
            show_download_activity: true,
            show_privacy_indicator: true,
            privacy_ignored_apps: Vec::new(),
            color_work_warning: true,
            media_info_on_drop: true,
            export_folders: String::new(),

            obs_enabled: false,
            obs_port: 4455,
            obs_auto: true,
            obs_password: String::new(),
            chat_twitch: String::new(),
            chat_youtube: String::new(),
            chat_overlay: true,
            chat_popups: false,
            chat_opacity: 92,
            chat_background: "#0B0B0C".to_string(),
            chat_text_color: "#F5F5F7".to_string(),
            chat_text_size: 14.0,

            agents_enabled: true,
            agents_notify_done: true,
            custom_agents: Vec::new(),
            notify_endpoint: true,
            notify_port: 47823,
            ai_provider: "openai".to_string(),
            ai_api_key: String::new(),
            ai_model: "gpt-4o".to_string(),
            ai_base_url: String::new(),
            ai_max_steps: 12,
            ai_include_screen: true,
            ai_control_mode: false,

            voice_dictation_pill: true,
            dictation_x: -1.0, // -1 = auto-anchor bottom-right above taskbar
            dictation_y: -1.0,

            custom_taskbar: false,
            hide_windows_taskbar: false,
            auto_hide_taskbar_on_side: false,
            taskbar_every_screen: true,
            taskbar_apps_on_own_screen: true,
            taskbar_all_tray_icons: false,
            taskbar_style: IslandShape::Notch,
            taskbar_position: "bottom".to_string(),
            taskbar_auto_hide: true,
            taskbar_dock: true,
            taskbar_dock_size: 140.0,
            taskbar_previews: true,
            taskbar_number_keys: true,
            taskbar_pinned_apps: vec![
                "explorer".into(),
                "msedge".into(),
                "wt".into(),
                "notepad".into(),
            ],
            own_start: true,
            alt_tab_animation: false,
            alt_tab_style: AltTabStyle::Ring,

            live_wallpaper: false,
            live_wallpaper_file: String::new(),
            live_wallpaper_hue: 0.0,
            live_wallpaper_saturation: 100.0,
            live_wallpaper_brightness: 0.0,
            live_wallpaper_contrast: 100.0,

            hotkeys: default_hotkeys(),
        }
    }
}

impl Settings {
    pub fn hotkey_for(&self, action: &str) -> &str {
        self.hotkeys
            .iter()
            .find(|h| h.action == action)
            .map(|h| h.gesture.as_str())
            .unwrap_or("")
    }

    pub fn set_hotkey(&mut self, action: &str, gesture: String) {
        self.hotkeys.retain(|h| h.action != action);
        if !gesture.trim().is_empty() {
            self.hotkeys.push(HotkeyBinding {
                action: action.to_string(),
                gesture,
            });
        }
    }

    pub fn effective_higher_contrast(&self) -> bool {
        self.higher_contrast_mode.unwrap_or_else(|| {
            static SYS_HC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            *SYS_HC.get_or_init(crate::integrations::system::read_windows_high_contrast) || self.higher_contrast
        })
    }

    pub fn effective_reduce_motion(&self) -> bool {
        self.reduce_motion_mode.unwrap_or_else(|| {
            static SYS_RM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            *SYS_RM.get_or_init(crate::integrations::system::read_windows_reduce_motion) || self.reduce_motion
        })
    }

    pub fn window_text_scale(&self) -> f32 {
        match self.window_text_size {
            0 => {
                static SYS_TS: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
                *SYS_TS.get_or_init(crate::integrations::system::read_windows_text_scale)
            }
            2 => 1.08,
            3 => 1.16,
            4 => 1.24,
            5 => 1.32,
            _ => 1.0,
        }
    }

    pub fn effective_24h(&self) -> bool {
        match self.time_format_mode.as_str() {
            "12h" => false,
            "24h" => true,
            _ => {
                static SYS_24H: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                *SYS_24H.get_or_init(crate::integrations::system::read_windows_24h_time)
            }
        }
    }
}

impl Settings {
    pub fn data_dir() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let dir = base.join("WinDock");
        let _ = fs::create_dir_all(&dir);
        // One-time seamless local migration from pre-rebrand `%LOCALAPPDATA%\NotchPixelRS` (if present on this PC)
        let target_cfg = dir.join("settings.json");
        if !target_cfg.exists() {
            let legacy_dir = base.join("NotchPixelRS");
            let legacy_cfg = legacy_dir.join("settings.json");
            if legacy_cfg.exists() {
                let _ = fs::copy(&legacy_cfg, &target_cfg);
                let legacy_clip = legacy_dir.join("clipboard.json");
                let target_clip = dir.join("clipboard.json");
                if legacy_clip.exists() && !target_clip.exists() {
                    let _ = fs::copy(&legacy_clip, &target_clip);
                }
            }
        }
        dir
    }

    pub fn config_path() -> PathBuf {
        Self::data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(mut parsed) = serde_json::from_str::<Settings>(&raw) {
                let mut migrated = false;
                let url_l = parsed.ai_base_url.to_ascii_lowercase();
                if parsed.ai_provider.eq_ignore_ascii_case("custom") {
                    if url_l.contains("nvidia.com") || parsed.ai_api_key.trim().starts_with("nvapi-") {
                        parsed.ai_provider = "nvidia".to_string();
                        if parsed.ai_base_url.trim().is_empty() {
                            parsed.ai_base_url = "https://integrate.api.nvidia.com/v1".to_string();
                        }
                        if parsed.ai_model.trim().is_empty() || parsed.ai_model == "gpt-4o" || parsed.ai_model == "gpt-4o-mini" {
                            parsed.ai_model = "meta/llama-3.2-90b-vision-instruct".to_string();
                        }
                        migrated = true;
                    } else if url_l.contains("9router") || url_l.contains(":20128") {
                        parsed.ai_provider = "9router".to_string();
                        migrated = true;
                    }
                }
                if parsed.clipboard_history_size <= 12 {
                    parsed.clipboard_history_size = 50;
                    migrated = true;
                }
                if migrated {
                    parsed.save();
                }
                return parsed;
            }
        }
        let def = Self::default();
        def.save();
        def
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(Self::config_path(), json);
        }
    }
}
