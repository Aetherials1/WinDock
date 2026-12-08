use crate::core::state::{
    notify_ui_wakeup, now_epoch, AgentSession, AgentStatus, HudKind, SharedState,
};
use crate::core::theme::{
    COLOR_AMBER, COLOR_ANTIGRAVITY, COLOR_CLAUDE, COLOR_CODEX, COLOR_GREEN, COLOR_HERMES,
    COLOR_RED, Rgba,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VIRTUAL_KEY, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

pub const MARKER_BEGIN: &str =
    "# WinDock: begin (AI agents on the island; Disconnect in WinDock removes this)";
pub const MARKER_END: &str = "# WinDock: end";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentProvider {
    Claude,
    Codex,
    Antigravity,
    Hermes,
}

impl AgentProvider {
    #[allow(dead_code)]
    pub const ALL: &'static [AgentProvider] = &[
        Self::Claude,
        Self::Codex,
        Self::Antigravity,
        Self::Hermes,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
            Self::Hermes => "hermes",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
            Self::Hermes => "Hermes",
        }
    }

    pub fn color(self) -> Rgba {
        match self {
            Self::Claude => COLOR_CLAUDE,
            Self::Codex => COLOR_CODEX,
            Self::Antigravity => COLOR_ANTIGRAVITY,
            Self::Hermes => COLOR_HERMES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentHookStatus {
    Connected,
    NotConnected,
    NotFound,
}

fn home_dir() -> PathBuf {
    std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

pub fn agent_config_paths(provider: AgentProvider) -> (PathBuf, PathBuf) {
    let h = home_dir();
    match provider {
        AgentProvider::Claude => (h.join(".claude"), h.join(".claude").join("settings.json")),
        AgentProvider::Codex => (h.join(".codex"), h.join(".codex").join("hooks.json")),
        AgentProvider::Antigravity => (
            h.join(".gemini").join("config"),
            h.join(".gemini").join("config").join("hooks.json"),
        ),
        AgentProvider::Hermes => (h.join(".hermes"), h.join(".hermes").join("config.yaml")),
    }
}

pub fn detect_agent_status(provider: AgentProvider) -> AgentHookStatus {
    let (dir, cfg) = agent_config_paths(provider);
    if !dir.exists() {
        // For Antigravity also accept ~/.gemini/antigravity
        if provider == AgentProvider::Antigravity
            && home_dir().join(".gemini").join("antigravity").exists()
        {
            // installed, check config file below
        } else {
            return AgentHookStatus::NotFound;
        }
    }
    if let Ok(text) = fs::read_to_string(&cfg) {
        let needle = format!("/agent?source={}", provider.id());
        if text.contains(&needle) || text.contains("\"windock\"") || text.contains(MARKER_BEGIN) {
            return AgentHookStatus::Connected;
        }
    }
    if provider == AgentProvider::Codex {
        let toml = dir.join("config.toml");
        if let Ok(text) = fs::read_to_string(&toml) {
            if text.contains(MARKER_BEGIN) || text.contains("/agent?source=codex") {
                return AgentHookStatus::Connected;
            }
        }
    }
    AgentHookStatus::NotConnected
}

fn backup_once(path: &Path) {
    if path.exists() {
        let mut bak = path.as_os_str().to_os_string();
        bak.push(".windock-backup");
        let bak_path = PathBuf::from(bak);
        if !bak_path.exists() {
            let _ = fs::copy(path, bak_path);
        }
    }
}

/// Writes WinDock's exact hook entries for Claude Code, Codex, Antigravity, or Hermes
/// after safely backing up the file to `<file>.windock-backup`.
pub fn connect_agent(provider: AgentProvider, port: u16) -> Result<String, String> {
    let (dir, cfg) = agent_config_paths(provider);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    backup_once(&cfg);

    let agy_cmd = format!(
        "cmd /c \"curl.exe -s -m 2 -H \\\"Expect:\\\" --data-binary @- \\\"http://127.0.0.1:{}/agent?source={}\\\" >nul 2>&1 & echo {{}}\"",
        port,
        provider.id()
    );
    let cli_cmd = format!(
        "cmd /c \"curl.exe -s -m 2 -H \\\"Expect:\\\" --data-binary @- \\\"http://127.0.0.1:{}/agent?source={}\\\" >nul 2>&1 & exit /b 0\"",
        port,
        provider.id()
    );

    match provider {
        AgentProvider::Antigravity => {
            let mut root: serde_json::Value = fs::read_to_string(&cfg)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            if let Some(obj) = root.as_object_mut() {
                obj.insert(
                    "windock".to_string(),
                    serde_json::json!({
                        "enabled": true,
                        "SessionStart": [
                            { "type": "command", "command": agy_cmd, "timeout": 4 }
                        ],
                        "PreInvocation": [
                            { "type": "command", "command": agy_cmd, "timeout": 4 }
                        ],
                        "PostToolUse": [
                            {
                                "matcher": "*",
                                "hooks": [
                                    { "type": "command", "command": agy_cmd, "timeout": 4 }
                                ]
                            }
                        ],
                        "PostInvocation": [
                            { "type": "command", "command": agy_cmd, "timeout": 4 }
                        ],
                        "Stop": [
                            { "type": "command", "command": agy_cmd, "timeout": 4 }
                        ]
                    }),
                );
            }
            let out = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
            fs::write(&cfg, out).map_err(|e| e.to_string())?;
        }
        AgentProvider::Claude | AgentProvider::Codex => {
            let mut root: serde_json::Value = fs::read_to_string(&cfg)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            let hooks = root
                .as_object_mut()
                .ok_or("Invalid JSON")?
                .entry("hooks")
                .or_insert_with(|| serde_json::json!({}));
            let events = [
                "SessionStart",
                "UserPromptSubmit",
                "PreToolUse",
                "PostToolUse",
                "Notification",
                "Stop",
                "SessionEnd",
            ];
            let needle = format!("/agent?source={}", provider.id());
            if let Some(hobj) = hooks.as_object_mut() {
                for ev in events {
                    let arr = hobj
                        .entry(ev)
                        .or_insert_with(|| serde_json::json!([]))
                        .as_array_mut();
                    if let Some(list) = arr {
                        // Replace any older WinDock hook entry cleanly so reconnecting upgrades it!
                        list.retain(|item| !item.to_string().contains(&needle));
                        let mut entry = serde_json::json!({
                            "hooks": [
                                {
                                    "type": "command",
                                    "command": cli_cmd,
                                    "timeout": 4
                                }
                            ]
                        });
                        if matches!(ev, "PreToolUse" | "PostToolUse") {
                            entry["matcher"] = serde_json::json!("*");
                        }
                        list.push(entry);
                    }
                }
            }
            let out = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
            fs::write(&cfg, out).map_err(|e| e.to_string())?;
        }
        AgentProvider::Hermes => {
            let mut text = fs::read_to_string(&cfg).unwrap_or_default();
            if !text.contains(MARKER_BEGIN) {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&format!(
                    "{}\nhooks:\n  windock_endpoint: \"http://127.0.0.1:{}/agent?source=hermes\"\n{}\n",
                    MARKER_BEGIN, port, MARKER_END
                ));
                fs::write(&cfg, text).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(format!("Connected {}", provider.display_name()))
}

/// Removes ONLY WinDock's own entries from the agent's config file
pub fn disconnect_agent(provider: AgentProvider) -> Result<String, String> {
    let (dir, cfg) = agent_config_paths(provider);
    if !cfg.exists() && provider != AgentProvider::Codex {
        return Ok("Not connected".into());
    }
    let needle = format!("/agent?source={}", provider.id());
    match provider {
        AgentProvider::Antigravity => {
            if let Ok(raw) = fs::read_to_string(&cfg) {
                if let Ok(mut root) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = root.as_object_mut() {
                        obj.remove("windock");
                    }
                    let out = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
                    fs::write(&cfg, out).map_err(|e| e.to_string())?;
                }
            }
        }
        AgentProvider::Claude | AgentProvider::Codex => {
            if let Ok(raw) = fs::read_to_string(&cfg) {
                if let Ok(mut root) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(hobj) = root.get_mut("hooks").and_then(|v| v.as_object_mut()) {
                        for (_, arr_val) in hobj.iter_mut() {
                            if let Some(list) = arr_val.as_array_mut() {
                                list.retain(|item| !item.to_string().contains(&needle));
                            }
                        }
                    }
                    let out = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
                    fs::write(&cfg, out).map_err(|e| e.to_string())?;
                }
            }
            if provider == AgentProvider::Codex {
                strip_marker_block(&dir.join("config.toml"));
            }
        }
        AgentProvider::Hermes => {
            strip_marker_block(&cfg);
        }
    }
    Ok(format!("Disconnected {}", provider.display_name()))
}

fn strip_marker_block(path: &Path) {
    let Ok(text) = fs::read_to_string(path) else { return };
    if !text.contains(MARKER_BEGIN) {
        return;
    }
    let mut out = String::new();
    let mut skipping = false;
    for line in text.lines() {
        if line.trim() == MARKER_BEGIN {
            skipping = true;
            continue;
        }
        if skipping {
            if line.trim() == MARKER_END {
                skipping = false;
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    let _ = fs::write(path, out);
}

pub fn custom_agent_snippet(name: &str, port: u16) -> String {
    let enc = name.replace(' ', "%20");
    format!(
        "curl.exe -s -m 2 -H \"Content-Type: application/json\" -d '{{\"status\":\"working\",\"detail\":\"Running task\"}}' \"http://127.0.0.1:{}/agent?source={}\"",
        port, enc
    )
}

/// Fires a live working -> done test animation for a custom agent on the island!
pub fn fire_custom_agent_test(state: SharedState, name: String) {
    thread::spawn(move || {
        ingest_agent_hook_payload(
            &state,
            Some(&name),
            r#"{"event":"working","tool_name":"Bash","detail":"Testing the connection","task":"Connection test"}"#,
        );
        thread::sleep(Duration::from_millis(2200));
        ingest_agent_hook_payload(
            &state,
            Some(&name),
            r#"{"event":"done","detail":"Finished just now","task":"Connection test"}"#,
        );
    });
}

/// Ingests BOTH native hook stdin JSON payloads (Claude Code / Codex / Antigravity / Hermes)
/// AND custom agent JSON payloads at `POST /agent?source=...`!
pub fn ingest_agent_hook_payload(state: &SharedState, query_source: Option<&str>, body: &str) {
    let json: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);

    let raw_source = query_source
        .filter(|s| !s.is_empty())
        .or_else(|| json.get("source").and_then(|v| v.as_str()))
        .or_else(|| json.get("agent").and_then(|v| v.as_str()))
        .unwrap_or("Agent");

    let (kind, display_name) = match raw_source.to_ascii_lowercase().as_str() {
        "claude" | "claude-code" | "claude code" => ("claude".to_string(), "Claude Code".to_string()),
        "codex" | "openai-codex" => ("codex".to_string(), "Codex".to_string()),
        "antigravity" | "agy" => ("antigravity".to_string(), "Antigravity".to_string()),
        "hermes" => ("hermes".to_string(), "Hermes".to_string()),
        _ => ("custom".to_string(), raw_source.to_string()),
    };

    // Enforce WinDock's security gate: only built-in or explicitly registered custom agents are accepted!
    if kind == "custom" {
        if let Ok(st) = state.read() {
            if !st.settings.agents_enabled {
                return;
            }
            let allowed = st.settings.custom_agents.is_empty()
                || st
                    .settings
                    .custom_agents
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(&display_name));
            if !allowed {
                return;
            }
        }
    }

    let hook_ev = json
        .get("hookEventName")
        .or_else(|| json.get("hook_event_name"))
        .or_else(|| json.get("event"))
        .or_else(|| json.get("status"))
        .and_then(|v| v.as_str())
        .unwrap_or("working");

    let tool_name = json
        .pointer("/toolCall/name")
        .or_else(|| json.get("tool_name"))
        .or_else(|| json.get("tool"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let notif_type = json
        .get("notification_type")
        .or_else(|| json.get("notificationType"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let session_id = json
        .get("conversationId")
        .or_else(|| json.get("session_id"))
        .or_else(|| json.get("sessionId"))
        .or_else(|| json.get("conversation_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{}-default", kind));

    let cwd = json
        .get("cwd")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| json.pointer("/workspacePaths/0").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();

    let transcript_path = json
        .get("transcriptPath")
        .or_else(|| json.get("transcript_path"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let term_reason = json
        .get("terminationReason")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let error_msg = json
        .get("error")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let (tool_label, tool_cat) = classify_tool(tool_name);

    let status = if tool_cat == "asking"
        || notif_type.contains("permission")
        || notif_type.contains("elicitation")
        || hook_ev.eq_ignore_ascii_case("PermissionRequest")
        || hook_ev.eq_ignore_ascii_case("waiting")
        || hook_ev.eq_ignore_ascii_case("needs_you")
        || hook_ev.eq_ignore_ascii_case("Notification")
    {
        AgentStatus::Waiting
    } else if hook_ev.eq_ignore_ascii_case("Stop")
        || hook_ev.eq_ignore_ascii_case("done")
        || hook_ev.eq_ignore_ascii_case("finished")
        || hook_ev.eq_ignore_ascii_case("SessionEnd")
    {
        if error_msg.is_some() || term_reason.eq_ignore_ascii_case("ERROR") {
            AgentStatus::Error
        } else {
            AgentStatus::Done
        }
    } else if hook_ev.eq_ignore_ascii_case("error")
        || hook_ev.eq_ignore_ascii_case("PostToolUseFailure")
        || error_msg.is_some()
    {
        AgentStatus::Error
    } else if hook_ev.eq_ignore_ascii_case("listening")
        || hook_ev.eq_ignore_ascii_case("idle")
        || hook_ev.eq_ignore_ascii_case("SessionStart")
    {
        AgentStatus::Listening
    } else {
        AgentStatus::Working
    };

    let detail = error_msg
        .map(|s| s.to_string())
        .or_else(|| {
            json.get("detail")
                .or_else(|| json.get("message"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string())
        })
        .or_else(|| extract_tool_detail(&json, tool_label))
        .unwrap_or_else(|| match status {
            AgentStatus::Waiting => format!("{} needs you", display_name),
            AgentStatus::Done => "Finished just now".to_string(),
            AgentStatus::Error => "Stopped with an error".to_string(),
            AgentStatus::Listening => "Ready for you".to_string(),
            AgentStatus::Working => {
                if !tool_label.is_empty() {
                    tool_label.to_string()
                } else {
                    "Working".to_string()
                }
            }
        });

    let title = json
        .get("task")
        .or_else(|| json.get("lastUserInput"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().replace(['\r', '\n'], " "))
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(36).collect::<String>())
        .or_else(|| {
            if !cwd.is_empty() {
                Path::new(&cwd)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            } else {
                None
            }
        })
        .unwrap_or_else(|| display_name.clone());

    let msgs = transcript_path
        .as_deref()
        .map(read_transcript_tail)
        .unwrap_or_default();

    let matched_hwnd = find_agent_window_hwnd(&kind, &title, state);

    if let Ok(mut st) = state.write() {
        if !st.settings.agents_enabled {
            return;
        }
        let prev_status;
        if let Some(existing) = st
            .agents
            .iter_mut()
            .find(|a| a.id == session_id || (a.kind == kind && a.name == display_name))
        {
            prev_status = Some(existing.status);
            existing.status = status;
            existing.tool_label = tool_label.to_string();
            existing.detail = detail.clone();
            if !title.is_empty() {
                existing.title = title;
            }
            if !cwd.is_empty() {
                existing.cwd = cwd;
            }
            if transcript_path.is_some() {
                existing.transcript_path = transcript_path;
            }
            if !msgs.is_empty() {
                existing.last_messages = msgs;
            }
            match tool_cat {
                "edit" => existing.files_edited = existing.files_edited.saturating_add(1),
                "read" => existing.files_read = existing.files_read.saturating_add(1),
                "cmd" => existing.commands_run = existing.commands_run.saturating_add(1),
                "search" => existing.searches = existing.searches.saturating_add(1),
                "web" => existing.web_lookups = existing.web_lookups.saturating_add(1),
                _ => {}
            }
            if matched_hwnd != 0 {
                existing.window_hwnd = matched_hwnd;
            }
            existing.updated_epoch = now_epoch();
        } else {
            prev_status = None;
            st.agents.insert(
                0,
                AgentSession {
                    id: session_id,
                    kind: kind.clone(),
                    name: display_name.clone(),
                    title,
                    status,
                    tool_label: tool_label.to_string(),
                    detail: detail.clone(),
                    cwd,
                    transcript_path,
                    last_messages: msgs,
                    files_edited: u32::from(tool_cat == "edit"),
                    files_read: u32::from(tool_cat == "read"),
                    commands_run: u32::from(tool_cat == "cmd"),
                    searches: u32::from(tool_cat == "search"),
                    web_lookups: u32::from(tool_cat == "web"),
                    updated_epoch: now_epoch(),
                    window_hwnd: matched_hwnd,
                },
            );
            if st.agents.len() > 16 {
                st.agents.truncate(16);
            }
        }

        if status == AgentStatus::Waiting && prev_status != Some(AgentStatus::Waiting) {
            let hud_title = if tool_cat == "asking" {
                format!("{} is asking something", display_name)
            } else {
                format!("{} needs you", display_name)
            };
            st.push_hud(HudKind::Notification, hud_title, detail, None, Some(COLOR_AMBER), 4800);
        } else if status == AgentStatus::Done
            && prev_status != Some(AgentStatus::Done)
            && st.settings.agents_notify_done
        {
            st.push_hud(
                HudKind::Notification,
                format!("{} finished", display_name),
                detail,
                None,
                Some(COLOR_GREEN),
                3200,
            );
        } else if status == AgentStatus::Error && prev_status != Some(AgentStatus::Error) {
            st.push_hud(
                HudKind::Notification,
                format!("{} stopped", display_name),
                detail,
                None,
                Some(COLOR_RED),
                4200,
            );
        }
        st.needs_redraw = true;
    }
    notify_ui_wakeup();
}

fn classify_tool(name: &str) -> (&'static str, &'static str) {
    let l = name.to_ascii_lowercase();
    if l.is_empty() {
        return ("", "");
    }
    if l.contains("ask") || l.contains("question") || l.contains("elicit") {
        ("Asking", "asking")
    } else if l.contains("edit") || l.contains("write") || l.contains("replace") || l.contains("patch") {
        ("Editing", "edit")
    } else if l.contains("read") || l.contains("view") || l.contains("cat") {
        ("Reading", "read")
    } else if l.contains("bash") || l.contains("command") || l.contains("shell") || l.contains("exec") || l.contains("terminal") {
        ("A command", "cmd")
    } else if l.contains("grep") || l.contains("glob") || l.contains("find") || l.contains("search_code") {
        ("Searching the code", "search")
    } else if l.contains("web") || l.contains("fetch") || l.contains("browser") {
        ("On the web", "web")
    } else if l.contains("subagent") || l.contains("agent") || l.contains("task") {
        ("A subagent", "sub")
    } else if l.contains("plan") || l.contains("todo") || l.contains("step") {
        ("Planning", "plan")
    } else {
        ("A tool", "other")
    }
}

fn extract_tool_detail(json: &serde_json::Value, tool_label: &str) -> Option<String> {
    let inp = json
        .pointer("/toolCall/args")
        .or_else(|| json.get("tool_input"))
        .or_else(|| json.get("input"))?;
    let val = inp
        .get("file_path")
        .or_else(|| inp.get("Path"))
        .or_else(|| inp.get("path"))
        .or_else(|| inp.get("command"))
        .or_else(|| inp.get("CommandLine"))
        .or_else(|| inp.get("pattern"))
        .or_else(|| inp.get("query"))
        .and_then(|v| v.as_str())?;
    let short = if val.contains('\\') || val.contains('/') {
        Path::new(val)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| val.to_string())
    } else {
        val.chars().take(48).collect()
    };
    if tool_label.is_empty() {
        Some(short)
    } else {
        Some(format!("{} · {}", tool_label, short))
    }
}

/// Reads ONLY the last 32 KB of a transcript file (instead of loading 50MB files into RAM!)
fn read_transcript_tail(path: &str) -> Vec<(String, String)> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else {
        return Vec::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        return Vec::new();
    }
    let start = len.saturating_sub(32_768);
    if start > 0 && f.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::with_capacity((len - start).min(32_768) as usize);
    if f.read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&buf);
    let mut out = Vec::new();
    for line in raw.lines().rev().take(40) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let role = v
            .get("role")
            .or_else(|| v.pointer("/message/role"))
            .or_else(|| v.get("type"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let text = v
            .get("text")
            .or_else(|| v.get("content"))
            .or_else(|| v.pointer("/message/content"))
            .and_then(|x| {
                if let Some(s) = x.as_str() {
                    Some(s.to_string())
                } else if let Some(arr) = x.as_array() {
                    arr.iter()
                        .find_map(|item| item.get("text").and_then(|t| t.as_str()))
                        .map(|s| s.to_string())
                } else {
                    None
                }
            });
        if let Some(t) = text {
            let clean = t.trim().replace('\n', " ");
            if !clean.is_empty() {
                let lbl = if role.eq_ignore_ascii_case("user") || role.eq_ignore_ascii_case("human") {
                    "You"
                } else {
                    "Agent"
                };
                out.push((lbl.to_string(), clean.chars().take(120).collect()));
                if out.len() >= 4 {
                    break;
                }
            }
        }
    }
    out.reverse();
    out
}

fn find_agent_window_hwnd(kind: &str, title: &str, state: &SharedState) -> isize {
    let Ok(st) = state.read() else { return 0 };
    let tl = title.to_ascii_lowercase();
    for w in &st.open_windows {
        let p = w.process_name.to_ascii_lowercase();
        let wt = w.title.to_ascii_lowercase();
        if kind == "antigravity" && (p.contains("antigravity") || wt.contains("antigravity")) {
            return w.hwnd;
        }
        if !tl.is_empty() && wt.contains(&tl) {
            return w.hwnd;
        }
        if p.contains("windowsterminal")
            || p.contains("code")
            || p.contains("cursor")
            || p.contains("wezterm")
            || p.contains("alacritty")
            || p.contains("pwsh")
            || p.contains("powershell")
            || p.contains("cmd")
        {
            return w.hwnd;
        }
    }
    0
}

/// Exact WinDock `KeyStepKind` implementation: focuses agent terminal and types Unicode text + Enter!
pub fn send_terminal_reply(hwnd_raw: isize, text: &str) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    unsafe {
        let hwnd = HWND(hwnd_raw as _);
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if !SetForegroundWindow(hwnd).as_bool() {
            return false;
        }
    }
    thread::sleep(Duration::from_millis(90));
    let mut inputs: Vec<INPUT> = Vec::with_capacity(text.len() * 2 + 2);
    for unit in text.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    // Enter key
    inputs.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_RETURN,
                wScan: 0,
                dwFlags: Default::default(),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
    inputs.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_RETURN,
                wScan: 0,
                dwFlags: KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) > 0
    }
}

pub fn send_terminal_escape(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    unsafe {
        let hwnd = HWND(hwnd_raw as _);
        let _ = SetForegroundWindow(hwnd);
        thread::sleep(Duration::from_millis(60));
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_ESCAPE,
                        wScan: 0,
                        dwFlags: Default::default(),
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_ESCAPE,
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
        ];
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) > 0
    }
}

/// Passively discovers recently active local Antigravity, Claude Code & Codex sessions
/// (scans ALL brain folders sorted by most-recent mtime every 4s - never misses active sessions!)
pub struct AgyTranscriptSnapshot {
    pub tool_label: String,
    pub detail: String,
    pub status: AgentStatus,
    pub last_messages: Vec<(String, String)>,
    pub files_edited: u32,
    pub files_read: u32,
    pub commands_run: u32,
    pub searches: u32,
}

fn summarize_tool_call(name: &str, args: &serde_json::Value) -> (String, String, Option<AgentStatus>) {
    let low = name.to_ascii_lowercase();
    let basename = |p: &str| -> String {
        Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.to_string())
    };
    if low == "update_focus" {
        let f = args.get("focus").and_then(|v| v.as_str()).unwrap_or("").trim();
        if !f.is_empty() {
            return ("Focus".into(), f.chars().take(64).collect(), Some(AgentStatus::Working));
        }
    }
    if low == "update_steps" {
        if let Some(arr) = args.get("steps").and_then(|v| v.as_array()) {
            let total = arr.len();
            let done = arr.iter().filter(|s| s.get("status").and_then(|x| x.as_str()) == Some("done")).count();
            if let Some(cur) = arr.iter().find(|s| s.get("status").and_then(|x| x.as_str()) == Some("in_progress")) {
                let title = cur.get("title").and_then(|x| x.as_str()).unwrap_or("Working");
                return (
                    format!("Step {}/{}", (done + 1).min(total.max(1)), total.max(1)),
                    title.chars().take(54).collect(),
                    Some(AgentStatus::Working),
                );
            }
        }
    }
    if low.contains("ask_question") {
        let q = args
            .pointer("/questions/0/question")
            .and_then(|x| x.as_str())
            .unwrap_or("Waiting for your answer");
        return ("Asking".into(), q.chars().take(54).collect(), Some(AgentStatus::Waiting));
    }
    if low == "enter_plan_mode" {
        return ("Planning".into(), "Reviewing plan & next steps".into(), Some(AgentStatus::Working));
    }
    if low == "exit_plan_mode" {
        return ("Executing".into(), "Starting plan execution".into(), Some(AgentStatus::Working));
    }
    if low.contains("edit_file") || low.contains("write_file") {
        let p = args.get("Path").or_else(|| args.get("path")).and_then(|v| v.as_str()).unwrap_or("");
        let lbl = if low.contains("write") { "Writing" } else { "Editing" };
        let det = if p.is_empty() { lbl.into() } else { format!("{} {}", lbl, basename(p)) };
        return (lbl.into(), det, Some(AgentStatus::Working));
    }
    if low.contains("read_file") {
        let p = args.get("Path").or_else(|| args.get("path")).and_then(|v| v.as_str()).unwrap_or("");
        let det = if p.is_empty() { "Reading file".into() } else { format!("Reading {}", basename(p)) };
        return ("Reading".into(), det, Some(AgentStatus::Working));
    }
    if low.contains("run_command") {
        let s = args
            .get("toolSummary")
            .and_then(|v| v.as_str())
            .filter(|x| !x.trim().is_empty())
            .map(|x| x.to_string())
            .or_else(|| {
                args.get("CommandLine")
                    .and_then(|v| v.as_str())
                    .map(|c| c.lines().next().unwrap_or(c).trim().chars().take(36).collect())
            })
            .unwrap_or_else(|| "Running command".into());
        return ("Running".into(), s, Some(AgentStatus::Working));
    }
    if low.contains("search_web") {
        let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("web");
        return ("Web".into(), format!("Searching {}", q.chars().take(42).collect::<String>()), Some(AgentStatus::Working));
    }
    if low.contains("invoke_subagent") {
        let r = args.get("Role").and_then(|v| v.as_str()).unwrap_or("Subagent");
        return ("Subagent".into(), format!("Running {}", r), Some(AgentStatus::Working));
    }
    let (lbl, _) = classify_tool(name);
    let clean_lbl = if lbl.is_empty() { "Working".to_string() } else { lbl.to_string() };
    let det = extract_tool_detail(args, &clean_lbl).unwrap_or_else(|| clean_lbl.clone());
    (clean_lbl, det, None)
}

/// Parses only the last 48 KB of an Antigravity `transcript.jsonl` to extract live verbose focus/tool activity.
pub fn parse_antigravity_transcript_tail(path: &str, active_now: bool) -> AgyTranscriptSnapshot {
    use std::io::{Read, Seek, SeekFrom};
    let mut snap = AgyTranscriptSnapshot {
        tool_label: if active_now { "Working".into() } else { String::new() },
        detail: if active_now { "Active conversation".into() } else { "Ready for you".into() },
        status: if active_now { AgentStatus::Working } else { AgentStatus::Listening },
        last_messages: Vec::new(),
        files_edited: 0,
        files_read: 0,
        commands_run: 0,
        searches: 0,
    };
    let Ok(mut f) = fs::File::open(path) else {
        return snap;
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        return snap;
    }
    let start = len.saturating_sub(49_152);
    if start > 0 && f.seek(SeekFrom::Start(start)).is_err() {
        return snap;
    }
    let mut buf = Vec::with_capacity((len - start).min(49_152) as usize);
    if f.read_to_end(&mut buf).is_err() {
        return snap;
    }
    let raw = String::from_utf8_lossy(&buf);
    let mut msgs: Vec<(String, String)> = Vec::new();
    let mut latest_tool: Option<(String, String, Option<AgentStatus>)> = None;
    let mut latest_think: Option<String> = None;

    for line in raw.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let role = v
            .get("role")
            .or_else(|| v.pointer("/message/role"))
            .or_else(|| v.get("type"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let source = v.get("source").and_then(|x| x.as_str()).unwrap_or("");

        if let Some(tcs) = v.get("tool_calls").and_then(|x| x.as_array()) {
            for tc in tcs {
                let tname = tc.get("name").and_then(|x| x.as_str()).unwrap_or("");
                let (_, bucket) = classify_tool(tname);
                match bucket {
                    "edit" => snap.files_edited += 1,
                    "read" => snap.files_read += 1,
                    "cmd" => snap.commands_run += 1,
                    "search" | "web" => snap.searches += 1,
                    _ => {}
                }
                let args = tc.get("args").or_else(|| tc.get("arguments")).unwrap_or(&serde_json::Value::Null);
                let parsed = summarize_tool_call(tname, args);
                if !parsed.1.is_empty() {
                    latest_tool = Some(parsed);
                }
            }
        }

        if let Some(think) = v.get("thinking").and_then(|x| x.as_str()) {
            let first_sent: String = think
                .trim()
                .replace('\n', " ")
                .split(". ")
                .next()
                .unwrap_or("")
                .trim()
                .chars()
                .take(64)
                .collect();
            if !first_sent.is_empty() {
                latest_think = Some(first_sent);
            }
        }

        let text = v
            .get("text")
            .or_else(|| v.get("content"))
            .or_else(|| v.pointer("/message/content"))
            .and_then(|x| {
                if let Some(s) = x.as_str() {
                    Some(s.to_string())
                } else if let Some(arr) = x.as_array() {
                    arr.iter()
                        .find_map(|item| item.get("text").and_then(|t| t.as_str()))
                        .map(|s| s.to_string())
                } else {
                    None
                }
            });
        if let Some(t) = text {
            let clean = t.trim().replace('\n', " ");
            if !clean.is_empty() && !clean.starts_with("Created At:") {
                let lbl = if role.eq_ignore_ascii_case("user")
                    || role.eq_ignore_ascii_case("human")
                    || source.eq_ignore_ascii_case("USER")
                {
                    "You"
                } else {
                    "Agent"
                };
                msgs.push((lbl.to_string(), clean.chars().take(120).collect()));
                if msgs.len() > 4 {
                    msgs.remove(0);
                }
            }
        }
    }

    snap.last_messages = msgs;
    if active_now {
        if let Some((lbl, det, st_opt)) = latest_tool {
            snap.tool_label = lbl;
            snap.detail = det;
            if let Some(st_v) = st_opt {
                snap.status = st_v;
            }
        } else if let Some(th) = latest_think {
            snap.tool_label = "Thinking".into();
            snap.detail = th;
            snap.status = AgentStatus::Working;
        } else if let Some((_, last_m)) = snap.last_messages.last() {
            snap.detail = last_m.chars().take(54).collect();
        }
    } else if let Some((_, last_m)) = snap.last_messages.last() {
        snap.detail = last_m.chars().take(54).collect();
    }
    snap
}

pub fn spawn_agent_session_scanner(state: SharedState) {
    thread::Builder::new()
        .name("np-agent-scan".into())
        .spawn(move || {
            let agy_brain = home_dir().join(".gemini").join("antigravity").join("brain");
            let claude_sessions = home_dir().join(".claude").join("sessions");
            let codex_sessions = home_dir().join(".codex").join("sessions");
            let mut seen_sigs: std::collections::HashMap<String, (u64, u64)> = std::collections::HashMap::new();
            loop {
                let enabled = state.read().map(|s| s.settings.agents_enabled).unwrap_or(false);
                let mut changed = false;
                let mut any_recent = false;
                if enabled {
                    let now_s = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);

                    // 1. Scan ALL Antigravity brain transcripts and sort by most-recent mtime descending!
                    if let Ok(entries) = fs::read_dir(&agy_brain) {
                        let mut recent: Vec<(u64, u64, PathBuf, String)> = Vec::new();
                        for e in entries.flatten() {
                            let p = e.path().join(".system_generated").join("logs").join("transcript.jsonl");
                            let Ok(meta) = fs::metadata(&p) else { continue };
                            let Ok(mtime) = meta.modified() else { continue };
                            let mt = mtime.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                            if now_s.saturating_sub(mt) < 1800 {
                                let cid = e.file_name().to_string_lossy().into_owned();
                                recent.push((mt, meta.len(), p, cid));
                            }
                        }
                        recent.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
                        for (mt, fsize, p, cid) in recent.into_iter().take(6) {
                            let active_now = now_s.saturating_sub(mt) < 35;
                            if now_s.saturating_sub(mt) < 90 {
                                any_recent = true;
                            }
                            let sig = (mt, fsize);
                            if seen_sigs.get(&cid).copied() == Some(sig) && !active_now {
                                continue;
                            }
                            seen_sigs.insert(cid.clone(), sig);
                            let short_id: String = cid.chars().take(8).collect();
                            let short_title_id: String = cid.chars().take(6).collect();
                            let snap = parse_antigravity_transcript_tail(&p.to_string_lossy(), active_now);
                            let hwnd = find_agent_window_hwnd("antigravity", "Antigravity", &state);
                            if let Ok(mut st) = state.write() {
                                let session_id = format!("agy-{}", short_id);
                                let mut updated_ex = false;
                                if let Some(ex) = st.agents.iter_mut().find(|a| a.id == session_id || a.id == cid) {
                                    if hwnd != 0 {
                                        ex.window_hwnd = hwnd;
                                    }
                                    if ex.updated_epoch < mt as i64 || ex.detail != snap.detail || ex.status != snap.status {
                                        ex.status = snap.status;
                                        ex.tool_label = snap.tool_label;
                                        ex.detail = snap.detail;
                                        ex.updated_epoch = mt as i64;
                                        ex.files_edited = snap.files_edited;
                                        ex.files_read = snap.files_read;
                                        ex.commands_run = snap.commands_run;
                                        ex.searches = snap.searches;
                                        if !snap.last_messages.is_empty() {
                                            ex.last_messages = snap.last_messages;
                                        }
                                        updated_ex = true;
                                    }
                                } else {
                                    st.agents.insert(
                                        0,
                                        AgentSession {
                                            id: session_id,
                                            kind: "antigravity".into(),
                                            name: "Antigravity".into(),
                                            title: format!("Antigravity · {}", short_title_id),
                                            status: snap.status,
                                            tool_label: snap.tool_label,
                                            detail: snap.detail,
                                            cwd: String::new(),
                                            transcript_path: Some(p.to_string_lossy().into_owned()),
                                            last_messages: snap.last_messages,
                                            files_edited: snap.files_edited,
                                            files_read: snap.files_read,
                                            commands_run: snap.commands_run,
                                            searches: snap.searches,
                                            web_lookups: 0,
                                            updated_epoch: mt as i64,
                                            window_hwnd: hwnd,
                                        },
                                    );
                                    if st.agents.len() > 16 {
                                        st.agents.truncate(16);
                                    }
                                    updated_ex = true;
                                }
                                if updated_ex {
                                    st.mark_dirty(crate::core::state::DIRTY_ISLAND);
                                    changed = true;
                                }
                            }
                        }
                    }

                    // 2. Scan active Claude Code & Codex sessions (sorted by mtime descending)
                    for (dir_path, kind, disp) in [
                        (&claude_sessions, "claude", "Claude Code"),
                        (&codex_sessions, "codex", "Codex"),
                    ] {
                        if let Ok(entries) = fs::read_dir(dir_path) {
                            let mut recent: Vec<(u64, String)> = Vec::new();
                            for e in entries.flatten() {
                                let Ok(meta) = e.metadata() else { continue };
                                let Ok(mtime) = meta.modified() else { continue };
                                let mt = mtime.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                                if now_s.saturating_sub(mt) < 1800 {
                                    recent.push((mt, e.file_name().to_string_lossy().into_owned()));
                                }
                            }
                            recent.sort_by(|a, b| b.0.cmp(&a.0));
                            for (mt, fname) in recent.into_iter().take(4) {
                                let sid = format!("{}-{}", kind, fname.chars().take(12).collect::<String>());
                                let active_now = now_s.saturating_sub(mt) < 30;
                                let hwnd = find_agent_window_hwnd(kind, disp, &state);
                                if let Ok(mut st) = state.write() {
                                    let mut updated_ex = false;
                                    if let Some(ex) = st.agents.iter_mut().find(|a| a.id == sid) {
                                        if hwnd != 0 {
                                            ex.window_hwnd = hwnd;
                                        }
                                        if ex.updated_epoch < mt as i64 {
                                            ex.status = if active_now { AgentStatus::Working } else { AgentStatus::Listening };
                                            ex.detail = if active_now { "Working".into() } else { "Ready for you".into() };
                                            ex.updated_epoch = mt as i64;
                                            updated_ex = true;
                                        }
                                    } else {
                                        st.agents.insert(
                                            0,
                                            AgentSession {
                                                id: sid,
                                                kind: kind.into(),
                                                name: disp.into(),
                                                title: format!("{} session", disp),
                                                status: if active_now { AgentStatus::Working } else { AgentStatus::Listening },
                                                tool_label: String::new(),
                                                detail: if active_now { "Working".into() } else { "Ready for you".into() },
                                                cwd: String::new(),
                                                transcript_path: None,
                                                last_messages: Vec::new(),
                                                files_edited: 0,
                                                files_read: 0,
                                                commands_run: 0,
                                                searches: 0,
                                                web_lookups: 0,
                                                updated_epoch: mt as i64,
                                                window_hwnd: hwnd,
                                            },
                                        );
                                        if st.agents.len() > 16 {
                                            st.agents.truncate(16);
                                        }
                                        updated_ex = true;
                                    }
                                    if updated_ex {
                                        st.needs_redraw = true;
                                        changed = true;
                                    }
                                }
                            }
                        }
                    }
                }
                if changed {
                    notify_ui_wakeup();
                }
                thread::sleep(Duration::from_millis(if any_recent { 1500 } else { 4000 }));
            }
        })
        .ok();
}
