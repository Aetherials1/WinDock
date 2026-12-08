use crate::core::calc::{
    days_until_date, evaluate_expression, moon_phase_name, time_progress_percents, world_clock_time,
};
use crate::core::config::{
    CardPanel, IdleFaceKind, IslandPosition, IslandShape, StripBackground, WidgetKind,
};
use crate::core::spring::IslandSprings;
use crate::core::state::{
    AgentStatus, AppState, AudioDropdown, ClipKind, HudKind, IslandMode, now_epoch,
};
use crate::core::theme::{
    resolve_palette, ThemePalette, COLOR_AMBER, COLOR_BLUE, COLOR_CLAUDE, COLOR_GREEN, COLOR_RED,
    COLOR_YELLOW, Rgba,
};
use crate::core::time::LocalTime;
use crate::integrations::servers::agent_brand_color;
use crate::render::canvas::{
    build_notch_geometry, build_side_notch_geometry, draw_line, draw_pill_visualizer,
    draw_pixel_pet, draw_progress_bar, draw_qr_code, draw_rounded_bitmap, draw_text_center,
    draw_text_clipped_left, draw_text_left, draw_text_right, draw_text_wrap, fill_circle,
    fill_rrect, measure_text_width, stroke_rrect, Rect,
};
use crate::render::dcomp::{GpuCore, WindowSurface};
use crate::render::glass_shader::{GlassUniforms, LiquidGlassPipeline};
use crate::render::icons::{draw_icon, Icon};
use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;

pub const OVERLAY_W: u32 = 760;
pub const OVERLAY_H: u32 = 440;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum UiAction {
    Expand,
    OpenTab(CardPanel),
    SelectTab(CardPanel),
    OpenSettings,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaSeek(f32),
    DragSeek(Rect),
    CyclePillVis,
    OpenShelfFile(usize),
    RevealShelfFile(usize),
    RemoveShelfFile(usize),
    ClearShelf,
    CopyClip(usize),
    CopySnippet(usize),
    PinClip(usize),
    DeleteClip(usize),
    ScrollClipboard(i32),
    SetClipFilter(usize),
    ClearClipboard,
    ToggleClipLayout,
    ToggleTimer,
    ResetTimer,
    AdjustTimer(i32),
    ToggleTodo(u64),
    AddTodo,
    AddQuickReminder(String),
    CycleWidgetSlot(usize),
    DragWidget(WidgetKind),
    SpawnDesktopWidget(WidgetKind),
    OpenPhoto,
    FocusCalc,
    CopyCalcAnswer,
    FocusNote,
    SetVolume(f32),
    DragVolume(Rect),
    SetBrightness(f32),
    DragBrightness(Rect),
    ToggleMute,
    ToggleMicMute,
    CycleAudioOutput,
    CycleAudioInput,
    ToggleAudioDropdown(AudioDropdown),
    SelectAudioOutput(String),
    SelectAudioInput(String),
    CloseAudioDropdown,
    DragAppVolume(String, Rect),
    SetAppVolume(String, f32),
    ToggleAppMute(String),
    ScrollAudioSessions(i32),
    ToggleShape,
    ToggleGameStrip,
    ToggleTaskbar,
    ToggleAltTab,
    TakeScreenshot,
    SnipArea,
    PickColor,
    LaunchSlot(usize),
    ClearNotices,
    DeleteNotice(usize),
    MarkAllNoticesRead,
    ScrollNotices(i32),
    OpenNotice(usize),
    FocusAgent(usize),
    ReplyAgent(usize, String),
    StopAgent(usize),
    ClearAgents,
    TestAgent,
    SetAgentsSubTab(u8),
    FocusAiPrompt,
    DictateAiPrompt,
    ToggleDictationPill,
    SetAiControlMode(bool),
    RunAiPrompt,
    StopAiPrompt,
    CopyAiAnswer,
    OpenAiSettings,
    OpenWebPin(usize),
    ToggleWebEdit,
    StartAddWebPin,
    CancelAddWebPin,
    PasteWebPinUrl,
    CommitAddWebPin,
    DeleteWebPin(usize),
    MoveWebPinLeft(usize),
    CycleWebPinColor(usize),
    ToggleChatDrawer,
    ToggleDeck,
    TogglePhoneClipShare,
    RegeneratePhonePin,
    RevokePhone(usize),
    ApprovePhonePair(String),
    DenyPhonePair(String),
    CopyPhoneUrl,
    DismissHud,
    SnoozeReminder,
    PetClick,
    TourNext,
    TourSkip,
}

pub struct FrameHits {
    pub island_rect: Rect,
    pub flare: f32,
    pub actions: Vec<(Rect, UiAction)>,
}

fn media_lyrics_extra_h(st: &AppState) -> f32 {
    if st.settings.show_lyrics
        && (st.media.lyrics_loading || !st.media.synced_lyrics.is_empty() || st.media.active)
    {
        64.0
    } else {
        0.0
    }
}

/// Computes exact target dimensions matching real WinDock (`store_01`..`store_10`),
/// plus true VERTICAL capsule geometry when positioned on LeftEdge or RightEdge!
pub fn compute_target_geometry(st: &AppState) -> (f32, f32, f32, f32, f32) {
    let mode = st.current_mode();
    let is_notch = st.settings.shape == IslandShape::Notch;
    let is_side = matches!(st.settings.position, IslandPosition::LeftEdge | IslandPosition::RightEdge);
    let round_k = (st.settings.corner_roundness / 100.0).clamp(0.15, 1.0);
    let scale = (st.settings.size_percent / 100.0).clamp(0.8, 1.35);
    let open_scale = (st.settings.open_size_percent / 100.0).clamp(0.8, 1.35);
    let top_y = if is_side { 0.0 } else if is_notch { 0.0 } else { st.settings.top_gap.clamp(2.0, 24.0) };
    let base_flare = if is_notch { 11.0 * scale } else { 0.0 };

    if is_side {
        return match mode {
            IslandMode::Hidden => (2.0, 120.0, 2.0, 0.0, 0.0),
            IslandMode::Slim => {
                let has_game = st.settings.game_strip_everywhere || st.foreground_is_game || st.foreground_fullscreen;
                if has_game {
                    (50.0 * scale, 260.0 * scale, 16.0 * round_k, 0.0, if is_notch { 10.0 } else { 0.0 })
                } else {
                    (6.0, 148.0, 3.0, 0.0, if is_notch { 4.0 } else { 0.0 })
                }
            }
            IslandMode::Hud => {
                let is_slider_hud = st
                    .active_hud
                    .as_ref()
                    .map(|h| matches!(h.kind, HudKind::Volume | HudKind::Brightness))
                    .unwrap_or(false);
                if is_slider_hud {
                    // Apple-style vertical volume / brightness slider hugging the side edge!
                    (52.0 * scale, 214.0 * scale, 22.0 * round_k, 0.0, if is_notch { 12.0 } else { 0.0 })
                } else {
                    let is_rem = st.active_hud.as_ref().map(|h| h.kind == HudKind::Reminder).unwrap_or(false);
                    let (bw, bh) = if is_rem { (440.0, 62.0) } else { (336.0, 52.0) };
                    (bw * scale, bh * scale, 22.0 * round_k, 0.0, if is_notch { 12.0 } else { 0.0 })
                }
            }
            IslandMode::Compact => (46.0 * scale, 192.0 * scale, 20.0 * round_k, 0.0, base_flare),
            IslandMode::Idle => {
                let bh = match st.settings.idle_shows {
                    IdleFaceKind::Empty => 136.0,
                    IdleFaceKind::TimeWeather | IdleFaceKind::Computer => 182.0,
                    _ => 160.0,
                };
                (40.0 * scale, bh * scale, 18.0 * round_k, 0.0, base_flare)
            }
            IslandMode::Expanded => {
                let (bw, bh) = match st.active_tab {
                    CardPanel::Media => (524.0, 204.0 + media_lyrics_extra_h(st)),
                    CardPanel::Widgets => (536.0, 226.0),
                    CardPanel::Clipboard => (544.0, 234.0),
                    CardPanel::Shelf => (536.0, 212.0),
                    CardPanel::Agents => (544.0, 268.0),
                    CardPanel::Web => (536.0, if st.web_adding { 248.0 } else { 226.0 }),
                    CardPanel::Notifications => (532.0, 224.0),
                    CardPanel::Call => (540.0, 268.0),
                    CardPanel::Controls => (532.0, 226.0),
                    _ => (528.0, 222.0),
                };
                let tour_h = if st.tour_step.is_some() { 42.0 } else { 0.0 };
                let w = (bw * open_scale).min(OVERLAY_W as f32 - 36.0);
                let h = ((bh + tour_h) * open_scale).min(OVERLAY_H as f32 - 36.0);
                (w, h, 26.0 * round_k, 0.0, if is_notch { 14.0 } else { 0.0 })
            }
        };
    }

    match mode {
        IslandMode::Hidden => (120.0, 2.0, 2.0, 0.0, 0.0),
        IslandMode::Expanded => {
            let (bw, bh) = match st.active_tab {
                CardPanel::Media => (524.0, 204.0 + media_lyrics_extra_h(st)),
                CardPanel::Widgets => (536.0, 226.0),
                CardPanel::Clipboard => (544.0, 234.0),
                CardPanel::Shelf => (536.0, 212.0),
                CardPanel::Agents => (544.0, 268.0),
                CardPanel::Web => (536.0, if st.web_adding { 248.0 } else { 226.0 }),
                CardPanel::Notifications => (532.0, 224.0),
                CardPanel::Controls => (532.0, 226.0),
                CardPanel::Call => (540.0, 268.0),
                _ => (528.0, 222.0),
            };
            let tour_h = if st.tour_step.is_some() { 42.0 } else { 0.0 };
            let w = (bw * open_scale).min(OVERLAY_W as f32 - 36.0);
            let h = ((bh + tour_h) * open_scale).min(OVERLAY_H as f32 - 14.0);
            (w, h, 28.0 * round_k, top_y, if is_notch { 15.0 } else { 0.0 })
        }
        IslandMode::Hud => {
            let is_rem = st.active_hud.as_ref().map(|h| h.kind == HudKind::Reminder).unwrap_or(false);
            let (bw, bh) = if is_rem { (456.0, 62.0) } else { (346.0, 48.0) };
            (bw * scale, bh * scale, 24.0 * round_k, top_y, if is_notch { 12.0 } else { 0.0 })
        }
        IslandMode::Slim => {
            let has_game = st.settings.game_strip_everywhere || st.foreground_is_game || st.foreground_fullscreen;
            if has_game {
                (540.0 * scale, 28.0 * scale, 13.0 * round_k, top_y, if is_notch { 9.0 } else { 0.0 })
            } else {
                (166.0, 6.0, 3.0, 0.0, if is_notch { 4.0 } else { 0.0 })
            }
        }
        IslandMode::Compact => {
            let agent_busy = !st.media.is_playing
                && (st.ai_assistant.running
                    || st.agents.iter().any(|a| matches!(a.status, AgentStatus::Working | AgentStatus::Waiting)));
            let w = if agent_busy {
                348.0
            } else if st.settings.title_in_pill && st.media.is_playing {
                312.0
            } else {
                228.0
            };
            (w * scale, 36.0 * scale, 18.0 * round_k, top_y, base_flare)
        }
        IslandMode::Idle => {
            let base_w = match st.settings.idle_shows {
                IdleFaceKind::Empty => 164.0,
                IdleFaceKind::Pet => 210.0,
                IdleFaceKind::TimeWeather | IdleFaceKind::Computer | IdleFaceKind::NextEvent => 228.0,
                _ => 198.0,
            };
            (base_w * scale, 34.0 * scale, 17.0 * round_k, top_y, base_flare)
        }
    }
}

pub fn render_island_frame(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    glass: Option<&LiquidGlassPipeline>,
    st: &AppState,
    springs: &IslandSprings,
    time_sec: f32,
    pet_hop: f32,
    hover_pt: Option<(f32, f32)>,
) -> FrameHits {
    let pal = resolve_palette(
        st.settings.surface,
        st.settings.accent,
        st.windows_accent,
        st.settings.effective_higher_contrast(),
    );
    let mode = st.current_mode();
    let w = springs.width.value.max(2.0);
    let h = springs.height.value.max(2.0);
    let r = springs.radius.value.max(2.0);
    let flare = springs.flare.value.max(0.0);
    let is_left_edge = st.settings.position == IslandPosition::LeftEdge;
    let is_right_edge = st.settings.position == IslandPosition::RightEdge;
    let is_side = is_left_edge || is_right_edge;
    let y = if is_side {
        ((OVERLAY_H as f32 - h) * 0.5).max(flare + 2.0)
    } else {
        springs.top_offset.value.max(0.0)
    };
    let x = if is_left_edge {
        if st.settings.shape == IslandShape::Notch { 0.0 } else { st.settings.top_gap.clamp(2.0, 24.0) }
    } else if is_right_edge {
        if st.settings.shape == IslandShape::Notch {
            (OVERLAY_W as f32 - w).max(0.0)
        } else {
            (OVERLAY_W as f32 - w - st.settings.top_gap.clamp(2.0, 24.0)).max(0.0)
        }
    } else {
        (OVERLAY_W as f32 - w) * 0.5
    };
    let rect = Rect::new(x, y, w, h);

    let mut hits = FrameHits {
        island_rect: rect,
        flare,
        actions: Vec::new(),
    };

    surf.clear_transparent(gpu);
    if mode == IslandMode::Hidden && ((is_side && w < 3.5) || (!is_side && h < 3.5)) {
        return hits;
    }

    let use_glass_strip_none = mode == IslandMode::Slim && st.settings.game_strip_background == StripBackground::None;
    let use_shader = !use_glass_strip_none
        && (pal.is_glass_shader
            || (mode == IslandMode::Slim && st.settings.game_strip_background == StripBackground::Glass));

    // 1. Hardware HLSL Liquid Glass Refraction Pass
    let shader_rendered = if use_shader {
        if let Some(g) = glass {
            let dpr = surf.dpi_scale;
            let bend = 10.0 + (st.settings.glass_blur / 100.0) * 18.0;
            let blur = 1.2 + (st.settings.glass_blur / 100.0) * 4.5;
            let side_val = if is_left_edge { 1.0 } else if is_right_edge { 2.0 } else { 0.0 };
            let edge_val = if is_right_edge { surf.width as f32 } else { 0.0 };
            let uniforms = GlassUniforms {
                rect: [x * dpr, y * dpr, (x + w) * dpr, (y + h) * dpr],
                tint: pal.shader_tint,
                resolution: [surf.width as f32, surf.height as f32],
                light: [-0.55, -0.85],
                radius: r * dpr,
                bend: bend * dpr,
                scale: dpr,
                flare: if st.settings.shape == IslandShape::Notch { flare * dpr } else { 0.0 },
                edge: edge_val,
                side: side_val,
                rimk: if mode == IslandMode::Slim { 0.55 } else { 1.0 },
                blur,
                time: time_sec,
                has_backdrop: 0.0,
                is_candy: if pal.is_candy_glass { 1.0 } else { 0.0 },
                _pad: 0.0,
            };
            g.draw(gpu, &surf.rtv, surf.width, surf.height, uniforms);
            true
        } else {
            false
        }
    } else {
        false
    };

    // 2. Direct2D Vector Surface & Content Pass
    unsafe {
        surf.d2d_ctx.BeginDraw();
    }

    let need_geo = !shader_rendered && !use_glass_strip_none;
    let need_album_glow = st.settings.music_album_bg && mode == IslandMode::Expanded && st.active_tab == CardPanel::Media;
    let geo_opt = if need_geo || need_album_glow {
        if (is_left_edge || is_right_edge) && st.settings.shape == IslandShape::Notch {
            build_side_notch_geometry(gpu, x, y, w, h, r, flare, is_left_edge)
        } else {
            build_notch_geometry(gpu, x, y, w, h, r, flare, st.settings.shape, false)
        }
    } else {
        None
    };

    if need_geo {
        if let Some(ref geo) = geo_opt {
            unsafe {
                let fill_col = if mode == IslandMode::Slim && st.settings.game_strip_background == StripBackground::Black {
                    Rgba::from_u8(10, 10, 12, 242)
                } else {
                    pal.surface_bg
                };
                surf.d2d_ctx.FillGeometry(geo, surf.set_color(fill_col.d2d()), None);
                surf.d2d_ctx.DrawGeometry(geo, surf.set_color(pal.rim_stroke.d2d()), 1.0, None);
            }
        }
    }

    // Rich ambient album glow clipped smoothly inside the island shell (works on BOTH Solid & Glass shaders!)
    if need_album_glow && h > 110.0 && w > 240.0 {
        unsafe {
            let ac = st.media.album_color;
            if let Some(ref geo) = geo_opt {
                if !shader_rendered {
                    surf.d2d_ctx.FillGeometry(geo, surf.set_color(ac.with_alpha(0.08).d2d()), None);
                }
            }
            surf.d2d_ctx.PushAxisAlignedClip(
                &rect.d2d(),
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            let gx = x + 64.0;
            let gy = y + 84.0;
            let el1 = D2D1_ELLIPSE {
                point: windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F { x: gx, y: gy },
                radiusX: 190.0,
                radiusY: 120.0,
            };
            surf.d2d_ctx.FillEllipse(&el1, surf.set_color(ac.with_alpha(0.11).d2d()));
            let el2 = D2D1_ELLIPSE {
                point: windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F { x: gx, y: gy },
                radiusX: 98.0,
                radiusY: 66.0,
            };
            surf.d2d_ctx.FillEllipse(&el2, surf.set_color(ac.with_alpha(0.13).d2d()));
            surf.d2d_ctx.PopAxisAlignedClip();
        }
    }

    unsafe {
        surf.d2d_ctx.PushAxisAlignedClip(
            &rect.d2d(),
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }

    let font = st.settings.font.as_str();
    match mode {
        IslandMode::Hidden => {}
        IslandMode::Slim => {
            if is_side {
                draw_vertical_slim(gpu, surf, st, rect, &pal);
            } else {
                draw_slim_strip(gpu, surf, st, rect, &pal, font);
            }
        }
        IslandMode::Hud => {
            if is_side && w < 90.0 {
                draw_vertical_hud(gpu, surf, st, rect, &pal);
            } else {
                draw_hud(gpu, surf, st, rect, &pal, font, &mut hits);
            }
        }
        IslandMode::Idle => {
            if is_side {
                draw_vertical_idle(gpu, surf, st, rect, &pal, font, time_sec, pet_hop, &mut hits);
            } else {
                draw_idle(gpu, surf, st, rect, &pal, font, time_sec, pet_hop, &mut hits);
            }
        }
        IslandMode::Compact => {
            if is_side {
                draw_vertical_compact(gpu, surf, st, springs, rect, &pal, time_sec, is_left_edge, &mut hits);
            } else {
                draw_compact(gpu, surf, st, springs, rect, &pal, font, time_sec, &mut hits);
            }
        }
        IslandMode::Expanded => {
            if h > 120.0 && w > 280.0 {
                draw_expanded(gpu, surf, st, springs, rect, &pal, font, time_sec, pet_hop, hover_pt, &mut hits);
                draw_expanded_action_toast(gpu, surf, st, rect, &pal, font);
            }
        }
    }

    unsafe {
        surf.d2d_ctx.PopAxisAlignedClip();
        let _ = surf.d2d_ctx.EndDraw(None, None);
    }

    hits
}

/// Floating Liquid Glass feedback pill at the bottom-center of the Expanded Island
/// so clicking a clipboard item, deleting an entry, copying an AI answer, or picking a colour
/// ALWAYS gives unmistakable, silky visual confirmation while the Island is open!
fn draw_expanded_action_toast(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    r: Rect,
    pal: &ThemePalette,
    font: &str,
) {
    let Some(hud) = &st.active_hud else { return };
    if std::time::Instant::now() >= hud.expires_at {
        return;
    }
    if !matches!(
        hud.kind,
        HudKind::Copied
            | HudKind::Color
            | HudKind::Notification
            | HudKind::DownloadDone
            | HudKind::Reminder
            | HudKind::DeviceConnected
    ) {
        return;
    }
    let msg = if hud.subtitle.is_empty() {
        hud.title.clone()
    } else {
        let sub_short: String = hud.subtitle.chars().take(24).collect();
        format!("{} · {}", hud.title, sub_short)
    };
    let tw = ((msg.chars().count() as f32 * 5.6) + 36.0).clamp(124.0, (r.w * 0.42).max(185.0));
    let th = 24.0f32;
    let tr = Rect::new(r.x + (r.w - tw) * 0.5, r.y + r.h - th - 6.0, tw, th);
    let accent = hud.color.unwrap_or(COLOR_GREEN);

    fill_rrect(surf, Rect::new(tr.x - 1.0, tr.y + 1.5, tr.w + 2.0, tr.h + 2.0), 13.0, Rgba::from_u8(0, 0, 0, 155));
    fill_rrect(surf, tr, 12.0, Rgba::from_u8(18, 20, 24, 248));
    stroke_rrect(surf, tr, 12.0, accent.with_alpha(0.75), 1.15);

    if hud.kind == HudKind::Color {
        fill_rrect(surf, Rect::new(tr.x + 7.0, tr.y + 5.5, 13.0, 13.0), 4.0, accent);
        stroke_rrect(surf, Rect::new(tr.x + 7.0, tr.y + 5.5, 13.0, 13.0), 4.0, Rgba::from_u8(255, 255, 255, 130), 0.8);
    } else {
        fill_circle(surf, tr.x + 13.5, tr.y + 12.0, 6.5, accent.with_alpha(0.22));
        draw_icon(gpu, surf, Icon::Check, Rect::new(tr.x + 9.0, tr.y + 7.5, 9.0, 9.0), accent, 1.9);
    }
    draw_text_left(
        surf,
        gpu,
        &msg,
        Rect::new(tr.x + 24.0, tr.y, tr.w - 32.0, tr.h),
        font,
        10.0,
        620,
        if pal.is_light { Rgba::rgb(248, 248, 252) } else { pal.text_primary },
    );
}

/* ==================== VERTICAL SIDE-EDGE NOTCH RENDERERS (LeftEdge / RightEdge) ==================== */
fn draw_vertical_slim(gpu: &GpuCore, surf: &mut WindowSurface, st: &AppState, r: Rect, pal: &ThemePalette) {
    if r.w < 16.0 {
        fill_rrect(
            surf,
            Rect::new(r.x + (r.w - 2.4) * 0.5, r.y + r.h * 0.34, 2.4, r.h * 0.32),
            1.2,
            Rgba::from_u8(255, 255, 255, 115),
        );
        return;
    }
    let mut rows: Vec<(&str, String)> = Vec::new();
    if st.settings.overlay_fps { rows.push(("FPS", format!("{}", st.telemetry.fps))); }
    if st.settings.overlay_cpu { rows.push(("CPU", format!("{:.0}%", st.telemetry.cpu_percent))); }
    if st.settings.overlay_gpu { rows.push(("GPU", format!("{:.0}%", st.telemetry.gpu_percent))); }
    if st.settings.overlay_ram { rows.push(("RAM", format!("{:.0}%", st.telemetry.ram_percent))); }
    if st.settings.overlay_clock {
        rows.push(("TIME", LocalTime::now().fmt_hhmm_compact(st.settings.effective_24h())));
    }
    let n = rows.len().max(1);
    let step = (r.h - 24.0) / n as f32;
    for (i, (lbl, val)) in rows.iter().enumerate() {
        let cy = r.y + 12.0 + i as f32 * step;
        draw_text_center(surf, gpu, lbl, Rect::new(r.x, cy, r.w, 12.0), "GeistMono", 8.0, 550, pal.text_muted);
        draw_text_center(surf, gpu, val, Rect::new(r.x, cy + 12.0, r.w, 15.0), "GeistMono", 10.2, 650, pal.text_primary);
    }
}

fn draw_vertical_idle(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    r: Rect,
    pal: &ThemePalette,
    _font: &str,
    time_sec: f32,
    pet_hop: f32,
    hits: &mut FrameHits,
) {
    let now = LocalTime::now();
    let h24 = st.settings.effective_24h();
    let hh = if h24 { format!("{:02}", now.hour) } else { format!("{:02}", if now.hour % 12 == 0 { 12 } else { now.hour % 12 }) };
    let mm = format!("{:02}", now.minute);

    if st.settings.show_privacy_indicator && (st.privacy.mic_app.is_some() || st.privacy.cam_app.is_some()) {
        let col = if st.privacy.cam_app.is_some() { COLOR_GREEN } else { COLOR_AMBER };
        fill_circle(surf, r.x + r.w * 0.5, r.y + 12.0, 3.0, col);
    }

    match st.settings.idle_shows {
        IdleFaceKind::Empty => {
            fill_rrect(surf, Rect::new(r.x + (r.w - 3.0) * 0.5, r.y + r.h * 0.36, 3.0, r.h * 0.28), 1.5, pal.text_primary.with_alpha(0.18));
        }
        IdleFaceKind::Weather => {
            let ic = weather_icon_for(&st.weather.condition);
            let ic_col = if ic == Icon::Sun { COLOR_AMBER } else { pal.text_secondary };
            draw_icon(gpu, surf, ic, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + r.h * 0.32, 16.0, 16.0), ic_col, 1.7);
            let t = fmt_temp(st.weather.temp_c, st.settings.weather_fahrenheit);
            draw_text_center(surf, gpu, &t, Rect::new(r.x, r.y + r.h * 0.52, r.w, 18.0), "GeistMono", 11.2, 650, pal.text_primary);
        }
        IdleFaceKind::Battery => {
            let ic = if st.telemetry.battery_charging { Icon::BatteryCharging } else { Icon::Battery };
            let col = if st.telemetry.battery_charging { COLOR_GREEN } else { pal.text_primary };
            draw_icon(gpu, surf, ic, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + r.h * 0.32, 16.0, 16.0), col, 1.7);
            draw_text_center(surf, gpu, &format!("{}%", st.telemetry.battery_percent), Rect::new(r.x, r.y + r.h * 0.52, r.w, 18.0), "GeistMono", 10.6, 650, col);
        }
        IdleFaceKind::Computer => {
            draw_text_center(surf, gpu, "CPU", Rect::new(r.x, r.y + 24.0, r.w, 12.0), "GeistMono", 8.2, 550, pal.text_muted);
            draw_text_center(surf, gpu, &format!("{:.0}%", st.telemetry.cpu_percent), Rect::new(r.x, r.y + 37.0, r.w, 16.0), "GeistMono", 11.0, 700, pal.text_primary);
            fill_circle(surf, r.x + r.w * 0.5, r.y + r.h * 0.5, 2.0, pal.accent);
            draw_text_center(surf, gpu, "RAM", Rect::new(r.x, r.y + r.h - 54.0, r.w, 12.0), "GeistMono", 8.2, 550, pal.text_muted);
            draw_text_center(surf, gpu, &format!("{:.0}%", st.telemetry.ram_percent), Rect::new(r.x, r.y + r.h - 41.0, r.w, 16.0), "GeistMono", 11.0, 700, pal.text_primary);
        }
        IdleFaceKind::Pet => {
            draw_text_center(surf, gpu, &hh, Rect::new(r.x, r.y + 18.0, r.w, 16.0), "GeistMono", 12.0, 700, pal.text_primary);
            draw_text_center(surf, gpu, &mm, Rect::new(r.x, r.y + 33.0, r.w, 16.0), "GeistMono", 12.0, 700, pal.text_secondary);
            let pr = Rect::new(r.x + 5.0, r.y + r.h - 46.0, r.w - 10.0, 32.0);
            draw_pixel_pet(surf, pr, st.settings.idle_pet, time_sec, pal.accent, pal.is_light, pet_hop);
            hits.actions.push((pr, UiAction::PetClick));
        }
        _ => {
            // Crisp stacked vertical clock (+ accent dot + weather temp below when TimeWeather)
            let top_y = if st.settings.idle_shows == IdleFaceKind::TimeWeather { r.y + 20.0 } else { r.y + r.h * 0.32 };
            draw_text_center(surf, gpu, &hh, Rect::new(r.x, top_y, r.w, 18.0), "GeistMono", 13.5, 700, pal.text_primary);
            draw_text_center(surf, gpu, &mm, Rect::new(r.x, top_y + 17.0, r.w, 18.0), "GeistMono", 13.5, 700, pal.text_primary);
            if st.settings.idle_shows == IdleFaceKind::TimeWeather {
                fill_circle(surf, r.x + r.w * 0.5, r.y + r.h * 0.52, 2.2, pal.accent);
                let ic = weather_icon_for(&st.weather.condition);
                let ic_col = if ic == Icon::Sun { COLOR_AMBER } else { pal.text_secondary };
                draw_icon(gpu, surf, ic, Rect::new(r.x + (r.w - 14.0) * 0.5, r.y + r.h - 54.0, 14.0, 14.0), ic_col, 1.6);
                let t = fmt_temp(st.weather.temp_c, st.settings.weather_fahrenheit);
                draw_text_center(surf, gpu, &t, Rect::new(r.x, r.y + r.h - 36.0, r.w, 16.0), "GeistMono", 10.8, 650, pal.text_primary);
            } else {
                draw_text_center(surf, gpu, now.weekday_short(), Rect::new(r.x, top_y + 39.0, r.w, 14.0), "GeistMono", 9.0, 550, pal.text_muted);
            }
        }
    }
    hits.actions.push((r, UiAction::Expand));
}

