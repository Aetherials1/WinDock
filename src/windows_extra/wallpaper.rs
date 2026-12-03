use crate::core::state::SharedState;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{GUID, HSTRING, PCWSTR, PROPVARIANT};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetDC, ReleaseDC, SetStretchBltMode, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HALFTONE, SRCCOPY,
};
use windows::Win32::Media::MediaFoundation::{
    MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL, MFShutdown, MFStartup,
    MFMediaType_Video, MFVideoFormat_RGB32, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION, MFSTARTUP_NOSOCKET,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows, FindWindowExW, FindWindowW,
    GetSystemMetrics, RegisterClassExW, SendMessageTimeoutW, SetParent, ShowWindow, CS_HREDRAW,
    CS_VREDRAW, SMTO_NORMAL, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, WNDCLASSEXW,
    WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
};

static FOUND_WORKERW: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn enum_workerw_proc(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    let def_cls = HSTRING::from("SHELLDLL_DefView");
    if let Ok(def_view) = FindWindowExW(hwnd, HWND::default(), &def_cls, PCWSTR::null()) {
        if !def_view.is_invalid() {
            let ww_cls = HSTRING::from("WorkerW");
            if let Ok(worker) = FindWindowExW(HWND::default(), hwnd, &ww_cls, PCWSTR::null()) {
                if !worker.is_invalid() {
                    FOUND_WORKERW.store(worker.0 as isize, Ordering::SeqCst);
                    return BOOL(0);
                }
            }
        }
    }
    BOOL(1)
}

/// Finds or creates the Windows `WorkerW` desktop layer positioned directly behind desktop icons
fn acquire_desktop_workerw() -> Option<HWND> {
    unsafe {
        let prog_cls = HSTRING::from("Progman");
        let progman = FindWindowW(&prog_cls, PCWSTR::null()).ok()?;
        let mut res = 0usize;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0x0000_000D),
            LPARAM(1),
            SMTO_NORMAL,
            1000,
            Some(&mut res),
        );
        FOUND_WORKERW.store(0, Ordering::SeqCst);
        let _ = EnumWindows(Some(enum_workerw_proc), LPARAM(0));
        let raw = FOUND_WORKERW.load(Ordering::SeqCst);
        if raw != 0 {
            Some(HWND(raw as _))
        } else {
            Some(progman)
        }
    }
}

