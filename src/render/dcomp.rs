use std::collections::HashMap;
use std::path::Path;
use windows::core::{Interface, Result, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINE_JOIN_ROUND, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11RenderTargetView, ID3D11Texture2D,
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_CREATE_FACTORY_FLAGS, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{AddFontResourceExW, FR_PRIVATE};

/// Shared GPU graphics context (one D3D11/D2D1/DWrite/DComp device shared across all windows -> tiny RAM!)
pub struct GpuCore {
    pub d3d_device: ID3D11Device,
    pub d3d_ctx: ID3D11DeviceContext,
    pub dxgi_factory: IDXGIFactory2,
    pub d2d_factory: ID2D1Factory1,
    pub d2d_device: ID2D1Device,
    pub dcomp_device: IDCompositionDevice,
    pub dwrite: IDWriteFactory,
    pub round_stroke: ID2D1StrokeStyle,
}

impl GpuCore {
    pub fn new() -> Result<Self> {
        Self::new_with_software(false)
    }

    pub fn new_with_software(force_warp: bool) -> Result<Self> {
        unsafe {
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let levels = [D3D_FEATURE_LEVEL_11_0];
            let mut d3d_device = None;
            let mut d3d_ctx = None;

            let hr = if force_warp {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    None,
                    flags,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_device),
                    None,
                    Some(&mut d3d_ctx),
                )
            } else {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    None,
                    flags,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_device),
                    None,
                    Some(&mut d3d_ctx),
                )
            };
            if hr.is_err() {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    None,
                    flags,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_device),
                    None,
                    Some(&mut d3d_ctx),
                )?;
            }

            let d3d_device = d3d_device.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            let d3d_ctx = d3d_ctx.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            let dxgi_device: IDXGIDevice = d3d_device.cast()?;
            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;

            load_bundled_fonts();

            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d_device = d2d_factory.CreateDevice(&dxgi_device)?;
            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 4.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
            };
            let round_stroke = windows::Win32::Graphics::Direct2D::ID2D1Factory::CreateStrokeStyle(
                &d2d_factory,
                &stroke_props,
                None,
            )?;

            Ok(Self {
                d3d_device,
                d3d_ctx,
                dxgi_factory,
                d2d_factory,
                d2d_device,
                dcomp_device,
                dwrite,
                round_stroke,
            })
        }
    }

    pub fn measure_text_height(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        max_w: f32,
    ) -> f32 {
        if text.is_empty() || max_w <= 4.0 {
            return 0.0;
        }
        unsafe {
            let wide = HSTRING::from(text);
            let Ok(layout) = self
                .dwrite
                .CreateTextLayout(wide.as_wide(), fmt, max_w.max(10.0), 400.0)
            else {
                return 18.0;
            };
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_ok() {
                m.height.ceil()
            } else {
                18.0
            }
        }
    }

    pub fn measure_text_width(&self, text: &str, fmt: &IDWriteTextFormat) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        unsafe {
            let wide = HSTRING::from(text);
            let Ok(layout) = self
                .dwrite
                .CreateTextLayout(wide.as_wide(), fmt, 4096.0, 128.0)
            else {
                return text.chars().count() as f32 * 7.0;
            };
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_ok() {
                m.widthIncludingTrailingWhitespace
            } else {
                text.chars().count() as f32 * 7.0
            }
        }
    }
}

const EMBEDDED_FONTS: &[(&str, &[u8])] = &[
    ("Geist-Regular.ttf", include_bytes!("../../assets/fonts/Geist-Regular.ttf")),
    ("Geist-Medium.ttf", include_bytes!("../../assets/fonts/Geist-Medium.ttf")),
    ("Geist-SemiBold.ttf", include_bytes!("../../assets/fonts/Geist-SemiBold.ttf")),
    ("Geist-Bold.ttf", include_bytes!("../../assets/fonts/Geist-Bold.ttf")),
    ("GeistMono-Regular.ttf", include_bytes!("../../assets/fonts/GeistMono-Regular.ttf")),
    ("GeistMono-Medium.ttf", include_bytes!("../../assets/fonts/GeistMono-Medium.ttf")),
    ("GeistPixel-Square.ttf", include_bytes!("../../assets/fonts/GeistPixel-Square.ttf")),
];

