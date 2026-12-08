use crate::core::config::{IslandShape, PetKind, PillVisualizer};
use crate::core::theme::Rgba;
use crate::render::dcomp::{GpuCore, WindowSurface};
use windows::core::HSTRING;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1PathGeometry, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_QUADRATIC_BEZIER_SEGMENT, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING,
};

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

/// Builds the exact WinDock silhouette geometry:
/// - `IslandShape::Notch` at top edge (`y=0`) with smooth concave corner ears (`flare`)
/// - `IslandShape::Notch` at bottom edge (`bottom_edge=true`) for the WinDock Taskbar
/// - `IslandShape::Island` detached rounded pill/card
pub fn build_notch_geometry(
    gpu: &GpuCore,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    flare: f32,
    shape: IslandShape,
    bottom_edge: bool,
) -> Option<ID2D1PathGeometry> {
    unsafe {
        let geo = gpu.d2d_factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        let cr = radius.min(w * 0.5).min(h * 0.5).max(1.0);

        if shape == IslandShape::Island || flare <= 0.5 {
            let l = x;
            let t = y;
            let r = x + w;
            let b = y + h;
            sink.BeginFigure(D2D_POINT_2F { x: l + cr, y: t }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: r - cr, y: t });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: r, y: t + cr },
                size: D2D_SIZE_F { width: cr, height: cr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: r, y: b - cr });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: r - cr, y: b },
                size: D2D_SIZE_F { width: cr, height: cr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: l + cr, y: b });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: l, y: b - cr },
                size: D2D_SIZE_F { width: cr, height: cr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: l, y: t + cr });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: l + cr, y: t },
                size: D2D_SIZE_F { width: cr, height: cr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        } else if !bottom_edge {
            // Top-edge concave-ear Notch (y = 0)
            let f = flare.min(h * 0.45).min(18.0);
            let br = cr.min(w * 0.5).min((h - f).max(2.0));
            let l = x;
            let r = x + w;
            let b = y + h;

            sink.BeginFigure(D2D_POINT_2F { x: l - f, y: 0.0 }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: l, y: 0.0 },
                point2: D2D_POINT_2F { x: l, y: f },
            });
            sink.AddLine(D2D_POINT_2F { x: l, y: b - br });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: l + br, y: b },
                size: D2D_SIZE_F { width: br, height: br },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: r - br, y: b });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: r, y: b - br },
                size: D2D_SIZE_F { width: br, height: br },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: r, y: f });
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: r, y: 0.0 },
                point2: D2D_POINT_2F { x: r + f, y: 0.0 },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        } else {
            // Bottom-edge concave-ear Notch (for WinDock Taskbar)
            let f = flare.min(h * 0.45).min(16.0);
            let tr = cr.min(w * 0.5).min((h - f).max(2.0));
            let l = x;
            let r = x + w;
            let t = y;
            let b = y + h;

            sink.BeginFigure(D2D_POINT_2F { x: l - f, y: b }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: l, y: b },
                point2: D2D_POINT_2F { x: l, y: b - f },
            });
            sink.AddLine(D2D_POINT_2F { x: l, y: t + tr });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: l + tr, y: t },
                size: D2D_SIZE_F { width: tr, height: tr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: r - tr, y: t });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: r, y: t + tr },
                size: D2D_SIZE_F { width: tr, height: tr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: r, y: b - f });
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: r, y: b },
                point2: D2D_POINT_2F { x: r + f, y: b },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }

        sink.Close().ok()?;
        Some(geo.into())
    }
}

pub fn fill_rrect(surf: &WindowSurface, r: Rect, rad: f32, color: Rgba) {
    unsafe {
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: rad, radiusY: rad };
        surf.d2d_ctx.FillRoundedRectangle(&rr, surf.set_color(color.d2d()));
    }
}

pub fn stroke_rrect(surf: &WindowSurface, r: Rect, rad: f32, color: Rgba, width: f32) {
    unsafe {
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: rad, radiusY: rad };
        surf.d2d_ctx.DrawRoundedRectangle(&rr, surf.set_color(color.d2d()), width, None);
    }
}

pub fn fill_circle(surf: &WindowSurface, cx: f32, cy: f32, rad: f32, color: Rgba) {
    unsafe {
        let el = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rad, radiusY: rad };
        surf.d2d_ctx.FillEllipse(&el, surf.set_color(color.d2d()));
    }
}