unsafe extern "system" fn wp_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Spawns real Windows WorkerW Live Wallpaper player using native Media Foundation (0% CPU when off or maximized!)
pub fn spawn_live_wallpaper_engine(state: SharedState) {
    thread::Builder::new()
        .name("np-live-wallpaper".into())
        .spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let hinst = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(_) => return,
            };
            let cls = HSTRING::from("WinDockLiveWallpaperCls");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wp_wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let mut mf_started = false;
            let mut wp_hwnd: Option<HWND> = None;
            let mut active_path = String::new();
            let mut reader_opt: Option<(
                windows::Win32::Media::MediaFoundation::IMFSourceReader,
                u32,
                u32,
            )> = None;
            let mut work_buf: Vec<u8> = Vec::new();

            loop {
                let (enabled, file_path, paused, hue, sat, bright, contrast) = state
                    .read()
                    .map(|s| {
                        (
                            s.settings.live_wallpaper,
                            s.settings.live_wallpaper_file.trim().to_string(),
                            s.foreground_maximized || s.foreground_fullscreen,
                            s.settings.live_wallpaper_hue,
                            s.settings.live_wallpaper_saturation,
                            s.settings.live_wallpaper_brightness,
                            s.settings.live_wallpaper_contrast,
                        )
                    })
                    .unwrap_or((false, String::new(), true, 0.0, 100.0, 0.0, 100.0));

                if !enabled || file_path.is_empty() || !Path::new(&file_path).exists() {
                    if reader_opt.is_some() {
                        reader_opt = None;
                        active_path.clear();
                    }
                    if let Some(h) = wp_hwnd.take() {
                        let _ = ShowWindow(h, SW_HIDE);
                        let _ = DestroyWindow(h);
                    }
                    if mf_started {
                        let _ = MFShutdown();
                        mf_started = false;
                    }
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }

                if paused {
                    thread::sleep(Duration::from_millis(250));
                    continue;
                }

                // Lazily initialize Media Foundation + WorkerW child HWND + SourceReader
                if !mf_started {
                    if MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).is_err() {
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                    mf_started = true;
                }

                if wp_hwnd.is_none() {
                    let sw = GetSystemMetrics(SM_CXSCREEN).max(1);
                    let sh = GetSystemMetrics(SM_CYSCREEN).max(1);
                    let title = HSTRING::from("WinDock Wallpaper");
                    let parent = acquire_desktop_workerw();
                    if let Ok(h) = CreateWindowExW(
                        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                        &cls,
                        &title,
                        if parent.is_some() { WS_CHILD | WS_VISIBLE } else { WS_POPUP },
                        0,
                        0,
                        sw,
                        sh,
                        parent.unwrap_or_default(),
                        None,
                        hinst,
                        None,
                    ) {
                        if let Some(p) = parent {
                            let _ = SetParent(h, p);
                        }
                        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                        wp_hwnd = Some(h);
                    }
                }

                if active_path != file_path || reader_opt.is_none() {
                    reader_opt = open_mf_video_reader(&file_path);
                    active_path = file_path.clone();
                    if reader_opt.is_none() {
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                }

                let t0 = Instant::now();
                if let (Some(hwnd), Some((ref reader, vw, vh))) = (wp_hwnd, reader_opt.as_ref()) {
                    let mut flags = 0u32;
                    let mut sample = None;
                    let hr = reader.ReadSample(
                        MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                        0,
                        None,
                        Some(&mut flags),
                        None,
                        Some(&mut sample),
                    );
                    if hr.is_ok() {
                        if (flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32)) != 0 {
                            let zero = PROPVARIANT::from(0i64);
                            let _ = reader.SetCurrentPosition(&GUID::zeroed(), &zero);
                        } else if let Some(s) = sample {
                            if let Ok(buf) = s.ConvertToContiguousBuffer() {
                                let mut ptr: *mut u8 = std::ptr::null_mut();
                                let mut cur_len = 0u32;
                                if buf.Lock(&mut ptr, None, Some(&mut cur_len)).is_ok() && !ptr.is_null() {
                                    let expected = (*vw as usize) * (*vh as usize) * 4;
                                    if (cur_len as usize) >= expected && expected > 0 {
                                        let src = std::slice::from_raw_parts(ptr, expected);
                                        let need_color = hue.abs() > 0.5
                                            || (sat - 100.0).abs() > 0.5
                                            || bright.abs() > 0.5
                                            || (contrast - 100.0).abs() > 0.5;
                                        let draw_ptr = if need_color {
                                            work_buf.resize(expected, 0);
                                            apply_color_grade(
                                                src,
                                                &mut work_buf,
                                                hue,
                                                sat / 100.0,
                                                bright * 2.55,
                                                contrast / 100.0,
                                            );
                                            work_buf.as_ptr()
                                        } else {
                                            src.as_ptr()
                                        };
                                        let sw = GetSystemMetrics(SM_CXSCREEN).max(1);
                                        let sh = GetSystemMetrics(SM_CYSCREEN).max(1);
                                        let hdc = GetDC(hwnd);
                                        if !hdc.is_invalid() {
                                            SetStretchBltMode(hdc, HALFTONE);
                                            let bi = BITMAPINFO {
                                                bmiHeader: BITMAPINFOHEADER {
                                                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                                                    biWidth: *vw as i32,
                                                    biHeight: -(*vh as i32),
                                                    biPlanes: 1,
                                                    biBitCount: 32,
                                                    biCompression: BI_RGB.0,
                                                    ..Default::default()
                                                },
                                                ..Default::default()
                                            };
                                            let _ = StretchDIBits(
                                                hdc,
                                                0,
                                                0,
                                                sw,
                                                sh,
                                                0,
                                                0,
                                                *vw as i32,
                                                *vh as i32,
                                                Some(draw_ptr as _),
                                                &bi,
                                                DIB_RGB_COLORS,
                                                SRCCOPY,
                                            );
                                            ReleaseDC(hwnd, hdc);
                                        }
                                    }
                                    let _ = buf.Unlock();
                                }
                            }
                        }
                    } else {
                        reader_opt = None;
                    }
                }

                // Target smooth ~30fps video cadence to stay ultra-lightweight
                let elapsed = t0.elapsed();
                if elapsed < Duration::from_millis(33) {
                    thread::sleep(Duration::from_millis(33) - elapsed);
                }
            }
        })
        .ok();
}