fn draw_vertical_compact(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    springs: &IslandSprings,
    r: Rect,
    pal: &ThemePalette,
    time_sec: f32,
    is_left_edge: bool,
    hits: &mut FrameHits,
) {
    if st.media.is_playing {
        let art_sz = (r.w - 14.0).clamp(22.0, 30.0);
        let art_r = Rect::new(r.x + (r.w - art_sz) * 0.5, r.y + 18.0, art_sz, art_sz);
        if let Some((w, h, ref rgba)) = st.media.thumbnail_rgba {
            if let Some(bmp) = surf.get_or_upload_album_bitmap(w, h, rgba) {
                draw_rounded_bitmap(gpu, surf, &bmp, art_r, 7.0);
            } else {
                draw_default_cover_art(surf, art_r, 7.0, st.media.album_color);
            }
        } else {
            draw_default_cover_art(surf, art_r, 7.0, st.media.album_color);
        }

        // Smooth 60-120 FPS vertical progress rail hugging the outer edge of the side notch!
        let prog = (st.media.effective_position_sec() / st.media.duration_sec.max(1.0)).clamp(0.0, 1.0) as f32;
        let rail_x = if is_left_edge { r.x + r.w - 4.5 } else { r.x + 2.0 };
        let rail_y = art_r.y + art_sz + 14.0;
        let rail_h = (r.h - (art_sz + 82.0)).max(36.0);
        fill_rrect(surf, Rect::new(rail_x, rail_y, 2.5, rail_h), 1.25, pal.text_primary.with_alpha(0.16));
        fill_rrect(surf, Rect::new(rail_x, rail_y, 2.5, (rail_h * prog).max(3.0)), 1.25, pal.accent);

        // Live equalizer at bottom
        draw_pill_visualizer(
            surf,
            Rect::new(r.x + (r.w - 24.0) * 0.5, r.y + r.h - 36.0, 24.0, 16.0),
            st.settings.visualizer,
            Some(&springs.pill_bars),
            &st.media.spectrum,
            true,
            time_sec,
            pal.text_primary,
            pal.accent,
        );
    } else if st.timer_running {
        draw_icon(gpu, surf, Icon::Stopwatch, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + 28.0, 16.0, 16.0), pal.accent, 1.7);
        draw_text_center(surf, gpu, &format!("{:02}", st.timer_remaining_secs / 60), Rect::new(r.x, r.y + 56.0, r.w, 18.0), "GeistMono", 13.0, 700, pal.text_primary);
        draw_text_center(surf, gpu, &format!("{:02}", st.timer_remaining_secs % 60), Rect::new(r.x, r.y + 74.0, r.w, 18.0), "GeistMono", 12.0, 600, pal.text_secondary);
    } else if st.obs.recording || st.obs.streaming {
        let col = if st.obs.streaming { COLOR_RED } else { COLOR_AMBER };
        fill_circle(surf, r.x + r.w * 0.5, r.y + 34.0, 5.0, col);
        draw_text_center(surf, gpu, if st.obs.streaming { "LIVE" } else { "REC" }, Rect::new(r.x, r.y + 50.0, r.w, 16.0), "GeistMono", 9.6, 700, col);
    } else if let Some(ag) = st.agents.iter().find(|a| matches!(a.status, AgentStatus::Working | AgentStatus::Waiting)) {
        let col = agent_brand_color(&ag.name);
        let pulse = 4.0 + (time_sec * 4.0).sin().abs() * 1.4;
        fill_circle(surf, r.x + r.w * 0.5, r.y + r.h * 0.38, pulse, col);
        draw_icon(gpu, surf, Icon::Terminal, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + r.h * 0.54, 16.0, 16.0), pal.text_primary, 1.6);
    }
    hits.actions.push((r, UiAction::Expand));
}

fn draw_vertical_hud(gpu: &GpuCore, surf: &mut WindowSurface, st: &AppState, r: Rect, pal: &ThemePalette) {
    let Some(hud) = &st.active_hud else { return };
    let val = hud.value.unwrap_or(50.0).clamp(0.0, 100.0);
    let pct = val / 100.0;
    let fill_c = if hud.kind == HudKind::Brightness {
        COLOR_YELLOW
    } else if pal.is_light {
        Rgba::hex(0x111114)
    } else {
        Rgba::rgb(255, 255, 255)
    };
    draw_text_center(surf, gpu, &format!("{:.0}", val), Rect::new(r.x, r.y + 12.0, r.w, 18.0), "GeistMono", 11.0, 700, pal.text_primary);
    let bar_w = 10.0;
    let bar_x = r.x + (r.w - bar_w) * 0.5;
    let bar_y = r.y + 38.0;
    let bar_h = (r.h - 78.0).max(40.0);
    fill_rrect(surf, Rect::new(bar_x, bar_y, bar_w, bar_h), 5.0, pal.chip_bg);
    let fh = (bar_h * pct).max(6.0);
    fill_rrect(surf, Rect::new(bar_x, bar_y + bar_h - fh, bar_w, fh), 5.0, fill_c);
    let ic = if hud.kind == HudKind::Brightness {
        Icon::Sun
    } else if val <= 0.5 {
        Icon::VolumeX
    } else {
        Icon::Volume2
    };
    draw_icon(gpu, surf, ic, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + r.h - 30.0, 16.0, 16.0), fill_c, 1.7);
}

/* ==================== GAME STRIP (EXACT MATCH TO store_08) ==================== */
fn draw_slim_strip(gpu: &GpuCore, surf: &mut WindowSurface, st: &AppState, r: Rect, pal: &ThemePalette, _font: &str) {
    if r.h < 14.0 {
        fill_rrect(
            surf,
            Rect::new(r.x + r.w * 0.36, r.y + 1.8, r.w * 0.28, 2.4),
            1.2,
            Rgba::from_u8(255, 255, 255, 110),
        );
        return;
    }

    // Build muted-label + bright-value metric tokens exactly like WinDock store_08!
    // "FPS 165   CPU 34% 61°   GPU 71% 68°   RAM 48%   ↓ 2.3 MB/s   ↑ 1.1 MB/s   10:30 AM"
    let mut pairs: Vec<(String, String)> = Vec::new();
    if st.settings.overlay_fps {
        pairs.push(("FPS".into(), format!("{}", st.telemetry.fps)));
    }
    if st.settings.overlay_cpu {
        let mut v = format!("{:.0}%", st.telemetry.cpu_percent);
        if let Some(tc) = st.telemetry.cpu_temp_c {
            v.push(' ');
            v.push_str(&fmt_temp(tc, st.settings.stats_fahrenheit.unwrap_or(false)));
        }
        pairs.push(("CPU".into(), v));
    }
    if st.settings.overlay_gpu {
        let v = format!("{:.0}%", st.telemetry.gpu_percent);
        pairs.push(("GPU".into(), v));
    }
    if st.settings.overlay_ram {
        pairs.push(("RAM".into(), format!("{:.0}%", st.telemetry.ram_percent)));
    }
    if st.settings.overlay_network {
        let v = if st.settings.network_in_bits {
            format!("{:.1} Mb/s", st.telemetry.net_down_mbps)
        } else {
            format!("{:.1} MB/s", st.telemetry.net_down_mbps / 8.0)
        };
        pairs.push(("↓".into(), v));
    }
    if st.settings.overlay_upload {
        let v = if st.settings.network_in_bits {
            format!("{:.1} Mb/s", st.telemetry.net_up_mbps)
        } else {
            format!("{:.1} MB/s", st.telemetry.net_up_mbps / 8.0)
        };
        pairs.push(("↑".into(), v));
    }
    if st.settings.overlay_clock {
        pairs.push((String::new(), LocalTime::now().fmt_hhmm(st.settings.time_format_24h)));
    }

    let cw = 6.35;
    let gap = 14.0;
    let total_w: f32 = pairs
        .iter()
        .enumerate()
        .map(|(i, (l, v))| {
            let lw = if l.is_empty() { 0.0 } else { l.chars().count() as f32 * cw + 4.0 };
            let vw = v.chars().count() as f32 * cw;
            lw + vw + if i + 1 < pairs.len() { gap } else { 0.0 }
        })
        .sum();
    let mut cx = r.x + ((r.w - total_w) * 0.5).max(12.0);
    for (lbl, val) in &pairs {
        if !lbl.is_empty() {
            let lw = lbl.chars().count() as f32 * cw + 2.0;
            draw_text_left(surf, gpu, lbl, Rect::new(cx, r.y, lw + 4.0, r.h), "GeistMono", 10.4, 500, pal.text_muted);
            cx += lw + 3.0;
        }
        let vw = val.chars().count() as f32 * cw + 4.0;
        draw_text_left(surf, gpu, val, Rect::new(cx, r.y, vw + 4.0, r.h), "GeistMono", 10.6, 600, pal.text_primary);
        cx += vw + gap;
    }
}

fn weather_icon_for(cond: &str) -> Icon {
    let l = cond.to_ascii_lowercase();
    if l.contains("rain") || l.contains("storm") || l.contains("drizzle") {
        Icon::CloudRain
    } else if l.contains("cloud") || l.contains("fog") || l.contains("overcast") {
        Icon::Cloud
    } else {
        Icon::Sun
    }
}

/* ==================== IDLE PILL (EXACT MATCH TO USER SCREENSHOT) ==================== */
fn draw_idle(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    r: Rect,
    pal: &ThemePalette,
    font: &str,
    time_sec: f32,
    pet_hop: f32,
    hits: &mut FrameHits,
) {
    let now = LocalTime::now();
    let time_str = now.fmt_hhmm(st.settings.time_format_24h);

    if st.settings.show_privacy_indicator && (st.privacy.mic_app.is_some() || st.privacy.cam_app.is_some()) {
        let col = if st.privacy.cam_app.is_some() { COLOR_GREEN } else { COLOR_AMBER };
        fill_circle(surf, r.x + r.w - 13.0, r.y + r.h * 0.5, 3.2, col);
    }

    match st.settings.idle_shows {
        IdleFaceKind::Empty => {
            // Pure obsidian resting notch (exact match to real WinDock)
        }
        IdleFaceKind::Time => {
            draw_text_center(surf, gpu, &time_str, r, "GeistMono", 12.0, 600, pal.text_primary);
        }
        IdleFaceKind::Date => {
            let d = format!("{}, {} {:02}", now.weekday_short(), now.month_short(), now.day);
            draw_text_center(surf, gpu, &d, r, font, 11.2, 550, pal.text_primary);
        }
        IdleFaceKind::Weather => {
            let t = fmt_temp(st.weather.temp_c, st.settings.weather_fahrenheit);
            let ic = weather_icon_for(&st.weather.condition);
            let ic_col = if ic == Icon::Sun { COLOR_AMBER } else { pal.text_secondary };
            draw_text_right(surf, gpu, &t, Rect::new(r.x + r.w - 66.0, r.y, 32.0, r.h), "GeistMono", 11.2, 650, pal.text_primary);
            draw_icon(gpu, surf, ic, Rect::new(r.x + r.w - 29.0, r.y + (r.h - 13.0) * 0.5, 13.0, 13.0), ic_col, 1.7);
        }
        IdleFaceKind::TimeWeather => {
            // Matches user's top notch screenshot: accent dot left-center, temp + amber sun dot right!
            let t = fmt_temp(st.weather.temp_c, st.settings.weather_fahrenheit);
            let ic = weather_icon_for(&st.weather.condition);
            let ic_col = if ic == Icon::Sun { COLOR_AMBER } else { pal.text_secondary };
            draw_text_left(surf, gpu, &time_str, Rect::new(r.x + 16.0, r.y, 64.0, r.h), "GeistMono", 11.5, 600, pal.text_primary);
            fill_circle(surf, r.x + r.w * 0.5, r.y + r.h * 0.5, 2.2, pal.accent);
            draw_text_right(surf, gpu, &t, Rect::new(r.x + r.w - 68.0, r.y, 32.0, r.h), "GeistMono", 11.4, 650, pal.text_primary);
            draw_icon(gpu, surf, ic, Rect::new(r.x + r.w - 31.0, r.y + (r.h - 13.0) * 0.5, 13.0, 13.0), ic_col, 1.7);
        }
        IdleFaceKind::Battery => {
            let ic = if st.telemetry.battery_charging { Icon::BatteryCharging } else { Icon::Battery };
            let col = if st.telemetry.battery_charging { COLOR_GREEN } else { pal.text_primary };
            draw_icon(gpu, surf, ic, Rect::new(r.x + 18.0, r.y + (r.h - 14.0) * 0.5, 14.0, 14.0), col, 1.7);
            let s = format!("{}%", st.telemetry.battery_percent);
            draw_text_right(surf, gpu, &s, Rect::new(r.x + r.w - 58.0, r.y, 42.0, r.h), "GeistMono", 11.2, 650, col);
        }
        IdleFaceKind::Computer => {
            draw_icon(gpu, surf, Icon::Cpu, Rect::new(r.x + 16.0, r.y + (r.h - 13.0) * 0.5, 13.0, 13.0), pal.accent, 1.6);
            let s = format!("CPU {:.0}%  RAM {:.0}%", st.telemetry.cpu_percent, st.telemetry.ram_percent);
            draw_text_left(surf, gpu, &s, Rect::new(r.x + 34.0, r.y, r.w - 46.0, r.h), "GeistMono", 10.4, 600, pal.text_primary);
        }
        IdleFaceKind::NextEvent => {
            let ev = st.calendar_events.first().map(|e| e.title.as_str()).unwrap_or("Nothing else today");
            draw_text_center(surf, gpu, ev, Rect::new(r.x + 14.0, r.y, r.w - 28.0, r.h), font, 11.0, 550, pal.text_primary);
        }
        IdleFaceKind::Pet => {
            draw_text_left(surf, gpu, &time_str, Rect::new(r.x + 14.0, r.y, 54.0, r.h), "GeistMono", 10.8, 600, pal.text_secondary);
            let pet_rect = Rect::new(r.x + 70.0, r.y + 4.0, r.w - 84.0, r.h - 8.0);
            draw_pixel_pet(surf, pet_rect, st.settings.idle_pet, time_sec, pal.accent, pal.is_light, pet_hop);
            hits.actions.push((pet_rect, UiAction::PetClick));
        }
    }
    hits.actions.push((r, UiAction::Expand));
}

/* ==================== COMPACT PILL (EXACT MATCH TO store_03 TOP) ==================== */
fn draw_compact(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    springs: &IslandSprings,
    r: Rect,
    pal: &ThemePalette,
    font: &str,
    time_sec: f32,
    hits: &mut FrameHits,
) {
    if st.obs.recording || st.obs.streaming {
        let dot_col = if st.obs.streaming { COLOR_RED } else { COLOR_AMBER };
        fill_circle(surf, r.x + 16.0, r.y + r.h * 0.5, 4.0, dot_col);
        let label = format!("{}  {}", if st.obs.streaming { "LIVE" } else { "REC" }, st.obs.scene);
        draw_text_left(surf, gpu, &label, Rect::new(r.x + 26.0, r.y, r.w - 84.0, r.h), font, 11.2, 650, pal.text_primary);
        let elapsed = fmt_mmss(st.obs.elapsed_secs as u32);
        draw_text_right(surf, gpu, &elapsed, Rect::new(r.x + r.w - 60.0, r.y, 46.0, r.h), "GeistMono", 10.8, 600, dot_col);
    } else if let Some(dl) = &st.active_download {
        fill_circle(surf, r.x + 16.0, r.y + r.h * 0.5, 3.8, COLOR_GREEN);
        draw_text_left(surf, gpu, &dl.filename, Rect::new(r.x + 26.0, r.y, r.w - 102.0, r.h), font, 10.8, 600, pal.text_primary);
        let spd = format!("{:.1} MB/s", dl.speed_bps / 1_048_576.0);
        draw_text_right(surf, gpu, &spd, Rect::new(r.x + r.w - 76.0, r.y, 62.0, r.h), "GeistMono", 10.2, 600, COLOR_GREEN);
    } else if st.media.is_playing {
        // Exact store_03 compact pill: crisp 20x20 rounded cover far-left, clean equalizer far-right!
        let art_r = Rect::new(r.x + 11.0, r.y + (r.h - 20.0) * 0.5, 20.0, 20.0);
        if let Some((w, h, ref rgba)) = st.media.thumbnail_rgba {
            if let Some(bmp) = surf.get_or_upload_album_bitmap(w, h, rgba) {
                draw_rounded_bitmap(gpu, surf, &bmp, art_r, 5.5);
            } else {
                draw_default_cover_art(surf, art_r, 5.5, st.media.album_color);
            }
        } else {
            draw_default_cover_art(surf, art_r, 5.5, st.media.album_color);
        }
        if st.settings.title_in_pill {
            let line = if st.media.artist.is_empty() {
                st.media.title.clone()
            } else {
                format!("{} · {}", st.media.title, st.media.artist)
            };
            draw_text_left(surf, gpu, &line, Rect::new(r.x + 38.0, r.y, r.w - 92.0, r.h), font, 11.0, 550, pal.text_primary);
        }
        draw_pill_visualizer(
            surf,
            Rect::new(r.x + r.w - 44.0, r.y + (r.h - 15.0) * 0.5, 31.0, 15.0),
            st.settings.visualizer,
            Some(&springs.pill_bars),
            &st.media.spectrum,
            true,
            time_sec,
            pal.text_primary,
            pal.text_primary.with_alpha(0.75),
        );
        // Smooth 60-120 FPS hairline song progress bar along the bottom edge of the compact notch!
        let prog = (st.media.effective_position_sec() / st.media.duration_sec.max(1.0)).clamp(0.0, 1.0) as f32;
        let pb_w = (r.w - 36.0).max(20.0);
        let pb_x = r.x + 18.0;
        let pb_y = r.y + r.h - 3.2;
        fill_rrect(surf, Rect::new(pb_x, pb_y, pb_w, 2.0), 1.0, pal.text_primary.with_alpha(0.12));
        if prog > 0.002 {
            fill_rrect(surf, Rect::new(pb_x, pb_y, (pb_w * prog).max(3.0), 2.0), 1.0, pal.accent);
        }
    } else if st.settings.show_call_activity && st.privacy.mic_app.is_some() {
        let app = st.privacy.mic_app.as_deref().unwrap_or("Call");
        fill_circle(surf, r.x + 16.0, r.y + r.h * 0.5, 3.8, if st.telemetry.mic_muted { COLOR_RED } else { COLOR_GREEN });
        let now_ep = now_epoch();
        let active_mtg = if st.settings.meeting_countdown {
            st.calendar_events.iter().find(|e| e.start_epoch <= now_ep && e.end_epoch > now_ep)
        } else {
            None
        };
        let (lbl, right_t) = if let Some(m) = active_mtg {
            let rem = (m.end_epoch - now_ep).max(0) as u32;
            (m.title.as_str(), format!("{}m left", (rem / 60).max(1)))
        } else {
            (app, fmt_mmss(st.call_active_secs))
        };
        draw_text_left(surf, gpu, lbl, Rect::new(r.x + 26.0, r.y, r.w - 92.0, r.h), font, 11.0, 600, pal.text_primary);
        draw_text_right(surf, gpu, &right_t, Rect::new(r.x + r.w - 72.0, r.y, 58.0, r.h), "GeistMono", 11.2, 650, COLOR_GREEN);
    } else if st.timer_running {
        let lbl = if st.timer_break { "Break" } else { "Focus" };
        draw_icon(gpu, surf, Icon::Stopwatch, Rect::new(r.x + 14.0, r.y + (r.h - 14.0) * 0.5, 14.0, 14.0), pal.accent, 1.7);
        draw_text_left(surf, gpu, lbl, Rect::new(r.x + 32.0, r.y, 80.0, r.h), font, 11.2, 600, pal.text_secondary);
        let t = fmt_mmss(st.timer_remaining_secs);
        draw_text_right(surf, gpu, &t, Rect::new(r.x + r.w - 72.0, r.y, 58.0, r.h), "GeistMono", 12.0, 650, pal.text_primary);
    } else if st.ai_assistant.running {
        let pulse = 3.5 + (0.5 + 0.5 * (time_sec * 3.8).sin()) * 1.4;
        fill_circle(surf, r.x + 16.0, r.y + r.h * 0.5, pulse, pal.accent);
        draw_text_left(surf, gpu, "WinDock AI", Rect::new(r.x + 26.0, r.y, 72.0, r.h), font, 11.0, 650, pal.text_primary);
        draw_text_left(surf, gpu, &st.ai_assistant.status_line, Rect::new(r.x + 100.0, r.y, (r.w - 114.0).max(40.0), r.h), font, 10.6, 500, pal.text_secondary);
        hits.actions.push((r, UiAction::OpenTab(CardPanel::Agents)));
        return;
    } else if let Some(ag) = st.agents.iter().find(|a| matches!(a.status, AgentStatus::Working | AgentStatus::Waiting)) {
        let col = agent_brand_color(&ag.name);
        let is_wait = ag.status == AgentStatus::Waiting;
        let pulse = if !is_wait { 3.4 + (0.5 + 0.5 * (time_sec * 3.8).sin()) * 1.4 } else { 4.2 };
        fill_circle(surf, r.x + 16.0, r.y + r.h * 0.5, pulse, col);

        let name_w = (measure_text_width(surf, gpu, &ag.name, font, 11.2, 650) + 6.0).clamp(48.0, 86.0);
        draw_text_left(surf, gpu, &ag.name, Rect::new(r.x + 26.0, r.y, name_w, r.h), font, 11.2, 650, pal.text_primary);

        let badge_w = if is_wait { 46.0 } else { 26.0 };
        let msg_x = r.x + 26.0 + name_w + 2.0;
        let msg_w = (r.x + r.w - badge_w - 14.0 - msg_x).max(40.0);
        let verbose = if !ag.tool_label.is_empty() && !ag.detail.to_ascii_lowercase().starts_with(&ag.tool_label.to_ascii_lowercase()) {
            format!("{} · {}", ag.tool_label, ag.detail)
        } else {
            ag.detail.clone()
        };
        let txt_w = measure_text_width(surf, gpu, &verbose, font, 10.6, 500);
        let scroll_off = if txt_w > msg_w {
            let overflow = txt_w - msg_w;
            let phase = (0.5 - 0.5 * (time_sec * 0.85).cos()).clamp(0.0, 1.0);
            overflow * phase
        } else {
            0.0
        };
        let clip_r = Rect::new(msg_x, r.y + 4.0, msg_w, r.h - 8.0);
        let txt_r = Rect::new(msg_x - scroll_off, r.y, txt_w + 12.0, r.h);
        draw_text_clipped_left(surf, gpu, &verbose, txt_r, clip_r, font, 10.6, 500, pal.text_secondary);

        if is_wait {
            let wr = Rect::new(r.x + r.w - badge_w - 10.0, r.y + (r.h - 18.0) * 0.5, badge_w, 18.0);
            fill_rrect(surf, wr, 9.0, COLOR_AMBER.with_alpha(0.22));
            draw_text_center(surf, gpu, "Reply", wr, font, 9.4, 650, COLOR_AMBER);
        } else {
            let bx = r.x + r.w - 30.0;
            let mid_y = r.y + r.h * 0.5;
            for bi in 0..3 {
                let bh = 5.0 + (0.5 + 0.5 * (time_sec * 4.5 + bi as f32 * 1.3).sin()) * 7.0;
                fill_rrect(surf, Rect::new(bx + bi as f32 * 5.0, mid_y - bh * 0.5, 2.5, bh), 1.25, col);
            }
        }
        hits.actions.push((r, UiAction::OpenTab(CardPanel::Agents)));
        return;
    }
    hits.actions.push((r, UiAction::Expand));
}

/* ==================== HUDS (EXACT MATCH TO store_05 REMINDER + CLEAN VOLUME) ==================== */
fn draw_hud(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    r: Rect,
    pal: &ThemePalette,
    font: &str,
    hits: &mut FrameHits,
) {
    let Some(hud) = &st.active_hud else { return };
    let badge_col = hud.color.unwrap_or(pal.accent);

    if hud.kind == HudKind::Reminder {
        // Exact store_05 Reminder HUD: rounded square bell box + title/subtitle + "Snooze 10 min" + white "Done" pill!
        let icon_r = Rect::new(r.x + 16.0, r.y + (r.h - 36.0) * 0.5, 36.0, 36.0);
        fill_rrect(surf, icon_r, 11.0, pal.chip_bg);
        stroke_rrect(surf, icon_r, 11.0, pal.rim_stroke, 1.0);
        draw_icon(gpu, surf, Icon::Bell, Rect::new(icon_r.x + 9.0, icon_r.y + 9.0, 18.0, 18.0), pal.text_primary, 1.7);

        let text_w = r.w - 236.0;
        draw_text_left(surf, gpu, &hud.title, Rect::new(r.x + 62.0, r.y + 11.0, text_w, 20.0), font, 13.0, 650, pal.text_primary);
        let sub = if hud.subtitle.is_empty() { "Reminder · now" } else { hud.subtitle.as_str() };
        draw_text_left(surf, gpu, sub, Rect::new(r.x + 62.0, r.y + 32.0, text_w, 16.0), font, 11.0, 450, pal.text_secondary);

        let snooze = Rect::new(r.x + r.w - 166.0, r.y + (r.h - 32.0) * 0.5, 96.0, 32.0);
        let done = Rect::new(r.x + r.w - 64.0, r.y + (r.h - 32.0) * 0.5, 50.0, 32.0);
        fill_rrect(surf, snooze, 16.0, pal.chip_bg);
        stroke_rrect(surf, snooze, 16.0, pal.rim_stroke, 1.0);
        draw_text_center(surf, gpu, "Snooze 10 min", snooze, font, 10.6, 550, pal.text_primary);
        fill_rrect(surf, done, 16.0, if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) });
        draw_text_center(
            surf,
            gpu,
            "Done",
            done,
            font,
            10.8,
            650,
            if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) },
        );
        hits.actions.push((snooze, UiAction::SnoozeReminder));
        hits.actions.push((done, UiAction::DismissHud));
        return;
    }

    let icon_r = Rect::new(r.x + 14.0, r.y + (r.h - 28.0) * 0.5, 28.0, 28.0);
    let mut drew_logo = false;
    if let Some(ref ic_data) = hud.icon_rgba {
        let (iw, ih, ref rgba) = **ic_data;
        if let Some(bmp) = surf.get_or_upload_icon_bitmap(iw, ih, rgba) {
            draw_rounded_bitmap(gpu, surf, &bmp, icon_r, 7.5);
            drew_logo = true;
        }
    }
    if !drew_logo {
        fill_rrect(surf, icon_r, 8.0, badge_col.with_alpha(0.18));
        let ic = match hud.kind {
            HudKind::Volume => if hud.value.unwrap_or(1.0) <= 0.5 { Icon::VolumeX } else { Icon::Volume2 },
            HudKind::Brightness => Icon::Sun,
            HudKind::Charging => Icon::BatteryCharging,
            HudKind::Unplugged | HudKind::LowBattery => Icon::Battery,
            HudKind::DeviceConnected | HudKind::DeviceDisconnected => Icon::Bluetooth,
            HudKind::MicMuted => Icon::MicOff,
            HudKind::MicLive => Icon::Mic,
            HudKind::Copied | HudKind::DownloadDone => Icon::Check,
            HudKind::TimerDone => Icon::Stopwatch,
            HudKind::Color => Icon::Pipette,
            HudKind::LockKey => Icon::Lock,
            HudKind::Notification => Icon::Bell,
            _ => Icon::Sparkles,
        };
        draw_icon(gpu, surf, ic, Rect::new(icon_r.x + 6.0, icon_r.y + 6.0, 16.0, 16.0), badge_col, 1.7);
    }

    let has_pending_pair = hud.kind == HudKind::DeviceConnected
        && st.phone_deck.pending_pairs.iter().any(|p| p.status == 0);
    let text_w = if has_pending_pair {
        r.w - 174.0
    } else if hud.value.is_some() {
        r.w - 182.0
    } else {
        r.w - 60.0
    };
    if hud.subtitle.is_empty() {
        draw_text_left(surf, gpu, &hud.title, Rect::new(r.x + 48.0, r.y, text_w, r.h), font, 12.2, 600, pal.text_primary);
    } else {
        draw_text_left(surf, gpu, &hud.title, Rect::new(r.x + 48.0, r.y + 7.0, text_w, 18.0), font, 11.8, 650, pal.text_primary);
        draw_text_left(surf, gpu, &hud.subtitle, Rect::new(r.x + 48.0, r.y + 24.0, text_w, 16.0), font, 10.2, 450, pal.text_secondary);
    }
    if has_pending_pair {
        if let Some(pend) = st.phone_deck.pending_pairs.iter().find(|p| p.status == 0) {
            let deny_r = Rect::new(r.x + r.w - 122.0, r.y + (r.h - 26.0) * 0.5, 52.0, 26.0);
            let allow_r = Rect::new(r.x + r.w - 64.0, r.y + (r.h - 26.0) * 0.5, 54.0, 26.0);
            fill_rrect(surf, deny_r, 13.0, COLOR_RED.with_alpha(0.20));
            draw_text_center(surf, gpu, "Deny", deny_r, font, 10.4, 600, COLOR_RED);
            fill_rrect(surf, allow_r, 13.0, COLOR_GREEN);
            draw_text_center(surf, gpu, "Allow", allow_r, font, 10.4, 700, Rgba::hex(0x0c0c0e));
            hits.actions.push((deny_r, UiAction::DenyPhonePair(pend.id.clone())));
            hits.actions.push((allow_r, UiAction::ApprovePhonePair(pend.id.clone())));
        }
    }

    if let Some(val) = hud.value {
        let pct = (val / 100.0).clamp(0.0, 1.0);
        let bar_r = Rect::new(r.x + r.w - 128.0, r.y + r.h * 0.5 - 3.0, 82.0, 6.0);
        fill_rrect(surf, bar_r, 3.0, pal.chip_bg);
        let fill_c = match hud.kind {
            HudKind::Brightness => COLOR_YELLOW,
            HudKind::Charging => COLOR_GREEN,
            HudKind::LowBattery => COLOR_RED,
            _ => if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) },
        };
        fill_rrect(surf, Rect::new(bar_r.x, bar_r.y, (bar_r.w * pct).max(4.0), bar_r.h), 3.0, fill_c);
        let ptxt = format!("{:.0}%", val);
        draw_text_right(surf, gpu, &ptxt, Rect::new(r.x + r.w - 44.0, r.y, 32.0, r.h), "GeistMono", 10.8, 600, pal.text_secondary);
    }

    if hud.kind == HudKind::Color {
        let sw = Rect::new(r.x + r.w - 40.0, r.y + (r.h - 22.0) * 0.5, 22.0, 22.0);
        fill_rrect(surf, sw, 7.0, badge_col);
        stroke_rrect(surf, sw, 7.0, Rgba::from_u8(255, 255, 255, 180), 1.2);
    }
}

