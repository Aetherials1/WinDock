#![allow(dead_code)]
use crate::core::config::{AccentKind, SurfaceLook};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Debug, Clone, Copy)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn from_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::from_u8(r, g, b, 255)
    }

    pub const fn hex(v: u32) -> Self {
        Self::from_u8(((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8, 255)
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self { r: self.r, g: self.g, b: self.b, a }
    }

    pub fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.r, g: self.g, b: self.b, a: self.a }
    }

    pub fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    pub fn lerp(a: Self, b: Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        Self {
            r: a.r + (b.r - a.r) * k,
            g: a.g + (b.g - a.g) * k,
            b: a.b + (b.b - a.b) * k,
            a: a.a + (b.a - a.a) * k,
        }
    }
}

/// Exact palette structure matching `WinDock theme specs` (`0x8c9cf8..0x8ca381`)
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub surface_bg: Rgba,
    pub card_bg: Rgba,
    pub chip_bg: Rgba,
    pub chip_hover: Rgba,
    pub rim_stroke: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub accent_text: Rgba,
    pub shader_tint: [f32; 4],
    pub is_glass_shader: bool,
    pub is_candy_glass: bool,
    pub is_light: bool,
}

pub fn contrast_on_accent(c: Rgba) -> Rgba {
    let luma = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if luma > 0.62 {
        Rgba::hex(0x0c0c0e)
    } else {
        Rgba::rgb(255, 255, 255)
    }
}

pub fn darken_for_light_bg(c: Rgba) -> Rgba {
    let luma = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if luma > 0.55 {
        Rgba {
            r: (c.r * 0.56).clamp(0.0, 1.0),
            g: (c.g * 0.52).clamp(0.0, 1.0),
            b: (c.b * 0.68).clamp(0.0, 1.0),
            a: c.a,
        }
    } else {
        c
    }
}

// Exact brand & status colors decoded from WinDock theme specs (0x8b6dfb, 0x80b5db, 0x8b7011)
pub const COLOR_GREEN: Rgba = Rgba::hex(0x30d158);
pub const COLOR_RED: Rgba = Rgba::hex(0xff453a);
pub const COLOR_AMBER: Rgba = Rgba::hex(0xff9f0a);
pub const COLOR_YELLOW: Rgba = Rgba::hex(0xffd60a);
pub const COLOR_BLUE: Rgba = Rgba::hex(0x0a84ff);
pub const COLOR_CYAN: Rgba = Rgba::hex(0x64d2ff);
pub const COLOR_PURPLE: Rgba = Rgba::hex(0xbf5af2);
pub const COLOR_CLAUDE: Rgba = Rgba::hex(0xd97757);
pub const COLOR_CODEX: Rgba = Rgba::hex(0x10a37f);
pub const COLOR_HERMES: Rgba = Rgba::hex(0xbf5af2);
pub const COLOR_ANTIGRAVITY: Rgba = Rgba::hex(0x4285f4);
pub const COLOR_TWITCH: Rgba = Rgba::hex(0x9146ff);
pub const COLOR_YOUTUBE: Rgba = Rgba::hex(0xff0033);
pub const COLOR_SPOTIFY: Rgba = Rgba::hex(0x1ed760);

/// Exact 10 accent colors decoded verbatim from WinDock theme specs (0x8ca27c..0x8ca381)
pub fn accent_color(accent: AccentKind, surface: SurfaceLook, windows_accent: Rgba) -> Rgba {
    match accent {
        AccentKind::Windows => soft_theme_accent(surface).unwrap_or(windows_accent),
        AccentKind::Blue => Rgba::hex(0x0a84ff),
        AccentKind::Purple => Rgba::hex(0xbf5af2),
        AccentKind::Pink => Rgba::hex(0xff375f),
        AccentKind::Orange => Rgba::hex(0xff9f0a),
        AccentKind::Green => Rgba::hex(0x30d158),
        AccentKind::Teal => Rgba::hex(0x64d2ff),
        AccentKind::Blush => Rgba::hex(0xff8fb1),
        AccentKind::Lilac => Rgba::hex(0xc3a6ff),
        AccentKind::SakuraPink => Rgba::hex(0xffb7c5),
    }
}

fn soft_theme_accent(surface: SurfaceLook) -> Option<Rgba> {
    match surface {
        SurfaceLook::Rose => Some(Rgba::hex(0xe8b4a0)),
        SurfaceLook::Lavender => Some(Rgba::hex(0xc3a6ff)),
        SurfaceLook::Peach => Some(Rgba::hex(0xffc8a8)),
        SurfaceLook::Sakura => Some(Rgba::hex(0xffc4d2)),
        SurfaceLook::CandyGlass => Some(Rgba::hex(0xffb7d5)),
        _ => None,
    }
}