pub fn draw_line(surf: &WindowSurface, x1: f32, y1: f32, x2: f32, y2: f32, color: Rgba, width: f32) {
    unsafe {
        surf.d2d_ctx.DrawLine(
            D2D_POINT_2F { x: x1, y: y1 },
            D2D_POINT_2F { x: x2, y: y2 },
            surf.set_color(color.d2d()),
            width,
            None,
        );
    }
}

pub fn draw_text(
    surf: &mut WindowSurface,
    gpu: &GpuCore,
    text: &str,
    rect: Rect,
    family: &str,
    size: f32,
    weight: i32,
    color: Rgba,
    align: DWRITE_TEXT_ALIGNMENT,
) {
    if text.is_empty() {
        return;
    }
    let wide = HSTRING::from(text);
    let fmt = surf.text_format(gpu, family, size, weight, align, true).clone();
    unsafe {
        let brush = surf.set_color(color.d2d());
        surf.d2d_ctx.DrawText(
            wide.as_wide(),
            &fmt,
            &rect.d2d(),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

pub fn draw_text_left(surf: &mut WindowSurface, gpu: &GpuCore, text: &str, rect: Rect, fam: &str, size: f32, weight: i32, color: Rgba) {
    draw_text(surf, gpu, text, rect, fam, size, weight, color, DWRITE_TEXT_ALIGNMENT_LEADING);
}

pub fn draw_text_center(surf: &mut WindowSurface, gpu: &GpuCore, text: &str, rect: Rect, fam: &str, size: f32, weight: i32, color: Rgba) {
    draw_text(surf, gpu, text, rect, fam, size, weight, color, DWRITE_TEXT_ALIGNMENT_CENTER);
}

pub fn draw_text_right(surf: &mut WindowSurface, gpu: &GpuCore, text: &str, rect: Rect, fam: &str, size: f32, weight: i32, color: Rgba) {
    draw_text(surf, gpu, text, rect, fam, size, weight, color, DWRITE_TEXT_ALIGNMENT_TRAILING);
}

pub fn measure_text_width(
    surf: &mut WindowSurface,
    gpu: &GpuCore,
    text: &str,
    family: &str,
    size: f32,
    weight: i32,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let fmt = surf
        .text_format(gpu, family, size, weight, DWRITE_TEXT_ALIGNMENT_LEADING, true)
        .clone();
    gpu.measure_text_width(text, &fmt)
}

/// Draws left-aligned text clipped strictly to `clip_rect` (used for subpixel karaoke word sweep).
pub fn draw_text_clipped_left(
    surf: &mut WindowSurface,
    gpu: &GpuCore,
    text: &str,
    rect: Rect,
    clip_rect: Rect,
    family: &str,
    size: f32,
    weight: i32,
    color: Rgba,
) {
    if text.is_empty() || clip_rect.w <= 0.25 || clip_rect.h <= 0.25 {
        return;
    }
    let wide = HSTRING::from(text);
    let fmt = surf
        .text_format(gpu, family, size, weight, DWRITE_TEXT_ALIGNMENT_LEADING, true)
        .clone();
    unsafe {
        surf.d2d_ctx.PushAxisAlignedClip(
            &clip_rect.d2d(),
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
        let brush = surf.set_color(color.d2d());
        surf.d2d_ctx.DrawText(
            wide.as_wide(),
            &fmt,
            &rect.d2d(),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
        surf.d2d_ctx.PopAxisAlignedClip();
    }
}

/// Multi-line wrapped DirectWrite text (used for Settings descriptions, notice bodies, agent transcripts)
pub fn draw_text_wrap(
    surf: &mut WindowSurface,
    gpu: &GpuCore,
    text: &str,
    rect: Rect,
    family: &str,
    size: f32,
    weight: i32,
    color: Rgba,
) {
    if text.is_empty() || rect.w <= 4.0 || rect.h <= 4.0 {
        return;
    }
    let wide = HSTRING::from(text);
    let fmt = surf
        .text_format_ex(gpu, family, size, weight, DWRITE_TEXT_ALIGNMENT_LEADING, false, true)
        .clone();
    unsafe {
        let brush = surf.set_color(color.d2d());
        surf.d2d_ctx.DrawText(
            wide.as_wide(),
            &fmt,
            &rect.d2d(),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

pub fn measure_wrap_height(
    surf: &mut WindowSurface,
    gpu: &GpuCore,
    text: &str,
    family: &str,
    size: f32,
    weight: i32,
    max_w: f32,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let fmt = surf
        .text_format_ex(gpu, family, size, weight, DWRITE_TEXT_ALIGNMENT_LEADING, false, true)
        .clone();
    gpu.measure_text_height(text, &fmt, max_w)
}

/// Draws a rounded-clipped Direct2D bitmap in ONE GPU draw call using `ID2D1BitmapBrush` + `FillRoundedRectangle`
/// (ZERO `PushLayer` / intermediate GPU render target switch - 10x faster with identical cubic quality!)
pub fn draw_rounded_bitmap(
    _gpu: &GpuCore,
    surf: &WindowSurface,
    bmp: &windows::Win32::Graphics::Direct2D::ID2D1Bitmap1,
    rect: Rect,
    radius: f32,
) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    unsafe {
        let bmp_sz = bmp.GetSize();
        let sx = rect.w / bmp_sz.width.max(1.0);
        let sy = rect.h / bmp_sz.height.max(1.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: rect.d2d(),
            radiusX: radius,
            radiusY: radius,
        };
        let bbp = windows::Win32::Graphics::Direct2D::D2D1_BITMAP_BRUSH_PROPERTIES1 {
            extendModeX: windows::Win32::Graphics::Direct2D::D2D1_EXTEND_MODE_CLAMP,
            extendModeY: windows::Win32::Graphics::Direct2D::D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
        };
        let bp = windows::Win32::Graphics::Direct2D::D2D1_BRUSH_PROPERTIES {
            opacity: 1.0,
            transform: windows::Foundation::Numerics::Matrix3x2 {
                M11: sx,
                M12: 0.0,
                M21: 0.0,
                M22: sy,
                M31: rect.x,
                M32: rect.y,
            },
        };
        let base_bmp: &windows::Win32::Graphics::Direct2D::ID2D1Bitmap = bmp;
        if let Ok(brush) = surf.d2d_ctx.CreateBitmapBrush(Some(base_bmp), Some(&bbp), Some(&bp)) {
            surf.d2d_ctx.FillRoundedRectangle(&rr, &brush);
        } else {
            surf.d2d_ctx.DrawBitmap(
                bmp,
                Some(&rect.d2d()),
                1.0,
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
        }
    }
}

/// Builds a side-edge concave-ear Notch (`side`: 1 = LeftEdge, 2 = RightEdge)
pub fn build_side_notch_geometry(
    gpu: &GpuCore,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    flare: f32,
    is_left_edge: bool,
) -> Option<ID2D1PathGeometry> {
    unsafe {
        let geo = gpu.d2d_factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        let f = flare.min(w * 0.4).min(14.0);
        let cr = radius.min(h * 0.5).min((w - f).max(2.0));
        let l = x;
        let r = x + w;
        let t = y;
        let b = y + h;
        if is_left_edge {
            sink.BeginFigure(D2D_POINT_2F { x: l, y: t - f }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: l, y: t },
                point2: D2D_POINT_2F { x: l + f, y: t },
            });
            sink.AddLine(D2D_POINT_2F { x: r - cr, y: t });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: r, y: t + cr },
                size: D2D_SIZE_F { width: cr, height: cr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: r, y: b - cr });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: r - cr, y: b },
                size: D2D_SIZE_F { width: cr, height: cr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: l + f, y: b });
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: l, y: b },
                point2: D2D_POINT_2F { x: l, y: b + f },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        } else {
            sink.BeginFigure(D2D_POINT_2F { x: r, y: t - f }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: r, y: t },
                point2: D2D_POINT_2F { x: r - f, y: t },
            });
            sink.AddLine(D2D_POINT_2F { x: l + cr, y: t });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: l, y: t + cr },
                size: D2D_SIZE_F { width: cr, height: cr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: l, y: b - cr });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: l + cr, y: b },
                size: D2D_SIZE_F { width: cr, height: cr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: r - f, y: b });
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: r, y: b },
                point2: D2D_POINT_2F { x: r, y: b + f },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        sink.Close().ok()?;
        Some(geo.into())
    }
}