/* ==================== EXPANDED ISLAND + EXACT REAL WINDOCK ICON TAB BAR ==================== */
fn panel_icon(p: CardPanel) -> Icon {
    match p {
        CardPanel::Media => Icon::Music,
        CardPanel::Web => Icon::Globe,
        CardPanel::Notifications => Icon::Bell,
        CardPanel::Chat => Icon::MessageSquare,
        CardPanel::Agents => Icon::Terminal,
        CardPanel::Shelf => Icon::Folder,
        CardPanel::Clipboard => Icon::Clipboard,
        CardPanel::Widgets => Icon::Panels,
        CardPanel::Controls => Icon::Sliders,
        CardPanel::Launcher => Icon::AppGrid,
        CardPanel::Deck | CardPanel::Phone => Icon::Smartphone,
        CardPanel::Call => Icon::Headphones,
        CardPanel::Tiles => Icon::Gauge,
    }
}

pub fn tab_bar_metrics(st: &AppState, rect_x: f32, rect_w: f32) -> (f32, f32, f32) {
    let tabs = enabled_tabs(st);
    let slot_w = 27.0;
    let divider_gap = 12.0;
    let total_bar_w = tabs.len() as f32 * slot_w + divider_gap + slot_w;
    let tx = rect_x + (rect_w - total_bar_w) * 0.5;
    (tx, slot_w, divider_gap)
}

pub fn active_tab_center_x(st: &AppState, rect_x: f32, rect_w: f32) -> f32 {
    let tabs = enabled_tabs(st);
    let (tx, slot_w, _) = tab_bar_metrics(st, rect_x, rect_w);
    let idx = tabs.iter().position(|p| *p == st.active_tab).unwrap_or(0) as f32;
    tx + idx * slot_w + slot_w * 0.5
}

