use crate::core::state::now_epoch;
use crate::core::time::LocalTime;

/// Evaluates natural expressions supported by WinDock's Calculator widget:
/// - Percentages: "18% of 2400"
/// - Length/Weight/Temp: "5 km in mi", "72 f in c", "10 kg in lb", "180 cm in ft"
/// - Currencies: "100 usd to eur", "50 usd to idr"
/// - Arithmetic: "24 * 60 + 15", "(1920 / 16) * 9"
pub fn evaluate_expression(input: &str, rates: &[(String, f64)]) -> String {
    let s = input.trim();
    if s.is_empty() {
        return String::new();
    }
    let low = s.to_lowercase();

    // "X% of Y"
    if let Some((left, right)) = low.split_once("% of ") {
        if let (Ok(p), Ok(v)) = (left.trim().parse::<f64>(), right.trim().parse::<f64>()) {
            return fmt_num(v * (p / 100.0));
        }
    }

    // "VAL UNIT in/to UNIT2"
    let parts: Vec<&str> = low.split_whitespace().collect();
    if parts.len() == 4 && (parts[2] == "in" || parts[2] == "to") {
        if let Ok(val) = parts[0].parse::<f64>() {
            let from = parts[1];
            let to = parts[3];
            if let Some(res) = convert_units(val, from, to, rates) {
                return res;
            }
        }
    }

    // Recursive descent arithmetic (+, -, *, /, ^, parens)
    if let Some(v) = eval_arith(s) {
        return fmt_num(v);
    }
    "…".to_string()
}

fn convert_units(v: f64, from: &str, to: &str, rates: &[(String, f64)]) -> Option<String> {
    let out = match (from, to) {
        ("c", "f") => Some((v * 9.0 / 5.0 + 32.0, "°F")),
        ("f", "c") => Some(((v - 32.0) * 5.0 / 9.0, "°C")),
        ("km", "mi") => Some((v * 0.621371, "mi")),
        ("mi", "km") => Some((v * 1.60934, "km")),
        ("m", "ft") => Some((v * 3.28084, "ft")),
        ("ft", "m") => Some((v * 0.3048, "m")),
        ("cm", "in") => Some((v / 2.54, "in")),
        ("in", "cm") => Some((v * 2.54, "cm")),
        ("cm", "ft") => Some((v / 30.48, "ft")),
        ("kg", "lb") => Some((v * 2.20462, "lb")),
        ("lb", "kg") => Some((v * 0.453592, "kg")),
        ("mb", "gb") => Some((v / 1024.0, "GB")),
        ("gb", "mb") => Some((v * 1024.0, "MB")),
        _ => None,
    };
    if let Some((num, unit)) = out {
        return Some(format!("{} {}", fmt_num(num), unit));
    }

    // Currency conversion via USD base
    let rate_of = |code: &str| -> Option<f64> {
        let up = code.to_uppercase();
        if up == "USD" {
            return Some(1.0);
        }
        rates.iter().find(|(c, _)| c.eq_ignore_ascii_case(&up)).map(|(_, r)| *r).or_else(|| {
            match up.as_str() {
                "EUR" => Some(0.92),
                "GBP" => Some(0.79),
                "JPY" => Some(153.5),
                "INR" => Some(84.5),
                "IDR" => Some(15850.0),
                "SGD" => Some(1.34),
                "AUD" => Some(1.54),
                "CAD" => Some(1.40),
                _ => None,
            }
        })
    };
    if let (Some(rf), Some(rt)) = (rate_of(from), rate_of(to)) {
        let converted = (v / rf) * rt;
        return Some(format!("{} {}", fmt_num(converted), to.to_uppercase()));
    }
    None
}

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "Err".into();
    }
    if (v - v.round()).abs() < 1e-6 && v.abs() < 1e12 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{:.3}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn eval_arith(s: &str) -> Option<f64> {
    let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut pos = 0;
    let val = parse_add_sub(&chars, &mut pos)?;
    if pos == chars.len() { Some(val) } else { None }
}

fn parse_add_sub(c: &[char], pos: &mut usize) -> Option<f64> {
    let mut v = parse_mul_div(c, pos)?;
    while *pos < c.len() {
        match c[*pos] {
            '+' => { *pos += 1; v += parse_mul_div(c, pos)?; }
            '-' => { *pos += 1; v -= parse_mul_div(c, pos)?; }
            _ => break,
        }
    }
    Some(v)
}

fn parse_mul_div(c: &[char], pos: &mut usize) -> Option<f64> {
    let mut v = parse_unary(c, pos)?;
    while *pos < c.len() {
        match c[*pos] {
            '*' | 'x' => { *pos += 1; v *= parse_unary(c, pos)?; }
            '/' => { *pos += 1; v /= parse_unary(c, pos)?; }
            '^' => { *pos += 1; v = v.powf(parse_unary(c, pos)?); }
            _ => break,
        }
    }
    Some(v)
}

fn parse_unary(c: &[char], pos: &mut usize) -> Option<f64> {
    if *pos < c.len() && c[*pos] == '-' {
        *pos += 1;
        return Some(-parse_unary(c, pos)?);
    }
    if *pos < c.len() && c[*pos] == '(' {
        *pos += 1;
        let v = parse_add_sub(c, pos)?;
        if *pos < c.len() && c[*pos] == ')' {
            *pos += 1;
            return Some(v);
        }
        return None;
    }
    let start = *pos;
    while *pos < c.len() && (c[*pos].is_ascii_digit() || c[*pos] == '.') {
        *pos += 1;
    }
    if *pos == start {
        return None;
    }
    let num: String = c[start..*pos].iter().collect();
    let mut val = num.parse::<f64>().ok()?;
    if *pos < c.len() && c[*pos] == '%' {
        *pos += 1;
        val /= 100.0;
    }
    Some(val)
}

