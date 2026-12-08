use crate::core::state::{notify_ui_wakeup, LyricLine, LyricWord, SharedState, DIRTY_ISLAND};
use crate::core::theme::Rgba;
use crate::integrations::network_feeds::http_get;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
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

fn exec_coalesced_commands(
    session: &GlobalSystemMediaTransportControlsSession,
    cmds: Vec<MediaCmd>,
    state: &SharedState,
    last_gsmtc_pos: &mut f64,
) {
    let mut latest_seek: Option<f64> = None;
    for cmd in cmds {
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
                latest_seek = Some(sec.max(0.0));
            }
        }
    }
    if let Some(sec) = latest_seek {
        let ticks = (sec * 10_000_000.0) as i64;
        let _ = session.TryChangePlaybackPositionAsync(ticks).and_then(|o| o.get());
        if let Ok(mut st) = state.write() {
            st.media.position_sec = sec;
            st.media.position_updated_at = Instant::now();
            st.media.seek_hold_until = Some(Instant::now() + Duration::from_millis(1400));
            st.mark_dirty(DIRTY_ISLAND);
        }
        *last_gsmtc_pos = sec;
        notify_ui_wakeup();
    }
}

/// Spawns real Windows WinRT GSMTC media listener + non-blocking LRCLIB synced lyrics engine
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

                // Drain & coalesce queued transport commands immediately
                let mut pending = Vec::new();
                while let Ok(cmd) = rx.try_recv() {
                    pending.push(cmd);
                }
                if !pending.is_empty() {
                    if let Some(mgr) = mgr_opt.as_ref() {
                        if let Ok(session) = mgr.GetCurrentSession() {
                            exec_coalesced_commands(&session, pending, &state, &mut last_gsmtc_pos);
                        }
                    }
                }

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

                                        let show_lyrics = state.read().map(|s| s.settings.show_lyrics).unwrap_or(false);
                                        if !show_lyrics {
                                            last_lyrics_key.clear();
                                        }
                                        let spawn_lyrics_for = if show_lyrics && key != last_lyrics_key {
                                            last_lyrics_key = key.clone();
                                            Some((key.clone(), title.clone(), artist.clone(), friendly.clone(), dur_s))
                                        } else {
                                            None
                                        };

                                        if let Ok(mut st) = state.write() {
                                            let track_changed = key != last_track_key;
                                            let play_changed = playback_playing != last_playing;
                                            let gsmtc_pos_moved = (pos_s - last_gsmtc_pos).abs() > 0.05;
                                            let cur_smooth = st.media.smooth_position_sec();
                                            let dragging_or_held = st.media.seek_drag_ratio.is_some()
                                                || st.media.seek_hold_until.map(|t| Instant::now() < t).unwrap_or(false);

                                            st.media.active = true;
                                            st.media.is_playing = playback_playing;
                                            st.media.title = title;
                                            st.media.artist = if artist.is_empty() { friendly.clone() } else { artist };
                                            st.media.album = album;
                                            st.media.source_app = friendly;
                                            st.media.duration_sec = dur_s;

                                            // CRITICAL for silky-smooth 60-120 FPS progress bar & zero-jitter dragging:
                                            // Respect active scrub drag and post-seek grace window so stale GSMTC frames never yank the thumb!
                                            if track_changed {
                                                st.media.seek_drag_ratio = None;
                                                st.media.seek_hold_until = None;
                                                st.media.position_sec = pos_s;
                                                st.media.position_updated_at = Instant::now();
                                            } else if !dragging_or_held {
                                                if play_changed {
                                                    st.media.position_sec = if gsmtc_pos_moved { pos_s } else { cur_smooth };
                                                    st.media.position_updated_at = Instant::now();
                                                } else if gsmtc_pos_moved {
                                                    if (pos_s - cur_smooth).abs() > 1.2 || !playback_playing {
                                                        st.media.position_sec = pos_s;
                                                        st.media.position_updated_at = Instant::now();
                                                    }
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
                                            if spawn_lyrics_for.is_some() {
                                                st.media.synced_lyrics.clear();
                                                st.media.lyrics_line.clear();
                                                st.media.lyrics_loading = true;
                                                st.media.lyrics_track_key = last_track_key.clone();
                                            }
                                            if !st.media.synced_lyrics.is_empty() {
                                                let eff_pos = st.media.effective_position_sec();
                                                let line = st
                                                    .media
                                                    .active_lyric_index(eff_pos)
                                                    .and_then(|i| st.media.synced_lyrics.get(i))
                                                    .map(|l| l.text.clone())
                                                    .unwrap_or_default();
                                                st.media.lyrics_line = line;
                                            }
                                            if playback_playing || track_changed || play_changed || spawn_lyrics_for.is_some() {
                                                st.mark_dirty(DIRTY_ISLAND);
                                            }
                                        }

                                        if let Some((f_key, f_title, f_artist, f_app, f_dur)) = spawn_lyrics_for {
                                            let st_clone = state.clone();
                                            thread::Builder::new()
                                                .name("wd-lyrics-fetch".into())
                                                .spawn(move || {
                                                    let lines = fetch_lrclib_lyrics(&f_title, &f_artist, &f_app, f_dur)
                                                        .unwrap_or_default();
                                                    if let Ok(mut st) = st_clone.write() {
                                                        if st.media.lyrics_track_key == f_key {
                                                            st.media.synced_lyrics = lines;
                                                            st.media.lyrics_loading = false;
                                                            let eff_pos = st.media.effective_position_sec();
                                                            st.media.lyrics_line = st
                                                                .media
                                                                .active_lyric_index(eff_pos)
                                                                .and_then(|i| st.media.synced_lyrics.get(i))
                                                                .map(|l| l.text.clone())
                                                                .unwrap_or_default();
                                                            st.mark_dirty(DIRTY_ISLAND);
                                                            notify_ui_wakeup();
                                                        }
                                                    }
                                                })
                                                .ok();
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
                                st.media.synced_lyrics.clear();
                                st.media.lyrics_line.clear();
                                st.media.lyrics_loading = false;
                                st.media.lyrics_track_key.clear();
                                last_lyrics_key.clear();
                                st.mark_dirty(DIRTY_ISLAND);
                                notify_ui_wakeup();
                            }
                        }
                }

                // Wait on command channel so Play/Pause/Next/Seek commands execute in <1ms instead of waiting 500ms!
                if let Ok(first) = rx.recv_timeout(Duration::from_millis(500)) {
                    let mut batch = vec![first];
                    while let Ok(more) = rx.try_recv() {
                        batch.push(more);
                    }
                    if let Some(mgr) = mgr_opt.as_ref() {
                        if let Ok(session) = mgr.GetCurrentSession() {
                            exec_coalesced_commands(&session, batch, &state, &mut last_gsmtc_pos);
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

fn parse_lrc_ts(s: &str) -> Option<f64> {
    let (m, sec_part) = s.trim().split_once(':')?;
    let mm: f64 = m.trim().parse().ok()?;
    let ss: f64 = sec_part.trim().parse().ok()?;
    if mm >= 0.0 && ss >= 0.0 {
        Some(mm * 60.0 + ss)
    } else {
        None
    }
}

fn tokenize_for_timing(segment: &str) -> Vec<String> {
    let trimmed = segment.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let words: Vec<String> = trimmed
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    if words.len() > 1 {
        return words;
    }
    // Single token without spaces: if CJK or long non-ASCII text, split per character for smooth sweep
    if trimmed.chars().count() > 6 && trimmed.chars().any(|c| (c as u32) >= 0x3000) {
        return trimmed
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_string())
            .collect();
    }
    words
}

fn word_timing_weight(w: &str) -> f64 {
    let chars = w.chars().count().max(1) as f64;
    let punct = match w.chars().last() {
        Some(',' | ';' | ':') => 1.5,
        Some('.' | '!' | '?' | '~') => 2.5,
        _ => 0.0,
    };
    chars + punct
}

fn synthesize_words_for_span(segment: &str, start_sec: f64, end_sec: f64) -> Vec<LyricWord> {
    let tokens = tokenize_for_timing(segment);
    if tokens.is_empty() {
        return Vec::new();
    }
    let span = (end_sec - start_sec).max(0.25);
    let weights: Vec<f64> = tokens.iter().map(|t| word_timing_weight(t)).collect();
    let total_w: f64 = weights.iter().sum::<f64>().max(1.0);
    let mut out = Vec::with_capacity(tokens.len());
    let mut acc = 0.0;
    for (tok, w) in tokens.into_iter().zip(weights) {
        let ws = start_sec + span * (acc / total_w);
        acc += w;
        let we = start_sec + span * (acc / total_w);
        out.push(LyricWord {
            start_sec: ws,
            end_sec: we.max(ws + 0.05),
            text: tok,
        });
    }
    out
}

/// Parses inline Enhanced LRC tags like `<00:12.00>Hello <00:12.45>world`, returning None if absent.
fn parse_inline_word_tags(raw_text: &str, line_start: f64, line_end: f64) -> Option<(String, Vec<LyricWord>)> {
    if !raw_text.contains('<') {
        return None;
    }
    let mut chunks: Vec<(f64, String)> = Vec::new();
    let mut rest = raw_text;
    let mut cur_ts = line_start;
    let mut found_tag = false;
    let mut distinct_timestamps = 0usize;
    let mut last_tag_ts: Option<f64> = None;

    while let Some(open) = rest.find('<') {
        let before = &rest[..open];
        if !before.trim().is_empty() {
            chunks.push((cur_ts, before.to_string()));
        }
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('>') {
            let tag_str = &after_open[..close];
            if let Some(ts) = parse_lrc_ts(tag_str) {
                cur_ts = ts;
                found_tag = true;
                if last_tag_ts.map(|p| (ts - p).abs() > 0.005).unwrap_or(true) {
                    distinct_timestamps += 1;
                    last_tag_ts = Some(ts);
                }
                rest = &after_open[close + 1..];
                continue;
            }
        }
        // Not a valid timestamp tag; append literal '<' and advance
        chunks.push((cur_ts, "<".to_string()));
        rest = after_open;
    }
    if !rest.trim().is_empty() {
        chunks.push((cur_ts, rest.to_string()));
    }
    if !found_tag || chunks.is_empty() {
        return None;
    }

    let mut words: Vec<LyricWord> = Vec::new();
    let mut display_parts: Vec<String> = Vec::new();
    for i in 0..chunks.len() {
        let (ts, ref seg) = chunks[i];
        let next_ts = chunks
            .get(i + 1)
            .map(|c| c.0)
            .unwrap_or(line_end)
            .max(ts + 0.08);
        let tokens = tokenize_for_timing(seg);
        if tokens.is_empty() {
            continue;
        }
        for tok in &tokens {
            display_parts.push(tok.clone());
        }
        words.extend(synthesize_words_for_span(seg, ts, next_ts));
    }
    let total_tokens = display_parts.len();
    let genuinely_word_synced = if total_tokens <= 1 {
        total_tokens == 1 && distinct_timestamps >= 1
    } else {
        distinct_timestamps >= 2 && chunks.len() >= 2 && distinct_timestamps * 2 >= total_tokens
    };
    if words.is_empty() || !genuinely_word_synced {
        return None;
    }
    Some((display_parts.join(" "), words))
}

fn strip_inline_lrc_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(close) = after.find('>') {
            if parse_lrc_ts(&after[..close]).is_some() {
                rest = &after[close + 1..];
                continue;
            }
        }
        out.push('<');
        rest = after;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parses standard LRC (`[mm:ss.xx]`), multi-timestamp LRC, and Enhanced word-by-word LRC (`<mm:ss.xx>`)
/// into sorted `LyricLine`s with guaranteed monotonic word timings for silky-smooth karaoke highlighting.
pub fn parse_lrc_lyrics(synced: &str, duration_sec: f64) -> Vec<LyricLine> {
    let mut raw_entries: Vec<(f64, String)> = Vec::new();
    for raw_line in synced.lines() {
        let mut s = raw_line.trim();
        let mut timestamps: Vec<f64> = Vec::new();
        while let Some(after) = s.strip_prefix('[') {
            let Some((tag, rem)) = after.split_once(']') else { break };
            if let Some(ts) = parse_lrc_ts(tag) {
                timestamps.push(ts);
            }
            s = rem.trim_start();
        }
        if timestamps.is_empty() {
            continue;
        }
        let body = s.trim();
        if body.is_empty() {
            continue;
        }
        for ts in timestamps {
            raw_entries.push((ts, body.to_string()));
        }
    }

    raw_entries.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut lines = Vec::with_capacity(raw_entries.len());
    for i in 0..raw_entries.len() {
        let start_sec = raw_entries[i].0;
        let next_start = raw_entries
            .get(i + 1)
            .map(|n| n.0)
            .unwrap_or_else(|| duration_sec.max(start_sec + 6.0));
        let end_sec = next_start
            .min(start_sec + 8.0)
            .max(start_sec + 0.4);
        let raw_text = raw_entries[i].1.as_str();

        if let Some((clean_text, words)) = parse_inline_word_tags(raw_text, start_sec, end_sec) {
            lines.push(LyricLine {
                start_sec,
                end_sec,
                text: clean_text,
                words,
                is_word_synced: true,
            });
        } else {
            let cleaned_raw = strip_inline_lrc_tags(raw_text);
            let active_span = (end_sec - start_sec).min(6.5).max(0.35);
            let words = synthesize_words_for_span(&cleaned_raw, start_sec, start_sec + active_span);
            let clean_text = if words.is_empty() {
                cleaned_raw
            } else {
                words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
            };
            lines.push(LyricLine {
                start_sec,
                end_sec,
                text: clean_text,
                words,
                is_word_synced: false,
            });
        }
    }
    lines
}

/// Distributes plain (unsynced) lyrics evenly across the track duration as a smooth fallback.
pub fn distribute_plain_lyrics(plain: &str, duration_sec: f64) -> Vec<LyricLine> {
    let raw_lines: Vec<String> = plain
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect();
    if raw_lines.is_empty() {
        return Vec::new();
    }
    let eff_dur = duration_sec.max(12.0);
    let start_pad = (eff_dur * 0.04).clamp(1.5, 6.0);
    let end_pad = (eff_dur * 0.05).clamp(2.0, 8.0);
    let usable = (eff_dur - start_pad - end_pad).max(raw_lines.len() as f64 * 1.5);
    let step = usable / raw_lines.len() as f64;

    raw_lines
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let start_sec = start_pad + i as f64 * step;
            let end_sec = (start_sec + step).max(start_sec + 0.5);
            let active_span = (end_sec - start_sec).min(6.5).max(0.4);
            let words = synthesize_words_for_span(&text, start_sec, start_sec + active_span);
            LyricLine {
                start_sec,
                end_sec,
                text,
                words,
                is_word_synced: false,
            }
        })
        .collect()
}

