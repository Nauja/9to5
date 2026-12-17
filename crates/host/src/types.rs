//! Builtin calendar types and host-defined records supplied by this host.

use nineto5_core::u14;
use nineto5_lang::CalendarTypeDescriptor;

/// Primitive descriptors and assigned indices used by the standard host.
/// SCK treats these indices as host configuration and does not assign meaning
/// to their numeric values.
pub const BUILTIN_TYPES: [CalendarTypeDescriptor; 9] = [
    CalendarTypeDescriptor::Label.with_indices(0, 0),
    CalendarTypeDescriptor::Bool.with_indices(1, 1),
    CalendarTypeDescriptor::Char.with_indices(2, 2),
    CalendarTypeDescriptor::U7.with_indices(3, 3),
    CalendarTypeDescriptor::I7.with_indices(4, 4),
    CalendarTypeDescriptor::U14.with_indices(5, 5),
    CalendarTypeDescriptor::I14.with_indices(6, 6),
    CalendarTypeDescriptor::F14.with_indices(7, 7),
    CalendarTypeDescriptor::Type.with_indices(8, 8),
];

/// A source-visible, host-defined record type and its compiled field layout.
#[derive(Debug, Clone, Copy)]
pub struct HostRecordDefinition {
    pub name: &'static str,
    pub tag: u14,
    pub descriptor: CalendarTypeDescriptor,
    pub fields: &'static [(&'static str, CalendarTypeDescriptor)],
}

/// Host-provided record types registered by the standard syscall host.
pub const BUILTIN_RECORDS: &[HostRecordDefinition] = &[crate::syscall::bcd::BUILTIN_RECORD];
