//! Native Vision + Desktop-Control AI Agent (BYOK: OpenAI, Anthropic, Google Gemini, OpenAI-Compatible)
//! Captures live desktop screenshots via Win32 GDI BitBlt, calls user's chosen vision LLM via WinHTTP,
//! and either answers questions about the screen OR autonomously drives mouse & keyboard via SendInput!

use crate::core::state::{notify_ui_wakeup, HudKind, SharedState};
use crate::core::theme::{COLOR_AMBER, COLOR_GREEN, COLOR_RED};
use crate::integrations::system::{
    focus_window_by_app_name, send_key_combo, send_mouse_abs_click, send_mouse_abs_double_click,
    send_mouse_abs_drag, send_mouse_abs_move, send_mouse_scroll, send_unicode_text, shell_open,
    write_clipboard_text,
};
use base64::Engine;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use windows::core::{PCWSTR, HSTRING};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppRGB,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

static AI_RUNNING: AtomicBool = AtomicBool::new(false);
static AI_CANCEL: AtomicBool = AtomicBool::new(false);

pub fn is_ai_agent_running() -> bool {
    AI_RUNNING.load(Ordering::SeqCst)
}

pub fn cancel_ai_agent(state: Option<&SharedState>) {
    AI_CANCEL.store(true, Ordering::SeqCst);
    if let Some(st_arc) = state {
        if let Ok(mut st) = st_arc.write() {
            if st.ai_assistant.running {
                st.ai_assistant.status_line = "Stopping…".into();
                st.needs_redraw = true;
            }
        }
        notify_ui_wakeup();
    }
}

pub const AI_PROVIDERS: &[(&str, &str, &str)] = &[
    ("openai", "OpenAI", "https://api.openai.com/v1"),
    ("gemini", "Google Gemini", "https://generativelanguage.googleapis.com/v1beta"),
    ("anthropic", "Anthropic Claude", "https://api.anthropic.com/v1"),
    ("nvidia", "NVIDIA NIM", "https://integrate.api.nvidia.com/v1"),
    ("9router", "9Router", "http://localhost:20128/v1"),
    ("openrouter", "OpenRouter", "https://openrouter.ai/api/v1"),
    ("ollama", "Ollama (Local)", "http://localhost:11434/v1"),
    ("custom", "Custom OpenAI-compatible", ""),
];

pub fn provider_label(provider: &str) -> &'static str {
    let p = provider.trim().to_ascii_lowercase();
    AI_PROVIDERS
        .iter()
        .find(|(id, _, _)| *id == p)
        .map(|(_, lbl, _)| *lbl)
        .unwrap_or("Custom OpenAI-compatible")
}

pub fn default_base_url_for_provider(provider: &str) -> &'static str {
    let p = provider.trim().to_ascii_lowercase();
    AI_PROVIDERS
        .iter()
        .find(|(id, _, _)| *id == p)
        .map(|(_, _, url)| *url)
        .unwrap_or("")
}

pub fn default_model_for_provider(provider: &str) -> &'static str {
    match provider.trim().to_ascii_lowercase().as_str() {
        "anthropic" => "claude-sonnet-4-5-20250929",
        "gemini" => "gemini-2.5-flash",
        "nvidia" => "meta/llama-3.2-90b-vision-instruct",
        "9router" => "auto",
        "openrouter" => "openai/gpt-4o-mini",
        "ollama" => "llama3.2-vision",
        "custom" => "gpt-4o",
        _ => "gpt-4o",
    }
}

pub fn models_for_provider(provider: &str) -> &'static [&'static str] {
    match provider.trim().to_ascii_lowercase().as_str() {
        "nvidia" => &[
            "meta/llama-3.2-90b-vision-instruct",
            "meta/llama-3.2-11b-vision-instruct",
            "meta/llama-4-maverick-17b-128e-instruct",
            "meta/llama-4-scout-17b-16e-instruct",
            "qwen/qwen2.5-vl-72b-instruct",
            "nvidia/llama-3.1-nemotron-nano-vl-8b-v1",
            "moonshotai/kimi-k2.5",
            "deepseek-ai/deepseek-r1",
            "meta/llama-3.3-70b-instruct",
        ],
        "9router" => &[
            "auto",
            "gpt-4o",
            "gpt-4o-mini",
            "claude-sonnet-4-5",
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "deepseek-r1",
            "meta/llama-3.2-90b-vision-instruct",
        ],
        "openai" => &[
            "gpt-4o",
            "gpt-4o-mini",
            "gpt-4.1",
            "gpt-4.1-mini",
            "o4-mini",
        ],
        "gemini" => &[
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "gemini-2.0-flash",
        ],
        "anthropic" => &[
            "claude-sonnet-4-5-20250929",
            "claude-sonnet-4-20250514",
            "claude-3-7-sonnet-latest",
            "claude-3-5-haiku-latest",
        ],
        "openrouter" => &[
            "openai/gpt-4o-mini",
            "openai/gpt-4o",
            "anthropic/claude-sonnet-4",
            "google/gemini-2.5-flash",
            "meta-llama/llama-3.2-90b-vision-instruct",
        ],
        "ollama" => &[
            "llama3.2-vision",
            "qwen2.5vl",
            "llava",
            "gemma3",
        ],
        _ => &[
            "gpt-4o",
            "meta/llama-3.2-90b-vision-instruct",
            "auto",
            "claude-sonnet-4-5",
            "gemini-2.5-flash",
        ],
    }
}

