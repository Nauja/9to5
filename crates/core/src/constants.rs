//! Working-hour / address-space constants shared across the 9to5 crates.

/// Wall-clock hours in a day.
pub const HOURS_PER_DAY: u32 = 24;
/// First writable hour of a day — bit 0 represents 09:00.
pub const WORK_START: u32 = 9;
/// End of the working window, exclusive. 12:00 is the non-working lunch hour.
pub const WORK_END: u32 = 17;
/// Number of working hours represented in a day value.
pub const BITS_PER_DAY: u32 = 7;
/// Wall-clock hours in the working-day order represented by the seven bits.
pub const WORKING_HOURS: [u32; BITS_PER_DAY as usize] = [9, 10, 11, 13, 14, 15, 16];

/// Convert a wall-clock hour into its working-hour slot. Noon has no slot.
pub const fn working_hour_index(hour: u32) -> Option<u32> {
    match hour {
        9..=11 => Some(hour - 9),
        13..=16 => Some(hour - 10),
        _ => None,
    }
}

/// Convert a working-hour slot into its wall-clock hour.
pub const fn working_hour_at(index: u32) -> Option<u32> {
    match index {
        0..=2 => Some(index + 9),
        3..=6 => Some(index + 10),
        _ => None,
    }
}
/// Lowercase three-letter English month names, January through December.
pub const MONTHS_SHORT_LOWER: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
/// Title-case three-letter English month names, January through December.
pub const MONTHS_SHORT_TITLE: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// Full English month names, January through December.
pub const MONTHS_FULL: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
/// Lowercase three-letter English weekday names, Monday through Sunday.
pub const WEEKDAYS_SHORT_LOWER: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
