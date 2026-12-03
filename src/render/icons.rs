use crate::core::theme::Rgba;
use crate::render::canvas::Rect;
use crate::render::dcomp::{GpuCore, WindowSurface};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{D2D1_ELLIPSE, D2D1_ROUNDED_RECT};

/// Crisp 24x24 Lucide-style stroke-vector icon set rendered natively on Direct2D
/// with rounded caps & joins (zero ugly emoji or inconsistent font fallback glyphs!)
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    // 15 Settings sidebar icons (exact match to WinDock screenshot!)
    Sliders,       // General
    Eye,           // Accessibility
    Palette,       // Appearance
    Island,        // Island
    Taskbar,       // Taskbar
    Panels,        // Panels
    Gauge,         // Widgets
    Image,         // Wallpaper
    Mic,           // Calls
    MicOff,
    Radio,         // Streaming
    Gamepad,       // Gaming
    Terminal,      // AI agents
    Zap,           // Tools
    Keyboard,      // Keys
    Info,          // About

    // UI chrome & navigation
    Search,
    Close,
    ChevronUp,
    ChevronDown,
    ChevronRight,
    Check,
    Plus,
    Trash,
    Settings,
    Pin,
    Copy,
    Folder,
    File,
    ExternalLink,
    Refresh,

    // Media & Island tab icons
    Music,
    Play,
    Pause,
    SkipBack,
    SkipForward,
    Volume2,
    VolumeX,
    Sun,
    Cloud,
    CloudRain,
    Moon,
    Bell,
    Clipboard,
    Smartphone,
    Globe,
    MessageSquare,
    Cpu,
    Battery,
    BatteryCharging,
    Wifi,
    Bluetooth,
    Camera,
    Scissors,
    Video,
    Pipette,
    Lock,
    Clock,
    Heart,
    Sparkles,
    AppGrid,
    NotchLogo,
    Headphones,
    Rewind,
    FastForward,
    PauseBars,
    PlaySolid,
    Power,
    WinLogo,
    ClaudeStar,
    EditPen,
    Stopwatch,
}