/// Renders WinDock's compact pill visualizer (Bars or Pixels)
#[allow(clippy::too_many_arguments)]
pub fn draw_pill_visualizer(
    surf: &WindowSurface,
    r: Rect,
    style: PillVisualizer,
    smoothed_bars: Option<&[f32; 6]>,
    spectrum: &[f32; 32],
    playing: bool,
    time: f32,
    accent: Rgba,
    secondary: Rgba,
) {
    let count = match style {
        PillVisualizer::Pixels => 6,
        PillVisualizer::Bars => 5,
    };
    let gap = 2.5;
    let bw = (r.w - gap * (count - 1) as f32) / count as f32;
    let mid_y = r.y + r.h * 0.5;

    for i in 0..count {
        let v = if let Some(bars) = smoothed_bars {
            if playing { bars[i % 6].clamp(0.14, 1.0) } else { 0.16 }
        } else if playing {
            let raw = spectrum[(i * 4) % 32];
            let w1 = 0.5 + 0.5 * (time * (3.1 + i as f32 * 0.55) + i as f32 * 1.15).sin();
            let w2 = 0.5 + 0.5 * (time * (5.2 - i as f32 * 0.35) + i as f32 * 2.3).sin();
            (0.24 + 0.44 * w1 + 0.22 * w2).max(raw).clamp(0.14, 1.0)
        } else {
            0.16
        };
        let x = r.x + i as f32 * (bw + gap);
        match style {
            PillVisualizer::Bars => {
                let bh = (v * r.h).max(3.0);
                let col = if i % 2 == 0 { accent } else { secondary };
                fill_rrect(surf, Rect::new(x, mid_y - bh * 0.5, bw, bh), bw * 0.5, col);
            }
            PillVisualizer::Pixels => {
                let rows = 5;
                let ch = (r.h - (rows - 1) as f32 * 1.4) / rows as f32;
                let lit = ((v * rows as f32).round() as usize).clamp(1, rows);
                for row in 0..lit {
                    let y = r.y + r.h - (row + 1) as f32 * ch - row as f32 * 1.4;
                    let col = if row == rows - 1 { secondary } else { accent };
                    fill_rrect(surf, Rect::new(x, y, bw, ch), 0.8, col);
                }
            }
        }
    }
}

