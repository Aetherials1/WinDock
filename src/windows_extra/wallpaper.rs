use crate::core::state::{HudKind, SharedState};
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PROPVARIANT};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetDC, InvalidateRect, ReleaseDC, SetStretchBltMode, StretchDIBits, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HALFTONE, SRCCOPY,
};
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL, MFShutdown,
    MFStartup, MFMediaType_Video, MFVideoFormat_RGB32, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE,
    MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION, MFSTARTUP_NOSOCKET,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
    FindWindowW, GetSystemMetrics, LoadCursorW, PeekMessageW, RegisterClassExW,
    SendMessageTimeoutW, SetCursor, SetLayeredWindowAttributes, SetParent, SetWindowPos,
    ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, IDC_ARROW, LWA_ALPHA, MSG, PM_REMOVE,
    SMTO_NORMAL, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_ERASEBKGND, WM_SETCURSOR, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_VISIBLE,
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

#[derive(Clone, Copy)]
enum DesktopHost {
    ClassicWorkerW { workerw: HWND, progman: HWND },
    RaisedProgman { progman: HWND, def_view: HWND },
}

/// Finds or creates the Windows desktop host layer behind desktop icons
/// (supports both classic Windows 10/11 WorkerW AND Windows 11 24H2/26300 raised Progman!).
fn acquire_desktop_host() -> Option<DesktopHost> {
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
            return Some(DesktopHost::ClassicWorkerW {
                workerw: HWND(raw as _),
                progman,
            });
        }
        let def_cls = HSTRING::from("SHELLDLL_DefView");
        if let Ok(def_view) = FindWindowExW(progman, HWND::default(), &def_cls, PCWSTR::null()) {
            if !def_view.is_invalid() {
                return Some(DesktopHost::RaisedProgman { progman, def_view });
            }
        }
        Some(DesktopHost::ClassicWorkerW {
            workerw: progman,
            progman,
        })
    }
}

