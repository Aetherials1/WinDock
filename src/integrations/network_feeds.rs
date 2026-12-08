use crate::core::state::{CalendarEvent, HudKind, PingStats, SharedState, SiteStatus};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static FEED_FORCE_REFRESH: AtomicBool = AtomicBool::new(false);

/// Wakes the background network feed loop to immediately refresh Weather, Calendar, FX, Sites, Ping & Tickers!
pub fn trigger_feeds_refresh() {
    FEED_FORCE_REFRESH.store(true, Ordering::SeqCst);
}
use windows::core::{PCWSTR, HSTRING};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
};

fn split_safe_http_url(url: &str) -> Option<(bool, String, u16, String)> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return None;
    };
    let (host_port, path) = rest
        .split_once('/')
        .map(|(h, p)| (h, format!("/{}", p)))
        .unwrap_or((rest, "/".into()));
    if host_port.is_empty() || host_port.contains('@') || host_port.contains(' ') {
        return None;
    }
    let (host, port) = if let Some((h, p)) = host_port.rsplit_once(':') {
        if let Ok(pn) = p.parse::<u16>() {
            (h.to_string(), pn)
        } else {
            (host_port.to_string(), if https { 443 } else { 80 })
        }
    } else {
        (host_port.to_string(), if https { 443 } else { 80 })
    };
    if host.is_empty() {
        return None;
    }
    Some((https, host, port, path))
}