fn draw_expanded(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    springs: &IslandSprings,
    r: Rect,
    pal: &ThemePalette,
    font: &str,
    time_sec: f32,
    pet_hop: f32,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let pad = 18.0;
    let bar_y = r.y + 8.0;
    let bar_h = 26.0;

    // 1. Centered outline-icon Tab Bar with gliding pill indicator
    let tabs = enabled_tabs(st);
    let (mut tx, slot_w, divider_gap) = tab_bar_metrics(st, r.x, r.w);

    let unread_notices = st.notices.iter().any(|n| n.unread);
    let waiting_agents = st.agents.iter().any(|a| a.status == AgentStatus::Waiting);

    for &panel in &tabs {
        let slot_r = Rect::new(tx, bar_y, slot_w, bar_h);
        let is_active = panel == st.active_tab;
        let is_hov = hover_pt.map(|(px, py)| slot_r.contains(px, py)).unwrap_or(false);
        if is_hov && !is_active {
            fill_rrect(surf, Rect::new(slot_r.x + 2.0, slot_r.y + 1.0, slot_w - 4.0, 20.0), 6.0, pal.text_primary.with_alpha(0.08));
        }
        let ic_col = if is_active {
            pal.text_primary
        } else if is_hov {
            pal.text_primary.with_alpha(0.86)
        } else {
            pal.text_primary.with_alpha(0.38)
        };
        let ir = Rect::new(slot_r.x + (slot_w - 15.0) * 0.5, slot_r.y + 3.0, 15.0, 15.0);
        draw_icon(gpu, surf, panel_icon(panel), ir, ic_col, if is_active { 1.75 } else { 1.5 });

        if panel == CardPanel::Notifications && unread_notices && !is_active {
            fill_circle(surf, ir.x + ir.w + 0.5, ir.y + 1.0, 2.2, COLOR_RED);
        } else if panel == CardPanel::Agents && waiting_agents && !is_active {
            fill_circle(surf, ir.x + ir.w + 0.5, ir.y + 1.0, 2.2, COLOR_AMBER);
        }

        hits.actions.push((slot_r, UiAction::SelectTab(panel)));
        tx += slot_w;
    }

    // Gliding spring-animated active tab pill indicator
    let fallback_cx = active_tab_center_x(st, r.x, r.w);
    let dot_cx = if springs.tab_dot_x.value >= 0.0 && springs.tab_dot_x.target >= 0.0 {
        springs.tab_dot_x.value
    } else {
        fallback_cx
    };
    fill_rrect(surf, Rect::new(dot_cx - 7.0, bar_y + 21.0, 14.0, 3.0), 1.5, pal.accent.with_alpha(0.35));
    fill_rrect(surf, Rect::new(dot_cx - 5.5, bar_y + 21.2, 11.0, 2.6), 1.3, pal.text_primary);

    // Subtle vertical hairline divider `|`
    let div_x = tx + divider_gap * 0.5;
    draw_line(surf, div_x, bar_y + 5.0, div_x, bar_y + 17.0, pal.text_primary.with_alpha(0.18), 1.0);
    tx += divider_gap;

    // Inline Settings gear icon
    let gear_r = Rect::new(tx, bar_y, slot_w, bar_h);
    let gear_hov = hover_pt.map(|(px, py)| gear_r.contains(px, py)).unwrap_or(false);
    if gear_hov {
        fill_rrect(surf, Rect::new(gear_r.x + 2.0, gear_r.y + 1.0, slot_w - 4.0, 20.0), 6.0, pal.text_primary.with_alpha(0.08));
    }
    draw_icon(
        gpu,
        surf,
        Icon::Settings,
        Rect::new(gear_r.x + (slot_w - 15.0) * 0.5, gear_r.y + 3.0, 15.0, 15.0),
        if gear_hov { pal.text_primary } else { pal.text_primary.with_alpha(0.38) },
        1.5,
    );
    hits.actions.push((gear_r, UiAction::OpenSettings));

    let mut body_y = bar_y + bar_h + 6.0;

    // Optional Guided Tour Banner
    if let Some(step) = st.tour_step {
        let tour_r = Rect::new(r.x + pad, body_y, r.w - pad * 2.0, 36.0);
        fill_rrect(surf, tour_r, 10.0, pal.card_bg);
        stroke_rrect(surf, tour_r, 10.0, pal.rim_stroke, 1.0);
        let (title, sub) = match step {
            0 => ("This is WinDock", "Hover to open, move away to close. Scroll anywhere to switch tabs."),
            1 => ("Widgets, Shelf, Clipboard & Agents", "Pin any widget to your desktop or drop files straight onto the notch."),
            _ => ("Settings & Themes", "Click the gear icon to pick Glass, Black, White, Taskbar and AI agents."),
        };
        draw_text_left(surf, gpu, title, Rect::new(tour_r.x + 10.0, tour_r.y + 3.0, tour_r.w - 118.0, 15.0), font, 11.0, 650, pal.text_primary);
        draw_text_left(surf, gpu, sub, Rect::new(tour_r.x + 10.0, tour_r.y + 18.0, tour_r.w - 118.0, 15.0), font, 9.8, 450, pal.text_secondary);
        let skip_r = Rect::new(tour_r.x + tour_r.w - 102.0, tour_r.y + 7.0, 44.0, 22.0);
        let next_r = Rect::new(tour_r.x + tour_r.w - 52.0, tour_r.y + 7.0, 44.0, 22.0);
        fill_rrect(surf, skip_r, 11.0, pal.chip_bg);
        draw_text_center(surf, gpu, "Skip", skip_r, font, 10.0, 500, pal.text_secondary);
        fill_rrect(surf, next_r, 11.0, Rgba::rgb(255, 255, 255));
        draw_text_center(surf, gpu, if step < 2 { "Next" } else { "Done" }, next_r, font, 10.0, 650, Rgba::hex(0x0c0c0e));
        hits.actions.push((skip_r, UiAction::TourSkip));
        hits.actions.push((next_r, UiAction::TourNext));
        body_y += 42.0;
    }

    let body = Rect::new(r.x + pad, body_y, r.w - pad * 2.0, (r.y + r.h - body_y - 14.0).max(40.0));
    let slide_x = if springs.tab_slide_x.value.abs() > 0.25 { springs.tab_slide_x.value } else { 0.0 };
    let anim_body = Rect::new(body.x + slide_x, body.y, body.w, body.h);

    unsafe {
        surf.d2d_ctx.PushAxisAlignedClip(
            &body.d2d(),
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }

    match st.active_tab {
        CardPanel::Media => draw_tab_media(gpu, surf, st, springs, anim_body, pal, font, time_sec, hover_pt, hits),
        CardPanel::Shelf => draw_tab_shelf(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
        CardPanel::Clipboard => draw_tab_clipboard(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
        CardPanel::Widgets => draw_tab_widgets(gpu, surf, st, anim_body, pal, font, time_sec, pet_hop, hover_pt, hits),
        CardPanel::Controls => draw_tab_controls(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
        CardPanel::Launcher => draw_tab_launcher(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
        CardPanel::Call => draw_tab_call(gpu, surf, st, springs, anim_body, pal, font, hover_pt, hits),
        CardPanel::Notifications => draw_tab_notices(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
        CardPanel::Agents => draw_tab_agents(gpu, surf, st, anim_body, pal, font, time_sec, hover_pt, hits),
        CardPanel::Tiles => draw_tab_tiles(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
        CardPanel::Phone => draw_tab_phone(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
        CardPanel::Web => draw_tab_web(gpu, surf, st, anim_body, pal, font, time_sec, hover_pt, hits),
        CardPanel::Chat => draw_tab_chat(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
        CardPanel::Deck => draw_tab_deck(gpu, surf, st, anim_body, pal, font, hover_pt, hits),
    }

    unsafe {
        surf.d2d_ctx.PopAxisAlignedClip();
    }
}

/// Exact icon tab order matching real WinDock (`store_01`..`store_10`):
/// Music, Web, Notices, Chat, Agents, Shelf, Clipboard, Widgets, Controls, Apps, Deck, Calls (+ Tiles if active)
pub fn enabled_tabs(st: &AppState) -> Vec<CardPanel> {
    let mut list = vec![CardPanel::Media];
    if st.settings.web_panel { list.push(CardPanel::Web); }
    if st.settings.notifications_panel { list.push(CardPanel::Notifications); }
    if !st.settings.chat_twitch.is_empty() || !st.settings.chat_youtube.is_empty() || st.settings.chat_overlay {
        list.push(CardPanel::Chat);
    }
    if st.settings.agents_enabled { list.push(CardPanel::Agents); }
    if st.settings.shelf_enabled { list.push(CardPanel::Shelf); }
    if st.settings.clipboard_enabled { list.push(CardPanel::Clipboard); }
    list.push(CardPanel::Widgets);
    if st.settings.controls_panel { list.push(CardPanel::Controls); }
    if st.settings.launcher_panel { list.push(CardPanel::Launcher); }
    if st.settings.deck_panel { list.push(CardPanel::Deck); }
    else if st.settings.phone_share { list.push(CardPanel::Phone); }
    if st.settings.call_tab { list.push(CardPanel::Call); }
    if !st.tiles.is_empty() || st.active_tab == CardPanel::Tiles {
        list.push(CardPanel::Tiles);
    }
    if !list.contains(&st.active_tab) {
        list.push(st.active_tab);
    }
    list
}

/// Draws WinDock's signature sunset-disc fallback album art when no GSMTC thumbnail is present
fn draw_default_cover_art(surf: &WindowSurface, r: Rect, rad: f32, tint: Rgba) {
    fill_rrect(surf, r, rad, tint);
    // Subtle warm sunset glow disc inside
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.52;
    let disc_r = r.w * 0.28;
    fill_circle(surf, cx, cy, disc_r, Rgba::from_u8(255, 224, 130, 235));
    // Horizontal synthwave horizon cuts
    let cut_c = tint.with_alpha(0.92);
    for (dy, h) in [(0.16f32, 0.055f32), (0.34, 0.065), (0.54, 0.075)] {
        let ly = cy + disc_r * dy;
        fill_rrect(surf, Rect::new(cx - disc_r, ly, disc_r * 2.0, (disc_r * h).max(1.2)), 0.5, cut_c);
    }
}

fn is_hovered(hover_pt: Option<(f32, f32)>, r: Rect) -> bool {
    hover_pt.map(|(x, y)| r.contains(x, y)).unwrap_or(false)
}

/* ==================== 1. MUSIC PANEL (ENHANCED UI, SMOOTH LYRICS, ZERO-JITTER SCRUB) ==================== */
fn draw_smooth_lyrics_stage(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    springs: &IslandSprings,
    stage: Rect,
    pal: &ThemePalette,
    font: &str,
    eff_pos: f64,
) {
    fill_rrect(surf, stage, 12.0, pal.card_bg.with_alpha((pal.card_bg.a as f32 / 255.0 * 0.72).clamp(0.05, 0.55)));
    stroke_rrect(surf, stage, 12.0, pal.rim_stroke.with_alpha(0.18), 1.0);

    unsafe {
        surf.d2d_ctx.PushAxisAlignedClip(
            &Rect::new(stage.x + 4.0, stage.y + 2.0, (stage.w - 8.0).max(4.0), (stage.h - 4.0).max(4.0)).d2d(),
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }

    if st.media.lyrics_loading {
        draw_text_center(surf, gpu, "Finding synced lyrics...", stage, font, 11.4, 500, pal.text_muted);
        unsafe { surf.d2d_ctx.PopAxisAlignedClip(); }
        return;
    }

    if st.media.synced_lyrics.is_empty() {
        draw_text_center(surf, gpu, "No synced lyrics for this track", stage, font, 11.2, 480, pal.text_muted);
        unsafe { surf.d2d_ctx.PopAxisAlignedClip(); }
        return;
    }

    let active_idx = st.media.active_lyric_index(eff_pos).unwrap_or(0);
    let scroll_v = springs.lyric_scroll.value;
    let first = active_idx.saturating_sub(1);
    let last = (active_idx + 1).min(st.media.synced_lyrics.len().saturating_sub(1));

    for idx in first..=last {
        let line = &st.media.synced_lyrics[idx];
        let dy = idx as f32 - scroll_v;
        let cy = stage.y + stage.h * 0.5 + dy * 18.0;
        if cy < stage.y - 16.0 || cy > stage.y + stage.h + 16.0 {
            continue;
        }
        let dist = dy.abs();

        if idx != active_idx || dist > 0.65 {
            let alpha = (0.42 * (1.0 - (dist - 0.25).max(0.0) * 0.72)).clamp(0.0, 0.42);
            if alpha > 0.03 {
                let lr = Rect::new(stage.x + 12.0, cy - 7.5, stage.w - 24.0, 15.0);
                draw_text_center(surf, gpu, &line.text, lr, font, 10.5, 500, pal.text_primary.with_alpha(alpha));
            }
            continue;
        }

        // Active lyric line: true word-synced tracks use smooth left-to-right karaoke sweep;
        // sentence-synced & plain tracks highlight the entire active sentence cleanly in crisp white!
        let fs = 13.4;
        let weight = 650;
        let line_h = 20.0;
        let line_y = cy - line_h * 0.5;
        let total_w = measure_text_width(surf, gpu, &line.text, font, fs, weight).max(4.0);
        let line_fade = (1.0 - (dist * 0.9)).clamp(0.25, 1.0);
        let lit_col = if pal.is_light {
            pal.text_primary.with_alpha(line_fade)
        } else {
            Rgba::from_u8(255, 255, 255, (255.0 * line_fade).round() as u8)
        };
        let inner_w = (stage.w - 24.0).max(40.0);

        if !line.is_word_synced || line.words.is_empty() {
            let prog = ((eff_pos - line.start_sec) / (line.end_sec - line.start_sec).max(0.5))
                .clamp(0.0, 1.0) as f32;
            let start_x = if total_w <= inner_w {
                stage.x + (stage.w - total_w) * 0.5
            } else {
                let overflow = total_w - inner_w;
                stage.x + 12.0 - overflow * prog
            };
            let full_r = Rect::new(start_x, line_y, total_w + 16.0, line_h);
            draw_text_left(surf, gpu, &line.text, full_r, font, fs, weight, lit_col);
            continue;
        }

        let mut scan = 0usize;
        let mut sweep_w = total_w;
        let mut prev_end_byte = 0usize;
        let mut prev_end_sec = line.start_sec;
        let wc = line.words.len().max(1);

        for (wi, w) in line.words.iter().enumerate() {
            let (w_start, w_end) = if let Some(rel) = line.text[scan..].find(&w.text) {
                let s = scan + rel;
                let e = s + w.text.len();
                scan = e;
                (Some(s), Some(e))
            } else {
                (None, None)
            };

            if eff_pos <= w.start_sec {
                sweep_w = if wi == 0 {
                    0.0
                } else {
                    let gap_t = ((eff_pos - prev_end_sec) / (w.start_sec - prev_end_sec).max(0.02))
                        .clamp(0.0, 1.0) as f32;
                    let w0 = measure_text_width(surf, gpu, &line.text[..prev_end_byte], font, fs, weight);
                    let w1 = match w_start {
                        Some(s) => measure_text_width(surf, gpu, &line.text[..s], font, fs, weight),
                        None => total_w * (wi as f32 / wc as f32),
                    };
                    w0 + (w1 - w0) * gap_t
                };
                break;
            } else if eff_pos < w.end_sec {
                let (w_before, w_after) = match (w_start, w_end) {
                    (Some(s), Some(e)) => (
                        measure_text_width(surf, gpu, &line.text[..s], font, fs, weight),
                        measure_text_width(surf, gpu, &line.text[..e], font, fs, weight),
                    ),
                    _ => (
                        total_w * (wi as f32 / wc as f32),
                        total_w * ((wi + 1) as f32 / wc as f32),
                    ),
                };
                let raw_t = ((eff_pos - w.start_sec) / (w.end_sec - w.start_sec).max(0.06)).clamp(0.0, 1.0) as f32;
                sweep_w = w_before + (w_after - w_before) * raw_t;
                break;
            } else {
                if let Some(e) = w_end {
                    prev_end_byte = e;
                }
                prev_end_sec = w.end_sec;
                sweep_w = total_w;
            }
        }

        let start_x = if total_w <= inner_w {
            stage.x + (stage.w - total_w) * 0.5
        } else {
            let min_x = stage.x + stage.w - 12.0 - total_w;
            let max_x = stage.x + 12.0;
            (stage.x + stage.w * 0.5 - sweep_w).clamp(min_x, max_x)
        };

        let dim_col = pal.text_primary.with_alpha(0.32 * line_fade);
        let full_r = Rect::new(start_x, line_y, total_w + 16.0, line_h);
        draw_text_left(surf, gpu, &line.text, full_r, font, fs, weight, dim_col);
        if sweep_w > 0.5 {
            let clip_w = (sweep_w + 0.8).min(total_w + 4.0);
            let clip = Rect::new(start_x - 0.5, line_y - 2.0, clip_w, line_h + 4.0);
            draw_text_clipped_left(surf, gpu, &line.text, full_r, clip, font, fs, weight, lit_col);
        }
    }

    unsafe {
        surf.d2d_ctx.PopAxisAlignedClip();
    }
}

fn draw_tab_media(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    springs: &IslandSprings,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    time_sec: f32,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    // 1. Left: 80x80 album artwork scaled smoothly by `springs.art_scale` + subtle glow + real source badge
    let slot_sz = 80.0;
    let art_sc = springs.art_scale.value.clamp(0.88, 1.04);
    let art_sz = slot_sz * art_sc;
    let art_off = (slot_sz - art_sz) * 0.5;
    let art_slot = Rect::new(b.x + 4.0, b.y + 4.0, slot_sz, slot_sz);
    let art_r = Rect::new(art_slot.x + art_off, art_slot.y + art_off, art_sz, art_sz);
    let art_hov = is_hovered(hover_pt, art_slot);

    if st.settings.music_album_bg {
        fill_rrect(
            surf,
            Rect::new(art_r.x - 3.0, art_r.y - 3.0, art_r.w + 6.0, art_r.h + 6.0),
            19.0,
            st.media.album_color.with_alpha(if art_hov { 0.30 } else { 0.20 }),
        );
    }
    if let Some((w, h, ref rgba)) = st.media.thumbnail_rgba {
        if let Some(bmp) = surf.get_or_upload_album_bitmap(w, h, rgba) {
            draw_rounded_bitmap(gpu, surf, &bmp, art_r, 16.0);
        } else {
            draw_default_cover_art(surf, art_r, 16.0, st.media.album_color);
        }
    } else {
        draw_default_cover_art(surf, art_r, 16.0, st.media.album_color);
    }
    stroke_rrect(
        surf,
        art_r,
        16.0,
        if art_hov { pal.text_primary.with_alpha(0.32) } else { pal.text_primary.with_alpha(0.14) },
        1.0,
    );
    hits.actions.push((art_slot, UiAction::MediaPlayPause));

    // Overlapping source-app badge (real cached source app icon or album-tinted note badge)
    let badge_tint = if st.media.album_color.r + st.media.album_color.g + st.media.album_color.b > 0.4 {
        st.media.album_color
    } else {
        pal.accent
    };
    let badge_r = Rect::new(art_r.x + art_r.w - 17.0, art_r.y + art_r.h - 17.0, 24.0, 24.0);
    fill_rrect(surf, Rect::new(badge_r.x - 2.5, badge_r.y - 2.5, badge_r.w + 5.0, badge_r.h + 5.0), 9.0, pal.surface_bg);
    let mut drew_src = false;
    if !st.media.source_app.is_empty() {
        if let Some(ic_data) = crate::integrations::app_icons::get_cached_app_icon(&st.media.source_app, None) {
            if let Some(bmp) = surf.get_or_upload_arc_icon(&ic_data) {
                draw_rounded_bitmap(gpu, surf, &bmp, badge_r, 7.0);
                drew_src = true;
            }
        }
    }
    if !drew_src {
        fill_rrect(surf, badge_r, 7.0, badge_tint);
        draw_icon(gpu, surf, Icon::Music, Rect::new(badge_r.x + 5.0, badge_r.y + 5.0, 14.0, 14.0), Rgba::hex(0x0c0c0e), 1.8);
    }

    // 2. Middle: Crisp Title + readable artist/source + micro animated equalizer when playing
    let info_x = art_slot.x + slot_sz + 18.0;
    let info_w = (b.w - 244.0).max(110.0);
    draw_text_left(surf, gpu, &st.media.title, Rect::new(info_x, art_slot.y + 12.0, info_w, 25.0), font, 17.8, 700, pal.text_primary);
    let artist_txt = if st.media.artist.is_empty() {
        st.media.source_app.as_str()
    } else {
        st.media.artist.as_str()
    };
    let artist_col = if pal.is_light { pal.accent_text } else { pal.accent };
    draw_text_left(surf, gpu, artist_txt, Rect::new(info_x, art_slot.y + 39.0, info_w, 19.0), font, 13.0, 520, artist_col);
    if !st.media.source_app.is_empty() {
        let eq_x = info_x;
        let eq_y = art_slot.y + 61.0;
        if st.media.is_playing {
            draw_pill_visualizer(
                surf,
                Rect::new(eq_x, eq_y + 1.0, 16.0, 10.0),
                crate::core::config::PillVisualizer::Bars,
                Some(&springs.pill_bars),
                &st.media.spectrum,
                true,
                time_sec,
                pal.accent,
                pal.text_secondary,
            );
            draw_text_left(surf, gpu, &st.media.source_app, Rect::new(eq_x + 22.0, eq_y - 1.0, info_w - 22.0, 14.0), "GeistMono", 9.4, 500, pal.text_muted);
        } else {
            draw_text_left(surf, gpu, &st.media.source_app, Rect::new(eq_x, eq_y - 1.0, info_w, 14.0), "GeistMono", 9.4, 500, pal.text_muted);
        }
    }

    // 3. Right: Tactile circular transport controls (hoverable + luminous Play/Pause center)
    let mid_y = art_slot.y + slot_sz * 0.5;
    let prev_r = Rect::new(b.x + b.w - 126.0, mid_y - 17.0, 34.0, 34.0);
    let play_r = Rect::new(b.x + b.w - 84.0, mid_y - 21.0, 42.0, 42.0);
    let next_r = Rect::new(b.x + b.w - 34.0, mid_y - 17.0, 34.0, 34.0);

    let prev_hov = is_hovered(hover_pt, prev_r);
    let play_hov = is_hovered(hover_pt, play_r);
    let next_hov = is_hovered(hover_pt, next_r);

    if prev_hov {
        fill_circle(surf, prev_r.x + 17.0, prev_r.y + 17.0, 17.0, pal.chip_bg);
    }
    if next_hov {
        fill_circle(surf, next_r.x + 17.0, next_r.y + 17.0, 17.0, pal.chip_bg);
    }
    let play_bg = if pal.is_light {
        Rgba::hex(0x111114).with_alpha(if play_hov { 0.96 } else { 0.88 })
    } else {
        Rgba::from_u8(255, 255, 255, if play_hov { 255 } else { 240 })
    };
    let play_fg = if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) };
    fill_circle(surf, play_r.x + 21.0, play_r.y + 21.0, 21.0, play_bg);

    draw_icon(
        gpu,
        surf,
        Icon::Rewind,
        Rect::new(prev_r.x + 7.0, prev_r.y + 7.0, 20.0, 20.0),
        pal.text_primary.with_alpha(if prev_hov { 0.95 } else { 0.56 }),
        1.55,
    );
    draw_icon(
        gpu,
        surf,
        if st.media.is_playing { Icon::PauseBars } else { Icon::PlaySolid },
        Rect::new(play_r.x + 10.0, play_r.y + 10.0, 22.0, 22.0),
        play_fg,
        1.7,
    );
    draw_icon(
        gpu,
        surf,
        Icon::FastForward,
        Rect::new(next_r.x + 7.0, next_r.y + 7.0, 20.0, 20.0),
        pal.text_primary.with_alpha(if next_hov { 0.95 } else { 0.56 }),
        1.55,
    );
    hits.actions.push((prev_r, UiAction::MediaPrev));
    hits.actions.push((play_r, UiAction::MediaPlayPause));
    hits.actions.push((next_r, UiAction::MediaNext));

    // 4. Optional Gliding Smooth Lyrics Stage
    let eff_pos = st.media.effective_position_sec();
    if st.settings.show_lyrics && media_lyrics_extra_h(st) > 1.0 {
        let stage = Rect::new(b.x + 4.0, art_slot.y + slot_sz + 8.0, b.w - 8.0, 60.0);
        draw_smooth_lyrics_stage(gpu, surf, st, springs, stage, pal, font, eff_pos);
    }

    // 5. Upgraded Zero-Jitter Progress Bar with hover/drag tooltip
    let bar_y = b.y + b.h - 46.0;
    let bar_r = Rect::new(b.x + 4.0, bar_y, b.w - 8.0, 24.0);
    let prog = (eff_pos / st.media.duration_sec.max(1.0)).clamp(0.0, 1.0) as f32;
    let wave_col = if pal.is_light { pal.accent_text } else { pal.accent };
    let is_dragging_seek = st.media.seek_drag_ratio.is_some();
    let hover_ratio = if !is_dragging_seek {
        hover_pt.and_then(|(hx, hy)| {
            if bar_r.contains(hx, hy) {
                Some(((hx - bar_r.x) / bar_r.w).clamp(0.0, 1.0))
            } else {
                None
            }
        })
    } else {
        None
    };
    let hover_anim = if is_dragging_seek {
        1.0
    } else if hover_ratio.is_some() {
        springs.scrub_hover.value.max(0.65)
    } else {
        springs.scrub_hover.value
    };

    draw_progress_bar(
        gpu,
        surf,
        bar_r,
        prog,
        wave_col,
        pal.text_primary.with_alpha(0.18),
        hover_anim,
        is_dragging_seek,
        hover_ratio,
        st.media.duration_sec,
        font,
        pal.is_light,
    );
    let _ = time_sec;
    hits.actions.push((Rect::new(bar_r.x - 4.0, bar_r.y - 3.0, bar_r.w + 8.0, bar_r.h + 6.0), UiAction::DragSeek(bar_r)));

    // 6. Bottom Row: Elapsed | Inline Volume Slider | Remaining
    let foot_y = bar_y + 25.0;
    let left_t = fmt_mmss(eff_pos as u32);
    let rem_t = format!("-{}", fmt_mmss((st.media.duration_sec - eff_pos).max(0.0) as u32));
    draw_text_left(surf, gpu, &left_t, Rect::new(b.x + 4.0, foot_y, 58.0, 18.0), "GeistMono", 11.2, 500, if is_dragging_seek { pal.text_primary } else { pal.text_secondary });
    draw_text_right(surf, gpu, &rem_t, Rect::new(b.x + b.w - 62.0, foot_y, 58.0, 18.0), "GeistMono", 11.2, 500, if is_dragging_seek { pal.text_primary } else { pal.text_secondary });

    let vol_total_w = 142.0;
    let vol_x = b.x + (b.w - vol_total_w) * 0.5;
    let spk_r = Rect::new(vol_x, foot_y + 1.0, 18.0, 16.0);
    let spk_hov = is_hovered(hover_pt, spk_r);
    draw_icon(
        gpu,
        surf,
        if st.telemetry.muted { Icon::VolumeX } else { Icon::Volume2 },
        Rect::new(spk_r.x + 1.0, spk_r.y + 1.0, 14.0, 14.0),
        if spk_hov { pal.text_primary } else { pal.text_secondary },
        1.6,
    );
    hits.actions.push((spk_r, UiAction::ToggleMute));

    let vbar = Rect::new(vol_x + 24.0, foot_y + 6.5, 114.0, 4.5);
    let vbar_hit = Rect::new(vbar.x - 4.0, vbar.y - 8.0, vbar.w + 8.0, 20.0);
    let v_hov = is_hovered(hover_pt, vbar_hit);
    fill_rrect(surf, vbar, 2.25, pal.text_primary.with_alpha(0.18));
    let vfrac = if st.telemetry.muted { 0.0 } else { (st.telemetry.volume / 100.0).clamp(0.0, 1.0) };
    if vfrac > 0.01 {
        fill_rrect(surf, Rect::new(vbar.x, vbar.y, (vbar.w * vfrac).max(4.5), vbar.h), 2.25, pal.text_primary);
    }
    if v_hov {
        fill_circle(surf, vbar.x + vbar.w * vfrac, vbar.y + vbar.h * 0.5, 5.0, pal.text_primary);
    }
    hits.actions.push((vbar_hit, UiAction::DragVolume(vbar)));
}

/* ==================== 2. SHELF PANEL (EXACT MATCH TO store_10 & web_14) ==================== */
fn draw_tab_shelf(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    // Header: "Shelf · N files" left, white pill "[📱 Send to phone]" + trash icon right!
    draw_text_left(surf, gpu, "Shelf", Rect::new(b.x + 2.0, b.y + 2.0, 44.0, 22.0), font, 13.0, 650, pal.text_primary);
    let sub = if st.shelf.is_empty() {
        "· Drop files here".to_string()
    } else {
        format!("· {} file{}", st.shelf.len(), if st.shelf.len() == 1 { "" } else { "s" })
    };
    draw_text_left(surf, gpu, &sub, Rect::new(b.x + 42.0, b.y + 2.0, 160.0, 22.0), font, 12.0, 450, pal.text_muted);

    let trash_r = Rect::new(b.x + b.w - 28.0, b.y + 1.0, 26.0, 26.0);
    if !st.shelf.is_empty() {
        let thov = is_hovered(hover_pt, trash_r);
        if thov {
            fill_rrect(surf, trash_r, 8.0, COLOR_RED.with_alpha(0.18));
        }
        draw_icon(gpu, surf, Icon::Trash, Rect::new(trash_r.x + 5.0, trash_r.y + 5.0, 16.0, 16.0), if thov { COLOR_RED } else { pal.text_secondary }, 1.55);
        hits.actions.push((trash_r, UiAction::ClearShelf));
    }

    let send_r = Rect::new(b.x + b.w - if st.shelf.is_empty() { 132.0 } else { 166.0 }, b.y + 1.0, 130.0, 26.0);
    let send_hov = is_hovered(hover_pt, send_r);
    let pill_bg = if pal.is_light {
        Rgba::hex(0x111114).with_alpha(if send_hov { 0.98 } else { 0.90 })
    } else {
        Rgba::from_u8(255, 255, 255, if send_hov { 255 } else { 236 })
    };
    let pill_fg = if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) };
    fill_rrect(surf, send_r, 13.0, pill_bg);
    draw_icon(gpu, surf, Icon::Smartphone, Rect::new(send_r.x + 12.0, send_r.y + 6.0, 14.0, 14.0), pill_fg, 1.65);
    draw_text_left(surf, gpu, "Send to phone", Rect::new(send_r.x + 30.0, send_r.y, send_r.w - 36.0, send_r.h), font, 11.2, 650, pill_fg);
    hits.actions.push((send_r, UiAction::SelectTab(CardPanel::Phone)));

    let area = Rect::new(b.x, b.y + 34.0, b.w, b.h - 34.0);
    if st.shelf.is_empty() {
        fill_rrect(surf, area, 14.0, if st.drag_over { pal.accent.with_alpha(0.18) } else { pal.card_bg });
        stroke_rrect(surf, area, 14.0, if st.drag_over { pal.accent } else { pal.rim_stroke }, 1.1);
        draw_icon(gpu, surf, Icon::Folder, Rect::new(area.x + (area.w - 26.0) * 0.5, area.y + 24.0, 26.0, 26.0), pal.text_muted, 1.5);
        let msg = if st.drag_over { "Drop to keep it here" } else { "Drop anything on the island" };
        draw_text_center(surf, gpu, msg, Rect::new(area.x, area.y + 56.0, area.w, 20.0), font, 12.5, 600, pal.text_primary);
        draw_text_center(surf, gpu, "Files wait here until you drag them out or send to your phone", Rect::new(area.x, area.y + 78.0, area.w, 16.0), font, 10.5, 450, pal.text_muted);
        return;
    }

    // Horizontal row of crisp file-type tiles matching store_10 with hover highlight + remove button!
    let cols = 5usize;
    let gap = 10.0;
    let cw = (area.w - gap * (cols as f32 - 1.0)) / cols as f32;
    for (i, f) in st.shelf.iter().take(cols).enumerate() {
        let cx = area.x + i as f32 * (cw + gap);
        let tile = Rect::new(cx, area.y + 4.0, cw, area.h - 8.0);
        let hov = is_hovered(hover_pt, tile);
        if hov {
            fill_rrect(surf, tile, 14.0, pal.chip_bg);
        }
        let box_sz = (cw - 8.0).min(78.0);
        let box_r = Rect::new(tile.x + (tile.w - box_sz) * 0.5, tile.y + 2.0, box_sz, box_sz);
        let ext = f.ext.to_ascii_lowercase();
        let (bg, badge, ic) = match ext.as_str() {
            "pdf" => (Rgba::hex(0xf4c7c3), COLOR_RED, Icon::File),
            "png" | "jpg" | "jpeg" | "webp" => (Rgba::hex(0x3a245c), pal.accent, Icon::Image),
            "mp4" | "mov" | "mkv" => (Rgba::hex(0x2d1f44), COLOR_AMBER, Icon::Video),
            "mp3" | "wav" | "flac" => (Rgba::hex(0x1f1f24), COLOR_RED, Icon::Music),
            "" => (Rgba::hex(0xf6b93b), Rgba::hex(0xe58e26), Icon::Folder),
            _ => (Rgba::hex(0xdce8f8), COLOR_BLUE, Icon::File),
        };
        fill_rrect(surf, box_r, 13.0, bg);
        stroke_rrect(surf, box_r, 13.0, if hov { pal.accent.with_alpha(0.75) } else { pal.rim_stroke }, if hov { 1.3 } else { 1.0 });
        draw_icon(gpu, surf, ic, Rect::new(box_r.x + box_sz * 0.25, box_r.y + box_sz * 0.2, box_sz * 0.5, box_sz * 0.5), badge, 1.8);
        if !ext.is_empty() {
            let tag_r = Rect::new(box_r.x + 12.0, box_r.y + box_sz - 22.0, box_sz - 24.0, 15.0);
            fill_rrect(surf, tag_r, 4.0, badge);
            draw_text_center(surf, gpu, &ext.to_ascii_uppercase(), tag_r, "GeistMono", 8.5, 700, Rgba::rgb(255, 255, 255));
        }
        if hov {
            let rm_r = Rect::new(box_r.x + box_r.w - 19.0, box_r.y + 3.0, 16.0, 16.0);
            fill_circle(surf, rm_r.x + 8.0, rm_r.y + 8.0, 8.0, Rgba::from_u8(16, 16, 22, 220));
            draw_icon(gpu, surf, Icon::Close, Rect::new(rm_r.x + 3.5, rm_r.y + 3.5, 9.0, 9.0), Rgba::rgb(255, 255, 255), 1.5);
            hits.actions.push((rm_r, UiAction::RemoveShelfFile(i)));
        }
        draw_text_center(surf, gpu, &f.name, Rect::new(tile.x, box_r.y + box_r.h + 6.0, tile.w, 16.0), font, 10.5, 500, pal.text_primary);
        draw_text_center(surf, gpu, &fmt_bytes(f.size_bytes), Rect::new(tile.x, box_r.y + box_r.h + 22.0, tile.w, 14.0), "GeistMono", 9.0, 450, pal.text_muted);
        hits.actions.push((tile, UiAction::OpenShelfFile(i)));
    }
}

/* ==================== 3. CLIPBOARD PANEL (SCROLLABLE 100-ITEM HISTORY + DELETE + COPIED BADGE) ==================== */
fn draw_tab_clipboard(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let filters = ["All", "Text", "Links", "Images", "Files", "Snippets"];
    let mut fx = b.x;
    for (idx, lbl) in filters.iter().enumerate() {
        let fw = (lbl.len() as f32 * 6.5 + 18.0).max(36.0);
        let fr = Rect::new(fx, b.y, fw, 26.0);
        let active = st.clipboard_filter == idx;
        let hov = is_hovered(hover_pt, fr);
        if active {
            fill_rrect(surf, fr, 13.0, if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) });
        } else {
            fill_rrect(surf, fr, 13.0, if hov { pal.text_primary.with_alpha(0.14) } else { pal.chip_bg });
        }
        let tc = if active {
            if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) }
        } else if hov {
            pal.text_primary
        } else {
            pal.text_secondary
        };
        draw_text_center(surf, gpu, lbl, fr, font, 10.8, if active { 650 } else { 500 }, tc);
        hits.actions.push((fr, UiAction::SetClipFilter(idx)));
        fx += fw + 5.0;
    }

    let clr = Rect::new(b.x + b.w - 44.0, b.y, 44.0, 26.0);
    draw_text_right(surf, gpu, crate::core::i18n::tr(&st.settings.language, "Clear"), clr, font, 11.0, 500, if is_hovered(hover_pt, clr) { COLOR_RED } else { pal.text_muted });
    hits.actions.push((clr, UiAction::ClearClipboard));

    let area = Rect::new(b.x, b.y + 34.0, b.w, b.h - 34.0);

    if st.clipboard_filter == 5 {
        let cols = 3usize;
        let gap = 9.0;
        let cw = (area.w - gap * 2.0) / cols as f32;
        for (i, snip) in st.settings.snippets.iter().take(3).enumerate() {
            let cr = Rect::new(area.x + i as f32 * (cw + gap), area.y, cw, area.h - 2.0);
            let hov = is_hovered(hover_pt, cr);
            fill_rrect(surf, cr, 13.0, if hov { pal.chip_bg } else { pal.card_bg });
            stroke_rrect(surf, cr, 13.0, if hov { pal.accent.with_alpha(0.65) } else { pal.rim_stroke }, 1.0);
            fill_rrect(surf, Rect::new(cr.x, cr.y, cr.w, 26.0), 13.0, pal.accent.with_alpha(0.22));
            draw_icon(gpu, surf, Icon::Sparkles, Rect::new(cr.x + 10.0, cr.y + 6.0, 13.0, 13.0), pal.accent_text, 1.6);
            draw_text_left(surf, gpu, "Snippet", Rect::new(cr.x + 28.0, cr.y, 70.0, 26.0), font, 10.8, 600, pal.accent_text);
            draw_text_wrap(surf, gpu, snip, Rect::new(cr.x + 10.0, cr.y + 34.0, cr.w - 20.0, cr.h - 60.0), font, 11.2, 500, pal.text_primary);
            draw_text_left(surf, gpu, "Click to copy", Rect::new(cr.x + 10.0, cr.y + cr.h - 22.0, cr.w - 20.0, 16.0), font, 10.0, 450, pal.text_muted);
            hits.actions.push((cr, UiAction::CopySnippet(i)));
        }
        return;
    }

    let items: Vec<(usize, &crate::core::state::ClipboardEntry)> = st
        .clipboard
        .iter()
        .enumerate()
        .filter(|(_, e)| match st.clipboard_filter {
            1 => matches!(e.kind, ClipKind::Text | ClipKind::Color | ClipKind::Command | ClipKind::Code),
            2 => e.kind == ClipKind::Link,
            3 => e.kind == ClipKind::Image,
            4 => matches!(e.kind, ClipKind::File | ClipKind::Path),
            _ => true,
        })
        .collect();

    if items.is_empty() {
        fill_rrect(surf, area, 14.0, pal.card_bg);
        stroke_rrect(surf, area, 14.0, pal.rim_stroke, 1.0);
        draw_text_center(surf, gpu, "Copy anything: text, links, images or files appear here", area, font, 11.5, 500, pal.text_muted);
        return;
    }

    let page_sz = if st.settings.clipboard_list_layout { 6usize } else { 3usize };
    let total = items.len();
    let max_off = total.saturating_sub(page_sz);
    let off = st.clipboard_scroll.min(max_off);

    if total > page_sz {
        let nav_x = b.x + b.w - 146.0;
        let prev_r = Rect::new(nav_x, b.y + 3.0, 20.0, 20.0);
        let next_r = Rect::new(nav_x + 76.0, b.y + 3.0, 20.0, 20.0);
        fill_rrect(surf, prev_r, 6.0, if is_hovered(hover_pt, prev_r) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
        fill_rrect(surf, next_r, 6.0, if is_hovered(hover_pt, next_r) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
        draw_text_center(surf, gpu, "‹", prev_r, "GeistMono", 12.0, 700, if off > 0 { pal.text_primary } else { pal.text_muted });
        draw_text_center(surf, gpu, "›", next_r, "GeistMono", 12.0, 700, if off < max_off { pal.text_primary } else { pal.text_muted });
        let end_i = (off + page_sz).min(total);
        let rng = format!("{}-{}/{}", off + 1, end_i, total);
        draw_text_center(surf, gpu, &rng, Rect::new(nav_x + 20.0, b.y + 3.0, 56.0, 20.0), "GeistMono", 9.0, 600, pal.text_secondary);
        hits.actions.push((prev_r, UiAction::ScrollClipboard(-1)));
        hits.actions.push((next_r, UiAction::ScrollClipboard(1)));
    } else {
        let cnt = format!("{} items", total);
        draw_text_right(surf, gpu, &cnt, Rect::new(b.x + b.w - 118.0, b.y, 70.0, 26.0), "GeistMono", 9.4, 500, pal.text_muted);
    }

    let now_ep = now_epoch();
    let copied_id = st
        .last_copied_clip
        .and_then(|(id, t)| if t.elapsed().as_millis() < 1800 { Some(id) } else { None });

    if st.settings.clipboard_list_layout {
        let gap = 7.0;
        let cw = (area.w - gap) * 0.5;
        let rh = ((area.h - gap * 2.0 - 2.0) / 3.0).max(34.0);
        for (slot, (orig_i, item)) in items.iter().skip(off).take(6).enumerate() {
            let col = slot % 2;
            let row = slot / 2;
            let cr = Rect::new(area.x + col as f32 * (cw + gap), area.y + row as f32 * (rh + gap), cw, rh);
            let just_copied = copied_id == Some(item.id);
            let hov = is_hovered(hover_pt, cr);
            fill_rrect(surf, cr, 10.0, if just_copied { COLOR_GREEN.with_alpha(0.14) } else if hov { pal.chip_bg } else { pal.card_bg });
            stroke_rrect(surf, cr, 10.0, if just_copied { COLOR_GREEN.with_alpha(0.85) } else if hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, if just_copied { 1.3 } else { 1.0 });
            let (fg, ic) = match item.kind {
                ClipKind::File | ClipKind::Path => (COLOR_AMBER, Icon::File),
                ClipKind::Image => (COLOR_BLUE, Icon::Image),
                ClipKind::Command => (COLOR_GREEN, Icon::Terminal),
                ClipKind::Code => (pal.accent_text, Icon::Terminal),
                ClipKind::Link => (COLOR_BLUE, Icon::Globe),
                ClipKind::Color => (pal.accent_text, Icon::Pipette),
                ClipKind::Text => (pal.text_secondary, Icon::Clipboard),
            };
            if just_copied {
                draw_icon(gpu, surf, Icon::Check, Rect::new(cr.x + 10.0, cr.y + (cr.h - 13.0) * 0.5, 13.0, 13.0), COLOR_GREEN, 1.9);
            } else {
                draw_icon(gpu, surf, ic, Rect::new(cr.x + 10.0, cr.y + (cr.h - 13.0) * 0.5, 13.0, 13.0), fg, 1.55);
            }
            let one_line: String = if just_copied {
                format!("Copied! · {}", item.text.replace(['\r', '\n'], " ").chars().take(24).collect::<String>())
            } else {
                item.text.replace(['\r', '\n'], " ").chars().take(30).collect()
            };
            draw_text_left(surf, gpu, &one_line, Rect::new(cr.x + 28.0, cr.y, cr.w - 76.0, cr.h), font, 10.6, if just_copied { 650 } else { 500 }, if just_copied { COLOR_GREEN } else { pal.text_primary });
            let pin_r = Rect::new(cr.x + cr.w - 44.0, cr.y + (cr.h - 18.0) * 0.5, 18.0, 18.0);
            let del_r = Rect::new(cr.x + cr.w - 23.0, cr.y + (cr.h - 18.0) * 0.5, 18.0, 18.0);
            draw_icon(gpu, surf, Icon::Pin, Rect::new(pin_r.x + 3.0, pin_r.y + 3.0, 12.0, 12.0), if item.pinned { pal.accent_text } else if is_hovered(hover_pt, pin_r) { pal.text_primary } else { pal.text_muted }, 1.45);
            draw_icon(gpu, surf, Icon::Close, Rect::new(del_r.x + 4.0, del_r.y + 4.0, 10.0, 10.0), if is_hovered(hover_pt, del_r) { COLOR_RED } else { pal.text_muted }, 1.5);
            hits.actions.push((del_r, UiAction::DeleteClip(*orig_i)));
            hits.actions.push((pin_r, UiAction::PinClip(*orig_i)));
            hits.actions.push((cr, UiAction::CopyClip(*orig_i)));
        }
        return;
    }

    let cols = 3usize;
    let gap = 9.0;
    let cw = (area.w - gap * 2.0) / cols as f32;
    for (slot, (orig_i, item)) in items.iter().skip(off).take(cols).enumerate() {
        let cr = Rect::new(area.x + slot as f32 * (cw + gap), area.y, cw, area.h - 2.0);
        let just_copied = copied_id == Some(item.id);
        let hov = is_hovered(hover_pt, cr);
        fill_rrect(surf, cr, 13.0, if hov && !just_copied { pal.chip_bg } else { pal.card_bg });
        stroke_rrect(
            surf,
            cr,
            13.0,
            if just_copied { COLOR_GREEN.with_alpha(0.9) } else if hov { pal.accent.with_alpha(0.65) } else { pal.rim_stroke },
            if just_copied || hov { 1.35 } else { 1.0 },
        );

        let (hdr_bg, hdr_fg, kind_lbl, ic) = match item.kind {
            ClipKind::File | ClipKind::Path => (Rgba::from_u8(120, 82, 24, 95), COLOR_AMBER, "File", Icon::File),
            ClipKind::Image => (Rgba::from_u8(36, 94, 146, 95), COLOR_BLUE, "Image", Icon::Image),
            ClipKind::Command => (Rgba::from_u8(28, 105, 52, 95), COLOR_GREEN, "Command", Icon::Terminal),
            ClipKind::Code => (Rgba::from_u8(96, 60, 146, 95), pal.accent_text, "Code", Icon::Terminal),
            ClipKind::Link => (Rgba::from_u8(26, 78, 152, 95), COLOR_BLUE, "Link", Icon::Globe),
            ClipKind::Color => (Rgba::from_u8(110, 74, 156, 95), pal.accent_text, "Colour", Icon::Pipette),
            ClipKind::Text => (pal.chip_bg, pal.text_secondary, "Text", Icon::Clipboard),
        };
        let hdr_r = Rect::new(cr.x + 1.0, cr.y + 1.0, cr.w - 2.0, 26.0);
        fill_rrect(surf, hdr_r, 12.0, if just_copied { COLOR_GREEN.with_alpha(0.24) } else { hdr_bg });
        if just_copied {
            draw_icon(gpu, surf, Icon::Check, Rect::new(hdr_r.x + 9.0, hdr_r.y + 6.5, 13.0, 13.0), COLOR_GREEN, 1.9);
            draw_text_left(surf, gpu, "Copied!", Rect::new(hdr_r.x + 26.0, hdr_r.y, 76.0, hdr_r.h), font, 10.8, 700, COLOR_GREEN);
        } else {
            draw_icon(gpu, surf, ic, Rect::new(hdr_r.x + 9.0, hdr_r.y + 6.5, 13.0, 13.0), hdr_fg, 1.6);
            draw_text_left(surf, gpu, kind_lbl, Rect::new(hdr_r.x + 26.0, hdr_r.y, 70.0, hdr_r.h), font, 10.8, 600, hdr_fg);
        }
        let ago = now_ep.saturating_sub(item.timestamp_secs);
        let ts = if ago < 60 { "now".into() } else if ago < 3600 { format!("{}m", ago / 60) } else { format!("{}h", ago / 3600) };
        draw_text_right(surf, gpu, &ts, Rect::new(hdr_r.x + hdr_r.w - 44.0, hdr_r.y, 35.0, hdr_r.h), "GeistMono", 9.8, 500, pal.text_secondary);

        if item.kind == ClipKind::Color {
            let sw_col = parse_hex_color(item.text.trim(), "");
            fill_rrect(surf, Rect::new(cr.x + 10.0, cr.y + 36.0, 22.0, 22.0), 6.0, sw_col);
            stroke_rrect(surf, Rect::new(cr.x + 10.0, cr.y + 36.0, 22.0, 22.0), 6.0, pal.rim_stroke, 1.0);
            draw_text_left(surf, gpu, item.text.trim(), Rect::new(cr.x + 38.0, cr.y + 36.0, cr.w - 48.0, 22.0), "GeistMono", 12.2, 700, pal.text_primary);
        } else {
            draw_text_wrap(
                surf,
                gpu,
                &item.text,
                Rect::new(cr.x + 10.0, cr.y + 34.0, cr.w - 20.0, cr.h - 60.0),
                if matches!(item.kind, ClipKind::Link | ClipKind::Command | ClipKind::Code) { "GeistMono" } else { font },
                11.0,
                500,
                pal.text_primary,
            );
        }

        let foot = if just_copied {
            "Copied to clipboard"
        } else if item.pinned {
            "Pinned · click copy"
        } else {
            "Click to copy"
        };
        draw_text_left(
            surf,
            gpu,
            foot,
            Rect::new(cr.x + 10.0, cr.y + cr.h - 22.0, cr.w - 58.0, 16.0),
            font,
            9.6,
            if just_copied { 650 } else { 450 },
            if just_copied { COLOR_GREEN } else { pal.text_muted },
        );

        let pin_r = Rect::new(cr.x + cr.w - 46.0, cr.y + cr.h - 23.0, 18.0, 18.0);
        let del_r = Rect::new(cr.x + cr.w - 24.0, cr.y + cr.h - 23.0, 18.0, 18.0);
        draw_icon(gpu, surf, Icon::Pin, Rect::new(pin_r.x + 3.0, pin_r.y + 3.0, 12.0, 12.0), if item.pinned { pal.accent_text } else if is_hovered(hover_pt, pin_r) { pal.text_primary } else { pal.text_muted }, 1.5);
        draw_icon(gpu, surf, Icon::Close, Rect::new(del_r.x + 4.0, del_r.y + 4.0, 10.0, 10.0), if is_hovered(hover_pt, del_r) { COLOR_RED } else { pal.text_muted }, 1.5);
        hits.actions.push((del_r, UiAction::DeleteClip(*orig_i)));
        hits.actions.push((pin_r, UiAction::PinClip(*orig_i)));
        hits.actions.push((cr, UiAction::CopyClip(*orig_i)));
    }
}

/* ==================== 4. WIDGETS PANEL (EXACT MATCH TO store_07: 2x2 GRID + CENTER BELL!) ==================== */
fn draw_tab_widgets(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    time_sec: f32,
    pet_hop: f32,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let gap = 8.0;
    let cw = (b.w - gap) * 0.5;
    let ch = (b.h - gap) * 0.5;

    for slot in 0..4 {
        let kind = st.settings.chosen_widgets.get(slot).copied().unwrap_or(WidgetKind::Clock);
        let col = slot % 2;
        let row = slot / 2;
        let r = Rect::new(b.x + col as f32 * (cw + gap), b.y + row as f32 * (ch + gap), cw, ch);
        let hov = is_hovered(hover_pt, r);
        fill_rrect(surf, r, 15.0, if hov { pal.chip_bg } else { pal.card_bg });
        stroke_rrect(surf, r, 15.0, if hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, if hov { 1.2 } else { 1.0 });

        let inner = Rect::new(r.x + 14.0, r.y + 10.0, r.w - 28.0, r.h - 20.0);
        draw_widget_card_content(gpu, surf, st, kind, inner, pal, font, time_sec, pet_hop, Some(hits));
        hits.actions.push((r, UiAction::DragWidget(kind)));
    }

    let bell_r = Rect::new(b.x + b.w * 0.5 - 16.0, b.y + b.h * 0.5 - 16.0, 32.0, 32.0);
    let bell_hov = is_hovered(hover_pt, bell_r);
    fill_circle(surf, bell_r.x + 16.0, bell_r.y + 16.0, 17.5, pal.surface_bg);
    fill_circle(surf, bell_r.x + 16.0, bell_r.y + 16.0, 15.5, if bell_hov { pal.chip_bg } else { pal.card_bg });
    stroke_rrect(surf, bell_r, 16.0, if bell_hov { pal.accent } else { pal.text_primary.with_alpha(0.22) }, if bell_hov { 1.3 } else { 1.0 });
    draw_icon(gpu, surf, Icon::Bell, Rect::new(bell_r.x + 8.0, bell_r.y + 8.0, 16.0, 16.0), if bell_hov { pal.accent_text } else { pal.text_primary }, 1.6);
    hits.actions.insert(0, (bell_r, UiAction::AddQuickReminder("Quick 15m reminder".into())));
}

/// Shared pixel-exact widget content renderer used BOTH in the Island 2x2 grid AND on Desktop Widgets!
pub fn draw_widget_card_content(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    kind: WidgetKind,
    r: Rect,
    pal: &ThemePalette,
    font: &str,
    time_sec: f32,
    pet_hop: f32,
    mut hits: Option<&mut FrameHits>,
) {
    let now = LocalTime::now();
    let h24 = st.settings.effective_24h();
    match kind {
        WidgetKind::Clock | WidgetKind::DayClock | WidgetKind::AnalogClock => {
            // Exact store_07 top-left & desktop card: Big "8:24 AM" + "TUE" right, globe + "Tokyo" + time bottom!
            let t = now.fmt_hhmm(h24);
            draw_text_left(surf, gpu, &t, Rect::new(r.x, r.y - 2.0, r.w - 46.0, 30.0), "GeistMono", 22.0, 700, pal.text_primary);
            draw_text_right(surf, gpu, &now.weekday_short().to_ascii_uppercase(), Rect::new(r.x + r.w - 48.0, r.y + 2.0, 48.0, 18.0), font, 11.0, 600, pal.text_secondary);

            let city = st.settings.world_clock_cities.first().map(|s| s.as_str()).unwrap_or("Tokyo");
            draw_icon(gpu, surf, Icon::Globe, Rect::new(r.x, r.y + r.h - 16.0, 13.0, 13.0), pal.text_muted, 1.5);
            draw_text_left(surf, gpu, city, Rect::new(r.x + 17.0, r.y + r.h - 18.0, 100.0, 16.0), font, 11.2, 500, pal.text_secondary);
            let city_t = world_clock_time(city, h24);
            draw_text_right(surf, gpu, &city_t, Rect::new(r.x + r.w - 72.0, r.y + r.h - 18.0, 72.0, 16.0), "GeistMono", 11.2, 550, pal.text_primary);
        }
        WidgetKind::Date => {
            // Exact web_03 Calendar widget: Big day + THU NOV + "Week NN" right + S M T W T F S strip!
            draw_text_left(surf, gpu, &format!("{}", now.day), Rect::new(r.x, r.y - 2.0, 32.0, 26.0), "GeistMono", 22.0, 700, pal.text_primary);
            draw_text_left(surf, gpu, &format!("{} {}", now.weekday_short().to_ascii_uppercase(), now.month_short().to_ascii_uppercase()), Rect::new(r.x + 34.0, r.y + 2.0, 96.0, 18.0), font, 10.5, 600, pal.text_secondary);
            let doy = ((now.month as u32).saturating_sub(1) * 30 + now.day as u32).max(1);
            let wk = (doy / 7 + 1).min(53);
            draw_text_right(surf, gpu, &format!("Week {}", wk), Rect::new(r.x + r.w - 58.0, r.y + 2.0, 58.0, 16.0), "GeistMono", 9.6, 500, pal.text_muted);
            let days = ["S", "M", "T", "W", "T", "F", "S"];
            let dw = r.w / 7.0;
            for (i, d) in days.iter().enumerate() {
                let dx = r.x + i as f32 * dw;
                let is_today = i == (now.day_of_week as usize % 7);
                draw_text_center(surf, gpu, d, Rect::new(dx, r.y + 28.0, dw, 13.0), font, 9.0, 500, pal.text_muted);
                let num_r = Rect::new(dx + 3.0, r.y + 42.0, dw - 6.0, 18.0);
                if is_today {
                    fill_rrect(surf, num_r, 9.0, pal.accent);
                }
                let day_num = ((now.day as i32) - (now.day_of_week as i32) + i as i32).clamp(1, 31);
                draw_text_center(surf, gpu, &format!("{}", day_num), num_r, "GeistMono", 9.8, 650, if is_today { pal.on_accent } else { pal.text_primary });
            }
        }
        WidgetKind::Timer => {
            // Exact web_03 Focus Timer card: Circular dial left + title + white play circle + `-` / `+` + reset!
            let cx = r.x + 24.0;
            let cy = r.y + r.h * 0.5;
            fill_circle(surf, cx, cy, 22.0, pal.chip_bg);
            stroke_rrect(surf, Rect::new(cx - 22.0, cy - 22.0, 44.0, 44.0), 22.0, pal.accent.with_alpha(0.75), 2.0);
            draw_text_center(surf, gpu, &fmt_mmss(st.timer_remaining_secs), Rect::new(cx - 22.0, cy - 9.0, 44.0, 18.0), "GeistMono", 10.0, 700, pal.text_primary);

            draw_text_left(surf, gpu, if st.timer_break { "Break timer" } else { "Focus timer" }, Rect::new(r.x + 56.0, r.y + 4.0, r.w - 60.0, 18.0), font, 12.0, 650, pal.text_primary);
            draw_text_left(surf, gpu, &format!("{} + {} min", st.settings.focus_minutes, st.settings.break_minutes), Rect::new(r.x + 56.0, r.y + 21.0, r.w - 60.0, 15.0), font, 10.0, 450, pal.text_muted);

            let play_r = Rect::new(r.x + 56.0, r.y + r.h - 24.0, 24.0, 24.0);
            fill_rrect(surf, play_r, 12.0, if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) });
            draw_icon(
                gpu,
                surf,
                if st.timer_running { Icon::PauseBars } else { Icon::PlaySolid },
                Rect::new(play_r.x + 6.0, play_r.y + 6.0, 12.0, 12.0),
                if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) },
                1.6,
            );
            let min_r = Rect::new(r.x + 86.0, r.y + r.h - 24.0, 22.0, 24.0);
            fill_rrect(surf, min_r, 11.0, pal.chip_bg);
            draw_text_center(surf, gpu, "−", min_r, "GeistMono", 12.0, 700, pal.text_secondary);
            let plus_r = Rect::new(r.x + 112.0, r.y + r.h - 24.0, 22.0, 24.0);
            fill_rrect(surf, plus_r, 11.0, pal.chip_bg);
            draw_text_center(surf, gpu, "+", plus_r, "GeistMono", 12.0, 700, pal.text_secondary);
            let rst_r = Rect::new(r.x + 138.0, r.y + r.h - 24.0, 24.0, 24.0);
            fill_rrect(surf, rst_r, 12.0, pal.chip_bg);
            draw_icon(gpu, surf, Icon::Refresh, Rect::new(rst_r.x + 6.0, rst_r.y + 6.0, 12.0, 12.0), pal.text_secondary, 1.5);
            if let Some(h) = hits.as_deref_mut() {
                h.actions.push((play_r, UiAction::ToggleTimer));
                h.actions.push((min_r, UiAction::AdjustTimer(-5)));
                h.actions.push((plus_r, UiAction::AdjustTimer(5)));
                h.actions.push((rst_r, UiAction::ResetTimer));
            }
        }
        WidgetKind::Weather | WidgetKind::PlainWeather => {
            // Exact store_07 bottom-left & web_03 card: optional colourful sky tint + Cloud icon + big "17°" + H/L!
            if kind == WidgetKind::Weather && st.settings.weather_colourful {
                let cond_low = st.weather.condition.to_ascii_lowercase();
                let sky = if cond_low.contains("sun") || cond_low.contains("clear") {
                    Rgba::from_u8(28, 86, 160, 120)
                } else if cond_low.contains("rain") || cond_low.contains("storm") {
                    Rgba::from_u8(40, 52, 84, 130)
                } else {
                    Rgba::from_u8(52, 82, 116, 115)
                };
                fill_rrect(surf, Rect::new(r.x - 12.0, r.y - 8.0, r.w + 24.0, r.h + 16.0), 14.0, sky);
            }
            let ic = weather_icon_for(&st.weather.condition);
            let ic_col = if ic == Icon::Sun { COLOR_AMBER } else { pal.text_primary };
            draw_icon(gpu, surf, ic, Rect::new(r.x, r.y + 3.0, 24.0, 24.0), ic_col, 1.8);
            let t = fmt_temp(st.weather.temp_c, st.settings.weather_fahrenheit);
            draw_text_left(surf, gpu, &t, Rect::new(r.x + 32.0, r.y - 2.0, 90.0, 32.0), "GeistMono", 24.0, 700, pal.text_primary);
            let cond = format!("{} · {}", st.weather.condition, if st.weather.city.is_empty() { "Local" } else { st.weather.city.as_str() });
            draw_text_left(surf, gpu, &cond, Rect::new(r.x, r.y + r.h - 18.0, r.w - 78.0, 16.0), font, 10.8, 500, pal.text_secondary);
            let hl = format!("H {}  L {}", fmt_temp(st.weather.high_c, st.settings.weather_fahrenheit), fmt_temp(st.weather.low_c, st.settings.weather_fahrenheit));
            draw_text_right(surf, gpu, &hl, Rect::new(r.x + r.w - 80.0, r.y + r.h - 18.0, 80.0, 16.0), "GeistMono", 10.2, 500, pal.text_muted);
        }
        WidgetKind::Stats => {
            // Exact web_03 System Stats card: CPU / GPU / RAM live sparkline waveforms + download/upload footer!
            let rows = [
                ("CPU", format!("{:.0}%", st.telemetry.cpu_percent), &st.telemetry.cpu_hist, COLOR_BLUE),
                ("GPU", format!("{:.0}%", st.telemetry.gpu_percent), &st.telemetry.gpu_hist, pal.accent),
                ("RAM", format!("{:.0}%", st.telemetry.ram_percent), &st.telemetry.ram_hist, COLOR_AMBER),
            ];
            let sx = r.x + 34.0;
            let sw = (r.w - 74.0).max(40.0);
            for (i, (lbl, val, hist, col)) in rows.iter().enumerate() {
                let y = r.y + i as f32 * 16.5;
                draw_text_left(surf, gpu, lbl, Rect::new(r.x, y, 30.0, 14.0), "GeistMono", 9.6, 550, pal.text_muted);
                // Baseline + live 24-point sparkline waveform!
                draw_line(surf, sx, y + 11.5, sx + sw, y + 11.5, pal.chip_bg, 1.0);
                let step_x = sw / 23.0;
                for k in 0..23 {
                    let y0 = y + 11.5 - (hist[k] / 100.0).clamp(0.0, 1.0) * 10.0;
                    let y1 = y + 11.5 - (hist[k + 1] / 100.0).clamp(0.0, 1.0) * 10.0;
                    draw_line(surf, sx + k as f32 * step_x, y0, sx + (k + 1) as f32 * step_x, y1, *col, 1.35);
                }
                draw_text_right(surf, gpu, val, Rect::new(r.x + r.w - 36.0, y, 36.0, 14.0), "GeistMono", 9.8, 650, pal.text_primary);
            }
            let net = if st.settings.network_in_bits {
                format!("↓ {:.1} Mb/s   ↑ {:.1} Mb/s", st.telemetry.net_down_mbps, st.telemetry.net_up_mbps)
            } else {
                format!("↓ {:.1} MB/s   ↑ {:.1} MB/s", st.telemetry.net_down_mbps / 8.0, st.telemetry.net_up_mbps / 8.0)
            };
            draw_text_left(surf, gpu, &net, Rect::new(r.x, r.y + r.h - 15.0, r.w, 14.0), "GeistMono", 9.2, 500, pal.text_muted);
        }
        WidgetKind::Todo => {
            // Exact store_07 top-right card: "To do  2" + round "+" button + radio circles!
            let open_n = st.settings.todos.iter().filter(|t| !t.done).count();
            draw_text_left(surf, gpu, &format!("To do  {}", open_n), Rect::new(r.x, r.y, r.w - 30.0, 18.0), font, 12.2, 650, pal.text_primary);
            let plus_r = Rect::new(r.x + r.w - 22.0, r.y - 1.0, 22.0, 22.0);
            fill_rrect(surf, plus_r, 11.0, pal.chip_bg);
            draw_icon(gpu, surf, Icon::Plus, Rect::new(plus_r.x + 5.0, plus_r.y + 5.0, 12.0, 12.0), pal.text_secondary, 1.6);
            if let Some(h) = hits.as_deref_mut() {
                h.actions.push((plus_r, UiAction::AddTodo));
            }

            for (i, td) in st.settings.todos.iter().take(2).enumerate() {
                let ty = r.y + 24.0 + i as f32 * 21.0;
                let tr = Rect::new(r.x, ty, r.w, 18.0);
                let circ = Rect::new(r.x + 1.0, ty + 2.0, 13.0, 13.0);
                if td.done {
                    fill_rrect(surf, circ, 6.5, COLOR_GREEN);
                    draw_icon(gpu, surf, Icon::Check, Rect::new(circ.x + 2.5, circ.y + 2.5, 8.0, 8.0), Rgba::hex(0x0c0c0e), 1.8);
                } else {
                    stroke_rrect(surf, circ, 6.5, pal.text_muted, 1.3);
                }
                draw_text_left(surf, gpu, &td.text, Rect::new(r.x + 20.0, ty, r.w - 22.0, 17.0), font, 11.2, 500, if td.done { pal.text_muted } else { pal.text_primary });
                if let Some(h) = hits.as_deref_mut() {
                    h.actions.push((tr, UiAction::ToggleTodo(td.id)));
                }
            }
        }
        WidgetKind::Battery => {
            // Exact store_07 bottom-right card: battery icon + "This PC" + green pill bar + "100%"!
            let my = r.y + r.h * 0.5;
            let ic = if st.telemetry.battery_charging { Icon::BatteryCharging } else { Icon::Battery };
            draw_icon(gpu, surf, ic, Rect::new(r.x, my - 8.0, 16.0, 16.0), pal.text_secondary, 1.5);
            draw_text_left(surf, gpu, "This PC", Rect::new(r.x + 22.0, my - 9.0, 62.0, 18.0), font, 12.0, 550, pal.text_primary);
            let bar = Rect::new(r.x + 88.0, my - 3.5, (r.w - 138.0).max(40.0), 7.0);
            fill_rrect(surf, bar, 3.5, pal.chip_bg);
            let frac = (st.telemetry.battery_percent as f32 / 100.0).clamp(0.05, 1.0);
            fill_rrect(surf, Rect::new(bar.x, bar.y, bar.w * frac, bar.h), 3.5, COLOR_GREEN);
            draw_text_right(surf, gpu, &format!("{}%", st.telemetry.battery_percent), Rect::new(r.x + r.w - 46.0, my - 9.0, 46.0, 18.0), "GeistMono", 12.0, 650, COLOR_GREEN);
        }
        WidgetKind::Currency => {
            let has_ticker = !st.settings.ticker_symbols.trim().is_empty() && !st.prices.is_empty();
            draw_text_left(surf, gpu, if has_ticker { "Markets & FX" } else { "Currency (USD)" }, Rect::new(r.x, r.y, r.w, 16.0), font, 11.0, 600, pal.text_secondary);
            if has_ticker {
                for (i, q) in st.prices.iter().take(2).enumerate() {
                    let y = r.y + 22.0 + i as f32 * 20.0;
                    draw_text_left(surf, gpu, &q.symbol, Rect::new(r.x, y, 54.0, 16.0), "GeistMono", 10.8, 650, pal.text_primary);
                    let col = if q.change_pct >= 0.0 { COLOR_GREEN } else { COLOR_RED };
                    draw_text_right(surf, gpu, &format!("${:.2} ({:+.1}%)", q.price, q.change_pct), Rect::new(r.x + 54.0, y, r.w - 54.0, 16.0), "GeistMono", 10.2, 600, col);
                }
            } else {
                for (i, (code, rate)) in st.currency_rates.iter().take(2).enumerate() {
                    let y = r.y + 22.0 + i as f32 * 20.0;
                    draw_text_left(surf, gpu, &format!("USD/{}", code), Rect::new(r.x, y, 64.0, 16.0), "GeistMono", 10.8, 650, pal.text_primary);
                    draw_text_right(surf, gpu, &format!("{:.2}", rate), Rect::new(r.x + 64.0, y, r.w - 64.0, 16.0), "GeistMono", 10.8, 600, COLOR_GREEN);
                }
            }
        }
        WidgetKind::Calculator => {
            let ans = evaluate_expression(&st.calc_input, &st.currency_rates);
            let expr_r = Rect::new(r.x, r.y, r.w, 20.0);
            if st.calc_focused {
                fill_rrect(surf, expr_r, 6.0, pal.chip_bg);
                stroke_rrect(surf, expr_r, 6.0, pal.accent, 1.0);
            }
            let expr_disp = if st.calc_focused {
                format!("{}|", st.calc_input)
            } else {
                st.calc_input.clone()
            };
            draw_text_left(surf, gpu, &expr_disp, Rect::new(expr_r.x + 4.0, expr_r.y, expr_r.w - 8.0, expr_r.h), "GeistMono", 10.5, 500, if st.calc_focused { pal.text_primary } else { pal.text_secondary });
            draw_text_left(surf, gpu, &format!("= {}", ans), Rect::new(r.x, r.y + 24.0, r.w - 46.0, 28.0), "GeistMono", 19.0, 700, pal.accent_text);
            let cp_r = Rect::new(r.x + r.w - 42.0, r.y + 28.0, 40.0, 20.0);
            fill_rrect(surf, cp_r, 6.0, pal.chip_bg);
            draw_text_center(surf, gpu, "Copy", cp_r, font, 9.2, 600, pal.text_secondary);
            if let Some(h) = hits.as_deref_mut() {
                h.actions.push((cp_r, UiAction::CopyCalcAnswer));
                h.actions.push((r, UiAction::FocusCalc));
            }
        }
        WidgetKind::Ping => {
            draw_text_left(surf, gpu, &st.ping.host, Rect::new(r.x, r.y, r.w, 16.0), "GeistMono", 10.5, 550, pal.text_secondary);
            draw_text_left(surf, gpu, &format!("{:.0} ms", st.ping.latency_ms), Rect::new(r.x, r.y + 20.0, r.w, 26.0), "GeistMono", 20.0, 700, COLOR_GREEN);
            draw_text_left(surf, gpu, &format!("Jitter {:.1}ms · Loss {:.0}%", st.ping.jitter_ms, st.ping.loss_pct), Rect::new(r.x, r.y + r.h - 15.0, r.w, 14.0), "GeistMono", 9.4, 500, pal.text_muted);
        }
        WidgetKind::Website => {
            for (i, site) in st.sites.iter().take(2).enumerate() {
                let y = r.y + 8.0 + i as f32 * 24.0;
                fill_circle(surf, r.x + 5.0, y + 8.0, 3.5, if site.up { COLOR_GREEN } else { COLOR_RED });
                draw_text_left(surf, gpu, &site.url, Rect::new(r.x + 15.0, y, r.w - 60.0, 16.0), font, 10.8, 550, pal.text_primary);
                draw_text_right(surf, gpu, &format!("{}ms", site.latency_ms), Rect::new(r.x + r.w - 44.0, y, 44.0, 16.0), "GeistMono", 10.0, 500, pal.text_muted);
            }
        }
        WidgetKind::Air => {
            let aqi = st.weather.aqi_us.unwrap_or(35);
            draw_text_left(surf, gpu, &format!("AQI {}", aqi), Rect::new(r.x, r.y + 4.0, r.w, 26.0), "GeistMono", 20.0, 700, COLOR_GREEN);
            draw_text_left(surf, gpu, &format!("PM2.5 {:.1}", st.weather.pm25.unwrap_or(8.4)), Rect::new(r.x, r.y + r.h - 16.0, r.w, 16.0), "GeistMono", 10.2, 500, pal.text_secondary);
        }
        WidgetKind::Sun => {
            draw_icon(gpu, surf, Icon::Sun, Rect::new(r.x, r.y + 4.0, 15.0, 15.0), COLOR_YELLOW, 1.6);
            let sun_str = format!("{} / {}", st.weather.sunrise, st.weather.sunset);
            draw_text_left(surf, gpu, &sun_str, Rect::new(r.x + 20.0, r.y + 3.0, r.w - 20.0, 18.0), "GeistMono", 11.2, 600, pal.text_primary);
            draw_icon(gpu, surf, Icon::Moon, Rect::new(r.x, r.y + r.h - 17.0, 13.0, 13.0), pal.accent, 1.6);
            draw_text_left(surf, gpu, moon_phase_name(), Rect::new(r.x + 18.0, r.y + r.h - 18.0, r.w - 18.0, 16.0), font, 10.6, 500, pal.text_secondary);
        }
        WidgetKind::Progress => {
            let (d, w, m, y) = time_progress_percents();
            for (idx, (lbl, val)) in [("Day", d), ("Week", w), ("Month", m), ("Year", y)].iter().enumerate() {
                let col = idx % 2;
                let row = idx / 2;
                let px = r.x + col as f32 * (r.w * 0.5 + 4.0);
                let py = r.y + 6.0 + row as f32 * 28.0;
                let bw = r.w * 0.5 - 6.0;
                draw_text_left(surf, gpu, lbl, Rect::new(px, py, 44.0, 14.0), font, 9.8, 550, pal.text_secondary);
                draw_text_right(surf, gpu, &format!("{:.0}%", val), Rect::new(px + bw - 34.0, py, 34.0, 14.0), "GeistMono", 9.8, 650, pal.text_primary);
                fill_rrect(surf, Rect::new(px, py + 15.0, bw, 4.0), 2.0, pal.chip_bg);
                fill_rrect(surf, Rect::new(px, py + 15.0, bw * (val / 100.0).clamp(0.03, 1.0), 4.0), 2.0, pal.accent);
            }
        }
        WidgetKind::ScreenTime | WidgetKind::PlayTime => {
            let list = if kind == WidgetKind::PlayTime { &st.play_time_secs } else { &st.screen_time_secs };
            draw_text_left(surf, gpu, kind.label(), Rect::new(r.x, r.y, r.w, 16.0), font, 11.2, 650, pal.text_primary);
            for (i, (app, secs)) in list.iter().take(2).enumerate() {
                let y = r.y + 22.0 + i as f32 * 20.0;
                draw_text_left(surf, gpu, app, Rect::new(r.x, y, r.w - 42.0, 16.0), font, 10.5, 500, pal.text_primary);
                draw_text_right(surf, gpu, &format!("{}m", (secs / 60).max(1)), Rect::new(r.x + r.w - 40.0, y, 40.0, 16.0), "GeistMono", 10.2, 600, pal.accent_text);
            }
        }
        WidgetKind::Note => {
            if st.note_focused {
                stroke_rrect(surf, Rect::new(r.x - 3.0, r.y - 2.0, r.w + 6.0, r.h + 4.0), 8.0, pal.accent, 1.1);
            }
            let disp = if st.note_focused {
                format!("{}|", st.settings.note_text)
            } else if st.settings.note_text.is_empty() {
                "Click to write a note".to_string()
            } else {
                st.settings.note_text.clone()
            };
            draw_text_wrap(
                surf,
                gpu,
                &disp,
                r,
                font,
                11.0,
                500,
                if !st.note_focused && st.settings.note_text.is_empty() { pal.text_muted } else { pal.text_primary },
            );
            if let Some(h) = hits.as_deref_mut() {
                h.actions.push((r, UiAction::FocusNote));
            }
        }
        WidgetKind::Countdown => {
            draw_text_left(surf, gpu, &st.settings.countdown_title, Rect::new(r.x, r.y, r.w, 16.0), font, 11.5, 600, pal.accent_text);
            let days_txt = match days_until_date(&st.settings.countdown_date) {
                Some(d) if d > 0 => format!("{} days", d),
                Some(0) => "Today!".into(),
                Some(d) => format!("{}d ago", -d),
                None => "Set date".into(),
            };
            draw_text_left(surf, gpu, &days_txt, Rect::new(r.x, r.y + 20.0, r.w, 26.0), "GeistMono", 20.0, 700, pal.text_primary);
            draw_text_left(surf, gpu, &st.settings.countdown_date, Rect::new(r.x, r.y + r.h - 15.0, r.w, 14.0), "GeistMono", 9.8, 450, pal.text_muted);
        }
        WidgetKind::Photos => {
            let count = st.photo_paths.len();
            let cur_name = st
                .photo_paths
                .get(st.photo_index % count.max(1))
                .and_then(|p| std::path::Path::new(p).file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "No photos found".into());
            draw_text_left(surf, gpu, &format!("Photos ({})", count), Rect::new(r.x, r.y, r.w, 16.0), font, 11.5, 650, pal.text_primary);
            draw_text_left(surf, gpu, &cur_name, Rect::new(r.x, r.y + 22.0, r.w, 18.0), font, 10.8, 500, pal.text_secondary);
            draw_text_left(surf, gpu, "Click to open in Photos", Rect::new(r.x, r.y + r.h - 15.0, r.w, 14.0), font, 9.6, 450, pal.text_muted);
            if let Some(h) = hits.as_deref_mut() {
                h.actions.push((r, UiAction::OpenPhoto));
            }
        }
        WidgetKind::MusicCover | WidgetKind::MusicRecord => {
            let art_sz = (r.h - 4.0).clamp(40.0, 56.0);
            let art_r = Rect::new(r.x, r.y + (r.h - art_sz) * 0.5, art_sz, art_sz);
            let rad = if kind == WidgetKind::MusicRecord { art_sz * 0.5 } else { 10.0 };
            if let Some((tw, th, ref rgba)) = st.media.thumbnail_rgba {
                if let Some(bmp) = surf.get_or_upload_album_bitmap(tw, th, rgba) {
                    draw_rounded_bitmap(gpu, surf, &bmp, art_r, rad);
                } else {
                    draw_default_cover_art(surf, art_r, rad, st.media.album_color);
                }
            } else {
                draw_default_cover_art(surf, art_r, rad, st.media.album_color);
            }
            if kind == WidgetKind::MusicRecord {
                let cx = art_r.x + art_sz * 0.5;
                let cy = art_r.y + art_sz * 0.5;
                stroke_rrect(surf, art_r, art_sz * 0.5, pal.text_primary.with_alpha(0.28), 1.2);
                fill_circle(surf, cx, cy, 5.5, pal.card_bg);
                let ang = if st.media.is_playing { time_sec * 2.2 } else { 0.4 };
                fill_circle(surf, cx + ang.cos() * (art_sz * 0.34), cy + ang.sin() * (art_sz * 0.34), 2.0, pal.accent);
            }
            let tx = art_r.x + art_sz + 10.0;
            let tw = (r.w - art_sz - 14.0).max(60.0);
            draw_text_left(surf, gpu, &st.media.title, Rect::new(tx, r.y + 6.0, tw, 18.0), font, 11.8, 650, pal.text_primary);
            draw_text_left(surf, gpu, &st.media.artist, Rect::new(tx, r.y + 26.0, tw, 16.0), font, 10.4, 450, pal.text_secondary);
            draw_text_left(surf, gpu, if st.media.is_playing { "Playing · click to toggle" } else { "Paused · click to play" }, Rect::new(tx, r.y + r.h - 16.0, tw, 14.0), font, 9.4, 450, pal.text_muted);
            let _ = pet_hop;
            if let Some(h) = hits.as_deref_mut() {
                h.actions.push((art_r, UiAction::MediaPlayPause));
            }
        }
    }
}

