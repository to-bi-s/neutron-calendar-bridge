//! The occurrences of a recurrence rule, in the order and with the peculiarities of ical.js 1.5.0 (`ICAL.RecurIterator`,
//! itself from libical), which Proton's apps use: an occurrence exists here exactly when Proton shows it.
//!
//! One difference, on purpose: a rule that can never match (`FREQ=DAILY;BYDAY=1MO`) makes ical.js search forever. Here
//! the search ends with an error.

use crate::{ical::{Recur, Value}, time::DateTime};

/// A date and time whose fields may be out of range until somebody reads them (ICAL.Time).
#[derive(Clone, Copy, Debug)]
struct Time {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    is_date: bool,
    pending: bool,
}

const PASSED: [[i64; 13]; 2] = [[0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365], [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335, 366]];
const MONDAY: i64 = 2;
const THURSDAY: i64 = 5;

fn is_leap(year: i64) -> bool {
    if year <= 1752 { year % 4 == 0 } else { year % 4 == 0 && year % 100 != 0 || year % 400 == 0 }
}

fn days_in_month(month: i64, year: i64) -> i64 {
    match month {
        2 => 28 + i64::from(is_leap(year)),
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 30,
    }
}

impl Time {
    fn date(year: i64, month: i64, day: i64) -> Self {
        Time { year, month, day, hour: 0, minute: 0, second: 0, is_date: true, pending: true }
    }

    fn of(at: DateTime, is_date: bool) -> Self {
        Time { year: at.date.year, month: at.date.month, day: at.date.day, hour: at.hours, minute: at.minutes, second: at.seconds, is_date, pending: true }
    }

    fn normalize(&mut self) {
        if !self.pending {
            return;
        }
        self.pending = false;
        if self.is_date {
            (self.hour, self.minute, self.second) = (0, 0, 0);
        }
        let minute = self.minute + self.second.div_euclid(60);
        let hour = self.hour + minute.div_euclid(60);
        (self.second, self.minute, self.hour) = (self.second.rem_euclid(60), minute.rem_euclid(60), hour.rem_euclid(24));
        let mut day = self.day + hour.div_euclid(24);
        let years = if self.month > 12 { (self.month - 1) / 12 } else if self.month < 1 { self.month / 12 - 1 } else { 0 };
        self.year += years;
        self.month -= 12 * years;
        if day > 0 {
            loop {
                let length = days_in_month(self.month, self.year);
                if day <= length {
                    break;
                }
                self.month += 1;
                if self.month > 12 {
                    self.year += 1;
                    self.month = 1;
                }
                day -= length;
            }
        } else {
            while day <= 0 {
                if self.month == 1 {
                    self.year -= 1;
                    self.month = 12;
                } else {
                    self.month -= 1;
                }
                day += days_in_month(self.month, self.year);
            }
        }
        self.day = day;
    }

    fn read(&mut self) -> Time {
        self.normalize();
        *self
    }

    /// Assigns fields as they are; whoever builds on their old value reads them first (as ical.js's setters do).
    fn set(&mut self, change: impl FnOnce(&mut Time)) {
        change(self);
        self.pending = true;
    }

    fn fields(mut self) -> DateTime {
        self.normalize();
        DateTime::new(self.year, self.month, self.day, self.hour, self.minute, self.second)
    }

    fn unix(self) -> i64 {
        self.fields().to_unix_ms()
    }

    /// 1 for the week's first day (1 Sunday … 7 Saturday).
    fn day_of_week(mut self, first: i64) -> i64 {
        self.normalize();
        let (month, year) = if self.month < 3 { (self.month + 12, self.year - 1) } else { (self.month, self.year) };
        let h = self.day + year + (month + 1) * 26 / 10 + year / 4 + year / 100 * 6 + year / 400;
        (h + 7 - first) % 7 + 1
    }

    fn day_of_year(mut self) -> i64 {
        self.normalize();
        PASSED[usize::from(is_leap(self.year))][(self.month - 1) as usize] + self.day
    }

