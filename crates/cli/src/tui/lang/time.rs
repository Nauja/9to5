//! Slot / calendar time math. Port of `lang/src/time.ts`.
//!
//! A calendar slot address is `day * 24 + hour`, where `day` is counted from
//! 0001-01-01. Dates before that origin have negative day indices. All math is UTC/civil.

use nineto5_core::{
    HOURS_PER_DAY as CORE_HOURS_PER_DAY, WORK_END as CORE_WORK_END, WORK_START as CORE_WORK_START,
};

/// A calendar slot address: `day * 24 + hour`.
pub type SlotAddress = i64;

/// 0 = Monday … 6 = Sunday.
pub type Weekday = u8;

/// First writable hour of a day (inclusive).
pub const WORK_START: i64 = CORE_WORK_START as i64;
/// End of writable hours (exclusive).
pub const WORK_END: i64 = CORE_WORK_END as i64;

const HOURS_PER_DAY: i64 = CORE_HOURS_PER_DAY as i64;

pub fn day_of(slot: SlotAddress) -> i64 {
    slot.div_euclid(HOURS_PER_DAY)
}

pub fn hour_of(slot: SlotAddress) -> i64 {
    slot.rem_euclid(HOURS_PER_DAY)
}

/// 0 = Monday … 6 = Sunday. Day 0 (0001-01-01) is a Monday.
pub fn weekday_of(day: i64) -> Weekday {
    day.rem_euclid(7) as Weekday
}

/// The Monday (day index) of the week containing `day`.
pub fn monday_of(day: i64) -> i64 {
    day - weekday_of(day) as i64
}

/// Short weekday name for a day index ("Mon".."Sun").
pub fn weekday_name(day: i64) -> &'static str {
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][weekday_of(day) as usize]
}

/// Short month name (1-based month) ("Jan".."Dec").
pub fn month_name(month: i64) -> &'static str {
    nineto5_core::MONTHS_SHORT_TITLE[(month - 1).clamp(0, 11) as usize]
}

/// Format a day index as "07 Jul" (day-of-month + short month).
pub fn day_month(day: i64) -> String {
    let (_, month, dom) = civil_from_days(day);
    format!("{:02} {}", dom, month_name(month))
}

/// Format the week-of label, e.g. "Week of 7 July 2026".
pub fn week_of_label(monday: i64) -> String {
    let (year, month, dom) = civil_from_days(monday);
    let full = nineto5_core::MONTHS_FULL[(month - 1).clamp(0, 11) as usize];
    format!("Week of {dom} {full} {year}")
}

// ---- day index -> civil date from 0001-01-01 (Howard Hinnant's algorithm) ----

/// Proleptic-Gregorian (year, month 1-based, day) for a day index from 0001-01-01.
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let (year, month, day) = nineto5_core::date::civil_from_days(z.max(0) as u32);
    (i64::from(year), i64::from(month), i64::from(day))
}

/// A day index as an ISO `YYYY-MM-DD` string. Year keeps its sign, min 4 digits.
pub fn day_to_iso(day: i64) -> String {
    let (year, month, dom) = civil_from_days(day);
    let sign = if year < 0 { "-" } else { "" };
    format!("{}{:04}-{:02}-{:02}", sign, year.abs(), month, dom)
}

pub fn format_slot(slot: SlotAddress) -> String {
    format!("{} {:02}:00", day_to_iso(day_of(slot)), hour_of(slot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_is_monday() {
        assert_eq!(weekday_of(0), 0);
    }
}
