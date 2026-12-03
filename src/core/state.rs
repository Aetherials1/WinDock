#![allow(dead_code)]
use crate::core::config::{CardPanel, Settings};
use crate::core::theme::Rgba;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static UI_WAKE_FN: OnceLock<fn()> = OnceLock::new();

pub fn register_ui_wake(f: fn()) {
    let _ = UI_WAKE_FN.set(f);
}

pub fn notify_ui_wakeup() {
    if let Some(f) = UI_WAKE_FN.get() {
        f();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandMode {
    Idle,
    Compact,
    Expanded,
    Slim,
    Hud,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudKind {
    Volume,
    Brightness,
    Charging,
    Unplugged,
    LowBattery,
    DeviceConnected,
    DeviceDisconnected,
    Notification,
    Welcome,
    TimerDone,
    Copied,
    MicMuted,
    MicLive,
    DownloadDone,
    Color,
    Reminder,
    LockKey,
}

#[derive(Debug, Clone)]
pub struct HudEvent {
    pub id: u64,
    pub kind: HudKind,
    pub title: String,
    pub subtitle: String,
    pub value: Option<f32>, // 0..100
    pub color: Option<Rgba>,
    pub app_name: Option<String>,
    pub icon_rgba: Option<Arc<(u32, u32, Vec<u8>)>>,
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct MediaSnapshot {
    pub active: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
    pub position_sec: f64,
    pub position_updated_at: Instant,
    pub duration_sec: f64,
    pub thumbnail_rgba: Option<(u32, u32, Vec<u8>)>,
    pub album_color: Rgba,
    pub lyrics_line: String,
    pub synced_lyrics: Vec<(f64, String)>,
    pub audio_peak: f32,
    pub spectrum: [f32; 32],
}

impl MediaSnapshot {
    /// Smooth 60 FPS interpolated playback position between Windows GSMTC updates!
    pub fn smooth_position_sec(&self) -> f64 {
        let base = if self.is_playing {
            self.position_sec + self.position_updated_at.elapsed().as_secs_f64()
        } else {
            self.position_sec
        };
        base.clamp(0.0, self.duration_sec.max(1.0))
    }
}

impl Default for MediaSnapshot {
    fn default() -> Self {
        Self {
            active: false,
            is_playing: false,
            title: "Nothing playing".into(),
            artist: "Play music in Spotify, Chrome, or any player".into(),
            album: String::new(),
            source_app: String::new(),
            position_sec: 0.0,
            position_updated_at: Instant::now(),
            duration_sec: 1.0,
            thumbnail_rgba: None,
            album_color: Rgba::hex(0x0a84ff),
            lyrics_line: String::new(),
            synced_lyrics: Vec::new(),
            audio_peak: 0.0,
            spectrum: [0.0; 32],
        }
    }
}

#[derive(Debug, Clone)]
pub struct BluetoothDevice {
    pub name: String,
    pub connected: bool,
    pub battery_pct: Option<u8>,
    pub kind: String, // "headphones" | "mouse" | "keyboard" | "device"
}

#[derive(Debug, Clone)]
pub struct SystemTelemetry {
    pub cpu_percent: f32,
    pub gpu_percent: f32,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub fps: u32,
    pub net_down_mbps: f32,
    pub net_up_mbps: f32,
    pub cpu_temp_c: Option<f32>,
    pub battery_percent: u8,
    pub battery_charging: bool,
    pub battery_minutes_left: Option<u32>,
    pub volume: f32, // 0..100
    pub muted: bool,
    pub brightness: f32, // 0..100
    pub mic_muted: bool,
    pub mic_level: f32,
    pub audio_outputs: Vec<(String, String, bool)>, // (id, name, active)
    pub audio_inputs: Vec<(String, String, bool)>,
    pub bluetooth_devices: Vec<BluetoothDevice>,
    pub wifi_connected: bool,
    pub bluetooth_on: bool,
    pub night_light_on: bool,
    pub focus_assist_on: bool,
    pub power_mode: String,
    pub process_mem_mb: f32,
    pub process_cpu_pct: f32,
    pub cpu_hist: [f32; 24],
    pub gpu_hist: [f32; 24],
    pub ram_hist: [f32; 24],
}

impl Default for SystemTelemetry {
    fn default() -> Self {
        Self {
            cpu_percent: 8.0,
            gpu_percent: 12.0,
            ram_percent: 42.0,
            ram_used_gb: 13.4,
            ram_total_gb: 32.0,
            fps: 120,
            net_down_mbps: 0.0,
            net_up_mbps: 0.0,
            cpu_temp_c: Some(46.0),
            battery_percent: 100,
            battery_charging: true,
            battery_minutes_left: None,
            volume: 60.0,
            muted: false,
            brightness: 80.0,
            mic_muted: false,
            mic_level: 0.0,
            audio_outputs: Vec::new(),
            audio_inputs: Vec::new(),
            bluetooth_devices: Vec::new(),
            wifi_connected: true,
            bluetooth_on: true,
            night_light_on: false,
            focus_assist_on: false,
            power_mode: "Balanced".into(),
            process_mem_mb: 14.0,
            process_cpu_pct: 0.2,
            cpu_hist: [8.0; 24],
            gpu_hist: [12.0; 24],
            ram_hist: [42.0; 24],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ClipKind {
    Text,
    Link,
    Path,
    Command,
    Code,
    Color,
    File,
    Image,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClipboardEntry {
    pub id: u64,
    pub text: String,
    pub kind: ClipKind,
    pub pinned: bool,
    pub timestamp_secs: i64,
}

#[derive(Debug, Clone)]
pub struct ShelfFile {
    pub id: u64,
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub ext: String,
    pub media_info: Option<String>,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct NoticeItem {
    pub id: u64,
    pub app: String,
    pub title: String,
    pub body: String,
    pub timestamp_secs: i64,
    pub accent: Rgba,
    pub icon_rgba: Option<Arc<(u32, u32, Vec<u8>)>>,
    pub action_path: Option<String>,
    pub unread: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    Listening,
    Working,
    Waiting,
    Done,
    Error,
}

#[derive(Debug, Clone)]
pub struct AgentSession {
    pub id: String,
    pub kind: String,   // "claude" | "codex" | "antigravity" | "hermes" | "custom"
    pub name: String,   // Claude Code, Codex, Antigravity, Hermes, or custom name
    pub title: String,
    pub status: AgentStatus,
    pub tool_label: String, // "Editing" | "Reading" | "A command" | "Searching the code" | "On the web" | "A subagent" | "Planning" | ""
    pub detail: String,
    pub cwd: String,
    pub transcript_path: Option<String>,
    pub last_messages: Vec<(String, String)>, // (role, text)
    pub files_edited: u32,
    pub files_read: u32,
    pub commands_run: u32,
    pub searches: u32,
    pub web_lookups: u32,
    pub updated_epoch: i64,
    pub window_hwnd: isize,
}

#[derive(Debug, Clone)]
pub struct ScriptTile {
    pub key: String,
    pub title: String,
    pub value: String,
    pub status: String, // "ok" | "warn" | "err" | "info"
    pub updated_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct ActiveDownload {
    pub filename: String,
    pub size_bytes: u64,
    pub speed_bps: f64,
    pub is_export: bool,
    pub last_seen: Instant,
}

#[derive(Debug, Clone)]
pub struct PrivacySensorState {
    pub mic_app: Option<String>,
    pub cam_app: Option<String>,
    pub screen_app: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WeatherData {
    pub temp_c: f32,
    pub high_c: f32,
    pub low_c: f32,
    pub condition: String,
    pub city: String,
    pub aqi_us: Option<u32>,
    pub pm25: Option<f32>,
    pub sunrise: String,
    pub sunset: String,
}

impl Default for WeatherData {
    fn default() -> Self {
        Self {
            temp_c: 27.0,
            high_c: 31.0,
            low_c: 23.0,
            condition: "Partly cloudy".into(),
            city: "Local".into(),
            aqi_us: Some(38),
            pm25: Some(9.2),
            sunrise: "05:50".into(),
            sunset: "17:55".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CalendarEvent {
    pub title: String,
    pub start_epoch: i64,
    pub end_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct PriceQuote {
    pub symbol: String,
    pub price: f64,
    pub change_pct: f64,
    pub alert_above: Option<f64>,
    pub alert_below: Option<f64>,
    pub alerted: bool,
}

#[derive(Debug, Clone)]
pub struct SiteStatus {
    pub url: String,
    pub up: bool,
    pub latency_ms: u32,
}

#[derive(Debug, Clone)]
pub struct PingStats {
    pub host: String,
    pub latency_ms: f32,
    pub jitter_ms: f32,
    pub loss_pct: f32,
}

#[derive(Debug, Clone)]
pub struct ObsState {
    pub connected: bool,
    pub recording: bool,
    pub streaming: bool,
    pub scene: String,
    pub elapsed_secs: u64,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub id: u64,
    pub platform: &'static str, // "Twitch" | "YouTube"
    pub author: String,
    pub color: Rgba,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct TaskbarWindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub exe_path: String,
    pub icon_rgba: Option<Arc<(u32, u32, Vec<u8>)>>,
    pub is_foreground: bool,
    pub is_minimized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictationTarget {
    ActiveInput,
    AiAgent,
}

impl Default for DictationTarget {
    fn default() -> Self {
        Self::ActiveInput
    }
}

#[derive(Debug, Clone, Default)]
pub struct DictationState {
    pub recording: bool,
    pub transcribing: bool,
    pub target: DictationTarget,
    pub level: f32,
    pub bars: [f32; 8],
    pub status: String,
    pub last_text: String,
    pub started_at: Option<Instant>,
}

#[derive(Debug, Clone, Default)]
pub struct AiAssistantState {
    pub sub_tab: u8, // 0 = Vision & PC Control Assistant, 1 = External CLI Agent Sessions
    pub prompt: String,
    pub prompt_focused: bool,
    pub running: bool,
    pub step_num: u32,
    pub status_line: String,
    pub answer: String,
    pub action_log: Vec<String>,
    pub fetched_models: Vec<String>,
    pub models_fetching: bool,
}

/// Fine-grained per-window dirty bitmask so tick_and_render_all() ONLY redraws & presents
/// windows whose state actually changed (massive CPU & GPU savings with zero UX loss!).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    Error,
}

#[derive(Debug, Clone)]
pub struct UpdateState {
    pub status: UpdateStatus,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_notes: String,
    pub release_url: String,
    pub download_url: String,
    pub sha256_url: Option<String>,
    pub download_pct: u8,
    pub message: String,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            latest_version: None,
            release_notes: String::new(),
            release_url: String::new(),
            download_url: String::new(),
            sha256_url: None,
            download_pct: 0,
            message: format!("Running v{}", env!("CARGO_PKG_VERSION")),
        }
    }
}

pub const DIRTY_ISLAND: u32 = 1 << 0;
pub const DIRTY_TASKBAR: u32 = 1 << 1;
pub const DIRTY_SETTINGS: u32 = 1 << 2;
pub const DIRTY_STARTMENU: u32 = 1 << 3;
pub const DIRTY_ALTTAB: u32 = 1 << 4;
pub const DIRTY_DICTATION: u32 = 1 << 5;
pub const DIRTY_WIDGETS: u32 = 1 << 6;
pub const DIRTY_CHAT: u32 = 1 << 7;
pub const DIRTY_CTXMENU: u32 = 1 << 8;
pub const DIRTY_ALL: u32 = 0x01FF;

/// Live Windows System Tray resident app shown inside the custom WinDock Taskbar!
#[derive(Debug, Clone)]
pub struct TrayAppInfo {
    pub id: String,
    pub label: String,
    pub proc_name: String,
    pub exe_path: String,
    pub hwnd: isize,
    pub icon_rgba: Option<Arc<(u32, u32, Vec<u8>)>>,
    pub is_windock: bool,
    pub promoted: bool,
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(
        h_algorithm: *mut std::ffi::c_void,
        pb_buffer: *mut u8,
        cb_buffer: u32,
        dw_flags: u32,
    ) -> i32;
}

/// Cryptographically secure OS random bytes via Windows CNG (`BCryptGenRandom`, zero crates!).
fn csprng_fill(buf: &mut [u8]) {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        // Fallback entropy mixer if CNG were ever unavailable
        use sha2::{Digest, Sha256};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut h = Sha256::new();
        h.update(nanos.to_le_bytes());
        h.update(std::process::id().to_le_bytes());
        h.update((buf.as_ptr() as usize).to_le_bytes());
        let dig = h.finalize();
        for (i, b) in buf.iter_mut().enumerate() {
            *b = dig[i % dig.len()];
        }
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b.iter()).fold(0u8, |acc, (&x, &y)| acc | (x ^ y)) == 0
}

#[derive(Debug, Clone)]
pub struct PairedPhone {
    pub token: String,
    pub name: String,
    pub connected_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct PhoneDeckState {
    pub phone_server_url: Option<String>,
    pub deck_server_url: Option<String>,
    pub deck_enabled: bool,
    pub pin_code: String,
    pub paired_devices: Vec<PairedPhone>,
    pub auth_failures: Vec<Instant>,
    pub auth_failures_by_ip: HashMap<String, Vec<Instant>>,
    pub pending_device: Option<String>,
    pub allowed_devices: Vec<String>,
    pub sent_count: u32,
    pub received_count: u32,
}

impl PhoneDeckState {
    pub const SESSION_TTL_SECS: i64 = 86_400; // 24 hours

    pub fn generate_pin(_salt: u64) -> String {
        // Rejection-sampled uniform 6-digit PIN from Windows OS CSPRNG (100_000..=999_999)
        const RANGE: u32 = 900_000;
        const LIMIT: u32 = u32::MAX - (u32::MAX % RANGE);
        let mut raw = [0u8; 4];
        loop {
            csprng_fill(&mut raw);
            let v = u32::from_le_bytes(raw);
            if v < LIMIT {
                return format!("{:06}", (v % RANGE) + 100_000);
            }
        }
    }

    pub fn generate_token(_salt: u64, _pin: &str) -> String {
        // 256-bit cryptographically secure random session token
        let mut raw = [0u8; 32];
        csprng_fill(&mut raw);
        raw.iter().map(|b| format!("{:02x}", b)).collect()
    }

    pub fn formatted_pin(&self) -> String {
        if self.pin_code.len() == 6 {
            format!("{} {}", &self.pin_code[..3], &self.pin_code[3..])
        } else {
            self.pin_code.clone()
        }
    }

    pub fn regenerate_pin(&mut self, salt: u64) {
        self.pin_code = Self::generate_pin(salt);
        self.paired_devices.clear();
        self.auth_failures.clear();
        self.auth_failures_by_ip.clear();
    }

    pub fn is_rate_limited_for(&mut self, peer_ip: &str) -> bool {
        let cutoff = Instant::now() - std::time::Duration::from_secs(60);
        // Global safety cap against distributed LAN brute force (max 20/min across all IPs)
        self.auth_failures.retain(|&t| t > cutoff);
        if self.auth_failures.len() >= 20 {
            return true;
        }
        // Per-IP strict rate limit (max 5 fails/min per IP)
        if let Some(list) = self.auth_failures_by_ip.get_mut(peer_ip) {
            list.retain(|&t| t > cutoff);
            if list.len() >= 5 {
                return true;
            }
        }
        false
    }

    pub fn verify_pin_and_pair(&mut self, pin: &str, device_name: &str, salt: u64, peer_ip: &str) -> Result<String, &'static str> {
        if self.is_rate_limited_for(peer_ip) {
            return Err("Too many attempts. Wait 60 seconds.");
        }
        let clean: String = pin.chars().filter(|c| c.is_ascii_digit()).collect();
        let ok = ct_eq(clean.as_bytes(), self.pin_code.as_bytes());
        if !ok {
            let now = Instant::now();
            self.auth_failures.push(now);
            if self.auth_failures_by_ip.len() >= 64 && !self.auth_failures_by_ip.contains_key(peer_ip) {
                let cutoff = now - std::time::Duration::from_secs(60);
                self.auth_failures_by_ip.retain(|_, v| {
                    v.retain(|&t| t > cutoff);
                    !v.is_empty()
                });
            }
            self.auth_failures_by_ip.entry(peer_ip.to_string()).or_default().push(now);
            return Err("Incorrect PIN");
        }
        let tok = Self::generate_token(salt, &self.pin_code);
        let safe_name: String = device_name
            .chars()
            .filter(|c| !c.is_control())
            .take(32)
            .collect();
        let dev_name = if safe_name.trim().is_empty() { "Phone".to_string() } else { safe_name };
        self.paired_devices.retain(|d| d.name != dev_name);
        self.paired_devices.insert(
            0,
            PairedPhone {
                token: tok.clone(),
                name: dev_name,
                connected_epoch: now_epoch(),
            },
        );
        while self.paired_devices.len() > 8 {
            self.paired_devices.pop();
        }
        Ok(tok)
    }

    pub fn validate_token(&self, tok: &str) -> bool {
        if tok.len() != 64 {
            return false;
        }
        let now = now_epoch();
        self.paired_devices.iter().any(|d| {
            now.saturating_sub(d.connected_epoch) <= Self::SESSION_TTL_SECS
                && ct_eq(d.token.as_bytes(), tok.as_bytes())
        })
    }

    pub fn revoke_token(&mut self, tok: &str) {
        self.paired_devices.retain(|d| !ct_eq(d.token.as_bytes(), tok.as_bytes()));
    }
}

pub struct AppState {
    pub settings: Settings,
    pub windows_accent: Rgba,
    pub active_tab: CardPanel,
    pub expanded: bool,
    pub hovered: bool,
    pub drag_over: bool,
    pub tour_step: Option<usize>,

    // Foreground context
    pub foreground_process: String,
    pub foreground_maximized: bool,
    pub foreground_fullscreen: bool,
    pub foreground_is_game: bool,
    pub night_light_color_app: Option<String>,

    // Live modules
    pub media: MediaSnapshot,
    pub telemetry: SystemTelemetry,
    pub active_hud: Option<HudEvent>,
    pub hud_seq: u64,
    pub clipboard: VecDeque<ClipboardEntry>,
    pub clipboard_filter: usize, // 0=All,1=Text,2=Links,3=Image,4=File,5=Snippets
    pub clipboard_scroll: usize,
    pub last_copied_clip: Option<(u64, Instant)>,
    pub shelf: Vec<ShelfFile>,
    pub notices: VecDeque<NoticeItem>,
    pub notices_scroll: usize,
    pub agents: Vec<AgentSession>,
    pub tiles: Vec<ScriptTile>,
    pub active_download: Option<ActiveDownload>,
    pub privacy: PrivacySensorState,

    // Focus timer
    pub timer_running: bool,
    pub timer_break: bool,
    pub timer_remaining_secs: u32,

    // Call & camera
    pub call_active_secs: u32,
    pub camera_preview_on: bool,

    // Widget feeds
    pub weather: WeatherData,
    pub calendar_events: Vec<CalendarEvent>,
    pub prices: Vec<PriceQuote>,
    pub currency_rates: Vec<(String, f64)>,
    pub sites: Vec<SiteStatus>,
    pub ping: PingStats,
    pub calc_input: String,
    pub calc_output: String,
    pub calc_focused: bool,
    pub note_focused: bool,
    pub screen_time_secs: Vec<(String, u64)>,
    pub play_time_secs: Vec<(String, u64)>,
    pub photo_paths: Vec<String>,
    pub photo_index: usize,

    // Streaming & Phone/Deck
    pub obs: ObsState,
    pub chat_messages: VecDeque<ChatMessage>,
    pub chat_status: String,
    pub phone_deck: PhoneDeckState,

    // Taskbar / System Tray / Alt-Tab / Start Menu
    pub open_windows: Vec<TaskbarWindowInfo>,
    pub tray_apps: Vec<TrayAppInfo>,
    pub tray_overflow_open: bool,
    pub window_previews: HashMap<isize, Arc<(u32, u32, Vec<u8>)>>,
    pub alt_tab_active: bool,
    pub alt_tab_index: usize,
    pub start_menu_open: bool,
    pub start_search: String,

    // Built-in Vision + Desktop-Control AI Assistant, Voice Dictation, Web Tab & Auto-Updater
    pub ai_assistant: AiAssistantState,
    pub dictation: DictationState,
    pub web_edit_mode: bool,
    pub web_adding: bool,
    pub web_input_buf: String,
    pub updater: UpdateState,

    // Settings UI & per-window dirty tracking
    pub settings_dirty: bool,
    pub needs_redraw: bool,
    pub dirty_mask: u32,
    pub ui_dirty_epoch: u64,
}

pub type SharedState = Arc<RwLock<AppState>>;

impl AppState {
    pub fn new(settings: Settings, windows_accent: Rgba) -> Self {
        let focus_secs = settings.focus_minutes * 60;
        let last_panel = settings.last_panel;
        let ping_host = settings.ping_host.clone();
        let notices = VecDeque::new();

        Self {
            settings,
            windows_accent,
            active_tab: last_panel,
            expanded: false,
            hovered: false,
            drag_over: false,
            tour_step: None,

            foreground_process: String::new(),
            foreground_maximized: false,
            foreground_fullscreen: false,
            foreground_is_game: false,
            night_light_color_app: None,

            media: MediaSnapshot::default(),
            telemetry: SystemTelemetry::default(),
            active_hud: None,
            hud_seq: 1,
            clipboard: VecDeque::new(),
            clipboard_filter: 0,
            clipboard_scroll: 0,
            last_copied_clip: None,
            shelf: Vec::new(),
            notices,
            notices_scroll: 0,
            agents: Vec::new(),
            tiles: Vec::new(),
            active_download: None,
            privacy: PrivacySensorState { mic_app: None, cam_app: None, screen_app: None },

            timer_running: false,
            timer_break: false,
            timer_remaining_secs: focus_secs,

            call_active_secs: 0,
            camera_preview_on: false,

            weather: WeatherData::default(),
            calendar_events: Vec::new(),
            prices: vec![
                PriceQuote { symbol: "BTC".into(), price: 96420.0, change_pct: 2.1, alert_above: None, alert_below: None, alerted: false },
                PriceQuote { symbol: "ETH".into(), price: 3420.0, change_pct: 1.4, alert_above: None, alert_below: None, alerted: false },
                PriceQuote { symbol: "AAPL".into(), price: 238.5, change_pct: 0.6, alert_above: None, alert_below: None, alerted: false },
            ],
            currency_rates: vec![("EUR".into(), 0.92), ("JPY".into(), 153.4), ("IDR".into(), 15850.0)],
            sites: Vec::new(),
            ping: PingStats { host: ping_host, latency_ms: 14.0, jitter_ms: 1.8, loss_pct: 0.0 },
            calc_input: "18% of 2400".into(),
            calc_output: "432".into(),
            calc_focused: false,
            note_focused: false,
            screen_time_secs: Vec::new(),
            play_time_secs: Vec::new(),
            photo_paths: Vec::new(),
            photo_index: 0,

            obs: ObsState { connected: false, recording: false, streaming: false, scene: String::new(), elapsed_secs: 0 },
            chat_messages: VecDeque::new(),
            chat_status: "Disconnected".into(),
            phone_deck: PhoneDeckState {
                phone_server_url: None,
                deck_server_url: None,
                deck_enabled: true,
                pin_code: PhoneDeckState::generate_pin(1),
                paired_devices: Vec::new(),
                auth_failures: Vec::new(),
                auth_failures_by_ip: HashMap::new(),
                pending_device: None,
                allowed_devices: Vec::new(),
                sent_count: 0,
                received_count: 0,
            },

            open_windows: Vec::new(),
            tray_apps: Vec::new(),
            tray_overflow_open: false,
            window_previews: HashMap::new(),
            alt_tab_active: false,
            alt_tab_index: 0,
            start_menu_open: false,
            start_search: String::new(),

            ai_assistant: AiAssistantState {
                sub_tab: 0,
                prompt: String::new(),
                prompt_focused: false,
                running: false,
                step_num: 0,
                status_line: "Ready · sees your screen or controls your desktop".into(),
                answer: String::new(),
                action_log: Vec::new(),
                fetched_models: Vec::new(),
                models_fetching: false,
            },
            dictation: DictationState::default(),
            web_edit_mode: false,
            web_adding: false,
            web_input_buf: String::new(),
            updater: UpdateState::default(),

            settings_dirty: false,
            needs_redraw: true,
            dirty_mask: DIRTY_ALL,
            ui_dirty_epoch: 1,
        }
    }

    #[inline]
    pub fn mark_dirty(&mut self, mask: u32) {
        self.dirty_mask |= mask;
        self.ui_dirty_epoch = self.ui_dirty_epoch.wrapping_add(1);
    }

    #[inline]
    pub fn take_dirty(&mut self) -> u32 {
        let mut m = self.dirty_mask;
        if self.needs_redraw {
            m |= DIRTY_ALL;
            self.needs_redraw = false;
        }
        self.dirty_mask = 0;
        m
    }

    pub fn push_hud(&mut self, kind: HudKind, title: impl Into<String>, subtitle: impl Into<String>, value: Option<f32>, color: Option<Rgba>, ms: u64) {
        self.hud_seq += 1;
        let mult = if self.settings.longer_notices { 2 } else { 1 };
        let title_s = title.into();
        let sub_s = subtitle.into();
        self.active_hud = Some(HudEvent {
            id: self.hud_seq,
            kind,
            title: title_s.clone(),
            subtitle: sub_s.clone(),
            value,
            color,
            app_name: None,
            icon_rgba: None,
            expires_at: Instant::now() + std::time::Duration::from_millis(ms * mult),
        });
        if matches!(kind, HudKind::Notification | HudKind::DownloadDone | HudKind::Reminder | HudKind::TimerDone) {
            self.push_notice("WinDock", title_s, sub_s, color.unwrap_or(self.windows_accent), None, None);
        }
        self.needs_redraw = true;
        notify_ui_wakeup();
    }

    pub fn push_app_notification(
        &mut self,
        app: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
        icon_rgba: Option<Arc<(u32, u32, Vec<u8>)>>,
        accent: Rgba,
        action_path: Option<String>,
        ms: u64,
    ) {
        self.hud_seq += 1;
        let mult = if self.settings.longer_notices { 2 } else { 1 };
        let app_s = app.into();
        let title_s = title.into();
        let body_s = body.into();
        self.active_hud = Some(HudEvent {
            id: self.hud_seq,
            kind: HudKind::Notification,
            title: title_s.clone(),
            subtitle: if body_s.is_empty() { app_s.clone() } else { format!("{} · {}", app_s, body_s) },
            value: None,
            color: Some(accent),
            app_name: Some(app_s.clone()),
            icon_rgba: icon_rgba.clone(),
            expires_at: Instant::now() + std::time::Duration::from_millis(ms * mult),
        });
        self.push_notice(app_s, title_s, body_s, accent, icon_rgba, action_path);
        self.needs_redraw = true;
        notify_ui_wakeup();
    }

    pub fn push_notice(
        &mut self,
        app: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
        accent: Rgba,
        icon_rgba: Option<Arc<(u32, u32, Vec<u8>)>>,
        action_path: Option<String>,
    ) {
        self.hud_seq += 1;
        self.notices.push_front(NoticeItem {
            id: self.hud_seq,
            app: app.into(),
            title: title.into(),
            body: body.into(),
            timestamp_secs: now_epoch(),
            accent,
            icon_rgba,
            action_path,
            unread: true,
        });
        while self.notices.len() > 60 {
            self.notices.pop_back();
        }
        self.needs_redraw = true;
    }

    pub fn current_mode(&self) -> IslandMode {
        if self.expanded || self.drag_over || self.tour_step.is_some() {
            return IslandMode::Expanded;
        }
        if let Some(hud) = &self.active_hud {
            if Instant::now() < hud.expires_at {
                return IslandMode::Hud;
            }
        }
        // Per-app rule check
        if let Some(rule) = self.settings.app_rules.iter().find(|r| r.process_name.eq_ignore_ascii_case(&self.foreground_process)) {
            match rule.behaviour {
                crate::core::config::AppRuleBehaviour::Hide => return IslandMode::Hidden,
                crate::core::config::AppRuleBehaviour::Slim => return IslandMode::Slim,
                crate::core::config::AppRuleBehaviour::Game => return IslandMode::Slim,
                crate::core::config::AppRuleBehaviour::Normal => {}
            }
        }
        if self.settings.game_strip_everywhere
            || (self.settings.gamer_overlay && (self.foreground_is_game || (self.settings.game_strip_fullscreen && self.foreground_fullscreen)))
        {
            return IslandMode::Slim;
        }
        if self.settings.hide_in_fullscreen && self.foreground_fullscreen {
            return IslandMode::Hidden;
        }
        if self.settings.slim_when_covered && self.foreground_maximized && !self.media.is_playing && !self.timer_running {
            return IslandMode::Slim;
        }
        if self.settings.hidden_until_hover && !self.hovered && !self.media.is_playing && !self.timer_running && self.active_download.is_none() {
            return IslandMode::Hidden;
        }
        if self.media.is_playing
            || self.timer_running
            || self.active_download.is_some()
            || self.obs.recording
            || self.obs.streaming
            || self.agents.iter().any(|a| matches!(a.status, AgentStatus::Working | AgentStatus::Waiting))
        {
            return IslandMode::Compact;
        }
        IslandMode::Idle
    }
}

pub fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
