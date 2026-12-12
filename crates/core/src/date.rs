//! Civil date helpers (Howard Hinnant algorithms).

/// Day index of 1970-01-01, which is the calendar epoch.
pub const UNIX_EPOCH_DAY_INDEX: u32 = 719_162;

/// Offset used by Howard Hinnant's civil-date conversion algorithms.
const HINNANT_YEAR_ONE_SHIFT: u64 = 306;

/// 0 = Monday … 6 = Sunday. Day 0 (1970-01-01) is a Thursday.
pub fn weekday_of(day: u32) -> u8 {
    ((day % 7 + 3) % 7) as u8
}

/// Day index of the Monday of `day`'s week, clipped to the epoch.
pub fn monday_of(day: u32) -> u32 {
    day.saturating_sub(u32::from(weekday_of(day)))
}

/// Day index from 1970-01-01 for a civil date with a zero-based month.
/// Returns `None` for invalid dates or dates before the epoch.
pub fn day_from_ymd(year: u32, month0based: u32, day: u32) -> Option<u32> {
    let month = month0based.checked_add(1)?;
    let days = days_from_civil(year, month, day)?;
    let (actual_year, actual_month, actual_day) = civil_from_days(days);
    (actual_year == year && actual_month == month && actual_day == day).then_some(days)
}

/// Howard Hinnant's civil_from_days (UTC), with day 0 at 1970-01-01.
pub fn civil_from_days(z: u32) -> (u32, u32, u32) {
    let z = u64::from(z) + u64::from(UNIX_EPOCH_DAY_INDEX) + HINNANT_YEAR_ONE_SHIFT;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as u32, m as u32, d as u32)
}

/// Inverse of [`civil_from_days`]. Returns `None` for impossible dates.
pub fn days_from_civil(year: u32, month: u32, day: u32) -> Option<u32> {
    if year == 0 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = u64::from(year - u32::from(month <= 2));
    let era = y / 400;
    let yoe = y - era * 400;
    let mp = u64::from(if month > 2 { month - 3 } else { month + 9 });
    let doy = (153 * mp + 2) / 5 + u64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let year_one_days = era * 146_097 + doe - HINNANT_YEAR_ONE_SHIFT;
    u32::try_from(year_one_days.checked_sub(u64::from(UNIX_EPOCH_DAY_INDEX))?).ok()
}

/// A calendar date (year, 0-based month, 1-based day).
pub struct CalDate {
    pub year: u32,
    /// 0-based month (0 = January, 11 = December).
    pub month: usize,
    pub day: u32,
}

/// Decompose a day index to a `CalDate` for formatting.
pub fn day_to_date(day: u32) -> CalDate {
    let (year, month, dom) = civil_from_days(day);
    CalDate {
        year,
        month: (month - 1) as usize,
        day: dom,
    }
}

/// Format a nonnegative day index as `YYYY-MM-DD`.
#[cfg(feature = "alloc")]
pub fn day_to_iso(day: u32) -> crate::std::string::String {
    use crate::std::format;

    let (year, month, dom) = civil_from_days(day);
    format!("{year:04}-{month:02}-{dom:02}")
}

/// Day index from 1970-01-01 for an ISO date (`YYYY-MM-DD`), or `None` if
/// invalid or before the epoch.
pub fn day_from_iso(iso: &str) -> Option<u32> {
    let (year, rest) = iso.split_once('-')?;
    if year.len() < 4 || !year.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year: u32 = year.parse().ok()?;
    let mut parts = rest.split('-');
    let month: u32 = parts.next()?.parse().ok()?;
    let dom: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&dom) {
        return None;
    }
    let days = days_from_civil(year, month, dom)?;
    let (y2, m2, d2) = civil_from_days(days);
    if y2 != year || m2 != month || d2 != dom {
        return None;
    }
    Some(days)
}

