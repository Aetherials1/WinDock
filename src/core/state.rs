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
pub struct LyricWord {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
    pub words: Vec<LyricWord>,
    pub is_word_synced: bool,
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
    pub synced_lyrics: Vec<LyricLine>,
    pub lyrics_loading: bool,
    pub lyrics_track_key: String,
    pub seek_drag_ratio: Option<f32>,
    pub seek_hold_until: Option<Instant>,
    pub audio_peak: f32,
    pub spectrum: [f32; 32],
}

impl MediaSnapshot {
    /// Smooth 60-120 FPS interpolated playback position between Windows GSMTC updates.
    pub fn smooth_position_sec(&self) -> f64 {
        let base = if self.is_playing {
            self.position_sec + self.position_updated_at.elapsed().as_secs_f64()
        } else {
            self.position_sec
        };
        base.clamp(0.0, self.duration_sec.max(1.0))
    }

    /// Authoritative position for UI rendering: returns the exact dragged scrubber
    /// timestamp while dragging (`seek_drag_ratio`), otherwise `smooth_position_sec()`.
    pub fn effective_position_sec(&self) -> f64 {
        if let Some(ratio) = self.seek_drag_ratio {
            (ratio.clamp(0.0, 1.0) as f64) * self.duration_sec.max(1.0)
        } else {
            self.smooth_position_sec()
        }
    }