/// Fetches live `/models` list from NVIDIA NIM, 9Router, OpenAI, OpenRouter, Ollama or Custom endpoints!
pub fn fetch_live_models_async(state: SharedState) {
    let (provider, api_key, base_url) = {
        let Ok(mut st) = state.write() else { return };
        if st.ai_assistant.models_fetching {
            return;
        }
        st.ai_assistant.models_fetching = true;
        st.mark_dirty(crate::core::state::DIRTY_SETTINGS);
        (
            st.settings.ai_provider.clone(),
            st.settings.ai_api_key.trim().to_string(),
            st.settings.ai_base_url.trim().to_string(),
        )
    };
    notify_ui_wakeup();

    thread::Builder::new()
        .name("np-ai-models".into())
        .spawn(move || {
            let (eff_prov, _, eff_url) = resolve_effective_endpoint(&provider, &api_key, "", &base_url);
            let base = if eff_url.is_empty() {
                default_base_url_for_provider(&eff_prov).to_string()
            } else {
                eff_url
            };
            let base = base.trim_end_matches('/');
            let mut models: Vec<String> = Vec::new();
            if eff_prov == "gemini" {
                let url = format!("{}/models", if base.is_empty() { "https://generativelanguage.googleapis.com/v1beta" } else { base });
                let hdrs = format!("Accept: application/json\r\nAccept-Encoding: identity\r\nx-goog-api-key: {}\r\n", api_key);
                if let Ok((200, bytes)) = winhttp_request_bytes("GET", &url, &hdrs, &[]) {
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        if let Some(arr) = v.get("models").and_then(|x| x.as_array()) {
                            for m in arr {
                                if let Some(n) = m.get("name").and_then(|x| x.as_str()) {
                                    let clean = n.strip_prefix("models/").unwrap_or(n).to_string();
                                    if clean.contains("gemini") {
                                        models.push(clean);
                                    }
                                }
                            }
                        }
                    }
                }
            } else if !base.is_empty() {
                let url = if base.ends_with("/models") {
                    base.to_string()
                } else if base.ends_with("/v1") || base.contains("/v1/") || base.contains("/api/") {
                    format!("{}/models", base)
                } else {
                    format!("{}/v1/models", base)
                };
                let mut hdrs = String::from("Accept: application/json\r\nAccept-Encoding: identity\r\n");
                if !api_key.is_empty() {
                    if eff_prov == "anthropic" {
                        hdrs.push_str(&format!("x-api-key: {}\r\nanthropic-version: 2023-06-01\r\n", api_key));
                    } else {
                        hdrs.push_str(&format!("Authorization: Bearer {}\r\n", api_key));
                    }
                }
                if let Ok((200, bytes)) = winhttp_request_bytes("GET", &url, &hdrs, &[]) {
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        if let Some(arr) = v.get("data").or_else(|| v.get("models")).and_then(|x| x.as_array()) {
                            for m in arr {
                                if let Some(id) = m.get("id").or_else(|| m.get("name")).and_then(|x| x.as_str()) {
                                    models.push(id.to_string());
                                }
                            }
                        }
                    }
                }
            }
            // Prioritize vision / flagship models first, then cap to a responsive list
            models.sort_by(|a, b| {
                let score = |s: &str| -> u8 {
                    let l = s.to_ascii_lowercase();
                    if l.contains("vision") || l.contains("-vl") || l.contains("maverick") || l.contains("scout") || l.contains("gpt-4o") || l.contains("claude") || l.contains("gemini") {
                        0
                    } else if l.contains("kimi") || l.contains("deepseek") || l.contains("llama-3.3") || l == "auto" {
                        1
                    } else {
                        2
                    }
                };
                score(a).cmp(&score(b)).then_with(|| a.cmp(b))
            });
            models.dedup();
            models.truncate(24);
            if let Ok(mut st) = state.write() {
                st.ai_assistant.models_fetching = false;
                if !models.is_empty() {
                    st.ai_assistant.fetched_models = models;
                }
                st.mark_dirty(crate::core::state::DIRTY_SETTINGS);
            }
            notify_ui_wakeup();
        })
        .ok();
}

