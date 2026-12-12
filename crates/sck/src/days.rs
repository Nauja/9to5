//! Resolve structural [`DayRef`]s into day indices from the 1970-01-01 epoch.
//!
//! Day arithmetic for label-only headers lives here. Implicit headers also skip
//! Saturday/Sunday. A leading label-only header starts at the schedule origin
//! (day zero) unless the schedule compiler relocates the schedule later.

use nineto5_ast::{DayRef, SourceSchedule, SourceScheduleBody, SourceScheduleEntry};
use nineto5_core::weekday_of;

/// Advance past Saturday/Sunday so an implicit header never opens a weekend.
///
/// Multi-byte / array spans may still cover weekend days; only the day an
/// implicit header resolves to is snapped forward to Monday.
fn skip_weekend(day: i32) -> i32 {
    match weekday_of(day as u32) {
        5 => day + 2, // Sat → Mon
        6 => day + 1, // Sun → Mon
        _ => day,
    }
}

fn advance_workdays(mut day: i32, offset: u32) -> i32 {
    for _ in 0..offset {
        day += 1;
        day = skip_weekend(day);
    }
    day
}

/// Day index of a resolved entry (`DayRef::Absolute` only).
pub fn day_index(entry: &SourceScheduleEntry) -> Option<i32> {
    match entry.day {
        DayRef::Absolute(d) => Some(d),
        _ => None,
    }
}

/// Resolve label-only calendar headers to absolute dates, leaving data
/// declarations without a calendar date.
///
/// A label-only first header resolves to the schedule origin, day zero.
pub fn resolve_body_days(body: &mut SourceScheduleBody) -> anyhow::Result<()> {
    resolve_body_days_with_records(body, &[])
}

pub fn resolve_body_days_with_records(
    body: &mut SourceScheduleBody,
    records: &[super::LinkedRecordType],
) -> anyhow::Result<()> {
    let source_days = source_days_with_records(body, records)?;
    for (entry, source_day) in body.entries.iter_mut().zip(source_days) {
        if !entry.is_data() {
            entry.day = DayRef::Absolute(
                i32::try_from(source_day)
                    .map_err(|_| anyhow::anyhow!("source date is out of range"))?,
            );
        }
    }
    Ok(())
}

/// Compute authored calendar dates for every header, including data/const
/// declarations that are later relocated to shared memory.
pub fn source_days_with_records(
    body: &SourceScheduleBody,
    records: &[super::LinkedRecordType],
) -> anyhow::Result<Vec<u32>> {
    let mut labels: Vec<(i32, String, u32)> = Vec::new();
    let mut last_header_day: Option<i32> = None;
    let mut last_content_day: Option<i32> = None;
    let mut last_header_had_label = false;
    let origin = body
        .entries
        .iter()
        .find_map(|entry| match entry.day {
            DayRef::Absolute(day) if !entry.is_data() => Some(day),
            _ => None,
        })
        .unwrap_or(0);
    let mut result = Vec::with_capacity(body.entries.len());

    for entry in &body.entries {
        let resolved = match entry.day {
            DayRef::Absolute(d) => d,
            DayRef::Next => match last_header_day {
                None => origin,
                Some(last) => {
                    let after_labels = labels
                        .iter()
                        .map(|(day, _, span)| *day + *span as i32)
                        .max()
                        .unwrap_or(i32::MIN);
                    let candidate = after_labels
                        .max(if last_header_had_label {
                            i32::MIN
                        } else {
                            last + 1
                        })
                        .max(last_content_day.map_or(i32::MIN, |day| day + 1));
                    skip_weekend(candidate)
                }
            },
        };

        result.push(
            u32::try_from(resolved)
                .map_err(|_| anyhow::anyhow!("source date precedes the 1970-01-01 epoch"))?,
        );
        // Data has an authored date for display, but its storage span belongs
        // to RAM and must not move the next executable calendar header.
        if entry.is_data() {
            continue;
        }
        let final_event_day = nineto5_ast::assign_slot_positions(&entry.slots)
            .ok()
            .and_then(|positions| positions.into_iter().map(|(offset, _)| offset).max())
            .map_or(resolved, |offset| advance_workdays(resolved, offset));
        last_content_day = Some(final_event_day);
        if let Some(name) = &entry.label {
            let span = entry
                .value
                .as_ref()
                .and_then(|value| super::header_value_bytes(value, true, records).ok())
                .map_or_else(
                    || {
                        entry
                            .value
                            .as_ref()
                            .and_then(|value| match value {
                                nineto5_ast::HeaderValue::Expression(expression) => {
                                    super::value_expr_kind(expression)
                                        .map(|kind| u32::from(kind.span()).max(1))
                                }
                                _ => None,
                            })
                            .unwrap_or(1)
                    },
                    |bytes| bytes.len().max(1) as u32,
                );
            labels.push((resolved, name.clone(), span));
        }
        last_header_day = Some(resolved);
        last_header_had_label =
            entry.label.is_some() || labels.iter().any(|(d, _, _)| *d == resolved);
    }
    Ok(result)
}

pub fn source_days(body: &SourceScheduleBody) -> anyhow::Result<Vec<u32>> {
    source_days_with_records(body, &[])
}

/// Resolve day refs on `schedule.body`. Call before layout / link.
pub fn resolve_schedule_days(schedule: &mut SourceSchedule) -> anyhow::Result<()> {
    resolve_body_days(&mut schedule.body)
}

pub fn resolve_schedule_days_with_records(
    schedule: &mut SourceSchedule,
    records: &[super::LinkedRecordType],
) -> anyhow::Result<()> {
    resolve_body_days_with_records(&mut schedule.body, records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_absolute_and_label_only_headers() {
        let mut body = "Mon 13 Apr 1970:\n  09:00 halt\nNext:\n  11:00 halt\n"
            .parse::<SourceScheduleBody>()
            .unwrap();
        resolve_body_days(&mut body).unwrap();
        let days: Vec<_> = body.entries.iter().map(|e| day_index(e).unwrap()).collect();
        assert_eq!(days[0] + 1, days[1]);
    }

    #[test]
    fn valued_labels_do_not_advance_executable_dates() {
        for declaration in ["u7 Register = 0", "u14 Register = 0", "u7[100] Register"] {
            let source = format!("Mon 13 Apr 1970:\n{declaration}\nNext:\n  halt\n");
            let mut body = source.parse::<SourceScheduleBody>().unwrap();
            let start = body.first_day().unwrap();

            resolve_body_days(&mut body).unwrap();

            assert!(body.entries[1].is_data());
            assert_eq!(day_index(&body.entries[2]), Some(start + 1));
        }
    }

    #[test]
    fn label_only_header_skips_saturday_and_sunday() {
        // Fri 17 Apr 1970 → next header lands on Mon 20 Apr, not Sat.
        let mut body = "Fri 17 Apr 1970:\n  09:00 halt\nNext:\n  09:00 halt\n"
            .parse::<SourceScheduleBody>()
            .unwrap();
        resolve_body_days(&mut body).unwrap();
        let fri = day_index(&body.entries[0]).unwrap();
        let next = day_index(&body.entries[1]).unwrap();
        assert_eq!(weekday_of(fri as u32), 4);
        assert_eq!(next, fri + 3);
        assert_eq!(weekday_of(next as u32), 0);
    }
}