fn clean_track_title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut paren_depth = 0usize;
    let mut brack_depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' if paren_depth > 0 => paren_depth -= 1,
            '[' => brack_depth += 1,
            ']' if brack_depth > 0 => brack_depth -= 1,
            _ if paren_depth == 0 && brack_depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fetch_lrclib_lyrics(title: &str, artist: &str, source_app: &str, duration_sec: f64) -> Option<Vec<LyricLine>> {
    // When browser media (YouTube/Chrome/Edge) reports "Artist - Song", split cleanly
    let is_browser_artist = artist.is_empty()
        || artist.eq_ignore_ascii_case(source_app)
        || matches!(artist.to_ascii_lowercase().as_str(), "chrome" | "edge" | "firefox" | "brave" | "vlc");
    let (eff_title, eff_artist) = if is_browser_artist {
        if let Some((a, t)) = title.split_once(" - ") {
            (t.trim(), a.trim())
        } else {
            (title, artist)
        }
    } else {
        (title, artist)
    };

    let dur_q = if duration_sec > 10.0 {
        format!("&duration={}", duration_sec.round() as u64)
    } else {
        String::new()
    };

    let mut plain_fallback: Option<String> = None;

    // 1. Direct `/api/get` lookup
    let direct_path = format!(
        "/api/get?track_name={}&artist_name={}{}",
        url_encode(eff_title),
        url_encode(eff_artist),
        dur_q
    );
    if let Some(body) = http_get("lrclib.net", 443, &direct_path, true) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
            if let Some(synced) = v.get("syncedLyrics").and_then(|x| x.as_str()) {
                let parsed = parse_lrc_lyrics(synced, duration_sec);
                if !parsed.is_empty() {
                    return Some(parsed);
                }
            }
            if let Some(plain) = v.get("plainLyrics").and_then(|x| x.as_str()) {
                if !plain.trim().is_empty() {
                    plain_fallback = Some(plain.to_string());
                }
            }
        }
    }

    // 2. Fallback `/api/search` using cleaned track title + artist
    let clean_t = clean_track_title(eff_title);
    let q = if eff_artist.is_empty() || is_browser_artist {
        clean_t
    } else {
        format!("{} {}", eff_artist, clean_t)
    };
    if !q.trim().is_empty() {
        let search_path = format!("/api/search?q={}", url_encode(&q));
        if let Some(body) = http_get("lrclib.net", 443, &search_path, true) {
            if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&body) {
                let best_synced = arr
                    .iter()
                    .filter_map(|item| {
                        let synced = item.get("syncedLyrics").and_then(|x| x.as_str())?;
                        if synced.trim().is_empty() {
                            return None;
                        }
                        let d = item.get("duration").and_then(|x| x.as_f64()).unwrap_or(duration_sec);
                        Some(((d - duration_sec).abs(), synced))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));

                if let Some((_, synced)) = best_synced {
                    let parsed = parse_lrc_lyrics(synced, duration_sec);
                    if !parsed.is_empty() {
                        return Some(parsed);
                    }
                }
                if plain_fallback.is_none() {
                    plain_fallback = arr
                        .iter()
                        .filter_map(|item| item.get("plainLyrics").and_then(|x| x.as_str()))
                        .find(|p| !p.trim().is_empty())
                        .map(|s| s.to_string());
                }
            }
        }
    }

    plain_fallback.and_then(|p| {
        let parsed = distribute_plain_lyrics(&p, duration_sec);
        if parsed.is_empty() { None } else { Some(parsed) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_enhanced_word_synced_lrc() {
        let lrc = "[00:10.00]<00:10.00>I <00:10.30>look <00:10.75>around\n[00:13.00]Sin City's cold";
        let lines = parse_lrc_lyrics(lrc, 200.0);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].is_word_synced);
        assert_eq!(lines[0].text, "I look around");
        assert_eq!(lines[0].words.len(), 3);
        assert!((lines[0].words[0].start_sec - 10.0).abs() < 0.01);
        assert!((lines[0].words[1].start_sec - 10.30).abs() < 0.01);
        assert!((lines[0].words[2].start_sec - 10.75).abs() < 0.01);
        assert!(!lines[1].is_word_synced);
        assert_eq!(lines[1].words.len(), 3);
    }

    #[test]
    fn synthesizes_monotonic_words_for_sentence_lrc() {
        let lrc = "[00:12.00]Waiting in the neon light\n[00:16.00]Next line";
        let lines = parse_lrc_lyrics(lrc, 180.0);
        assert_eq!(lines.len(), 2);
        assert!(!lines[0].is_word_synced);
        assert_eq!(lines[0].words.len(), 5);
        for w in lines[0].words.windows(2) {
            assert!(w[0].start_sec < w[1].start_sec);
            assert!(w[0].end_sec <= w[1].start_sec + 0.001);
        }
        assert!(lines[0].words.last().unwrap().end_sec <= 16.01);
    }

    #[test]
    fn expands_and_sorts_multi_timestamp_lines() {
        let lrc = "[00:45.00][00:15.50]Repeated chorus\n[00:05.00]Verse one";
        let lines = parse_lrc_lyrics(lrc, 120.0);
        assert_eq!(lines.len(), 3);
        assert!((lines[0].start_sec - 5.0).abs() < 0.01);
        assert!((lines[1].start_sec - 15.5).abs() < 0.01);
        assert!((lines[2].start_sec - 45.0).abs() < 0.01);
    }

    #[test]
    fn distributes_plain_lyrics_across_duration() {
        let plain = "First line\n\nSecond line\nThird line";
        let lines = distribute_plain_lyrics(plain, 60.0);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].start_sec < lines[1].start_sec);
        assert!(lines[1].start_sec < lines[2].start_sec);
        assert!(lines[2].end_sec <= 60.0);
        assert_eq!(lines[0].words.len(), 2);
    }

    #[test]
    fn rejects_partial_or_single_inline_tag_as_word_synced() {
        let partial = "[00:10.00]<00:10.00>Only one leading tag on this whole sentence";
        let lines = parse_lrc_lyrics(partial, 90.0);
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].is_word_synced);
        assert_eq!(lines[0].text, "Only one leading tag on this whole sentence");

        let real_word = "[00:20.00]<00:20.00>Word1 <00:20.40>Word2 <00:20.90>Word3";
        let lines2 = parse_lrc_lyrics(real_word, 90.0);
        assert_eq!(lines2.len(), 1);
        assert!(lines2[0].is_word_synced);
    }
}