/// Launches the Vision / Desktop-Control AI Agent on a background thread.
pub fn start_ai_agent_task(state: SharedState, prompt: String, control_mode: bool) {
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return;
    }
    if AI_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    AI_CANCEL.store(false, Ordering::SeqCst);

    let (provider, api_key, model, base_url, max_steps, include_screen) = {
        let Ok(mut st) = state.write() else {
            AI_RUNNING.store(false, Ordering::SeqCst);
            return;
        };
        let prov = st.settings.ai_provider.trim().to_ascii_lowercase();
        let key = st.settings.ai_api_key.trim().to_string();
        let mdl = if st.settings.ai_model.trim().is_empty() {
            default_model_for_provider(&prov).to_string()
        } else {
            st.settings.ai_model.trim().to_string()
        };
        let url = st.settings.ai_base_url.trim().to_string();
        let steps = st.settings.ai_max_steps.clamp(1, 25);
        let inc_scr = st.settings.ai_include_screen || control_mode;

        st.ai_assistant.running = true;
        st.ai_assistant.step_num = 0;
        st.ai_assistant.answer.clear();
        st.ai_assistant.action_log.clear();
        st.ai_assistant.status_line = if control_mode {
            "Starting desktop agent… (press Esc anytime to stop)".into()
        } else if inc_scr {
            "Capturing screen & asking AI…".into()
        } else {
            "Asking AI…".into()
        };
        st.needs_redraw = true;
        (prov, key, mdl, url, steps, inc_scr)
    };
    notify_ui_wakeup();

    if api_key.is_empty() && !matches!(provider.as_str(), "custom" | "9router" | "ollama") {
        finish_with_error(&state, "Add your API key in Settings -> AI agents first.");
        return;
    }

    thread::Builder::new()
        .name("np-ai-agent".into())
        .spawn(move || {
            if !control_mode {
                let cap = if include_screen {
                    capture_screen_image_base64(1280)
                } else {
                    None
                };
                if AI_CANCEL.load(Ordering::SeqCst) {
                    finish_cancelled(&state);
                    return;
                }
                let img_arg = cap.as_ref().map(|c| (c.0.as_str(), c.1.as_str()));
                let sys = "You are WinDock's concise desktop AI assistant. Look closely at the user's screenshot if provided and give a direct, helpful, accurate answer in plain text (no markdown walls).";
                match call_vision_llm(&provider, &api_key, &model, &base_url, sys, &prompt, img_arg) {
                    Ok(reply) => {
                        if let Ok(mut st) = state.write() {
                            st.ai_assistant.running = false;
                            st.ai_assistant.status_line = format!("Answered via {}", model);
                            st.ai_assistant.answer = reply.trim().to_string();
                            st.needs_redraw = true;
                        }
                        notify_ui_wakeup();
                    }
                    Err(err) => finish_with_error(&state, &err),
                }
                AI_RUNNING.store(false, Ordering::SeqCst);
                return;
            }

            // AUTONOMOUS DESKTOP CONTROL LOOP (Vision -> Structured Action -> SendInput -> Repeat)
            let sys_ctrl = concat!(
                "You are an autonomous Windows desktop control agent inside WinDock. ",
                "You see a screenshot of the user's primary monitor. Coordinates (x, y) are ALWAYS normalized 0..1000 where (0,0) is top-left and (1000,1000) is bottom-right. ",
                "Respond with ONLY ONE valid JSON object (no markdown fences, no extra prose) choosing the next single action or batch:\n",
                "- {\"thought\":\"...\",\"action\":\"click\",\"x\":500,\"y\":300}\n",
                "- {\"thought\":\"...\",\"action\":\"right_click\",\"x\":500,\"y\":300}\n",
                "- {\"thought\":\"...\",\"action\":\"double_click\",\"x\":500,\"y\":300}\n",
                "- {\"thought\":\"...\",\"action\":\"click_and_type\",\"x\":500,\"y\":300,\"text\":\"hello\",\"submit\":true}\n",
                "- {\"thought\":\"...\",\"action\":\"move\",\"x\":500,\"y\":300}\n",
                "- {\"thought\":\"...\",\"action\":\"drag\",\"x1\":100,\"y1\":100,\"x2\":400,\"y2\":300}\n",
                "- {\"thought\":\"...\",\"action\":\"scroll\",\"delta\":-360}\n",
                "- {\"thought\":\"...\",\"action\":\"type\",\"text\":\"hello\"}\n",
                "- {\"thought\":\"...\",\"action\":\"paste\",\"text\":\"fast multi-word text\"}\n",
                "- {\"thought\":\"...\",\"action\":\"key\",\"combo\":\"Ctrl+L\"}\n",
                "- {\"thought\":\"...\",\"action\":\"open\",\"target\":\"https://example.com\"}\n",
                "- {\"thought\":\"...\",\"action\":\"focus\",\"app\":\"chrome\"}\n",
                "- {\"thought\":\"...\",\"action\":\"batch\",\"steps\":[{\"action\":\"click\",\"x\":500,\"y\":300},{\"action\":\"paste\",\"text\":\"query\"},{\"action\":\"key\",\"combo\":\"Enter\"}]}\n",
                "- {\"thought\":\"...\",\"action\":\"wait\",\"ms\":800}\n",
                "- {\"thought\":\"...\",\"action\":\"done\",\"message\":\"Summary of what was completed\"}\n",
                "Prefer `click_and_type`, `open`, `focus`, or `batch` to finish in fewer steps. Once achieved, immediately return action=\"done\"."
            );

            let mut history: Vec<String> = Vec::new();
            let mut prev_hash: Option<u64> = None;
            for step in 1..=max_steps {
                if AI_CANCEL.load(Ordering::SeqCst) {
                    finish_cancelled(&state);
                    return;
                }
                update_step(&state, step, max_steps, "Seeing screen & deciding next action…");
                let Some((mime, b64_img, frame_hash, scr_w, scr_h)) = capture_screen_image_base64(1280) else {
                    finish_with_error(&state, "Failed to capture desktop screen.");
                    return;
                };

                let (fg, win_titles) = state
                    .read()
                    .map(|s| {
                        let titles: Vec<String> = s
                            .open_windows
                            .iter()
                            .take(6)
                            .map(|w| w.title.chars().take(36).collect())
                            .collect();
                        (s.foreground_process.clone(), titles)
                    })
                    .unwrap_or_default();
                let mut user_msg = format!(
                    "Goal: {}\nStep: {}/{}\nScreen: {}x{}\nActive app: {}",
                    prompt, step, max_steps, scr_w, scr_h, fg
                );
                if !win_titles.is_empty() {
                    user_msg.push_str("\nOpen windows: ");
                    user_msg.push_str(&win_titles.join(" | "));
                }
                if prev_hash == Some(frame_hash) {
                    user_msg.push_str("\nNote: Screen appears unchanged since last action. Try a different coordinate, focus/open, or shortcut.");
                }
                prev_hash = Some(frame_hash);
                if !history.is_empty() {
                    user_msg.push_str("\nPrevious steps:\n");
                    for h in history.iter().rev().take(6).rev() {
                        user_msg.push_str("- ");
                        user_msg.push_str(h);
                        user_msg.push('\n');
                    }
                }

                let raw_reply = match call_vision_llm(&provider, &api_key, &model, &base_url, sys_ctrl, &user_msg, Some((&mime, &b64_img))) {
                    Ok(r) => r,
                    Err(err) => {
                        finish_with_error(&state, &err);
                        return;
                    }
                };
                if AI_CANCEL.load(Ordering::SeqCst) {
                    finish_cancelled(&state);
                    return;
                }

                let json_val = match extract_json_object(&raw_reply) {
                    Some(v) => v,
                    None => {
                        // Attempt one fast format-repair turn instead of aborting prematurely
                        let repair_msg = format!(
                            "Return ONLY one valid JSON action object (no markdown, no explanation). Fix this invalid output:\n{}",
                            raw_reply.chars().take(320).collect::<String>()
                        );
                        match call_vision_llm(&provider, &api_key, &model, &base_url, sys_ctrl, &repair_msg, None)
                            .ok()
                            .and_then(|r2| extract_json_object(&r2))
                        {
                            Some(v2) => v2,
                            None => {
                                if let Ok(mut st) = state.write() {
                                    st.ai_assistant.running = false;
                                    st.ai_assistant.status_line = "Completed".into();
                                    st.ai_assistant.answer = raw_reply.trim().to_string();
                                    st.needs_redraw = true;
                                }
                                notify_ui_wakeup();
                                AI_RUNNING.store(false, Ordering::SeqCst);
                                return;
                            }
                        }
                    }
                };

                let action = json_val.get("action").and_then(|v| v.as_str()).unwrap_or("done");
                let thought = json_val.get("thought").and_then(|v| v.as_str()).unwrap_or("");

                if action == "done" {
                    let msg = json_val
                        .get("message")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(if thought.is_empty() { "Task finished." } else { thought });
                    if let Ok(mut st) = state.write() {
                        st.ai_assistant.running = false;
                        st.ai_assistant.status_line = format!("Done in {} step{}", step, if step == 1 { "" } else { "s" });
                        st.ai_assistant.answer = msg.to_string();
                        st.push_hud(HudKind::Notification, "AI Agent done", msg.chars().take(64).collect::<String>(), None, Some(COLOR_GREEN), 3200);
                    }
                    notify_ui_wakeup();
                    AI_RUNNING.store(false, Ordering::SeqCst);
                    return;
                }

                let desc = execute_desktop_action(action, &json_val);
                let log_entry = if thought.is_empty() {
                    format!("#{}: {}", step, desc)
                } else {
                    format!("#{}: {} ({})", step, desc, thought.chars().take(48).collect::<String>())
                };
                history.push(log_entry.clone());

                if let Ok(mut st) = state.write() {
                    st.ai_assistant.step_num = step;
                    st.ai_assistant.status_line = format!("Step {}/{} · {} (Esc to stop)", step, max_steps, desc);
                    st.ai_assistant.action_log.push(log_entry);
                    if st.ai_assistant.action_log.len() > 6 {
                        st.ai_assistant.action_log.remove(0);
                    }
                    st.needs_redraw = true;
                }
                notify_ui_wakeup();

                // Brief settle wait so the target app responds before next screenshot
                for _ in 0..7 {
                    if AI_CANCEL.load(Ordering::SeqCst) {
                        finish_cancelled(&state);
                        return;
                    }
                    thread::sleep(Duration::from_millis(85));
                }
            }

            if let Ok(mut st) = state.write() {
                st.ai_assistant.running = false;
                st.ai_assistant.status_line = format!("Reached max {} steps", max_steps);
                st.ai_assistant.answer = format!("Executed {} steps. Review desktop or run again to continue.", max_steps);
                st.push_hud(HudKind::Notification, "AI Agent paused", format!("Reached {} step limit", max_steps), None, Some(COLOR_AMBER), 2800);
            }
            notify_ui_wakeup();
            AI_RUNNING.store(false, Ordering::SeqCst);
        })
        .ok();
}

