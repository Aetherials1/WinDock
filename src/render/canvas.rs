use crate::core::config::{IslandShape, PetKind, PillVisualizer, ProgressBarStyle};
use crate::core::theme::Rgba;
use crate::render::dcomp::{GpuCore, WindowSurface};
use windows::core::HSTRING;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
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
pub fn draw_pill_visualizer(
    surf: &WindowSurface,
    r: Rect,
    style: PillVisualizer,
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
        let raw = spectrum[(i * 4) % 32];
        let v = if playing {
            let synth = 0.25 + 0.55 * (time * (3.6 + i as f32 * 0.65) + i as f32 * 0.9).sin().abs();
            (raw.max(synth)).clamp(0.14, 1.0)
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

/// Renders all 6 WinDock Music Card Progress Bar styles verbatim:
/// Wave, Pixels, Comet, SongShape, Simple, Hearts
pub fn draw_progress_bar(
    gpu: &GpuCore,
    surf: &WindowSurface,
    r: Rect,
    style: ProgressBarStyle,
    progress: f32,
    playing: bool,
    time: f32,
    spectrum: &[f32; 32],
    accent: Rgba,
    album_col: Rgba,
    track_bg: Rgba,
) {
    let prog = progress.clamp(0.0, 1.0);
    let prog_x = r.x + r.w * prog;
    let mid_y = r.y + r.h * 0.5;

    match style {
        ProgressBarStyle::Simple => {
            fill_rrect(surf, Rect::new(r.x, mid_y - 2.5, r.w, 5.0), 2.5, track_bg);
            fill_rrect(surf, Rect::new(r.x, mid_y - 2.5, (r.w * prog).max(5.0), 5.0), 2.5, accent);
            fill_circle(surf, prog_x, mid_y, 5.0, Rgba::rgb(255, 255, 255));
        }
        ProgressBarStyle::Wave => {
            // Single continuous GPU-antialiased Direct2D spline path -> razor-smooth 60 FPS wave!
            let span = (prog_x - r.x - 2.5).max(0.0);
            if span > 1.5 {
                let energy: f32 = spectrum.iter().take(12).sum::<f32>() / 12.0;
                let base_amp = if playing { 3.2 + energy * 2.0 } else { 0.0 };
                let steps = ((span * 0.65).round() as usize).clamp(24, 180);
                unsafe {
                    if let Ok(geo) = gpu.d2d_factory.CreatePathGeometry() {
                        if let Ok(sink) = geo.Open() {
                            for i in 0..=steps {
                                let t = i as f32 / steps as f32;
                                let x = r.x + span * t;
                                let taper = (t * std::f32::consts::PI).sin().max(0.0).powf(0.35);
                                let y = mid_y + (x * 0.145 - time * 4.8).sin() * base_amp * taper;
                                let pt = D2D_POINT_2F { x, y };
                                if i == 0 {
                                    sink.BeginFigure(pt, D2D1_FIGURE_BEGIN_HOLLOW);
                                } else {
                                    sink.AddLine(pt);
                                }
                            }
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            if sink.Close().is_ok() {
                                surf.d2d_ctx.DrawGeometry(&geo, surf.set_color(accent.d2d()), 2.7, None);
                            }
                        }
                    }
                }
            }
            // Clean muted right track
            let rem_x = (prog_x + 5.0).min(r.x + r.w);
            if r.x + r.w - rem_x > 2.0 {
                fill_rrect(surf, Rect::new(rem_x, mid_y - 1.5, r.x + r.w - rem_x, 3.0), 1.5, track_bg);
            }
            // Exact WinDock vertical pill thumb (white on dark themes, dark obsidian on light themes!)
            let thumb_col = if track_bg.r + track_bg.g + track_bg.b < 0.8 {
                Rgba::hex(0x111114)
            } else {
                Rgba::rgb(255, 255, 255)
            };
            fill_rrect(surf, Rect::new(prog_x - 1.75, mid_y - 7.5, 3.5, 15.0), 1.75, thumb_col);
        }
        ProgressBarStyle::Pixels => {
            let cols = 30;
            let rows = 5;
            let gx = 2.5;
            let gy = 1.8;
            let cw = (r.w - gx * (cols - 1) as f32) / cols as f32;
            let ch = (r.h - gy * (rows - 1) as f32) / rows as f32;
            for c in 0..cols {
                let x = r.x + c as f32 * (cw + gx);
                let passed = x <= prog_x;
                let e = if playing {
                    0.35 + 0.65 * (time * 4.5 + c as f32 * 0.4).sin().abs().max(spectrum[c % 32])
                } else {
                    0.35
                };
                let lit = ((e * rows as f32).round() as usize).clamp(1, rows);
                for row in 0..lit {
                    let y = r.y + r.h - (row + 1) as f32 * ch - row as f32 * gy;
                    let col = if passed {
                        if row >= rows - 1 { album_col } else { accent }
                    } else {
                        track_bg
                    };
                    fill_rrect(surf, Rect::new(x, y, cw, ch), 1.0, col);
                }
            }
        }
        ProgressBarStyle::Comet => {
            fill_rrect(surf, Rect::new(r.x, mid_y - 2.0, r.w, 4.0), 2.0, track_bg);
            fill_rrect(surf, Rect::new(r.x, mid_y - 2.0, (r.w * prog).max(4.0), 4.0), 2.0, accent.with_alpha(0.45));
            let tail = (r.w * prog).min(80.0);
            fill_rrect(surf, Rect::new(prog_x - tail, mid_y - 2.5, tail, 5.0), 2.5, accent);
            // Glowing head + shed sparks
            fill_circle(surf, prog_x, mid_y, 7.0, accent.with_alpha(0.32));
            fill_circle(surf, prog_x, mid_y, 4.0, Rgba::rgb(255, 255, 255));
            if playing {
                for s in 0..5 {
                    let age = (time * 2.4 + s as f32 * 0.2).fract();
                    let sx = prog_x - age * 42.0;
                    let sy = mid_y + (s as f32 * 2.5 + time * 8.0).sin() * (age * 7.5);
                    fill_circle(surf, sx, sy, 1.8 * (1.0 - age), album_col.with_alpha(1.0 - age));
                }
            }
        }
        ProgressBarStyle::SongShape => {
            let bars = 44;
            let gap = 2.0;
            let bw = (r.w - gap * (bars - 1) as f32) / bars as f32;
            for i in 0..bars {
                let x = r.x + i as f32 * (bw + gap);
                let passed = x <= prog_x;
                let env = 0.30 + 0.40 * (i as f32 * 0.41).sin().abs() + 0.30 * (i as f32 * 0.19).cos().abs();
                let beat = if passed && playing { 0.8 + spectrum[i % 32] * 0.35 } else { 0.85 };
                let bh = (env * beat * r.h).clamp(4.0, r.h);
                fill_rrect(surf, Rect::new(x, mid_y - bh * 0.5, bw, bh), bw * 0.5, if passed { accent } else { track_bg });
            }
        }
        ProgressBarStyle::Hearts => {
            let count = 14;
            let step = r.w / count as f32;
            for i in 0..count {
                let cx = r.x + (i as f32 + 0.5) * step;
                let passed = cx <= prog_x;
                let dy = if passed && playing { (time * 5.0 + i as f32 * 0.7).sin() * 2.5 } else { 0.0 };
                let col = if passed {
                    if i % 2 == 0 { Rgba::hex(0xff375f) } else { accent }
                } else {
                    track_bg
                };
                // Crisp pixel-heart cluster
                fill_circle(surf, cx - 2.3, mid_y - 1.5 + dy, 2.6, col);
                fill_circle(surf, cx + 2.3, mid_y - 1.5 + dy, 2.6, col);
                fill_rrect(surf, Rect::new(cx - 2.4, mid_y - 0.5 + dy, 4.8, 4.4), 1.6, col);
            }
        }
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
