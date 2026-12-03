use crate::core::state::{notify_ui_wakeup, SharedState};
use crate::core::theme::Rgba;
use crate::integrations::network_feeds::http_get;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{Buffer, InputStreamOptions};

#[derive(Debug, Clone, Copy)]
pub enum MediaCmd {
    TogglePlayPause,
    Next,
    Previous,
    SeekSeconds(f64),
}

static MEDIA_CMD_TX: OnceLock<Sender<MediaCmd>> = OnceLock::new();

pub fn send_media_command(cmd: MediaCmd) {
    if let Some(tx) = MEDIA_CMD_TX.get() {
        let _ = tx.send(cmd);
    }
}

/// Spawns real Windows WinRT GSMTC media listener + LRCLIB synced lyrics engine
pub fn spawn_media_integration(state: SharedState) {
    let (tx, rx): (Sender<MediaCmd>, Receiver<MediaCmd>) = mpsc::channel();
    let _ = MEDIA_CMD_TX.set(tx);

    thread::Builder::new()
        .name("np-gsmtc-media".into())
        .spawn(move || {
            let mut last_lyrics_key = String::new();
            let mut last_thumb_key = String::new();
            let mut last_gsmtc_pos = -1.0f64;
            let mut last_playing = false;
            let mut last_track_key = String::new();
            // Acquire GSMTC SessionManager ONCE (avoids per-poll WinRT activation overhead!)
            let mut mgr_opt = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .ok()
                .and_then(|op| op.get().ok());

            loop {
                if mgr_opt.is_none() {
                    mgr_opt = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                        .ok()
                        .and_then(|op| op.get().ok());
                }

                // Drain any pending transport commands immediately (waking up in <= 40ms via recv_timeout!)
                let mut had_cmd = false;
                while let Ok(cmd) = rx.try_recv() {
                    had_cmd = true;
                    if let Some(mgr) = mgr_opt.as_ref() {
                        if let Ok(session) = mgr.GetCurrentSession() {
                            match cmd {
                                MediaCmd::TogglePlayPause => {
                                    let _ = session.TryTogglePlayPauseAsync().and_then(|o| o.get());
                                }
                                MediaCmd::Next => {
                                    let _ = session.TrySkipNextAsync().and_then(|o| o.get());
                                }
                                MediaCmd::Previous => {
                                    let _ = session.TrySkipPreviousAsync().and_then(|o| o.get());
                                }
                                MediaCmd::SeekSeconds(sec) => {
                                    let ticks = (sec.max(0.0) * 10_000_000.0) as i64;
                                    let _ = session.TryChangePlaybackPositionAsync(ticks).and_then(|o| o.get());
                                    if let Ok(mut st) = state.write() {
                                        st.media.position_sec = sec.max(0.0);
                                        st.media.position_updated_at = Instant::now();
                                        st.needs_redraw = true;
                                    }
                                    last_gsmtc_pos = sec.max(0.0);
                                    notify_ui_wakeup();
                                }
                            }
                        }
                    }
                }
                let _ = had_cmd;

                // Poll active Windows GSMTC session using cached manager
                if let Some(mgr) = mgr_opt.as_ref() {
                    if let Ok(session) = mgr.GetCurrentSession() {
                            let app_id = session.SourceAppUserModelId().map(|s| s.to_string_lossy()).unwrap_or_default();
                            let friendly = friendly_app_name(&app_id);
                            let allowed = state
                                .read()
                                .map(|st| match st.settings.media_source_mode.as_str() {
                                    "only" if !st.settings.media_source_apps.is_empty() => st
                                        .settings
                                        .media_source_apps
                                        .iter()
                                        .any(|a| friendly.to_ascii_lowercase().contains(&a.to_ascii_lowercase()) || app_id.to_ascii_lowercase().contains(&a.to_ascii_lowercase())),
                                    "except" => !st
                                        .settings
                                        .media_source_apps
                                        .iter()
                                        .any(|a| friendly.to_ascii_lowercase().contains(&a.to_ascii_lowercase()) || app_id.to_ascii_lowercase().contains(&a.to_ascii_lowercase())),
                                    _ => true,
                                })
                                .unwrap_or(true);
                            if !allowed {
                                thread::sleep(Duration::from_millis(750));
                                continue;
                            }
                            let playback_playing = session
                                .GetPlaybackInfo()
                                .and_then(|i| i.PlaybackStatus())
                                .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                                .unwrap_or(false);

                            let (mut pos_s, mut dur_s) = (0.0f64, 1.0f64);
                            if let Ok(tl) = session.GetTimelineProperties() {
                                if let Ok(p) = tl.Position() {
                                    pos_s = (p.Duration as f64 / 10_000_000.0).max(0.0);
                                }
                                if let Ok(end) = tl.EndTime() {
                                    dur_s = (end.Duration as f64 / 10_000_000.0).max(1.0);
                                }
                            }

                            if let Ok(props_op) = session.TryGetMediaPropertiesAsync() {
                                if let Ok(props) = props_op.get() {
                                    let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
                                    let artist = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
                                    let album = props.AlbumTitle().map(|s| s.to_string_lossy()).unwrap_or_default();

                                    if !title.is_empty() {
                                        let key = format!("{}|{}|{}", title, artist, album);
                                        let mut new_thumb = None;
                                        let mut new_accent = None;

                                        if key != last_thumb_key {
                                            last_thumb_key = key.clone();
                                            if let Ok(thumb_ref) = props.Thumbnail() {
                                                if let Ok(stream_op) = thumb_ref.OpenReadAsync() {
                                                    if let Ok(stream) = stream_op.get() {
                                                        if let Ok(sz) = stream.Size() {
                                                            let cap = (sz as u32).min(2 * 1024 * 1024);
                                                            if let Ok(buf) = Buffer::Create(cap) {
                                                                if stream.ReadAsync(&buf, cap, InputStreamOptions::None).and_then(|o| o.get()).is_ok() {
                                                                    if let Some((w, h, rgba, avg)) = decode_png_or_color(&buf) {
                                                                        new_thumb = Some((w, h, rgba));
                                                                        new_accent = Some(avg);
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            if new_accent.is_none() {
                                                // Derive pleasing deterministic hue from track title when non-PNG thumbnail
                                                new_accent = Some(hash_color(&key));
                                            }
                                        }

                                        // Optional LRCLIB synced lyrics lookup (exact WinDock integration!)
                                        let show_lyrics = state.read().map(|s| s.settings.show_lyrics).unwrap_or(false);
                                        let mut fetched_lyrics: Option<Vec<(f64, String)>> = None;
                                        if show_lyrics && key != last_lyrics_key {
                                            last_lyrics_key = key.clone();
                                            fetched_lyrics = fetch_lrclib_lyrics(&title, &artist);
                                        }

                                        if let Ok(mut st) = state.write() {
                                            let track_changed = key != last_track_key;
                                            let play_changed = playback_playing != last_playing;
                                            let gsmtc_pos_moved = (pos_s - last_gsmtc_pos).abs() > 0.05;
                                            let cur_smooth = st.media.smooth_position_sec();

                                            st.media.active = true;
                                            st.media.is_playing = playback_playing;
                                            st.media.title = title;
                                            st.media.artist = if artist.is_empty() { friendly_app_name(&app_id) } else { artist };
                                            st.media.album = album;
                                            st.media.source_app = friendly_app_name(&app_id);
                                            st.media.duration_sec = dur_s;

                                            // CRITICAL for silky-smooth 60 FPS progress bar:
                                            // Windows GSMTC freezes Position() between seeks/track starts - only resync when
                                            // track changes, play state changes, or GSMTC actually reports a new timestamp!
                                            if track_changed {
                                                st.media.position_sec = pos_s;
                                                st.media.position_updated_at = Instant::now();
                                            } else if play_changed {
                                                if playback_playing {
                                                    st.media.position_sec = if gsmtc_pos_moved { pos_s } else { cur_smooth };
                                                } else {
                                                    st.media.position_sec = if gsmtc_pos_moved { pos_s } else { cur_smooth };
                                                }
                                                st.media.position_updated_at = Instant::now();
                                            } else if gsmtc_pos_moved {
                                                // If GSMTC moved ahead or seeked (> 1.2s drift), snap smoothly
                                                if (pos_s - cur_smooth).abs() > 1.2 || !playback_playing {
                                                    st.media.position_sec = pos_s;
                                                    st.media.position_updated_at = Instant::now();
                                                }
                                            }

                                            last_track_key = key;
                                            last_playing = playback_playing;
                                            last_gsmtc_pos = pos_s;

                                            if let Some(t) = new_thumb {
                                                st.media.thumbnail_rgba = Some(t);
                                            }
                                            if let Some(ac) = new_accent {
                                                st.media.album_color = ac;
                                            }
                                            if let Some(lyr) = fetched_lyrics {
                                                st.media.synced_lyrics = lyr;
                                            }
                                            if !st.media.synced_lyrics.is_empty() {
                                                let eff_pos = st.media.smooth_position_sec();
                                                let line = st
                                                    .media
                                                    .synced_lyrics
                                                    .iter()
                                                    .rev()
                                                    .find(|(ts, _)| *ts <= eff_pos + 0.35)
                                                    .map(|(_, l)| l.clone())
                                                    .unwrap_or_default();
                                                st.media.lyrics_line = line;
                                            }
                                            if playback_playing || track_changed || play_changed {
                                                st.needs_redraw = true;
                                            }
                                        }
                                        if playback_playing {
                                            notify_ui_wakeup();
                                        }
                                    }
                                }
                            }
                        } else if let Ok(mut st) = state.write() {
                            if st.media.active {
                                st.media.active = false;
                                st.media.is_playing = false;
                                st.needs_redraw = true;
                                notify_ui_wakeup();
                            }
                        }
                }

                // Wait on command channel so Play/Pause/Next/Seek commands execute in <1ms instead of waiting 750ms!
                if let Ok(cmd) = rx.recv_timeout(Duration::from_millis(500)) {
                    if let Some(mgr) = mgr_opt.as_ref() {
                        if let Ok(session) = mgr.GetCurrentSession() {
                            match cmd {
                                MediaCmd::TogglePlayPause => {
                                    let _ = session.TryTogglePlayPauseAsync().and_then(|o| o.get());
                                }
                                MediaCmd::Next => {
                                    let _ = session.TrySkipNextAsync().and_then(|o| o.get());
                                }
                                MediaCmd::Previous => {
                                    let _ = session.TrySkipPreviousAsync().and_then(|o| o.get());
                                }
                                MediaCmd::SeekSeconds(sec) => {
                                    let ticks = (sec.max(0.0) * 10_000_000.0) as i64;
                                    let _ = session.TryChangePlaybackPositionAsync(ticks).and_then(|o| o.get());
                                    if let Ok(mut st) = state.write() {
                                        st.media.position_sec = sec.max(0.0);
                                        st.media.position_updated_at = Instant::now();
                                        st.needs_redraw = true;
                                    }
                                    last_gsmtc_pos = sec.max(0.0);
                                    notify_ui_wakeup();
                                }
                            }
                        }
                    }
                }
            }
        })
        .ok();
}

fn friendly_app_name(aumid: &str) -> String {
    let low = aumid.to_lowercase();
    if low.contains("spotify") { return "Spotify".into(); }
    if low.contains("chrome") { return "Chrome".into(); }
    if low.contains("msedge") || low.contains("edge") { return "Edge".into(); }
    if low.contains("firefox") { return "Firefox".into(); }
    if low.contains("applemusic") { return "Apple Music".into(); }
    if low.contains("vlc") { return "VLC".into(); }
    aumid.rsplit('!').next().unwrap_or(aumid).trim_end_matches(".exe").to_string()
}

fn hash_color(s: &str) -> Rgba {
    let mut h: u32 = 2166136261;
    for b in s.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    const PALETTE: [u32; 8] = [0x0a84ff, 0xbf5af2, 0xff375f, 0xff9f0a, 0x30d158, 0x64d2ff, 0xff8fb1, 0xc3a6ff];
    Rgba::hex(PALETTE[(h as usize) % PALETTE.len()])
}

/// Decodes ANY Windows-supported album thumbnail (JPEG, PNG, WebP, GIF, BMP) natively via WIC!
fn decode_png_or_color(buf: &Buffer) -> Option<(u32, u32, Vec<u8>, Rgba)> {
    use windows::Storage::Streams::DataReader;
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    let len = buf.Length().ok()? as usize;
    if len < 16 {
        return None;
    }
    let reader = DataReader::FromBuffer(buf).ok()?;
    let mut bytes = vec![0u8; len];
    reader.ReadBytes(&mut bytes).ok()?;

    // Decode universally via Windows Imaging Component (handles Spotify/Chrome/Edge JPEG, PNG, WebP!)
    let decoded = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(&bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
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
        let stride = w * 4;
        let mut rgba = vec![0u8; (stride * h) as usize];
        conv.CopyPixels(std::ptr::null(), stride, &mut rgba).ok()?;
        Some((w, h, rgba))
    };

    let (w, h, rgba) = decoded?;

    // Extract vibrant dominant album color (prefer saturated pixels over muddy grey/black borders)
    let (mut sr, mut sg, mut sb, mut sw) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for px in rgba.chunks_exact(4).step_by(13) {
        let (r, g, b) = (px[0] as f64, px[1] as f64, px[2] as f64);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let sat = if mx > 1.0 { (mx - mn) / mx } else { 0.0 };
        let lum = (r + g + b) / 3.0;
        let weight = if lum < 24.0 || lum > 240.0 { 0.1 } else { 0.35 + sat * 2.5 };
        sr += r * weight;
        sg += g * weight;
        sb += b * weight;
        sw += weight;
    }
    let avg = if sw > 0.1 {
        Rgba::rgb(
            (sr / sw).clamp(0.0, 255.0) as u8,
            (sg / sw).clamp(0.0, 255.0) as u8,
            (sb / sw).clamp(0.0, 255.0) as u8,
        )
    } else {
        Rgba::hex(0x0a84ff)
    };
    Some((w, h, rgba, avg))
}

/// Probes real image dimensions (`W×H`) for PNG, JPEG, WebP, GIF, BMP, TIFF via native WIC!
pub fn probe_image_dimensions_wic(path: &std::path::Path) -> Option<String> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, IWICImagingFactory, WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "ico") {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() == 0 || meta.len() > 32 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(&bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if w > 0 && h > 0 {
            Some(format!("{}×{}", w, h))
        } else {
            None
        }
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn fetch_lrclib_lyrics(title: &str, artist: &str) -> Option<Vec<(f64, String)>> {
    let path = format!(
        "/api/get?track_name={}&artist_name={}",
        url_encode(title),
        url_encode(artist)
    );
    let body = http_get("lrclib.net", 443, &path, true)?;
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    let synced = v.get("syncedLyrics").and_then(|x| x.as_str())?;
    let mut lines = Vec::new();
    for raw in synced.lines() {
        if let Some(rest) = raw.strip_prefix('[') {
            if let Some((ts_part, text)) = rest.split_once(']') {
                if let Some((m, s)) = ts_part.split_once(':') {
                    if let (Ok(mm), Ok(ss)) = (m.parse::<f64>(), s.parse::<f64>()) {
                        let txt = text.trim();
                        if !txt.is_empty() {
                            lines.push((mm * 60.0 + ss, txt.to_string()));
                        }
                    }
                }
            }
        }
    }
    if lines.is_empty() { None } else { Some(lines) }
}
