//! Native Win32 Voice Dictation Engine (`winmm.dll` 16kHz PCM capture + real-time RMS waveform
//! + Whisper / Gemini Audio / offline Windows System.Speech transcription).
//! Supports BOTH:
//!   1. Floating Mic Pill -> types directly into ANY active text field (`send_unicode_text`)
//!   2. Direct AI Agent Voice Dictation -> transcribes into the Notch AI prompt and runs immediately!

use crate::core::config::CardPanel;
use crate::core::state::{notify_ui_wakeup, DictationTarget, HudKind, SharedState};
use crate::core::theme::{COLOR_AMBER, COLOR_GREEN, COLOR_RED};
use crate::integrations::ai_agent::{start_ai_agent_task, winhttp_post_bytes};
use crate::integrations::system::send_unicode_text;
use base64::Engine;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SAMPLE_RATE: u32 = 16_000;
const CHANNELS: u16 = 1;
const BITS_PER_SAMPLE: u16 = 16;
const BLOCK_ALIGN: u16 = CHANNELS * (BITS_PER_SAMPLE / 8);
const AVG_BYTES_PER_SEC: u32 = SAMPLE_RATE * BLOCK_ALIGN as u32;
const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
const WAVE_FORMAT_PCM: u16 = 1;
const WHDR_DONE: u32 = 0x0000_0001;