fn update_step(state: &SharedState, step: u32, max_steps: u32, msg: &str) {
    if let Ok(mut st) = state.write() {
        st.ai_assistant.step_num = step;
        st.ai_assistant.status_line = format!("Step {}/{} · {}", step, max_steps, msg);
        st.needs_redraw = true;
    }
    notify_ui_wakeup();
}

fn finish_with_error(state: &SharedState, err: &str) {
    if let Ok(mut st) = state.write() {
        st.ai_assistant.running = false;
        st.ai_assistant.status_line = "Error".into();
        st.ai_assistant.answer = err.to_string();
        st.push_hud(HudKind::Notification, "AI Agent error", err.chars().take(60).collect::<String>(), None, Some(COLOR_RED), 3200);
    }
    notify_ui_wakeup();
    AI_RUNNING.store(false, Ordering::SeqCst);
}

fn finish_cancelled(state: &SharedState) {
    if let Ok(mut st) = state.write() {
        st.ai_assistant.running = false;
        st.ai_assistant.status_line = "Stopped by user".into();
        if st.ai_assistant.answer.is_empty() {
            st.ai_assistant.answer = "Stopped.".into();
        }
        st.needs_redraw = true;
    }
    notify_ui_wakeup();
    AI_RUNNING.store(false, Ordering::SeqCst);
}

fn execute_desktop_action(action: &str, v: &serde_json::Value) -> String {
    let f = |k: &str, def: f32| v.get(k).and_then(|x| x.as_f64()).map(|n| n as f32).unwrap_or(def);
    match action {
        "click" => {
            let (x, y) = (f("x", 500.0), f("y", 500.0));
            let right = v.get("button").and_then(|b| b.as_str()).map(|s| s.eq_ignore_ascii_case("right")).unwrap_or(false);
            send_mouse_abs_click(x, y, right);
            format!("{} ({:.0},{:.0})", if right { "Right-click" } else { "Click" }, x, y)
        }
        "right_click" => {
            let (x, y) = (f("x", 500.0), f("y", 500.0));
            send_mouse_abs_click(x, y, true);
            format!("Right-click ({:.0},{:.0})", x, y)
        }
        "double_click" => {
            let (x, y) = (f("x", 500.0), f("y", 500.0));
            send_mouse_abs_double_click(x, y);
            format!("Double-click ({:.0},{:.0})", x, y)
        }
        "move" => {
            let (x, y) = (f("x", 500.0), f("y", 500.0));
            send_mouse_abs_move(x, y);
            format!("Move ({:.0},{:.0})", x, y)
        }
        "drag" => {
            let (x1, y1, x2, y2) = (f("x1", 200.0), f("y1", 200.0), f("x2", 500.0), f("y2", 500.0));
            send_mouse_abs_drag(x1, y1, x2, y2);
            format!("Drag ({:.0},{:.0})->({:.0},{:.0})", x1, y1, x2, y2)
        }
        "scroll" => {
            let delta = v.get("delta").and_then(|x| x.as_i64()).unwrap_or(-240).clamp(-1200, 1200) as i32;
            send_mouse_scroll(delta);
            format!("Scroll {}", delta)
        }
        "type" => {
            let txt = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            send_unicode_text(txt);
            format!("Type \"{}\"", txt.chars().take(24).collect::<String>())
        }
        "key" => {
            let combo = v.get("combo").or_else(|| v.get("key")).and_then(|x| x.as_str()).unwrap_or("Enter");
            send_key_combo(combo);
            format!("Key {}", combo)
        }
        "click_and_type" => {
            let (x, y) = (f("x", 500.0), f("y", 500.0));
            let txt = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let submit = v.get("submit").and_then(|x| x.as_bool()).unwrap_or(false);
            send_mouse_abs_click(x, y, false);
            thread::sleep(Duration::from_millis(90));
            if !txt.is_empty() {
                send_unicode_text(txt);
            }
            if submit {
                thread::sleep(Duration::from_millis(50));
                send_key_combo("Enter");
            }
            format!("Click+Type ({:.0},{:.0}) \"{}\"", x, y, txt.chars().take(18).collect::<String>())
        }
        "paste" => {
            let txt = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            if !txt.is_empty() {
                write_clipboard_text(txt);
                thread::sleep(Duration::from_millis(35));
                send_key_combo("Ctrl+V");
            }
            format!("Paste \"{}\"", txt.chars().take(24).collect::<String>())
        }
        "open" => {
            let tgt = v.get("target").and_then(|x| x.as_str()).unwrap_or("").trim();
            if !tgt.is_empty() {
                shell_open(tgt);
            }
            format!("Open {}", tgt.chars().take(28).collect::<String>())
        }
        "focus" => {
            let app = v.get("app").and_then(|x| x.as_str()).unwrap_or("").trim();
            if !app.is_empty() {
                let _ = focus_window_by_app_name(app);
            }
            format!("Focus {}", app.chars().take(24).collect::<String>())
        }
        "batch" => {
            let mut summary = Vec::new();
            if let Some(steps) = v.get("steps").and_then(|x| x.as_array()) {
                for sub in steps.iter().take(4) {
                    if AI_CANCEL.load(Ordering::SeqCst) {
                        break;
                    }
                    let sub_act = sub.get("action").and_then(|a| a.as_str()).unwrap_or("");
                    if sub_act == "batch" || sub_act == "done" {
                        continue;
                    }
                    summary.push(execute_desktop_action(sub_act, sub));
                    thread::sleep(Duration::from_millis(90));
                }
            }
            format!("Batch: {}", summary.join(" -> "))
        }
        "wait" => {
            let ms = v.get("ms").and_then(|x| x.as_u64()).unwrap_or(500).clamp(100, 4000);
            thread::sleep(Duration::from_millis(ms));
            format!("Wait {}ms", ms)
        }
        other => format!("Ignored {}", other),
    }
}