/* ==================== 5. CONTROLS PANEL ==================== */
fn draw_tab_controls(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let half = (b.w - 8.0) * 0.5;
    let pill_fg = if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) };

    // Volume Card
    let vc = Rect::new(b.x, b.y, half, 50.0);
    let v_hov = is_hovered(hover_pt, vc);
    fill_rrect(surf, vc, 13.0, pal.card_bg);
    stroke_rrect(surf, vc, 13.0, if v_hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, 1.0);
    draw_icon(gpu, surf, if st.telemetry.muted { Icon::VolumeX } else { Icon::Volume2 }, Rect::new(vc.x + 12.0, vc.y + 9.0, 14.0, 14.0), pal.text_secondary, 1.6);
    draw_text_left(surf, gpu, "Volume", Rect::new(vc.x + 31.0, vc.y + 8.0, 80.0, 16.0), font, 11.2, 600, pal.text_secondary);
    draw_text_right(surf, gpu, &format!("{:.0}%", st.telemetry.volume), Rect::new(vc.x + vc.w - 50.0, vc.y + 8.0, 38.0, 16.0), "GeistMono", 11.0, 650, pal.text_primary);
    let vbar = Rect::new(vc.x + 12.0, vc.y + 33.0, vc.w - 24.0, 6.0);
    fill_rrect(surf, vbar, 3.0, pal.chip_bg);
    let vfrac = (st.telemetry.volume / 100.0).clamp(0.0, 1.0);
    fill_rrect(surf, Rect::new(vbar.x, vbar.y, (vbar.w * vfrac).max(6.0), vbar.h), 3.0, pill_fg);
    fill_circle(surf, vbar.x + vbar.w * vfrac, vbar.y + 3.0, if v_hov { 6.0 } else { 4.8 }, pill_fg);
    hits.actions.push((Rect::new(vbar.x - 4.0, vbar.y - 10.0, vbar.w + 8.0, 24.0), UiAction::DragVolume(vbar)));

    // Brightness Card
    let bc = Rect::new(b.x + half + 8.0, b.y, half, 50.0);
    let b_hov = is_hovered(hover_pt, bc);
    fill_rrect(surf, bc, 13.0, pal.card_bg);
    stroke_rrect(surf, bc, 13.0, if b_hov { COLOR_YELLOW.with_alpha(0.55) } else { pal.rim_stroke }, 1.0);
    draw_icon(gpu, surf, Icon::Sun, Rect::new(bc.x + 12.0, bc.y + 9.0, 14.0, 14.0), COLOR_YELLOW, 1.6);
    draw_text_left(surf, gpu, "Brightness", Rect::new(bc.x + 31.0, bc.y + 8.0, 86.0, 16.0), font, 11.2, 600, pal.text_secondary);
    draw_text_right(surf, gpu, &format!("{:.0}%", st.telemetry.brightness), Rect::new(bc.x + bc.w - 50.0, bc.y + 8.0, 38.0, 16.0), "GeistMono", 11.0, 650, pal.text_primary);
    let bbar = Rect::new(bc.x + 12.0, bc.y + 33.0, bc.w - 24.0, 6.0);
    fill_rrect(surf, bbar, 3.0, pal.chip_bg);
    let bfrac = (st.telemetry.brightness / 100.0).clamp(0.0, 1.0);
    fill_rrect(surf, Rect::new(bbar.x, bbar.y, (bbar.w * bfrac).max(6.0), bbar.h), 3.0, pill_fg);
    fill_circle(surf, bbar.x + bbar.w * bfrac, bbar.y + 3.0, if b_hov { 6.0 } else { 4.8 }, pill_fg);
    hits.actions.push((Rect::new(bbar.x - 4.0, bbar.y - 10.0, bbar.w + 8.0, 24.0), UiAction::DragBrightness(bbar)));

    // 8 Quick Toggle Tiles (2x4)
    let tiles: [(&str, Icon, bool, UiAction); 8] = [
        (if st.telemetry.muted { "Muted" } else { "Sound" }, if st.telemetry.muted { Icon::VolumeX } else { Icon::Volume2 }, !st.telemetry.muted, UiAction::ToggleMute),
        (if st.telemetry.mic_muted { "Mic Off" } else { "Mic On" }, if st.telemetry.mic_muted { Icon::MicOff } else { Icon::Mic }, !st.telemetry.mic_muted, UiAction::ToggleMicMute),
        (if st.settings.shape == IslandShape::Notch { "Notch" } else { "Island" }, Icon::Island, true, UiAction::ToggleShape),
        ("Game Strip", Icon::Gamepad, st.settings.game_strip_everywhere, UiAction::ToggleGameStrip),
        ("Taskbar", Icon::Taskbar, st.settings.custom_taskbar, UiAction::ToggleTaskbar),
        ("3D Alt+Tab", Icon::Panels, st.settings.alt_tab_animation, UiAction::ToggleAltTab),
        ("Day Clock", Icon::Clock, !st.settings.desktop_widgets.is_empty(), UiAction::SpawnDesktopWidget(WidgetKind::DayClock)),
        ("Settings", Icon::Settings, false, UiAction::OpenSettings),
    ];
    let tw = (b.w - 24.0) / 4.0;
    let th = (b.h - 66.0) * 0.5;
    for (idx, (lbl, ic, active, action)) in tiles.into_iter().enumerate() {
        let col = idx % 4;
        let row = idx / 4;
        let tr = Rect::new(b.x + col as f32 * (tw + 8.0), b.y + 58.0 + row as f32 * (th + 8.0), tw, th);
        let hov = is_hovered(hover_pt, tr);
        let tile_bg = if active {
            if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) }
        } else if hov {
            pal.chip_bg
        } else {
            pal.card_bg
        };
        let tile_fg = if active {
            if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) }
        } else if hov {
            pal.text_primary
        } else {
            pal.text_secondary
        };
        fill_rrect(surf, tr, 12.0, tile_bg);
        if !active {
            stroke_rrect(surf, tr, 12.0, if hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, 1.0);
        }
        draw_icon(gpu, surf, ic, Rect::new(tr.x + 11.0, tr.y + (tr.h - 15.0) * 0.5, 15.0, 15.0), tile_fg, 1.65);
        draw_text_left(surf, gpu, lbl, Rect::new(tr.x + 31.0, tr.y, tr.w - 36.0, tr.h), font, 11.0, if active { 650 } else { 550 }, tile_fg);
        hits.actions.push((tr, action));
    }
}