fn load_bundled_fonts() {
    // 1. Materialize embedded core fonts once to `%LOCALAPPDATA%\WinDock\fonts\` so single-file portable
    //    `windock.exe` renders crisp Geist / GeistMono / GeistPixel on any Windows PC with zero zip files!
    let cache_dir = crate::core::config::Settings::data_dir().join("fonts");
    let _ = std::fs::create_dir_all(&cache_dir);
    for &(name, bytes) in EMBEDDED_FONTS {
        let dest = cache_dir.join(name);
        let needs_write = std::fs::metadata(&dest)
            .map(|m| m.len() != bytes.len() as u64)
            .unwrap_or(true);
        if needs_write {
            let _ = std::fs::write(&dest, bytes);
        }
        let wide = HSTRING::from(dest.as_os_str());
        unsafe {
            let _ = AddFontResourceExW(&wide, FR_PRIVATE, None);
        }
    }

    // 2. Also load any optional extra fonts (Inter, Manrope, Nunito, Quicksand, Roboto) if `assets/fonts` sits beside the exe
    let candidates = [
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("assets").join("fonts"))),
        std::env::current_dir().ok().map(|d| d.join("assets").join("fonts")),
    ];
    for dir in candidates.into_iter().flatten() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path();
                if let Some(ext) = p.extension().and_then(|x| x.to_str()) {
                    if ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf") {
                        let wide = HSTRING::from(p.as_os_str());
                        unsafe {
                            let _ = AddFontResourceExW(&wide, FR_PRIVATE, None);
                        }
                    }
                }
            }
            break;
        }
    }
}

/// Per-window DirectComposition + Direct3D11 + Direct2D premultiplied alpha swap chain
/// (or offscreen D3D11 texture for `--audit-render` visual self-verification!)
pub struct WindowSurface {
    pub width: u32,
    pub height: u32,
    pub dpi_scale: f32,
    pub swap_chain: Option<IDXGISwapChain1>,
    pub offscreen_tex: Option<ID3D11Texture2D>,
    pub rtv: ID3D11RenderTargetView,
    pub d2d_ctx: ID2D1DeviceContext,
    #[allow(dead_code)]
    pub target_bitmap: ID2D1Bitmap1,
    #[allow(dead_code)]
    pub dcomp_target: Option<IDCompositionTarget>,
    #[allow(dead_code)]
    pub dcomp_visual: Option<IDCompositionVisual>,
    pub brush: ID2D1SolidColorBrush,
    font_cache: HashMap<(String, u32, i32, i32), IDWriteTextFormat>,
    album_cache: Option<(u64, ID2D1Bitmap1)>,
    icon_cache: HashMap<u64, ID2D1Bitmap1>,
    preview_cache: HashMap<u64, ID2D1Bitmap1>,
}

impl WindowSurface {
    pub fn new(gpu: &GpuCore, hwnd: HWND, width: u32, height: u32, dpi_scale: f32) -> Result<Self> {
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width.max(1),
                Height: height.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };

            let swap_chain = gpu
                .dxgi_factory
                .CreateSwapChainForComposition(&gpu.d3d_device, &desc, None)?;

            let dcomp_target = gpu.dcomp_device.CreateTargetForHwnd(hwnd, true)?;
            let dcomp_visual = gpu.dcomp_device.CreateVisual()?;
            dcomp_visual.SetContent(&swap_chain)?;
            dcomp_target.SetRoot(&dcomp_visual)?;
            gpu.dcomp_device.Commit()?;

            let d2d_ctx = gpu.d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let backbuffer: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
            let (rtv, target_bitmap) = bind_texture(gpu, &backbuffer, &d2d_ctx, dpi_scale)?;