fn extract_json_object(raw: &str) -> Option<serde_json::Value> {
    let mut trimmed = raw.trim();
    if trimmed.starts_with("```") {
        if let Some(nl) = trimmed.find('\n') {
            trimmed = trimmed[nl + 1..].trim();
        }
        if let Some(end_fence) = trimmed.rfind("```") {
            trimmed = trimmed[..end_fence].trim();
        }
    }
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end > start {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&trimmed[start..=end]) {
            if v.is_object() {
                return Some(v);
            }
        }
    }
    None
}

unsafe fn encode_rgb_jpeg_wic(w: u32, h: u32, rgb: &[u8]) -> Option<Vec<u8>> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let factory: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let stream = CreateStreamOnHGlobal(windows::Win32::Foundation::HGLOBAL::default(), true).ok()?;
    let encoder = factory
        .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())
        .ok()?;
    encoder.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
    let mut frame = None;
    encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).ok()?;
    let frame = frame?;
    frame.Initialize(None).ok()?;
    frame.SetSize(w, h).ok()?;
    let mut fmt = GUID_WICPixelFormat24bppRGB;
    frame.SetPixelFormat(&mut fmt).ok()?;
    frame.WritePixels(h, w * 3, rgb).ok()?;
    frame.Commit().ok()?;
    encoder.Commit().ok()?;

    let hmem = GetHGlobalFromStream(&stream).ok()?;
    let size = GlobalSize(hmem);
    if size == 0 {
        return None;
    }
    let ptr = GlobalLock(hmem);
    if ptr.is_null() {
        return None;
    }
    let out = std::slice::from_raw_parts(ptr as *const u8, size).to_vec();
    let _ = GlobalUnlock(hmem);
    Some(out)
}