unsafe fn open_mf_video_reader(
    path: &str,
) -> Option<(windows::Win32::Media::MediaFoundation::IMFSourceReader, u32, u32)> {
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 1).ok()?;
    let attrs = attrs?;
    attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).ok()?;

    let url = HSTRING::from(path);
    let reader = MFCreateSourceReaderFromURL(&url, Some(&attrs)).ok()?;

    let mt = MFCreateMediaType().ok()?;
    mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
    mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).ok()?;
    reader
        .SetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, None, &mt)
        .ok()?;

    let cur_mt = reader
        .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
        .ok()?;
    let packed = cur_mt.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
    let w = (packed >> 32) as u32;
    let h = (packed & 0xFFFF_FFFF) as u32;
    if w == 0 || h == 0 {
        return None;
    }
    Some((reader, w, h))
}

/// Applies real Hue rotation + Saturation + Brightness + Contrast on BGRA32 video frames
fn apply_color_grade(src: &[u8], dst: &mut [u8], hue_deg: f32, sat: f32, bright: f32, contrast: f32) {
    let rad = hue_deg.to_radians();
    let cos_h = rad.cos();
    let sin_h = rad.sin();
    // Standard luminance-preserving hue rotation matrix
    let m00 = 0.213 + cos_h * 0.787 - sin_h * 0.213;
    let m01 = 0.715 - cos_h * 0.715 - sin_h * 0.715;
    let m02 = 0.072 - cos_h * 0.072 + sin_h * 0.928;
    let m10 = 0.213 - cos_h * 0.213 + sin_h * 0.143;
    let m11 = 0.715 + cos_h * 0.285 + sin_h * 0.140;
    let m12 = 0.072 - cos_h * 0.072 - sin_h * 0.283;
    let m20 = 0.213 - cos_h * 0.213 - sin_h * 0.787;
    let m21 = 0.715 - cos_h * 0.715 + sin_h * 0.715;
    let m22 = 0.072 + cos_h * 0.928 + sin_h * 0.072;

    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let mut r = s[2] as f32;
        let mut g = s[1] as f32;
        let mut b = s[0] as f32;

        // Hue
        let nr = r * m00 + g * m01 + b * m02;
        let ng = r * m10 + g * m11 + b * m12;
        let nb = r * m20 + g * m21 + b * m22;
        // Saturation
        let luma = nr * 0.2126 + ng * 0.7152 + nb * 0.0722;
        r = luma + (nr - luma) * sat;
        g = luma + (ng - luma) * sat;
        b = luma + (nb - luma) * sat;
        // Contrast + Brightness
        r = (r - 128.0) * contrast + 128.0 + bright;
        g = (g - 128.0) * contrast + 128.0 + bright;
        b = (b - 128.0) * contrast + 128.0 + bright;

        d[0] = b.clamp(0.0, 255.0) as u8;
        d[1] = g.clamp(0.0, 255.0) as u8;
        d[2] = r.clamp(0.0, 255.0) as u8;
        d[3] = 255;
    }
}
