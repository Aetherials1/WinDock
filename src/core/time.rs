use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Debug, Clone, Copy)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,       // 1..=12
    pub day_of_week: u16, // 0=Sun..6=Sat
    pub day: u16,         // 1..=31
    pub hour: u16,        // 0..=23
    pub minute: u16,      // 0..=59
    pub second: u16,      // 0..=59
}

impl LocalTime {
    pub fn now() -> Self {
        let st: SYSTEMTIME = unsafe { GetLocalTime() };
        Self {
            year: st.wYear,
            month: st.wMonth,
            day_of_week: st.wDayOfWeek,
            day: st.wDay,
            hour: st.wHour,
            minute: st.wMinute,
            second: st.wSecond,
        }
    }

    pub fn weekday_name(self) -> &'static str {
        match self.day_of_week {
            0 => "Sunday",
            1 => "Monday",
            2 => "Tuesday",
            3 => "Wednesday",
            4 => "Thursday",
            5 => "Friday",
            _ => "Saturday",
        }
    }

    pub fn weekday_short(self) -> &'static str {
        &self.weekday_name()[..3]
    }

    pub fn month_name(self) -> &'static str {
        match self.month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            _ => "December",
        }
    }

    pub fn month_short(self) -> &'static str {
        &self.month_name()[..3]
    }

    pub fn fmt_hhmm(self, h24: bool) -> String {
        if h24 {
            format!("{:02}:{:02}", self.hour, self.minute)
        } else {
            let h12 = match self.hour % 12 { 0 => 12, x => x };
            let ampm = if self.hour < 12 { "AM" } else { "PM" };
            format!("{}:{:02} {}", h12, self.minute, ampm)
        }
    }

    pub fn fmt_hhmm_compact(self, h24: bool) -> String {
        if h24 {
            format!("{:02}:{:02}", self.hour, self.minute)
        } else {
            let h12 = match self.hour % 12 { 0 => 12, x => x };
            format!("{}:{:02}", h12, self.minute)
        }
    }

    pub fn fmt_timestamp_file(self) -> String {
        format!(
            "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    pub fn is_leap_year(self) -> bool {
        (self.year % 4 == 0 && self.year % 100 != 0) || (self.year % 400 == 0)
    }

    pub fn days_in_month(self) -> u16 {
        match self.month {
            2 => if self.is_leap_year() { 29 } else { 28 },
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    pub fn day_of_year(self) -> u16 {
        const CUM: [u16; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let mut d = CUM[(self.month.saturating_sub(1) as usize).min(11)] + self.day;
        if self.month > 2 && self.is_leap_year() {
            d += 1;
        }
        d
    }
}