/// Captures primary screen via Win32 GDI BitBlt, downscales to `max_w`, encodes compact JPEG (PNG fallback),
/// and returns `(mime_type, base64, frame_hash, screen_w, screen_h)`.
pub fn capture_screen_image_base64(max_w: u32) -> Option<(String, String, u64, u32, u32)> {
    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
        let sh = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;

        let hdc_screen = GetDC(None);
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbmp = CreateCompatibleBitmap(hdc_screen, sw as i32, sh as i32);
        let old = SelectObject(hdc_mem, hbmp);
        let ok = BitBlt(hdc_mem, 0, 0, sw as i32, sh as i32, hdc_screen, 0, 0, SRCCOPY).is_ok();

        let mut bgra = vec![0u8; (sw * sh * 4) as usize];
        if ok {
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: sw as i32,
                    biHeight: -(sh as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let _ = GetDIBits(hdc_mem, hbmp, 0, sh, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        }
        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
        if !ok {
            return None;
        }

        let (dw, dh, rgb) = if sw > max_w {
            let nw = max_w;
            let nh = ((sh as f64 * nw as f64) / sw as f64).round().max(1.0) as u32;
            let mut out = vec![0u8; (nw * nh * 3) as usize];
            for y in 0..nh {
                let sy = ((y as u64 * sh as u64) / nh as u64).min(sh as u64 - 1) as usize;
                for x in 0..nw {
                    let sx = ((x as u64 * sw as u64) / nw as u64).min(sw as u64 - 1) as usize;
                    let si = (sy * sw as usize + sx) * 4;
                    let di = (y as usize * nw as usize + x as usize) * 3;
                    out[di] = bgra[si + 2];
                    out[di + 1] = bgra[si + 1];
                    out[di + 2] = bgra[si];
                }
            }
            (nw, nh, out)
        } else {
            let mut out = vec![0u8; (sw * sh * 3) as usize];
            for (src, dst) in bgra.chunks_exact(4).zip(out.chunks_exact_mut(3)) {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
            }
            (sw, sh, out)
        };

        let mut frame_hash = 14695981039346656037u64;
        for b in rgb.iter().step_by(199) {
            frame_hash ^= *b as u64;
            frame_hash = frame_hash.wrapping_mul(1099511628211);
        }

        if let Some(jpeg) = encode_rgb_jpeg_wic(dw, dh, &rgb) {
            return Some((
                "image/jpeg".to_string(),
                base64::engine::general_purpose::STANDARD.encode(&jpeg),
                frame_hash,
                sw,
                sh,
            ));
        }

        let mut png_bytes = Vec::with_capacity(256 * 1024);
        {
            let mut enc = png::Encoder::new(&mut png_bytes, dw, dh);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let mut writer = enc.write_header().ok()?;
            writer.write_image_data(&rgb).ok()?;
        }
        Some((
            "image/png".to_string(),
            base64::engine::general_purpose::STANDARD.encode(&png_bytes),
            frame_hash,
            sw,
            sh,
        ))
    }
}

#[allow(dead_code)]
pub fn capture_screen_png_base64(max_w: u32) -> Option<String> {
    capture_screen_image_base64(max_w).map(|(_, b64, _, _, _)| b64)
}

/// Auto-detects provider & normalizes base URL/model so NVIDIA NIM (`nvapi-...`), 9Router (`localhost:20128`),
/// Gemini (`AIza...`), Anthropic (`sk-ant-...`), OpenRouter (`sk-or-...`), or Ollama work cleanly on the first try!
fn resolve_effective_endpoint(
    provider: &str,
    api_key: &str,
    model: &str,
    base_url: &str,
) -> (String, String, String) {
    let mut eff_prov = provider.trim().to_ascii_lowercase();
    let mut eff_model = model.trim().to_string();
    let mut eff_url = base_url.trim().trim_end_matches('/').to_string();

    // Auto-detect NVIDIA NIM from nvapi- key or integrate.api.nvidia.com URL!
    if api_key.starts_with("nvapi-") || eff_url.to_ascii_lowercase().contains("nvidia.com") {
        eff_prov = "nvidia".into();
        if eff_url.is_empty() {
            eff_url = "https://integrate.api.nvidia.com/v1".into();
        }
        // NVIDIA NIM returns 404 for OpenAI/Anthropic/Gemini model slugs like `gpt-4o`!
        let bad_nvidia_slug = eff_model.is_empty()
            || !eff_model.contains('/')
            || eff_model.starts_with("gpt-")
            || eff_model.starts_with("claude-")
            || eff_model.starts_with("gemini-");
        if bad_nvidia_slug {
            eff_model = default_model_for_provider("nvidia").into();
        }
    } else if eff_prov == "9router" || eff_url.to_ascii_lowercase().contains("9router") || eff_url.contains(":20128") {
        eff_prov = "9router".into();
        if eff_url.is_empty() {
            eff_url = "http://localhost:20128/v1".into();
        }
        if eff_model.is_empty() {
            eff_model = default_model_for_provider("9router").into();
        }
    } else if eff_prov == "openrouter" || (api_key.starts_with("sk-or-") && eff_url.is_empty()) {
        eff_prov = "openrouter".into();
        if eff_url.is_empty() {
            eff_url = "https://openrouter.ai/api/v1".into();
        }
        if eff_model.is_empty() {
            eff_model = default_model_for_provider("openrouter").into();
        }
    } else if eff_prov == "ollama" {
        if eff_url.is_empty() {
            eff_url = "http://localhost:11434/v1".into();
        }
        if eff_model.is_empty() {
            eff_model = default_model_for_provider("ollama").into();
        }
    } else if eff_prov != "custom" || eff_url.is_empty() {
        if api_key.starts_with("AIza") && eff_prov != "gemini" {
            eff_prov = "gemini".into();
            if eff_model.is_empty() || eff_model.starts_with("gpt-") || eff_model.starts_with("claude-") {
                eff_model = default_model_for_provider("gemini").into();
            }
        } else if api_key.starts_with("sk-ant-") && eff_prov != "anthropic" {
            eff_prov = "anthropic".into();
            if eff_model.is_empty() || eff_model.starts_with("gpt-") || eff_model.starts_with("gemini-") {
                eff_model = default_model_for_provider("anthropic").into();
            }
        }
    }

    if eff_model.is_empty() {
        eff_model = default_model_for_provider(&eff_prov).into();
    }
    if eff_prov == "gemini" {
        if let Some(stripped) = eff_model.strip_prefix("models/") {
            eff_model = stripped.to_string();
        }
    }
    (eff_prov, eff_model, eff_url)
}

fn parse_json_response(status: u32, raw_body: &str, url: &str) -> Result<serde_json::Value, String> {
    let trimmed = raw_body.trim();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if status >= 400 {
            let api_err = v
                .pointer("/error/message")
                .or_else(|| v.pointer("/error/msg"))
                .or_else(|| v.get("message"))
                .or_else(|| v.get("detail"))
                .or_else(|| v.get("error"))
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("HTTP {} from API", status));
            return Err(format!("HTTP {}: {}", status, api_err));
        }
        return Ok(v);
    }

    // Non-JSON response (e.g. plain-text "404 page not found" or HTML proxy/gateway error)
    let snippet: String = trimmed
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(140)
        .collect();
    let host = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(url);
    if status == 404 {
        Err(format!(
            "HTTP 404 from {} (endpoint/model not found: \"{}\"). Check AI Provider, Base URL (e.g. .../v1), and Model in Settings -> AI agents.",
            host,
            if snippet.is_empty() { "Not Found" } else { snippet.as_str() }
        ))
    } else if status == 401 || status == 403 {
        Err(format!(
            "HTTP {} Unauthorized from {}: check your API key in Settings -> AI agents.",
            status, host
        ))
    } else if status >= 400 {
        Err(format!(
            "HTTP {} from {}: {}",
            status,
            host,
            if snippet.is_empty() { "Server returned an error" } else { snippet.as_str() }
        ))
    } else {
        Err(format!(
            "Unexpected non-JSON response (HTTP {}) from {}: {}",
            status,
            host,
            if snippet.is_empty() { "<empty body>" } else { snippet.as_str() }
        ))
    }
}