/* ==================== 6. LAUNCHER PANEL ==================== */
fn draw_tab_launcher(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let chips: [(&str, Icon, UiAction); 4] = [
        ("Screenshot", Icon::Camera, UiAction::TakeScreenshot),
        ("Snip", Icon::Scissors, UiAction::SnipArea),
        ("Colour", Icon::Pipette, UiAction::PickColor),
        ("Settings", Icon::Settings, UiAction::OpenSettings),
    ];
    let cw = (b.w - 24.0) / 4.0;
    for (i, (lbl, ic, act)) in chips.into_iter().enumerate() {
        let cr = Rect::new(b.x + i as f32 * (cw + 8.0), b.y, cw, 34.0);
        let hov = is_hovered(hover_pt, cr);
        fill_rrect(surf, cr, 11.0, if hov { pal.chip_bg } else { pal.card_bg });
        stroke_rrect(surf, cr, 11.0, if hov { pal.accent.with_alpha(0.6) } else { pal.rim_stroke }, 1.0);
        draw_icon(gpu, surf, ic, Rect::new(cr.x + 11.0, cr.y + 9.5, 15.0, 15.0), if hov { pal.accent_text } else { pal.text_primary }, 1.6);
        draw_text_left(surf, gpu, lbl, Rect::new(cr.x + 31.0, cr.y, cr.w - 36.0, cr.h), font, 11.0, 600, pal.text_primary);
        hits.actions.push((cr, act));
    }

    let sw = (b.w - 16.0) / 3.0;
    let sh = (b.h - 50.0) * 0.5;
    for i in 0..6 {
        let col = i % 3;
        let row = i / 3;
        let sr = Rect::new(b.x + col as f32 * (sw + 8.0), b.y + 42.0 + row as f32 * (sh + 8.0), sw, sh);
        let hov = is_hovered(hover_pt, sr);
        fill_rrect(surf, sr, 12.0, if hov { pal.chip_bg } else { pal.card_bg });
        stroke_rrect(surf, sr, 12.0, if hov { pal.accent.with_alpha(0.65) } else { pal.rim_stroke }, 1.0);
        let target = &st.settings.launch_apps[i];
        let name = if target.is_empty() { format!("Slot {}", i + 1) } else { friendly_slot_name(target) };

        let badge = Rect::new(sr.x + 10.0, sr.y + (sr.h - 32.0) * 0.5, 32.0, 32.0);
        let mut drew_ic = false;
        if !target.is_empty() {
            if let Some(ic_data) = crate::integrations::app_icons::get_cached_app_icon(target, None) {
                if let Some(bmp) = surf.get_or_upload_arc_icon(&ic_data) {
                    draw_rounded_bitmap(gpu, surf, &bmp, badge, 8.0);
                    drew_ic = true;
                }
            }
        }
        if !drew_ic {
            let hint_ic = match target.to_ascii_lowercase().as_str() {
                s if s == "wt" || s.contains("terminal") => Icon::Terminal,
                s if s.starts_with("ms-settings") => Icon::Settings,
                s if s.contains("explorer") => Icon::Folder,
                s if s.contains("taskmgr") => Icon::Sliders,
                s if s.contains("calc") => Icon::Gauge,
                s if s.contains("notepad") => Icon::Clipboard,
                _ => Icon::ExternalLink,
            };
            fill_rrect(surf, badge, 8.0, pal.chip_bg);
            draw_icon(gpu, surf, hint_ic, Rect::new(badge.x + 8.0, badge.y + 8.0, 16.0, 16.0), pal.accent_text, 1.5);
        }

        draw_text_left(surf, gpu, &name, Rect::new(badge.x + 40.0, sr.y + 11.0, sr.w - 58.0, 18.0), font, 12.0, 600, pal.text_primary);
        draw_text_left(surf, gpu, &format!("Slot {}", i + 1), Rect::new(badge.x + 40.0, sr.y + 30.0, sr.w - 58.0, 14.0), "GeistMono", 9.5, 450, pal.text_muted);
        hits.actions.push((sr, UiAction::LaunchSlot(i)));
    }
}

/* ==================== 7. AUDIO STUDIO, VISUALIZER & PER-APP MIXER PANEL ==================== */
fn draw_tab_call(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    springs: &IslandSprings,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let pill_fg = if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) };
    let on_fg = if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) };

    // 1. Top Row: Output Device Switcher + Mute | Input Device Switcher + Mic Mute
    let row1_h = 30.0;
    let half_w = (b.w - 8.0) * 0.5;
    let mute_sz = 30.0;

    let out_open = st.audio_dropdown == AudioDropdown::Output;
    let in_open = st.audio_dropdown == AudioDropdown::Input;
    let dd_open = st.audio_dropdown != AudioDropdown::None;

    let cur_out = st
        .telemetry
        .audio_outputs
        .iter()
        .find(|(_, _, def)| *def)
        .map(|(_, n, _)| n.as_str())
        .unwrap_or("Default Speakers");
    let out_btn = Rect::new(b.x, b.y, (half_w - mute_sz - 5.0).max(90.0), row1_h);
    let out_hov = is_hovered(hover_pt, out_btn);
    fill_rrect(surf, out_btn, 10.0, if out_open || out_hov { pal.chip_bg } else { pal.card_bg });
    stroke_rrect(surf, out_btn, 10.0, if out_open { pal.accent } else if out_hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, if out_open { 1.3 } else { 1.0 });
    draw_icon(gpu, surf, Icon::Headphones, Rect::new(out_btn.x + 9.0, out_btn.y + 8.0, 14.0, 14.0), pal.accent_text, 1.6);
    draw_text_left(surf, gpu, cur_out, Rect::new(out_btn.x + 28.0, out_btn.y, (out_btn.w - 48.0).max(40.0), row1_h), font, 10.6, 550, pal.text_primary);
    draw_text_right(surf, gpu, if out_open { "▴" } else { "▾" }, Rect::new(out_btn.x + out_btn.w - 20.0, out_btn.y, 14.0, row1_h), "GeistMono", 10.0, 650, if out_open { pal.accent_text } else { pal.text_muted });
    hits.actions.push((out_btn, UiAction::ToggleAudioDropdown(AudioDropdown::Output)));

    let out_mute_r = Rect::new(out_btn.x + out_btn.w + 5.0, b.y, mute_sz, row1_h);
    let out_m_hov = is_hovered(hover_pt, out_mute_r);
    let out_m_bg = if st.telemetry.muted { COLOR_RED } else if out_m_hov { pal.chip_bg } else { pal.card_bg };
    fill_rrect(surf, out_mute_r, 10.0, out_m_bg);
    if !st.telemetry.muted {
        stroke_rrect(surf, out_mute_r, 10.0, if out_m_hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, 1.0);
    }
    draw_icon(
        gpu,
        surf,
        if st.telemetry.muted { Icon::VolumeX } else { Icon::Volume2 },
        Rect::new(out_mute_r.x + 8.0, out_mute_r.y + 8.0, 14.0, 14.0),
        if st.telemetry.muted { Rgba::rgb(255, 255, 255) } else { pal.text_primary },
        1.6,
    );
    if !dd_open {
        hits.actions.push((out_mute_r, UiAction::ToggleMute));
    }

    let rx = b.x + half_w + 8.0;
    let cur_in = st
        .telemetry
        .audio_inputs
        .iter()
        .find(|(_, _, def)| *def)
        .map(|(_, n, _)| n.as_str())
        .unwrap_or("Default Microphone");
    let in_btn = Rect::new(rx, b.y, (half_w - mute_sz - 5.0).max(90.0), row1_h);
    let in_hov = is_hovered(hover_pt, in_btn);
    fill_rrect(surf, in_btn, 10.0, if in_open || in_hov { pal.chip_bg } else { pal.card_bg });
    stroke_rrect(surf, in_btn, 10.0, if in_open { pal.accent } else if in_hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, if in_open { 1.3 } else { 1.0 });
    draw_icon(gpu, surf, Icon::Mic, Rect::new(in_btn.x + 9.0, in_btn.y + 8.0, 14.0, 14.0), if st.telemetry.mic_level > 0.04 { COLOR_GREEN } else { pal.text_secondary }, 1.6);
    draw_text_left(surf, gpu, cur_in, Rect::new(in_btn.x + 28.0, in_btn.y, (in_btn.w - 48.0).max(40.0), row1_h), font, 10.6, 550, pal.text_primary);
    draw_text_right(surf, gpu, if in_open { "▴" } else { "▾" }, Rect::new(in_btn.x + in_btn.w - 20.0, in_btn.y, 14.0, row1_h), "GeistMono", 10.0, 650, if in_open { pal.accent_text } else { pal.text_muted });
    hits.actions.push((in_btn, UiAction::ToggleAudioDropdown(AudioDropdown::Input)));

    let mic_mute_r = Rect::new(in_btn.x + in_btn.w + 5.0, b.y, mute_sz, row1_h);
    let mic_m_hov = is_hovered(hover_pt, mic_mute_r);
    let mic_m_bg = if st.telemetry.mic_muted { COLOR_RED } else if mic_m_hov { pal.chip_bg } else { pal.card_bg };
    fill_rrect(surf, mic_mute_r, 10.0, mic_m_bg);
    if !st.telemetry.mic_muted {
        stroke_rrect(surf, mic_mute_r, 10.0, if mic_m_hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, 1.0);
    }
    draw_icon(
        gpu,
        surf,
        if st.telemetry.mic_muted { Icon::MicOff } else { Icon::Mic },
        Rect::new(mic_mute_r.x + 8.0, mic_mute_r.y + 8.0, 14.0, 14.0),
        if st.telemetry.mic_muted { Rgba::rgb(255, 255, 255) } else { pal.text_primary },
        1.6,
    );
    if !dd_open {
        hits.actions.push((mic_mute_r, UiAction::ToggleMicMute));
    }

    // 2. Middle Row: Live 24-Bar Audio Spectrum Visualizer + Master Volume Slider Card
    let row2_y = b.y + row1_h + 7.0;
    let row2_h = 48.0;
    let viz_card = Rect::new(b.x, row2_y, half_w, row2_h);
    fill_rrect(surf, viz_card, 12.0, pal.card_bg);
    stroke_rrect(surf, viz_card, 12.0, pal.rim_stroke, 1.0);
    let viz_lbl = if st.media.is_playing || st.media.audio_peak > 0.02 {
        "Live Spectrum"
    } else if st.telemetry.mic_level > 0.04 {
        "Mic Active"
    } else {
        "Audio Idle"
    };
    draw_text_left(surf, gpu, viz_lbl, Rect::new(viz_card.x + 10.0, viz_card.y + 4.0, 110.0, 14.0), font, 9.6, 600, pal.text_secondary);
    let peak_pct = (st.media.audio_peak.max(st.telemetry.mic_level) * 100.0).round() as u32;
    draw_text_right(surf, gpu, &format!("{}%", peak_pct), Rect::new(viz_card.x + viz_card.w - 44.0, viz_card.y + 4.0, 34.0, 14.0), "GeistMono", 9.0, 600, pal.text_muted);

    let bars_r = Rect::new(viz_card.x + 10.0, viz_card.y + 19.0, viz_card.w - 20.0, 22.0);
    let bar_cnt = springs.audio_bars.len();
    let gap = 2.5;
    let bw = ((bars_r.w - gap * (bar_cnt as f32 - 1.0)) / bar_cnt as f32).max(2.0);
    let mid_y = bars_r.y + bars_r.h * 0.5;
    for (i, &val) in springs.audio_bars.iter().enumerate() {
        let bh = (val * bars_r.h).clamp(3.0, bars_r.h);
        let bx = bars_r.x + i as f32 * (bw + gap);
        let col = if val > 0.65 {
            pal.accent
        } else if i % 2 == 0 {
            pal.accent.with_alpha(0.75)
        } else {
            pal.text_primary.with_alpha(0.55)
        };
        fill_rrect(surf, Rect::new(bx, mid_y - bh * 0.5, bw, bh), bw * 0.5, col);
        let pk = springs.audio_peaks[i];
        if pk > val + 0.06 {
            let ph = (pk * bars_r.h).clamp(3.0, bars_r.h);
            fill_rrect(
                surf,
                Rect::new(bx, mid_y - ph * 0.5 - 1.5, bw, 1.8),
                0.9,
                pal.text_primary.with_alpha(0.65),
            );
        }
    }

    let mv_card = Rect::new(rx, row2_y, half_w, row2_h);
    let mv_hov = !dd_open && is_hovered(hover_pt, mv_card);
    fill_rrect(surf, mv_card, 12.0, pal.card_bg);
    stroke_rrect(surf, mv_card, 12.0, if mv_hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, 1.0);
    draw_icon(gpu, surf, if st.telemetry.muted { Icon::VolumeX } else { Icon::Volume2 }, Rect::new(mv_card.x + 10.0, mv_card.y + 8.0, 14.0, 14.0), pal.accent_text, 1.6);
    draw_text_left(surf, gpu, "Master Volume", Rect::new(mv_card.x + 28.0, mv_card.y + 7.0, 110.0, 15.0), font, 10.8, 600, pal.text_secondary);
    let mv_txt = if st.telemetry.muted { "Muted".into() } else { format!("{:.0}%", st.telemetry.volume) };
    draw_text_right(surf, gpu, &mv_txt, Rect::new(mv_card.x + mv_card.w - 56.0, mv_card.y + 7.0, 44.0, 15.0), "GeistMono", 10.6, 650, if st.telemetry.muted { COLOR_RED } else { pal.text_primary });
    let mbar = Rect::new(mv_card.x + 12.0, mv_card.y + 31.0, mv_card.w - 24.0, 6.0);
    fill_rrect(surf, mbar, 3.0, pal.chip_bg);
    let mfrac = if st.telemetry.muted { 0.0 } else { (st.telemetry.volume / 100.0).clamp(0.0, 1.0) };
    fill_rrect(surf, Rect::new(mbar.x, mbar.y, (mbar.w * mfrac).max(5.0), mbar.h), 3.0, pill_fg);
    fill_circle(surf, mbar.x + mbar.w * mfrac, mbar.y + 3.0, if mv_hov { 6.0 } else { 4.8 }, pill_fg);
    if !dd_open {
        hits.actions.push((Rect::new(mbar.x - 4.0, mbar.y - 10.0, mbar.w + 8.0, 24.0), UiAction::DragVolume(mbar)));
    }

    // 3. Bottom Section: Per-App Sound Sources Volume Mixer (scrollable 3 rows)
    let mix_hdr_y = row2_y + row2_h + 8.0;
    let sessions = &st.telemetry.audio_sessions;
    let total = sessions.len();
    let hdr_txt = if total == 0 {
        "Sound Sources".to_string()
    } else {
        format!("Sound Sources · {} app{}", total, if total == 1 { "" } else { "s" })
    };
    draw_text_left(surf, gpu, &hdr_txt, Rect::new(b.x + 2.0, mix_hdr_y, b.w - 110.0, 18.0), font, 10.8, 600, pal.text_secondary);

    let max_off = total.saturating_sub(3);
    let off = st.audio_sessions_scroll.min(max_off);
    if total > 3 {
        let nav_x = b.x + b.w - 96.0;
        let up_r = Rect::new(nav_x, mix_hdr_y, 20.0, 18.0);
        let dn_r = Rect::new(nav_x + 76.0, mix_hdr_y, 20.0, 18.0);
        fill_rrect(surf, up_r, 6.0, pal.chip_bg);
        fill_rrect(surf, dn_r, 6.0, pal.chip_bg);
        draw_text_center(surf, gpu, "▲", up_r, "GeistMono", 8.0, 700, if off > 0 { pal.text_primary } else { pal.text_muted });
        draw_text_center(surf, gpu, "▼", dn_r, "GeistMono", 8.0, 700, if off < max_off { pal.text_primary } else { pal.text_muted });
        let rng = format!("{}-{}/{}", off + 1, (off + 3).min(total), total);
        draw_text_center(surf, gpu, &rng, Rect::new(nav_x + 20.0, mix_hdr_y, 56.0, 18.0), "GeistMono", 9.0, 600, pal.text_secondary);
        if !dd_open {
            hits.actions.push((up_r, UiAction::ScrollAudioSessions(-1)));
            hits.actions.push((dn_r, UiAction::ScrollAudioSessions(1)));
        }
    }

    let list_y = mix_hdr_y + 22.0;
    if !sessions.is_empty() {
        let row_h = ((b.y + b.h - list_y - 8.0) / 3.0).clamp(28.0, 34.0);
        for (slot, s) in sessions.iter().skip(off).take(3).enumerate() {
            let rr = Rect::new(b.x, list_y + slot as f32 * (row_h + 4.0), b.w, row_h);
            let hov = !dd_open && is_hovered(hover_pt, rr);
            fill_rrect(surf, rr, 10.0, if hov { pal.chip_bg } else { pal.card_bg });
            stroke_rrect(surf, rr, 10.0, if hov { pal.accent.with_alpha(0.45) } else { pal.rim_stroke }, 1.0);

            let ic_r = Rect::new(rr.x + 8.0, rr.y + (rr.h - 20.0) * 0.5, 20.0, 20.0);
            let mut drew = false;
            if let Some(ref ic) = s.icon_rgba {
                if let Some(bmp) = surf.get_or_upload_arc_icon(ic) {
                    draw_rounded_bitmap(gpu, surf, &bmp, ic_r, 5.0);
                    drew = true;
                }
            }
            if !drew {
                fill_rrect(surf, ic_r, 5.0, pal.chip_bg);
                draw_icon(gpu, surf, if s.is_system { Icon::Bell } else { Icon::Music }, Rect::new(ic_r.x + 4.0, ic_r.y + 4.0, 12.0, 12.0), pal.accent_text, 1.5);
            }

            let name_x = ic_r.x + 27.0;
            let name_w = 132.0;
            if s.peak > 0.01 && !s.muted {
                fill_circle(surf, name_x + 2.5, rr.y + rr.h * 0.5, 2.5, COLOR_GREEN);
                draw_text_left(surf, gpu, &s.display_name, Rect::new(name_x + 9.0, rr.y, name_w - 9.0, rr.h), font, 10.6, 600, pal.text_primary);
            } else {
                draw_text_left(surf, gpu, &s.display_name, Rect::new(name_x, rr.y, name_w, rr.h), font, 10.6, 550, pal.text_primary);
            }

            let app_m_r = Rect::new(rr.x + rr.w - 30.0, rr.y + (rr.h - 22.0) * 0.5, 22.0, 22.0);
            let app_m_hov = !dd_open && is_hovered(hover_pt, app_m_r);
            if s.muted {
                fill_rrect(surf, app_m_r, 6.0, COLOR_RED);
            } else if app_m_hov {
                fill_rrect(surf, app_m_r, 6.0, pal.text_primary.with_alpha(0.14));
            }
            draw_icon(
                gpu,
                surf,
                if s.muted { Icon::VolumeX } else { Icon::Volume2 },
                Rect::new(app_m_r.x + 4.5, app_m_r.y + 4.5, 13.0, 13.0),
                if s.muted { on_fg } else if app_m_hov { pal.text_primary } else { pal.text_muted },
                1.5,
            );

            let pct_r = Rect::new(app_m_r.x - 40.0, rr.y, 36.0, rr.h);
            let pct_txt = if s.muted { "Mute".into() } else { format!("{:.0}%", s.volume) };
            draw_text_right(surf, gpu, &pct_txt, pct_r, "GeistMono", 9.8, 600, if s.muted { COLOR_RED } else { pal.text_secondary });

            let sx = name_x + name_w + 10.0;
            let sw = (pct_r.x - sx - 10.0).max(70.0);
            let sbar = Rect::new(sx, rr.y + (rr.h - 5.0) * 0.5, sw, 5.0);
            fill_rrect(surf, sbar, 2.5, pal.chip_bg);
            let sfrac = if s.muted { 0.0 } else { (s.volume / 100.0).clamp(0.0, 1.0) };
            let bar_col = if s.muted { COLOR_RED.with_alpha(0.45) } else { pal.accent };
            if sfrac > 0.01 {
                fill_rrect(surf, Rect::new(sbar.x, sbar.y, (sbar.w * sfrac).max(4.0), sbar.h), 2.5, bar_col);
            }
            fill_circle(surf, sbar.x + sbar.w * sfrac, sbar.y + 2.5, if hov { 5.2 } else { 4.2 }, pill_fg);

            if !dd_open {
                hits.actions.push((app_m_r, UiAction::ToggleAppMute(s.key.clone())));
                hits.actions.push((Rect::new(sbar.x - 4.0, rr.y + 1.0, sbar.w + 8.0, rr.h - 2.0), UiAction::DragAppVolume(s.key.clone(), sbar)));
            }
        }
    } else {
        let emp = Rect::new(b.x, list_y, b.w, (b.y + b.h - list_y).max(46.0));
        fill_rrect(surf, emp, 12.0, pal.card_bg);
        stroke_rrect(surf, emp, 12.0, pal.rim_stroke, 1.0);
        draw_text_center(surf, gpu, "Play audio in any app to control its volume here", emp, font, 10.6, 500, pal.text_muted);
    }

    // Floating Liquid Glass Output / Microphone Selector Dropdown Overlay
    if dd_open {
        let (list, is_in, anchor_x) = match st.audio_dropdown {
            AudioDropdown::Output => (&st.telemetry.audio_outputs, false, b.x),
            AudioDropdown::Input => (&st.telemetry.audio_inputs, true, (b.x + b.w - (half_w + 36.0)).max(b.x)),
            AudioDropdown::None => return,
        };
        let dd_w = (half_w + 36.0).min(b.w);
        let shown_cnt = list.len().min(5).max(1);
        let row_dd_h = 28.0;
        let dd_h = shown_cnt as f32 * row_dd_h + 10.0;
        let dd_r = Rect::new(anchor_x, b.y + row1_h + 5.0, dd_w, dd_h);

        let panel_bg = if pal.is_light {
            Rgba::from_u8(248, 248, 252, 246)
        } else {
            Rgba::from_u8(18, 18, 24, 246)
        };
        fill_rrect(surf, Rect::new(dd_r.x + 2.0, dd_r.y + 4.0, dd_r.w, dd_r.h), 13.0, Rgba::from_u8(0, 0, 0, 110));
        fill_rrect(surf, dd_r, 12.0, panel_bg);
        stroke_rrect(surf, dd_r, 12.0, pal.accent.with_alpha(0.55), 1.1);

        if list.is_empty() {
            draw_text_center(surf, gpu, "No active audio devices", dd_r, font, 10.4, 500, pal.text_muted);
        } else {
            for (idx, (id, name, is_def)) in list.iter().take(5).enumerate() {
                let ir = Rect::new(dd_r.x + 5.0, dd_r.y + 5.0 + idx as f32 * row_dd_h, dd_r.w - 10.0, row_dd_h - 2.0);
                let hov = is_hovered(hover_pt, ir);
                if *is_def {
                    fill_rrect(surf, ir, 8.0, pal.accent.with_alpha(0.18));
                } else if hov {
                    fill_rrect(surf, ir, 8.0, pal.chip_bg);
                }
                if *is_def {
                    draw_icon(gpu, surf, Icon::Check, Rect::new(ir.x + 8.0, ir.y + (ir.h - 12.0) * 0.5, 12.0, 12.0), pal.accent_text, 1.8);
                } else {
                    fill_circle(surf, ir.x + 14.0, ir.y + ir.h * 0.5, 2.5, pal.text_muted);
                }
                draw_text_left(
                    surf,
                    gpu,
                    name,
                    Rect::new(ir.x + 26.0, ir.y, ir.w - 32.0, ir.h),
                    font,
                    10.6,
                    if *is_def { 650 } else { 500 },
                    if *is_def { pal.text_primary } else { pal.text_secondary },
                );
                let act = if is_in {
                    UiAction::SelectAudioInput(id.clone())
                } else {
                    UiAction::SelectAudioOutput(id.clone())
                };
                hits.actions.push((ir, act));
            }
        }
        hits.actions.push((b, UiAction::CloseAudioDropdown));
    }
}