    /// Returns the index of the currently active lyric line (with a smooth intro lead-in).
    pub fn active_lyric_index(&self, pos_sec: f64) -> Option<usize> {
        if self.synced_lyrics.is_empty() {
            return None;
        }
        if let Some(idx) = self
            .synced_lyrics
            .iter()
            .rposition(|line| line.start_sec <= pos_sec + 0.08)
        {
            Some(idx)
        } else if self.synced_lyrics[0].start_sec <= pos_sec + 2.0 {
            Some(0)
        } else {
            Some(0)
        }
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
            lyrics_loading: false,
            lyrics_track_key: String::new(),
            seek_drag_ratio: None,
            seek_hold_until: None,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioDropdown {
    None,
    Output,
    Input,
}

#[derive(Debug, Clone)]
pub struct AudioSessionItem {
    pub pid: u32,
    pub key: String,
    pub display_name: String,
    pub exe_path: String,
    pub icon_rgba: Option<Arc<(u32, u32, Vec<u8>)>>,
    pub volume: f32, // 0..100
    pub muted: bool,
    pub peak: f32,   // 0..1
    pub is_system: bool,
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
    pub audio_sessions: Vec<AudioSessionItem>,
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
            audio_sessions: Vec::new(),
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
    pub peer_ip: String,
    pub ua_hash: String,
    pub connected_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct PendingPhonePair {
    pub id: String,
    pub device_name: String,
    pub peer_ip: String,
    pub ua_hash: String,
    pub token: String,
    pub requested_epoch: i64,
    pub status: u8, // 0 = pending, 1 = approved, 2 = denied
}

#[derive(Debug, Clone)]
pub struct PhoneDeckState {
    pub phone_server_url: Option<String>,
    pub deck_server_url: Option<String>,
    pub deck_enabled: bool,
    pub pin_code: String,
    pub pin_created_epoch: i64,
    pub paired_devices: Vec<PairedPhone>,
    pub pending_pairs: Vec<PendingPhonePair>,
    pub auth_failures: Vec<Instant>,
    pub auth_failures_by_ip: HashMap<String, Vec<Instant>>,
    pub fail_streaks: HashMap<String, u32>,
    pub lockout_until: HashMap<String, Instant>,
    pub pending_device: Option<String>,
    pub allowed_devices: Vec<String>,
    pub sent_count: u32,
    pub received_count: u32,
}

impl PhoneDeckState {
    pub const SESSION_TTL_SECS: i64 = 86_400; // 24 hours
    pub const PIN_TTL_SECS: i64 = 300; // 5 minutes

    pub fn pin_remaining_secs(&self) -> u32 {
        Self::PIN_TTL_SECS
            .saturating_sub(now_epoch().saturating_sub(self.pin_created_epoch))
            .max(0) as u32
    }

    pub fn ensure_fresh_pin(&mut self, salt: u64) -> bool {
        if now_epoch().saturating_sub(self.pin_created_epoch) >= Self::PIN_TTL_SECS {
            self.pin_code = Self::generate_pin(salt);
            self.pin_created_epoch = now_epoch();
            self.pending_pairs.retain(|p| p.status == 0 && now_epoch().saturating_sub(p.requested_epoch) < 90);
            true
        } else {
            false
        }
    }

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
        self.pin_created_epoch = now_epoch();
        self.pending_pairs.clear();
        self.auth_failures.clear();
        self.auth_failures_by_ip.clear();
    }

    pub fn revoke_all_devices(&mut self, salt: u64) {
        self.paired_devices.clear();
        self.regenerate_pin(salt);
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

    pub fn request_pin_pair(
        &mut self,
        pin: &str,
        device_name: &str,
        salt: u64,
        peer_ip: &str,
        ua_hash: &str,
    ) -> Result<String, String> {
        let now_i = Instant::now();
        if let Some(&until) = self.lockout_until.get(peer_ip) {
            if until > now_i {
                let rem = until.duration_since(now_i).as_secs().max(1);
                return Err(format!("Too many attempts. Wait {}s.", rem));
            }
        }
        if self.is_rate_limited_for(peer_ip) {
            return Err("Too many attempts. Wait 60s.".into());
        }
        self.ensure_fresh_pin(salt);
        let clean: String = pin.chars().filter(|c| c.is_ascii_digit()).collect();
        let ok = ct_eq(clean.as_bytes(), self.pin_code.as_bytes());
        if !ok {
            self.auth_failures.push(now_i);
            if self.auth_failures_by_ip.len() >= 64 && !self.auth_failures_by_ip.contains_key(peer_ip) {
                let cutoff = now_i - std::time::Duration::from_secs(60);
                self.auth_failures_by_ip.retain(|_, v| {
                    v.retain(|&t| t > cutoff);
                    !v.is_empty()
                });
            }
            self.auth_failures_by_ip.entry(peer_ip.to_string()).or_default().push(now_i);
            let streak = self.fail_streaks.entry(peer_ip.to_string()).or_insert(0);
            *streak += 1;
            let lock_secs = if *streak >= 8 {
                300
            } else if *streak >= 5 {
                60
            } else if *streak >= 3 {
                15
            } else {
                0
            };
            if lock_secs > 0 {
                self.lockout_until
                    .insert(peer_ip.to_string(), now_i + std::time::Duration::from_secs(lock_secs));
                return Err(format!("Incorrect PIN. Locked for {}s.", lock_secs));
            }
            return Err("Incorrect PIN".into());
        }

        self.fail_streaks.remove(peer_ip);
        self.lockout_until.remove(peer_ip);
        let mut id_raw = [0u8; 8];
        csprng_fill(&mut id_raw);
        let pair_id: String = id_raw.iter().map(|b| format!("{:02x}", b)).collect();
        let tok = Self::generate_token(salt, &self.pin_code);
        let safe_name: String = device_name
            .chars()
            .filter(|c| !c.is_control())
            .take(32)
            .collect();
        let dev_name = if safe_name.trim().is_empty() { "Phone".to_string() } else { safe_name };
        let now_ep = now_epoch();
        self.pending_pairs.retain(|p| now_ep.saturating_sub(p.requested_epoch) < 90 && !(p.peer_ip == peer_ip && p.status == 0));
        self.pending_pairs.insert(
            0,
            PendingPhonePair {
                id: pair_id.clone(),
                device_name: dev_name,
                peer_ip: peer_ip.to_string(),
                ua_hash: ua_hash.to_string(),
                token: tok,
                requested_epoch: now_ep,
                status: 0,
            },
        );
        while self.pending_pairs.len() > 6 {
            self.pending_pairs.pop();
        }
        Ok(pair_id)
    }

    pub fn approve_pending_pair(&mut self, pair_id: &str, salt: u64) -> Option<String> {
        let p = self.pending_pairs.iter_mut().find(|x| x.id == pair_id && x.status == 0)?;
        p.status = 1;
        let dev_name = p.device_name.clone();
        let peer_ip = p.peer_ip.clone();
        let ua_hash = p.ua_hash.clone();
        let tok = p.token.clone();

        self.paired_devices.retain(|d| !(d.name == dev_name && d.peer_ip == peer_ip));
        self.paired_devices.insert(
            0,
            PairedPhone {
                token: tok,
                name: dev_name.clone(),
                peer_ip,
                ua_hash,
                connected_epoch: now_epoch(),
            },
        );
        while self.paired_devices.len() > 8 {
            self.paired_devices.pop();
        }
        // Burn used PIN immediately while keeping already-paired devices connected
        self.pin_code = Self::generate_pin(salt);
        self.pin_created_epoch = now_epoch();
        Some(dev_name)
    }

    pub fn deny_pending_pair(&mut self, pair_id: &str) {
        if let Some(p) = self.pending_pairs.iter_mut().find(|x| x.id == pair_id) {
            p.status = 2;
            p.token.clear();
        }
    }

    /// Returns `(status, optional_one_time_token)`: `0 = pending, 1 = approved, 2 = denied`.
    pub fn take_pair_status(&mut self, pair_id: &str, peer_ip: &str, ua_hash: &str) -> (u8, Option<String>) {
        let now_ep = now_epoch();
        let Some(pos) = self.pending_pairs.iter().position(|p| p.id == pair_id) else {
            return (2, None);
        };
        let p = &mut self.pending_pairs[pos];
        if p.peer_ip != peer_ip || p.ua_hash != ua_hash || now_ep.saturating_sub(p.requested_epoch) > 90 {
            self.pending_pairs.remove(pos);
            return (2, None);
        }
        match p.status {
            1 => {
                let tok = std::mem::take(&mut p.token);
                self.pending_pairs.remove(pos);
                (1, if tok.is_empty() { None } else { Some(tok) })
            }
            2 => {
                self.pending_pairs.remove(pos);
                (2, None)
            }
            _ => (0, None),
        }
    }

    pub fn validate_token_for(&self, tok: &str, peer_ip: &str, ua_hash: &str) -> bool {
        if tok.len() != 64 {
            return false;
        }
        let now = now_epoch();
        self.paired_devices.iter().any(|d| {
            now.saturating_sub(d.connected_epoch) <= Self::SESSION_TTL_SECS
                && d.peer_ip == peer_ip
                && d.ua_hash == ua_hash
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

    // Audio & call timer
    pub call_active_secs: u32,
    pub audio_sessions_scroll: usize,
    pub audio_dropdown: AudioDropdown,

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
            audio_sessions_scroll: 0,
            audio_dropdown: AudioDropdown::None,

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
                pin_created_epoch: now_epoch(),
                paired_devices: Vec::new(),
                pending_pairs: Vec::new(),
                auth_failures: Vec::new(),
                auth_failures_by_ip: HashMap::new(),
                fail_streaks: HashMap::new(),
                lockout_until: HashMap::new(),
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
        if matches!(kind, HudKind::DownloadDone | HudKind::Reminder | HudKind::TimerDone) {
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
        let app_s = app.into();
        let title_s = title.into();
        let body_s = body.into();
        let now_ep = now_epoch();
        if let Some(existing) = self.notices.iter_mut().take(12).find(|n| {
            n.app.eq_ignore_ascii_case(&app_s)
                && n.title == title_s
                && n.body == body_s
                && now_ep.saturating_sub(n.timestamp_secs) < 120
        }) {
            existing.timestamp_secs = now_ep;
            existing.unread = true;
            if existing.icon_rgba.is_none() && icon_rgba.is_some() {
                existing.icon_rgba = icon_rgba;
            }
            self.mark_dirty(DIRTY_ISLAND | DIRTY_TASKBAR);
            return;
        }
        self.hud_seq += 1;
        self.notices.push_front(NoticeItem {
            id: self.hud_seq,
            app: app_s,
            title: title_s,
            body: body_s,
            timestamp_secs: now_ep,
            accent,
            icon_rgba,
            action_path,
            unread: true,
        });
        while self.notices.len() > 60 {
            self.notices.pop_back();
        }
        self.mark_dirty(DIRTY_ISLAND | DIRTY_TASKBAR);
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