#[repr(C)]
struct WaveFormatEx {
    w_format_tag: u16,
    n_channels: u16,
    n_samples_per_sec: u32,
    n_avg_bytes_per_sec: u32,
    n_block_align: u16,
    w_bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct WaveHdr {
    lp_data: *mut u8,
    dw_buffer_length: u32,
    dw_bytes_recorded: u32,
    dw_user: usize,
    dw_flags: u32,
    dw_loops: u32,
    lp_next: *mut WaveHdr,
    reserved: usize,
}

#[link(name = "winmm")]
extern "system" {
    fn waveInOpen(
        phwi: *mut isize,
        u_device_id: u32,
        pwfx: *const WaveFormatEx,
        dw_callback: usize,
        dw_instance: usize,
        fdw_open: u32,
    ) -> u32;
    fn waveInPrepareHeader(hwi: isize, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInUnprepareHeader(hwi: isize, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInAddBuffer(hwi: isize, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInStart(hwi: isize) -> u32;
    fn waveInStop(hwi: isize) -> u32;
    fn waveInReset(hwi: isize) -> u32;
    fn waveInClose(hwi: isize) -> u32;
}

static DICT_ACTIVE: AtomicBool = AtomicBool::new(false);
static DICT_STOP_REQ: AtomicBool = AtomicBool::new(false);
static DICT_CANCEL_REQ: AtomicBool = AtomicBool::new(false);

pub fn is_dictation_active() -> bool {
    DICT_ACTIVE.load(Ordering::SeqCst)
}

pub fn stop_dictation() {
    DICT_STOP_REQ.store(true, Ordering::SeqCst);
}

pub fn cancel_dictation(state: Option<&SharedState>) {
    DICT_CANCEL_REQ.store(true, Ordering::SeqCst);
    DICT_STOP_REQ.store(true, Ordering::SeqCst);
    if let Some(st_arc) = state {
        if let Ok(mut st) = st_arc.write() {
            st.dictation.recording = false;
            st.dictation.transcribing = false;
            st.dictation.level = 0.0;
            st.dictation.bars = [0.0; 8];
            st.dictation.status.clear();
            st.needs_redraw = true;
        }
        notify_ui_wakeup();
    }
}

/// Toggles dictation ON (recording) or OFF (stop & transcribe) for the given target.
pub fn toggle_dictation(state: SharedState, target: DictationTarget) {
    if DICT_ACTIVE.load(Ordering::SeqCst) {
        stop_dictation();
        return;
    }
    start_dictation(state, target);
}

pub fn start_dictation(state: SharedState, target: DictationTarget) {
    if DICT_ACTIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    DICT_STOP_REQ.store(false, Ordering::SeqCst);
    DICT_CANCEL_REQ.store(false, Ordering::SeqCst);

    if let Ok(mut st) = state.write() {
        st.dictation.recording = true;
        st.dictation.transcribing = false;
        st.dictation.target = target;
        st.dictation.level = 0.0;
        st.dictation.bars = [0.12; 8];
        st.dictation.started_at = Some(Instant::now());
        st.dictation.status = match target {
            DictationTarget::AiAgent => "Listening for AI prompt…".into(),
            DictationTarget::ActiveInput => "Listening…".into(),
        };
        if target == DictationTarget::AiAgent {
            st.ai_assistant.sub_tab = 0;
            st.ai_assistant.status_line = "Listening… speak now (click mic to finish)".into();
        }
        st.needs_redraw = true;
    }
    notify_ui_wakeup();

    thread::Builder::new()
        .name("np-dictation".into())
        .spawn(move || {
            let pcm_res = capture_pcm_16k(&state);
            if DICT_CANCEL_REQ.load(Ordering::SeqCst) {
                clear_dictation_state(&state, "");
                DICT_ACTIVE.store(false, Ordering::SeqCst);
                return;
            }

            let pcm = match pcm_res {
                Ok(b) if b.len() >= 3200 => b, // >= 0.1s of 16kHz 16-bit mono
                Ok(_) => {
                    finish_dictation_error(&state, target, "Too short: hold or speak a bit longer.");
                    DICT_ACTIVE.store(false, Ordering::SeqCst);
                    return;
                }
                Err(e) => {
                    finish_dictation_error(&state, target, &e);
                    DICT_ACTIVE.store(false, Ordering::SeqCst);
                    return;
                }
            };

            if let Ok(mut st) = state.write() {
                st.dictation.recording = false;
                st.dictation.transcribing = true;
                st.dictation.level = 0.0;
                st.dictation.status = "Transcribing…".into();
                if target == DictationTarget::AiAgent {
                    st.ai_assistant.status_line = "Transcribing voice…".into();
                }
                st.needs_redraw = true;
            }
            notify_ui_wakeup();

            let wav = wrap_pcm_as_wav(&pcm);
            let (provider, api_key, model, base_url) = state
                .read()
                .map(|s| {
                    (
                        s.settings.ai_provider.trim().to_ascii_lowercase(),
                        s.settings.ai_api_key.trim().to_string(),
                        s.settings.ai_model.trim().to_string(),
                        s.settings.ai_base_url.trim().to_string(),
                    )
                })
                .unwrap_or_default();

            let transcript = transcribe_wav(&wav, &provider, &api_key, &model, &base_url);
            DICT_ACTIVE.store(false, Ordering::SeqCst);

            match transcript {
                Ok(text) => {
                    let clean = text.trim().to_string();
                    if clean.is_empty() {
                        finish_dictation_error(&state, target, "Couldn't hear any speech.");
                        return;
                    }
                    match target {
                        DictationTarget::ActiveInput => {
                            if let Ok(mut st) = state.write() {
                                st.dictation.recording = false;
                                st.dictation.transcribing = false;
                                st.dictation.bars = [0.0; 8];
                                st.dictation.last_text = clean.clone();
                                st.dictation.status = "Typed!".into();
                                st.push_hud(
                                    HudKind::Notification,
                                    "Dictated",
                                    clean.chars().take(52).collect::<String>(),
                                    None,
                                    Some(COLOR_GREEN),
                                    2200,
                                );
                            }
                            notify_ui_wakeup();
                            // Brief settle so focus remains on target text box, then type Unicode text!
                            thread::sleep(Duration::from_millis(30));
                            send_unicode_text(&clean);
                        }
                        DictationTarget::AiAgent => {
                            let ctl = if let Ok(mut st) = state.write() {
                                st.dictation.recording = false;
                                st.dictation.transcribing = false;
                                st.dictation.bars = [0.0; 8];
                                st.dictation.last_text = clean.clone();
                                st.dictation.status.clear();
                                st.active_tab = CardPanel::Agents;
                                st.ai_assistant.sub_tab = 0;
                                st.ai_assistant.prompt = clean.clone();
                                st.ai_assistant.prompt_focused = false;
                                st.expanded = true;
                                st.needs_redraw = true;
                                st.settings.ai_control_mode
                            } else {
                                false
                            };
                            notify_ui_wakeup();
                            start_ai_agent_task(state.clone(), clean, ctl);
                        }
                    }
                }
                Err(err) => {
                    finish_dictation_error(&state, target, &err);
                }
            }
        })
        .ok();
}

fn clear_dictation_state(state: &SharedState, status: &str) {
    if let Ok(mut st) = state.write() {
        st.dictation.recording = false;
        st.dictation.transcribing = false;
        st.dictation.level = 0.0;
        st.dictation.bars = [0.0; 8];
        st.dictation.status = status.into();
        st.needs_redraw = true;
    }
    notify_ui_wakeup();
}

fn finish_dictation_error(state: &SharedState, target: DictationTarget, msg: &str) {
    if let Ok(mut st) = state.write() {
        st.dictation.recording = false;
        st.dictation.transcribing = false;
        st.dictation.level = 0.0;
        st.dictation.bars = [0.0; 8];
        st.dictation.status = msg.chars().take(48).collect();
        if target == DictationTarget::AiAgent {
            st.ai_assistant.status_line = "Voice error".into();
            st.ai_assistant.answer = msg.to_string();
        }
        st.push_hud(
            HudKind::Notification,
            "Voice dictation",
            msg.chars().take(58).collect::<String>(),
            None,
            Some(if msg.contains("Too short") || msg.contains("hear") { COLOR_AMBER } else { COLOR_RED }),
            2800,
        );
    }
    notify_ui_wakeup();
}

/// Captures 16kHz 16-bit mono PCM via native Win32 `winmm.dll` double-buffered waveIn,
/// updating real-time waveform bars every ~40ms until stopped or after 2.4s post-speech silence!
fn capture_pcm_16k(state: &SharedState) -> Result<Vec<u8>, String> {
    const NUM_BUFS: usize = 4;
    const BUF_BYTES: usize = 1280; // 40ms @ 16kHz 16-bit mono
    const MAX_RECORD_SECS: f32 = 30.0;
    const SILENCE_TIMEOUT_SECS: f32 = 2.4;

    let fmt = WaveFormatEx {
        w_format_tag: WAVE_FORMAT_PCM,
        n_channels: CHANNELS,
        n_samples_per_sec: SAMPLE_RATE,
        n_avg_bytes_per_sec: AVG_BYTES_PER_SEC,
        n_block_align: BLOCK_ALIGN,
        w_bits_per_sample: BITS_PER_SAMPLE,
        cb_size: 0,
    };

    unsafe {
        let mut hwi: isize = 0;
        let rc = waveInOpen(&mut hwi, WAVE_MAPPER, &fmt, 0, 0, 0);
        if rc != 0 || hwi == 0 {
            return Err("No microphone available (check Windows Mic permissions).".into());
        }

        let mut raw_bufs: Vec<Vec<u8>> = (0..NUM_BUFS).map(|_| vec![0u8; BUF_BYTES]).collect();
        let mut hdrs: Vec<WaveHdr> = raw_bufs
            .iter_mut()
            .map(|b| WaveHdr {
                lp_data: b.as_mut_ptr(),
                dw_buffer_length: b.len() as u32,
                dw_bytes_recorded: 0,
                dw_user: 0,
                dw_flags: 0,
                dw_loops: 0,
                lp_next: std::ptr::null_mut(),
                reserved: 0,
            })
            .collect();

        let hdr_sz = std::mem::size_of::<WaveHdr>() as u32;
        for h in &mut hdrs {
            let _ = waveInPrepareHeader(hwi, h as *mut WaveHdr, hdr_sz);
            let _ = waveInAddBuffer(hwi, h as *mut WaveHdr, hdr_sz);
        }
        if waveInStart(hwi) != 0 {
            let _ = waveInReset(hwi);
            for h in &mut hdrs {
                let _ = waveInUnprepareHeader(hwi, h as *mut WaveHdr, hdr_sz);
            }
            let _ = waveInClose(hwi);
            return Err("Failed to start microphone capture.".into());
        }

        let mut pcm: Vec<u8> = Vec::with_capacity(SAMPLE_RATE as usize * 2 * 6);
        let start = Instant::now();
        let mut heard_speech = false;
        let mut last_voice = Instant::now();

        while !DICT_STOP_REQ.load(Ordering::SeqCst)
            && !DICT_CANCEL_REQ.load(Ordering::SeqCst)
            && start.elapsed().as_secs_f32() < MAX_RECORD_SECS
        {
            let mut got_any = false;
            for i in 0..NUM_BUFS {
                if (hdrs[i].dw_flags & WHDR_DONE) != 0 {
                    got_any = true;
                    let n = (hdrs[i].dw_bytes_recorded as usize).min(raw_bufs[i].len());
                    if n >= 2 {
                        pcm.extend_from_slice(&raw_bufs[i][..n]);
                        let rms = compute_pcm16_rms(&raw_bufs[i][..n]);
                        let norm = (rms * 5.2).clamp(0.0, 1.0);
                        if rms > 0.018 {
                            heard_speech = true;
                            last_voice = Instant::now();
                        }
                        if let Ok(mut st) = state.write() {
                            st.dictation.level = st.dictation.level * 0.4 + norm * 0.6;
                            for k in 0..7 {
                                st.dictation.bars[k] = st.dictation.bars[k + 1];
                            }
                            st.dictation.bars[7] = (norm * 0.92 + 0.08).clamp(0.08, 1.0);
                            st.needs_redraw = true;
                        }
                        notify_ui_wakeup();
                    }
                    hdrs[i].dw_flags &= !WHDR_DONE;
                    hdrs[i].dw_bytes_recorded = 0;
                    let _ = waveInAddBuffer(hwi, &mut hdrs[i] as *mut WaveHdr, hdr_sz);
                }
            }
            if heard_speech
                && start.elapsed().as_secs_f32() > 1.0
                && last_voice.elapsed().as_secs_f32() >= SILENCE_TIMEOUT_SECS
            {
                break;
            }
            if !got_any {
                thread::sleep(Duration::from_millis(12));
            }
        }

        let _ = waveInStop(hwi);
        let _ = waveInReset(hwi);
        // Drain any final recorded bytes cleanly
        for i in 0..NUM_BUFS {
            let n = (hdrs[i].dw_bytes_recorded as usize).min(raw_bufs[i].len());
            if n >= 2 && (hdrs[i].dw_flags & WHDR_DONE) != 0 {
                pcm.extend_from_slice(&raw_bufs[i][..n]);
            }
            let _ = waveInUnprepareHeader(hwi, &mut hdrs[i] as *mut WaveHdr, hdr_sz);
        }
        let _ = waveInClose(hwi);

        Ok(pcm)
    }
}

fn compute_pcm16_rms(bytes: &[u8]) -> f32 {
    let mut sum_sq = 0.0f64;
    let mut count = 0usize;
    for ch in bytes.chunks_exact(2) {
        let s = i16::from_le_bytes([ch[0], ch[1]]) as f64 / 32768.0;
        sum_sq += s * s;
        count += 1;
    }
    if count == 0 {
        0.0
    } else {
        (sum_sq / count as f64).sqrt() as f32
    }
}

fn wrap_pcm_as_wav(pcm: &[u8]) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let riff_len = 36u32.saturating_add(data_len);
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&WAVE_FORMAT_PCM.to_le_bytes());
    out.extend_from_slice(&CHANNELS.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&AVG_BYTES_PER_SEC.to_le_bytes());
    out.extend_from_slice(&BLOCK_ALIGN.to_le_bytes());
    out.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// Multi-backend speech-to-text:
/// 1. Gemini Audio (`AIza...` or provider == "gemini") - fast, accurate, multilingual (ID/EN)!
/// 2. OpenAI Whisper (`/v1/audio/transcriptions`) - when OpenAI/Custom key is configured!
/// 3. Offline Windows `System.Speech.Recognition` - zero-key built-in fallback!
fn transcribe_wav(
    wav: &[u8],
    provider: &str,
    api_key: &str,
    model: &str,
    base_url: &str,
) -> Result<String, String> {
    if !api_key.is_empty() && (provider == "gemini" || api_key.starts_with("AIza")) {
        if let Ok(txt) = transcribe_gemini(wav, api_key, model) {
            if !txt.trim().is_empty() {
                return Ok(txt);
            }
        }
    }
    if !api_key.is_empty()
        && !api_key.starts_with("sk-ant-")
        && !api_key.starts_with("AIza")
        && (provider == "openai" || provider == "custom")
    {
        if let Ok(txt) = transcribe_openai_whisper(wav, api_key, base_url) {
            if !txt.trim().is_empty() {
                return Ok(txt);
            }
        }
    }
    // Built-in offline Windows SAPI fallback (works even with no API key!)
    transcribe_windows_sapi(wav)
}

fn transcribe_gemini(wav: &[u8], api_key: &str, model: &str) -> Result<String, String> {
    let b64 = base64::engine::general_purpose::STANDARD.encode(wav);
    let mdl = if model.is_empty() || !model.contains("gemini") {
        "gemini-2.5-flash"
    } else {
        model.strip_prefix("models/").unwrap_or(model)
    };
    let body = serde_json::json!({
        "contents": [{
            "role": "user",
            "parts": [
                { "text": "Transcribe this spoken audio accurately into plain text in the speaker's exact language (Indonesian, English, or mixed). Output ONLY the transcribed words with natural punctuation, no extra commentary." },
                { "inline_data": { "mime_type": "audio/wav", "data": b64 } }
            ]
        }],
        "generationConfig": { "temperature": 0.0, "maxOutputTokens": 512 }
    })
    .to_string();
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        mdl
    );
    let hdrs = format!(
        "Content-Type: application/json\r\nAccept: application/json\r\nAccept-Encoding: identity\r\nx-goog-api-key: {}\r\n",
        api_key
    );
    let (status, bytes) = winhttp_post_bytes(&url, &hdrs, body.as_bytes())?;
    if status >= 400 {
        return Err(format!("Gemini audio HTTP {}", status));
    }
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    v.pointer("/candidates/0/content/parts/0/text")
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Empty Gemini audio transcript".into())
}

fn transcribe_openai_whisper(wav: &[u8], api_key: &str, base_url: &str) -> Result<String, String> {
    let boundary = "----WinDockAudioBoundary7f3a9e";
    let mut body = Vec::with_capacity(wav.len() + 512);
    body.extend_from_slice(
        format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\nContent-Type: audio/wav\r\n\r\n",
            b = boundary
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());

    let clean_base = base_url.trim().trim_end_matches('/');
    let url = if clean_base.is_empty() || clean_base.contains("openrouter.ai") {
        "https://api.openai.com/v1/audio/transcriptions".to_string()
    } else if clean_base.ends_with("/audio/transcriptions") {
        clean_base.to_string()
    } else if clean_base.ends_with("/v1") {
        format!("{}/audio/transcriptions", clean_base)
    } else {
        format!("{}/v1/audio/transcriptions", clean_base)
    };
    let hdrs = format!(
        "Content-Type: multipart/form-data; boundary={}\r\nAccept: application/json\r\nAccept-Encoding: identity\r\nAuthorization: Bearer {}\r\n",
        boundary, api_key
    );
    let (status, bytes) = winhttp_post_bytes(&url, &hdrs, &body)?;
    if status >= 400 {
        return Err(format!("Whisper HTTP {}", status));
    }
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    v.get("text")
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "Empty Whisper transcript".into())
}

fn transcribe_windows_sapi(wav: &[u8]) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!("np_dict_{}.wav", std::process::id()));
    std::fs::write(&tmp, wav).map_err(|e| format!("Temp wav error: {}", e))?;
    let path_esc = tmp.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Speech; \
         $r = New-Object System.Speech.Recognition.SpeechRecognitionEngine; \
         $r.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar)); \
         $r.SetInputToWaveFile('{}'); \
         $parts = New-Object System.Collections.Generic.List[string]; \
         while ($true) {{ $res = $r.Recognize(); if ($null -eq $res) {{ break }}; if ($res.Text) {{ $parts.Add($res.Text) }} }}; \
         $r.Dispose(); \
         [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
         Write-Output ($parts -join ' ')",
        path_esc
    );
    let out = std::process::Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &script])
        .output();
    let _ = std::fs::remove_file(&tmp);

    match out {
        Ok(o) => {
            let txt = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if txt.is_empty() {
                Err("No speech recognized offline. Add an OpenAI or Gemini API key in Settings -> AI agents for high-accuracy multilingual dictation.".into())
            } else {
                Ok(txt)
            }
        }
        Err(_) => Err("Offline Windows speech engine unavailable.".into()),
    }
}