unsafe extern "system" fn wp_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => {
            if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                SetCursor(cur);
            }
            LRESULT(1)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn pump_wp_messages() {
    let mut msg = MSG::default();
    while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

/// Spawns real Windows WorkerW/Progman Live Wallpaper player using native Media Foundation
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
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let mut mf_started = false;
            let mut wp_hwnd: Option<HWND> = None;
            let mut host_progman: Option<HWND> = None;
            let mut active_path = String::new();
            let mut drew_first_frame = false;
            let mut reader_opt: Option<(
                windows::Win32::Media::MediaFoundation::IMFSourceReader,
                u32,
                u32,
                i32,
            )> = None;
            let mut tight_buf: Vec<u8> = Vec::new();
            let mut work_buf: Vec<u8> = Vec::new();

            loop {
                pump_wp_messages();

                let (enabled, file_path, paused, hue, sat, bright, contrast) = state
                    .read()
                    .map(|s| {
                        (
                            s.settings.live_wallpaper,
                            s.settings.live_wallpaper_file.trim().to_string(),
                            s.foreground_fullscreen,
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
                    drew_first_frame = false;
                    if let Some(h) = wp_hwnd.take() {
                        let _ = ShowWindow(h, SW_HIDE);
                        let _ = DestroyWindow(h);
                        if let Some(pm) = host_progman.take() {
                            let _ = InvalidateRect(pm, None, true);
                        }
                    }
                    if mf_started {
                        let _ = MFShutdown();
                        mf_started = false;
                    }
                    thread::sleep(Duration::from_millis(450));
                    continue;
                }

                if paused && drew_first_frame {
                    thread::sleep(Duration::from_millis(250));
                    continue;
                }

                if !mf_started {
                    if MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).is_err() {
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                    mf_started = true;
                }

                // Open and validate the Media Foundation video stream BEFORE creating any desktop window
                if active_path != file_path || reader_opt.is_none() {
                    reader_opt = open_mf_video_reader(&file_path);
                    active_path = file_path.clone();
                    drew_first_frame = false;
                    if reader_opt.is_none() {
                        if let Some(h) = wp_hwnd.take() {
                            let _ = DestroyWindow(h);
                            if let Some(pm) = host_progman.take() {
                                let _ = InvalidateRect(pm, None, true);
                            }
                        }
                        if let Ok(mut st) = state.write() {
                            st.settings.live_wallpaper = false;
                            st.settings.save();
                            st.push_hud(
                                HudKind::Notification,
                                "Wallpaper video error",
                                "Unsupported video format or codec",
                                None,
                                Some(crate::core::theme::COLOR_RED),
                                2800,
                            );
                        }
                        thread::sleep(Duration::from_millis(800));
                        continue;
                    }
                }

                if wp_hwnd.is_none() {
                    let sw = GetSystemMetrics(SM_CXSCREEN).max(1);
                    let sh = GetSystemMetrics(SM_CYSCREEN).max(1);
                    let title = HSTRING::from("WinDock Wallpaper");
                    if let Some(host) = acquire_desktop_host() {
                        match host {
                            DesktopHost::RaisedProgman { progman, def_view } => {
                                if let Ok(h) = CreateWindowExW(
                                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                                    &cls,
                                    &title,
                                    WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                                    0,
                                    0,
                                    sw,
                                    sh,
                                    progman,
                                    None,
                                    hinst,
                                    None,
                                ) {
                                    let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
                                    let _ = SetParent(h, progman);
                                    let _ = SetWindowPos(
                                        h,
                                        def_view,
                                        0,
                                        0,
                                        sw,
                                        sh,
                                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                    );
                                    wp_hwnd = Some(h);
                                    host_progman = Some(progman);
                                }
                            }
                            DesktopHost::ClassicWorkerW { workerw, progman } => {
                                if let Ok(h) = CreateWindowExW(
                                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                                    &cls,
                                    &title,
                                    WS_CHILD | WS_VISIBLE,
                                    0,
                                    0,
                                    sw,
                                    sh,
                                    workerw,
                                    None,
                                    hinst,
                                    None,
                                ) {
                                    let _ = SetParent(h, workerw);
                                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                                    wp_hwnd = Some(h);
                                    host_progman = Some(progman);
                                }
                            }
                        }
                    }
                }

                let t0 = Instant::now();
                if let (Some(hwnd), Some((ref reader, vw, vh, stride))) = (wp_hwnd, reader_opt.as_ref()) {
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
                            if let Ok(buf) = s.GetBufferByIndex(0) {
                                let expected = (*vw as usize) * (*vh as usize) * 4;
                                if expected > 0 {
                                    tight_buf.resize(expected, 0);
                                    let copied = copy_mf_buffer_tight(
                                        &buf,
                                        *vw as usize,
                                        *vh as usize,
                                        *stride,
                                        &mut tight_buf,
                                    );
                                    if copied {
                                        let need_color = hue.abs() > 0.5
                                            || (sat - 100.0).abs() > 0.5
                                            || bright.abs() > 0.5
                                            || (contrast - 100.0).abs() > 0.5;
                                        let draw_ptr = if need_color {
                                            work_buf.resize(expected, 0);
                                            apply_color_grade(
                                                &tight_buf,
                                                &mut work_buf,
                                                hue,
                                                sat / 100.0,
                                                bright * 2.55,
                                                contrast / 100.0,
                                            );
                                            work_buf.as_ptr()
                                        } else {
                                            tight_buf.as_ptr()
                                        };
                                        let sw = GetSystemMetrics(SM_CXSCREEN).max(1);
                                        let sh = GetSystemMetrics(SM_CYSCREEN).max(1);
                                        let (sx, sy, crop_w, crop_h) = compute_cover_crop(*vw, *vh, sw, sh);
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
                                                sx,
                                                sy,
                                                crop_w,
                                                crop_h,
                                                Some(draw_ptr as _),
                                                &bi,
                                                DIB_RGB_COLORS,
                                                SRCCOPY,
                                            );
                                            ReleaseDC(hwnd, hdc);
                                            drew_first_frame = true;
                                        }
                                    }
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

unsafe fn copy_mf_buffer_tight(
    buf: &windows::Win32::Media::MediaFoundation::IMFMediaBuffer,
    w: usize,
    h: usize,
    default_stride: i32,
    dst: &mut [u8],
) -> bool {
    let row_bytes = w * 4;
    if dst.len() < row_bytes * h {
        return false;
    }
    if let Ok(buf2d) = buf.cast::<IMF2DBuffer>() {
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut pitch = 0i32;
        if buf2d.Lock2D(&mut ptr, &mut pitch).is_ok() && !ptr.is_null() {
            let abs_pitch = pitch.unsigned_abs() as usize;
            if abs_pitch >= row_bytes {
                for y in 0..h {
                    let src_row = if pitch >= 0 {
                        std::slice::from_raw_parts(ptr.add(y * abs_pitch), row_bytes)
                    } else {
                        std::slice::from_raw_parts(ptr.add((h - 1 - y) * abs_pitch), row_bytes)
                    };
                    dst[y * row_bytes..(y + 1) * row_bytes].copy_from_slice(src_row);
                }
                let _ = buf2d.Unlock2D();
                return true;
            }
            let _ = buf2d.Unlock2D();
        }
    }
    let mut ptr: *mut u8 = std::ptr::null_mut();
    let mut cur_len = 0u32;
    if buf.Lock(&mut ptr, None, Some(&mut cur_len)).is_ok() && !ptr.is_null() {
        let step = (default_stride.unsigned_abs() as usize).max(row_bytes);
        let needed = step * h;
        let ok = if (cur_len as usize) >= needed {
            for y in 0..h {
                let src_y = if default_stride >= 0 { y } else { h - 1 - y };
                let src_row = std::slice::from_raw_parts(ptr.add(src_y * step), row_bytes);
                dst[y * row_bytes..(y + 1) * row_bytes].copy_from_slice(src_row);
            }
            true
        } else if (cur_len as usize) >= row_bytes * h {
            let src_all = std::slice::from_raw_parts(ptr, row_bytes * h);
            dst[..row_bytes * h].copy_from_slice(src_all);
            true
        } else {
            false
        };
        let _ = buf.Unlock();
        return ok;
    }
    false
}

fn compute_cover_crop(vw: u32, vh: u32, sw: i32, sh: i32) -> (i32, i32, i32, i32) {
    let vwf = vw as f32;
    let vhf = vh as f32;
    let scr_ar = (sw.max(1) as f32) / (sh.max(1) as f32);
    let vid_ar = vwf / vhf.max(1.0);
    if (vid_ar - scr_ar).abs() < 0.01 {
        (0, 0, vw as i32, vh as i32)
    } else if vid_ar > scr_ar {
        let cw = (vhf * scr_ar).round().clamp(1.0, vwf) as i32;
        let sx = ((vw as i32 - cw) / 2).max(0);
        (sx, 0, cw, vh as i32)
    } else {
        let ch = (vwf / scr_ar).round().clamp(1.0, vhf) as i32;
        let sy = ((vh as i32 - ch) / 2).max(0);
        (0, sy, vw as i32, ch)
    }
}

unsafe fn open_mf_video_reader(
    path: &str,
) -> Option<(windows::Win32::Media::MediaFoundation::IMFSourceReader, u32, u32, i32)> {
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 2).ok()?;
    let attrs = attrs?;
    attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).ok()?;
    let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);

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
    let stride = cur_mt
        .GetUINT32(&MF_MT_DEFAULT_STRIDE)
        .map(|s| s as i32)
        .unwrap_or((w * 4) as i32);
    Some((reader, w, h, stride))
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
