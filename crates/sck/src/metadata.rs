//! Calendar capacity reporting shared by packers and command-line clients.

use nineto5_lang::{CalendarType, CalendarTypeDescriptor, Memory, MemoryType, Package};
use std::io::IsTerminal;

/// Section limits for displaying a dynamically compiled calendar against a
/// selected fixed profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarLimits {
    pub rom_words: usize,
    pub type_slots: usize,
    pub label_slots: usize,
    pub program_words: usize,
    pub program_start_words: usize,
    pub ram_bytes: usize,
}

impl CalendarLimits {
    pub fn for_type(calendar_type: MemoryType) -> Self {
        Self {
            rom_words: calendar_type.memory_words(),
            type_slots: calendar_type.type_capacity(),
            label_slots: calendar_type.label_capacity(),
            program_words: calendar_type.program_capacity(),
            program_start_words: calendar_type.program_start(),
            ram_bytes: calendar_type.ram_capacity(),
        }
    }
}

/// Print a concise calendar summary against fixed profile limits.
/// Sections that exceed a limit are highlighted when stdout is a terminal.
pub fn print_calendar_metadata_with_limits(package: &Package, limits: CalendarLimits) {
    let color = std::io::stdout().is_terminal();
    let name = package
        .source_map
        .schedules
        .get(usize::try_from(package.source_map.entry).unwrap_or(usize::MAX))
        .and_then(|schedule| schedule.header.name.as_deref())
        .unwrap_or("schedule");
    let program_words = usize::from(package.source_map.program_size);
    let rom_used_words = limits
        .program_start_words
        .saturating_add(program_words)
        .saturating_add(nineto5_lang::calendar::CalendarMetadata::WORD_COUNT);
    let ram_used_bytes = used_ram_bytes(package).saturating_add(3);
    let used_bytes = rom_used_words
        .saturating_mul(2)
        .saturating_add(ram_used_bytes);
    let capacity_bytes = limits
        .rom_words
        .saturating_mul(2)
        .saturating_add(limits.ram_bytes);

    println!("Name: {name}");
    print_field(
        "Memory:",
        format!(
            "{used_bytes} / {capacity_bytes} B ({:.2}%)",
            percent(used_bytes, capacity_bytes)
        ),
        used_bytes > capacity_bytes,
        color,
    );
    print_field(
        "ROM:",
        format!(
            "{rom_used_words} / {} W ({:.2}%)",
            limits.rom_words,
            percent(rom_used_words, limits.rom_words)
        ),
        rom_used_words > limits.rom_words || program_words > limits.program_words,
        color,
    );
    print_field(
        "Types:",
        format!(
            "{} / {} ({:.2}%)",
            package.source_map.type_count,
            limits.type_slots,
            percent(
                usize::try_from(package.source_map.type_count).unwrap_or(usize::MAX),
                limits.type_slots,
            )
        ),
        usize::try_from(package.source_map.type_count).unwrap_or(usize::MAX) > limits.type_slots,
        color,
    );
    print_field(
        "Labels:",
        format!(
            "{} / {} ({:.2}%)",
            package.source_map.label_count(),
            limits.label_slots,
            percent(package.source_map.label_count(), limits.label_slots)
        ),
        package.source_map.label_count() > limits.label_slots,
        color,
    );
    print_field(
        "RAM:",
        format!(
            "{ram_used_bytes} / {} B ({:.2}%)",
            limits.ram_bytes,
            percent(ram_used_bytes, limits.ram_bytes)
        ),
        ram_used_bytes > limits.ram_bytes,
        color,
    );
    print_field(
        "Program:",
        format!("{program_words} / {} W", limits.program_words),
        program_words > limits.program_words,
        color,
    );
}

fn percent(used: usize, capacity: usize) -> f64 {
    if capacity == 0 {
        0.0
    } else {
        used as f64 / capacity as f64 * 100.0
    }
}

fn print_field(label: &str, value: String, exceeded: bool, color: bool) {
    let value = if color && exceeded {
        format!("\x1b[1;31m{value}\x1b[0m")
    } else {
        value
    };
    println!("{label} {value}");
}

fn used_ram_bytes(package: &Package) -> usize {
    let value_end = package
        .source_map
        .labels
        .iter()
        .filter_map(|(index, _)| package.get_label(*index).ok())
        .filter(|label| {
            package.get_type(label.kind.into()).ok() != Some(&CalendarTypeDescriptor::Label)
        })
        .filter_map(|label| {
            package
                .get_type(label.kind)
                .ok()
                .map(|kind| usize::from(label.day) + 1 + usize::from(kind.type_span()))
        })
        .max()
        .unwrap_or(0);
    let event_end = package
        .source_map
        .event_bytes
        .keys()
        .filter(|day| **day >= package.source_map.program_map_size)
        .map(|day| usize::from(*day - package.source_map.program_map_size) + 1)
        .max()
        .unwrap_or(0);
    value_end.max(event_end).min(package.ram.len())
}