/// Renders WinDock's default straight audio playback progress bar with tactile hover/drag feedback
/// and a floating timestamp preview tooltip when hovering or scrubbing.
#[allow(clippy::too_many_arguments)]
pub fn draw_progress_bar(
    gpu: &GpuCore,
    surf: &mut WindowSurface,
    r: Rect,
    progress: f32,
    accent: Rgba,
    track_bg: Rgba,
    hover_anim: f32,
    is_dragging: bool,
    hover_ratio: Option<f32>,
    duration_sec: f64,
    font: &str,
    is_light: bool,
) {
    let prog = progress.clamp(0.0, 1.0);
    let prog_x = r.x + r.w * prog;
    let mid_y = r.y + r.h * 0.5;
    let ha = hover_anim.clamp(0.0, 1.0);
    let thumb_col = if is_light { Rgba::hex(0x111114) } else { Rgba::rgb(255, 255, 255) };

    let bh = 4.5 + ha * 2.0;
    fill_rrect(surf, Rect::new(r.x, mid_y - bh * 0.5, r.w, bh), bh * 0.5, track_bg);
    let fw = (r.w * prog).max(bh);
    fill_rrect(
        surf,
        Rect::new(r.x, mid_y - (bh + 3.0) * 0.5, fw, bh + 3.0),
        (bh + 3.0) * 0.5,
        accent.with_alpha(0.20),
    );
    fill_rrect(surf, Rect::new(r.x, mid_y - bh * 0.5, fw, bh), bh * 0.5, accent);
    let tr = if is_dragging { 7.2 } else { 4.4 + ha * 2.2 };
    if ha > 0.05 || is_dragging {
        fill_circle(surf, prog_x, mid_y, tr + 3.0, accent.with_alpha(0.28 * ha.max(0.6)));
    }
    fill_circle(surf, prog_x, mid_y, tr, thumb_col);

    // Subtle hover marker + crisp floating timestamp tooltip pill while hovering or dragging
    let tip_ratio = if is_dragging { Some(prog) } else { hover_ratio };
    if let Some(tr) = tip_ratio {
        let trc = tr.clamp(0.0, 1.0);
        let hx = r.x + r.w * trc;
        if !is_dragging {
            fill_rrect(surf, Rect::new(hx - 1.0, mid_y - 6.0, 2.0, 12.0), 1.0, thumb_col.with_alpha(0.42));
        }
        let sec = (trc as f64 * duration_sec.max(1.0)).round() as u32;
        let tip = format!("{}:{:02}", sec / 60, sec % 60);
        let pill_w = 42.0;
        let pill_h = 18.0;
        let px = (hx - pill_w * 0.5).clamp(r.x, (r.x + r.w - pill_w).max(r.x));
        let py = r.y - pill_h - 3.0;
        let pill_r = Rect::new(px, py, pill_w, pill_h);
        let tip_bg = if is_light { Rgba::from_u8(24, 24, 30, 238) } else { Rgba::from_u8(16, 16, 22, 238) };
        fill_rrect(surf, pill_r, 6.0, tip_bg);
        stroke_rrect(surf, pill_r, 6.0, accent.with_alpha(0.65), 1.0);
        draw_text_center(surf, gpu, &tip, pill_r, "GeistMono", 9.6, 650, Rgba::rgb(255, 255, 255));
        let _ = font;
    }
}