/* ==================== 8. NOTIFICATIONS PANEL (REAL ORIGIN ICONS, CLEAN TITLE STYLE, 60-ITEM SCROLL + DELETE) ==================== */
fn draw_tab_notices(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let total = st.notices.len();
    let unread = st.notices.iter().filter(|n| n.unread).count();
    let hdr = if total == 0 {
        "Notices".to_string()
    } else if unread > 0 {
        format!("{} notice{} · {} new", total, if total == 1 { "" } else { "s" }, unread)
    } else {
        format!("{} notice{}", total, if total == 1 { "" } else { "s" })
    };
    draw_text_left(surf, gpu, &hdr, Rect::new(b.x + 2.0, b.y, b.w - 232.0, 20.0), font, 11.2, 550, pal.text_secondary);

    let max_off = total.saturating_sub(3);
    let off = st.notices_scroll.min(max_off);
    if total > 3 {
        let nav_x = b.x + b.w - 154.0;
        let up_r = Rect::new(nav_x, b.y, 20.0, 20.0);
        let dn_r = Rect::new(nav_x + 76.0, b.y, 20.0, 20.0);
        fill_rrect(surf, up_r, 6.0, pal.chip_bg);
        fill_rrect(surf, dn_r, 6.0, pal.chip_bg);
        draw_text_center(surf, gpu, "▲", up_r, "GeistMono", 8.0, 700, if off > 0 { pal.text_primary } else { pal.text_muted });
        draw_text_center(surf, gpu, "▼", dn_r, "GeistMono", 8.0, 700, if off < max_off { pal.text_primary } else { pal.text_muted });
        let rng = format!("{}-{}/{}", off + 1, (off + 3).min(total), total);
        draw_text_center(surf, gpu, &rng, Rect::new(nav_x + 20.0, b.y, 56.0, 20.0), "GeistMono", 9.0, 600, pal.text_secondary);
        hits.actions.push((up_r, UiAction::ScrollNotices(-1)));
        hits.actions.push((dn_r, UiAction::ScrollNotices(1)));
    }
    if unread > 0 {
        let mark_right = if total > 3 { b.x + b.w - 162.0 } else { b.x + b.w - 54.0 };
        let mark_r = Rect::new(mark_right - 64.0, b.y, 64.0, 20.0);
        let mark_hov = is_hovered(hover_pt, mark_r);
        if mark_hov {
            fill_rrect(surf, mark_r, 6.0, pal.chip_bg);
        }
        draw_text_center(surf, gpu, "Mark read", mark_r, font, 10.2, 550, if mark_hov { pal.text_primary } else { pal.text_secondary });
        hits.actions.push((mark_r, UiAction::MarkAllNoticesRead));
    }
    if total > 0 {
        let clr = Rect::new(b.x + b.w - 48.0, b.y, 48.0, 20.0);
        let clr_hov = is_hovered(hover_pt, clr);
        draw_text_right(surf, gpu, "Clear", clr, font, 11.0, 550, if clr_hov { COLOR_RED } else { pal.text_muted });
        hits.actions.push((clr, UiAction::ClearNotices));
    }

    if st.notices.is_empty() {
        let box_r = Rect::new(b.x, b.y + 26.0, b.w, b.h - 28.0);
        fill_rrect(surf, box_r, 14.0, pal.card_bg);
        stroke_rrect(surf, box_r, 14.0, pal.rim_stroke, 1.0);
        draw_icon(gpu, surf, Icon::Bell, Rect::new(box_r.x + (box_r.w - 22.0) * 0.5, box_r.y + 34.0, 22.0, 22.0), pal.text_muted, 1.5);
        draw_text_center(surf, gpu, "All quiet", Rect::new(box_r.x, box_r.y + 62.0, box_r.w, 18.0), font, 12.5, 600, pal.text_primary);
        draw_text_center(surf, gpu, "App notifications and alerts land here", Rect::new(box_r.x, box_r.y + 82.0, box_r.w, 16.0), font, 10.5, 450, pal.text_muted);
        return;
    }

    let now_ep = now_epoch();
    let lt_now = LocalTime::now();
    let now_day_sec = lt_now.hour as i64 * 3600 + lt_now.minute as i64 * 60 + lt_now.second as i64;
    for (slot, n) in st.notices.iter().skip(off).take(3).enumerate() {
        let orig_i = off + slot;
        let nr = Rect::new(b.x, b.y + 26.0 + slot as f32 * 48.0, b.w, 43.0);
        let del_r = Rect::new(nr.x + nr.w - 26.0, nr.y + 4.0, 22.0, 22.0);
        let del_hov = is_hovered(hover_pt, del_r);
        let hov = is_hovered(hover_pt, nr) && !del_hov;
        fill_rrect(surf, nr, 12.0, if hov { pal.chip_bg } else { pal.card_bg });
        stroke_rrect(
            surf,
            nr,
            12.0,
            if hov { pal.accent.with_alpha(0.55) } else if n.unread { pal.accent.with_alpha(0.32) } else { pal.rim_stroke },
            1.0,
        );

        // 1. Authentic origin app logo (stored Arc icon -> live non-blocking cache lookup -> WinDock emblem -> clean app initial!)
        let badge = Rect::new(nr.x + 8.0, nr.y + 6.5, 30.0, 30.0);
        let mut drew_logo = false;
        if let Some(ref ic_data) = n.icon_rgba {
            if let Some(bmp) = surf.get_or_upload_arc_icon(ic_data) {
                draw_rounded_bitmap(gpu, surf, &bmp, badge, 8.0);
                drew_logo = true;
            }
        }
        if !drew_logo && !n.app.eq_ignore_ascii_case("WinDock") {
            if let Some(ic_data) = crate::integrations::app_icons::get_cached_app_icon(&n.app, None) {
                if let Some(bmp) = surf.get_or_upload_arc_icon(&ic_data) {
                    draw_rounded_bitmap(gpu, surf, &bmp, badge, 8.0);
                    drew_logo = true;
                }
            }
        }
        if !drew_logo {
            if n.app.eq_ignore_ascii_case("WinDock") {
                crate::render::icons::draw_windock_logo_badge(gpu, surf, badge, pal.accent, false);
            } else {
                fill_rrect(surf, badge, 8.0, n.accent.with_alpha(0.22));
                stroke_rrect(surf, badge, 8.0, n.accent.with_alpha(0.55), 0.9);
                let init = n.app.trim().chars().next().unwrap_or('N').to_ascii_uppercase().to_string();
                draw_text_center(surf, gpu, &init, badge, font, 13.0, 700, n.accent);
            }
        }

        // 2. Right-side compact controls: [Origin App Pill] [Timestamp] [× Delete]
        if del_hov {
            fill_rrect(surf, del_r, 6.0, COLOR_RED.with_alpha(0.18));
        }
        draw_icon(gpu, surf, Icon::Close, Rect::new(del_r.x + 6.0, del_r.y + 6.0, 10.0, 10.0), if del_hov { COLOR_RED } else { pal.text_muted }, 1.5);

        let ts = if st.settings.notice_clock_time {
            let age = now_ep.saturating_sub(n.timestamp_secs) as i64;
            let notice_sec = (now_day_sec - age).rem_euclid(86400);
            let h24 = (notice_sec / 3600) as u16;
            let m = ((notice_sec % 3600) / 60) as u16;
            if st.settings.time_format_24h {
                format!("{:02}:{:02}", h24, m)
            } else {
                let h12 = match h24 % 12 { 0 => 12, x => x };
                format!("{}:{:02}", h12, m)
            }
        } else {
            let ago = now_ep.saturating_sub(n.timestamp_secs);
            if ago < 60 { "now".into() } else if ago < 3600 { format!("{}m", ago / 60) } else if ago < 86400 { format!("{}h", ago / 3600) } else { format!("{}d", ago / 86400) }
        };
        let ts_r = Rect::new(del_r.x - 36.0, nr.y + 6.0, 32.0, 16.0);
        draw_text_right(surf, gpu, &ts, ts_r, "GeistMono", 9.4, 500, pal.text_muted);

        let app_short: String = n.app.chars().take(16).collect();
        let pill_w = (app_short.chars().count() as f32 * 5.6 + 14.0).clamp(44.0, 104.0);
        let pill_r = Rect::new(ts_r.x - pill_w - 6.0, nr.y + 6.0, pill_w, 16.0);
        fill_rrect(surf, pill_r, 8.0, pal.chip_bg);
        draw_text_center(surf, gpu, &app_short, pill_r, font, 9.0, 600, pal.text_secondary);

        // 3. Clean standalone Title (NO em dash!) + subtle unread dot + Body below
        let mut title_x = nr.x + 46.0;
        if n.unread {
            fill_circle(surf, title_x + 3.0, nr.y + 13.5, 3.0, pal.accent);
            title_x += 10.0;
        }
        let title_w = (pill_r.x - title_x - 8.0).max(80.0);
        let clean_title = if n.title.trim().is_empty() { n.app.as_str() } else { n.title.as_str() };
        draw_text_left(surf, gpu, clean_title, Rect::new(title_x, nr.y + 5.0, title_w, 17.0), font, 11.6, 650, pal.text_primary);
        draw_text_left(surf, gpu, &n.body, Rect::new(nr.x + 46.0, nr.y + 23.0, nr.w - 74.0, 15.0), font, 10.2, 450, pal.text_secondary);

        hits.actions.push((del_r, UiAction::DeleteNotice(orig_i)));
        hits.actions.push((nr, UiAction::OpenNotice(orig_i)));
    }
}