fn call_vision_llm(
    provider: &str,
    api_key: &str,
    model: &str,
    base_url: &str,
    system_prompt: &str,
    user_prompt: &str,
    img_data: Option<(&str, &str)>,
) -> Result<String, String> {
    let (eff_prov, eff_model, eff_url) = resolve_effective_endpoint(provider, api_key, model, base_url);

    match eff_prov.as_str() {
        "anthropic" => {
            let mut content = Vec::new();
            if let Some((mime, img)) = img_data {
                content.push(serde_json::json!({
                    "type": "image",
                    "source": { "type": "base64", "media_type": mime, "data": img }
                }));
            }
            content.push(serde_json::json!({ "type": "text", "text": user_prompt }));
            let body = serde_json::json!({
                "model": eff_model,
                "max_tokens": 1024,
                "system": system_prompt,
                "messages": [{ "role": "user", "content": content }]
            })
            .to_string();
            let url = if eff_url.is_empty() {
                "https://api.anthropic.com/v1/messages".to_string()
            } else if eff_url.ends_with("/messages") {
                eff_url
            } else if eff_url.ends_with("/v1") {
                format!("{}/messages", eff_url)
            } else {
                format!("{}/v1/messages", eff_url)
            };
            let hdrs = format!(
                "Content-Type: application/json\r\nAccept: application/json\r\nAccept-Encoding: identity\r\nx-api-key: {}\r\nanthropic-version: 2023-06-01\r\n",
                api_key
            );
            let (status, resp) = winhttp_post_retry(&url, &hdrs, &body)?;
            let v = parse_json_response(status, &resp, &url)?;
            if let Some(err) = v.pointer("/error/message").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
            if let Some(arr) = v.get("content").and_then(|x| x.as_array()) {
                let joined: String = arr
                    .iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n");
                if !joined.trim().is_empty() {
                    return Ok(joined);
                }
            }
            Err("Empty response from Anthropic".to_string())
        }
        "gemini" => {
            let mut parts = vec![serde_json::json!({ "text": format!("{}\n\n{}", system_prompt, user_prompt) })];
            if let Some((mime, img)) = img_data {
                parts.push(serde_json::json!({
                    "inline_data": { "mime_type": mime, "data": img }
                }));
            }
            let body = serde_json::json!({
                "contents": [{ "role": "user", "parts": parts }],
                "generationConfig": { "temperature": 0.2, "maxOutputTokens": 1024 }
            })
            .to_string();
            let base = if eff_url.is_empty() || eff_url.contains("openai.com") {
                "https://generativelanguage.googleapis.com/v1beta".to_string()
            } else {
                eff_url
            };
            let url = format!("{}/models/{}:generateContent", base, eff_model);
            let hdrs = format!(
                "Content-Type: application/json\r\nAccept: application/json\r\nAccept-Encoding: identity\r\nx-goog-api-key: {}\r\n",
                api_key
            );
            let (status, resp) = winhttp_post_retry(&url, &hdrs, &body)?;
            let v = parse_json_response(status, &resp, &url)?;
            if let Some(err) = v.pointer("/error/message").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
            if let Some(arr) = v.pointer("/candidates/0/content/parts").and_then(|x| x.as_array()) {
                let joined: String = arr
                    .iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n");
                if !joined.trim().is_empty() {
                    return Ok(joined);
                }
            }
            Err("Empty response from Gemini".to_string())
        }
        _ => {
            // OpenAI or OpenAI-compatible (NVIDIA NIM, 9Router, OpenRouter, Ollama, LM Studio, Groq, etc.)
            let low_m = eff_model.to_ascii_lowercase();
            let text_only_model = low_m.contains("deepseek-r1")
                || low_m.contains("llama-3.3")
                || low_m.contains("llama-3.1-70b")
                || low_m.contains("llama-3.1-405b");

            let build_body = |include_img: bool| -> String {
                let user_msg = if include_img {
                    if let Some((mime, img)) = img_data {
                        serde_json::json!({
                            "role": "user",
                            "content": [
                                { "type": "text", "text": user_prompt },
                                { "type": "image_url", "image_url": { "url": format!("data:{};base64,{}", mime, img), "detail": "high" } }
                            ]
                        })
                    } else {
                        serde_json::json!({ "role": "user", "content": user_prompt })
                    }
                } else {
                    serde_json::json!({ "role": "user", "content": user_prompt })
                };
                serde_json::json!({
                    "model": eff_model,
                    "max_tokens": 1024,
                    "temperature": 0.2,
                    "messages": [
                        { "role": "system", "content": system_prompt },
                        user_msg
                    ]
                })
                .to_string()
            };

            let base = if eff_url.is_empty() {
                let def = default_base_url_for_provider(&eff_prov);
                if def.is_empty() { "https://api.openai.com/v1".to_string() } else { def.to_string() }
            } else {
                eff_url
            };
            let url = if base.ends_with("/chat/completions") {
                base
            } else if base.ends_with("/v1")
                || base.ends_with("/openai")
                || base.contains("/v1/")
                || base.contains("/api/")
            {
                format!("{}/chat/completions", base)
            } else {
                format!("{}/v1/chat/completions", base)
            };
            let mut hdrs = String::from(
                "Content-Type: application/json\r\nAccept: application/json\r\nAccept-Encoding: identity\r\n",
            );
            if !api_key.is_empty() {
                hdrs.push_str(&format!("Authorization: Bearer {}\r\n", api_key));
            }
            if url.contains("openrouter.ai") {
                hdrs.push_str("HTTP-Referer: https://windock.local\r\nX-Title: WinDock\r\n");
            }

            let want_img = img_data.is_some() && !text_only_model;
            let body = build_body(want_img);
            let (mut status, mut resp) = winhttp_post_retry(&url, &hdrs, &body)?;
            // If a text-only model rejects multimodal image_url (400/422), automatically retry once as plain text!
            if want_img && (status == 400 || status == 422) {
                let rl = resp.to_ascii_lowercase();
                if rl.contains("image") || rl.contains("vision") || rl.contains("multimodal") || rl.contains("content") {
                    let body_txt = build_body(false);
                    if let Ok((st2, r2)) = winhttp_post_retry(&url, &hdrs, &body_txt) {
                        status = st2;
                        resp = r2;
                    }
                }
            }
            let v = parse_json_response(status, &resp, &url)?;
            if let Some(err) = v.pointer("/error/message").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
            if let Some(msg_content) = v.pointer("/choices/0/message/content") {
                if let Some(s) = msg_content.as_str() {
                    if !s.trim().is_empty() {
                        return Ok(s.to_string());
                    }
                } else if let Some(arr) = msg_content.as_array() {
                    let joined: String = arr
                        .iter()
                        .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !joined.trim().is_empty() {
                        return Ok(joined);
                    }
                }
            }
            Err("Empty response from OpenAI-compatible API".to_string())
        }
    }
}