/// Draws a crisp Lucide-style icon mapped from a 24x24 coordinate grid into `rect`
pub fn draw_icon(
    gpu: &GpuCore,
    surf: &WindowSurface,
    icon: Icon,
    rect: Rect,
    color: Rgba,
    stroke_w: f32,
) {
    let s = rect.w.min(rect.h) / 24.0;
    let ox = rect.x + (rect.w - 24.0 * s) * 0.5;
    let oy = rect.y + (rect.h - 24.0 * s) * 0.5;
    let sw = stroke_w.max(1.0);
    let brush = surf.set_color(color.d2d());
    let style = &gpu.round_stroke;

    let pt = |x: f32, y: f32| D2D_POINT_2F { x: ox + x * s, y: oy + y * s };
    let line = |x1: f32, y1: f32, x2: f32, y2: f32| unsafe {
        surf.d2d_ctx.DrawLine(pt(x1, y1), pt(x2, y2), brush, sw, style);
    };
    let circle = |cx: f32, cy: f32, r: f32| unsafe {
        let el = D2D1_ELLIPSE { point: pt(cx, cy), radiusX: r * s, radiusY: r * s };
        surf.d2d_ctx.DrawEllipse(&el, brush, sw, style);
    };
    let fill_dot = |cx: f32, cy: f32, r: f32| unsafe {
        let el = D2D1_ELLIPSE { point: pt(cx, cy), radiusX: r * s, radiusY: r * s };
        surf.d2d_ctx.FillEllipse(&el, brush);
    };
    let rrect = |x: f32, y: f32, w: f32, h: f32, r: f32| unsafe {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: ox + x * s, top: oy + y * s, right: ox + (x + w) * s, bottom: oy + (y + h) * s },
            radiusX: r * s,
            radiusY: r * s,
        };
        surf.d2d_ctx.DrawRoundedRectangle(&rr, brush, sw, style);
    };
    let poly = |pts: &[(f32, f32)], closed: bool, filled: bool| unsafe {
        if pts.len() < 2 { return; }
        let Ok(geo) = gpu.d2d_factory.CreatePathGeometry() else { return };
        let Ok(sink) = geo.Open() else { return };
        sink.BeginFigure(
            pt(pts[0].0, pts[0].1),
            if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW },
        );
        for &(x, y) in &pts[1..] {
            sink.AddLine(pt(x, y));
        }
        sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        let _ = sink.Close();
        if filled {
            surf.d2d_ctx.FillGeometry(&geo, brush, None);
        } else {
            surf.d2d_ctx.DrawGeometry(&geo, brush, sw, style);
        }
    };

    match icon {
        Icon::NotchLogo => unsafe {
            // WinDock "W" monogram + compact dock pill bar underneath
            poly(&[(4.2, 5.2), (8.0, 14.8), (12.0, 7.6), (16.0, 14.8), (19.8, 5.2)], false, false);
            let pill = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: ox + 6.8 * s,
                    top: oy + 17.8 * s,
                    right: ox + 17.2 * s,
                    bottom: oy + 20.6 * s,
                },
                radiusX: 1.4 * s,
                radiusY: 1.4 * s,
            };
            surf.d2d_ctx.FillRoundedRectangle(&pill, brush);
        }
        Icon::Sliders => {
            line(3.0, 6.0, 21.0, 6.0);
            line(3.0, 12.0, 21.0, 12.0);
            line(3.0, 18.0, 21.0, 18.0);
            line(9.0, 3.8, 9.0, 8.2);
            line(15.0, 9.8, 15.0, 14.2);
            line(11.0, 15.8, 11.0, 20.2);
        }
        Icon::Eye => {
            poly(&[(2.0, 12.0), (5.5, 7.5), (12.0, 5.5), (18.5, 7.5), (22.0, 12.0), (18.5, 16.5), (12.0, 18.5), (5.5, 16.5)], true, false);
            circle(12.0, 12.0, 3.0);
        }
        Icon::Palette => {
            circle(12.0, 12.0, 9.0);
            fill_dot(8.5, 9.0, 1.3);
            fill_dot(12.5, 7.2, 1.3);
            fill_dot(16.2, 9.5, 1.3);
            fill_dot(9.0, 14.5, 1.3);
            circle(15.2, 15.2, 2.0);
        }
        Icon::Island => {
            rrect(2.5, 4.0, 19.0, 16.0, 3.0);
            line(2.5, 8.5, 21.5, 8.5);
            fill_dot(12.0, 6.3, 1.0);
            line(9.0, 6.3, 15.0, 6.3);
        }
        Icon::Taskbar => {
            rrect(3.0, 3.5, 18.0, 17.0, 2.8);
            line(3.0, 15.5, 21.0, 15.5);
            line(7.0, 18.0, 17.0, 18.0);
        }
        Icon::Panels => {
            rrect(3.0, 3.0, 7.5, 7.5, 1.8);
            rrect(13.5, 3.0, 7.5, 7.5, 1.8);
            rrect(3.0, 13.5, 7.5, 7.5, 1.8);
            rrect(13.5, 13.5, 7.5, 7.5, 1.8);
        }
        Icon::Gauge => {
            poly(&[(4.0, 17.5), (3.0, 13.0), (5.0, 8.0), (9.5, 5.2), (14.5, 5.2), (19.0, 8.0), (21.0, 13.0), (20.0, 17.5)], false, false);
            line(12.0, 14.5, 16.5, 9.5);
            fill_dot(12.0, 14.5, 1.5);
        }
        Icon::Image => {
            rrect(3.0, 3.5, 18.0, 17.0, 2.5);
            circle(8.5, 8.8, 1.6);
            poly(&[(4.0, 18.5), (10.0, 12.5), (14.0, 16.5), (17.0, 13.5), (20.5, 17.5)], false, false);
        }
        Icon::Mic => {
            rrect(9.0, 2.5, 6.0, 11.0, 3.0);
            poly(&[(5.5, 11.5), (6.5, 15.5), (9.5, 17.5), (14.5, 17.5), (17.5, 15.5), (18.5, 11.5)], false, false);
            line(12.0, 17.5, 12.0, 21.5);
            line(8.5, 21.5, 15.5, 21.5);
        }
        Icon::MicOff => {
            rrect(9.0, 2.5, 6.0, 11.0, 3.0);
            line(12.0, 17.5, 12.0, 21.5);
            line(8.5, 21.5, 15.5, 21.5);
            line(3.5, 3.5, 20.5, 20.5);
        }
        Icon::Radio => {
            circle(12.0, 12.0, 2.0);
            poly(&[(8.0, 8.0), (6.5, 12.0), (8.0, 16.0)], false, false);
            poly(&[(16.0, 8.0), (17.5, 12.0), (16.0, 16.0)], false, false);
            poly(&[(5.0, 5.2), (2.8, 12.0), (5.0, 18.8)], false, false);
            poly(&[(19.0, 5.2), (21.2, 12.0), (19.0, 18.8)], false, false);
        }
        Icon::Gamepad => {
            rrect(2.5, 6.5, 19.0, 11.0, 5.0);
            line(6.5, 12.0, 10.5, 12.0);
            line(8.5, 10.0, 8.5, 14.0);
            fill_dot(15.2, 10.8, 1.1);
            fill_dot(17.5, 13.0, 1.1);
        }
        Icon::Terminal => {
            poly(&[(4.5, 17.0), (10.5, 11.5), (4.5, 6.0)], false, false);
            line(12.5, 18.0, 20.0, 18.0);
        }
        Icon::Zap => {
            poly(&[(13.2, 2.5), (4.5, 13.2), (11.5, 13.2), (10.5, 21.5), (19.5, 10.8), (12.5, 10.8)], true, false);
        }
        Icon::Keyboard => {
            rrect(2.5, 5.5, 19.0, 13.0, 2.5);
            line(6.0, 9.5, 7.2, 9.5);
            line(10.0, 9.5, 11.2, 9.5);
            line(14.0, 9.5, 15.2, 9.5);
            line(17.5, 9.5, 18.5, 9.5);
            line(7.0, 14.5, 17.0, 14.5);
        }
        Icon::Info => {
            circle(12.0, 12.0, 9.2);
            line(12.0, 11.2, 12.0, 16.5);
            fill_dot(12.0, 7.8, 1.05);
        }
        Icon::Search => {
            circle(10.8, 10.8, 6.8);
            line(15.8, 15.8, 20.8, 20.8);
        }
        Icon::Close => {
            line(6.0, 6.0, 18.0, 18.0);
            line(18.0, 6.0, 6.0, 18.0);
        }
        Icon::ChevronUp => {
            poly(&[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)], false, false);
        }
        Icon::ChevronDown => {
            poly(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)], false, false);
        }
        Icon::ChevronRight => {
            poly(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)], false, false);
        }
        Icon::Check => {
            poly(&[(4.8, 12.5), (9.8, 17.5), (19.2, 7.0)], false, false);
        }
        Icon::Plus => {
            line(12.0, 5.0, 12.0, 19.0);
            line(5.0, 12.0, 19.0, 12.0);
        }
        Icon::Trash => {
            line(4.0, 6.5, 20.0, 6.5);
            poly(&[(6.0, 6.5), (7.0, 20.0), (17.0, 20.0), (18.0, 6.5)], false, false);
            line(9.5, 4.0, 14.5, 4.0);
            line(10.0, 10.5, 10.0, 16.5);
            line(14.0, 10.5, 14.0, 16.5);
        }
        Icon::Settings => {
            circle(12.0, 12.0, 3.2);
            circle(12.0, 12.0, 7.2);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                line(12.0 + a.cos() * 7.2, 12.0 + a.sin() * 7.2, 12.0 + a.cos() * 10.0, 12.0 + a.sin() * 10.0);
            }
        }
        Icon::Pin => {
            line(12.0, 15.0, 12.0, 21.5);
            poly(&[(7.0, 15.0), (17.0, 15.0), (15.0, 9.0), (16.5, 4.5), (7.5, 4.5), (9.0, 9.0)], true, false);
        }
        Icon::Copy => {
            rrect(8.5, 8.5, 12.0, 12.0, 2.2);
            poly(&[(5.5, 15.5), (4.0, 15.5), (4.0, 4.0), (15.5, 4.0), (15.5, 5.5)], false, false);
        }
        Icon::Folder => {
            poly(&[(3.0, 6.5), (9.5, 6.5), (11.5, 9.0), (21.0, 9.0), (21.0, 19.0), (3.0, 19.0)], true, false);
        }
        Icon::File => {
            poly(&[(5.5, 3.0), (14.5, 3.0), (18.5, 7.0), (18.5, 21.0), (5.5, 21.0)], true, false);
            poly(&[(14.0, 3.0), (14.0, 7.5), (18.5, 7.5)], false, false);
        }
        Icon::ExternalLink => {
            poly(&[(15.0, 3.5), (20.5, 3.5), (20.5, 9.0)], false, false);
            line(10.5, 13.5, 20.5, 3.5);
            poly(&[(18.5, 13.5), (18.5, 19.5), (4.5, 19.5), (4.5, 5.5), (10.5, 5.5)], false, false);
        }
        Icon::Refresh => {
            poly(&[(4.5, 12.0), (6.0, 7.0), (11.0, 4.5), (17.0, 6.0), (19.5, 10.5)], false, false);
            poly(&[(19.5, 12.0), (18.0, 17.0), (13.0, 19.5), (7.0, 18.0), (4.5, 13.5)], false, false);
            poly(&[(16.5, 10.5), (19.8, 10.8), (20.2, 7.2)], false, false);
        }
        Icon::Music => {
            poly(&[(9.0, 18.0), (9.0, 5.5), (19.5, 3.8), (19.5, 16.0)], false, false);
            circle(6.8, 18.0, 2.3);
            circle(17.3, 16.0, 2.3);
        }
        Icon::Play => {
            poly(&[(7.0, 4.8), (19.5, 12.0), (7.0, 19.2)], true, true);
        }
        Icon::Pause => {
            rrect(6.5, 5.0, 3.6, 14.0, 1.2);
            rrect(13.9, 5.0, 3.6, 14.0, 1.2);
            poly(&[(6.5, 5.0), (10.1, 5.0), (10.1, 19.0), (6.5, 19.0)], true, true);
            poly(&[(13.9, 5.0), (17.5, 5.0), (17.5, 19.0), (13.9, 19.0)], true, true);
        }
        Icon::SkipBack => {
            line(5.8, 5.8, 5.8, 18.2);
            poly(&[(18.5, 5.8), (9.0, 12.0), (18.5, 18.2)], true, true);
        }
        Icon::SkipForward => {
            line(18.2, 5.8, 18.2, 18.2);
            poly(&[(5.5, 5.8), (15.0, 12.0), (5.5, 18.2)], true, true);
        }
        Icon::Volume2 => {
            poly(&[(3.5, 9.5), (7.5, 9.5), (12.0, 5.5), (12.0, 18.5), (7.5, 14.5), (3.5, 14.5)], true, false);
            poly(&[(15.5, 9.0), (17.0, 12.0), (15.5, 15.0)], false, false);
            poly(&[(18.5, 6.5), (20.8, 12.0), (18.5, 17.5)], false, false);
        }
        Icon::VolumeX => {
            poly(&[(3.5, 9.5), (7.5, 9.5), (12.0, 5.5), (12.0, 18.5), (7.5, 14.5), (3.5, 14.5)], true, false);
            line(16.0, 9.0, 21.0, 15.0);
            line(21.0, 9.0, 16.0, 15.0);
        }
        Icon::Sun => {
            circle(12.0, 12.0, 4.2);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                line(12.0 + a.cos() * 7.2, 12.0 + a.sin() * 7.2, 12.0 + a.cos() * 9.8, 12.0 + a.sin() * 9.8);
            }
        }
        Icon::Cloud => {
            poly(&[(6.5, 18.5), (17.5, 18.5), (20.5, 16.0), (20.0, 12.5), (16.8, 11.2), (14.5, 7.2), (9.5, 7.2), (7.2, 11.0), (4.0, 13.0), (4.2, 16.5)], true, false);
        }
        Icon::CloudRain => {
            poly(&[(6.5, 15.0), (17.5, 15.0), (20.0, 12.5), (19.0, 9.5), (15.8, 8.8), (13.5, 5.5), (9.2, 5.5), (7.2, 9.0), (4.5, 11.0)], true, false);
            line(8.0, 18.0, 7.0, 21.0);
            line(12.5, 18.0, 11.5, 21.0);
            line(17.0, 18.0, 16.0, 21.0);
        }
        Icon::Moon => {
            poly(&[(19.5, 14.8), (15.2, 15.5), (11.2, 12.8), (10.5, 8.2), (12.0, 4.2), (7.5, 5.5), (4.8, 10.0), (5.5, 15.5), (10.0, 19.2), (15.5, 19.2)], true, false);
        }
        Icon::Bell => {
            poly(&[(5.5, 16.5), (7.0, 11.0), (8.2, 6.2), (12.0, 4.5), (15.8, 6.2), (17.0, 11.0), (18.5, 16.5)], true, false);
            line(4.0, 16.5, 20.0, 16.5);
            poly(&[(10.0, 19.0), (12.0, 20.8), (14.0, 19.0)], false, false);
        }
        Icon::Clipboard => {
            rrect(8.5, 2.8, 7.0, 3.6, 1.2);
            rrect(4.5, 4.8, 15.0, 16.2, 2.2);
            line(8.2, 11.0, 15.8, 11.0);
            line(8.2, 15.2, 13.5, 15.2);
        }
        Icon::Smartphone => {
            rrect(6.5, 2.5, 11.0, 19.0, 2.5);
            line(10.5, 18.2, 13.5, 18.2);
        }
        Icon::Globe => {
            circle(12.0, 12.0, 9.2);
            line(2.8, 12.0, 21.2, 12.0);
            poly(&[(12.0, 2.8), (8.5, 7.5), (8.5, 16.5), (12.0, 21.2), (15.5, 16.5), (15.5, 7.5)], true, false);
        }
        Icon::MessageSquare => {
            poly(&[(4.0, 5.0), (20.0, 5.0), (20.0, 16.0), (9.5, 16.0), (5.0, 20.2), (5.0, 16.0), (4.0, 16.0)], true, false);
        }
        Icon::Cpu => {
            rrect(6.0, 6.0, 12.0, 12.0, 2.0);
            rrect(9.5, 9.5, 5.0, 5.0, 0.8);
            line(9.0, 2.8, 9.0, 6.0);
            line(15.0, 2.8, 15.0, 6.0);
            line(9.0, 18.0, 9.0, 21.2);
            line(15.0, 18.0, 15.0, 21.2);
            line(2.8, 9.0, 6.0, 9.0);
            line(2.8, 15.0, 6.0, 15.0);
            line(18.0, 9.0, 21.2, 9.0);
            line(18.0, 15.0, 21.2, 15.0);
        }
        Icon::Battery => {
            rrect(2.5, 7.0, 16.5, 10.0, 2.2);
            line(21.2, 10.0, 21.2, 14.0);
            line(5.8, 10.2, 12.5, 10.2);
            line(5.8, 13.8, 12.5, 13.8);
        }
        Icon::BatteryCharging => {
            rrect(2.5, 7.0, 16.5, 10.0, 2.2);
            line(21.2, 10.0, 21.2, 14.0);
            poly(&[(11.5, 9.0), (9.0, 12.3), (11.8, 12.3), (10.0, 15.2)], false, false);
        }
        Icon::Wifi => {
            poly(&[(3.0, 9.2), (8.0, 5.8), (16.0, 5.8), (21.0, 9.2)], false, false);
            poly(&[(6.2, 13.0), (9.5, 10.6), (14.5, 10.6), (17.8, 13.0)], false, false);
            poly(&[(9.2, 16.5), (12.0, 14.8), (14.8, 16.5)], false, false);
            fill_dot(12.0, 19.2, 1.2);
        }
        Icon::Bluetooth => {
            poly(&[(7.0, 7.5), (17.0, 16.5), (12.0, 20.8), (12.0, 3.2), (17.0, 7.5), (7.0, 16.5)], false, false);
        }
        Icon::Camera => {
            poly(&[(3.0, 8.0), (7.5, 8.0), (9.2, 5.2), (14.8, 5.2), (16.5, 8.0), (21.0, 8.0), (21.0, 19.0), (3.0, 19.0)], true, false);
            circle(12.0, 13.5, 3.2);
        }
        Icon::Scissors => {
            circle(6.5, 7.0, 2.5);
            circle(6.5, 17.0, 2.5);
            line(8.8, 8.5, 20.0, 18.0);
            line(8.8, 15.5, 20.0, 6.0);
        }
        Icon::Video => {
            rrect(2.5, 6.0, 13.5, 12.0, 2.2);
            poly(&[(16.0, 10.2), (21.5, 7.2), (21.5, 16.8), (16.0, 13.8)], true, false);
        }
        Icon::Pipette => {
            poly(&[(4.0, 20.0), (5.5, 15.5), (14.5, 6.5), (17.5, 9.5), (8.5, 18.5)], true, false);
            line(13.0, 5.0, 19.0, 11.0);
            line(16.0, 5.0, 19.5, 3.5);
        }
        Icon::Lock => {
            rrect(4.5, 10.5, 15.0, 10.5, 2.4);
            poly(&[(7.8, 10.5), (7.8, 6.8), (9.5, 4.2), (14.5, 4.2), (16.2, 6.8), (16.2, 10.5)], false, false);
            fill_dot(12.0, 15.5, 1.3);
        }
        Icon::Clock => {
            circle(12.0, 12.0, 9.0);
            line(12.0, 6.8, 12.0, 12.0);
            line(12.0, 12.0, 15.8, 14.2);
        }
        Icon::Heart => {
            poly(&[(12.0, 20.2), (4.0, 12.5), (3.5, 8.0), (6.5, 5.0), (10.2, 5.8), (12.0, 8.2), (13.8, 5.8), (17.5, 5.0), (20.5, 8.0), (20.0, 12.5)], true, false);
        }
        Icon::Sparkles => {
            poly(&[(12.0, 3.0), (13.8, 9.8), (20.5, 11.5), (13.8, 13.2), (12.0, 20.0), (10.2, 13.2), (3.5, 11.5), (10.2, 9.8)], true, false);
        }
        Icon::AppGrid => {
            for r in 0..2 {
                for c in 0..3 {
                    fill_dot(6.0 + c as f32 * 6.0, 9.0 + r as f32 * 6.0, 1.55);
                }
            }
        }
        Icon::Headphones => {
            poly(
                &[
                    (4.0, 14.5),
                    (4.0, 10.5),
                    (6.5, 6.0),
                    (12.0, 4.2),
                    (17.5, 6.0),
                    (20.0, 10.5),
                    (20.0, 14.5),
                ],
                false,
                false,
            );
            rrect(3.2, 13.5, 4.2, 6.5, 2.0);
            rrect(16.6, 13.5, 4.2, 6.5, 2.0);
        }
        Icon::Rewind => {
            poly(&[(11.5, 6.0), (3.5, 12.0), (11.5, 18.0)], true, true);
            poly(&[(20.5, 6.0), (12.5, 12.0), (20.5, 18.0)], true, true);
        }
        Icon::FastForward => {
            poly(&[(3.5, 6.0), (11.5, 12.0), (3.5, 18.0)], true, true);
            poly(&[(12.5, 6.0), (20.5, 12.0), (12.5, 18.0)], true, true);
        }
        Icon::PauseBars => unsafe {
            let r1 = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: ox + 5.2 * s, top: oy + 4.2 * s, right: ox + 10.2 * s, bottom: oy + 19.8 * s },
                radiusX: 1.4 * s,
                radiusY: 1.4 * s,
            };
            let r2 = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: ox + 13.8 * s, top: oy + 4.2 * s, right: ox + 18.8 * s, bottom: oy + 19.8 * s },
                radiusX: 1.4 * s,
                radiusY: 1.4 * s,
            };
            surf.d2d_ctx.FillRoundedRectangle(&r1, brush);
            surf.d2d_ctx.FillRoundedRectangle(&r2, brush);
        },
        Icon::PlaySolid => {
            poly(&[(6.5, 4.2), (19.8, 12.0), (6.5, 19.8)], true, true);
        }
        Icon::Power => {
            line(12.0, 3.5, 12.0, 11.5);
            poly(
                &[
                    (7.2, 6.5),
                    (4.5, 10.0),
                    (4.5, 14.5),
                    (7.5, 18.5),
                    (12.0, 20.0),
                    (16.5, 18.5),
                    (19.5, 14.5),
                    (19.5, 10.0),
                    (16.8, 6.5),
                ],
                false,
                false,
            );
        }
        Icon::WinLogo => unsafe {
            for (rx, ry) in [(3.5f32, 3.5f32), (13.0, 3.5), (3.5, 13.0), (13.0, 13.0)] {
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: ox + rx * s, top: oy + ry * s, right: ox + (rx + 7.5) * s, bottom: oy + (ry + 7.5) * s },
                    radiusX: 1.4 * s,
                    radiusY: 1.4 * s,
                };
                surf.d2d_ctx.FillRoundedRectangle(&rr, brush);
            }
        },
        Icon::ClaudeStar => {
            line(12.0, 4.5, 12.0, 19.5);
            line(5.5, 8.2, 18.5, 15.8);
            line(18.5, 8.2, 5.5, 15.8);
        }
        Icon::EditPen => {
            poly(&[(11.5, 4.5), (5.0, 4.5), (5.0, 19.0), (19.5, 19.0), (19.5, 12.5)], false, false);
            line(13.0, 11.0, 19.5, 4.5);
        }
        Icon::Stopwatch => {
            line(9.5, 3.0, 14.5, 3.0);
            line(12.0, 3.0, 12.0, 5.5);
            circle(12.0, 13.5, 7.5);
            line(12.0, 9.5, 12.0, 13.5);
            line(12.0, 13.5, 15.0, 15.2);
        }
    }
}

