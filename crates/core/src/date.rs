//! Civil date helpers (Howard Hinnant algorithms).

/// Day index of 1970-01-01 when 0001-01-01 is day zero.
pub const UNIX_EPOCH_DAY_INDEX: i64 = 719_162;

/// Offset used by Howard Hinnant's civil-date conversion algorithms for the
/// 0001-01-01 day-zero epoch.
const HINNANT_YEAR_ONE_SHIFT: i64 = 306;

/// 0 = Monday … 6 = Sunday. Day 0 (0001-01-01) is a Monday.
pub fn weekday_of(day: i32) -> u8 {
    (day.rem_euclid(7)) as u8
}

/// Day index of the Monday of `day`'s week.
pub fn monday_of(day: i32) -> i32 {
    day - weekday_of(day) as i32
}

/// Day index from 0001-01-01 for a civil date with a zero-based month.
pub fn day_from_ymd(year: i32, month0based: i32, day: i32) -> Option<i32> {
    let month = month0based.checked_add(1)?;
    let days = days_from_civil(year, month, day)?;
    let (actual_year, actual_month, actual_day) = civil_from_days(days);
    (actual_year == year && actual_month == month && actual_day == day).then_some(days)
}

/// Howard Hinnant's civil_from_days (UTC).
pub fn civil_from_days(z: i32) -> (i32, i32, i32) {
    // The Hinnant algorithm uses 1970-01-01 as zero. Shift to 0001-01-01.
    let z = z as i64 + HINNANT_YEAR_ONE_SHIFT;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe + era * 400) as i32;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as i32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as i32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// Inverse of [`civil_from_days`]. Returns `None` for impossible dates.
pub fn days_from_civil(year: i32, month: i32, day: i32) -> Option<i32> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - HINNANT_YEAR_ONE_SHIFT) as i32)
}

/// A calendar date (year, 0-based month, 1-based day).
pub struct CalDate {
    pub year: i32,
    /// 0-based month (0 = January, 11 = December).
    pub month: usize,
    pub day: i32,
}

/// Decompose a day index to a `CalDate` for formatting.
pub fn day_to_date(day: i32) -> CalDate {
    let (year, month, dom) = civil_from_days(day);
    CalDate {
        year,
        month: (month - 1).max(0) as usize,
        day: dom,
    }
}

/// Format a day index as `YYYY-MM-DD` (year may be signed for far dates).
#[cfg(feature = "alloc")]
pub fn day_to_iso(day: i32) -> crate::std::string::String {
    use crate::std::format;

    let (year, month, dom) = civil_from_days(day);
    if (0..=9999).contains(&year) {
        format!("{year:04}-{month:02}-{dom:02}")
    } else if year < 0 {
        format!("-{abs:06}-{month:02}-{dom:02}", abs = -year)
    } else {
        format!("+{year:06}-{month:02}-{dom:02}")
    }
}

/// Day index from 0001-01-01 for an ISO date (`YYYY-MM-DD`), or `None` if invalid.
pub fn day_from_iso(iso: &str) -> Option<i32> {
    let (year, rest) = parse_signed_year(iso)?;
    let mut parts = rest.split('-');
    let month: u32 = parts.next()?.parse().ok()?;
    let dom: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&dom) {
        return None;
    }
    let days = days_from_civil(year, month as i32, dom as i32)?;
    let (y2, m2, d2) = civil_from_days(days);
    if y2 != year || m2 != month as i32 || d2 != dom as i32 {
        return None;
    }
    Some(days)
}

fn parse_signed_year(iso: &str) -> Option<(i32, &str)> {
    let bytes = iso.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let (sign, start) = match bytes[0] {
        b'+' | b'-' => (if bytes[0] == b'-' { -1 } else { 1 }, 1),
        _ => (1, 0),
    };
    let rest = &iso[start..];
    let dash = rest.find('-')?;
    if dash < 4 {
        return None;
    }
    let year: i32 = rest[..dash].parse().ok()?;
    Some((sign * year, &rest[dash + 1..]))
}