/// Resolves exact WinDock surface colors (`0x8c9cf8..0x8c9f42`) + high-contrast boost
pub fn resolve_palette(
    surface: SurfaceLook,
    accent: AccentKind,
    windows_accent: Rgba,
    higher_contrast: bool,
) -> ThemePalette {
    let acc = accent_color(accent, surface, windows_accent);
    let sec_boost = if higher_contrast { 0.94 } else { 0.74 };
    let mut_boost = if higher_contrast { 0.78 } else { 0.52 };

    let mut p = match surface {
        SurfaceLook::Black => ThemePalette {
            surface_bg: Rgba::from_u8(0x0b, 0x0b, 0x0c, 250),
            card_bg: Rgba::from_u8(0x16, 0x16, 0x19, 255),
            chip_bg: Rgba::from_u8(255, 255, 255, 20),
            chip_hover: Rgba::from_u8(255, 255, 255, 36),
            rim_stroke: Rgba::from_u8(255, 255, 255, 28),
            text_primary: Rgba::hex(0xefede8),
            text_secondary: Rgba::hex(0xb9b6ae).with_alpha(sec_boost + 0.2),
            text_muted: Rgba::hex(0x7d7b76).with_alpha(mut_boost + 0.35),
            accent: acc,
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.043, 0.043, 0.047, 0.95],
            is_glass_shader: false,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::PureBlack => ThemePalette {
            surface_bg: Rgba::rgb(0, 0, 0),
            card_bg: Rgba::rgb(13, 13, 15),
            chip_bg: Rgba::from_u8(255, 255, 255, 22),
            chip_hover: Rgba::from_u8(255, 255, 255, 38),
            rim_stroke: Rgba::from_u8(255, 255, 255, 20),
            text_primary: Rgba::rgb(245, 244, 240),
            text_secondary: Rgba::rgb(190, 188, 182).with_alpha(sec_boost + 0.2),
            text_muted: Rgba::rgb(130, 128, 122).with_alpha(mut_boost + 0.3),
            accent: acc,
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.0, 0.0, 0.0, 1.0],
            is_glass_shader: false,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::Graphite => ThemePalette {
            surface_bg: Rgba::from_u8(0x1c, 0x1c, 0x1e, 252),
            card_bg: Rgba::from_u8(0x28, 0x28, 0x2c, 255),
            chip_bg: Rgba::from_u8(255, 255, 255, 24),
            chip_hover: Rgba::from_u8(255, 255, 255, 42),
            rim_stroke: Rgba::from_u8(255, 255, 255, 38),
            text_primary: Rgba::rgb(244, 243, 239),
            text_secondary: Rgba::rgb(200, 198, 193),
            text_muted: Rgba::rgb(142, 140, 136),
            accent: acc,
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.11, 0.11, 0.118, 0.94],
            is_glass_shader: false,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::Glass => ThemePalette {
            surface_bg: Rgba::from_u8(0x14, 0x14, 0x16, 210),
            card_bg: Rgba::from_u8(255, 255, 255, 26),
            chip_bg: Rgba::from_u8(255, 255, 255, 34),
            chip_hover: Rgba::from_u8(255, 255, 255, 56),
            rim_stroke: Rgba::from_u8(255, 255, 255, 84),
            text_primary: Rgba::rgb(255, 255, 255),
            text_secondary: Rgba::from_u8(255, 255, 255, if higher_contrast { 238 } else { 210 }),
            text_muted: Rgba::from_u8(255, 255, 255, if higher_contrast { 195 } else { 155 }),
            accent: acc,
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.04, 0.045, 0.06, 0.34],
            is_glass_shader: true,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::Acrylic => ThemePalette {
            surface_bg: Rgba::from_u8(0x12, 0x12, 0x14, 198),
            card_bg: Rgba::from_u8(255, 255, 255, 22),
            chip_bg: Rgba::from_u8(255, 255, 255, 28),
            chip_hover: Rgba::from_u8(255, 255, 255, 48),
            rim_stroke: Rgba::from_u8(255, 255, 255, 46),
            text_primary: Rgba::rgb(248, 248, 250),
            text_secondary: Rgba::rgb(212, 210, 216),
            text_muted: Rgba::rgb(156, 154, 162),
            accent: acc,
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.071, 0.071, 0.078, 0.62],
            is_glass_shader: true,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::White | SurfaceLook::PureWhite => ThemePalette {
            surface_bg: if surface == SurfaceLook::PureWhite { Rgba::rgb(255, 255, 255) } else { Rgba::rgb(245, 245, 247) },
            card_bg: Rgba::rgb(233, 233, 238),
            chip_bg: Rgba::from_u8(18, 18, 24, 18),
            chip_hover: Rgba::from_u8(18, 18, 24, 34),
            rim_stroke: Rgba::from_u8(18, 18, 24, 34),
            text_primary: Rgba::rgb(20, 20, 24),
            text_secondary: Rgba::rgb(68, 68, 78),
            text_muted: Rgba::rgb(112, 112, 124),
            accent: acc,
            on_accent: contrast_on_accent(acc),
            accent_text: darken_for_light_bg(acc),
            shader_tint: [0.96, 0.96, 0.97, 0.94],
            is_glass_shader: false,
            is_candy_glass: false,
            is_light: true,
        },
        SurfaceLook::Rose => ThemePalette {
            surface_bg: Rgba::from_u8(0x3a, 0x17, 0x2b, 250),
            card_bg: Rgba::from_u8(0x4c, 0x21, 0x39, 255),
            chip_bg: Rgba::from_u8(0xe8, 0xb4, 0xa0, 30),
            chip_hover: Rgba::from_u8(0xe8, 0xb4, 0xa0, 52),
            rim_stroke: Rgba::from_u8(0xe8, 0xb4, 0xa0, 110),
            text_primary: Rgba::rgb(255, 242, 244),
            text_secondary: Rgba::rgb(236, 204, 210),
            text_muted: Rgba::rgb(190, 148, 158),
            accent: if accent == AccentKind::Windows { Rgba::hex(0xe8b4a0) } else { acc },
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.227, 0.090, 0.169, 0.95],
            is_glass_shader: false,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::Lavender => ThemePalette {
            surface_bg: Rgba::from_u8(0x27, 0x1d, 0x40, 250),
            card_bg: Rgba::from_u8(0x34, 0x28, 0x52, 255),
            chip_bg: Rgba::from_u8(0xc3, 0xa6, 0xff, 30),
            chip_hover: Rgba::from_u8(0xc3, 0xa6, 0xff, 52),
            rim_stroke: Rgba::from_u8(0xc3, 0xa6, 0xff, 115),
            text_primary: Rgba::rgb(246, 242, 255),
            text_secondary: Rgba::rgb(208, 196, 238),
            text_muted: Rgba::rgb(154, 140, 192),
            accent: if accent == AccentKind::Windows { Rgba::hex(0xc3a6ff) } else { acc },
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.153, 0.114, 0.251, 0.95],
            is_glass_shader: false,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::Peach => ThemePalette {
            surface_bg: Rgba::from_u8(0x3a, 0x22, 0x1c, 250),
            card_bg: Rgba::from_u8(0x4c, 0x2f, 0x27, 255),
            chip_bg: Rgba::from_u8(0xff, 0xc8, 0xa8, 30),
            chip_hover: Rgba::from_u8(0xff, 0xc8, 0xa8, 52),
            rim_stroke: Rgba::from_u8(0xff, 0xc8, 0xa8, 115),
            text_primary: Rgba::rgb(255, 245, 238),
            text_secondary: Rgba::rgb(238, 210, 194),
            text_muted: Rgba::rgb(190, 155, 138),
            accent: if accent == AccentKind::Windows { Rgba::hex(0xffc8a8) } else { acc },
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.227, 0.133, 0.110, 0.95],
            is_glass_shader: false,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::Sakura => ThemePalette {
            surface_bg: Rgba::from_u8(0x2c, 0x15, 0x22, 250),
            card_bg: Rgba::from_u8(0x3d, 0x1f, 0x30, 255),
            chip_bg: Rgba::from_u8(0xff, 0xc4, 0xd2, 30),
            chip_hover: Rgba::from_u8(0xff, 0xc4, 0xd2, 52),
            rim_stroke: Rgba::from_u8(0xff, 0xc4, 0xd2, 118),
            text_primary: Rgba::rgb(255, 243, 247),
            text_secondary: Rgba::rgb(238, 206, 216),
            text_muted: Rgba::rgb(188, 146, 162),
            accent: if accent == AccentKind::Windows { Rgba::hex(0xffc4d2) } else { acc },
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.173, 0.082, 0.133, 0.95],
            is_glass_shader: false,
            is_candy_glass: false,
            is_light: false,
        },
        SurfaceLook::CandyGlass => ThemePalette {
            surface_bg: Rgba::from_u8(0x3a, 0x16, 0x2c, 200),
            card_bg: Rgba::from_u8(255, 210, 235, 34),
            chip_bg: Rgba::from_u8(255, 210, 235, 42),
            chip_hover: Rgba::from_u8(255, 210, 235, 64),
            rim_stroke: Rgba::from_u8(0xff, 0xb7, 0xd5, 160),
            text_primary: Rgba::rgb(255, 246, 251),
            text_secondary: Rgba::rgb(255, 224, 240),
            text_muted: Rgba::rgb(240, 186, 214),
            accent: if accent == AccentKind::Windows { Rgba::hex(0xffb7d5) } else { acc },
            on_accent: contrast_on_accent(acc),
            accent_text: acc,
            shader_tint: [0.227, 0.086, 0.173, 0.56],
            is_glass_shader: true,
            is_candy_glass: true,
            is_light: false,
        },
    };
    p.on_accent = contrast_on_accent(p.accent);
    p.accent_text = if p.is_light { darken_for_light_bg(p.accent) } else { p.accent };
    p
}