    fn from_day_of_year(mut day: i64, mut year: i64) -> Time {
        loop {
            let length = PASSED[usize::from(is_leap(year))][12];
            if day < 1 {
                year -= 1;
                day += PASSED[usize::from(is_leap(year))][12];
            } else if day > length {
                day -= length;
                year += 1;
            } else {
                break;
            }
        }
        let passed = &PASSED[usize::from(is_leap(year))];
        let month = (0..12).rev().find(|&month| day > passed[month]).unwrap_or(0);
        Time::date(year, month as i64 + 1, day - passed[month])
    }

    /// The day of this month that is the `position`th weekday `day` (out of the month when there is none).
    fn nth_weekday(mut self, day: i64, position: i64) -> i64 {
        self.normalize();
        let length = days_in_month(self.month, self.year);
        if position >= 0 {
            let first = Time { day: 1, ..self }.day_of_week(1);
            1 + (day - first).rem_euclid(7) + (position - 1).max(0) * 7
        } else {
            let last = Time { day: length, ..self }.day_of_week(1);
            length - (last - day).rem_euclid(7) + (position + 1) * 7
        }
    }

    fn is_nth_weekday(mut self, day: i64, position: i64) -> bool {
        self.normalize();
        position == 0 && self.day_of_week(1) == day || self.nth_weekday(day, position) == self.day
    }

    fn week_one_starts(year: i64, week_start: i64) -> Time {
        let mut day = 1;
        let weekday = Time::date(year, 1, 1).day_of_week(1);
        if weekday > THURSDAY {
            day += 7;
        }
        if week_start > THURSDAY {
            day -= 7;
        }
        Time::date(year, 1, day - (weekday - week_start))
    }

    fn week_number(mut self, week_start: i64) -> i64 {
        self.normalize();
        let date = Time::date(self.year, self.month, self.day);
        let mut first = Time::week_one_starts(self.year, week_start);
        if date.month == 12 && date.day > 25 {
            let next = Time::week_one_starts(self.year + 1, week_start);
            if date.unix() >= next.unix() {
                first = next;
            }
        } else if date.unix() < first.unix() {
            first = Time::week_one_starts(self.year - 1, week_start);
        }
        (date.unix() - first.unix()) / 86_400_000 / 7 + 1
    }
}

/// One BYDAY entry: `-1FR`, `MO`.
#[derive(Clone, Copy, Debug)]
struct Day {
    position: i64,
    /// 1 Sunday … 7 Saturday
    weekday: i64,
    /// Written without a number or a sign.
    plain: bool,
}

pub(crate) const DAYS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];

impl Day {
    /// (Only the last digit of the number counts, as in ical.js.)
    fn parse(text: &str) -> Day {
        let (number, name) = text.split_at(text.len().saturating_sub(2));
        let weekday = DAYS.iter().position(|day| *day == name).map_or(0, |at| at as i64 + 1);
        let digit = number.chars().next_back().and_then(|c| c.to_digit(10)).map_or(0, i64::from);
        let negative = number.len() == 2 && number.starts_with('-');
        Day { position: if negative { -digit } else { digit }, weekday, plain: number.is_empty() }
    }