pub fn winhttp_post_bytes(url: &str, headers: &str, body_bytes: &[u8]) -> Result<(u32, Vec<u8>), String> {
    winhttp_request_bytes("POST", url, headers, body_bytes)
}

pub fn winhttp_request_bytes(method: &str, url: &str, headers: &str, body_bytes: &[u8]) -> Result<(u32, Vec<u8>), String> {
    let trimmed = url.trim();
    let https = trimmed.starts_with("https://");
    let rest = trimmed
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let (host_port, path) = rest
        .split_once('/')
        .map(|(h, p)| (h, format!("/{}", p)))
        .unwrap_or((rest, "/".into()));
    let (host, port) = if let Some((h, p)) = host_port.rsplit_once(':') {
        (h, p.parse::<u16>().unwrap_or(if https { 443 } else { 80 }))
    } else {
        (host_port, if https { 443 } else { 80 })
    };
    if host.is_empty() {
        return Err("Invalid API URL: empty hostname.".into());
    }

    unsafe {
        let ua = HSTRING::from("WinDock/1.0");
        let h_session = WinHttpOpen(&ua, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if h_session.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        let _ = WinHttpSetTimeouts(h_session, 10_000, 15_000, 30_000, 60_000);
        let h_host = HSTRING::from(host);
        let h_conn = WinHttpConnect(h_session, &h_host, port, 0);
        if h_conn.is_null() {
            let _ = WinHttpCloseHandle(h_session);
            return Err(format!("Could not connect to {}:{}", host, port));
        }
        let verb = HSTRING::from(method);
        let h_path = HSTRING::from(path);
        let flags = if https { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let h_req = WinHttpOpenRequest(h_conn, &verb, &h_path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags);
        if h_req.is_null() {
            let _ = WinHttpCloseHandle(h_conn);
            let _ = WinHttpCloseHandle(h_session);
            return Err("WinHttpOpenRequest failed".into());
        }
        let hdr = HSTRING::from(headers);
        let mut body = Vec::new();
        let mut status_code: u32 = 0;
        let opt_ptr = if body_bytes.is_empty() {
            None
        } else {
            Some(body_bytes.as_ptr() as _)
        };
        let ok = WinHttpSendRequest(
            h_req,
            if headers.is_empty() { None } else { Some(hdr.as_wide()) },
            opt_ptr,
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        )
        .is_ok()
            && WinHttpReceiveResponse(h_req, std::ptr::null_mut()).is_ok();
        if ok {
            let mut status_sz = std::mem::size_of::<u32>() as u32;
            let _ = WinHttpQueryHeaders(
                h_req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status_code as *mut u32 as *mut _),
                &mut status_sz,
                std::ptr::null_mut(),
            );
            loop {
                let mut avail = 0u32;
                if WinHttpQueryDataAvailable(h_req, &mut avail).is_err() || avail == 0 {
                    break;
                }
                let mut chunk = vec![0u8; avail.min(16384) as usize];
                let mut read = 0u32;
                if WinHttpReadData(h_req, chunk.as_mut_ptr() as _, chunk.len() as u32, &mut read).is_err() || read == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..read as usize]);
                if body.len() > 4 * 1024 * 1024 {
                    break;
                }
            }
        }
        let _ = WinHttpCloseHandle(h_req);
        let _ = WinHttpCloseHandle(h_conn);
        let _ = WinHttpCloseHandle(h_session);
        if !ok {
            Err(format!("Network error contacting {}:{}. Check internet connection or Base URL.", host, port))
        } else {
            Ok((status_code, body))
        }
    }
}

fn winhttp_post(url: &str, headers: &str, json_body: &str) -> Result<(u32, String), String> {
    let (status, bytes) = winhttp_post_bytes(url, headers, json_body.as_bytes())?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok((status, text))
}

fn winhttp_post_retry(url: &str, headers: &str, json_body: &str) -> Result<(u32, String), String> {
    let mut last_err = None;
    for attempt in 0..3 {
        if AI_CANCEL.load(Ordering::SeqCst) {
            return Err("Cancelled by user".into());
        }
        match winhttp_post(url, headers, json_body) {
            Ok((status, body)) => {
                let retryable = matches!(status, 429 | 500 | 502 | 503 | 504);
                if !retryable || attempt == 2 {
                    return Ok((status, body));
                }
            }
            Err(e) => {
                if attempt == 2 {
                    return Err(e);
                }
                last_err = Some(e);
            }
        }
        let wait_ms = if attempt == 0 { 800 } else { 1800 };
        for _ in 0..(wait_ms / 80) {
            if AI_CANCEL.load(Ordering::SeqCst) {
                return Err("Cancelled by user".into());
            }
            thread::sleep(Duration::from_millis(80));
        }
    }
    Err(last_err.unwrap_or_else(|| "Request failed".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_fenced_and_wrapped_json_actions() {
        let fenced = "```json\n{\"thought\":\"open site\",\"action\":\"open\",\"target\":\"https://example.com\"}\n```";
        let v1 = extract_json_object(fenced).expect("fenced json");
        assert_eq!(v1["action"], "open");
        assert_eq!(v1["target"], "https://example.com");

        let wrapped = "Sure, here is the step:\n{\"action\":\"batch\",\"steps\":[{\"action\":\"click\",\"x\":10,\"y\":20},{\"action\":\"paste\",\"text\":\"hi\"}]}\nDone!";
        let v2 = extract_json_object(wrapped).expect("wrapped batch json");
        assert_eq!(v2["action"], "batch");
        assert_eq!(v2["steps"].as_array().unwrap().len(), 2);
    }
}