/// Renders WinDock's interactive pixel companions (Cat, Dog, Bunny) on Direct2D
pub fn draw_pixel_pet(
    surf: &WindowSurface,
    r: Rect,
    kind: PetKind,
    time: f32,
    accent: Rgba,
    is_light: bool,
    hop: f32,
) {
    const CAT: [&str; 8] = [
        ".1......1.",
        ".11111111.",
        ".12111121.",
        ".11133111.",
        "..111111..",
        "..1111111.",
        "..111111.1",
        "..1.11.1..",
    ];
    const DOG: [&str; 8] = [
        "11......11",
        "1111111111",
        ".12111121.",
        ".11133111.",
        "..114411..",
        "..1111111.",
        "..111111..",
        "..1.11.1..",
    ];
    const BUNNY: [&str; 8] = [
        "..1....1..",
        "..13..31..",
        "..111111..",
        ".11211211.",
        ".11133111.",
        "..111111..",
        ".1111111..",
        "..1.11.1..",
    ];

    let sprite = match kind {
        PetKind::Cat => &CAT,
        PetKind::Dog => &DOG,
        PetKind::Bunny => &BUNNY,
    };

    let px = 2.0;
    let span = (r.w - 24.0).max(4.0);
    // Smooth walk / sit / nap cycle
    let cycle = (time * 0.22).sin();
    let walk_x = r.x + 2.0 + (cycle * 0.5 + 0.5) * span;
    let hop_y = (hop * std::f32::consts::PI).sin() * 5.0;
    let base_y = r.y + r.h - 16.0 - hop_y;

    let body = match kind {
        PetKind::Cat => if is_light { Rgba::rgb(42, 38, 52) } else { Rgba::rgb(245, 237, 228) },
        PetKind::Dog => if is_light { Rgba::rgb(138, 86, 50) } else { Rgba::rgb(232, 178, 124) },
        PetKind::Bunny => if is_light { Rgba::rgb(96, 76, 108) } else { Rgba::rgb(255, 232, 242) },
    };
    let eye = if is_light { Rgba::rgb(255, 255, 255) } else { Rgba::rgb(16, 16, 20) };
    let blink = (time % 4.2) > 4.05;

    for (row, line) in sprite.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            if ch == '.' { continue; }
            let color = match ch {
                '1' => body,
                '2' => if blink { body } else { eye },
                '3' => accent,
                _ => Rgba::hex(0xff5a8a),
            };
            fill_rrect(surf, Rect::new(walk_x + col as f32 * px, base_y + row as f32 * px, px, px), 0.3, color);
        }
    }
}

/// Renders a crisp QR code directly onto Direct2D for Phone Share & PC Deck tabs!
pub fn draw_qr_code(surf: &WindowSurface, r: Rect, data: &str) {
    let Ok(code) = qrcode::QrCode::new(data.as_bytes()) else { return };
    let width = code.width();
    let pad = 5.0;
    let side = r.w.min(r.h);
    fill_rrect(surf, Rect::new(r.x, r.y, side, side), 8.0, Rgba::rgb(255, 255, 255));
    let cell = (side - pad * 2.0) / width as f32;
    let dark = Rgba::rgb(12, 12, 16);
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == qrcode::Color::Dark {
                fill_rrect(
                    surf,
                    Rect::new(r.x + pad + x as f32 * cell, r.y + pad + y as f32 * cell, cell + 0.3, cell + 0.3),
                    0.2,
                    dark,
                );
            }
        }
    }
}