/// Renders WinDock's unified Liquid Glass brand badge: obsidian squircle with violet aurora,
/// top specular rim, pure-white sculptural "W" monogram, and glowing accent Dock pill bar.
pub fn draw_windock_logo_badge(
    gpu: &GpuCore,
    surf: &WindowSurface,
    r: Rect,
    accent: Rgba,
    hovered: bool,
) {
    let min_dim = r.w.min(r.h);
    let corner = (min_dim * 0.25).clamp(4.0, 14.0);
    let bg = Rgba::from_u8(13, 12, 20, 255);
    let border = if hovered { accent.with_alpha(0.95) } else { accent.with_alpha(0.62) };

    unsafe {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: r.x,
                top: r.y,
                right: r.x + r.w,
                bottom: r.y + r.h,
            },
            radiusX: corner,
            radiusY: corner,
        };
        let bg_brush = surf.set_color(bg.d2d());
        surf.d2d_ctx.FillRoundedRectangle(&rr, bg_brush);

        // Subtle radial aurora tint near upper center
        let glow_el = D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: r.x + r.w * 0.5,
                y: r.y + r.h * 0.30,
            },
            radiusX: r.w * 0.42,
            radiusY: r.h * 0.34,
        };
        let glow_brush = surf.set_color(accent.with_alpha(if hovered { 0.24 } else { 0.16 }).d2d());
        surf.d2d_ctx.FillEllipse(&glow_el, glow_brush);

        let border_brush = surf.set_color(border.d2d());
        surf.d2d_ctx.DrawRoundedRectangle(&rr, border_brush, if hovered { 1.35 } else { 1.0 }, None);

        // Crisp white geometric "W" monogram
        let ox = r.x;
        let oy = r.y;
        let sw = (min_dim * 0.105).clamp(1.5, 4.4);
        let pts = [
            D2D_POINT_2F { x: ox + r.w * 0.24, y: oy + r.h * 0.28 },
            D2D_POINT_2F { x: ox + r.w * 0.365, y: oy + r.h * 0.61 },
            D2D_POINT_2F { x: ox + r.w * 0.50, y: oy + r.h * 0.365 },
            D2D_POINT_2F { x: ox + r.w * 0.635, y: oy + r.h * 0.61 },
            D2D_POINT_2F { x: ox + r.w * 0.76, y: oy + r.h * 0.28 },
        ];
        if let (Ok(geo), w_brush) = (gpu.d2d_factory.CreatePathGeometry(), surf.set_color(Rgba::from_u8(248, 246, 255, 255).d2d())) {
            if let Ok(sink) = geo.Open() {
                sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
                for &pt in &pts[1..] {
                    sink.AddLine(pt);
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                let _ = sink.Close();
                surf.d2d_ctx.DrawGeometry(&geo, w_brush, sw, &gpu.round_stroke);
            }
        }

        // Luminous Dock pill bar underneath the "W"
        let pill_w = r.w * 0.44;
        let pill_h = (r.h * 0.105).clamp(1.8, 4.6);
        let pill_x = r.x + (r.w - pill_w) * 0.5;
        let pill_y = r.y + r.h * 0.74;
        let pill_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: pill_x,
                top: pill_y,
                right: pill_x + pill_w,
                bottom: pill_y + pill_h,
            },
            radiusX: pill_h * 0.5,
            radiusY: pill_h * 0.5,
        };
        let dock_col = Rgba::from_u8(
            ((accent.r as u16 + 215) / 2).min(255) as u8,
            ((accent.g as u16 + 185) / 2).min(255) as u8,
            255,
            255,
        );
        let dock_brush = surf.set_color(dock_col.d2d());
        surf.d2d_ctx.FillRoundedRectangle(&pill_rr, dock_brush);
    }
}