/// Real astronomical moon phase + daylight progress for the Sun & Moon and Progress widgets
pub fn moon_phase_name() -> &'static str {
    let now = now_epoch() as f64;
    // Known New Moon epoch: 2000-01-06 18:14 UTC = 947182440
    let synodic = 29.53058867 * 86400.0;
    let phase = ((now - 947_182_440.0) % synodic + synodic) % synodic / synodic;
    match (phase * 8.0).floor() as i32 % 8 {
        0 => "New moon",
        1 => "Waxing crescent",
        2 => "First quarter",
        3 => "Waxing gibbous",
        4 => "Full moon",
        5 => "Waning gibbous",
        6 => "Last quarter",
        _ => "Waning crescent",
    }
}

pub fn time_progress_percents() -> (f32, f32, f32, f32) {
    let now = LocalTime::now();
    let day = (now.hour as f32 * 3600.0 + now.minute as f32 * 60.0 + now.second as f32) / 86400.0;
    let wd = ((now.day_of_week + 6) % 7) as f32; // Monday=0
    let week = (wd + day) / 7.0;
    let month = ((now.day.saturating_sub(1)) as f32 + day) / now.days_in_month() as f32;
    let year_days = if now.is_leap_year() { 366.0 } else { 365.0 };
    let year = ((now.day_of_year().saturating_sub(1)) as f32 + day) / year_days;
    (day * 100.0, week * 100.0, month * 100.0, year * 100.0)
}

fn civil_to_days(y: i64, m: i64, d: i64) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m_adj = (m + if m > 2 { -3 } else { 9 }) as u64;
    let doy = (153 * m_adj + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

/// Computes real calendar days remaining until a `YYYY-MM-DD` target date
pub fn days_until_date(date_str: &str) -> Option<i64> {
    let mut parts = date_str.trim().split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let now = LocalTime::now();
    let cur = civil_to_days(now.year as i64, now.month as i64, now.day as i64);
    let tgt = civil_to_days(y, m, d);
    Some(tgt - cur)
}

/// Computes real current time in a world city from UTC (`GetSystemTime`) + timezone offset
pub fn world_clock_time(city: &str, h24: bool) -> String {
    let utc = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
    let low = city.trim().to_ascii_lowercase();
    let offset_mins: i32 = if low.contains("tokyo") || low.contains("seoul") || low.contains("osaka") {
        9 * 60
    } else if low.contains("singapore") || low.contains("hong kong") || low.contains("beijing") || low.contains("shanghai") || low.contains("taipei") || low.contains("perth") || low.contains("manila") || low.contains("kuala") {
        8 * 60
    } else if low.contains("jakarta") || low.contains("bangkok") || low.contains("hanoi") || low.contains("ho chi minh") {
        7 * 60
    } else if low.contains("mumbai") || low.contains("delhi") || low.contains("bangalore") || low.contains("kolkata") {
        5 * 60 + 30
    } else if low.contains("dubai") || low.contains("abu dhabi") {
        4 * 60
    } else if low.contains("moscow") || low.contains("istanbul") || low.contains("riyadh") {
        3 * 60
    } else if low.contains("cairo") || low.contains("athens") || low.contains("kyiv") || low.contains("helsinki") {
        2 * 60
    } else if low.contains("paris") || low.contains("berlin") || low.contains("amsterdam") || low.contains("madrid") || low.contains("rome") || low.contains("zurich") || low.contains("warsaw") {
        1 * 60
    } else if low.contains("london") || low.contains("dublin") || low.contains("lisbon") || low.contains("utc") || low.contains("gmt") {
        0
    } else if low.contains("sao paulo") || low.contains("buenos aires") {
        -3 * 60
    } else if low.contains("new york") || low.contains("toronto") || low.contains("miami") || low.contains("boston") {
        -5 * 60
    } else if low.contains("chicago") || low.contains("dallas") || low.contains("mexico") {
        -6 * 60
    } else if low.contains("denver") || low.contains("phoenix") {
        -7 * 60
    } else if low.contains("los angeles") || low.contains("san francisco") || low.contains("seattle") || low.contains("vancouver") {
        -8 * 60
    } else if low.contains("sydney") || low.contains("melbourne") || low.contains("brisbane") {
        10 * 60
    } else if low.contains("auckland") {
        12 * 60
    } else {
        // Check explicit "UTC+N" / "UTC-N"
        if let Some(rest) = low.strip_prefix("utc") {
            rest.trim().parse::<i32>().unwrap_or(0) * 60
        } else {
            0
        }
    };
    let total = (utc.wHour as i32 * 60 + utc.wMinute as i32 + offset_mins).rem_euclid(24 * 60);
    let hh = (total / 60) as u16;
    let mm = (total % 60) as u16;
    if h24 {
        format!("{:02}:{:02}", hh, mm)
    } else {
        let h12 = match hh % 12 { 0 => 12, x => x };
        let ap = if hh < 12 { "AM" } else { "PM" };
        format!("{}:{:02} {}", h12, mm, ap)
    }
}
