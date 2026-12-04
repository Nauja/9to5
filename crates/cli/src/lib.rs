//! Headless execution services and the optional-to-the-user terminal interface.

#[cfg(feature = "sck")]
pub mod debug_adapter;
pub mod host_services;
pub mod syscalls;
#[cfg(feature = "tui")]
pub mod tui;
pub use nineto5_sck::value_format;

use nineto5_core::{working_hour_at, U14, U14_MAX};
use nineto5_lang::{Machine, Memory, Package, SourceMap, WORK_START};

/// Read a day's event byte for CLI rendering.
pub fn byte_of_day(memory: &impl Memory, day: i32) -> u8 {
    if !(0..=i32::from(U14_MAX)).contains(&day) {
        return 0;
    }
    memory
        .read_rom_word(day as U14)
        .map(|word| (word & 0x7f) as u8)
        .unwrap_or(0)
}

/// Find the source slot corresponding to an instruction pointer for CLI diagnostics.
pub(crate) fn slot_for_program_counter(source_map: &SourceMap, pc: U14) -> Option<(U14, u8)> {
    let day = source_map.compiled_day_for_instruction(pc)?;
    source_map
        .days
        .get(&day)?
        .slots
        .iter()
        .enumerate()
        .find_map(|(hour, slot)| (slot.instruction == pc).then_some((day, hour as u8)))
}

/// Format a stack-trace location as `YYYY-MM-DD HH:00`.
pub fn format_slot(day: U14, hour_index: u8) -> String {
    format!(
        "{} {:02}:00",
        nineto5_lang::day_to_iso(i32::from(day)),
        working_hour_at(u32::from(hour_index)).unwrap_or(WORK_START)
    )
}

/// Format an authored source day without narrowing it to the compiled U14
/// address space. Source calendars can use dates far beyond that range.
pub fn format_source_slot(day: i64, hour_index: u8) -> String {
    format!(
        "{} {:02}:00",
        nineto5_lang::day_to_iso(day.clamp(0, i64::from(i32::MAX)) as i32),
        working_hour_at(u32::from(hour_index)).unwrap_or(WORK_START)
    )
}

/// Resolve the authored calendar day for a compiled instruction slot.
pub fn source_day_for_slot(source_map: &SourceMap, slot: (U14, u8)) -> i64 {
    source_map
        .source_for_slot(slot.0, slot.1)
        .map(|source| i64::from(source.source_day))
        .or_else(|| {
            source_map
                .source_day_for_calendar_day(i32::from(slot.0))
                .map(i64::from)
        })
        .unwrap_or(i64::from(slot.0))
}

/// Format instruction pointers with source locations retained in a package.
pub fn format_trace(instruction_pointers: &[U14], source_map: &SourceMap) -> String {
    let mut output = String::from("Traceback (most recent call last):\n");
    for &pc in instruction_pointers {
        if let Some((day, hour)) = slot_for_program_counter(source_map, pc) {
            let source = source_map
                .source_for_slot(day, hour)
                .map(|source| source.raw.as_str())
                .filter(|source| !source.is_empty());
            let location = format_source_slot(source_day_for_slot(source_map, (day, hour)), hour);
            if let Some(source) = source {
                output.push_str(&format!("  at {location}: {source}\n"));
            } else {
                output.push_str(&format!("  at {location}\n"));
            }
        } else {
            output.push_str(&format!("  at instruction {pc}\n"));
        }
    }
    output
}

/// Build a human-readable traceback from the CLI's calendar source map.
/// Runtime memory deliberately exposes no source-text lookup API.
pub fn stack_trace(
    machine: &Machine<Package>,
    source_map: &SourceMap,
) -> Vec<((U14, u8), Option<String>)> {
    let mut trace = machine
        .return_stack_frames()
        .iter()
        .rev()
        .filter_map(|frame| {
            let slot = slot_for_program_counter(source_map, frame.call_site)?;
            let source = source_map
                .source_for_slot(slot.0, slot.1)
                .map(|source| source.raw.clone());
            Some((slot, source))
        })
        .collect::<Vec<_>>();

    let slot = slot_for_program_counter(source_map, machine.instruction_pointer).unwrap_or((0, 0));
    let source = source_map
        .source_for_slot(slot.0, slot.1)
        .map(|source| source.raw.clone());
    trace.push((slot, source));
    trace
}