/* ==================== 9. AI AGENTS & VISION/CONTROL ASSISTANT PANEL ==================== */
fn draw_tab_agents(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    time_sec: f32,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let pill_bg = if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) };
    let pill_fg = if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) };

    // Top sub-tab switcher: [AI Agent] [CLI Sessions (N)]  |  Mode / Settings right
    let sub = st.ai_assistant.sub_tab;
    let tab0 = Rect::new(b.x, b.y, 82.0, 24.0);
    let tab1 = Rect::new(b.x + 88.0, b.y, 104.0, 24.0);
    fill_rrect(surf, tab0, 12.0, if sub == 0 { pill_bg } else if is_hovered(hover_pt, tab0) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
    draw_text_center(surf, gpu, "AI Agent", tab0, font, 10.8, 650, if sub == 0 { pill_fg } else { pal.text_secondary });
    hits.actions.push((tab0, UiAction::SetAgentsSubTab(0)));

    let sess_lbl = if st.agents.is_empty() { "CLI Sessions".into() } else { format!("Sessions ({})", st.agents.len()) };
    fill_rrect(surf, tab1, 12.0, if sub == 1 { pill_bg } else if is_hovered(hover_pt, tab1) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
    draw_text_center(surf, gpu, &sess_lbl, tab1, font, 10.8, 600, if sub == 1 { pill_fg } else { pal.text_secondary });
    hits.actions.push((tab1, UiAction::SetAgentsSubTab(1)));

    if sub == 0 {
        // Right side: Ask Screen vs Control PC mode toggle + API Key / Model button
        let ctrl = st.settings.ai_control_mode;
        let ask_r = Rect::new(b.x + 206.0, b.y, 84.0, 24.0);
        let ctl_r = Rect::new(b.x + 294.0, b.y, 86.0, 24.0);
        fill_rrect(surf, ask_r, 12.0, if !ctrl { pal.accent.with_alpha(0.24) } else if is_hovered(hover_pt, ask_r) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
        if !ctrl { stroke_rrect(surf, ask_r, 12.0, pal.accent, 1.0); }
        draw_text_center(surf, gpu, "Ask Screen", ask_r, font, 10.2, 600, if !ctrl { pal.accent_text } else { pal.text_secondary });
        hits.actions.push((ask_r, UiAction::SetAiControlMode(false)));

        fill_rrect(surf, ctl_r, 12.0, if ctrl { COLOR_AMBER.with_alpha(0.22) } else if is_hovered(hover_pt, ctl_r) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
        if ctrl { stroke_rrect(surf, ctl_r, 12.0, COLOR_AMBER, 1.0); }
        draw_text_center(surf, gpu, "Control PC", ctl_r, font, 10.2, 600, if ctrl { COLOR_AMBER } else { pal.text_secondary });
        hits.actions.push((ctl_r, UiAction::SetAiControlMode(true)));

        let prov_l = st.settings.ai_provider.trim().to_ascii_lowercase();
        let has_key = !st.settings.ai_api_key.trim().is_empty()
            || matches!(prov_l.as_str(), "custom" | "9router" | "ollama");
        let cfg_r = Rect::new(b.x + b.w - 112.0, b.y, 112.0, 24.0);
        fill_rrect(surf, cfg_r, 12.0, if !has_key { COLOR_RED.with_alpha(0.20) } else if is_hovered(hover_pt, cfg_r) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
        let cfg_lbl = if has_key {
            let mdl = if st.settings.ai_model.is_empty() { "gpt-4o" } else { st.settings.ai_model.as_str() };
            let short = mdl.rsplit('/').next().unwrap_or(mdl);
            short.chars().take(15).collect::<String>()
        } else {
            "Set API Key".into()
        };
        draw_text_center(surf, gpu, &cfg_lbl, cfg_r, "GeistMono", 9.4, 600, if has_key { pal.text_secondary } else { COLOR_RED });
        hits.actions.push((cfg_r, UiAction::OpenAiSettings));

        // Inline Prompt Input Box + Direct Voice Dictation Mic Button + Run / Stop Button
        let ai_dict_rec = st.dictation.recording && st.dictation.target == crate::core::state::DictationTarget::AiAgent;
        let ai_dict_tx = st.dictation.transcribing && st.dictation.target == crate::core::state::DictationTarget::AiAgent;

        let in_r = Rect::new(b.x, b.y + 32.0, b.w - 118.0, 34.0);
        fill_rrect(surf, in_r, 11.0, pal.card_bg);
        stroke_rrect(
            surf,
            in_r,
            11.0,
            if ai_dict_rec { COLOR_RED } else if st.ai_assistant.prompt_focused { pal.accent } else { pal.rim_stroke },
            if ai_dict_rec || st.ai_assistant.prompt_focused { 1.4 } else { 1.0 },
        );

        if ai_dict_rec {
            // Live animated voice dictation waveform inside the AI prompt box!
            let pulse = 0.65 + 0.35 * (time_sec * 6.0).sin().abs();
            fill_circle(surf, in_r.x + 15.0, in_r.y + 17.0, 4.5, COLOR_RED.with_alpha(pulse));
            let mut bx = in_r.x + 28.0;
            for &bar in &st.dictation.bars {
                let bh = (bar * 18.0).clamp(4.0, 18.0);
                fill_rrect(surf, Rect::new(bx, in_r.y + (in_r.h - bh) * 0.5, 3.0, bh), 1.5, pal.accent);
                bx += 5.5;
            }
            draw_text_left(
                surf,
                gpu,
                "Listening… speak now (click mic to send)",
                Rect::new(bx + 6.0, in_r.y, (in_r.x + in_r.w - bx - 12.0).max(80.0), in_r.h),
                font,
                10.8,
                550,
                pal.text_primary,
            );
        } else if ai_dict_tx {
            draw_text_left(
                surf,
                gpu,
                "Transcribing voice to AI prompt…",
                Rect::new(in_r.x + 11.0, in_r.y, in_r.w - 18.0, in_r.h),
                font,
                11.0,
                550,
                pal.accent_text,
            );
        } else {
            let placeholder = if ctrl {
                "Type or dictate a desktop task (e.g. Open Chrome & search Rust)…"
            } else {
                "Type or click mic to ask anything about your screen…"
            };
            let caret = if st.ai_assistant.prompt_focused && ((time_sec * 2.0) as u32 % 2 == 0) { "|" } else { "" };
            let disp = if st.ai_assistant.prompt.is_empty() && !st.ai_assistant.prompt_focused {
                placeholder.to_string()
            } else {
                format!("{}{}", st.ai_assistant.prompt, caret)
            };
            draw_text_left(
                surf,
                gpu,
                &disp,
                Rect::new(in_r.x + 11.0, in_r.y, in_r.w - 18.0, in_r.h),
                font,
                11.2,
                500,
                if st.ai_assistant.prompt.is_empty() && !st.ai_assistant.prompt_focused { pal.text_muted } else { pal.text_primary },
            );
        }
        hits.actions.push((in_r, UiAction::FocusAiPrompt));

        // Direct Voice Dictation Mic Button right beside the prompt box!
        let mic_r = Rect::new(b.x + b.w - 110.0, b.y + 32.0, 34.0, 34.0);
        let mic_bg = if ai_dict_rec {
            COLOR_RED
        } else if ai_dict_tx {
            pal.accent.with_alpha(0.28)
        } else {
            pal.chip_bg
        };
        let mic_fg = if ai_dict_rec {
            Rgba::rgb(255, 255, 255)
        } else if ai_dict_tx {
            pal.accent_text
        } else {
            pal.text_primary
        };
        fill_rrect(surf, mic_r, 11.0, mic_bg);
        stroke_rrect(surf, mic_r, 11.0, if ai_dict_rec { COLOR_RED } else { pal.rim_stroke }, 1.0);
        draw_icon(gpu, surf, Icon::Mic, Rect::new(mic_r.x + 9.0, mic_r.y + 9.0, 16.0, 16.0), mic_fg, 1.75);
        hits.actions.push((mic_r, UiAction::DictateAiPrompt));

        let btn_r = Rect::new(b.x + b.w - 70.0, b.y + 32.0, 70.0, 34.0);
        if st.ai_assistant.running {
            fill_rrect(surf, btn_r, 11.0, COLOR_RED);
            draw_text_center(surf, gpu, "Stop", btn_r, font, 11.4, 700, Rgba::rgb(255, 255, 255));
            hits.actions.push((btn_r, UiAction::StopAiPrompt));
        } else {
            fill_rrect(surf, btn_r, 11.0, pill_bg);
            draw_text_center(surf, gpu, if ctrl { "Run" } else { "Ask" }, btn_r, font, 11.4, 700, pill_fg);
            hits.actions.push((btn_r, UiAction::RunAiPrompt));
        }

        // Answer & Action Log Card
        let out_r = Rect::new(b.x, b.y + 74.0, b.w, (b.h - 76.0).max(60.0));
        fill_rrect(surf, out_r, 13.0, pal.card_bg);
        stroke_rrect(surf, out_r, 13.0, if st.ai_assistant.running { pal.accent.with_alpha(0.65) } else { pal.rim_stroke }, 1.0);

        let st_col = if st.ai_assistant.running { pal.accent_text } else if st.ai_assistant.status_line == "Error" { COLOR_RED } else { pal.text_muted };
        draw_text_left(surf, gpu, &st.ai_assistant.status_line, Rect::new(out_r.x + 12.0, out_r.y + 7.0, out_r.w - 80.0, 16.0), "GeistMono", 9.6, 600, st_col);

        if !st.ai_assistant.answer.is_empty() {
            let cp_r = Rect::new(out_r.x + out_r.w - 58.0, out_r.y + 5.0, 48.0, 20.0);
            fill_rrect(surf, cp_r, 9.0, pal.chip_bg);
            draw_text_center(surf, gpu, "Copy", cp_r, font, 9.8, 600, pal.text_primary);
            hits.actions.push((cp_r, UiAction::CopyAiAnswer));
        }

        let content_r = Rect::new(out_r.x + 12.0, out_r.y + 26.0, out_r.w - 24.0, (out_r.h - 34.0).max(24.0));
        if !st.ai_assistant.answer.is_empty() {
            draw_text_wrap(surf, gpu, &st.ai_assistant.answer, content_r, font, 11.0, 480, pal.text_primary);
        } else if !st.ai_assistant.action_log.is_empty() {
            let log_txt = st.ai_assistant.action_log.join("\n");
            draw_text_wrap(surf, gpu, &log_txt, content_r, "GeistMono", 10.0, 500, pal.text_secondary);
        } else {
            let hint = if has_key {
                "Type a prompt above and press Enter. Ask Screen sees your desktop and answers instantly; Control PC uses mouse & keyboard autonomously (press Esc anytime to stop)."
            } else {
                "Hook up your own OpenAI, Anthropic Claude, Google Gemini, or local Ollama/OpenRouter API key in Settings -> AI agents to enable screen vision & full desktop control."
            };
            draw_text_wrap(surf, gpu, hint, content_r, font, 10.6, 450, pal.text_muted);
        }
        return;
    }

    // Sub-tab 1: External CLI Agent Sessions (Claude Code, Codex, Antigravity, Hermes)
    let needs = st.agents.iter().filter(|a| a.status == AgentStatus::Waiting).count();
    let working = st.agents.iter().filter(|a| a.status == AgentStatus::Working).count();
    let done = st.agents.iter().filter(|a| a.status == AgentStatus::Done).count();

    let mut sx = b.x + 204.0;
    let sy = b.y + 3.0;
    for (count, label, col) in [(needs, "needs", COLOR_AMBER), (working, "work", COLOR_BLUE), (done, "done", COLOR_GREEN)] {
        if count > 0 || st.agents.is_empty() {
            fill_circle(surf, sx + 4.0, sy + 9.0, 3.0, col);
            let txt = format!("{} {}", count, label);
            let tw = txt.len() as f32 * 6.0 + 10.0;
            draw_text_left(surf, gpu, &txt, Rect::new(sx + 10.0, sy, tw, 18.0), font, 10.4, 550, pal.text_primary);
            sx += tw + 10.0;
        }
    }

    let clear_or_test_r = Rect::new(b.x + b.w - 46.0, sy, 46.0, 18.0);
    if st.agents.is_empty() {
        draw_text_right(surf, gpu, "Test", clear_or_test_r, font, 11.0, 500, pal.text_muted);
        hits.actions.push((clear_or_test_r, UiAction::TestAgent));
    } else {
        draw_text_right(surf, gpu, "Clear", clear_or_test_r, font, 11.0, 500, pal.text_muted);
        hits.actions.push((clear_or_test_r, UiAction::ClearAgents));
    }

    if st.agents.is_empty() {
        let box_r = Rect::new(b.x, b.y + 32.0, b.w, b.h - 34.0);
        fill_rrect(surf, box_r, 14.0, pal.card_bg);
        stroke_rrect(surf, box_r, 14.0, pal.rim_stroke, 1.0);
        draw_icon(gpu, surf, Icon::Terminal, Rect::new(box_r.x + (box_r.w - 22.0) * 0.5, box_r.y + 34.0, 22.0, 22.0), pal.text_muted, 1.6);
        draw_text_center(surf, gpu, "No external CLI sessions running", Rect::new(box_r.x, box_r.y + 62.0, box_r.w, 18.0), font, 12.5, 600, pal.text_primary);
        draw_text_center(surf, gpu, "Connect Claude Code, Codex, Antigravity or Hermes in Settings > AI agents", Rect::new(box_r.x + 16.0, box_r.y + 84.0, box_r.w - 32.0, 18.0), font, 10.4, 450, pal.text_muted);
        return;
    }

    // Exact store_06 3 stacked sleek rows!
    let now_ep = now_epoch();
    for (i, ag) in st.agents.iter().take(3).enumerate() {
        let ar = Rect::new(b.x, b.y + 32.0 + i as f32 * 55.0, b.w, 49.0);
        let brand = agent_brand_color(&ag.name);
        let is_wait = ag.status == AgentStatus::Waiting;
        let is_done = ag.status == AgentStatus::Done;
        let status_col = if is_wait { COLOR_AMBER } else if is_done { COLOR_GREEN } else { brand };

        fill_rrect(surf, ar, 13.0, pal.card_bg);
        stroke_rrect(surf, ar, 13.0, if is_wait { COLOR_AMBER.with_alpha(0.75) } else { pal.rim_stroke }, 1.1);

        // Left: 34x34 outlined provider icon box + bottom-right status badge (exact store_06!)
        let box_r = Rect::new(ar.x + 8.0, ar.y + 7.5, 34.0, 34.0);
        fill_rrect(surf, box_r, 9.5, status_col.with_alpha(0.10));
        stroke_rrect(surf, box_r, 9.5, status_col.with_alpha(0.75), 1.35);
        let prov_ic = if ag.name.to_ascii_lowercase().contains("claude") {
            Icon::ClaudeStar
        } else {
            Icon::Terminal
        };
        draw_icon(
            gpu,
            surf,
            prov_ic,
            Rect::new(box_r.x + 8.0, box_r.y + 8.0, 18.0, 18.0),
            if ag.name.to_ascii_lowercase().contains("claude") { COLOR_CLAUDE } else { brand },
            1.8,
        );

        // Tiny status badge circle on bottom-right corner of icon box
        let bx = box_r.x + box_r.w - 2.0;
        let by = box_r.y + box_r.h - 2.0;
        fill_circle(surf, bx, by, 6.2, status_col);
        if is_done {
            draw_icon(gpu, surf, Icon::Check, Rect::new(bx - 4.0, by - 4.0, 8.0, 8.0), Rgba::hex(0x0c0c0e), 1.8);
        } else if is_wait {
            draw_text_center(surf, gpu, "!", Rect::new(bx - 5.0, by - 6.0, 10.0, 12.0), "GeistMono", 9.0, 800, Rgba::hex(0x0c0c0e));
        }

        // Middle: Task title + status-icon detail line
        let mx = ar.x + 52.0;
        let mw = ar.w - if is_wait { 218.0 } else { 150.0 };
        draw_text_left(surf, gpu, &ag.title, Rect::new(mx, ar.y + 6.0, mw, 18.0), font, 12.5, 600, pal.text_primary);
        let det_ic = if is_wait { Icon::Bell } else if is_done { Icon::Check } else { Icon::EditPen };
        draw_icon(gpu, surf, det_ic, Rect::new(mx, ar.y + 27.5, 11.5, 11.5), status_col, 1.55);
        draw_text_left(surf, gpu, &ag.detail, Rect::new(mx + 16.0, ar.y + 25.0, mw - 16.0, 16.0), font, 10.8, 500, if is_wait || is_done { status_col } else { pal.text_secondary });

        // Right: elapsed time + folder/repo name (or quick reply buttons when Waiting!)
        let ago = now_ep.saturating_sub(ag.updated_epoch).max(1);
        let age_s = if ago < 60 { format!("{}s", ago) } else if ago < 3600 { format!("{}m", ago / 60) } else { format!("{}h", ago / 3600) };
        let repo = std::path::Path::new(&ag.cwd)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| ag.name.clone());

        if is_wait {
            let r1 = Rect::new(ar.x + ar.w - 156.0, ar.y + 24.0, 62.0, 19.0);
            let r2 = Rect::new(ar.x + ar.w - 90.0, ar.y + 24.0, 38.0, 19.0);
            let r3 = Rect::new(ar.x + ar.w - 48.0, ar.y + 24.0, 40.0, 19.0);
            draw_text_right(surf, gpu, &age_s, Rect::new(ar.x + ar.w - 64.0, ar.y + 5.0, 54.0, 16.0), "GeistMono", 10.2, 500, pal.text_secondary);
            fill_rrect(surf, r1, 9.5, Rgba::rgb(255, 255, 255));
            draw_text_center(surf, gpu, "Continue", r1, font, 9.4, 650, Rgba::hex(0x0c0c0e));
            fill_rrect(surf, r2, 9.5, pal.chip_bg);
            draw_text_center(surf, gpu, "Yes", r2, font, 9.4, 550, pal.text_primary);
            fill_rrect(surf, r3, 9.5, pal.chip_bg);
            draw_text_center(surf, gpu, "Stop", r3, font, 9.4, 550, COLOR_RED);
            hits.actions.push((r1, UiAction::ReplyAgent(i, "Continue".into())));
            hits.actions.push((r2, UiAction::ReplyAgent(i, "Yes".into())));
            hits.actions.push((r3, UiAction::StopAgent(i)));
        } else {
            draw_text_right(surf, gpu, &age_s, Rect::new(ar.x + ar.w - 86.0, ar.y + 6.0, 76.0, 16.0), "GeistMono", 10.6, 550, pal.text_secondary);
            let rw = (repo.len() as f32 * 6.2).min(78.0);
            draw_icon(gpu, surf, Icon::Folder, Rect::new(ar.x + ar.w - rw - 26.0, ar.y + 27.0, 11.5, 11.5), pal.text_muted, 1.45);
            draw_text_right(surf, gpu, &repo, Rect::new(ar.x + ar.w - rw - 12.0, ar.y + 25.0, rw + 2.0, 16.0), "GeistMono", 10.0, 450, pal.text_muted);
            hits.actions.push((ar, UiAction::FocusAgent(i)));
        }
    }
}

/* ==================== 10. TILES PANEL ==================== */
fn draw_tab_tiles(gpu: &GpuCore, surf: &mut WindowSurface, st: &AppState, b: Rect, pal: &ThemePalette, font: &str, hover_pt: Option<(f32, f32)>, _hits: &mut FrameHits) {
    if st.tiles.is_empty() {
        fill_rrect(surf, b, 14.0, pal.card_bg);
        stroke_rrect(surf, b, 14.0, pal.rim_stroke, 1.0);
        draw_text_center(surf, gpu, "No script tiles yet · POST /tile on 127.0.0.1:47823", b, "GeistMono", 10.8, 500, pal.text_muted);
        return;
    }
    let cw = (b.w - 16.0) / 3.0;
    for (i, tile) in st.tiles.iter().take(6).enumerate() {
        let tr = Rect::new(b.x + (i % 3) as f32 * (cw + 8.0), b.y + (i / 3) as f32 * 76.0, cw, 68.0);
        let hov = is_hovered(hover_pt, tr);
        fill_rrect(surf, tr, 13.0, if hov { pal.chip_bg } else { pal.card_bg });
        stroke_rrect(surf, tr, 13.0, if hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, 1.0);
        draw_text_left(surf, gpu, &tile.title, Rect::new(tr.x + 12.0, tr.y + 9.0, tr.w - 24.0, 16.0), font, 10.8, 600, pal.text_secondary);
        draw_text_left(surf, gpu, &tile.value, Rect::new(tr.x + 12.0, tr.y + 29.0, tr.w - 24.0, 26.0), "GeistMono", 15.0, 700, COLOR_GREEN);
    }
}

/* ==================== 11. PHONE SHARE QR + PIN SECURITY PANEL ==================== */
fn draw_tab_phone(gpu: &GpuCore, surf: &mut WindowSurface, st: &AppState, b: Rect, pal: &ThemePalette, font: &str, hover_pt: Option<(f32, f32)>, hits: &mut FrameHits) {
    let url = st.phone_deck.phone_server_url.as_deref().unwrap_or("http://127.0.0.1/phone");
    let qr_r = Rect::new(b.x + 2.0, b.y + 4.0, 140.0, 140.0);
    draw_qr_code(surf, qr_r, url);

    let tx = b.x + 156.0;
    let tw = b.w - 156.0;
    let pending = st.phone_deck.pending_pairs.iter().find(|p| p.status == 0);

    if let Some(pend) = pending {
        let req_r = Rect::new(tx, b.y + 2.0, tw, 44.0);
        fill_rrect(surf, req_r, 11.0, COLOR_GREEN.with_alpha(0.14));
        stroke_rrect(surf, req_r, 11.0, COLOR_GREEN.with_alpha(0.55), 1.0);
        draw_text_left(surf, gpu, &format!("Allow {}?", pend.device_name), Rect::new(req_r.x + 10.0, req_r.y + 4.0, req_r.w - 134.0, 18.0), font, 12.0, 650, pal.text_primary);
        draw_text_left(surf, gpu, &format!("IP {}", pend.peer_ip), Rect::new(req_r.x + 10.0, req_r.y + 22.0, req_r.w - 134.0, 16.0), "GeistMono", 9.6, 500, pal.text_secondary);

        let deny_r = Rect::new(req_r.x + req_r.w - 118.0, req_r.y + 9.0, 52.0, 26.0);
        let allow_r = Rect::new(req_r.x + req_r.w - 60.0, req_r.y + 9.0, 52.0, 26.0);
        fill_rrect(surf, deny_r, 13.0, COLOR_RED.with_alpha(0.20));
        draw_text_center(surf, gpu, "Deny", deny_r, font, 10.2, 600, COLOR_RED);
        fill_rrect(surf, allow_r, 13.0, COLOR_GREEN);
        draw_text_center(surf, gpu, "Allow", allow_r, font, 10.4, 700, Rgba::hex(0x0c0c0e));
        hits.actions.push((deny_r, UiAction::DenyPhonePair(pend.id.clone())));
        hits.actions.push((allow_r, UiAction::ApprovePhonePair(pend.id.clone())));
    } else {
        draw_text_left(surf, gpu, crate::core::i18n::tr(&st.settings.language, "Send to phone"), Rect::new(tx, b.y + 4.0, tw, 22.0), font, 14.0, 650, pal.text_primary);
        draw_text_left(surf, gpu, "Scan QR on same Wi-Fi, then enter PIN to pair", Rect::new(tx, b.y + 26.0, tw, 16.0), font, 10.6, 450, pal.text_secondary);
    }

    // Prominent 6-digit Security PIN card with live expiry countdown + New PIN button
    let pin_rem = st.phone_deck.pin_remaining_secs();
    let pin_box = Rect::new(tx, b.y + 50.0, 198.0, 34.0);
    fill_rrect(surf, pin_box, 10.0, pal.card_bg);
    stroke_rrect(surf, pin_box, 10.0, pal.accent.with_alpha(0.65), 1.0);
    draw_icon(gpu, surf, Icon::Lock, Rect::new(pin_box.x + 10.0, pin_box.y + 10.0, 14.0, 14.0), pal.accent_text, 1.6);
    draw_text_left(surf, gpu, "PIN", Rect::new(pin_box.x + 28.0, pin_box.y, 26.0, pin_box.h), font, 10.0, 600, pal.text_muted);
    draw_text_left(surf, gpu, &st.phone_deck.formatted_pin(), Rect::new(pin_box.x + 56.0, pin_box.y, 92.0, pin_box.h), "GeistMono", 14.2, 700, pal.text_primary);
    draw_text_right(surf, gpu, &fmt_mmss(pin_rem), Rect::new(pin_box.x + pin_box.w - 46.0, pin_box.y, 38.0, pin_box.h), "GeistMono", 9.6, 550, pal.text_muted);

    let regen = Rect::new(tx + 206.0, b.y + 50.0, (tw - 206.0).max(74.0), 34.0);
    fill_rrect(surf, regen, 10.0, if is_hovered(hover_pt, regen) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
    draw_text_center(surf, gpu, "New PIN", regen, font, 10.6, 600, pal.text_primary);
    hits.actions.push((regen, UiAction::RegeneratePhonePin));

    let url_r = Rect::new(tx, b.y + 89.0, tw - 54.0, 16.0);
    draw_text_left(surf, gpu, url, url_r, "GeistMono", 9.8, 500, pal.accent_text);
    let cp_r = Rect::new(tx + tw - 50.0, b.y + 88.0, 50.0, 18.0);
    fill_rrect(surf, cp_r, 6.0, if is_hovered(hover_pt, cp_r) { pal.chip_bg } else { pal.card_bg });
    draw_text_center(surf, gpu, "Copy", cp_r, font, 9.4, 600, pal.text_secondary);
    hits.actions.push((cp_r, UiAction::CopyPhoneUrl));

    draw_text_left(
        surf,
        gpu,
        &format!("{} paired · {} sent · {} received", st.phone_deck.paired_devices.len(), st.phone_deck.sent_count, st.phone_deck.received_count),
        Rect::new(tx, b.y + 108.0, tw, 16.0),
        "GeistMono",
        9.6,
        500,
        pal.text_muted,
    );

    let clip_btn = Rect::new(tx, b.y + b.h - 30.0, 198.0, 28.0);
    fill_rrect(surf, clip_btn, 14.0, if is_hovered(hover_pt, clip_btn) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
    draw_icon(gpu, surf, if st.settings.phone_share_copied_text { Icon::Check } else { Icon::Clipboard }, Rect::new(clip_btn.x + 11.0, clip_btn.y + 7.0, 14.0, 14.0), if st.settings.phone_share_copied_text { COLOR_GREEN } else { pal.text_muted }, 1.6);
    draw_text_left(surf, gpu, if st.settings.phone_share_copied_text { "Share copied text: On" } else { "Share copied text: Off" }, Rect::new(clip_btn.x + 30.0, clip_btn.y, clip_btn.w - 36.0, clip_btn.h), font, 10.6, 550, pal.text_primary);
    hits.actions.push((clip_btn, UiAction::TogglePhoneClipShare));
}

/* ==================== 12. CUSTOMIZABLE WEB PANEL ==================== */
fn parse_hex_color(hex: &str, fallback_seed: &str) -> Rgba {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let Ok(v) = u32::from_str_radix(clean, 16) {
            return Rgba::hex(v);
        }
    }
    let mut h = 0usize;
    for b in fallback_seed.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as usize);
    }
    const SWATCHES: [u32; 7] = [0x0a84ff, 0xff375f, 0x30d158, 0xbf5af2, 0xff9f0a, 0x64d2ff, 0xff6b81];
    Rgba::hex(SWATCHES[h % SWATCHES.len()])
}

fn draw_tab_web(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    st: &AppState,
    b: Rect,
    pal: &ThemePalette,
    font: &str,
    time_sec: f32,
    hover_pt: Option<(f32, f32)>,
    hits: &mut FrameHits,
) {
    let pill_bg = if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) };
    let pill_fg = if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) };

    draw_text_left(surf, gpu, "Web", Rect::new(b.x + 2.0, b.y + 2.0, 56.0, 22.0), font, 13.0, 650, pal.text_primary);
    draw_text_left(
        surf,
        gpu,
        &format!("· {} shortcut{}", st.settings.web_pins.len(), if st.settings.web_pins.len() == 1 { "" } else { "s" }),
        Rect::new(b.x + 38.0, b.y + 2.0, 140.0, 22.0),
        font,
        11.2,
        450,
        pal.text_muted,
    );

    let edit_r = Rect::new(b.x + b.w - 154.0, b.y, 58.0, 24.0);
    fill_rrect(surf, edit_r, 12.0, if st.web_edit_mode { pal.accent } else { pal.chip_bg });
    draw_text_center(surf, gpu, if st.web_edit_mode { "Done" } else { "Edit" }, edit_r, font, 10.6, 600, if st.web_edit_mode { pal.on_accent } else { pal.text_secondary });
    hits.actions.push((edit_r, UiAction::ToggleWebEdit));

    let add_r = Rect::new(b.x + b.w - 90.0, b.y, 90.0, 24.0);
    fill_rrect(surf, add_r, 12.0, pill_bg);
    draw_text_center(surf, gpu, "+ Add site", add_r, font, 10.6, 650, pill_fg);
    hits.actions.push((add_r, UiAction::StartAddWebPin));

    let mut grid_y = b.y + 30.0;
    if st.web_adding {
        // Inline Quick-Add Site bar: type URL or "Title | https://..." OR click Paste!
        let in_r = Rect::new(b.x, grid_y, b.w - 166.0, 28.0);
        fill_rrect(surf, in_r, 9.0, pal.card_bg);
        stroke_rrect(surf, in_r, 9.0, pal.accent, 1.3);
        let caret = if (time_sec * 2.0) as u32 % 2 == 0 { "|" } else { "" };
        let disp = if st.web_input_buf.is_empty() {
            format!("Type \"Name | https://...\" or URL{}", caret)
        } else {
            format!("{}{}", st.web_input_buf, caret)
        };
        draw_text_left(surf, gpu, &disp, Rect::new(in_r.x + 9.0, in_r.y, in_r.w - 14.0, in_r.h), "GeistMono", 10.2, 500, if st.web_input_buf.is_empty() { pal.text_muted } else { pal.text_primary });

        let paste_r = Rect::new(b.x + b.w - 160.0, grid_y, 52.0, 28.0);
        let save_r = Rect::new(b.x + b.w - 104.0, grid_y, 52.0, 28.0);
        let cancel_r = Rect::new(b.x + b.w - 48.0, grid_y, 48.0, 28.0);
        fill_rrect(surf, paste_r, 9.0, pal.chip_bg);
        draw_text_center(surf, gpu, "Paste", paste_r, font, 10.2, 600, pal.text_primary);
        fill_rrect(surf, save_r, 9.0, pill_bg);
        draw_text_center(surf, gpu, "Add", save_r, font, 10.4, 700, pill_fg);
        fill_rrect(surf, cancel_r, 9.0, pal.chip_bg);
        draw_text_center(surf, gpu, "×", cancel_r, "GeistMono", 13.0, 650, pal.text_muted);
        hits.actions.push((paste_r, UiAction::PasteWebPinUrl));
        hits.actions.push((save_r, UiAction::CommitAddWebPin));
        hits.actions.push((cancel_r, UiAction::CancelAddWebPin));
        grid_y += 35.0;
    }

    if st.settings.web_pins.is_empty() {
        let emp = Rect::new(b.x, grid_y, b.w, (b.y + b.h - grid_y).max(60.0));
        fill_rrect(surf, emp, 13.0, pal.card_bg);
        stroke_rrect(surf, emp, 13.0, pal.rim_stroke, 1.0);
        draw_text_center(surf, gpu, "No web shortcuts yet. Click + Add site above", emp, font, 11.4, 500, pal.text_muted);
        return;
    }

    let max_show = if st.web_adding { 6 } else { 9 };
    let shown = st.settings.web_pins.len().min(max_show);
    let rows = if shown > 6 { 3 } else { 2 };
    let avail_h = (b.y + b.h - grid_y).max(96.0);
    let gap = 8.0;
    let cw = (b.w - gap * 2.0) / 3.0;
    let ch = ((avail_h - gap * (rows as f32 - 1.0)) / rows as f32).clamp(42.0, 64.0);

    for (i, pin) in st.settings.web_pins.iter().take(max_show).enumerate() {
        let wr = Rect::new(b.x + (i % 3) as f32 * (cw + gap), grid_y + (i / 3) as f32 * (ch + gap), cw, ch);
        let hov = hover_pt.map(|(hx, hy)| wr.contains(hx, hy)).unwrap_or(false);
        fill_rrect(surf, wr, 13.0, if hov && !st.web_edit_mode { pal.chip_bg } else { pal.card_bg });
        stroke_rrect(surf, wr, 13.0, if hov { pal.accent.with_alpha(0.55) } else { pal.rim_stroke }, 1.0);

        let badge_col = parse_hex_color(&pin.color, &pin.url);
        let bsz = (ch - 18.0).clamp(24.0, 32.0);
        let br = Rect::new(wr.x + 10.0, wr.y + (wr.h - bsz) * 0.5, bsz, bsz);
        let mut drew_fav = false;
        if let Some(fav_data) = crate::integrations::app_icons::get_cached_favicon(&pin.url) {
            if let Some(bmp) = surf.get_or_upload_arc_icon(&fav_data) {
                fill_rrect(surf, br, 8.5, pal.chip_bg);
                stroke_rrect(surf, br, 8.5, badge_col.with_alpha(0.42), 1.0);
                let pad_ic = Rect::new(br.x + 3.0, br.y + 3.0, (br.w - 6.0).max(8.0), (br.h - 6.0).max(8.0));
                draw_rounded_bitmap(gpu, surf, &bmp, pad_ic, 5.5);
                drew_fav = true;
            }
        }
        if !drew_fav {
            fill_rrect(surf, br, 8.5, badge_col.with_alpha(0.22));
            stroke_rrect(surf, br, 8.5, badge_col.with_alpha(0.65), 1.0);
            let initial = pin.title.trim().chars().next().unwrap_or('W').to_ascii_uppercase().to_string();
            draw_text_center(surf, gpu, &initial, br, font, 12.5, 700, badge_col);
        }

        let tx = br.x + bsz + 9.0;
        let tw = (wr.w - (tx - wr.x) - if st.web_edit_mode { 46.0 } else { 10.0 }).max(40.0);
        let host = pin.url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").split('/').next().unwrap_or(&pin.url);
        draw_text_left(surf, gpu, &pin.title, Rect::new(tx, wr.y + (wr.h * 0.5 - 15.0), tw, 17.0), font, 11.4, 650, pal.text_primary);
        draw_text_left(surf, gpu, host, Rect::new(tx, wr.y + (wr.h * 0.5 + 1.0), tw, 14.0), "GeistMono", 9.0, 450, pal.text_muted);

        if st.web_edit_mode {
            // Color cycle dot, Move-left arrow, and Delete X
            let col_r = Rect::new(wr.x + wr.w - 44.0, wr.y + 6.0, 14.0, 14.0);
            fill_circle(surf, col_r.x + 7.0, col_r.y + 7.0, 5.5, badge_col);
            hits.actions.push((col_r, UiAction::CycleWebPinColor(i)));

            let del_r = Rect::new(wr.x + wr.w - 24.0, wr.y + 4.0, 18.0, 18.0);
            fill_rrect(surf, del_r, 9.0, COLOR_RED.with_alpha(0.22));
            draw_text_center(surf, gpu, "×", del_r, "GeistMono", 11.5, 700, COLOR_RED);
            hits.actions.push((del_r, UiAction::DeleteWebPin(i)));

            if i > 0 {
                let mv_r = Rect::new(wr.x + wr.w - 24.0, wr.y + wr.h - 22.0, 18.0, 18.0);
                fill_rrect(surf, mv_r, 9.0, pal.chip_bg);
                draw_text_center(surf, gpu, "←", mv_r, "GeistMono", 10.5, 650, pal.text_secondary);
                hits.actions.push((mv_r, UiAction::MoveWebPinLeft(i)));
            }
        } else {
            hits.actions.push((wr, UiAction::OpenWebPin(i)));
        }
    }
}

/* ==================== 13. STREAM CHAT PANEL ==================== */
fn draw_tab_chat(gpu: &GpuCore, surf: &mut WindowSurface, st: &AppState, b: Rect, pal: &ThemePalette, font: &str, hover_pt: Option<(f32, f32)>, hits: &mut FrameHits) {
    let hdr = if st.settings.chat_twitch.is_empty() {
        "Set a Twitch or YouTube channel in Settings > Streaming".to_string()
    } else {
        format!("Twitch · {}", st.chat_status)
    };
    draw_text_left(surf, gpu, &hdr, Rect::new(b.x, b.y, b.w - 118.0, 22.0), font, 11.2, 550, pal.text_secondary);
    let drw = Rect::new(b.x + b.w - 112.0, b.y, 112.0, 24.0);
    let drw_hov = is_hovered(hover_pt, drw);
    fill_rrect(surf, drw, 12.0, if st.settings.chat_overlay { Rgba::rgb(255, 255, 255) } else if drw_hov { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
    draw_text_center(surf, gpu, if st.settings.chat_overlay { "Hide drawer" } else { "Show drawer" }, drw, font, 10.5, 600, if st.settings.chat_overlay { Rgba::hex(0x0c0c0e) } else { pal.text_primary });
    hits.actions.push((drw, UiAction::ToggleChatDrawer));

    if st.chat_messages.is_empty() {
        let box_r = Rect::new(b.x, b.y + 28.0, b.w, b.h - 30.0);
        fill_rrect(surf, box_r, 14.0, pal.card_bg);
        stroke_rrect(surf, box_r, 14.0, pal.rim_stroke, 1.0);
        draw_text_center(surf, gpu, "Live Twitch & YouTube chat messages appear here", box_r, font, 11.2, 500, pal.text_muted);
        return;
    }
    for (i, m) in st.chat_messages.iter().take(5).enumerate() {
        let y = b.y + 28.0 + i as f32 * 25.0;
        draw_text_left(surf, gpu, &m.author, Rect::new(b.x + 4.0, y, 100.0, 20.0), font, 11.0, 650, m.color);
        draw_text_left(surf, gpu, &m.text, Rect::new(b.x + 108.0, y, b.w - 112.0, 20.0), font, 11.0, 450, pal.text_primary);
    }
}

/* ==================== 14. PC DECK PANEL (EXACT MATCH TO store_04 + LIVE PIN SECURITY) ==================== */
fn draw_tab_deck(gpu: &GpuCore, surf: &mut WindowSurface, st: &AppState, b: Rect, pal: &ThemePalette, font: &str, hover_pt: Option<(f32, f32)>, hits: &mut FrameHits) {
    let url = st.phone_deck.deck_server_url.as_deref().unwrap_or("http://127.0.0.1/deck");
    let pill_bg = if pal.is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) };
    let pill_fg = if pal.is_light { Rgba::rgb(255, 255, 255) } else { Rgba::hex(0x0c0c0e) };

    if st.phone_deck.deck_enabled {
        draw_text_left(surf, gpu, "PC Deck is on", Rect::new(b.x + 2.0, b.y + 2.0, 160.0, 22.0), font, 13.5, 600, pal.text_secondary);

        // Live 6-digit Security PIN badge beside heading!
        let pin_pill = Rect::new(b.x + 148.0, b.y + 1.0, 148.0, 24.0);
        fill_rrect(surf, pin_pill, 12.0, pal.card_bg);
        stroke_rrect(surf, pin_pill, 12.0, pal.accent.with_alpha(0.55), 1.0);
        draw_icon(gpu, surf, Icon::Lock, Rect::new(pin_pill.x + 9.0, pin_pill.y + 6.0, 12.0, 12.0), pal.accent_text, 1.55);
        draw_text_left(surf, gpu, &format!("PIN {}", st.phone_deck.formatted_pin()), Rect::new(pin_pill.x + 26.0, pin_pill.y, 116.0, pin_pill.h), "GeistMono", 11.4, 700, pal.text_primary);

        // QR code on right
        let qr_r = Rect::new(b.x + b.w - 114.0, b.y + 4.0, 110.0, 110.0);
        draw_qr_code(surf, qr_r, url);

        // Paired phones list (exact store_04: `■ Android phone   Connected   ×`)!
        let left_w = b.w - 130.0;
        if st.phone_deck.paired_devices.is_empty() {
            fill_rrect(surf, Rect::new(b.x + 4.0, b.y + 42.0, 5.0, 5.0), 1.0, pal.text_muted);
            draw_text_left(surf, gpu, "No phones paired yet", Rect::new(b.x + 16.0, b.y + 34.0, left_w - 20.0, 20.0), font, 12.0, 550, pal.text_primary);
            draw_text_left(surf, gpu, url, Rect::new(b.x + 16.0, b.y + 56.0, left_w - 20.0, 18.0), "GeistMono", 10.0, 500, pal.accent_text);
            draw_text_left(surf, gpu, "Scan QR & enter 6-digit PIN on phone", Rect::new(b.x + 16.0, b.y + 76.0, left_w - 20.0, 16.0), font, 10.0, 450, pal.text_muted);
        } else {
            for (idx, dev) in st.phone_deck.paired_devices.iter().take(2).enumerate() {
                let ry = b.y + 34.0 + idx as f32 * 28.0;
                fill_rrect(surf, Rect::new(b.x + 4.0, ry + 8.0, 5.0, 5.0), 1.0, COLOR_GREEN);
                draw_text_left(surf, gpu, &dev.name, Rect::new(b.x + 16.0, ry, 148.0, 22.0), font, 12.0, 550, pal.text_primary);
                draw_text_right(surf, gpu, "Connected", Rect::new(b.x + left_w - 94.0, ry, 70.0, 22.0), font, 10.8, 500, COLOR_GREEN);
                let rev_r = Rect::new(b.x + left_w - 20.0, ry + 2.0, 18.0, 18.0);
                draw_icon(gpu, surf, Icon::Close, Rect::new(rev_r.x + 3.0, rev_r.y + 3.0, 12.0, 12.0), pal.text_muted, 1.5);
                hits.actions.push((rev_r, UiAction::RevokePhone(idx)));
            }
            draw_text_left(surf, gpu, url, Rect::new(b.x + 16.0, b.y + 92.0, left_w - 20.0, 16.0), "GeistMono", 9.8, 450, pal.text_muted);
        }

        // Bottom pill buttons: dark "⏻ Turn off" + white "+ Add phone" + subtle "New PIN" (store_04!)
        let off = Rect::new(b.x + 2.0, b.y + b.h - 32.0, 92.0, 30.0);
        fill_rrect(surf, off, 15.0, if is_hovered(hover_pt, off) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
        draw_icon(gpu, surf, Icon::Power, Rect::new(off.x + 11.0, off.y + 8.0, 14.0, 14.0), pal.text_secondary, 1.6);
        draw_text_left(surf, gpu, "Turn off", Rect::new(off.x + 29.0, off.y, off.w - 34.0, off.h), font, 11.0, 550, pal.text_primary);
        hits.actions.push((off, UiAction::ToggleDeck));

        let add = Rect::new(b.x + 102.0, b.y + b.h - 32.0, 112.0, 30.0);
        fill_rrect(surf, add, 15.0, pill_bg);
        draw_icon(gpu, surf, Icon::Plus, Rect::new(add.x + 11.0, add.y + 8.0, 14.0, 14.0), pill_fg, 1.8);
        draw_text_left(surf, gpu, "Add phone", Rect::new(add.x + 29.0, add.y, add.w - 34.0, add.h), font, 11.0, 650, pill_fg);
        hits.actions.push((add, UiAction::SelectTab(CardPanel::Phone)));

        let new_pin = Rect::new(b.x + 222.0, b.y + b.h - 32.0, 82.0, 30.0);
        fill_rrect(surf, new_pin, 15.0, if is_hovered(hover_pt, new_pin) { pal.text_primary.with_alpha(0.16) } else { pal.chip_bg });
        draw_text_center(surf, gpu, "New PIN", new_pin, font, 10.8, 550, pal.text_secondary);
        hits.actions.push((new_pin, UiAction::RegeneratePhonePin));
        let _ = hover_pt;
    } else {
        fill_rrect(surf, b, 14.0, pal.card_bg);
        stroke_rrect(surf, b, 14.0, pal.rim_stroke, 1.0);
        draw_text_center(surf, gpu, "Your phone, a remote for this PC", Rect::new(b.x, b.y + 28.0, b.w, 22.0), font, 14.0, 650, pal.text_primary);
        draw_text_center(surf, gpu, "Trackpad, keyboard, media & apps over Wi-Fi · PIN protected", Rect::new(b.x, b.y + 54.0, b.w, 18.0), font, 11.0, 450, pal.text_secondary);
        let on = Rect::new(b.x + b.w * 0.5 - 56.0, b.y + 90.0, 112.0, 32.0);
        fill_rrect(surf, on, 16.0, pill_bg);
        draw_text_center(surf, gpu, "Turn on", on, font, 11.5, 650, pill_fg);
        hits.actions.push((on, UiAction::ToggleDeck));
    }
}

fn fmt_temp(c: f32, f: bool) -> String {
    if f { format!("{:.0}°F", c * 9.0 / 5.0 + 32.0) } else { format!("{:.0}°", c) }
}

fn fmt_mmss(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn fmt_bytes(b: u64) -> String {
    if b < 1024 { format!("{} B", b) }
    else if b < 1_048_576 { format!("{:.1} KB", b as f64 / 1024.0) }
    else { format!("{:.1} MB", b as f64 / 1_048_576.0) }
}

fn friendly_slot_name(cmd: &str) -> String {
    match cmd {
        "wt" => "Terminal".into(),
        "explorer" => "File Explorer".into(),
        "notepad" => "Notepad".into(),
        "calc" => "Calculator".into(),
        "ms-settings:" => "Win Settings".into(),
        "taskmgr" => "Task Manager".into(),
        other => std::path::Path::new(other)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| other.to_string()),
    }
}
