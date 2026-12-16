//! Headless execution services and the optional-to-the-user terminal interface.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

#[cfg(feature = "sck")]
pub mod cli;
#[cfg(feature = "compiler")]
pub mod compiler;
#[cfg(feature = "sck")]
pub mod debug_adapter;
#[cfg(any(feature = "sck", feature = "tui"))]
pub mod host_services;
#[cfg(feature = "sck")]
pub mod lsp;
pub mod syscall;
#[cfg(any(feature = "sck", feature = "tui"))]
pub mod syscalls;
#[cfg(feature = "tui")]
pub mod tui;
#[cfg(feature = "compiler")]
pub mod value_format;

#[cfg(feature = "std")]
use nineto5_core::{u14, working_hour_at};
#[cfg(feature = "std")]
use nineto5_lang::{Machine, Package, SourceMap, WORK_START};

/// Find the source slot corresponding to an instruction pointer for CLI diagnostics.
#[cfg(feature = "std")]
pub(crate) fn slot_for_program_counter(source_map: &SourceMap, pc: u14) -> Option<(u14, u8)> {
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
#[cfg(feature = "std")]
pub fn format_slot(day: u14, hour_index: u8) -> String {
    format!(
        "{} {:02}:00",
        nineto5_lang::day_to_iso(u32::from(day)),
        working_hour_at(u32::from(hour_index)).unwrap_or(WORK_START)
    )
}

/// Format an authored source day without narrowing it to the compiled u14
/// address space. Source calendars can use dates far beyond that range.
#[cfg(feature = "std")]
pub fn format_source_slot(day: i64, hour_index: u8) -> String {
    format!(
        "{} {:02}:00",
        nineto5_lang::day_to_iso(day.clamp(0, i64::from(u32::MAX)) as u32),
        working_hour_at(u32::from(hour_index)).unwrap_or(WORK_START)
    )
}

/// Resolve the authored calendar day for a compiled instruction slot.
#[cfg(feature = "std")]
pub fn source_day_for_slot(source_map: &SourceMap, slot: (u14, u8)) -> i64 {
    source_map
        .source_for_slot(slot.0, slot.1)
        .map(|source| i64::from(source.source_day))
        .or_else(|| source_map.source_day_for_day(slot.0).map(i64::from))
        .unwrap_or(i64::from(slot.0))
}

/// Format instruction pointers with source locations retained in a package.
#[cfg(feature = "std")]
pub fn format_trace(instruction_pointers: &[u14], source_map: &SourceMap) -> String {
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
#[cfg(feature = "std")]
pub fn stack_trace(
    machine: &Machine<Package>,
    source_map: &SourceMap,
) -> Vec<((u14, u8), Option<String>)> {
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