    fn in_week(self, first: i64) -> i64 {
        (self.weekday - first + 7) % 7 + 1
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
enum Freq { Secondly, Minutely, Hourly, Daily, Weekly, Monthly, Yearly }
use Freq::{Daily, Hourly, Minutely, Monthly, Secondly, Weekly, Yearly};

// The BY… parts, in the order of ical.js's tables.
const SECOND: usize = 0;
const MINUTE: usize = 1;
const HOUR: usize = 2;
const DAY: usize = 3;
const MONTH_DAY: usize = 4;
const YEAR_DAY: usize = 5;
const WEEK_NO: usize = 6;
const MONTH: usize = 7;
const SET_POS: usize = 8;
const NAMES: [&str; 9] = ["bysecond", "byminute", "byhour", "byday", "bymonthday", "byyearday", "byweekno", "bymonth", "bysetpos"];

const CONTRACT: u8 = 1;
const EXPAND_MAP: [[u8; 8]; 7] =
    [[1, 1, 1, 1, 1, 1, 1, 1], [2, 1, 1, 1, 1, 1, 1, 1], [2, 2, 1, 1, 1, 1, 1, 1], [2, 2, 2, 1, 1, 1, 1, 1], [2, 2, 2, 2, 3, 3, 1, 1], [2, 2, 2, 2, 2, 3, 3, 1], [2, 2, 2, 2, 2, 2, 2, 2]];

type R<T> = Result<T, String>;

pub struct Occurrences {
    freq: Freq,
    interval: i64,
    count: i64,
    until: Option<Time>,
    week_start: i64,
    /// What the rule names …
    given: [bool; 9],
    /// … and what is iterated over: with the start's own values where the rule leaves them out.
    by: [Option<Vec<i64>>; 9],
    by_day: Vec<Day>,
    at: [usize; 9],
    start: Time,
    last: Time,
    days: Vec<i64>,
    days_at: usize,
    pub number: i64,
}

/// No real rule leaves more years between two occurrences.
const MAX_YEARS: i64 = 1000;
const MAX_STEPS: u32 = 5_000_000;

impl Occurrences {
    /// `start` and the rule's end are wall-clock fields.
    pub fn new(rule: &Recur, start: DateTime, is_date: bool) -> R<Self> {
        let freq = match rule.freq.as_deref() {
            Some("SECONDLY") => Secondly,
            Some("MINUTELY") => Minutely,
            Some("HOURLY") => Hourly,
            Some("DAILY") => Daily,
            Some("WEEKLY") => Weekly,
            Some("MONTHLY") => Monthly,
            Some("YEARLY") => Yearly,
            other => return Err(format!("a rule without a frequency ({other:?})")),
        };
        let numbers = |name: &str| rule.parts.get(name).map(|values| values.iter().filter_map(|value| if let Value::Integer(number) = value { Some(*number) } else { None }).collect::<Vec<i64>>());
        let by_day: Vec<Day> = rule.parts.get(NAMES[DAY]).into_iter().flatten().filter_map(|value| if let Value::Text(text) = value { Some(Day::parse(text)) } else { None }).collect();
        let until = match rule.until {
            Some(Value::Date(date)) => Some(Time::of(date.midnight(), true)),
            Some(Value::DateTime { at, .. }) => Some(Time::of(at, false)),
            _ => None,
        };
        let start = Time::of(start, is_date);
        let mut iterator = Occurrences {
            freq,
            interval: rule.interval.unwrap_or(1).max(1),
            count: rule.count.unwrap_or(0),
            until,
            week_start: rule.wkst.as_deref().and_then(|day| DAYS.iter().position(|known| *known == day)).map_or(MONDAY, |at| at as i64 + 1),
            given: NAMES.map(|name| rule.parts.contains_key(name)),
            by: NAMES.map(numbers),
            by_day,
            at: [0; 9],
            start,
            last: start,
            days: Vec::new(),
            days_at: 0,
            number: 0,
        };
        iterator.initialize()?;
        Ok(iterator)
    }

    fn has(&self, part: usize) -> bool {
        self.given[part]
    }

    fn list(&self, part: usize) -> &[i64] {
        self.by[part].as_deref().unwrap_or_default()
    }

    fn initialize(&mut self) -> R<()> {
        // ical.js's own way of sorting: by the day of the week, not stable
        let first = self.week_start;
        for i in 0..self.by_day.len() {
            for j in 0..i {
                if self.by_day[j].in_week(first) > self.by_day[i].in_week(first) {
                    self.by_day.swap(i, j);
                }
            }
        }
        let has = |part: usize| self.given[part];
        if has(YEAR_DAY) && (has(MONTH) || has(WEEK_NO) || has(MONTH_DAY) || has(DAY)) {
            return Err("Invalid BYYEARDAY rule".into());
        }
        if has(WEEK_NO) && has(MONTH_DAY) {
            return Err("BYWEEKNO does not fit to BYMONTHDAY".into());
        }
        if self.freq == Monthly && (has(YEAR_DAY) || has(WEEK_NO)) {
            return Err("For MONTHLY recurrences neither BYYEARDAY nor BYWEEKNO may appear".into());
        }
        if self.freq == Weekly && (has(YEAR_DAY) || has(MONTH_DAY)) {
            return Err("For WEEKLY recurrences neither BYMONTHDAY nor BYYEARDAY may appear".into());
        }
        if self.freq != Yearly && has(YEAR_DAY) {
            return Err("BYYEARDAY may only appear in YEARLY rules".into());
        }

        let start = self.start.read();
        let second = self.default(SECOND, Secondly, start.second);
        self.last.set(|last| last.second = second);
        let minute = self.default(MINUTE, Minutely, start.minute);
        self.last.set(|last| last.minute = minute);
        let hour = self.default(HOUR, Hourly, start.hour);
        self.last.set(|last| last.hour = hour);
        let day = self.default(MONTH_DAY, Daily, start.day);
        let month = self.default(MONTH, Monthly, start.month);
        self.last.set(|last| last.day = day);
        self.last.set(|last| last.month = month);

        if self.freq == Weekly {
            if self.has(DAY) {
                let weekday = self.by_day.first().map_or(0, |day| day.in_week(first));
                let difference = weekday - self.last.read().day_of_week(first);
                self.last.set(|last| last.day += difference);
            } else {
                let weekday = start.day_of_week(1);
                self.by_day = vec![Day { position: 0, weekday, plain: true }];
            }
        }
        if self.freq == Yearly {
            let from = self.last.read().year;
            loop {
                let year = self.last.read().year;
                self.expand_year(year)?;
                if !self.days.is_empty() {
                    break;
                }
                self.increment_year(self.interval);
                if self.last.read().year - from > MAX_YEARS {
                    return Err("the rule never matches".into());
                }
            }
            self.set_year_day();
        }
        if self.freq == Monthly && self.has(DAY) {
            let initial = self.last.read();
            let mut length = self.month_length();
            let mut found: Option<Time> = None;
            for day in self.by_day.clone() {
                self.last = initial;
                let mut day_of_month = self.last.nth_weekday(day.weekday, day.position);
                if day.position >= 6 || day.position <= -6 {
                    return Err("Malformed values in BYDAY part".into());
                }
                if day_of_month > length || day_of_month <= 0 {
                    if found.is_some_and(|mut found| found.read().month == initial.month) {
                        continue;
                    }
                    let mut steps = 0;
                    while day_of_month > length || day_of_month <= 0 {
                        self.increment_month();
                        length = self.month_length();
                        day_of_month = self.last.nth_weekday(day.weekday, day.position);
                        steps += 1;
                        if steps > 12 * MAX_YEARS {
                            return Err("the rule never matches".into());
                        }
                    }
                }
                self.last.set(|last| last.day = day_of_month);
                if found.is_none_or(|found| self.last.unix() < found.unix()) {
                    found = Some(self.last);
                }
            }
            self.last = found.ok_or("Malformed values in BYDAY part")?;
            if self.has(MONTH_DAY) {
                self.by_day_and_month_day(true)?;
            }
            if self.last.read().day > length {
                return Err("Malformed values in BYDAY part".into());
            }
        }
        Ok(())
    }

    fn default(&mut self, part: usize, freq: Freq, from_start: i64) -> i64 {
        if EXPAND_MAP[self.freq as usize][part] != CONTRACT {
            let list = self.by[part].get_or_insert_with(|| vec![from_start]);
            if self.freq != freq {
                return list.first().copied().unwrap_or(from_start);
            }
        }
        from_start
    }

    /// The next occurrence, as wall-clock fields.
    pub fn next(&mut self) -> R<Option<DateTime>> {
        let before = self.last.unix();
        let over = |last: Time, until: Option<Time>| until.is_some_and(|until| last.unix() > until.unix());
        if self.count != 0 && self.number >= self.count || over(self.last, self.until) {
            return Ok(None);
        }
        let start = self.start.unix();
        if self.number == 0 && before >= start {
            self.number += 1;
            return Ok(Some(self.last.fields()));
        }
        let first_year = self.last.read().year;
        let mut steps = 0;
        loop {
            let valid = match self.freq {
                Secondly => { self.next_second(); true }
                Minutely => { self.next_minute(); true }
                Hourly => { self.next_hour(); true }
                Daily => { self.next_day(); true }
                Weekly => { self.next_week(); true }
                Monthly => self.next_month()?,
                Yearly => { self.next_year()?; true }
            };
            if self.fits() && self.last.unix() >= start && valid {
                break;
            }
            steps += 1;
            if steps > MAX_STEPS || self.last.read().year - first_year > MAX_YEARS {
                return Err("the rule never matches".into());
            }
        }
        if self.last.unix() == before {
            return Err("Same occurrence found twice".into());
        }
        if over(self.last, self.until) {
            return Ok(None);
        }
        self.number += 1;
        Ok(Some(self.last.fields()))
    }

    fn month_length(&mut self) -> i64 {
        let last = self.last.read();
        days_in_month(last.month, last.year)
    }

    /// Goes to the next value of a part; true when its list (or the unit itself) starts over.
    fn advance(&mut self, part: usize) -> Option<(i64, bool)> {
        let length = self.by[part].as_ref()?.len();
        self.at[part] += 1;
        let over = self.at[part] == length;
        if over {
            self.at[part] = 0;
        }
        Some((self.list(part).get(self.at[part]).copied().unwrap_or(0), over))
    }

    fn next_second(&mut self) -> bool {
        match self.advance(SECOND) {
            Some((second, over)) => {
                self.last.set(|last| last.second = second);
                if over && self.freq == Secondly {
                    self.increment_minute(1);
                }
                over
            }
            None => {
                if self.freq == Secondly {
                    self.increment_second(self.interval);
                }
                false
            }
        }
    }

    fn next_minute(&mut self) -> bool {
        if !self.next_second() {
            return false;
        }
        match self.advance(MINUTE) {
            Some((minute, over)) => {
                self.last.set(|last| last.minute = minute);
                if over && self.freq == Minutely {
                    self.increment_hour(1);
                }
                over
            }
            None => {
                if self.freq == Minutely {
                    self.increment_minute(self.interval);
                }
                false
            }
        }
    }

    fn next_hour(&mut self) -> bool {
        if !self.next_minute() {
            return false;
        }
        match self.advance(HOUR) {
            Some((hour, over)) => {
                self.last.set(|last| last.hour = hour);
                if over && self.freq == Hourly {
                    self.increment_day(1);
                }
                over
            }
            None => {
                if self.freq == Hourly {
                    self.increment_hour(self.interval);
                }
                false
            }
        }
    }

    fn next_day(&mut self) {
        if self.next_hour() {
            self.increment_day(if self.freq == Daily { self.interval } else { 1 });
        }
    }

    fn next_week(&mut self) {
        if !self.next_weekday() {
            return;
        }
        if self.has(WEEK_NO) {
            let Some((week, over)) = self.advance(WEEK_NO) else { return };
            self.last.set(|last| last.month = 1);
            self.last.set(|last| last.day = 1 + 7 * week);
            if over {
                self.increment_year(1);
            }
        } else {
            self.increment_day(7 * self.interval);
        }
    }

    fn next_weekday(&mut self) -> bool {
        if !self.next_hour() {
            return false;
        }
        if !self.has(DAY) {
            return true;
        }
        let mut over = false;
        loop {
            self.at[DAY] += 1;
            if self.at[DAY] == self.by_day.len() {
                self.at[DAY] = 0;
                over = true;
            }
            let offset = (self.by_day[self.at[DAY]].weekday - self.week_start).rem_euclid(7);
            let last = self.last.read();
            let week = last.day_of_year() - (last.day_of_week(1) - self.week_start).rem_euclid(7);
            if offset + week < 1 && !over {
                continue; // in the year before
            }
            let next = Time::from_day_of_year(week + offset, last.year);
            self.last.set(|last| (last.year, last.month, last.day) = (next.year, next.month, next.day));
            return over;
        }
    }

    fn month_days(&mut self) -> Vec<i64> {
        let length = self.month_length();
        let mut days = Vec::new();
        for &day in self.list(MONTH_DAY) {
            if day.abs() > length || day == 0 {
                continue;
            }
            let day = if day < 0 { length + day + 1 } else { day };
            if !days.contains(&day) {
                days.push(day);
            }
        }
        days.sort_unstable();
        days
    }

    /// BYDAY and BYMONTHDAY together: a day that is both.
    fn by_day_and_month_day(&mut self, first: bool) -> R<()> {
        let mut last_day = self.last.read().day;
        let start_at = |days: &[i64], last_day: i64| {
            let mut at = 0;
            while days.get(at).is_some_and(|&day| day <= last_day && !(first && day == last_day)) && at + 1 < days.len() {
                at += 1;
            }
            at
        };
        let mut length = self.month_length();
        let mut days = self.month_days();
        let mut at = start_at(&days, last_day);
        if first {
            last_day -= 1;
        }
        for _ in 0..48 {
            let date = last_day + 1;
            let next = if date > length {
                None
            } else {
                at += 1;
                days.get(at - 1).copied().filter(|&next| next >= date)
            };
            let mut next_month = next.is_none();
            if let Some(next) = next {
                last_day = next;
                for day in self.by_day.clone() {
                    self.last.set(|last| last.day = next);
                    if self.last.is_nth_weekday(day.weekday, day.position) {
                        return Ok(());
                    }
                }
                next_month = at == days.len();
            }
            if next_month {
                last_day = 0;
                self.increment_month();
                length = self.month_length();
                days = self.month_days();
                at = start_at(&days, last_day);
            }
        }
        Err("Malformed values in BYDAY combined with BYMONTHDAY parts".into())
    }

    /// False when the month found has no such day.
    fn next_month(&mut self) -> R<bool> {
        if !self.next_hour() {
            return Ok(true);
        }
        if self.has(DAY) && self.has(MONTH_DAY) {
            self.by_day_and_month_day(false)?;
            return Ok(true);
        }
        if self.has(DAY) {
            let length = self.month_length();
            let (mut position, mut total) = (0, 0);
            let last_day = self.last.read().day;
            if self.has(SET_POS) {
                for day in 1..=length {
                    self.last.set(|last| last.day = day);
                    if self.is_by_day(self.last) {
                        total += 1;
                        position += i64::from(day <= last_day);
                    }
                }
                self.last.set(|last| last.day = last_day);
            }
            for day in last_day + 1..=length {
                self.last.set(|last| last.day = day);
                if self.is_by_day(self.last) {
                    if !self.has(SET_POS) {
                        return Ok(true);
                    }
                    position += 1;
                    if self.is_position(position) || self.is_position(position - total - 1) {
                        return Ok(true);
                    }
                }
            }
            self.last.set(|last| last.day = 1);
            self.increment_month();
            return Ok(self.is_by_day(self.last) && (!self.has(SET_POS) || self.is_position(1)));
        }
        if self.has(MONTH_DAY) {
            self.at[MONTH_DAY] += 1;
            if self.at[MONTH_DAY] >= self.list(MONTH_DAY).len() {
                self.at[MONTH_DAY] = 0;
                self.increment_month();
            }
            let length = self.month_length();
            let mut day = self.list(MONTH_DAY).get(self.at[MONTH_DAY]).copied().unwrap_or(0);
            if day < 0 {
                day += length + 1;
            }
            if day > length {
                self.last.set(|last| last.day = 1);
                return Ok(self.is_by_day(self.last));
            }
            self.last.set(|last| last.day = day);
            return Ok(true);
        }
        self.increment_month();
        let day = self.list(MONTH_DAY).first().copied().unwrap_or(1);
        if day > self.month_length() {
            return Ok(false);
        }
        self.last.set(|last| last.day = day);
        Ok(true)
    }

    fn next_year(&mut self) -> R<()> {
        if !self.next_hour() {
            return Ok(());
        }
        self.days_at += 1;
        if self.days_at == self.days.len() {
            self.days_at = 0;
            let from = self.last.read().year;
            loop {
                self.increment_year(self.interval);
                let year = self.last.read().year;
                self.expand_year(year)?;
                if !self.days.is_empty() {
                    break;
                }
                if year - from > MAX_YEARS {
                    return Err("the rule never matches".into());
                }
            }
        }
        self.set_year_day();
        Ok(())
    }

    fn set_year_day(&mut self) {
        let mut day = self.days[self.days_at];
        let mut year = self.last.read().year;
        if day < 1 {
            day += 1;
            year += 1;
        }
        let next = Time::from_day_of_year(day, year);
        self.last.set(|last| (last.day, last.month) = (next.day, next.month));
    }

    // (ical.js carries over by hand, too, but its times are already normal when it looks)
    fn increment_second(&mut self, by: i64) {
        self.last.read();
        self.last.set(|last| last.second += by);
    }

    fn increment_minute(&mut self, by: i64) {
        self.last.read();
        self.last.set(|last| last.minute += by);
    }

    fn increment_hour(&mut self, by: i64) {
        self.last.read();
        self.last.set(|last| last.hour += by);
    }

    fn increment_day(&mut self, by: i64) {
        self.last.read();
        self.last.set(|last| last.day += by);
    }

    fn increment_month(&mut self) {
        self.last.set(|last| last.day = 1);
        if self.has(MONTH) {
            let Some((month, over)) = self.advance(MONTH) else { return };
            if over {
                self.increment_year(1);
            }
            self.last.set(|last| last.month = month);
        } else {
            let by = if self.freq == Monthly { self.interval } else { 1 };
            self.last.read();
            self.last.set(|last| last.month += by);
        }
    }

    fn increment_year(&mut self, by: i64) {
        self.last.read();
        self.last.set(|last| last.year += by);
    }

    fn is_by_day(&self, at: Time) -> bool {
        self.given[DAY] && self.by_day.iter().any(|day| at.is_nth_weekday(day.weekday, day.position))
    }

    fn is_position(&self, position: i64) -> bool {
        self.has(SET_POS) && self.list(SET_POS).contains(&position)
    }

    /// The parts that only leave occurrences out.
    fn fits(&mut self) -> bool {
        let last = self.last.read();
        let contracts = |part: usize| EXPAND_MAP[self.freq as usize][part] == CONTRACT;
        let fits = |part: usize, value: i64| !contracts(part) || self.by[part].as_ref().is_none_or(|list| list.contains(&value));
        fits(SECOND, last.second)
            && fits(MINUTE, last.minute)
            && fits(HOUR, last.hour)
            && (!contracts(DAY) || !self.given[DAY] || self.by_day.iter().any(|day| day.plain && day.weekday == last.day_of_week(1)))
            && (!contracts(WEEK_NO) || !self.given[WEEK_NO] || fits(WEEK_NO, last.week_number(self.week_start)))
            && fits(MONTH_DAY, last.day)
            && fits(MONTH, last.month)
            && fits(YEAR_DAY, last.day_of_year())
    }

    /// The days of a year that a yearly rule names, as days of the year.
    fn expand_year(&mut self, year: i64) -> R<()> {
        self.days.clear();
        let mut given = [DAY, WEEK_NO, MONTH_DAY, MONTH, YEAR_DAY].into_iter().filter(|&part| self.given[part]).collect::<Vec<_>>();
        if given.contains(&MONTH) && given.contains(&WEEK_NO) {
            // ical.js's check mixes up two counters (the month's and the week's); kept, so that the same rules pass.
            let mut valid_weeks = std::collections::HashSet::new();
            let mut at = 0;
            for _ in 0..1000 {
                let Some(&month) = usize::try_from(at).ok().and_then(|at| self.list(MONTH).get(at)) else { break };
                let first = Time::date(year, month, 1).week_number(self.week_start);
                let last = Time::date(year, month, days_in_month(month, year)).week_number(self.week_start);
                at = first;
                while at < last {
                    valid_weeks.insert(at);
                    at += 1;
                }
                at += 1;
            }
            let valid = self.list(WEEK_NO).iter().enumerate().all(|(index, &week)| week < 52 && valid_weeks.contains(&(index as i64)));
            given.retain(|&part| part != if valid { MONTH } else { WEEK_NO });
        }
        let start = self.start.read();
        let has = |part: usize| given.contains(&part);
        let mut days: Vec<i64> = Vec::new();
        match given.len() {
            0 => {
                let year = self.last.read().year;
                days.push(Time { year, pending: true, ..start }.day_of_year());
            }
            1 if has(MONTH) => days.extend(self.list(MONTH).iter().map(|&month| Time { year, month, is_date: true, pending: true, ..start }.day_of_year())),
            1 if has(MONTH_DAY) => days.extend(self.list(MONTH_DAY).iter().map(|&day| {
                let day = if day < 0 { day + days_in_month(start.month, year) + 1 } else { day };
                Time { year, day, is_date: true, pending: true, ..start }.day_of_year()
            })),
            2 if has(MONTH_DAY) && has(MONTH) => {
                for &month in self.list(MONTH) {
                    for &day in self.list(MONTH_DAY) {
                        let day = if day < 0 { day + days_in_month(month, year) + 1 } else { day };
                        days.push(Time::date(year, month, day).day_of_year());
                    }
                }
            }
            1 if has(DAY) => days = self.expand_by_day(year),
            2 if has(DAY) && has(MONTH) => {
                for &month in self.list(MONTH) {
                    let length = days_in_month(month, year);
                    let first = Time::date(year, month, 1);
                    let (first_weekday, offset) = (first.day_of_week(1), first.day_of_year() - 1);
                    let last_weekday = Time::date(year, month, length).day_of_week(1);
                    if self.has(SET_POS) {
                        let matching: Vec<i64> = (1..=length).filter(|&day| self.is_by_day(Time::date(year, month, day))).collect();
                        for (index, day) in matching.iter().enumerate() {
                            let index = index as i64;
                            if self.is_position(index + 1) || self.is_position(index - matching.len() as i64) {
                                days.push(offset + day);
                            }
                        }
                        continue;
                    }
                    for day in &self.by_day {
                        let first_matching = (day.weekday + 7 - first_weekday) % 7 + 1;
                        let last_matching = length - (last_weekday + 7 - day.weekday) % 7;
                        if day.position == 0 {
                            days.extend((first_matching..=length).step_by(7).map(|day| offset + day));
                        } else if day.position > 0 {
                            days.extend(Some(first_matching + (day.position - 1) * 7).filter(|&day| day <= length).map(|day| offset + day));
                        } else {
                            days.extend(Some(last_matching + (day.position + 1) * 7).filter(|&day| day > 0).map(|day| offset + day));
                        }
                    }
                }
                days.sort_unstable();
            }
            2 if has(DAY) && has(MONTH_DAY) => {
                days = self.expand_by_day(year);
                days.retain(|&day| self.list(MONTH_DAY).contains(&Time::from_day_of_year(day, year).read().day));
            }
            3 if has(DAY) && has(MONTH_DAY) && has(MONTH) => {
                days = self.expand_by_day(year);
                days.retain(|&day| {
                    let date = Time::from_day_of_year(day, year).read();
                    self.list(MONTH).contains(&date.month) && self.list(MONTH_DAY).contains(&date.day)
                });
            }
            2 if has(DAY) && has(WEEK_NO) => {
                days = self.expand_by_day(year);
                // (as ical.js has it: every day but those of the first week named)
                let first = self.list(WEEK_NO).first().copied();
                days.retain(|&day| Some(Time::from_day_of_year(day, year).week_number(self.week_start)) != first);
            }
            1 if has(YEAR_DAY) => days = self.list(YEAR_DAY).to_vec(),
            _ => {}
        }
        self.days = days;
        Ok(())
    }

    fn expand_by_day(&self, year: i64) -> Vec<i64> {
        let start = Time::date(year, 1, 1).day_of_week(1);
        let end = Time::date(year, 12, 31);
        let (end_weekday, length) = (end.day_of_week(1), end.day_of_year());
        let mut days = Vec::new();
        for day in &self.by_day {
            if day.position == 0 {
                days.extend(((day.weekday + 7 - start) % 7 + 1..=length).step_by(7));
            } else if day.position > 0 {
                let first = if day.weekday >= start { day.weekday - start + 1 } else { day.weekday - start + 8 };
                days.push(first + (day.position - 1) * 7);
            } else {
                let last = if day.weekday <= end_weekday { length - end_weekday + day.weekday } else { length - end_weekday + day.weekday - 7 };
                days.push(last - (-day.position - 1) * 7);
            }
        }
        days
    }
}