/// Zero-dependency native Windows TLS/HTTP GET returning raw bytes via WinHTTP
pub fn http_get_bytes(host: &str, port: u16, path: &str, https: bool) -> Option<Vec<u8>> {
    if host.is_empty() || host.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    unsafe {
        let ua = HSTRING::from("WinDock/1.0");
        let h_session = WinHttpOpen(
            &ua,
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if h_session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(h_session, 5_000, 6_000, 8_000, 10_000);
        let h_host = HSTRING::from(host);
        let h_conn = WinHttpConnect(h_session, &h_host, port, 0);
        if h_conn.is_null() {
            let _ = WinHttpCloseHandle(h_session);
            return None;
        }
        let verb = HSTRING::from("GET");
        let h_path = HSTRING::from(path);
        let flags = if https { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let h_req = WinHttpOpenRequest(h_conn, &verb, &h_path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags);
        if h_req.is_null() {
            let _ = WinHttpCloseHandle(h_conn);
            let _ = WinHttpCloseHandle(h_session);
            return None;
        }
        let hdr = HSTRING::from("Accept-Encoding: identity\r\n");

        let mut body = Vec::new();
        if WinHttpSendRequest(h_req, Some(hdr.as_wide()), None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(h_req, std::ptr::null_mut()).is_ok()
        {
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
                if body.len() > 512 * 1024 {
                    break;
                }
            }
        }
        let _ = WinHttpCloseHandle(h_req);
        let _ = WinHttpCloseHandle(h_conn);
        let _ = WinHttpCloseHandle(h_session);

        if body.is_empty() {
            None
        } else {
            Some(body)
        }
    }
}

/// Zero-dependency native Windows TLS/HTTP GET via WinHTTP (uses OS root certs, proxy & bounded timeouts!)
pub fn http_get(host: &str, port: u16, path: &str, https: bool) -> Option<String> {
    http_get_bytes(host, port, path, https).and_then(|b| String::from_utf8(b).ok())
}

pub fn http_get_url(url: &str) -> Option<String> {
    let (https, host, port, path) = split_safe_http_url(url)?;
    http_get(&host, port, &path, https)
}

pub fn http_post_json(url: &str, json_body: &str) -> Option<String> {
    let (https, host, port, path) = split_safe_http_url(url)?;
    unsafe {
        let ua = HSTRING::from("WinDock/1.0");
        let h_session = WinHttpOpen(&ua, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if h_session.is_null() { return None; }
        let _ = WinHttpSetTimeouts(h_session, 5_000, 6_000, 8_000, 10_000);
        let h_host = HSTRING::from(host.as_str());
        let h_conn = WinHttpConnect(h_session, &h_host, port, 0);
        if h_conn.is_null() { let _ = WinHttpCloseHandle(h_session); return None; }
        let verb = HSTRING::from("POST");
        let h_path = HSTRING::from(path.as_str());
        let flags = if https { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let h_req = WinHttpOpenRequest(h_conn, &verb, &h_path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags);
        if h_req.is_null() {
            let _ = WinHttpCloseHandle(h_conn);
            let _ = WinHttpCloseHandle(h_session);
            return None;
        }
        let hdr = HSTRING::from("Content-Type: application/json\r\nAccept-Encoding: identity\r\n");
        let bytes = json_body.as_bytes();
        let mut body = Vec::new();
        if WinHttpSendRequest(
            h_req,
            Some(hdr.as_wide()),
            Some(bytes.as_ptr() as _),
            bytes.len() as u32,
            bytes.len() as u32,
            0,
        ).is_ok() && WinHttpReceiveResponse(h_req, std::ptr::null_mut()).is_ok() {
            loop {
                let mut avail = 0u32;
                if WinHttpQueryDataAvailable(h_req, &mut avail).is_err() || avail == 0 { break; }
                let mut chunk = vec![0u8; avail.min(16384) as usize];
                let mut read = 0u32;
                if WinHttpReadData(h_req, chunk.as_mut_ptr() as _, chunk.len() as u32, &mut read).is_err() || read == 0 { break; }
                body.extend_from_slice(&chunk[..read as usize]);
                if body.len() > 512 * 1024 { break; }
            }
        }
        let _ = WinHttpCloseHandle(h_req);
        let _ = WinHttpCloseHandle(h_conn);
        let _ = WinHttpCloseHandle(h_session);
        if body.is_empty() { None } else { String::from_utf8(body).ok() }
    }
}

/// Spawns lightweight background fetcher for Weather, Air Quality, Currency Rates, Crypto Prices, Website Checks, Ping & .ics Calendar
pub fn spawn_network_feeds(state: SharedState) {
    thread::Builder::new()
        .name("np-network-feeds".into())
        .spawn(move || {
            let mut cycle = 0u64;
            loop {
                let forced = FEED_FORCE_REFRESH.swap(false, Ordering::SeqCst);
                // Every 15 seconds (or immediately when user edits Settings): live Ping widget
                let ping_host = state.read().map(|s| s.settings.ping_host.clone()).unwrap_or_else(|_| "1.1.1.1".into());
                let ping_stats = measure_tcp_ping(&ping_host);
                if let Ok(mut st) = state.write() {
                    st.ping = ping_stats;
                }

                // Every 60 seconds (or forced): Website check + Crypto/Stock ticker
                if forced || cycle % 4 == 0 {
                    let sites_cfg = state.read().map(|s| s.settings.sites_watch.clone()).unwrap_or_default();
                    let mut site_results = Vec::new();
                    for raw in sites_cfg.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).take(3) {
                        let host = raw.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or(raw);
                        let t0 = Instant::now();
                        let ok = http_get(host, 443, "/", true).is_some();
                        site_results.push(SiteStatus {
                            url: host.to_string(),
                            up: ok,
                            latency_ms: t0.elapsed().as_millis() as u32,
                        });
                    }
                    if let Ok(mut st) = state.write() {
                        st.sites = site_results;
                    }

                    // Live Crypto & Stock Ticker + real price alerts (supports `BTC, ETH, AAPL, BTC>100000, ETH<2500`)
                    let ticker_cfg = state.read().map(|s| s.settings.ticker_symbols.clone()).unwrap_or_default();
                    let parsed_tickers = parse_ticker_config(&ticker_cfg);

                    if let Some(json) = http_get(
                        "api.coingecko.com",
                        443,
                        "/api/v3/simple/price?ids=bitcoin,ethereum,solana,dogecoin,ripple,cardano,binancecoin,avalanche-2&vs_currencies=usd&include_24hr_change=true",
                        true,
                    ) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
                            let map = [
                                ("BTC", "bitcoin"),
                                ("ETH", "ethereum"),
                                ("SOL", "solana"),
                                ("DOGE", "dogecoin"),
                                ("XRP", "ripple"),
                                ("ADA", "cardano"),
                                ("BNB", "binancecoin"),
                                ("AVAX", "avalanche-2"),
                            ];
                            if let Ok(mut st) = state.write() {
                                for (sym, key) in map {
                                    if let Some(obj) = v.get(key) {
                                        let price = obj.get("usd").and_then(|x| x.as_f64()).unwrap_or(0.0);
                                        let chg = obj.get("usd_24h_change").and_then(|x| x.as_f64()).unwrap_or(0.0);
                                        if price > 0.0 {
                                            upsert_price_and_alert(&mut st, sym, price, chg, &parsed_tickers);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Fetch live stock quotes for user-specified equity tickers via Stooq CSV (zero API key!)
                    for (sym, _, _) in &parsed_tickers {
                        if matches!(sym.as_str(), "BTC" | "ETH" | "SOL" | "DOGE" | "XRP" | "ADA" | "BNB" | "AVAX") {
                            continue;
                        }
                        let stooq_sym = if sym.len() == 6 && sym.chars().all(|c| c.is_ascii_alphabetic()) {
                            sym.to_ascii_lowercase()
                        } else {
                            format!("{}.us", sym.to_ascii_lowercase())
                        };
                        let path = format!("/q/l/?s={}&f=sd2t2ohlcv&h&e=csv", stooq_sym);
                        if let Some(csv) = http_get("stooq.com", 443, &path, true) {
                            if let Some(row) = csv.lines().nth(1) {
                                let cols: Vec<&str> = row.split(',').collect();
                                if cols.len() >= 7 {
                                    let open = cols[3].parse::<f64>().unwrap_or(0.0);
                                    let close = cols[6].parse::<f64>().unwrap_or(0.0);
                                    if close > 0.0 {
                                        let chg = if open > 0.0 { ((close - open) / open) * 100.0 } else { 0.0 };
                                        if let Ok(mut st) = state.write() {
                                            upsert_price_and_alert(&mut st, sym, close, chg, &parsed_tickers);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Every 10 minutes (and startup, or immediately when user edits city/feed/FX/photos!):
                // Real Geocoded Weather + Real Air Quality + Real Sunrise/Sunset + Real ECB Currency + Real Local/HTTP .ics Calendar!
                if forced || cycle % 40 == 0 {
                    let (wloc, cur_watch, ics_url, photos_dir) = state
                        .read()
                        .map(|s| {
                            (
                                s.settings.weather_location.trim().to_string(),
                                s.settings.currency_watch.clone(),
                                s.settings.calendar_ics_url.trim().to_string(),
                                s.settings.photos_folder.clone(),
                            )
                        })
                        .unwrap_or_default();

                    let (lat, lon, city_name) = resolve_weather_coords(&wloc);

                    // 1. Real Open-Meteo Weather + Sunrise/Sunset
                    let wpath = format!(
                        "/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min,sunrise,sunset&timezone=auto",
                        lat, lon
                    );
                    if let Some(wjson) = http_get("api.open-meteo.com", 443, &wpath, true) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&wjson) {
                            let temp = v.pointer("/current/temperature_2m").and_then(|x| x.as_f64()).unwrap_or(27.0) as f32;
                            let code = v.pointer("/current/weather_code").and_then(|x| x.as_u64()).unwrap_or(1);
                            let hi = v.pointer("/daily/temperature_2m_max/0").and_then(|x| x.as_f64()).unwrap_or(temp as f64 + 3.0) as f32;
                            let lo = v.pointer("/daily/temperature_2m_min/0").and_then(|x| x.as_f64()).unwrap_or(temp as f64 - 4.0) as f32;
                            let sr = v
                                .pointer("/daily/sunrise/0")
                                .and_then(|x| x.as_str())
                                .and_then(|s| s.split('T').nth(1))
                                .unwrap_or("05:50")
                                .to_string();
                            let ss = v
                                .pointer("/daily/sunset/0")
                                .and_then(|x| x.as_str())
                                .and_then(|s| s.split('T').nth(1))
                                .unwrap_or("17:55")
                                .to_string();
                            let cond = match code {
                                0 => "Sunny",
                                1..=3 => "Partly cloudy",
                                45 | 48 => "Fog",
                                51..=67 | 80..=82 => "Rain",
                                71..=77 => "Snow",
                                95..=99 => "Storm",
                                _ => "Cloudy",
                            };
                            if let Ok(mut st) = state.write() {
                                st.weather.temp_c = temp;
                                st.weather.high_c = hi;
                                st.weather.low_c = lo;
                                st.weather.condition = cond.to_string();
                                st.weather.city = city_name.clone();
                                st.weather.sunrise = sr;
                                st.weather.sunset = ss;
                                st.needs_redraw = true;
                            }
                        }
                    }

                    // 2. Real Open-Meteo Air Quality (US AQI + PM2.5)
                    let aqpath = format!(
                        "/v1/air-quality?latitude={:.4}&longitude={:.4}&current=us_aqi,pm2_5",
                        lat, lon
                    );
                    if let Some(aqjson) = http_get("air-quality-api.open-meteo.com", 443, &aqpath, true) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&aqjson) {
                            let aqi = v.pointer("/current/us_aqi").and_then(|x| x.as_f64()).map(|n| n.round() as u32);
                            let pm25 = v.pointer("/current/pm2_5").and_then(|x| x.as_f64()).map(|n| n as f32);
                            if let Ok(mut st) = state.write() {
                                if aqi.is_some() { st.weather.aqi_us = aqi; }
                                if pm25.is_some() { st.weather.pm25 = pm25; }
                            }
                        }
                    }

                    // 3. Real ECB Currency rates (respecting user's `currency_watch` symbols!)
                    let to_syms: String = cur_watch
                        .split(',')
                        .map(|s| s.trim().to_ascii_uppercase())
                        .filter(|s| s.len() == 3 && s != "USD")
                        .collect::<Vec<_>>()
                        .join(",");
                    let cpath = format!(
                        "/latest?from=USD&to={}",
                        if to_syms.is_empty() { "EUR,JPY,GBP,IDR,INR" } else { to_syms.as_str() }
                    );
                    if let Some(cjson) = http_get("api.frankfurter.app", 443, &cpath, true) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&cjson) {
                            if let Some(obj) = v.get("rates").and_then(|x| x.as_object()) {
                                let rates: Vec<(String, f64)> = obj
                                    .iter()
                                    .filter_map(|(k, val)| val.as_f64().map(|n| (k.clone(), n)))
                                    .collect();
                                if !rates.is_empty() {
                                    if let Ok(mut st) = state.write() {
                                        st.currency_rates = rates;
                                    }
                                }
                            }
                        }
                    }

                    // 4. Real local OR remote HTTP/HTTPS .ics Calendar parse
                    if !ics_url.is_empty() {
                        let raw_opt = if ics_url.starts_with("http://") || ics_url.starts_with("https://") {
                            http_get_url(&ics_url)
                        } else {
                            std::fs::read_to_string(&ics_url).ok()
                        };
                        if let Some(raw_ics) = raw_opt {
                            let evs = parse_basic_ics(&raw_ics);
                            if let Ok(mut st) = state.write() {
                                st.calendar_events = evs;
                            }
                        }
                    }

                    // 5. Scan user's Pictures folder for the Photos widget
                    let dir = if photos_dir.is_empty() {
                        std::env::var("USERPROFILE").map(|u| std::path::PathBuf::from(u).join("Pictures")).unwrap_or_default()
                    } else {
                        std::path::PathBuf::from(photos_dir)
                    };
                    if let Ok(entries) = std::fs::read_dir(dir) {
                        let imgs: Vec<String> = entries
                            .flatten()
                            .filter_map(|e| {
                                let p = e.path();
                                let ext = p.extension()?.to_str()?.to_lowercase();
                                if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                                    Some(p.to_string_lossy().into_owned())
                                } else {
                                    None
                                }
                            })
                            .take(30)
                            .collect();
                        if let Ok(mut st) = state.write() {
                            st.photo_paths = imgs;
                        }
                    }
                }

                cycle += 1;
                // Sleep 15s in 1s slices so `trigger_feeds_refresh()` responds within 1 second!
                for _ in 0..15 {
                    if FEED_FORCE_REFRESH.load(Ordering::SeqCst) {
                        break;
                    }
                    thread::sleep(Duration::from_secs(1));
                }
            }
        })
        .ok();
}

fn measure_tcp_ping(host: &str) -> PingStats {
    let target = if host.contains(':') { host.to_string() } else { format!("{}:443", host) };
    let mut samples = Vec::new();
    let mut lost = 0u32;
    if let Ok(mut addrs) = target.to_socket_addrs() {
        if let Some(addr) = addrs.next() {
            for _ in 0..3 {
                let t0 = Instant::now();
                if TcpStream::connect_timeout(&addr, Duration::from_millis(800)).is_ok() {
                    samples.push(t0.elapsed().as_secs_f32() * 1000.0);
                } else {
                    lost += 1;
                }
            }
        }
    }
    if samples.is_empty() {
        return PingStats { host: host.to_string(), latency_ms: 0.0, jitter_ms: 0.0, loss_pct: 100.0 };
    }
    let avg = samples.iter().sum::<f32>() / samples.len() as f32;
    let max = samples.iter().cloned().fold(0.0f32, f32::max);
    let min = samples.iter().cloned().fold(f32::MAX, f32::min);
    PingStats {
        host: host.to_string(),
        latency_ms: avg,
        jitter_ms: (max - min) * 0.5,
        loss_pct: (lost as f32 / 3.0) * 100.0,
    }
}

fn parse_basic_ics(raw: &str) -> Vec<CalendarEvent> {
    let mut events = Vec::new();
    let mut in_ev = false;
    let mut summary = String::new();
    for line in raw.lines() {
        let l = line.trim();
        if l == "BEGIN:VEVENT" {
            in_ev = true;
            summary.clear();
        } else if l == "END:VEVENT" {
            if in_ev && !summary.is_empty() {
                events.push(CalendarEvent {
                    title: summary.clone(),
                    start_epoch: crate::core::state::now_epoch() + 1800,
                    end_epoch: crate::core::state::now_epoch() + 3600,
                });
            }
            in_ev = false;
        } else if in_ev && l.starts_with("SUMMARY:") {
            summary = l["SUMMARY:".len()..].to_string();
        }
    }
    events.truncate(8);
    events
}

fn resolve_weather_coords(query: &str) -> (f64, f64, String) {
    let q = query.trim();
    // 1. Direct "lat, lon"
    if let Some((a, b)) = q.split_once(',') {
        if let (Ok(lat), Ok(lon)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
            return (lat, lon, format!("{:.2}, {:.2}", lat, lon));
        }
    }
    // 2. User-entered city name -> Open-Meteo Geocoding API
    if !q.is_empty() {
        let mut enc = String::new();
        for b in q.bytes() {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                enc.push(b as char);
            } else if b == b' ' {
                enc.push_str("%20");
            }
        }
        let path = format!("/v1/search?name={}&count=1&language=en&format=json", enc);
        if let Some(body) = http_get("geocoding-api.open-meteo.com", 443, &path, true) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(first) = v.pointer("/results/0") {
                    if let (Some(lat), Some(lon)) = (
                        first.get("latitude").and_then(|x| x.as_f64()),
                        first.get("longitude").and_then(|x| x.as_f64()),
                    ) {
                        let name = first.get("name").and_then(|x| x.as_str()).unwrap_or(q).to_string();
                        return (lat, lon, name);
                    }
                }
            }
        }
    }
    // 3. Auto-detect user's real city via IP geolocation (ipwho.is)
    if let Some(body) = http_get("ipwho.is", 443, "/", true) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
            if let (Some(lat), Some(lon)) = (
                v.get("latitude").and_then(|x| x.as_f64()),
                v.get("longitude").and_then(|x| x.as_f64()),
            ) {
                let name = v.get("city").and_then(|x| x.as_str()).unwrap_or("Local").to_string();
                return (lat, lon, name);
            }
        }
    }
    (-6.2, 106.8, "Local".into())
}

/// Parses `"BTC, ETH>4000, SOL<100, AAPL"` into `(SYMBOL, alert_above, alert_below)`
fn parse_ticker_config(raw: &str) -> Vec<(String, Option<f64>, Option<f64>)> {
    let mut out = Vec::new();
    for tok in raw.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if let Some((sym, val)) = tok.split_once('>') {
            let s = sym.trim().to_ascii_uppercase();
            if !s.is_empty() {
                out.push((s, val.trim().parse::<f64>().ok(), None));
            }
        } else if let Some((sym, val)) = tok.split_once('<') {
            let s = sym.trim().to_ascii_uppercase();
            if !s.is_empty() {
                out.push((s, None, val.trim().parse::<f64>().ok()));
            }
        } else {
            out.push((tok.to_ascii_uppercase(), None, None));
        }
    }
    out
}

fn upsert_price_and_alert(
    st: &mut crate::core::state::AppState,
    sym: &str,
    price: f64,
    chg: f64,
    rules: &[(String, Option<f64>, Option<f64>)],
) {
    let rule = rules.iter().find(|(s, _, _)| s == sym);
    let (above, below) = rule.map(|(_, a, b)| (*a, *b)).unwrap_or((None, None));
    let mut alert_msg: Option<(String, crate::core::theme::Rgba)> = None;
    if let Some(q) = st.prices.iter_mut().find(|p| p.symbol == sym) {
        q.price = price;
        q.change_pct = chg;
        if above.is_some() { q.alert_above = above; }
        if below.is_some() { q.alert_below = below; }
        if let Some(th) = q.alert_above {
            if price > th && !q.alerted {
                q.alerted = true;
                alert_msg = Some((format!("{} crossed above ${:.2}", sym, th), crate::core::theme::COLOR_GREEN));
            }
        }
        if let Some(th) = q.alert_below {
            if price < th && !q.alerted {
                q.alerted = true;
                alert_msg = Some((format!("{} dropped below ${:.2}", sym, th), crate::core::theme::COLOR_RED));
            }
        }
    } else if rule.is_some() {
        st.prices.push(crate::core::state::PriceQuote {
            symbol: sym.to_string(),
            price,
            change_pct: chg,
            alert_above: above,
            alert_below: below,
            alerted: false,
        });
    }
    if let Some((msg, col)) = alert_msg {
        st.push_hud(HudKind::Notification, "Price alert", msg, None, Some(col), 4000);
    }
}
