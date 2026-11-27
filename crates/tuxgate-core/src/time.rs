//! Minimal UTC date formatting, to avoid a date-time dependency.

use std::time::{SystemTime, UNIX_EPOCH};

/// A UTC calendar date and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcDateTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl UtcDateTime {
    /// Converts seconds since the Unix epoch.
    pub fn from_unix(seconds: u64) -> Self {
        let days = i64::try_from(seconds / 86_400).unwrap_or(i64::MAX / 2);
        let rest = seconds % 86_400;

        // Days-to-civil conversion (Howard Hinnant's algorithm), valid for
        // the whole proleptic Gregorian calendar.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let day_of_era = z.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_index + 2) / 5 + 1;
        let month = if month_index < 10 {
            month_index + 3
        } else {
            month_index - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);

        Self {
            year,
            month: month as u32,
            day: day as u32,
            hour: (rest / 3_600) as u32,
            minute: (rest % 3_600 / 60) as u32,
            second: (rest % 60) as u32,
        }
    }

    /// The current time.
    pub fn now() -> Self {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self::from_unix(seconds)
    }

    /// `YYYY-MM-DD`.
    pub fn date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// `YYYY-MM-DDTHH:MM:SSZ`.
    pub fn iso8601(&self) -> String {
        format!(
            "{}T{:02}:{:02}:{:02}Z",
            self.date(),
            self.hour,
            self.minute,
            self.second
        )
    }
}

/// True when `text` looks like `YYYY-MM-DD` with plausible month and day.
pub fn is_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        text.get(range)
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse().ok())
    };
    matches!(
        (digits(0..4), digits(5..7), digits(8..10)),
        (Some(_), Some(1..=12), Some(1..=31))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_the_epoch() {
        assert_eq!(UtcDateTime::from_unix(0).iso8601(), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn converts_known_timestamps() {
        // 2000-02-29 is a leap day in a century year divisible by 400.
        assert_eq!(UtcDateTime::from_unix(951_782_400).date(), "2000-02-29");
        assert_eq!(
            UtcDateTime::from_unix(1_700_000_000).iso8601(),
            "2023-11-14T22:13:20Z"
        );
        assert_eq!(
            UtcDateTime::from_unix(1_795_824_000).iso8601(),
            "2026-11-28T00:00:00Z"
        );
        // Last second of a year, first second of the next.
        assert_eq!(
            UtcDateTime::from_unix(1_798_761_599).iso8601(),
            "2026-12-31T23:59:59Z"
        );
        assert_eq!(UtcDateTime::from_unix(1_798_761_600).date(), "2027-01-01");
    }

    #[test]
    fn validates_iso_dates() {
        assert!(is_iso_date("2026-11-28"));
        assert!(!is_iso_date("2026-13-01"));
        assert!(!is_iso_date("2026-11-00"));
        assert!(!is_iso_date("2026-1-28"));
        assert!(!is_iso_date("28/11/2026"));
        assert!(!is_iso_date("2026-11-2x"));
    }
}
