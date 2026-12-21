//! Dates and times as Proton's code handles them: wall-clock fields, and instants in unix milliseconds.
//! The fields are plain numbers (what JavaScript's `Date.UTC` takes), so that overflow rolls over the same way.

pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Date {
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DateTime {
    pub date: Date,
    pub hours: i64,
    pub minutes: i64,
    pub seconds: i64,
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> Date {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    Date { year: year_of_era + era * 400 + i64::from(month <= 2), month, day: day_of_year - (153 * shifted + 2) / 5 + 1 }
}

impl Date {
    pub fn new(year: i64, month: i64, day: i64) -> Self {
        Date { year, month, day }
    }

    pub fn midnight(self) -> DateTime {
        DateTime { date: self, hours: 0, minutes: 0, seconds: 0 }
    }
}

impl DateTime {
    pub fn new(year: i64, month: i64, day: i64, hours: i64, minutes: i64, seconds: i64) -> Self {
        DateTime { date: Date { year, month, day }, hours, minutes, seconds }
    }

    /// The instant these fields name in UTC, in unix milliseconds (fields out of range roll over).
    pub fn to_unix_ms(self) -> i64 {
        let months = self.date.year * 12 + self.date.month - 1;
        // JavaScript's Date.UTC takes the years 0 to 99 for 1900 to 1999.
        let year = if (0..=99).contains(&self.date.year) { months.div_euclid(12) + 1900 } else { months.div_euclid(12) };
        let days = days_from_civil(year, months.rem_euclid(12) + 1, 1) + self.date.day - 1;
        days * DAY + self.hours * HOUR + self.minutes * MINUTE + self.seconds * SECOND
    }

    pub fn from_unix_ms(ms: i64) -> Self {
        let rest = ms.rem_euclid(DAY);
        DateTime { date: civil_from_days(ms.div_euclid(DAY)), hours: rest / HOUR, minutes: rest % HOUR / MINUTE, seconds: rest % MINUTE / SECOND }
    }
}

/// `2026-10-05T08:00:00.000Z`, as JavaScript's `toISOString` writes an instant.
pub fn iso_string(ms: i64) -> String {
    let DateTime { date, hours, minutes, seconds } = DateTime::from_unix_ms(ms);
    let year = if (0..=9999).contains(&date.year) { format!("{:04}", date.year) } else { format!("{}{:06}", if date.year < 0 { '-' } else { '+' }, date.year.abs()) };
    format!("{year}-{:02}-{:02}T{hours:02}:{minutes:02}:{seconds:02}.{:03}Z", date.month, date.day, ms.rem_euclid(SECOND))
}

pub fn days_in_month(month: i64, year: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instants_and_fields_agree() {
        for ms in [0_i64, -1000, 951_782_400_000, 1_798_761_599_000, -59_000_000_000_000, 253_402_300_799_000] {
            assert_eq!(DateTime::from_unix_ms(ms).to_unix_ms(), ms);
        }
        assert_eq!(iso_string(1_791_187_200_000), "2026-10-05T08:00:00.000Z");
        assert_eq!(DateTime::new(2026, 14, 31, 25, 61, 0).to_unix_ms(), DateTime::new(2027, 3, 4, 2, 1, 0).to_unix_ms());
    }
}