            let rt: ID2D1RenderTarget = d2d_ctx.cast()?;
            let brush = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                None,
            )?;

            Ok(Self {
                width: width.max(1),
                height: height.max(1),
                dpi_scale,
                swap_chain: Some(swap_chain),
                offscreen_tex: None,
                rtv,
                d2d_ctx,
                target_bitmap,
                dcomp_target: Some(dcomp_target),
                dcomp_visual: Some(dcomp_visual),
                brush,
                font_cache: HashMap::new(),
                album_cache: None,
                icon_cache: HashMap::new(),
                preview_cache: HashMap::new(),
            })
        }
    }

    /// Creates an offscreen hardware/WARP D3D11 + Direct2D surface for pixel-exact PNG audit snapshots!
    pub fn new_offscreen(gpu: &GpuCore, width: u32, height: u32, dpi_scale: f32) -> Result<Self> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width.max(1),
                Height: height.max(1),
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex = None;
            gpu.d3d_device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex = tex.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;

            let d2d_ctx = gpu.d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let (rtv, target_bitmap) = bind_texture(gpu, &tex, &d2d_ctx, dpi_scale)?;

            let rt: ID2D1RenderTarget = d2d_ctx.cast()?;
            let brush = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                None,
            )?;

            Ok(Self {
                width: width.max(1),
                height: height.max(1),
                dpi_scale,
                swap_chain: None,
                offscreen_tex: Some(tex),
                rtv,
                d2d_ctx,
                target_bitmap,
                dcomp_target: None,
                dcomp_visual: None,
                brush,
                font_cache: HashMap::new(),
                album_cache: None,
                icon_cache: HashMap::new(),
                preview_cache: HashMap::new(),
            })
        }
    }

    /// Reads back the offscreen BGRA texture (un-premultiplied to RGBA) and saves a crisp PNG to disk
    pub fn save_png(&self, gpu: &GpuCore, path: &Path) -> std::io::Result<()> {
        let Some(src) = &self.offscreen_tex else {
            return Err(std::io::Error::new(std::io::ErrorKind::Other, "not offscreen"));
        };
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: self.width,
                Height: self.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging = None;
            gpu.d3d_device
                .CreateTexture2D(&desc, None, Some(&mut staging))
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let staging = staging.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "staging texture missing"))?;
            gpu.d3d_ctx.CopyResource(&staging, src);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            gpu.d3d_ctx
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;

            let mut rgba = vec![0u8; (self.width * self.height * 4) as usize];
            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData as *const u8;
            for y in 0..self.height as usize {
                let row = std::slice::from_raw_parts(base.add(y * pitch), self.width as usize * 4);
                let dst = &mut rgba[y * self.width as usize * 4..(y + 1) * self.width as usize * 4];
                for x in 0..self.width as usize {
                    let b = row[x * 4];
                    let g = row[x * 4 + 1];
                    let r = row[x * 4 + 2];
                    let a = row[x * 4 + 3];
                    // Un-premultiply so PNG looks clean on dark preview background
                    if a > 0 && a < 255 {
                        let af = a as f32 / 255.0;
                        dst[x * 4] = ((r as f32 / af).min(255.0)) as u8;
                        dst[x * 4 + 1] = ((g as f32 / af).min(255.0)) as u8;
                        dst[x * 4 + 2] = ((b as f32 / af).min(255.0)) as u8;
                        dst[x * 4 + 3] = a;
                    } else {
                        dst[x * 4] = r;
                        dst[x * 4 + 1] = g;
                        dst[x * 4 + 2] = b;
                        dst[x * 4 + 3] = a;
                    }
                }
            }
            gpu.d3d_ctx.Unmap(&staging, 0);

            if let Some(p) = path.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            let file = std::fs::File::create(path)?;
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc
                .write_header()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            writer
                .write_image_data(&rgba)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            Ok(())
        }
    }

    pub fn clear_transparent(&self, gpu: &GpuCore) {
        unsafe {
            let clear = [0.0f32, 0.0, 0.0, 0.0];
            gpu.d3d_ctx.ClearRenderTargetView(&self.rtv, &clear);
        }
    }

    #[allow(dead_code)]
    pub fn clear_rgba(&self, gpu: &GpuCore, r: f32, g: f32, b: f32, a: f32) {
        unsafe {
            let clear = [r * a, g * a, b * a, a];
            gpu.d3d_ctx.ClearRenderTargetView(&self.rtv, &clear);
        }
    }

    pub fn present(&self, vsync: bool) {
        if let Some(sc) = &self.swap_chain {
            unsafe {
                let _ = sc.Present(
                    if vsync { 1 } else { 0 },
                    windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0),
                );
            }
        }
    }

    pub fn set_color(&self, c: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&c);
        }
        &self.brush
    }

    /// Cached RGBA -> BGRA premultiplied D2D1 bitmap upload for real album cover art!
    pub fn get_or_upload_album_bitmap(
        &mut self,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Option<ID2D1Bitmap1> {
        if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
            return None;
        }
        // Fast content hash
        let mut key: u64 = ((w as u64) << 32) ^ (h as u64);
        for chunk in rgba.chunks(197).take(64) {
            key = key.wrapping_mul(1099511628211).wrapping_add(chunk[0] as u64);
        }
        if let Some((k, ref bmp)) = self.album_cache {
            if k == key {
                return Some(bmp.clone());
            }
        }
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            let r = rgba[i * 4] as u32;
            let g = rgba[i * 4 + 1] as u32;
            let b = rgba[i * 4 + 2] as u32;
            let a = rgba[i * 4 + 3] as u32;
            bgra[i * 4] = ((b * a) / 255) as u8;
            bgra[i * 4 + 1] = ((g * a) / 255) as u8;
            bgra[i * 4 + 2] = ((r * a) / 255) as u8;
            bgra[i * 4 + 3] = a as u8;
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = self
                .d2d_ctx
                .CreateBitmap(
                    D2D_SIZE_U { width: w, height: h },
                    Some(bgra.as_ptr() as *const _),
                    w * 4,
                    &props,
                )
                .ok()?;
            self.album_cache = Some((key, bmp.clone()));
            Some(bmp)
        }
    }

    /// O(1) pointer-keyed GPU bitmap cache for `Arc<(u32, u32, Vec<u8>)>` icons (ZERO per-frame pixel hashing!)
    pub fn get_or_upload_arc_icon(
        &mut self,
        icon: &std::sync::Arc<(u32, u32, Vec<u8>)>,
    ) -> Option<ID2D1Bitmap1> {
        let key = (std::sync::Arc::as_ptr(icon) as usize as u64) | (1u64 << 63);
        if let Some(bmp) = self.icon_cache.get(&key) {
            return Some(bmp.clone());
        }
        let (w, h, ref rgba) = **icon;
        if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
            return None;
        }
        let bmp = self.upload_rgba_bitmap(w, h, rgba)?;
        if self.icon_cache.len() > 192 {
            self.icon_cache.clear();
        }
        self.icon_cache.insert(key, bmp.clone());
        Some(bmp)
    }

    fn upload_rgba_bitmap(&self, w: u32, h: u32, rgba: &[u8]) -> Option<ID2D1Bitmap1> {
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            let r = rgba[i * 4] as u32;
            let g = rgba[i * 4 + 1] as u32;
            let b = rgba[i * 4 + 2] as u32;
            let a = rgba[i * 4 + 3] as u32;
            bgra[i * 4] = ((b * a) / 255) as u8;
            bgra[i * 4 + 1] = ((g * a) / 255) as u8;
            bgra[i * 4 + 2] = ((r * a) / 255) as u8;
            bgra[i * 4 + 3] = a as u8;
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            self.d2d_ctx
                .CreateBitmap(
                    D2D_SIZE_U { width: w, height: h },
                    Some(bgra.as_ptr() as *const _),
                    w * 4,
                    &props,
                )
                .ok()
        }
    }

    /// Multi-entry GPU bitmap cache for real Windows notification & app icons!
    pub fn get_or_upload_icon_bitmap(
        &mut self,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Option<ID2D1Bitmap1> {
        if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
            return None;
        }
        let mut key: u64 = ((w as u64) << 32) ^ (h as u64) ^ (rgba.len() as u64);
        for chunk in rgba.chunks(43).take(64) {
            key = key.wrapping_mul(1099511628211).wrapping_add(chunk[0] as u64);
        }
        key &= !(1u64 << 63);
        if let Some(bmp) = self.icon_cache.get(&key) {
            return Some(bmp.clone());
        }
        let bmp = self.upload_rgba_bitmap(w, h, rgba)?;
        if self.icon_cache.len() > 192 {
            self.icon_cache.clear();
        }
        self.icon_cache.insert(key, bmp.clone());
        Some(bmp)
    }

    /// Dedicated GPU bitmap cache for live Alt+Tab window preview thumbnails!
    pub fn get_or_upload_preview_bitmap(
        &mut self,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Option<ID2D1Bitmap1> {
        if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
            return None;
        }
        let mut key: u64 = ((w as u64) << 32) ^ (h as u64) ^ (rgba.len() as u64);
        let step = (rgba.len() / 64).max(16);
        for chunk in rgba.chunks(step).take(64) {
            key = key
                .wrapping_mul(1099511628211)
                .wrapping_add(chunk[0] as u64)
                .wrapping_add((chunk.get(1).copied().unwrap_or(0) as u64) << 8)
                .wrapping_add((chunk.get(2).copied().unwrap_or(0) as u64) << 16);
        }
        if let Some(bmp) = self.preview_cache.get(&key) {
            return Some(bmp.clone());
        }
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            let r = rgba[i * 4];
            let g = rgba[i * 4 + 1];
            let b = rgba[i * 4 + 2];
            let a = rgba[i * 4 + 3];
            bgra[i * 4] = b;
            bgra[i * 4 + 1] = g;
            bgra[i * 4 + 2] = r;
            bgra[i * 4 + 3] = a;
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = self
                .d2d_ctx
                .CreateBitmap(
                    D2D_SIZE_U { width: w, height: h },
                    Some(bgra.as_ptr() as *const _),
                    w * 4,
                    &props,
                )
                .ok()?;
            if self.preview_cache.len() > 16 {
                self.preview_cache.clear();
            }
            self.preview_cache.insert(key, bmp.clone());
            Some(bmp)
        }
    }

    pub fn text_format(
        &mut self,
        gpu: &GpuCore,
        family: &str,
        size_px: f32,
        weight: i32,
        align: DWRITE_TEXT_ALIGNMENT,
        v_center: bool,
    ) -> &IDWriteTextFormat {
        self.text_format_ex(gpu, family, size_px, weight, align, v_center, false)
    }

    pub fn text_format_ex(
        &mut self,
        gpu: &GpuCore,
        family: &str,
        size_px: f32,
        weight: i32,
        align: DWRITE_TEXT_ALIGNMENT,
        v_center: bool,
        wrap: bool,
    ) -> &IDWriteTextFormat {
        let flags = align.0 * 4 + if v_center { 2 } else { 0 } + if wrap { 1 } else { 0 };
        let key = (
            family.to_string(),
            (size_px * 10.0).round() as u32,
            weight,
            flags,
        );
        self.font_cache.entry(key).or_insert_with(|| unsafe {
            let fam = HSTRING::from(family);
            let loc = HSTRING::from("en-US");
            let fmt = gpu
                .dwrite
                .CreateTextFormat(
                    &fam,
                    None,
                    DWRITE_FONT_WEIGHT(weight),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_px,
                    &loc,
                )
                .unwrap_or_else(|_| {
                    let fallback = HSTRING::from("Segoe UI");
                    gpu.dwrite
                        .CreateTextFormat(
                            &fallback,
                            None,
                            DWRITE_FONT_WEIGHT(weight),
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            size_px,
                            &loc,
                        )
                        .unwrap_or_else(|_| {
                            let empty = HSTRING::from("");
                            gpu.dwrite
                                .CreateTextFormat(
                                    &empty,
                                    None,
                                    DWRITE_FONT_WEIGHT(400),
                                    DWRITE_FONT_STYLE_NORMAL,
                                    DWRITE_FONT_STRETCH_NORMAL,
                                    size_px.max(6.0),
                                    &loc,
                                )
                                .expect("DirectWrite default text format")
                        })
                });
            let _ = fmt.SetTextAlignment(align);
            let _ = fmt.SetParagraphAlignment(if v_center {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            });
            if wrap {
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            } else {
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Ok(ellipsis) = gpu.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trim, &ellipsis);
                }
            }
            fmt
        })
    }

    #[allow(dead_code)]
    pub fn text_format_left(
        &mut self,
        gpu: &GpuCore,
        family: &str,
        size_px: f32,
        weight: i32,
    ) -> &IDWriteTextFormat {
        self.text_format(gpu, family, size_px, weight, DWRITE_TEXT_ALIGNMENT_LEADING, true)
    }
}

unsafe fn bind_texture(
    gpu: &GpuCore,
    texture: &ID3D11Texture2D,
    d2d_ctx: &ID2D1DeviceContext,
    dpi_scale: f32,
) -> Result<(ID3D11RenderTargetView, ID2D1Bitmap1)> {
    let mut rtv = None;
    gpu.d3d_device.CreateRenderTargetView(texture, None, Some(&mut rtv))?;
    let rtv = rtv.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;

    let dxgi_surface: IDXGISurface = texture.cast()?;
    let bmp_props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0 * dpi_scale,
        dpiY: 96.0 * dpi_scale,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    let target_bitmap = d2d_ctx.CreateBitmapFromDxgiSurface(&dxgi_surface, Some(&bmp_props))?;
    d2d_ctx.SetTarget(&target_bitmap);
    d2d_ctx.SetDpi(96.0 * dpi_scale, 96.0 * dpi_scale);
    Ok((rtv, target_bitmap))
}
